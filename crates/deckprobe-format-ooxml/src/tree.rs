//! A small namespace-resolved element tree for the OOXML inventories
//! (`powerpoint.slide_objects`, `powerpoint.slide_motion`, and the Word and
//! Excel drawing inventories).
//!
//! Parsing is bounded so a hostile part cannot exhaust the stack, the heap or
//! the time budget: element count, nesting depth and attributes per element
//! are capped, attribute duplicate checks (quadratic in quick-xml) are off,
//! and the caller's budget check runs while the part is parsed.

use quick_xml::NsReader;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;

pub const MAX_ELEMENTS: usize = 200_000;
pub const MAX_ELEMENT_DEPTH: usize = 256;
pub const MAX_ATTRIBUTES: usize = 512;
pub const MAX_NAMESPACE_BINDINGS: usize = 128;
const BUDGET_CHECK_INTERVAL: usize = 4_096;
const MAX_VALUE_TEXT: usize = 64;

fn keeps_text(node: &Node) -> bool {
    match node.ns {
        Ns::A => node.name == "t",
        Ns::Wp => matches!(node.name.as_str(), "posOffset" | "align"),
        Ns::Xdr => matches!(node.name.as_str(), "col" | "colOff" | "row" | "rowOff"),
        _ => false,
    }
}

fn push_text(node: &mut Node, text: &str) {
    if node.ns == Ns::A {
        node.text.push_str(text);
    } else if node.text.len() < MAX_VALUE_TEXT {
        node.text
            .push_str(&clip(text, MAX_VALUE_TEXT - node.text.len()));
    }
}

/// The OOXML namespaces the inventories match on. Transitional and Strict
/// spellings classify alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ns {
    /// No namespace, as for most attributes.
    None,
    /// PresentationML.
    P,
    /// DrawingML main.
    A,
    /// Office relationships, as in `r:id`.
    R,
    /// Markup compatibility.
    Mc,
    /// PowerPoint 2010 extensions.
    P14,
    /// WordprocessingML.
    W,
    /// DrawingML WordprocessingDrawing (`wp:inline`, `wp:anchor`).
    Wp,
    /// DrawingML SpreadsheetDrawing (`xdr:twoCellAnchor`).
    Xdr,
    /// SpreadsheetML.
    S,
    /// DrawingML picture.
    Pic,
    /// VML.
    V,
    Other,
}

impl Ns {
    /// A short label for keys such as `p14:dur`; empty for no namespace.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::P => "p",
            Self::A => "a",
            Self::R => "r",
            Self::Mc => "mc",
            Self::P14 => "p14",
            Self::W => "w",
            Self::Wp => "wp",
            Self::Xdr => "xdr",
            Self::S => "s",
            Self::Pic => "pic",
            Self::V => "v",
            Self::Other => "other",
        }
    }
}

pub fn classify(uri: &[u8]) -> Ns {
    match uri {
        b"http://schemas.openxmlformats.org/presentationml/2006/main"
        | b"http://purl.oclc.org/ooxml/presentationml/main" => Ns::P,
        b"http://schemas.openxmlformats.org/drawingml/2006/main"
        | b"http://purl.oclc.org/ooxml/drawingml/main" => Ns::A,
        b"http://schemas.openxmlformats.org/officeDocument/2006/relationships"
        | b"http://purl.oclc.org/ooxml/officeDocument/relationships" => Ns::R,
        b"http://schemas.openxmlformats.org/markup-compatibility/2006" => Ns::Mc,
        b"http://schemas.microsoft.com/office/powerpoint/2010/main" => Ns::P14,
        b"http://schemas.openxmlformats.org/wordprocessingml/2006/main"
        | b"http://purl.oclc.org/ooxml/wordprocessingml/main" => Ns::W,
        b"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
        | b"http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing" => Ns::Wp,
        b"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing"
        | b"http://purl.oclc.org/ooxml/drawingml/spreadsheetDrawing" => Ns::Xdr,
        b"http://schemas.openxmlformats.org/spreadsheetml/2006/main"
        | b"http://purl.oclc.org/ooxml/spreadsheetml/main" => Ns::S,
        b"http://schemas.openxmlformats.org/drawingml/2006/picture"
        | b"http://purl.oclc.org/ooxml/drawingml/picture" => Ns::Pic,
        b"urn:schemas-microsoft-com:vml" => Ns::V,
        _ => Ns::Other,
    }
}

fn resolved_namespace(resolved: &ResolveResult<'_>) -> Ns {
    match resolved {
        ResolveResult::Bound(namespace) => classify(namespace.as_ref()),
        ResolveResult::Unbound => Ns::None,
        ResolveResult::Unknown(_) => Ns::Other,
    }
}

/// A namespace-resolved element. Text is kept only where an inventory reads
/// it: DrawingML `a:t`, and the anchor values Word and Excel store as text.
#[derive(Debug)]
pub struct Node {
    pub ns: Ns,
    pub name: String,
    pub attrs: Vec<(Ns, String, String)>,
    pub children: Vec<Node>,
    pub text: String,
}

impl Node {
    pub fn is(&self, ns: Ns, name: &str) -> bool {
        self.ns == ns && self.name == name
    }

    pub fn child(&self, ns: Ns, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.is(ns, name))
    }

    /// The first child with this local name, in any namespace.
    pub fn child_named(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    /// Whether a descendant has this name. Bounded by [`MAX_ELEMENT_DEPTH`].
    pub fn descendant(&self, ns: Ns, name: &str) -> bool {
        self.children
            .iter()
            .any(|child| child.is(ns, name) || child.descendant(ns, name))
    }

    /// An attribute in no namespace, such as `id` or `name`.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attr_ns(Ns::None, name)
    }

    pub fn attr_ns(&self, ns: Ns, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(namespace, local, _)| *namespace == ns && local == name)
            .map(|(_, _, value)| value.as_str())
    }
}

/// The branch of an `mc:AlternateContent` block an inventory reads: the
/// first `mc:Choice`, or the `mc:Fallback` when there is no choice.
pub fn alternate_branch(node: &Node) -> Option<&Node> {
    node.child(Ns::Mc, "Choice")
        .or_else(|| node.child(Ns::Mc, "Fallback"))
}

#[derive(Debug)]
pub enum TreeError {
    Malformed(String),
    TooLarge(String),
    /// The caller's budget check failed while parsing.
    Budget(String),
}

impl TreeError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Malformed(_) => "malformed_xml",
            Self::TooLarge(_) => "node_limit",
            Self::Budget(_) => "budget_exceeded",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Malformed(message) | Self::TooLarge(message) | Self::Budget(message) => {
                message.clone()
            }
        }
    }
}

/// Counts parsing work and namespace bindings in scope. quick-xml resolves a
/// prefix by scanning the bindings in scope, so their number is capped, and
/// the time budget is charged per attribute as well as per event.
struct Meter<'b> {
    budget: &'b mut dyn FnMut() -> Option<String>,
    work: usize,
    scope: Vec<usize>,
    in_scope: usize,
}

impl<'b> Meter<'b> {
    fn new(budget: &'b mut dyn FnMut() -> Option<String>) -> Self {
        Self {
            budget,
            work: 0,
            scope: Vec::new(),
            in_scope: 0,
        }
    }

    fn charge(&mut self, units: usize) -> std::result::Result<(), TreeError> {
        let before = self.work / BUDGET_CHECK_INTERVAL;
        self.work += units;
        if self.work / BUDGET_CHECK_INTERVAL != before
            && let Some(message) = (self.budget)()
        {
            return Err(TreeError::Budget(message));
        }
        Ok(())
    }

    /// Accounts for an opening tag; `empty` tags close at once.
    fn open(&mut self, start: &BytesStart<'_>, empty: bool) -> std::result::Result<(), TreeError> {
        let mut attributes = 0;
        let mut declarations = 0;
        for attribute in start.attributes().with_checks(false) {
            let attribute = attribute.map_err(|error| TreeError::Malformed(error.to_string()))?;
            attributes += 1;
            let key = attribute.key.as_ref();
            if key == b"xmlns" || key.starts_with(b"xmlns:") {
                declarations += 1;
            }
        }
        self.charge(attributes)?;
        if self.in_scope + declarations > MAX_NAMESPACE_BINDINGS {
            return Err(TreeError::TooLarge(format!(
                "more than {MAX_NAMESPACE_BINDINGS} namespace declarations are in scope"
            )));
        }
        if !empty {
            self.scope.push(declarations);
            self.in_scope += declarations;
        }
        Ok(())
    }

    fn close(&mut self) {
        if let Some(declarations) = self.scope.pop() {
            self.in_scope -= declarations;
        }
    }
}

/// Parses `xml` into a tree. `budget` runs every few thousand units of work
/// and returns a message when the probe's time budget is spent.
pub fn parse_tree(
    xml: &str,
    budget: &mut dyn FnMut() -> Option<String>,
) -> std::result::Result<Node, TreeError> {
    parse_projected(xml, budget, |_, _, _| true)
}

/// Keep a subset of the XML tree without skipping validation and resource
/// limits in discarded subtrees. The root is always retained.
pub fn parse_projected(
    xml: &str,
    budget: &mut dyn FnMut() -> Option<String>,
    mut retain: impl FnMut(&[Node], Ns, &[u8]) -> bool,
) -> std::result::Result<Node, TreeError> {
    let mut skipped = 0usize;
    let mut reader = NsReader::from_str(xml);
    let mut meter = Meter::new(budget);
    let mut stack: Vec<Node> = Vec::new();
    let mut root = None;
    let mut elements = 0usize;
    loop {
        meter.charge(1)?;
        let (resolved, event) = reader
            .read_resolved_event()
            .map_err(|error| TreeError::Malformed(error.to_string()))?;
        let namespace = resolved_namespace(&resolved);
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(start) | Event::Empty(start) => {
                meter.open(&start, empty)?;
                elements += 1;
                if elements > MAX_ELEMENTS {
                    return Err(TreeError::TooLarge(format!(
                        "the part has more than {MAX_ELEMENTS} XML elements"
                    )));
                }
                if stack.len() + skipped >= MAX_ELEMENT_DEPTH {
                    return Err(TreeError::TooLarge(format!(
                        "the part nests XML elements deeper than {MAX_ELEMENT_DEPTH} levels"
                    )));
                }
                if skipped > 0
                    || (!stack.is_empty()
                        && !retain(&stack, namespace, start.local_name().as_ref()))
                {
                    validate_skipped(&reader, &start)?;
                    if !empty {
                        skipped += 1;
                    }
                    continue;
                }
                let node = element(&reader, namespace, &start)?;
                if empty {
                    attach(&mut stack, &mut root, node);
                } else {
                    stack.push(node);
                }
            }
            Event::End(_) => {
                meter.close();
                if skipped > 0 {
                    skipped -= 1;
                    continue;
                }
                let node = stack
                    .pop()
                    .ok_or_else(|| TreeError::Malformed("unbalanced end tag".to_owned()))?;
                attach(&mut stack, &mut root, node);
            }
            Event::Eof => break,
            _ if skipped > 0 => continue,
            Event::Text(text) => {
                if let Some(top) = stack.last_mut().filter(|top| keeps_text(top)) {
                    let text = text
                        .decode()
                        .map_err(|error| TreeError::Malformed(error.to_string()))?;
                    push_text(top, &text);
                }
            }
            Event::CData(data) => {
                if let Some(top) = stack.last_mut().filter(|top| keeps_text(top)) {
                    let data = data
                        .decode()
                        .map_err(|error| TreeError::Malformed(error.to_string()))?;
                    push_text(top, &data);
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(top) = stack.last_mut().filter(|top| keeps_text(top)) {
                    let text = resolve_reference(&reference)?;
                    push_text(top, &text);
                }
            }
            _ => {}
        }
    }
    if skipped > 0 || !stack.is_empty() {
        return Err(TreeError::Malformed("unclosed element".to_owned()));
    }
    root.ok_or_else(|| TreeError::Malformed("no document element".to_owned()))
}

fn validate_skipped(
    reader: &NsReader<&[u8]>,
    start: &BytesStart<'_>,
) -> std::result::Result<(), TreeError> {
    let mut count = 0;
    for attr in start.attributes().with_checks(false) {
        let attr = attr.map_err(|e| TreeError::Malformed(e.to_string()))?;
        let key = attr.key.as_ref();
        if key == b"xmlns" || key.starts_with(b"xmlns:") {
            continue;
        }
        count += 1;
        if count > MAX_ATTRIBUTES {
            return Err(TreeError::TooLarge(format!(
                "an element has more than {MAX_ATTRIBUTES} attributes"
            )));
        }
        if attr.value.contains(&b'&') {
            attr.decode_and_unescape_value(reader.decoder())
                .map_err(|e| TreeError::Malformed(e.to_string()))?;
        }
    }
    Ok(())
}

fn resolve_reference(
    reference: &quick_xml::events::BytesRef<'_>,
) -> std::result::Result<String, TreeError> {
    if let Ok(Some(character)) = reference.resolve_char_ref() {
        return Ok(character.to_string());
    }
    let name = reference
        .decode()
        .map_err(|error| TreeError::Malformed(error.to_string()))?;
    Ok(match name.as_ref() {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        _ => "",
    }
    .to_owned())
}

/// What [`extract`] found in a large part.
#[derive(Debug, Default)]
pub struct Extracted {
    /// Selected elements outside any `mc:Fallback`, in document order.
    pub elements: Vec<Node>,
    /// Elements `count` matched outside any `mc:Fallback` and outside a
    /// selected element, by local name.
    pub counted: std::collections::BTreeMap<String, usize>,
    /// Why the scan stopped early (a limit or the budget); what was found
    /// before that is kept.
    pub stopped: Option<TreeError>,
}

/// Streams a part that may be too large for [`parse_tree`], such as a Word
/// body, and builds trees only for the elements `select` names. Elements
/// inside an `mc:Fallback` are skipped because their `mc:Choice` sibling
/// already carries the same content. The selected subtrees share the
/// [`MAX_ELEMENTS`] limit; reaching it, or the budget, ends the scan with the
/// complete subtrees found so far. Malformed XML is an error.
pub fn extract(
    xml: &str,
    budget: &mut dyn FnMut() -> Option<String>,
    select: &dyn Fn(Ns, &str) -> bool,
    count: &dyn Fn(Ns, &str) -> bool,
) -> std::result::Result<Extracted, TreeError> {
    let mut extracted = Extracted::default();
    match extract_into(xml, budget, select, count, &mut extracted) {
        Ok(()) => Ok(extracted),
        Err(error @ (TreeError::TooLarge(_) | TreeError::Budget(_))) => {
            extracted.stopped = Some(error);
            Ok(extracted)
        }
        Err(error) => Err(error),
    }
}

fn extract_into(
    xml: &str,
    budget: &mut dyn FnMut() -> Option<String>,
    select: &dyn Fn(Ns, &str) -> bool,
    count: &dyn Fn(Ns, &str) -> bool,
    extracted: &mut Extracted,
) -> std::result::Result<(), TreeError> {
    let mut reader = NsReader::from_str(xml);
    let mut meter = Meter::new(budget);
    // Open elements outside a selected subtree: whether each is an mc:Fallback.
    let mut outer: Vec<bool> = Vec::new();
    let mut fallbacks = 0usize;
    let mut stack: Vec<Node> = Vec::new();
    let mut elements = 0usize;
    loop {
        meter.charge(1)?;
        let (resolved, event) = reader
            .read_resolved_event()
            .map_err(|error| TreeError::Malformed(error.to_string()))?;
        let namespace = resolved_namespace(&resolved);
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(start) | Event::Empty(start) => {
                meter.open(&start, empty)?;
                let name = start.local_name();
                let name = String::from_utf8_lossy(name.as_ref());
                if !stack.is_empty() || (fallbacks == 0 && select(namespace, &name)) {
                    elements += 1;
                    if elements > MAX_ELEMENTS {
                        return Err(TreeError::TooLarge(format!(
                            "selected elements exceed {MAX_ELEMENTS} XML elements"
                        )));
                    }
                    if stack.len() >= MAX_ELEMENT_DEPTH {
                        return Err(TreeError::TooLarge(format!(
                            "a selected element nests deeper than {MAX_ELEMENT_DEPTH} levels"
                        )));
                    }
                    let node = element(&reader, namespace, &start)?;
                    if empty {
                        finish_subtree(&mut stack, extracted, node);
                    } else {
                        stack.push(node);
                    }
                    continue;
                }
                if fallbacks == 0 && count(namespace, &name) {
                    *extracted.counted.entry(name.to_string()).or_insert(0) += 1;
                }
                if !empty {
                    let fallback = namespace == Ns::Mc && name == "Fallback";
                    fallbacks += usize::from(fallback);
                    outer.push(fallback);
                }
            }
            Event::End(_) => {
                meter.close();
                if let Some(node) = stack.pop() {
                    finish_subtree(&mut stack, extracted, node);
                } else if let Some(fallback) = outer.pop() {
                    fallbacks -= usize::from(fallback);
                } else {
                    return Err(TreeError::Malformed("unbalanced end tag".to_owned()));
                }
            }
            Event::Text(text) => {
                if let Some(top) = stack.last_mut().filter(|top| keeps_text(top)) {
                    let text = text
                        .decode()
                        .map_err(|error| TreeError::Malformed(error.to_string()))?;
                    push_text(top, &text);
                }
            }
            Event::CData(data) => {
                if let Some(top) = stack.last_mut().filter(|top| keeps_text(top)) {
                    let data = data
                        .decode()
                        .map_err(|error| TreeError::Malformed(error.to_string()))?;
                    push_text(top, &data);
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(top) = stack.last_mut().filter(|top| keeps_text(top)) {
                    let text = resolve_reference(&reference)?;
                    push_text(top, &text);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() || !outer.is_empty() {
        return Err(TreeError::Malformed("unclosed element".to_owned()));
    }
    Ok(())
}

fn finish_subtree(stack: &mut [Node], extracted: &mut Extracted, node: Node) {
    match stack.last_mut() {
        Some(parent) => parent.children.push(node),
        None => extracted.elements.push(node),
    }
}

fn attach(stack: &mut [Node], root: &mut Option<Node>, node: Node) {
    match stack.last_mut() {
        Some(parent) => parent.children.push(node),
        None => {
            if root.is_none() {
                *root = Some(node);
            }
        }
    }
}

fn element(
    reader: &NsReader<&[u8]>,
    ns: Ns,
    start: &BytesStart<'_>,
) -> std::result::Result<Node, TreeError> {
    let name = String::from_utf8_lossy(start.local_name().as_ref()).into_owned();
    let mut attrs = Vec::new();
    // Duplicate-attribute checks are quadratic; well-formedness of attribute
    // names does not change what an inventory reports.
    for attribute in start.attributes().with_checks(false) {
        let attribute = attribute.map_err(|error| TreeError::Malformed(error.to_string()))?;
        if attribute.key.as_ref() == b"xmlns" || attribute.key.as_ref().starts_with(b"xmlns:") {
            continue;
        }
        if attrs.len() >= MAX_ATTRIBUTES {
            return Err(TreeError::TooLarge(format!(
                "an element has more than {MAX_ATTRIBUTES} attributes"
            )));
        }
        let (resolved, local) = reader.resolve_attribute(attribute.key);
        let namespace = resolved_namespace(&resolved);
        let value = attribute
            .decode_and_unescape_value(reader.decoder())
            .map_err(|error| TreeError::Malformed(error.to_string()))?
            .into_owned();
        attrs.push((
            namespace,
            String::from_utf8_lossy(local.as_ref()).into_owned(),
            value,
        ));
    }
    Ok(Node {
        ns,
        name,
        attrs,
        children: Vec::new(),
        text: String::new(),
    })
}

pub fn integer(value: Option<&str>) -> Option<i64> {
    value?.trim().parse().ok()
}

pub fn is_true(value: &str) -> bool {
    matches!(value, "1" | "true" | "on")
}

pub fn is_false(value: &str) -> bool {
    matches!(value, "0" | "false" | "off")
}

/// Cuts `value` to `max` characters.
pub fn clip(value: &str, max: usize) -> String {
    match value.char_indices().nth(max) {
        Some((index, _)) => value[..index].to_owned(),
        None => value.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_checks_discarded_markup_and_limits() {
        for xml in [
            "<r><ignored><x></ignored></r>",
            "<r><ignored a='&bad;'/></r>",
        ] {
            assert!(parse_projected(xml, &mut || None, |_, _, _| false).is_err());
        }
        let deep = format!(
            "<r>{}{}</r>",
            "<x>".repeat(MAX_ELEMENT_DEPTH),
            "</x>".repeat(MAX_ELEMENT_DEPTH)
        );
        assert!(matches!(
            parse_projected(&deep, &mut || None, |_, _, _| false),
            Err(TreeError::TooLarge(_))
        ));
    }

    fn no_budget() -> Option<String> {
        None
    }

    #[test]
    fn nesting_depth_is_bounded_before_any_recursion() {
        let deep = format!(
            "{}{}",
            "<a>".repeat(MAX_ELEMENT_DEPTH + 10),
            "</a>".repeat(MAX_ELEMENT_DEPTH + 10)
        );
        assert!(matches!(
            parse_tree(&deep, &mut no_budget),
            Err(TreeError::TooLarge(_))
        ));
        let fine = format!(
            "{}{}",
            "<a>".repeat(MAX_ELEMENT_DEPTH - 1),
            "</a>".repeat(MAX_ELEMENT_DEPTH - 1)
        );
        assert!(parse_tree(&fine, &mut no_budget).is_ok());
    }

    #[test]
    fn attribute_count_is_bounded_and_duplicates_do_not_cost_quadratic_time() {
        let many = (0..MAX_ATTRIBUTES + 1)
            .map(|index| format!(r#" a{index}="1""#))
            .collect::<String>();
        assert!(matches!(
            parse_tree(&format!("<x{many}/>"), &mut no_budget),
            Err(TreeError::TooLarge(_))
        ));
        let duplicates = r#" a="1""#.repeat(MAX_ATTRIBUTES);
        assert!(parse_tree(&format!("<x{duplicates}/>"), &mut no_budget).is_ok());
    }

    #[test]
    fn namespace_bindings_in_scope_are_bounded_but_local_redeclarations_are_fine() {
        let declarations = (0..MAX_NAMESPACE_BINDINGS + 1)
            .map(|index| format!(r#" xmlns:n{index}="urn:{index}""#))
            .collect::<String>();
        assert!(matches!(
            parse_tree(&format!("<x{declarations}/>"), &mut no_budget),
            Err(TreeError::TooLarge(_))
        ));
        // Word redeclares a: and pic: on every picture; that never piles up.
        let pictures =
            r#"<g xmlns:a="urn:a"><p xmlns:pic="urn:p"/></g>"#.repeat(MAX_NAMESPACE_BINDINGS * 4);
        assert!(parse_tree(&format!("<r>{pictures}</r>"), &mut no_budget).is_ok());
    }

    #[test]
    fn attributes_are_charged_to_the_budget() {
        let wide = (0..MAX_ATTRIBUTES)
            .map(|index| format!(r#" a{index}="1""#))
            .collect::<String>();
        let xml = format!(
            "<r>{}</r>",
            format!("<x{wide}/>").repeat(BUDGET_CHECK_INTERVAL / MAX_ATTRIBUTES + 2)
        );
        let mut calls = 0;
        let result = parse_tree(&xml, &mut || {
            calls += 1;
            Some("timeout".to_owned())
        });
        assert!(matches!(result, Err(TreeError::Budget(_))));
        assert_eq!(calls, 1);
    }

    #[test]
    fn extract_keeps_what_it_found_when_a_limit_stops_it() {
        let drawings = r#"<d><e/></d>"#.repeat(MAX_ELEMENTS);
        let extracted = extract(
            &format!("<r>{drawings}</r>"),
            &mut no_budget,
            &|_, name| name == "d",
            &|_, _| false,
        )
        .unwrap();
        assert!(matches!(extracted.stopped, Some(TreeError::TooLarge(_))));
        assert_eq!(extracted.elements.len(), MAX_ELEMENTS / 2);
    }

    #[test]
    fn the_budget_check_can_stop_a_long_parse() {
        let long = format!("<r>{}</r>", "<a/>".repeat(BUDGET_CHECK_INTERVAL * 2));
        let mut calls = 0;
        let result = parse_tree(&long, &mut || {
            calls += 1;
            Some("timeout".to_owned())
        });
        assert!(matches!(result, Err(TreeError::Budget(_))));
        assert_eq!(calls, 1);
    }

    #[test]
    fn extract_builds_only_selected_subtrees_and_skips_fallbacks() {
        let xml = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><w:body>
            <w:p><w:r><w:drawing><wp:inline><wp:extent cx="1" cy="2"/></wp:inline></w:drawing></w:r></w:p>
            <w:p><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor><wp:positionH relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionH></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict/><w:drawing/></mc:Fallback></mc:AlternateContent></w:r></w:p>
            <w:p><w:r><w:pict/></w:r></w:p></w:body></w:document>"#;
        let extracted = extract(
            xml,
            &mut no_budget,
            &|ns, name| ns == Ns::W && name == "drawing",
            &|ns, name| ns == Ns::W && name == "pict",
        )
        .unwrap();
        assert_eq!(extracted.elements.len(), 2);
        let anchor = extracted.elements[1].child(Ns::Wp, "anchor").unwrap();
        let offset = anchor
            .child(Ns::Wp, "positionH")
            .unwrap()
            .child(Ns::Wp, "posOffset")
            .unwrap();
        assert_eq!(offset.text, "914400");
        assert_eq!(
            extracted.counted.get("pict"),
            Some(&1),
            "the fallback pict is not counted"
        );
    }

    #[test]
    fn clip_counts_characters_not_bytes() {
        assert_eq!(clip("héllo", 2), "hé");
        assert_eq!(clip("hi", 5), "hi");
    }
}
