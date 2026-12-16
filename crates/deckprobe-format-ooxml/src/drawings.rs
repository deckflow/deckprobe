//! Shared pieces of the Word and Excel drawing-placement inventories
//! (`word.drawing_objects`, `excel.drawing_objects`; deckflow/deckprobe#19):
//! budget-aware part reads, relationship lookup, reference resolution,
//! capped issues, and graphic classification.

use std::collections::HashMap;
use std::io::{Read, Seek};

use deckprobe_core::{DeckProbeError, ProbeContext, Result};
use serde_json::{Map, Value, json};

use crate::tree::{Node, Ns, alternate_branch, clip};
use crate::{
    OoxmlSession, Relationship, parse_relationships, relationships_part_name, resolve_part_target,
};

pub const MAX_PLACEMENTS: usize = 5_000;
pub const MAX_REFS_PER_PLACEMENT: usize = 64;
pub const MAX_CHARS: usize = 256;
pub const MAX_ISSUES: usize = 100;
/// Serialized size an inventory may return before it stops with `output_limit`.
pub const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_PART_NAME_CHARS: usize = 2_048;

/// Tracks the serialized size of the records an inventory returns.
#[derive(Debug, Default)]
pub struct OutputBudget {
    used: usize,
}

impl OutputBudget {
    /// Whether `value` still fits; counts it when it does.
    pub fn admit(&mut self, value: &Value) -> bool {
        let size = serde_json::to_vec(value).map_or(usize::MAX, |bytes| bytes.len());
        if self.used.saturating_add(size) > MAX_OUTPUT_BYTES {
            return false;
        }
        self.used += size;
        true
    }
}

pub enum PartRead {
    Text(String),
    Missing,
    Stopped,
}

/// Reads parts for an inventory. A budget failure stops the scan instead of
/// failing the probe, so what was read can still be returned.
pub struct PartScan<'a, R: Read + Seek> {
    pub session: &'a mut OoxmlSession<R>,
    pub context: &'a ProbeContext,
    /// Lowercased entry name to the stored name: OPC part names are case-insensitive.
    entries: HashMap<String, String>,
    issues: Vec<Value>,
    issues_dropped: bool,
    pub stopped: bool,
}

/// Relationships by ID; the first one wins when an ID repeats.
pub type RelationshipMap = HashMap<String, Relationship>;

impl<'a, R: Read + Seek> PartScan<'a, R> {
    pub fn new(session: &'a mut OoxmlSession<R>, context: &'a ProbeContext) -> Self {
        let entries = session
            .entry_names()
            .iter()
            .map(|name| (name.to_ascii_lowercase(), name.clone()))
            .collect();
        Self {
            session,
            context,
            entries,
            issues: Vec::new(),
            issues_dropped: false,
            stopped: false,
        }
    }

    /// The budget failure message once the probe's time is spent.
    pub fn time_left(&self) -> Option<String> {
        time_left(self.context)
    }

    pub fn issue(&mut self, code: &str, message: impl Into<String>, part: Option<&str>) {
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
            json!(clip(&message.into(), MAX_CHARS)),
        );
        if let Some(part) = part {
            issue.insert("part".to_owned(), json!(clip(part, MAX_CHARS)));
        }
        self.issues.push(Value::Object(issue));
    }

    pub fn stop(&mut self, message: String) {
        if !self.stopped {
            self.stopped = true;
            self.issue("budget_exceeded", message, None);
        }
    }

    /// The issues so far; an inventory is complete only when there are none.
    pub fn into_issues(self) -> Vec<Value> {
        self.issues
    }

    pub fn has_part(&self, name: &str) -> bool {
        self.entries.contains_key(&name.to_ascii_lowercase())
    }

    /// The stored spelling of a part name, so keys follow the package.
    pub fn canonical(&self, name: &str) -> String {
        self.entries
            .get(&name.to_ascii_lowercase())
            .cloned()
            .unwrap_or_else(|| clip(name, MAX_PART_NAME_CHARS))
    }

    /// Reads a part. Unreadable text is an issue when `report` is set.
    pub fn read_part(&mut self, name: &str, report: bool) -> Result<PartRead> {
        if self.stopped {
            return Ok(PartRead::Stopped);
        }
        let Some(stored) = self.entries.get(&name.to_ascii_lowercase()).cloned() else {
            return Ok(PartRead::Missing);
        };
        match self.session.read_text(self.context, &stored) {
            Ok(Some(text)) => Ok(PartRead::Text(text)),
            Ok(None) => Ok(PartRead::Missing),
            Err(DeckProbeError::BudgetExceeded(message)) => {
                self.stop(message);
                Ok(PartRead::Stopped)
            }
            Err(DeckProbeError::MalformedInput(message)) => {
                if report {
                    self.issue("unreadable_part", message, Some(name));
                }
                Ok(PartRead::Missing)
            }
            Err(error) => Err(error),
        }
    }

    /// A part's relationships; empty when it has none, `None` when the scan
    /// stopped before they could be read.
    pub fn relationships(&mut self, part: &str) -> Result<Option<RelationshipMap>> {
        let name = relationships_part_name(part);
        Ok(match self.read_part(&name, true)? {
            PartRead::Text(xml) => Some(match parse_relationships(&xml, &name) {
                Ok(relationships) => {
                    let mut map = HashMap::with_capacity(relationships.len());
                    for relationship in relationships {
                        map.entry(relationship.id.clone()).or_insert(relationship);
                    }
                    map
                }
                Err(error) => {
                    self.issue("malformed_xml", error.to_string(), Some(&name));
                    HashMap::new()
                }
            }),
            PartRead::Missing => Some(HashMap::new()),
            PartRead::Stopped => None,
        })
    }

    /// The package's main part from `_rels/.rels`, or `fallback`.
    pub fn main_part(&mut self, fallback: &str) -> Result<String> {
        let relationships = self.relationships("")?.unwrap_or_default();
        Ok(relationships
            .values()
            .filter(|relationship| {
                relationship.role() == "officeDocument" && !relationship.external
            })
            .map(|relationship| self.canonical(&resolve_part_target("", &relationship.target)))
            .min()
            .unwrap_or_else(|| self.canonical(fallback)))
    }

    /// Internal targets of `role` in `relationships`, resolved and sorted.
    pub fn targets_of(
        &self,
        source: &str,
        relationships: &RelationshipMap,
        role: &str,
    ) -> Vec<String> {
        let mut parts = relationships
            .values()
            .filter(|relationship| relationship.role() == role && !relationship.external)
            .map(|relationship| self.canonical(&resolve_part_target(source, &relationship.target)))
            .collect::<Vec<_>>();
        parts.sort();
        parts.dedup();
        parts
    }

    /// Every non-empty relationship attribute under `node`, resolved against
    /// the source part's relationships. External targets are named, never
    /// fetched; missing IDs and absent parts are flagged.
    pub fn references(
        &self,
        node: &Node,
        source: &str,
        relationships: &RelationshipMap,
    ) -> (Vec<Value>, bool) {
        self.references_excluding(node, source, relationships, &|_| false)
    }

    /// Like [`Self::references`], without descending into nodes `skip`
    /// names (nested placements that report their own references).
    pub fn references_excluding(
        &self,
        node: &Node,
        source: &str,
        relationships: &RelationshipMap,
        skip: &dyn Fn(&Node) -> bool,
    ) -> (Vec<Value>, bool) {
        let mut found: Vec<(String, String)> = Vec::new();
        let truncated = collect_references(node, skip, &mut found);
        let references = found
            .iter()
            .map(|(attribute, id)| self.reference(source, relationships, attribute, id))
            .collect();
        (references, truncated)
    }

    fn reference(
        &self,
        source: &str,
        relationships: &RelationshipMap,
        attribute: &str,
        id: &str,
    ) -> Value {
        let attribute = clip(attribute, MAX_CHARS);
        let shown = clip(id, MAX_CHARS);
        match relationships.get(id) {
            None => json!({
                "rel_id": shown, "attribute": attribute, "role": null, "part": null,
                "target": null, "external": false, "missing": true,
            }),
            Some(relationship) if relationship.external => json!({
                "rel_id": shown, "attribute": attribute,
                "role": clip(relationship.role(), MAX_CHARS), "part": null,
                "target": clip(&relationship.target, MAX_PART_NAME_CHARS),
                "external": true, "missing": false,
            }),
            Some(relationship) => {
                let part = resolve_part_target(source, &relationship.target);
                json!({
                    "rel_id": shown, "attribute": attribute,
                    "role": clip(relationship.role(), MAX_CHARS),
                    "missing": !self.has_part(&part),
                    "part": self.canonical(&part),
                    "target": null, "external": false,
                })
            }
        }
    }
}

pub fn time_left(context: &ProbeContext) -> Option<String> {
    match context.check_time() {
        Err(DeckProbeError::BudgetExceeded(message)) => Some(message),
        _ => None,
    }
}

/// `(attribute, relationship id)` for every non-empty relationship attribute
/// under `node`, in document order. A markup-compatibility block contributes
/// only the branch [`alternate_branch`] picks. Returns whether the list was
/// cut at [`MAX_REFS_PER_PLACEMENT`].
pub fn collect_references(
    node: &Node,
    skip: &dyn Fn(&Node) -> bool,
    out: &mut Vec<(String, String)>,
) -> bool {
    for (namespace, name, value) in &node.attrs {
        if *namespace == Ns::R && !value.trim().is_empty() {
            let key = (name.clone(), value.clone());
            if !out.contains(&key) {
                if out.len() >= MAX_REFS_PER_PLACEMENT {
                    return true;
                }
                out.push(key);
            }
        }
    }
    for child in &node.children {
        if skip(child) {
            continue;
        }
        let truncated = if child.is(Ns::Mc, "AlternateContent") {
            alternate_branch(child).is_some_and(|branch| collect_references(branch, skip, out))
        } else {
            collect_references(child, skip, out)
        };
        if truncated {
            return true;
        }
    }
    false
}

/// What an `a:graphicData/@uri` holds.
pub fn graphic_kind(uri: Option<&str>) -> &'static str {
    let Some(uri) = uri else {
        return "unknown";
    };
    if uri.ends_with("/picture") {
        "picture"
    } else if uri.ends_with("/chart") || uri.ends_with("/chartex") {
        "chart"
    } else if uri.ends_with("/diagram") {
        "diagram"
    } else if uri.ends_with("/table") {
        "table"
    } else if uri.ends_with("/wordprocessingShape") {
        "shape"
    } else if uri.ends_with("/wordprocessingGroup") {
        "group"
    } else if uri.ends_with("/wordprocessingCanvas") || uri.ends_with("/lockedCanvas") {
        "canvas"
    } else if uri.ends_with("/wordprocessingInk") {
        "content_part"
    } else {
        "unknown"
    }
}

/// `a:graphic/a:graphicData/@uri` under `node`.
pub fn graphic_uri(node: &Node) -> Option<&str> {
    node.child(Ns::A, "graphic")?
        .child(Ns::A, "graphicData")?
        .attr("uri")
}

/// `{ id, name, hidden }` of the first `cNvPr` (or Word's `wp:docPr`) child.
pub fn identity(properties: Option<&Node>) -> (Option<String>, Option<String>, bool) {
    let Some(properties) = properties else {
        return (None, None, false);
    };
    (
        properties.attr("id").map(|id| clip(id, MAX_CHARS)),
        properties.attr("name").map(|name| clip(name, MAX_CHARS)),
        properties.attr("hidden").is_some_and(crate::tree::is_true),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphic_kinds_cover_word_excel_and_shared_drawingml() {
        assert_eq!(
            graphic_kind(Some(
                "http://schemas.openxmlformats.org/drawingml/2006/picture"
            )),
            "picture"
        );
        assert_eq!(
            graphic_kind(Some(
                "http://schemas.openxmlformats.org/drawingml/2006/chart"
            )),
            "chart"
        );
        assert_eq!(
            graphic_kind(Some(
                "http://schemas.microsoft.com/office/drawing/2014/chartex"
            )),
            "chart"
        );
        assert_eq!(
            graphic_kind(Some(
                "http://schemas.microsoft.com/office/word/2010/wordprocessingShape"
            )),
            "shape"
        );
        assert_eq!(
            graphic_kind(Some(
                "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"
            )),
            "group"
        );
        assert_eq!(
            graphic_kind(Some(
                "http://schemas.microsoft.com/office/drawing/2010/slicer"
            )),
            "unknown"
        );
        assert_eq!(graphic_kind(None), "unknown");
    }
}
