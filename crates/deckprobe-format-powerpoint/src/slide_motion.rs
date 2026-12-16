//! `powerpoint.slide_motion`: the transition and animation facts a slide's
//! XML stores explicitly, joined to the slide-scoped object keys of
//! `powerpoint.slide_objects` (deckflow/deckprobe#18).
//!
//! Nothing is evaluated: no timeline is computed, no start time is invented,
//! and media is never read. Durations and delays keep their stored form,
//! including `indefinite`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use deckprobe_format_ooxml::drawings::{MAX_OUTPUT_BYTES, OutputBudget};
use deckprobe_format_ooxml::tree::{Node, Ns, alternate_branch, clip, is_false, is_true};

use crate::slide_objects::{MAX_NAME_CHARS, drawing_children, non_visual_properties, object_key};

pub const TARGET: &str = "powerpoint.slide_motion";
pub const MAX_TIME_NODES: usize = 10_000;
pub const MAX_TIMING_DEPTH: usize = 64;
/// Conditions kept per condition list, and children kept per build.
pub const MAX_LIST_ITEMS: usize = 64;

/// Time-node elements of PresentationML and where each keeps its `p:cTn`.
const CONTAINERS: [&str; 3] = ["par", "seq", "excl"];
const BEHAVIORS: [&str; 8] = [
    "set",
    "anim",
    "animEffect",
    "animMotion",
    "animRot",
    "animScale",
    "animClr",
    "cmd",
];
const MEDIA: [&str; 2] = ["audio", "video"];

/// Facts for one parsed slide. Every node, reference and build counts
/// against `output`, which the whole inventory shares. Returns whether the
/// slide was covered in full; an `output_limit` issue means the inventory
/// must stop.
pub(crate) fn analyze(
    slide: &Node,
    part: &str,
    record: &mut Map<String, Value>,
    output: &mut OutputBudget,
    issue: &mut dyn FnMut(&str, String),
) -> bool {
    let shape_ids = shape_ids(slide);
    let transition = root_child(slide, "transition").map(transition);
    let mut scan = TimingScan {
        part,
        shape_ids: &shape_ids,
        output,
        nodes: Vec::new(),
        references: Vec::new(),
        unhandled: BTreeMap::new(),
        truncated: None,
        lists_cut: false,
    };
    let timing = root_child(slide, "timing");
    let mut builds = Vec::new();
    if let Some(timing) = timing {
        if let Some(list) = timing.child(Ns::P, "tnLst") {
            scan.walk(list, None, None, 0);
        }
        if let Some(list) = timing.child(Ns::P, "bldLst") {
            for build in list.children.iter().filter(|build| build.ns == Ns::P) {
                if scan.truncated.is_some() {
                    break;
                }
                let value = scan.build(build);
                if scan.admit(&value) {
                    builds.push(value);
                }
            }
        }
    }
    let mut complete = true;
    if scan.lists_cut {
        issue(
            "node_limit",
            format!("condition lists are cut at {MAX_LIST_ITEMS} entries"),
        );
        complete = false;
    }
    if let Some((code, message)) = scan.truncated {
        issue(code, message);
        complete = false;
    }
    // Unmodelled timing elements make a slide inconclusive, never static.
    let is_static = complete
        && transition.is_none()
        && scan.nodes.is_empty()
        && scan.unhandled.is_empty()
        && builds.is_empty();
    record.insert("transition".to_owned(), transition.unwrap_or(Value::Null));
    record.insert(
        "timing".to_owned(),
        if timing.is_some() {
            json!({
                "nodes": scan.nodes,
                "references": scan.references,
                "unhandled": scan.unhandled,
            })
        } else {
            Value::Null
        },
    );
    record.insert("builds".to_owned(), Value::Array(builds));
    record.insert("static".to_owned(), json!(is_static));
    complete
}

/// `p:transition` or `p:timing` directly under `p:sld`, or inside the branch
/// of a markup-compatibility block that `slide_objects` would also take.
fn root_child<'a>(slide: &'a Node, name: &str) -> Option<&'a Node> {
    slide.children.iter().find_map(|child| {
        if child.is(Ns::P, name) {
            Some(child)
        } else if child.is(Ns::Mc, "AlternateContent") {
            alternate_branch(child).and_then(|branch| branch.child(Ns::P, name))
        } else {
            None
        }
    })
}

fn transition(node: &Node) -> Value {
    let effect = node
        .children
        .iter()
        .find(|child| !matches!(child.name.as_str(), "sndAc" | "extLst"));
    json!({
        "effect": effect.map(|effect| clip(&effect.name, MAX_NAME_CHARS)),
        "effect_namespace": effect.map(|effect| effect.ns.label()),
        "effect_attributes": effect.map(attributes),
        "speed": node.attr("spd").map(|speed| clip(speed, MAX_NAME_CHARS)),
        "duration_ms": node.attr_ns(Ns::P14, "dur").and_then(|value| value.trim().parse::<u64>().ok()),
        "advance_on_click": node.attr("advClick").and_then(boolean),
        "advance_after_ms": node.attr("advTm").and_then(|value| value.trim().parse::<u64>().ok()),
        "sound": node.child(Ns::P, "sndAc").is_some(),
    })
}

/// The time node a condition or reference belongs to.
struct Site<'a> {
    order: usize,
    id: Option<&'a str>,
    kind: &'a str,
    effect: Option<usize>,
}

struct TimingScan<'a> {
    part: &'a str,
    shape_ids: &'a BTreeSet<String>,
    output: &'a mut OutputBudget,
    /// A condition list was cut; the scan goes on.
    lists_cut: bool,
    nodes: Vec<Value>,
    references: Vec<Value>,
    unhandled: BTreeMap<String, u32>,
    truncated: Option<(&'static str, String)>,
}

impl TimingScan<'_> {
    /// Counts `value` against the output budget; stops the slide when full.
    fn admit(&mut self, value: &Value) -> bool {
        if self.truncated.is_some() {
            return false;
        }
        if self.output.admit(value) {
            return true;
        }
        self.truncated = Some((
            "output_limit",
            format!("the inventory stops at {MAX_OUTPUT_BYTES} bytes of output"),
        ));
        false
    }

    fn walk(&mut self, list: &Node, parent: Option<usize>, effect: Option<usize>, depth: usize) {
        if self.truncated.is_some() {
            return;
        }
        if depth > MAX_TIMING_DEPTH {
            self.truncated = Some((
                "depth_limit",
                format!("timing nodes nested deeper than {MAX_TIMING_DEPTH} levels are not listed"),
            ));
            return;
        }
        for child in &list.children {
            if self.truncated.is_some() {
                return;
            }
            if child.is(Ns::Mc, "AlternateContent") {
                if let Some(branch) = alternate_branch(child) {
                    self.walk(branch, parent, effect, depth + 1);
                }
                continue;
            }
            let Some(common) = time_node(child) else {
                if child.name != "extLst"
                    && (self.unhandled.len() < 64 || self.unhandled.contains_key(&child.name))
                {
                    *self
                        .unhandled
                        .entry(clip(&child.name, MAX_NAME_CHARS))
                        .or_insert(0) += 1;
                }
                continue;
            };
            if self.nodes.len() >= MAX_TIME_NODES {
                self.truncated = Some((
                    "node_limit",
                    format!("the timing tree lists at most {MAX_TIME_NODES} nodes per slide"),
                ));
                return;
            }
            let order = self.nodes.len() + 1;
            let id = common.attr("id").map(|id| clip(id, MAX_NAME_CHARS));
            let preset = common.attr("presetClass").map(|class| {
                json!({
                    "class": clip(class, MAX_NAME_CHARS),
                    "id": common.attr("presetID").and_then(|value| value.parse::<u32>().ok()),
                    "subtype": common.attr("presetSubtype").and_then(|value| value.parse::<u32>().ok()),
                })
            });
            let effect = if preset.is_some() {
                Some(order)
            } else {
                effect
            };
            let site = Site {
                order,
                id: id.as_deref(),
                kind: &child.name,
                effect,
            };
            let start = self.conditions(common.child(Ns::P, "stCondLst"), "start", &site);
            let end = self.conditions(common.child(Ns::P, "endCondLst"), "end", &site);
            // A sequence also stores how it moves back and forward.
            let previous = self.conditions(child.child(Ns::P, "prevCondLst"), "previous", &site);
            let next = self.conditions(child.child(Ns::P, "nextCondLst"), "next", &site);
            let node = json!({
                "order": order,
                "id": id,
                "kind": child.name,
                "parent": parent,
                "effect": effect,
                "node_type": common.attr("nodeType").map(|value| clip(value, MAX_NAME_CHARS)),
                "preset": preset,
                "group_id": common.attr("grpId").map(|value| clip(value, MAX_NAME_CHARS)),
                "duration": common.attr("dur").map(|value| clip(value, MAX_NAME_CHARS)),
                "repeat_count": common.attr("repeatCount").map(|value| clip(value, MAX_NAME_CHARS)),
                "fill": common.attr("fill").map(|value| clip(value, MAX_NAME_CHARS)),
                "start_conditions": start,
                "end_conditions": end,
                "previous_conditions": previous,
                "next_conditions": next,
                "iterate": common.child(Ns::P, "iterate").map(attributes),
                "attributes": attributes(child),
            });
            if !self.admit(&node) {
                return;
            }
            self.nodes.push(node);
            let holder = child
                .child(Ns::P, "cBhvr")
                .or_else(|| child.child(Ns::P, "cMediaNode"));
            if let Some(target) = holder.and_then(|holder| holder.child(Ns::P, "tgtEl")) {
                let reference = self.reference(target, "target", None, &site);
                if self.admit(&reference) {
                    self.references.push(reference);
                }
            }
            for list in ["childTnLst", "subTnLst"] {
                if let Some(list) = common.child(Ns::P, list) {
                    self.walk(list, Some(order), effect, depth + 1);
                }
            }
        }
    }

    /// Conditions keep their stored delay and event. A condition's own
    /// `p:tgtEl` names the trigger source, which is also listed as a
    /// `trigger` reference so it never mixes with animation targets.
    fn conditions(
        &mut self,
        list: Option<&Node>,
        condition_list: &str,
        site: &Site<'_>,
    ) -> Vec<Value> {
        let Some(list) = list else {
            return Vec::new();
        };
        let conditions = list
            .children
            .iter()
            .filter(|condition| condition.is(Ns::P, "cond"))
            .collect::<Vec<_>>();
        if conditions.len() > MAX_LIST_ITEMS {
            self.lists_cut = true;
        }
        conditions
            .into_iter()
            .take(MAX_LIST_ITEMS)
            .map(|condition| {
                let trigger = condition.child(Ns::P, "tgtEl").map(|target| {
                    let reference = self.reference(target, "trigger", Some(condition_list), site);
                    let summary = json!({
                        "target_kind": reference["target_kind"],
                        "shape_id": reference["shape_id"],
                        "key": reference["key"],
                    });
                    if self.admit(&reference) {
                        self.references.push(reference);
                    }
                    summary
                });
                json!({
                    "delay": condition.attr("delay").map(|value| clip(value, MAX_NAME_CHARS)),
                    "event": condition.attr("evt").map(|value| clip(value, MAX_NAME_CHARS)),
                    "trigger": trigger,
                    "time_node": condition
                        .child(Ns::P, "tn")
                        .and_then(|node| node.attr("val"))
                        .map(|value| clip(value, MAX_NAME_CHARS)),
                    "runtime_node": condition
                        .child(Ns::P, "rtn")
                        .and_then(|node| node.attr("val"))
                        .map(|value| clip(value, MAX_NAME_CHARS)),
                })
            })
            .collect()
    }

    fn reference(
        &self,
        target: &Node,
        role: &str,
        condition_list: Option<&str>,
        site: &Site<'_>,
    ) -> Value {
        let element = target.children.iter().find(|child| child.ns == Ns::P);
        let (target_kind, shape_id, sub) = match element {
            Some(shape) if shape.name == "spTgt" => {
                ("shape", shape.attr("spid"), sub_target(shape))
            }
            Some(ink) if ink.name == "inkTgt" => ("ink", ink.attr("spid"), Value::Null),
            Some(slide) if slide.name == "sldTgt" => ("slide", None, Value::Null),
            Some(sound) if sound.name == "sndTgt" => ("sound", None, Value::Null),
            _ => ("unknown", None, Value::Null),
        };
        json!({
            "role": role,
            "condition": condition_list,
            "node": site.order,
            "node_id": site.id,
            "node_kind": site.kind,
            "effect": site.effect,
            "target_kind": target_kind,
            "shape_id": shape_id.map(|shape_id| clip(shape_id, MAX_NAME_CHARS)),
            "key": shape_id.map(|shape_id| object_key(self.part, shape_id)),
            "sub": sub,
            "dangling": shape_id.is_some_and(|shape_id| !self.shape_ids.contains(shape_id)),
        })
    }

    fn build(&self, build: &Node) -> Value {
        let shape_id = build.attr("spid");
        let mut rest = attributes(build);
        if let Value::Object(map) = &mut rest {
            map.remove("spid");
            map.remove("grpId");
        }
        json!({
            "kind": clip(&build.name, MAX_NAME_CHARS),
            "shape_id": shape_id.map(|shape_id| clip(shape_id, MAX_NAME_CHARS)),
            "key": shape_id.map(|shape_id| object_key(self.part, shape_id)),
            "group_id": build.attr("grpId").map(|value| clip(value, MAX_NAME_CHARS)),
            "attributes": rest,
            // bldGraphic says how a chart or diagram builds: bldAsOne or bldSub.
            "children": build
                .children
                .iter()
                .take(MAX_LIST_ITEMS)
                .map(|child| json!({
                    "element": clip(&child.name, MAX_NAME_CHARS),
                    "attributes": attributes(child),
                }))
                .collect::<Vec<_>>(),
            "dangling": shape_id.is_some_and(|shape_id| !self.shape_ids.contains(shape_id)),
        })
    }
}

/// The `p:cTn` of a time node: directly inside `par`, `seq` and `excl`,
/// under `p:cBhvr` for behaviors, and under `p:cMediaNode` for media.
fn time_node(node: &Node) -> Option<&Node> {
    if node.ns != Ns::P {
        return None;
    }
    let name = node.name.as_str();
    if CONTAINERS.contains(&name) {
        node.child(Ns::P, "cTn")
    } else if BEHAVIORS.contains(&name) {
        node.child(Ns::P, "cBhvr")?.child(Ns::P, "cTn")
    } else if MEDIA.contains(&name) {
        node.child(Ns::P, "cMediaNode")?.child(Ns::P, "cTn")
    } else {
        None
    }
}

/// Paragraph, character, graphic or sub-shape targeting inside `p:spTgt`.
fn sub_target(shape: &Node) -> Value {
    let Some(sub) = shape.children.iter().find(|child| child.ns == Ns::P) else {
        return Value::Null;
    };
    match sub.name.as_str() {
        "txEl" => {
            let range = sub.children.iter().find(|child| child.ns == Ns::P);
            match range {
                Some(range) if range.name == "pRg" || range.name == "charRg" => json!({
                    "type": if range.name == "pRg" { "paragraphs" } else { "characters" },
                    "start": range.attr("st").and_then(|value| value.parse::<u64>().ok()),
                    "end": range.attr("end").and_then(|value| value.parse::<u64>().ok()),
                }),
                _ => json!({ "type": "text" }),
            }
        }
        "graphicEl" => json!({
            "type": "graphic",
            "element": sub.children.first().map(|element| clip(&element.name, MAX_NAME_CHARS)),
            "attributes": sub.children.first().map(attributes),
        }),
        "subSp" => {
            json!({ "type": "sub_shape", "shape_id": sub.attr("spid").map(|id| clip(id, MAX_NAME_CHARS)) })
        }
        "oleChartEl" => json!({ "type": "ole_chart", "attributes": attributes(sub) }),
        "bg" => json!({ "type": "background" }),
        other => json!({ "type": "unknown", "element": clip(other, MAX_NAME_CHARS) }),
    }
}

/// Every `cNvPr/@id` drawn on the slide, at any depth.
fn shape_ids(slide: &Node) -> BTreeSet<String> {
    fn collect(container: &Node, depth: usize, out: &mut BTreeSet<String>) {
        for node in drawing_children(container) {
            if let Some(id) = non_visual_properties(node)
                .and_then(|properties| properties.child_named("cNvPr"))
                .and_then(|common| common.attr("id"))
            {
                out.insert(clip(id, MAX_NAME_CHARS));
            }
            if node.is(Ns::P, "grpSp") && depth < MAX_TIMING_DEPTH {
                collect(node, depth + 1, out);
            }
        }
    }
    let mut ids = BTreeSet::new();
    if let Some(tree) = slide
        .child(Ns::P, "cSld")
        .and_then(|common| common.child(Ns::P, "spTree"))
    {
        collect(tree, 0, &mut ids);
    }
    ids
}

/// An element's attributes as written; namespaced ones keep a prefix label.
fn attributes(node: &Node) -> Value {
    let mut map = Map::new();
    for (namespace, name, value) in &node.attrs {
        let key = match namespace {
            Ns::None => clip(name, MAX_NAME_CHARS),
            other => format!("{}:{}", other.label(), clip(name, MAX_NAME_CHARS)),
        };
        map.insert(key, json!(clip(value, MAX_NAME_CHARS)));
    }
    Value::Object(map)
}

fn boolean(value: &str) -> Option<bool> {
    if is_true(value) {
        Some(true)
    } else if is_false(value) {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use deckprobe_format_ooxml::tree::parse_tree;

    use super::*;

    const NS: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main""#;
    const TREE: &str = r#"<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/></p:nvGrpSpPr><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="3" name="A"/></p:nvSpPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="4" name="B"/></p:nvSpPr></p:sp></p:spTree></p:cSld>"#;

    fn run(after_tree: &str) -> (Map<String, Value>, bool, Vec<String>) {
        let xml = format!("<p:sld {NS}>{TREE}{after_tree}</p:sld>");
        let slide = parse_tree(&xml, &mut || None).unwrap();
        let mut record = Map::new();
        let mut issues = Vec::new();
        let mut output = OutputBudget::default();
        let complete = analyze(
            &slide,
            "ppt/slides/slide1.xml",
            &mut record,
            &mut output,
            &mut |code, _| issues.push(code.to_owned()),
        );
        (record, complete, issues)
    }

    fn effect(id: u32, class: &str, node_type: &str, target: &str) -> String {
        format!(
            r#"<p:par><p:cTn id="{id}" presetID="10" presetClass="{class}" grpId="0" nodeType="{node_type}"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:set><p:cBhvr><p:cTn id="{}" dur="1"/><p:tgtEl>{target}</p:tgtEl></p:cBhvr></p:set></p:childTnLst></p:cTn></p:par>"#,
            id + 1
        )
    }

    fn timing(effects: &str, builds: &str) -> String {
        format!(
            r#"<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" nodeType="tmRoot"><p:childTnLst><p:seq><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst>{effects}</p:childTnLst></p:cTn></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst>{builds}</p:timing>"#
        )
    }

    #[test]
    fn a_slide_without_motion_is_static() {
        let (record, complete, issues) = run("");
        assert!(complete && issues.is_empty());
        assert_eq!(record["static"], true);
        assert_eq!(record["transition"], Value::Null);
        assert_eq!(record["timing"], Value::Null);
    }

    #[test]
    fn transitions_distinguish_omitted_from_explicit_values() {
        let (record, _, _) = run(
            r#"<mc:AlternateContent><mc:Choice Requires="p14"><p:transition spd="fast" p14:dur="700" advClick="0"><p:push dir="u"/><p:sndAc><p:stSnd/></p:sndAc></p:transition></mc:Choice><mc:Fallback><p:transition/></mc:Fallback></mc:AlternateContent>"#,
        );
        let transition = &record["transition"];
        assert_eq!(transition["effect"], "push");
        assert_eq!(transition["effect_attributes"], json!({ "dir": "u" }));
        assert_eq!(transition["speed"], "fast");
        assert_eq!(transition["duration_ms"], 700);
        assert_eq!(transition["advance_on_click"], false, "explicit false");
        assert_eq!(transition["advance_after_ms"], Value::Null, "omitted");
        assert_eq!(transition["sound"], true);
        assert_eq!(record["static"], false);
        let (record, _, _) = run(r#"<p:transition advTm="0"/>"#);
        assert_eq!(record["transition"]["advance_after_ms"], 0, "explicit zero");
        assert_eq!(record["transition"]["advance_on_click"], Value::Null);
        assert_eq!(record["transition"]["effect"], Value::Null);
    }

    #[test]
    fn two_effects_on_one_shape_join_to_the_same_key() {
        let target = r#"<p:spTgt spid="4"/>"#;
        let (record, complete, _) = run(&timing(
            &format!(
                "{}{}",
                effect(5, "entr", "clickEffect", target),
                effect(7, "exit", "afterEffect", target)
            ),
            "",
        ));
        assert!(complete);
        let references = record["timing"]["references"].as_array().unwrap();
        let targets = references
            .iter()
            .filter(|reference| reference["role"] == "target")
            .collect::<Vec<_>>();
        assert_eq!(targets.len(), 2);
        assert!(
            targets
                .iter()
                .all(|reference| reference["key"] == "ppt/slides/slide1.xml#4")
        );
        let nodes = record["timing"]["nodes"].as_array().unwrap();
        let class_of = |reference: &Value| {
            let effect = reference["effect"].as_u64().unwrap() as usize;
            nodes[effect - 1]["preset"]["class"].clone()
        };
        assert_eq!(class_of(targets[0]), "entr");
        assert_eq!(class_of(targets[1]), "exit");
    }

    #[test]
    fn a_trigger_on_one_shape_stays_separate_from_its_target() {
        let interactive = format!(
            r#"<p:timing><p:tnLst><p:par><p:cTn id="1" nodeType="tmRoot"><p:childTnLst><p:seq><p:cTn id="2" nodeType="interactiveSeq"><p:stCondLst><p:cond evt="onClick" delay="0"><p:tgtEl><p:spTgt spid="3"/></p:tgtEl></p:cond></p:stCondLst><p:childTnLst>{}</p:childTnLst></p:cTn></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"#,
            effect(3, "emph", "clickEffect", r#"<p:spTgt spid="4"/>"#)
        );
        let (record, _, _) = run(&interactive);
        let references = record["timing"]["references"].as_array().unwrap();
        let trigger = references
            .iter()
            .find(|reference| reference["role"] == "trigger")
            .unwrap();
        let target = references
            .iter()
            .find(|reference| reference["role"] == "target")
            .unwrap();
        assert_eq!(trigger["key"], "ppt/slides/slide1.xml#3");
        assert_eq!(trigger["condition"], "start");
        assert_eq!(target["key"], "ppt/slides/slide1.xml#4");
        let sequence = &record["timing"]["nodes"][1];
        assert_eq!(sequence["node_type"], "interactiveSeq");
        assert_eq!(sequence["start_conditions"][0]["event"], "onClick");
    }

    #[test]
    fn paragraph_builds_and_missing_targets_are_reported() {
        let (record, _, _) = run(&timing(
            &format!(
                "{}{}",
                effect(
                    5,
                    "entr",
                    "clickEffect",
                    r#"<p:spTgt spid="4"><p:txEl><p:pRg st="1" end="2"/></p:txEl></p:spTgt>"#
                ),
                effect(7, "entr", "clickEffect", r#"<p:spTgt spid="99"/>"#)
            ),
            r#"<p:bldLst><p:bldP spid="4" grpId="0" build="p" animBg="1"/></p:bldLst>"#,
        ));
        let references = record["timing"]["references"].as_array().unwrap();
        assert_eq!(
            references[0]["sub"],
            json!({ "type": "paragraphs", "start": 1, "end": 2 })
        );
        assert_eq!(references[0]["dangling"], false);
        assert_eq!(references[1]["dangling"], true);
        let build = &record["builds"][0];
        assert_eq!(build["kind"], "bldP");
        assert_eq!(build["key"], "ppt/slides/slide1.xml#4");
        assert_eq!(build["group_id"], "0");
        assert_eq!(build["attributes"], json!({ "build": "p", "animBg": "1" }));
        assert_eq!(build["children"], json!([]));
    }

    #[test]
    fn unknown_timing_elements_are_counted_not_lost() {
        let (record, complete, _) = run(&timing(r#"<p:mystery/><p:mystery/>"#, ""));
        assert!(complete);
        assert_eq!(record["timing"]["unhandled"], json!({ "mystery": 2 }));
        assert_eq!(record["static"], false, "unmodelled timing is inconclusive");
    }

    #[test]
    fn condition_lists_are_capped_and_flagged() {
        let conditions = r#"<p:cond delay="0"/>"#.repeat(MAX_LIST_ITEMS + 1);
        let (record, complete, issues) = run(&timing(
            &format!(
                r#"<p:par><p:cTn id="3"><p:stCondLst>{conditions}</p:stCondLst></p:cTn></p:par>"#
            ),
            "",
        ));
        assert!(!complete);
        assert_eq!(issues, ["node_limit"]);
        let node = &record["timing"]["nodes"][2];
        assert_eq!(
            node["start_conditions"].as_array().unwrap().len(),
            MAX_LIST_ITEMS
        );
    }

    #[test]
    fn a_runaway_timing_tree_is_cut_and_reported() {
        let effects = (0..MAX_TIME_NODES)
            .map(|index| format!(r#"<p:par><p:cTn id="{index}"/></p:par>"#))
            .collect::<String>();
        let (record, complete, issues) = run(&timing(&effects, ""));
        assert!(!complete);
        assert_eq!(issues, ["node_limit"]);
        assert_eq!(
            record["timing"]["nodes"].as_array().unwrap().len(),
            MAX_TIME_NODES
        );
        assert_eq!(record["static"], false);
    }
}
