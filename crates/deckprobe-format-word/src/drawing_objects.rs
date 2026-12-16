//! `word.drawing_objects`: where DrawingML pictures, shapes, charts and other
//! drawings are placed in a Word document (deckflow/deckprobe#19).
//!
//! The main body is scanned by default; headers and footers on request. Each
//! `w:drawing` is one placement, located by its story part and ordinal. No
//! page number is inferred, no text or image bytes are read, and legacy VML
//! (`w:pict`, `w:object`) is counted as a coverage limitation.

use std::collections::BTreeSet;
use std::io::{Read, Seek};

use deckprobe_core::{DeckProbeError, ProbeContext, ProbeRequest, Result};
use deckprobe_format_ooxml::drawings::{
    MAX_CHARS, MAX_OUTPUT_BYTES, MAX_PLACEMENTS, OutputBudget, PartRead, PartScan, RelationshipMap,
    graphic_kind, graphic_uri, identity, time_left,
};
use deckprobe_format_ooxml::tree::{
    MAX_ELEMENT_DEPTH, Node, Ns, TreeError, alternate_branch, clip, extract, integer, is_true,
};
use serde_json::{Map, Value, json};

pub const TARGET: &str = "word.drawing_objects";
pub const STORIES_OPTION: &str = "word.stories";
const MAIN_PART: &str = "word/document.xml";
const MAX_NESTING: usize = MAX_ELEMENT_DEPTH;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Story {
    Body,
    Headers,
    Footers,
}

impl Story {
    fn label(self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::Headers => "header",
            Self::Footers => "footer",
        }
    }
}

/// `body` (the default), `headers`, `footers`, comma-separated, or `all`.
pub fn parse_stories(value: &str) -> Option<BTreeSet<Story>> {
    let mut stories = BTreeSet::new();
    for item in value.split(',').map(str::trim) {
        match item.to_ascii_lowercase().as_str() {
            "body" => {
                stories.insert(Story::Body);
            }
            "headers" | "header" => {
                stories.insert(Story::Headers);
            }
            "footers" | "footer" => {
                stories.insert(Story::Footers);
            }
            "all" => stories.extend([Story::Body, Story::Headers, Story::Footers]),
            _ => return None,
        }
    }
    (!stories.is_empty()).then_some(stories)
}

pub fn inventory<R: Read + Seek>(
    session: &mut deckprobe_format_ooxml::OoxmlSession<R>,
    context: &ProbeContext,
    request: &ProbeRequest,
) -> Result<Value> {
    let requested = request
        .format_options
        .get(STORIES_OPTION)
        .map(String::as_str)
        .unwrap_or("body");
    let stories = parse_stories(requested).ok_or_else(|| {
        DeckProbeError::InvalidRequest(format!("invalid {STORIES_OPTION}: {requested}"))
    })?;
    let mut scan = PartScan::new(session, context);
    let main = scan.main_part(MAIN_PART)?;
    let main_relationships = scan.relationships(&main)?;

    let mut parts: Vec<(Story, String)> = Vec::new();
    if stories.contains(&Story::Body) {
        parts.push((Story::Body, main.clone()));
    }
    if let Some(relationships) = &main_relationships {
        for (story, role) in [(Story::Headers, "header"), (Story::Footers, "footer")] {
            if stories.contains(&story) {
                parts.extend(
                    scan.targets_of(&main, relationships, role)
                        .into_iter()
                        .map(|part| (story, part)),
                );
            }
        }
    } else if stories.iter().any(|story| *story != Story::Body) {
        scan.issue(
            "not_scanned",
            "the scan stopped before the header and footer list",
            Some(&main),
        );
    }

    let mut placements = Vec::new();
    let mut output = OutputBudget::default();
    let mut story_records = Vec::new();
    for (story, part) in parts {
        let mut record = Map::new();
        record.insert("story".to_owned(), json!(story.label()));
        record.insert("part".to_owned(), json!(part));
        let complete = scan_story(
            &mut scan,
            story,
            &part,
            &main,
            main_relationships.as_ref(),
            &mut placements,
            &mut output,
            &mut record,
        )?;
        record.insert("complete".to_owned(), json!(complete));
        story_records.push(Value::Object(record));
    }

    let issues = scan.into_issues();
    Ok(json!({
        "scope": "drawing-placements",
        "units": { "extent": "emu", "offset": "emu" },
        "stories": { "requested": clip(requested, MAX_CHARS), "parts": story_records },
        "limits": { "max_placements": MAX_PLACEMENTS, "max_output_bytes": MAX_OUTPUT_BYTES },
        "placements": placements,
        "complete": issues.is_empty(),
        "issues": issues,
    }))
}

#[allow(clippy::too_many_arguments)]
fn scan_story<R: Read + Seek>(
    scan: &mut PartScan<'_, R>,
    story: Story,
    part: &str,
    main: &str,
    main_relationships: Option<&RelationshipMap>,
    placements: &mut Vec<Value>,
    output: &mut OutputBudget,
    record: &mut Map<String, Value>,
) -> Result<bool> {
    record.insert("placement_count".to_owned(), json!(0));
    record.insert("vml_count".to_owned(), json!(0));
    if let Some(message) = scan.time_left() {
        scan.stop(message);
    }
    let xml = match scan.read_part(part, true)? {
        PartRead::Text(xml) => xml,
        PartRead::Missing => {
            scan.issue(
                "missing_part",
                "the story part is not in the package",
                Some(part),
            );
            return Ok(false);
        }
        PartRead::Stopped => {
            scan.issue(
                "not_scanned",
                "the scan stopped before this story",
                Some(part),
            );
            return Ok(false);
        }
    };
    let relationships = if part == main {
        main_relationships.cloned()
    } else {
        scan.relationships(part)?
    };
    let Some(relationships) = relationships else {
        scan.issue(
            "not_scanned",
            "the scan stopped before this story's relationships",
            Some(part),
        );
        return Ok(false);
    };
    let context = scan.context;
    let extracted = match extract(
        &xml,
        &mut || time_left(context),
        &|ns, name| ns == Ns::W && name == "drawing",
        &|ns, name| ns == Ns::W && matches!(name, "pict" | "object"),
    ) {
        Ok(extracted) => extracted,
        Err(error) => {
            scan.issue(error.code(), error.message(), Some(part));
            return Ok(false);
        }
    };
    drop(xml);

    let mut complete = true;
    match extracted.stopped {
        Some(TreeError::Budget(message)) => {
            scan.stop(message);
            scan.issue(
                "not_scanned",
                "the time budget ran out while this story was read; earlier drawings are listed",
                Some(part),
            );
            complete = false;
        }
        Some(error) => {
            scan.issue(error.code(), error.message(), Some(part));
            complete = false;
        }
        None => {}
    }
    // Drawings nest: a text box can hold a picture. Each is its own placement.
    let mut flat: Vec<(&Node, Option<usize>)> = Vec::new();
    let mut vml = extracted.counted.values().sum::<usize>();
    for drawing in &extracted.elements {
        flat.push((drawing, None));
        let container = flat.len() - 1;
        nested(drawing, container, 0, &mut flat, &mut vml);
    }
    record.insert("vml_count".to_owned(), json!(vml));
    if vml > 0 {
        scan.issue(
            "unsupported_representation",
            format!("{vml} legacy VML drawing(s) (w:pict, w:object) are not listed"),
            Some(part),
        );
        complete = false;
    }
    let mut count = 0usize;
    for (index, (drawing, container)) in flat.iter().enumerate() {
        if placements.len() >= MAX_PLACEMENTS {
            scan.issue(
                "placement_limit",
                format!("the inventory stops at {MAX_PLACEMENTS} placements"),
                Some(part),
            );
            scan.stopped = true;
            complete = false;
            break;
        }
        let container_key = container.map(|container| format!("{part}#{}", container + 1));
        let value = placement(
            scan,
            story,
            part,
            index + 1,
            drawing,
            container_key,
            &relationships,
        );
        if !output.admit(&value) {
            scan.issue(
                "output_limit",
                format!("the inventory stops at {MAX_OUTPUT_BYTES} bytes of output"),
                Some(part),
            );
            scan.stopped = true;
            complete = false;
            break;
        }
        placements.push(value);
        count += 1;
    }
    record.insert("placement_count".to_owned(), json!(count));
    Ok(complete)
}

/// Drawings inside `drawing` (for example a picture in a text box), in
/// document order, and legacy VML found there. Only the branch of a
/// markup-compatibility block that [`alternate_branch`] picks is searched.
fn nested<'a>(
    node: &'a Node,
    container: usize,
    depth: usize,
    flat: &mut Vec<(&'a Node, Option<usize>)>,
    vml: &mut usize,
) {
    if depth >= MAX_NESTING {
        return;
    }
    for child in &node.children {
        if child.is(Ns::Mc, "AlternateContent") {
            if let Some(branch) = alternate_branch(child) {
                nested(branch, container, depth + 1, flat, vml);
            }
        } else if child.is(Ns::W, "drawing") {
            flat.push((child, Some(container)));
            let inner = flat.len() - 1;
            nested(child, inner, depth + 1, flat, vml);
        } else {
            if child.ns == Ns::W && matches!(child.name.as_str(), "pict" | "object") {
                *vml += 1;
            }
            nested(child, container, depth + 1, flat, vml);
        }
    }
}

fn placement<R: Read + Seek>(
    scan: &PartScan<'_, R>,
    story: Story,
    part: &str,
    ordinal: usize,
    drawing: &Node,
    container_key: Option<String>,
    relationships: &RelationshipMap,
) -> Value {
    let inline = drawing.child(Ns::Wp, "inline");
    let anchor = drawing.child(Ns::Wp, "anchor");
    let frame = inline.or(anchor);
    let (native_id, name, hidden) = identity(frame.and_then(|frame| frame.child(Ns::Wp, "docPr")));
    let graphic = frame.and_then(graphic_uri);
    let kind = graphic_kind(graphic);
    let mut record = Map::new();
    record.insert("key".to_owned(), json!(format!("{part}#{ordinal}")));
    record.insert("container_key".to_owned(), json!(container_key));
    record.insert("story".to_owned(), json!(story.label()));
    record.insert("part".to_owned(), json!(part));
    record.insert("ordinal".to_owned(), json!(ordinal));
    record.insert("native_id".to_owned(), json!(native_id));
    record.insert("name".to_owned(), json!(name));
    record.insert("hidden".to_owned(), json!(hidden));
    record.insert(
        "has_description".to_owned(),
        json!(
            frame
                .and_then(|frame| frame.child(Ns::Wp, "docPr"))
                .and_then(|properties| properties.attr("descr"))
                .is_some_and(|description| !description.trim().is_empty())
        ),
    );
    record.insert(
        "placement".to_owned(),
        json!(match (inline, anchor) {
            (Some(_), _) => "inline",
            (None, Some(_)) => "floating",
            _ => "unknown",
        }),
    );
    record.insert("kind".to_owned(), json!(kind));
    if kind == "unknown"
        && let Some(uri) = graphic
    {
        record.insert("graphic_uri".to_owned(), json!(clip(uri, MAX_CHARS)));
    }
    record.insert(
        "extent".to_owned(),
        frame
            .and_then(|frame| frame.child(Ns::Wp, "extent"))
            .and_then(|extent| {
                Some(json!({
                    "width": integer(extent.attr("cx"))?,
                    "height": integer(extent.attr("cy"))?,
                }))
            })
            .unwrap_or(Value::Null),
    );
    record.insert("floating".to_owned(), anchor.map_or(Value::Null, floating));
    // Nested drawings report their own references.
    let (references, truncated) =
        scan.references_excluding(drawing, part, relationships, &|node| {
            node.is(Ns::W, "drawing")
        });
    record.insert("refs".to_owned(), Value::Array(references));
    if truncated {
        record.insert("refs_truncated".to_owned(), json!(true));
    }
    Value::Object(record)
}

/// The declared position of a floating drawing, relative to what its
/// `relativeFrom` names. Nothing is laid out.
fn floating(anchor: &Node) -> Value {
    let axis = |name: &str| {
        anchor.child(Ns::Wp, name).map_or(Value::Null, |position| {
            json!({
                "relative_from": position.attr("relativeFrom").map(|value| clip(value, MAX_CHARS)),
                "offset": position.child(Ns::Wp, "posOffset").and_then(|offset| offset.text.trim().parse::<i64>().ok()),
                "align": position.child(Ns::Wp, "align").map(|align| clip(align.text.trim(), MAX_CHARS)),
            })
        })
    };
    let wrap = anchor
        .children
        .iter()
        .find(|child| child.ns == Ns::Wp && child.name.starts_with("wrap"))
        .map(|wrap| match wrap.name.as_str() {
            "wrapSquare" => "square",
            "wrapTight" => "tight",
            "wrapThrough" => "through",
            "wrapTopAndBottom" => "top_and_bottom",
            "wrapNone" => "none",
            _ => "unknown",
        });
    let boolean = |name: &str| anchor.attr(name).map(is_true);
    json!({
        "horizontal": axis("positionH"),
        "vertical": axis("positionV"),
        "simple_position": if anchor.attr("simplePos").is_some_and(is_true) {
            anchor.child(Ns::Wp, "simplePos").and_then(|position| {
                Some(json!({ "x": integer(position.attr("x"))?, "y": integer(position.attr("y"))? }))
            })
        } else {
            None
        },
        "behind_text": boolean("behindDoc"),
        "layer_order": integer(anchor.attr("relativeHeight")),
        "allow_overlap": boolean("allowOverlap"),
        "layout_in_cell": boolean("layoutInCell"),
        "locked": boolean("locked"),
        "wrap": wrap,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stories_parse_lists_aliases_and_all() {
        assert_eq!(parse_stories("body"), Some(BTreeSet::from([Story::Body])));
        assert_eq!(
            parse_stories("body, headers"),
            Some(BTreeSet::from([Story::Body, Story::Headers]))
        );
        assert_eq!(parse_stories("all").unwrap().len(), 3);
        assert_eq!(
            parse_stories("footer"),
            Some(BTreeSet::from([Story::Footers]))
        );
        assert_eq!(parse_stories("pages"), None);
        assert_eq!(parse_stories(""), None);
    }

    #[test]
    fn drawings_inside_text_boxes_are_their_own_placements() {
        let xml = r#"<w:drawing xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><w:txbxContent><w:p><w:r><w:drawing/></w:r></w:p><w:p><w:r><w:pict/></w:r></w:p><mc:AlternateContent><mc:Choice><w:drawing/></mc:Choice><mc:Fallback><w:drawing/><w:pict/></mc:Fallback></mc:AlternateContent></w:txbxContent></w:drawing>"#;
        let outer = deckprobe_format_ooxml::tree::parse_tree(xml, &mut || None).unwrap();
        let mut flat = vec![(&outer, None)];
        let mut vml = 0;
        nested(&outer, 0, 0, &mut flat, &mut vml);
        let containers = flat
            .iter()
            .map(|(_, container)| *container)
            .collect::<Vec<_>>();
        assert_eq!(
            containers,
            [None, Some(0), Some(0)],
            "the fallback copy is skipped"
        );
        assert_eq!(vml, 1, "only the VML outside the fallback counts");
    }

    #[test]
    fn floating_positions_keep_offsets_alignment_and_omitted_flags_apart() {
        let xml = r#"<wp:anchor xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" behindDoc="0" relativeHeight="251659264" simplePos="0"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionH><wp:positionV relativeFrom="margin"><wp:align>top</wp:align></wp:positionV><wp:wrapSquare wrapText="bothSides"/></wp:anchor>"#;
        let anchor = deckprobe_format_ooxml::tree::parse_tree(xml, &mut || None).unwrap();
        let value = floating(&anchor);
        assert_eq!(
            value["horizontal"],
            json!({ "relative_from": "page", "offset": 914400, "align": null })
        );
        assert_eq!(
            value["vertical"],
            json!({ "relative_from": "margin", "offset": null, "align": "top" })
        );
        assert_eq!(value["simple_position"], Value::Null);
        assert_eq!(value["behind_text"], false, "explicit false");
        assert_eq!(value["allow_overlap"], Value::Null, "omitted");
        assert_eq!(value["layer_order"], 251659264);
        assert_eq!(value["wrap"], "square");
    }
}
