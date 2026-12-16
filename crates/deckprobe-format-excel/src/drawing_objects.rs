//! `excel.drawing_objects`: where DrawingML pictures, shapes and charts are
//! anchored on the chosen worksheets (deckflow/deckprobe#19).
//!
//! The workbook part and its relationships name the sheets; each selected
//! sheet's relationships (not its cell XML) name its drawing part, and only
//! that drawing part is read. Each anchor is one placement, with its cell
//! markers as stored. No screen position is inferred and no image bytes or
//! cell values are read. Legacy VML drawings are reported, not listed.

use std::collections::BTreeSet;
use std::io::{Read, Seek};

use deckprobe_core::{DeckProbeError, ProbeContext, ProbeRequest, Result};
use deckprobe_format_ooxml::drawings::{
    MAX_CHARS, MAX_OUTPUT_BYTES, MAX_PLACEMENTS, OutputBudget, PartRead, PartScan, graphic_kind,
    graphic_uri, identity, time_left,
};
use deckprobe_format_ooxml::resolve_part_target;
use deckprobe_format_ooxml::tree::{
    Node, Ns, TreeError, alternate_branch, clip, integer, parse_tree,
};
use serde_json::{Map, Value, json};

pub const TARGET: &str = "excel.drawing_objects";
pub const SHEET_OPTION: &str = "excel.sheet";
const MAIN_PART: &str = "xl/workbook.xml";

/// The sheet `excel.sheet` names: one-based workbook order, a name, or all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetSelection {
    All,
    Index(usize),
    Name(String),
}

impl SheetSelection {
    /// Digits pick by position, `name:` forces a name, `all` picks every sheet.
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        if value.is_empty() {
            return None;
        }
        if let Some(name) = value.strip_prefix("name:") {
            return (!name.is_empty()).then(|| Self::Name(name.to_owned()));
        }
        if value.eq_ignore_ascii_case("all") {
            return Some(Self::All);
        }
        if value.bytes().all(|byte| byte.is_ascii_digit()) {
            return value
                .parse::<usize>()
                .ok()
                .filter(|index| *index >= 1)
                .map(Self::Index);
        }
        Some(Self::Name(value.to_owned()))
    }
}

struct Sheet {
    index: usize,
    name: Option<String>,
    state: Option<String>,
    relationship_id: Option<String>,
}

pub fn inventory<R: Read + Seek>(
    session: &mut deckprobe_format_ooxml::OoxmlSession<R>,
    context: &ProbeContext,
    request: &ProbeRequest,
) -> Result<Value> {
    let requested = request.format_options.get(SHEET_OPTION).ok_or_else(|| {
        DeckProbeError::InvalidRequest(format!(
            "{TARGET} reads only the sheet you choose: add -O sheet=N, -O sheet=NAME or -O sheet=all"
        ))
    })?;
    let selection = SheetSelection::parse(requested).ok_or_else(|| {
        DeckProbeError::InvalidRequest(format!("invalid {SHEET_OPTION}: {requested}"))
    })?;
    let mut scan = PartScan::new(session, context);
    let workbook = scan.main_part(MAIN_PART)?;
    // Document problems become issues; only an invalid request fails the probe.
    let sheets = read_sheets(&mut scan, &workbook)?;
    let workbook_relationships = match &sheets {
        Some(_) => scan.relationships(&workbook)?,
        None => None,
    };
    if sheets.is_some() && workbook_relationships.is_none() {
        scan.issue(
            "not_scanned",
            "the scan stopped before the workbook's relationships",
            Some(&workbook),
        );
    }
    let listed = sheets.as_deref().unwrap_or_default();

    // Without the sheet list nothing can be called unavailable.
    let (chosen, unavailable): (Vec<&Sheet>, Value) = match (&selection, &sheets) {
        (_, None) => (Vec::new(), Value::Null),
        (SheetSelection::All, Some(_)) => (listed.iter().collect(), Value::Null),
        (SheetSelection::Index(index), Some(_)) => match listed.get(index - 1) {
            Some(sheet) => (vec![sheet], Value::Null),
            None => (Vec::new(), json!({ "index": index })),
        },
        (SheetSelection::Name(name), Some(_)) => {
            let wanted = name.to_lowercase();
            match listed.iter().find(|sheet| {
                sheet
                    .name
                    .as_deref()
                    .is_some_and(|candidate| candidate.to_lowercase() == wanted)
            }) {
                Some(sheet) => (vec![sheet], Value::Null),
                None => (Vec::new(), json!({ "name": clip(name, MAX_CHARS) })),
            }
        }
    };

    let mut placements = Vec::new();
    let mut output = OutputBudget::default();
    let mut drawings_seen = BTreeSet::new();
    let mut sheet_records = Vec::new();
    for sheet in chosen {
        let mut record = Map::new();
        record.insert("index".to_owned(), json!(sheet.index));
        record.insert("name".to_owned(), json!(sheet.name));
        record.insert("state".to_owned(), json!(sheet.state));
        let mut target = Placements {
            list: &mut placements,
            output: &mut output,
            drawings_seen: &mut drawings_seen,
        };
        let complete = scan_sheet(
            &mut scan,
            sheet,
            &workbook,
            workbook_relationships.as_ref(),
            &mut target,
            &mut record,
        )?;
        record.insert("complete".to_owned(), json!(complete));
        sheet_records.push(Value::Object(record));
    }

    let issues = scan.into_issues();
    Ok(json!({
        "scope": "drawing-placements",
        "units": { "offset": "emu", "extent": "emu", "cell_index": "zero_based" },
        "sheet_count": sheets.as_ref().map(Vec::len),
        "selection": {
            "requested": clip(requested, MAX_CHARS),
            "sheets": sheet_records,
            "unavailable": unavailable,
        },
        "limits": { "max_placements": MAX_PLACEMENTS, "max_output_bytes": MAX_OUTPUT_BYTES },
        "placements": placements,
        "complete": issues.is_empty(),
        "issues": issues,
    }))
}

/// Where placements go, with the shared output budget and the drawing parts
/// already listed for an earlier sheet.
struct Placements<'a> {
    list: &'a mut Vec<Value>,
    output: &'a mut OutputBudget,
    drawings_seen: &'a mut BTreeSet<String>,
}

/// The workbook's sheets in order, or `None` (with an issue) when the
/// workbook part could not be read.
fn read_sheets<R: Read + Seek>(
    scan: &mut PartScan<'_, R>,
    workbook: &str,
) -> Result<Option<Vec<Sheet>>> {
    let xml = match scan.read_part(workbook, true)? {
        PartRead::Text(xml) => xml,
        PartRead::Missing => {
            scan.issue(
                "missing_part",
                "the workbook part is missing or unreadable",
                Some(workbook),
            );
            return Ok(None);
        }
        PartRead::Stopped => {
            scan.issue(
                "not_scanned",
                "the scan stopped before the workbook",
                Some(workbook),
            );
            return Ok(None);
        }
    };
    let context = scan.context;
    let tree = match parse_tree(&xml, &mut || time_left(context)) {
        Ok(tree) => tree,
        Err(TreeError::Budget(message)) => {
            scan.stop(message);
            scan.issue(
                "not_scanned",
                "the time budget ran out while the workbook was read",
                Some(workbook),
            );
            return Ok(None);
        }
        Err(error) => {
            scan.issue(error.code(), error.message(), Some(workbook));
            return Ok(None);
        }
    };
    let mut sheets = Vec::new();
    if let Some(list) = tree.child(Ns::S, "sheets") {
        for (position, sheet) in list
            .children
            .iter()
            .filter(|sheet| sheet.is(Ns::S, "sheet"))
            .enumerate()
        {
            sheets.push(Sheet {
                index: position + 1,
                name: sheet.attr("name").map(|name| clip(name, MAX_CHARS)),
                state: sheet.attr("state").map(|state| clip(state, MAX_CHARS)),
                relationship_id: sheet.attr_ns(Ns::R, "id").map(str::to_owned),
            });
        }
    }
    Ok(Some(sheets))
}

fn scan_sheet<R: Read + Seek>(
    scan: &mut PartScan<'_, R>,
    sheet: &Sheet,
    workbook: &str,
    workbook_relationships: Option<&deckprobe_format_ooxml::drawings::RelationshipMap>,
    placements: &mut Placements<'_>,
    record: &mut Map<String, Value>,
) -> Result<bool> {
    for (key, value) in [
        ("part", Value::Null),
        ("drawing_parts", json!([])),
        ("legacy_drawing_parts", json!([])),
        ("placement_count", json!(0)),
    ] {
        record.insert(key.to_owned(), value);
    }
    if let Some(message) = scan.time_left() {
        scan.stop(message);
    }
    if scan.stopped {
        scan.issue(
            "not_scanned",
            format!("the scan stopped before sheet {}", sheet.index),
            None,
        );
        return Ok(false);
    }
    let relationship = workbook_relationships
        .zip(sheet.relationship_id.as_deref())
        .and_then(|(relationships, id)| relationships.get(id))
        .filter(|relationship| !relationship.external);
    let Some(relationship) = relationship else {
        scan.issue(
            "missing_relationship",
            format!("sheet {} has no internal relationship", sheet.index),
            Some(workbook),
        );
        return Ok(false);
    };
    let part = scan.canonical(&resolve_part_target(workbook, &relationship.target));
    record.insert("part".to_owned(), json!(part));
    // The sheet's relationships name its drawings; its cell XML is never read.
    let Some(relationships) = scan.relationships(&part)? else {
        scan.issue(
            "not_scanned",
            "the scan stopped before this sheet's relationships",
            Some(&part),
        );
        return Ok(false);
    };
    let drawings = scan.targets_of(&part, &relationships, "drawing");
    let legacy = scan.targets_of(&part, &relationships, "vmlDrawing");
    record.insert("drawing_parts".to_owned(), json!(drawings));
    record.insert("legacy_drawing_parts".to_owned(), json!(legacy));
    let mut complete = true;
    if !legacy.is_empty() {
        scan.issue(
            "unsupported_representation",
            "legacy VML drawings (comment notes, form controls) are not listed",
            Some(&part),
        );
        complete = false;
    }
    let before = placements.list.len();
    for drawing in drawings {
        complete &= scan_drawing(scan, sheet, &part, &drawing, placements)?;
    }
    record.insert(
        "placement_count".to_owned(),
        json!(placements.list.len() - before),
    );
    Ok(complete)
}

fn scan_drawing<R: Read + Seek>(
    scan: &mut PartScan<'_, R>,
    sheet: &Sheet,
    sheet_part: &str,
    part: &str,
    placements: &mut Placements<'_>,
) -> Result<bool> {
    let xml = match scan.read_part(part, true)? {
        PartRead::Text(xml) => xml,
        PartRead::Missing => {
            scan.issue(
                "missing_part",
                "the drawing part is not in the package",
                Some(part),
            );
            return Ok(false);
        }
        PartRead::Stopped => {
            scan.issue(
                "not_scanned",
                "the scan stopped before this drawing",
                Some(part),
            );
            return Ok(false);
        }
    };
    let context = scan.context;
    let tree = match parse_tree(&xml, &mut || time_left(context)) {
        Ok(tree) => tree,
        Err(TreeError::Budget(message)) => {
            scan.stop(message);
            scan.issue(
                "not_scanned",
                "the time budget ran out while this drawing was read",
                Some(part),
            );
            return Ok(false);
        }
        Err(error) => {
            scan.issue(error.code(), error.message(), Some(part));
            return Ok(false);
        }
    };
    drop(xml);
    if !tree.is(Ns::Xdr, "wsDr") {
        scan.issue(
            "unexpected_part",
            "the drawing relationship does not point at a SpreadsheetDrawing part",
            Some(part),
        );
        return Ok(false);
    }
    // A drawing part shared by several sheets is listed under each; keys
    // after the first carry the sheet so they stay unique.
    let suffix = if placements.drawings_seen.insert(part.to_owned()) {
        String::new()
    } else {
        format!("~sheet{}", sheet.index)
    };
    let Some(relationships) = scan.relationships(part)? else {
        scan.issue(
            "not_scanned",
            "the scan stopped before this drawing's relationships",
            Some(part),
        );
        return Ok(false);
    };
    for (ordinal, anchor) in anchors(&tree).into_iter().enumerate() {
        if placements.list.len() >= MAX_PLACEMENTS {
            scan.issue(
                "placement_limit",
                format!("the inventory stops at {MAX_PLACEMENTS} placements"),
                Some(part),
            );
            scan.stopped = true;
            return Ok(false);
        }
        let object = drawn_object(anchor);
        let properties = object.and_then(|object| {
            object
                .children
                .iter()
                .find(|child| child.name.starts_with("nv") && child.name.ends_with("Pr"))
        });
        let (native_id, name, hidden) =
            identity(properties.and_then(|properties| properties.child_named("cNvPr")));
        let kind = object.map_or("unknown", object_kind);
        let mut record = Map::new();
        record.insert(
            "key".to_owned(),
            json!(format!("{part}#{}{suffix}", ordinal + 1)),
        );
        record.insert(
            "sheet".to_owned(),
            json!({ "index": sheet.index, "name": sheet.name, "part": sheet_part }),
        );
        record.insert("drawing_part".to_owned(), json!(part));
        record.insert("ordinal".to_owned(), json!(ordinal + 1));
        record.insert("native_id".to_owned(), json!(native_id));
        record.insert("name".to_owned(), json!(name));
        record.insert("hidden".to_owned(), json!(hidden));
        record.insert("kind".to_owned(), json!(kind));
        if kind == "unknown" {
            match object {
                Some(object) => {
                    if let Some(uri) = graphic_uri(object) {
                        record.insert("graphic_uri".to_owned(), json!(clip(uri, MAX_CHARS)));
                    } else {
                        record.insert("element".to_owned(), json!(clip(&object.name, MAX_CHARS)));
                    }
                }
                None => {
                    record.insert("element".to_owned(), Value::Null);
                }
            }
        }
        record.insert("anchor".to_owned(), anchor_value(anchor));
        let (references, truncated) = scan.references(anchor, part, &relationships);
        record.insert("refs".to_owned(), Value::Array(references));
        if truncated {
            record.insert("refs_truncated".to_owned(), json!(true));
        }
        let record = Value::Object(record);
        if !placements.output.admit(&record) {
            scan.issue(
                "output_limit",
                format!("the inventory stops at {MAX_OUTPUT_BYTES} bytes of output"),
                Some(part),
            );
            scan.stopped = true;
            return Ok(false);
        }
        placements.list.push(record);
    }
    Ok(true)
}

/// The anchors of a drawing part in order, taking one branch of each
/// markup-compatibility block.
fn anchors(tree: &Node) -> Vec<&Node> {
    fn add<'a>(node: &'a Node, depth: usize, out: &mut Vec<&'a Node>) {
        if node.is(Ns::Mc, "AlternateContent") {
            if depth < 32
                && let Some(branch) = alternate_branch(node)
            {
                for child in &branch.children {
                    add(child, depth + 1, out);
                }
            }
        } else if node.ns == Ns::Xdr
            && matches!(
                node.name.as_str(),
                "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor"
            )
        {
            out.push(node);
        }
    }
    let mut out = Vec::new();
    for child in &tree.children {
        add(child, 0, &mut out);
    }
    out
}

/// The object an anchor places.
fn drawn_object(anchor: &Node) -> Option<&Node> {
    anchor.children.iter().find_map(|child| {
        if child.is(Ns::Mc, "AlternateContent") {
            alternate_branch(child).and_then(drawn_object)
        } else if child.ns == Ns::Xdr
            && matches!(
                child.name.as_str(),
                "sp" | "grpSp" | "graphicFrame" | "cxnSp" | "pic" | "contentPart"
            )
        {
            Some(child)
        } else {
            None
        }
    })
}

fn object_kind(object: &Node) -> &'static str {
    match object.name.as_str() {
        "sp" => "shape",
        "pic" => "picture",
        "grpSp" => "group",
        "cxnSp" => "connector",
        "contentPart" => "content_part",
        "graphicFrame" => graphic_kind(graphic_uri(object)),
        _ => "unknown",
    }
}

fn anchor_value(anchor: &Node) -> Value {
    let marker = |name: &str| {
        anchor.child(Ns::Xdr, name).map_or(Value::Null, |marker| {
            // Integers as stored; a universal measure such as "1in" stays text.
            // Integers as stored; a universal measure such as "1in" stays text.
            let number = |field: &str| {
                marker.child(Ns::Xdr, field).map(|value| {
                    let text = value.text.trim();
                    text.parse::<i64>()
                        .map_or_else(|_| json!(clip(text, MAX_CHARS)), |number| json!(number))
                })
            };
            json!({
                "column": number("col"),
                "column_offset": number("colOff"),
                "row": number("row"),
                "row_offset": number("rowOff"),
            })
        })
    };
    json!({
        "type": match anchor.name.as_str() {
            "twoCellAnchor" => "two_cell",
            "oneCellAnchor" => "one_cell",
            _ => "absolute",
        },
        "edit_as": anchor.attr("editAs").map(|value| clip(value, MAX_CHARS)),
        "from": marker("from"),
        "to": marker("to"),
        "position": anchor.child(Ns::Xdr, "pos").and_then(|position| {
            Some(json!({ "x": integer(position.attr("x"))?, "y": integer(position.attr("y"))? }))
        }),
        "extent": anchor.child(Ns::Xdr, "ext").and_then(|extent| {
            Some(json!({ "width": integer(extent.attr("cx"))?, "height": integer(extent.attr("cy"))? }))
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_selection_reads_positions_names_and_all() {
        assert_eq!(SheetSelection::parse("2"), Some(SheetSelection::Index(2)));
        assert_eq!(SheetSelection::parse("0"), None);
        assert_eq!(
            SheetSelection::parse("Sales"),
            Some(SheetSelection::Name("Sales".into()))
        );
        assert_eq!(
            SheetSelection::parse("name:2024"),
            Some(SheetSelection::Name("2024".into()))
        );
        assert_eq!(SheetSelection::parse("ALL"), Some(SheetSelection::All));
        assert_eq!(SheetSelection::parse(" "), None);
        assert_eq!(SheetSelection::parse("name:"), None);
    }

    #[test]
    fn anchors_keep_markers_as_stored() {
        let xml = r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">
            <xdr:twoCellAnchor editAs="oneCell"><xdr:from><xdr:col>1</xdr:col><xdr:colOff>19050</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>9</xdr:row><xdr:rowOff>95250</xdr:rowOff></xdr:to><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="2" name="Picture 1"/></xdr:nvPicPr></xdr:pic><xdr:clientData/></xdr:twoCellAnchor>
            <mc:AlternateContent><mc:Choice Requires="a14"><xdr:absoluteAnchor><xdr:pos x="10" y="20"/><xdr:ext cx="30" cy="40"/><xdr:sp/></xdr:absoluteAnchor></mc:Choice><mc:Fallback><xdr:absoluteAnchor/></mc:Fallback></mc:AlternateContent>
          </xdr:wsDr>"#;
        let tree = parse_tree(xml, &mut || None).unwrap();
        let found = anchors(&tree);
        assert_eq!(found.len(), 2);
        let first = anchor_value(found[0]);
        assert_eq!(first["type"], "two_cell");
        assert_eq!(first["edit_as"], "oneCell");
        assert_eq!(
            first["from"],
            json!({ "column": 1, "column_offset": 19050, "row": 2, "row_offset": 0 })
        );
        assert_eq!(first["to"]["row_offset"], 95250);
        assert_eq!(object_kind(drawn_object(found[0]).unwrap()), "picture");
        let measured = parse_tree(
            r#"<xdr:oneCellAnchor xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing"><xdr:from><xdr:col>2</xdr:col><xdr:colOff>1in</xdr:colOff><xdr:row>3</xdr:row><xdr:rowOff><![CDATA[0]]></xdr:rowOff></xdr:from></xdr:oneCellAnchor>"#,
            &mut || None,
        )
        .unwrap();
        assert_eq!(
            anchor_value(&measured)["from"],
            json!({ "column": 2, "column_offset": "1in", "row": 3, "row_offset": 0 }),
            "a universal measure stays as stored; CDATA is read"
        );
        let second = anchor_value(found[1]);
        assert_eq!(second["position"], json!({ "x": 10, "y": 20 }));
        assert_eq!(second["from"], Value::Null);
        assert_eq!(object_kind(drawn_object(found[1]).unwrap()), "shape");
    }
}
