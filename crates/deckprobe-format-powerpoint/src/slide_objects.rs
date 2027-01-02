//! Slide inventories: `powerpoint.slide_objects` lists the drawing objects of
//! chosen slides with their identity, hierarchy, placement, and part
//! references (deckflow/deckprobe#16 and #17); `powerpoint.slide_motion`
//! (`slide_motion.rs`) reports their transitions and animations (#18).
//!
//! Both read `ppt/presentation.xml`, its relationships, and the selected
//! slides. The object inventory also reads each slide's relationships, and a
//! slide layout and master (without the master's relationships) only to
//! resolve a placeholder's inherited transform. Media, images, charts and
//! every other referenced part are reported by name and never inflated.

use std::collections::HashMap;
use std::io::{Read, Seek};
use std::rc::Rc;

use deckprobe_core::{DeckProbeError, ProbeContext, ProbeRequest, Result};
use deckprobe_format_ooxml::drawings::{MAX_OUTPUT_BYTES, OutputBudget};
use deckprobe_format_ooxml::tree::{
    Node, Ns, TreeError, alternate_branch, clip, integer, is_false, is_true, parse_projected,
    parse_tree,
};
use deckprobe_format_ooxml::{
    OoxmlSession, Relationship, parse_relationships, relationships_part_name, resolve_part_target,
};
use serde_json::{Map, Value, json};

use crate::slide_motion;

pub const SUMMARY: &str = "powerpoint.slide_summary";
pub const VISIBILITY: &str = "powerpoint.hidden_slide_count";
pub const TARGET: &str = "powerpoint.slide_objects";
pub const SLIDES_OPTION: &str = "powerpoint.slides";
pub const PREVIEW_OPTION: &str = "powerpoint.text_preview_chars";
pub const MAX_PREVIEW_CHARS: usize = 200;
pub const MAX_OBJECTS: usize = 5_000;
pub const MAX_DEPTH: usize = 32;
pub const MAX_NAME_CHARS: usize = 256;
pub const MAX_ISSUES: usize = 100;
const MAX_TEXT_SCAN_CHARS: usize = 4_096;
const TIME_CHECK_INTERVAL: usize = 256;
const PRESENTATION_PART: &str = "ppt/presentation.xml";

/// Which inventory a scan produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Summary,
    Visibility,
    Objects,
    Motion,
}

impl Mode {
    pub fn target(self) -> &'static str {
        match self {
            Self::Summary => SUMMARY,
            Self::Visibility => VISIBILITY,
            Self::Objects => TARGET,
            Self::Motion => slide_motion::TARGET,
        }
    }
}

/// Slides chosen with `powerpoint.slides`, one-based in presentation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    All,
    Range(u32, u32),
}

impl Selection {
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        if value.eq_ignore_ascii_case("all") {
            return Some(Self::All);
        }
        let (start, end) = match value.split_once('-') {
            Some((start, end)) => (
                start.trim().parse::<u32>().ok()?,
                end.trim().parse::<u32>().ok()?,
            ),
            None => {
                let index = value.parse::<u32>().ok()?;
                (index, index)
            }
        };
        (start >= 1 && end >= start).then_some(Self::Range(start, end))
    }

    /// Available indexes, and the requested range beyond the last slide.
    fn resolve(self, slide_count: usize) -> (Vec<usize>, Value) {
        match self {
            Self::All => ((1..=slide_count).collect(), Value::Null),
            Self::Range(start, end) => {
                let (start, end) = (start as usize, end as usize);
                let available = (start..=end.min(slide_count)).collect::<Vec<_>>();
                let unavailable = if end > slide_count {
                    json!({ "from": start.max(slide_count + 1), "to": end })
                } else {
                    Value::Null
                };
                (available, unavailable)
            }
        }
    }
}

pub fn parse_preview_chars(value: &str) -> Option<usize> {
    value
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|chars| *chars <= MAX_PREVIEW_CHARS)
}

/// A slide-scoped object key: `<part>#<cNvPr id>`. `%`, `#` and `~` in an ID
/// are percent-encoded so an invalid ID cannot collide with a duplicate key.
pub(crate) fn object_key(part: &str, shape_id: &str) -> String {
    let mut escaped = String::with_capacity(shape_id.len());
    for character in clip(shape_id, MAX_NAME_CHARS).chars() {
        match character {
            '%' => escaped.push_str("%25"),
            '#' => escaped.push_str("%23"),
            '~' => escaped.push_str("%7E"),
            other => escaped.push(other),
        }
    }
    format!("{part}#{escaped}")
}

/// Runs an inventory for `request`. A limit or the probe budget ends the
/// scan; the slides already read are returned and the rest are marked.
pub fn inventory<R: Read + Seek>(
    session: &mut OoxmlSession<R>,
    context: &ProbeContext,
    request: &ProbeRequest,
    mode: Mode,
) -> Result<Value> {
    let target = mode.target();
    let requested = if mode == Mode::Visibility {
        "all"
    } else {
        request.format_options.get(SLIDES_OPTION).ok_or_else(|| {
        DeckProbeError::InvalidRequest(format!(
            "{target} reads only the slides you choose: add -O slides=N, -O slides=N-M or -O slides=all"
        ))
    })?.as_str()
    };
    let selection = Selection::parse(requested).ok_or_else(|| {
        DeckProbeError::InvalidRequest(format!("invalid {SLIDES_OPTION}: {requested}"))
    })?;
    let preview_chars = match mode {
        Mode::Objects => request
            .format_options
            .get(PREVIEW_OPTION)
            .and_then(|value| parse_preview_chars(value))
            .unwrap_or(0),
        Mode::Motion | Mode::Visibility | Mode::Summary => 0,
    };

    let mut scan = Scan {
        session,
        context,
        mode,
        issues: Vec::new(),
        issues_dropped: false,
        stopped: false,
        object_count: 0,
        preview_chars,
        templates: HashMap::new(),
        output: OutputBudget::default(),
    };

    // Document problems become issues; only an invalid request fails the probe.
    let presentation = match scan.read_part(PRESENTATION_PART, None)? {
        PartRead::Text(xml) => xml,
        PartRead::Missing => {
            scan.issue(
                "missing_part",
                "the presentation part is missing or unreadable",
                None,
                Some(PRESENTATION_PART),
            );
            return Ok(scan.finish(requested, None, 0, Vec::new(), Value::Null, Vec::new()));
        }
        PartRead::Stopped => {
            return Ok(scan.finish(requested, None, 0, Vec::new(), Value::Null, Vec::new()));
        }
    };
    let presentation =
        match super::presentation_tree(&presentation, true, &mut || time_left(context)) {
            Ok((tree, _)) => tree,
            Err(TreeError::Budget(message)) => {
                scan.stop(message);
                return Ok(scan.finish(requested, None, 0, Vec::new(), Value::Null, Vec::new()));
            }
            Err(error) => {
                scan.issue(error.code(), error.message(), None, Some(PRESENTATION_PART));
                return Ok(scan.finish(requested, None, 0, Vec::new(), Value::Null, Vec::new()));
            }
        };
    if !presentation.is(Ns::P, "presentation") {
        return Err(DeckProbeError::MalformedInput(
            "expected presentation root".into(),
        ));
    }
    let presentation_rels = relationship_map(
        scan.relationships(PRESENTATION_PART, None, true)?
            .unwrap_or_default(),
    );
    let slide_ids = presentation
        .child(Ns::P, "sldIdLst")
        .map(|list| {
            list.children
                .iter()
                .filter(|node| node.is(Ns::P, "sldId"))
                .map(|node| {
                    (
                        node.attr("id").map(|id| clip(id, MAX_NAME_CHARS)),
                        node.attr_ns(Ns::R, "id").map(str::to_owned),
                    )
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let slide_size = presentation.child(Ns::P, "sldSz").and_then(|size| {
        Some(json!({
            "width": integer(size.attr("cx"))?,
            "height": integer(size.attr("cy"))?,
        }))
    });
    drop(presentation);

    let (indexes, unavailable) = selection.resolve(slide_ids.len());
    let mut slides = Vec::new();
    for index in &indexes {
        let (slide_id, relationship_id) = &slide_ids[index - 1];
        if !scan.stopped
            && let Some(message) = time_left(context)
        {
            scan.stop(message);
        }
        let mut record = Map::new();
        record.insert("index".to_owned(), json!(index));
        record.insert("slide_id".to_owned(), json!(slide_id));
        if scan.stopped {
            scan.issue(
                "not_scanned",
                "the scan stopped before this slide",
                Some(*index),
                None,
            );
            slides.push(scan.empty_slide(record, None));
            continue;
        }
        slides.push(scan.slide(
            record,
            *index,
            relationship_id.as_deref(),
            &presentation_rels,
        )?);
    }
    Ok(scan.finish(
        requested,
        slide_size,
        slide_ids.len(),
        indexes,
        unavailable,
        slides,
    ))
}

/// The budget failure message once the probe's time is spent.
fn time_left(context: &ProbeContext) -> Option<String> {
    match context.check_time() {
        Err(DeckProbeError::BudgetExceeded(message)) => Some(message),
        _ => None,
    }
}

enum PartRead {
    Text(std::sync::Arc<String>),
    Missing,
    Stopped,
}

#[derive(Debug, Clone, Copy)]
struct Transform {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    rotation: f64,
    flip_horizontal: bool,
    flip_vertical: bool,
}

/// The placeholders of a slide layout or master, indexed as PowerPoint
/// matches them, and the master a layout uses. The first placeholder wins
/// when several share an index or type.
#[derive(Debug, Default)]
struct Template {
    by_index: HashMap<u32, Option<Transform>>,
    by_type: HashMap<String, Option<Transform>>,
    by_family: HashMap<&'static str, Option<Transform>>,
    master: Option<String>,
}

impl Template {
    fn add(&mut self, kind: &str, index: Option<u32>, transform: Option<Transform>) {
        if let Some(index) = index {
            self.by_index.entry(index).or_insert(transform);
        }
        self.by_type.entry(kind.to_owned()).or_insert(transform);
        self.by_family.entry(family(kind)).or_insert(transform);
    }
}

struct Placeholder {
    kind: String,
    index: Option<u32>,
}

/// The master-level placeholder type a slide or layout placeholder maps to.
fn family(kind: &str) -> &'static str {
    match kind {
        "title" | "ctrTitle" => "title",
        "dt" => "dt",
        "ftr" => "ftr",
        "sldNum" => "sldNum",
        "hdr" => "hdr",
        _ => "body",
    }
}

/// PowerPoint matches a slide placeholder to its layout by index, then by
/// type, and to the master by type family.
fn match_placeholder(
    template: &Template,
    placeholder: &Placeholder,
    master: bool,
) -> Option<Transform> {
    if master {
        return template
            .by_family
            .get(family(&placeholder.kind))
            .copied()
            .flatten();
    }
    if let Some(index) = placeholder.index
        && let Some(found) = template.by_index.get(&index)
    {
        return *found;
    }
    template.by_type.get(&placeholder.kind).copied().flatten()
}

struct Scan<'a, R: Read + Seek> {
    session: &'a mut OoxmlSession<R>,
    context: &'a ProbeContext,
    mode: Mode,
    issues: Vec<Value>,
    issues_dropped: bool,
    stopped: bool,
    object_count: usize,
    preview_chars: usize,
    /// Layouts and masters read for placeholder inheritance; `None` when unreadable.
    templates: HashMap<String, Option<Rc<Template>>>,
    /// Serialized size of the records returned so far.
    output: OutputBudget,
}

/// Per-slide state for keys and document order.
struct SlideState<'s> {
    index: usize,
    part: &'s str,
    relationships: &'s HashMap<String, Relationship>,
    layout: Option<String>,
    seen_ids: HashMap<String, u32>,
    ordinal: u32,
    counts: std::collections::BTreeMap<String, usize>,
    objects: Vec<Value>,
    complete: bool,
}

/// Relationships by ID; the first one wins when an ID repeats.
fn relationship_map(relationships: Vec<Relationship>) -> HashMap<String, Relationship> {
    let mut map = HashMap::with_capacity(relationships.len());
    for relationship in relationships {
        map.entry(relationship.id.clone()).or_insert(relationship);
    }
    map
}

impl<R: Read + Seek> Scan<'_, R> {
    fn issue(
        &mut self,
        code: &str,
        message: impl Into<String>,
        slide: Option<usize>,
        part: Option<&str>,
    ) {
        if self.issues.len() >= MAX_ISSUES {
            if !self.issues_dropped {
                self.issues_dropped = true;
                self.issues.push(json!({
                    "code": "issue_limit",
                    "message": format!("only the first {MAX_ISSUES} issues are listed"),
                }));
            }
            return;
        }
        let mut issue = Map::new();
        issue.insert("code".to_owned(), json!(code));
        issue.insert(
            "message".to_owned(),
            json!(clip(&message.into(), MAX_NAME_CHARS)),
        );
        if let Some(slide) = slide {
            issue.insert("slide_index".to_owned(), json!(slide));
        }
        if let Some(part) = part {
            issue.insert("part".to_owned(), json!(clip(part, MAX_NAME_CHARS)));
        }
        self.issues.push(Value::Object(issue));
    }

    fn stop(&mut self, message: String) {
        if !self.stopped {
            self.stopped = true;
            self.issue("budget_exceeded", message, None, None);
        }
    }

    /// The stored spelling of a part name, so keys follow the package.
    fn canonical(&self, name: &str) -> String {
        self.session
            .stored_name(name)
            .map(str::to_owned)
            .unwrap_or_else(|| clip(name, 2_048))
    }

    fn read_part(&mut self, name: &str, slide: Option<usize>) -> Result<PartRead> {
        if self.stopped {
            return Ok(PartRead::Stopped);
        }
        let Some(stored) = self.session.stored_name(name).map(str::to_owned) else {
            return Ok(PartRead::Missing);
        };
        match self.session.read_shared(self.context, &stored) {
            Ok(Some(text)) => Ok(PartRead::Text(text)),
            Ok(None) => Ok(PartRead::Missing),
            Err(DeckProbeError::BudgetExceeded(message)) => {
                self.stop(message);
                Ok(PartRead::Stopped)
            }
            Err(DeckProbeError::MalformedInput(message)) => {
                if slide.is_some() {
                    self.issue("unreadable_part", message, slide, Some(name));
                }
                Ok(PartRead::Missing)
            }
            Err(error) => Err(error),
        }
    }

    /// A part's relationships; empty when it has none, `None` when the scan
    /// stopped before they could be read. Problems become issues only when
    /// `coverage` says they cost the inventory something.
    fn relationships(
        &mut self,
        part: &str,
        slide: Option<usize>,
        coverage: bool,
    ) -> Result<Option<Vec<Relationship>>> {
        let name = relationships_part_name(part);
        let reported = if coverage { slide } else { None };
        Ok(match self.read_part(&name, reported)? {
            PartRead::Text(xml) => Some(match parse_relationships(&xml, &name) {
                Ok(relationships) => relationships,
                Err(error) => {
                    if coverage {
                        self.issue(
                            "malformed_xml",
                            error.to_string(),
                            slide,
                            Some(name.as_str()),
                        );
                    }
                    Vec::new()
                }
            }),
            PartRead::Missing => Some(Vec::new()),
            PartRead::Stopped => None,
        })
    }

    fn empty_slide(&self, mut record: Map<String, Value>, part: Option<&str>) -> Value {
        record.insert("part".to_owned(), json!(part));
        record.insert("hidden".to_owned(), Value::Null);
        match self.mode {
            Mode::Summary | Mode::Visibility => {}
            Mode::Objects => {
                record.insert("layout_part".to_owned(), Value::Null);
                record.insert("object_count".to_owned(), json!(0));
                record.insert("objects".to_owned(), json!([]));
            }
            Mode::Motion => {
                record.insert("transition".to_owned(), Value::Null);
                record.insert("timing".to_owned(), Value::Null);
                record.insert("builds".to_owned(), json!([]));
                record.insert("static".to_owned(), json!(false));
            }
        }
        record.insert("complete".to_owned(), json!(false));
        Value::Object(record)
    }

    fn slide(
        &mut self,
        record: Map<String, Value>,
        index: usize,
        relationship_id: Option<&str>,
        presentation_rels: &HashMap<String, Relationship>,
    ) -> Result<Value> {
        let relationship = relationship_id
            .and_then(|id| presentation_rels.get(id))
            .filter(|relationship| !relationship.external && relationship.role() == "slide");
        let Some(relationship) = relationship else {
            self.issue(
                "missing_relationship",
                format!("slide {index} has no internal relationship for {relationship_id:?}"),
                Some(index),
                Some(PRESENTATION_PART),
            );
            return Ok(self.empty_slide(record, None));
        };
        let part = self.canonical(&resolve_part_target(
            PRESENTATION_PART,
            &relationship.target,
        ));
        let xml = match self.read_part(&part, Some(index))? {
            PartRead::Text(xml) => xml,
            PartRead::Missing => {
                self.issue(
                    "missing_slide_part",
                    "the slide part is not in the package",
                    Some(index),
                    Some(part.as_str()),
                );
                return Ok(self.empty_slide(record, Some(&part)));
            }
            PartRead::Stopped => {
                self.issue(
                    "not_scanned",
                    "the scan stopped before this slide",
                    Some(index),
                    Some(part.as_str()),
                );
                return Ok(self.empty_slide(record, Some(&part)));
            }
        };
        let context = self.context;
        // Visibility uses the root only. Summary needs object kinds and
        // media markers, but never rich text, transforms or animation data.
        let parsed = match self.mode {
            Mode::Visibility => parse_projected(&xml, &mut || time_left(context), |_, _, _| false),
            Mode::Summary => {
                parse_projected(&xml, &mut || time_left(context), |parents, ns, name| {
                    if parents.len() == 1 {
                        return ns == Ns::P && name == b"cSld";
                    }
                    if parents.last().is_some_and(|n| n.is(Ns::A, "graphicData")) {
                        return false;
                    }
                    !(ns == Ns::P
                        && matches!(
                            name,
                            b"txBody" | b"spPr" | b"grpSpPr" | b"blipFill" | b"style"
                        ))
                })
            }
            Mode::Objects | Mode::Motion => parse_tree(&xml, &mut || time_left(context)),
        };
        let tree = match parsed {
            Ok(tree) => tree,
            Err(TreeError::Budget(message)) => {
                self.stop(message);
                self.issue(
                    "not_scanned",
                    "the time budget ran out while this slide was parsed",
                    Some(index),
                    Some(part.as_str()),
                );
                return Ok(self.empty_slide(record, Some(&part)));
            }
            Err(error) => {
                self.issue(
                    error.code(),
                    error.message(),
                    Some(index),
                    Some(part.as_str()),
                );
                return Ok(self.empty_slide(record, Some(&part)));
            }
        };
        drop(xml);
        if !tree.is(Ns::P, "sld")
            || tree
                .attr("show")
                .is_some_and(|v| !is_true(v) && !is_false(v))
        {
            self.issue(
                "invalid_slide",
                "invalid slide root or visibility",
                Some(index),
                Some(&part),
            );
            return Ok(self.empty_slide(record, Some(&part)));
        }
        let mut record = record;
        record.insert("part".to_owned(), json!(part));
        record.insert(
            "hidden".to_owned(),
            json!(tree.attr("show").is_some_and(is_false)),
        );

        if self.mode == Mode::Visibility {
            record.insert("complete".into(), json!(true));
            return Ok(Value::Object(record));
        }
        if self.mode == Mode::Motion {
            let mut issues = Vec::new();
            let complete = slide_motion::analyze(
                &tree,
                &part,
                &mut record,
                &mut self.output,
                &mut |code, message| issues.push((code.to_owned(), message)),
            );
            for (code, message) in issues {
                if code == "output_limit" {
                    // Later slides are not read once the output budget is spent.
                    self.stopped = true;
                }
                self.issue(&code, message, Some(index), Some(part.as_str()));
            }
            record.insert("complete".to_owned(), json!(complete));
            return Ok(Value::Object(record));
        }

        let rels = if self.mode == Mode::Summary {
            Some(Vec::new())
        } else {
            self.relationships(&part, Some(index), true)?
        };
        let Some(relationships) = rels else {
            self.issue(
                "not_scanned",
                "the scan stopped before the slide's relationships",
                Some(index),
                Some(part.as_str()),
            );
            return Ok(self.empty_slide(record, Some(&part)));
        };
        let relationships = relationship_map(relationships);
        let layout = relationships
            .values()
            .filter(|relationship| relationship.role() == "slideLayout" && !relationship.external)
            .map(|relationship| self.canonical(&resolve_part_target(&part, &relationship.target)))
            .min();
        record.insert("layout_part".to_owned(), json!(layout));

        let mut state = SlideState {
            index,
            part: &part,
            relationships: &relationships,
            layout,
            seen_ids: HashMap::new(),
            ordinal: 0,
            counts: Default::default(),
            objects: Vec::new(),
            complete: true,
        };
        if let Some(tree_root) = tree
            .child(Ns::P, "cSld")
            .and_then(|common| common.child(Ns::P, "spTree"))
        {
            self.walk(&mut state, tree_root, None, 0)?;
        } else {
            self.issue(
                "missing_shape_tree",
                "no slide shape tree",
                Some(index),
                Some(&part),
            );
            state.complete = false;
        }
        if self.mode == Mode::Summary {
            record.remove("layout_part");
            record.insert("complete".into(), json!(state.complete));
            if state.complete {
                insert_counts(&mut record, &state.counts);
            }
            return Ok(Value::Object(record));
        }
        let complete = state.complete;
        let objects = state.objects;
        record.insert("object_count".to_owned(), json!(objects.len()));
        record.insert("objects".to_owned(), Value::Array(objects));
        record.insert("complete".to_owned(), json!(complete));
        Ok(Value::Object(record))
    }

    fn walk(
        &mut self,
        state: &mut SlideState<'_>,
        container: &Node,
        parent_key: Option<&str>,
        depth: usize,
    ) -> Result<()> {
        for (z_order, node) in drawing_children(container).into_iter().enumerate() {
            if self.stopped {
                state.complete = false;
                return Ok(());
            }
            if self.object_count >= MAX_OBJECTS {
                self.issue(
                    "object_limit",
                    format!("the inventory stops at {MAX_OBJECTS} objects"),
                    Some(state.index),
                    Some(state.part),
                );
                // Later slides are not read at all once the limit is reached.
                self.stopped = true;
                state.complete = false;
                return Ok(());
            }
            self.object_count += 1;
            if self.object_count.is_multiple_of(TIME_CHECK_INTERVAL)
                && let Some(message) = time_left(self.context)
            {
                self.stop(message);
                state.complete = false;
                return Ok(());
            }
            let key = if self.mode == Mode::Summary {
                let app = non_visual_properties(node).and_then(|n| n.child_named("nvPr"));
                *state
                    .counts
                    .entry(object_kind(node, app).into())
                    .or_default() += 1;
                String::new()
            } else {
                self.object(state, node, parent_key, depth, z_order)?
            };
            if node.is(Ns::P, "grpSp") {
                if depth + 1 >= MAX_DEPTH {
                    if !drawing_children(node).is_empty() {
                        self.issue(
                            "depth_limit",
                            format!("groups nested deeper than {MAX_DEPTH} levels are not listed"),
                            Some(state.index),
                            Some(state.part),
                        );
                        state.complete = false;
                    }
                } else {
                    self.walk(state, node, Some(&key), depth + 1)?;
                }
            }
        }
        Ok(())
    }

    fn object(
        &mut self,
        state: &mut SlideState<'_>,
        node: &Node,
        parent_key: Option<&str>,
        depth: usize,
        z_order: usize,
    ) -> Result<String> {
        let properties = non_visual_properties(node);
        let common = properties.and_then(|properties| properties.child_named("cNvPr"));
        let shape_id = common
            .and_then(|common| common.attr("id"))
            .map(str::to_owned);
        let application = properties.and_then(|properties| properties.child_named("nvPr"));
        let placeholder = application
            .and_then(|application| application.child(Ns::P, "ph"))
            .map(|placeholder| Placeholder {
                kind: placeholder.attr("type").unwrap_or("obj").to_owned(),
                index: placeholder.attr("idx").and_then(|index| index.parse().ok()),
            });

        state.ordinal += 1;
        let mut record = Map::new();
        let key = match &shape_id {
            Some(id) => {
                let seen = state.seen_ids.entry(clip(id, MAX_NAME_CHARS)).or_insert(0);
                *seen += 1;
                if *seen == 1 {
                    object_key(state.part, id)
                } else {
                    record.insert("duplicate_id".to_owned(), json!(true));
                    format!("{}~{seen}", object_key(state.part, id))
                }
            }
            None => {
                record.insert("missing_id".to_owned(), json!(true));
                format!("{}#~{}", state.part, state.ordinal)
            }
        };
        let kind = object_kind(node, application);
        record.insert("key".to_owned(), json!(key));
        record.insert(
            "shape_id".to_owned(),
            json!(shape_id.as_deref().map(|id| clip(id, MAX_NAME_CHARS))),
        );
        record.insert(
            "name".to_owned(),
            json!(
                common
                    .and_then(|common| common.attr("name"))
                    .map(|name| clip(name, MAX_NAME_CHARS))
            ),
        );
        record.insert("kind".to_owned(), json!(kind));
        record.insert("parent_key".to_owned(), json!(parent_key));
        record.insert("z_order".to_owned(), json!(z_order));
        record.insert("depth".to_owned(), json!(depth));
        record.insert(
            "hidden".to_owned(),
            json!(
                common
                    .and_then(|common| common.attr("hidden"))
                    .is_some_and(is_true)
            ),
        );
        record.insert(
            "placeholder".to_owned(),
            placeholder.as_ref().map_or(Value::Null, |placeholder| {
                json!({
                    "type": clip(&placeholder.kind, MAX_NAME_CHARS),
                    "index": placeholder.index,
                })
            }),
        );
        if kind == "unknown" {
            if let Some(uri) = graphic_uri(node) {
                record.insert("graphic_uri".to_owned(), json!(clip(uri, MAX_NAME_CHARS)));
            } else {
                record.insert(
                    "element".to_owned(),
                    json!(clip(&node.name, MAX_NAME_CHARS)),
                );
            }
        }

        let space = if depth == 0 { "slide" } else { "group" };
        let transform_node = transform_node(node);
        let own_transform = transform_node.and_then(transform);
        match (transform_node, own_transform) {
            (Some(_), Some(transform)) => {
                record.insert("geometry".to_owned(), geometry(&transform, space, "slide"));
            }
            (Some(_), None) => {
                record.insert("geometry".to_owned(), Value::Null);
                record.insert(
                    "geometry_unresolved".to_owned(),
                    json!("the transform has no valid a:off and a:ext"),
                );
            }
            (None, _) => {
                let inherited = match &placeholder {
                    Some(placeholder) => self.inherited(state, placeholder)?,
                    None => Err("the slide XML declares no transform for this object".to_owned()),
                };
                match inherited {
                    Ok((transform, source)) => {
                        record.insert("geometry".to_owned(), geometry(&transform, "slide", source));
                    }
                    Err(reason) => {
                        record.insert("geometry".to_owned(), Value::Null);
                        record.insert(
                            "geometry_unresolved".to_owned(),
                            json!(clip(&reason, MAX_NAME_CHARS)),
                        );
                    }
                }
            }
        }
        if node.is(Ns::P, "grpSp")
            && let (Some(xfrm), Some(own)) = (transform_node, own_transform)
        {
            // Without a:chOff and a:chExt the child space is the group's own box.
            let explicit = match (xfrm.child(Ns::A, "chOff"), xfrm.child(Ns::A, "chExt")) {
                (Some(offset), Some(extent)) => (|| {
                    Some(json!({
                        "x": integer(offset.attr("x"))?,
                        "y": integer(offset.attr("y"))?,
                        "width": integer(extent.attr("cx"))?,
                        "height": integer(extent.attr("cy"))?,
                    }))
                })(),
                _ => None,
            };
            record.insert(
                "child_space".to_owned(),
                explicit.unwrap_or_else(
                    || json!({ "x": own.x, "y": own.y, "width": own.width, "height": own.height }),
                ),
            );
        }

        let mut text = TextCollector::default();
        text.collect(node, true);
        let has_text = text
            .value
            .chars()
            .any(|character| !character.is_whitespace());
        record.insert("has_text".to_owned(), json!(has_text));
        if self.preview_chars > 0 && has_text {
            let trimmed = text.value.trim();
            let preview = clip(trimmed, self.preview_chars);
            let truncated = preview.len() < trimmed.len();
            record.insert("text_preview".to_owned(), json!(preview));
            record.insert("text_truncated".to_owned(), json!(truncated));
        }

        let mut references = Vec::new();
        let truncated = collect_references(node, &mut references);
        let refs = references
            .iter()
            .map(|(attribute, id)| self.reference(state, attribute, id))
            .collect::<Vec<_>>();
        record.insert("refs".to_owned(), Value::Array(refs));
        if truncated {
            record.insert("refs_truncated".to_owned(), json!(true));
        }

        let record = Value::Object(record);
        if self.output.admit(&record) {
            state.objects.push(record);
        } else {
            self.issue(
                "output_limit",
                format!("the inventory stops at {MAX_OUTPUT_BYTES} bytes of output"),
                Some(state.index),
                Some(state.part),
            );
            self.stopped = true;
            state.complete = false;
        }
        Ok(key)
    }

    fn reference(&self, state: &SlideState<'_>, attribute: &str, id: &str) -> Value {
        let attribute = clip(attribute, MAX_NAME_CHARS);
        let shown = clip(id, MAX_NAME_CHARS);
        match state.relationships.get(id) {
            None => json!({
                "rel_id": shown,
                "attribute": attribute,
                "role": null,
                "part": null,
                "target": null,
                "external": false,
                "missing": true,
            }),
            Some(relationship) if relationship.external => json!({
                "rel_id": shown,
                "attribute": attribute,
                "role": clip(relationship.role(), MAX_NAME_CHARS),
                "part": null,
                "target": clip(&relationship.target, 2_048),
                "external": true,
                "missing": false,
            }),
            Some(relationship) => {
                let part = resolve_part_target(state.part, &relationship.target);
                let missing = self.session.stored_name(&part).is_none();
                json!({
                    "rel_id": shown,
                    "attribute": attribute,
                    "role": clip(relationship.role(), MAX_NAME_CHARS),
                    "part": self.canonical(&part),
                    "target": null,
                    "external": false,
                    "missing": missing,
                })
            }
        }
    }

    /// The transform a placeholder inherits from its layout, then its master.
    fn inherited(
        &mut self,
        state: &mut SlideState<'_>,
        placeholder: &Placeholder,
    ) -> Result<std::result::Result<(Transform, &'static str), String>> {
        let Some(layout_part) = state.layout.clone() else {
            return Ok(Err(
                "the placeholder has no transform and the slide has no layout".to_owned(),
            ));
        };
        let Some(layout) = self.template(&layout_part, state, false)? else {
            return Ok(Err(format!(
                "the placeholder has no transform and {layout_part} could not be read"
            )));
        };
        if let Some(transform) = match_placeholder(&layout, placeholder, false) {
            return Ok(Ok((transform, "layout")));
        }
        let Some(master_part) = layout.master.clone() else {
            return Ok(Err(
                "no transform on the slide or its layout, and the layout has no master".to_owned(),
            ));
        };
        let Some(master) = self.template(&master_part, state, true)? else {
            return Ok(Err(format!(
                "no transform on the slide or its layout, and {master_part} could not be read"
            )));
        };
        Ok(match match_placeholder(&master, placeholder, true) {
            Some(transform) => Ok((transform, "master")),
            None => Err(
                "no transform for this placeholder on the slide, its layout, or its master"
                    .to_owned(),
            ),
        })
    }

    /// A layout (with its master's name) or a master. Problems leave
    /// placeholders unresolved with a reason; they are not coverage issues.
    fn template(
        &mut self,
        part: &str,
        state: &mut SlideState<'_>,
        master: bool,
    ) -> Result<Option<Rc<Template>>> {
        if let Some(template) = self.templates.get(part) {
            return Ok(template.clone());
        }
        let context = self.context;
        let template = match self.read_part(part, None)? {
            PartRead::Text(xml) => match parse_tree(&xml, &mut || time_left(context)) {
                Ok(tree) => {
                    let mut template = Template::default();
                    if let Some(tree_root) = tree
                        .child(Ns::P, "cSld")
                        .and_then(|common| common.child(Ns::P, "spTree"))
                    {
                        collect_placeholders(tree_root, 0, &mut template);
                    }
                    if !master {
                        match self.relationships(part, None, false)? {
                            Some(relationships) => {
                                template.master = relationships
                                    .iter()
                                    .filter(|relationship| {
                                        relationship.role() == "slideMaster"
                                            && !relationship.external
                                    })
                                    .map(|relationship| {
                                        self.canonical(&resolve_part_target(
                                            part,
                                            &relationship.target,
                                        ))
                                    })
                                    .min();
                            }
                            None => state.complete = false,
                        }
                    }
                    Some(Rc::new(template))
                }
                Err(TreeError::Budget(message)) => {
                    self.stop(message);
                    state.complete = false;
                    None
                }
                Err(_) => None,
            },
            PartRead::Missing => None,
            PartRead::Stopped => {
                state.complete = false;
                None
            }
        };
        self.templates.insert(part.to_owned(), template.clone());
        Ok(template)
    }

    fn finish(
        self,
        requested: &str,
        slide_size: Option<Value>,
        slide_count: usize,
        indexes: Vec<usize>,
        unavailable: Value,
        slides: Vec<Value>,
    ) -> Value {
        let complete = self.issues.is_empty();
        let mut value = Map::new();
        value.insert("scope".to_owned(), json!("slide-local"));
        if self.mode == Mode::Objects {
            value.insert(
                "units".to_owned(),
                json!({ "position": "emu", "rotation": "degrees_clockwise" }),
            );
            value.insert("slide_size".to_owned(), json!(slide_size));
        }
        value.insert("slide_count".to_owned(), json!(slide_count));
        value.insert(
            "selection".to_owned(),
            json!({
                "requested": clip(requested, MAX_NAME_CHARS),
                "indexes": indexes,
                "unavailable": unavailable,
            }),
        );
        value.insert(
            "limits".to_owned(),
            match self.mode {
                Mode::Summary => json!({"max_objects":MAX_OBJECTS,"max_depth":MAX_DEPTH}),
                Mode::Visibility => json!({}),
                Mode::Objects => json!({
                    "max_objects": MAX_OBJECTS,
                    "max_depth": MAX_DEPTH,
                    "max_output_bytes": MAX_OUTPUT_BYTES,
                    "text_preview_chars": self.preview_chars,
                }),
                Mode::Motion => json!({
                    "max_time_nodes": slide_motion::MAX_TIME_NODES,
                    "max_depth": slide_motion::MAX_TIMING_DEPTH,
                    "max_output_bytes": MAX_OUTPUT_BYTES,
                }),
            },
        );
        value.insert("slides".to_owned(), Value::Array(slides));
        value.insert("complete".to_owned(), json!(complete));
        value.insert("issues".to_owned(), Value::Array(self.issues));
        Value::Object(value)
    }
}

/// Project a bounded summary without cloning the object payload.
pub fn summarize(inventory: &Value) -> Value {
    let mut summary = Map::new();
    for field in [
        "scope",
        "slide_count",
        "selection",
        "limits",
        "complete",
        "issues",
    ] {
        summary.insert(field.into(), inventory[field].clone());
    }
    let slides = inventory["slides"]
        .as_array()
        .expect("inventory slides")
        .iter()
        .map(|slide| {
            let mut record = Map::new();
            for field in ["index", "slide_id", "part", "hidden", "complete"] {
                record.insert(field.into(), slide[field].clone());
            }
            if slide["complete"] == true {
                let mut counts = std::collections::BTreeMap::new();
                for item in slide["objects"].as_array().expect("inventory objects") {
                    *counts
                        .entry(item["kind"].as_str().unwrap_or("unknown").to_owned())
                        .or_default() += 1;
                }
                insert_counts(&mut record, &counts);
            }
            Value::Object(record)
        })
        .collect();
    summary.insert("slides".into(), Value::Array(slides));
    Value::Object(summary)
}

fn insert_counts(
    record: &mut Map<String, Value>,
    counts: &std::collections::BTreeMap<String, usize>,
) {
    record.insert("object_count".into(), json!(counts.values().sum::<usize>()));
    for (field, kind) in [
        ("image_count", "picture"),
        ("table_count", "table"),
        ("chart_count", "chart"),
    ] {
        record.insert(
            field.into(),
            json!(counts.get(kind).copied().unwrap_or_default()),
        );
    }
    record.insert("by_kind".into(), json!(counts));
}

pub(crate) fn non_visual_properties(node: &Node) -> Option<&Node> {
    node.children
        .iter()
        .find(|child| child.name.starts_with("nv") && child.name.ends_with("Pr"))
}

/// The drawing objects directly inside a shape tree or group, in paint order.
/// A markup-compatibility block contributes the objects of the branch
/// [`alternate_branch`] picks, nested blocks included, so an object is never
/// listed twice.
pub(crate) fn drawing_children(container: &Node) -> Vec<&Node> {
    fn add<'a>(node: &'a Node, depth: usize, out: &mut Vec<&'a Node>) {
        if node.is(Ns::Mc, "AlternateContent") {
            if depth < MAX_DEPTH
                && let Some(branch) = alternate_branch(node)
            {
                for child in &branch.children {
                    add(child, depth + 1, out);
                }
            }
        } else if !(node.is(Ns::P, "nvGrpSpPr")
            || node.is(Ns::P, "grpSpPr")
            || node.name == "extLst")
        {
            out.push(node);
        }
    }
    let mut out = Vec::new();
    for child in &container.children {
        add(child, 0, &mut out);
    }
    out
}

fn object_kind(node: &Node, application: Option<&Node>) -> &'static str {
    match (node.ns, node.name.as_str()) {
        (Ns::P, "sp") => "shape",
        (Ns::P, "grpSp") => "group",
        (Ns::P, "cxnSp") => "connector",
        (Ns::P, "pic") => {
            let media = application.is_some_and(|application| {
                application.children.iter().any(|child| {
                    child.ns == Ns::A
                        && matches!(
                            child.name.as_str(),
                            "videoFile" | "audioFile" | "wavAudioFile" | "quickTimeFile"
                        )
                }) || application.descendant(Ns::P14, "media")
            });
            if media { "media" } else { "picture" }
        }
        (Ns::P, "graphicFrame") => match graphic_uri(node) {
            Some(uri) if uri.ends_with("/table") => "table",
            Some(uri) if uri.ends_with("/chart") || uri.ends_with("/chartex") => "chart",
            Some(uri) if uri.ends_with("/diagram") => "diagram",
            Some(uri) if uri.ends_with("/ole") => "ole_object",
            _ => "unknown",
        },
        (Ns::P | Ns::P14, "contentPart") => "content_part",
        _ => "unknown",
    }
}

fn graphic_uri(node: &Node) -> Option<&str> {
    node.child(Ns::A, "graphic")?
        .child(Ns::A, "graphicData")?
        .attr("uri")
}

fn transform_node(node: &Node) -> Option<&Node> {
    match node.name.as_str() {
        "grpSp" => node.child(Ns::P, "grpSpPr")?.child(Ns::A, "xfrm"),
        "graphicFrame" => node.child(Ns::P, "xfrm"),
        "contentPart" => node.child_named("xfrm"),
        _ => node.child(Ns::P, "spPr")?.child(Ns::A, "xfrm"),
    }
}

fn transform(xfrm: &Node) -> Option<Transform> {
    let offset = xfrm.child(Ns::A, "off")?;
    let extent = xfrm.child(Ns::A, "ext")?;
    Some(Transform {
        x: integer(offset.attr("x"))?,
        y: integer(offset.attr("y"))?,
        width: integer(extent.attr("cx"))?,
        height: integer(extent.attr("cy"))?,
        rotation: integer(xfrm.attr("rot")).unwrap_or(0) as f64 / 60_000.0,
        flip_horizontal: xfrm.attr("flipH").is_some_and(is_true),
        flip_vertical: xfrm.attr("flipV").is_some_and(is_true),
    })
}

fn geometry(transform: &Transform, space: &str, source: &str) -> Value {
    json!({
        "x": transform.x,
        "y": transform.y,
        "width": transform.width,
        "height": transform.height,
        "rotation": transform.rotation,
        "flip": {
            "horizontal": transform.flip_horizontal,
            "vertical": transform.flip_vertical,
        },
        "space": space,
        "source": source,
    })
}

fn collect_placeholders(container: &Node, depth: usize, template: &mut Template) {
    for node in drawing_children(container) {
        let application =
            non_visual_properties(node).and_then(|properties| properties.child_named("nvPr"));
        if let Some(placeholder) =
            application.and_then(|application| application.child(Ns::P, "ph"))
        {
            template.add(
                placeholder.attr("type").unwrap_or("obj"),
                placeholder.attr("idx").and_then(|index| index.parse().ok()),
                transform_node(node).and_then(transform),
            );
        }
        if node.is(Ns::P, "grpSp") && depth + 1 < MAX_DEPTH {
            collect_placeholders(node, depth + 1, template);
        }
    }
}

/// Text of an object, without descending into the objects a group contains.
#[derive(Default)]
struct TextCollector {
    value: String,
    chars: usize,
}

impl TextCollector {
    fn push(&mut self, text: &str) {
        for character in text.chars() {
            if self.chars >= MAX_TEXT_SCAN_CHARS {
                return;
            }
            self.value.push(character);
            self.chars += 1;
        }
    }

    fn collect(&mut self, node: &Node, top: bool) {
        if self.chars >= MAX_TEXT_SCAN_CHARS || (!top && node.is(Ns::P, "grpSp")) {
            return;
        }
        if node.is(Ns::A, "p") && !self.value.is_empty() && !self.value.ends_with('\n') {
            self.push("\n");
        }
        if node.is(Ns::A, "t") {
            self.push(&node.text);
        }
        if node.is(Ns::A, "br") {
            self.push("\n");
        }
        for child in &node.children {
            if top && node.is(Ns::P, "grpSp") && !is_group_property(child) {
                continue;
            }
            self.collect(child, false);
        }
    }
}

fn is_group_property(node: &Node) -> bool {
    matches!(node.name.as_str(), "nvGrpSpPr" | "grpSpPr")
}

/// `(attribute, relationship id)` for every non-empty relationship attribute
/// in an object, in document order, excluding the objects inside a group
/// (they list their own). Returns whether the list was cut at
/// [`deckprobe_format_ooxml::drawings::MAX_REFS_PER_PLACEMENT`].
fn collect_references(node: &Node, out: &mut Vec<(String, String)>) -> bool {
    if node.is(Ns::P, "grpSp") {
        node.children
            .iter()
            .filter(|child| is_group_property(child))
            .any(|child| {
                deckprobe_format_ooxml::drawings::collect_references(child, &|_| false, out)
            })
    } else {
        deckprobe_format_ooxml::drawings::collect_references(node, &|_| false, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NS: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;

    fn tree(xml: &str) -> Node {
        parse_tree(xml, &mut || None).unwrap()
    }

    #[test]
    fn selection_accepts_one_based_indexes_ranges_and_all() {
        assert_eq!(Selection::parse("3"), Some(Selection::Range(3, 3)));
        assert_eq!(Selection::parse(" 2-4 "), Some(Selection::Range(2, 4)));
        assert_eq!(Selection::parse("ALL"), Some(Selection::All));
        for invalid in ["0", "4-2", "", "x", "1-", "-1", "1,2"] {
            assert_eq!(Selection::parse(invalid), None, "{invalid}");
        }
        let (indexes, unavailable) = Selection::Range(2, 5).resolve(3);
        assert_eq!(indexes, vec![2, 3]);
        assert_eq!(unavailable, json!({ "from": 4, "to": 5 }));
        let (indexes, unavailable) = Selection::Range(7, 9).resolve(3);
        assert!(indexes.is_empty());
        assert_eq!(unavailable, json!({ "from": 7, "to": 9 }));
        assert_eq!(parse_preview_chars("200"), Some(200));
        assert_eq!(parse_preview_chars("201"), None);
    }

    #[test]
    fn attributes_keep_their_namespace() {
        let xml = format!(r#"<p:sldIdLst {NS}><p:sldId id="256" r:id="rId7"/></p:sldIdLst>"#);
        let tree = tree(&xml);
        let slide = tree.child(Ns::P, "sldId").unwrap();
        assert_eq!(slide.attr("id"), Some("256"));
        assert_eq!(slide.attr_ns(Ns::R, "id"), Some("rId7"));
    }

    #[test]
    fn alternate_content_contributes_one_branch_even_when_nested() {
        let xml = format!(
            r#"<p:spTree {NS}><p:nvGrpSpPr/><p:grpSpPr/>
              <mc:AlternateContent>
                <mc:Choice Requires="p14"><mc:AlternateContent><mc:Choice Requires="p15"><p:sp><p:nvSpPr><p:cNvPr id="2" name="Choice"/></p:nvSpPr></p:sp></mc:Choice></mc:AlternateContent></mc:Choice>
                <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id="3" name="Fallback"/></p:nvPicPr></p:pic></mc:Fallback>
              </mc:AlternateContent>
              <p:cxnSp/><p:extLst/></p:spTree>"#
        );
        let tree = tree(&xml);
        let names = drawing_children(&tree)
            .into_iter()
            .map(|node| node.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["sp", "cxnSp"]);
    }

    #[test]
    fn text_resolves_entities_and_separates_paragraphs_and_breaks() {
        let xml = format!(
            r#"<p:sp {NS}><p:txBody><a:p><a:r><a:t>A &amp; B&#x2019;s</a:t></a:r><a:br/><a:r><a:t>line</a:t></a:r></a:p><a:p><a:r><a:t>next</a:t></a:r></a:p></p:txBody></p:sp>"#
        );
        let mut text = TextCollector::default();
        text.collect(&tree(&xml), true);
        assert_eq!(text.value, "A & B\u{2019}s\nline\nnext");
    }

    #[test]
    fn references_skip_empty_ids_and_are_capped() {
        let xml = format!(
            r#"<p:sp {NS}><a:hlinkClick r:id="" action="ppaction://hlinkshowjump?jump=nextslide"/></p:sp>"#
        );
        let mut references = Vec::new();
        assert!(!collect_references(&tree(&xml), &mut references));
        assert!(references.is_empty());
        let many = (0..deckprobe_format_ooxml::drawings::MAX_REFS_PER_PLACEMENT + 5)
            .map(|index| format!(r#"<a:blip r:embed="rId{index}"/>"#))
            .collect::<String>();
        let mut references = Vec::new();
        assert!(collect_references(
            &tree(&format!("<p:pic {NS}>{many}</p:pic>")),
            &mut references
        ));
        assert_eq!(
            references.len(),
            deckprobe_format_ooxml::drawings::MAX_REFS_PER_PLACEMENT
        );
    }

    #[test]
    fn placeholders_match_layouts_by_index_then_type_and_masters_by_family() {
        let at = |x| {
            Some(Transform {
                x,
                y: 0,
                width: 1,
                height: 1,
                rotation: 0.0,
                flip_horizontal: false,
                flip_vertical: false,
            })
        };
        let mut layout = Template::default();
        layout.add("body", Some(1), at(10));
        layout.add("ctrTitle", None, at(20));
        layout.add("body", Some(1), at(99));
        let by_index = Placeholder {
            kind: "obj".into(),
            index: Some(1),
        };
        assert_eq!(
            match_placeholder(&layout, &by_index, false).unwrap().x,
            10,
            "first wins"
        );
        let by_type = Placeholder {
            kind: "ctrTitle".into(),
            index: None,
        };
        assert_eq!(match_placeholder(&layout, &by_type, false).unwrap().x, 20);
        let mut master = Template::default();
        master.add("title", None, at(30));
        assert_eq!(match_placeholder(&master, &by_type, true).unwrap().x, 30);
        let subtitle = Placeholder {
            kind: "subTitle".into(),
            index: None,
        };
        assert!(match_placeholder(&master, &subtitle, true).is_none());
    }

    #[test]
    fn transforms_report_degrees_flips_and_reject_incomplete_xfrm() {
        let xml = format!(
            r#"<a:xfrm {NS} rot="-5400000" flipV="1"><a:off x="-10" y="20"/><a:ext cx="30" cy="40"/></a:xfrm>"#
        );
        let parsed = transform(&tree(&xml)).unwrap();
        assert_eq!(
            (parsed.x, parsed.y, parsed.width, parsed.height),
            (-10, 20, 30, 40)
        );
        assert_eq!(parsed.rotation, -90.0);
        assert!(!parsed.flip_horizontal && parsed.flip_vertical);
        let missing_extent = format!(r#"<a:xfrm {NS}><a:off x="0" y="0"/></a:xfrm>"#);
        assert!(transform(&tree(&missing_extent)).is_none());
    }

    #[test]
    fn object_keys_escape_separators_in_invalid_ids() {
        assert_eq!(
            object_key("ppt/slides/slide1.xml", "5"),
            "ppt/slides/slide1.xml#5"
        );
        assert_eq!(object_key("p.xml", "5~2"), "p.xml#5%7E2");
        assert_eq!(object_key("p.xml", "a#b%"), "p.xml#a%23b%25");
    }
}
