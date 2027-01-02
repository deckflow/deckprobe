//! Dispatch by the main OPC part and its own content type. Embedded parts,
//! filenames, VBA project presence and unrelated overrides cannot vote.
use super::*;
use quick_xml::{NsReader, name::ResolveResult};

const TYPES: &str = "[Content_Types].xml";
const ROOT_RELS: &str = "_rels/.rels";
pub const MAIN_PARTS: [&str; 4] = [
    "word/document.xml",
    "xl/workbook.xml",
    "xl/workbook.bin",
    "ppt/presentation.xml",
];

/// Package MIME types and main-part MIME types differ, especially for macros.
fn main_profile(part: &str, content_type: &str) -> Option<OoxmlDetection> {
    use OoxmlFamily::*;
    let (family, profile) = match (part, content_type) {
        (
            "word/document.xml",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
        ) => (Word, DOCX),
        (
            "word/document.xml",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml",
        ) => (Word, DOTX),
        ("word/document.xml", "application/vnd.ms-word.document.macroenabled.main+xml") => {
            (Word, DOCM)
        }
        ("word/document.xml", "application/vnd.ms-word.template.macroenabledtemplate.main+xml") => {
            (Word, DOTM)
        }
        (
            "xl/workbook.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
        ) => (Excel, XLSX),
        (
            "xl/workbook.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml",
        ) => (Excel, XLTX),
        ("xl/workbook.xml", "application/vnd.ms-excel.sheet.macroenabled.main+xml") => {
            (Excel, XLSM)
        }
        ("xl/workbook.xml", "application/vnd.ms-excel.template.macroenabled.main+xml") => {
            (Excel, XLTM)
        }
        ("xl/workbook.bin", "application/vnd.ms-excel.sheet.binary.macroenabled.main") => {
            (Excel, XLSB)
        }
        (
            "ppt/presentation.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
        ) => (PowerPoint, PPTX),
        (
            "ppt/presentation.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.slideshow.main+xml",
        ) => (PowerPoint, PPSX),
        (
            "ppt/presentation.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.template.main+xml",
        ) => (PowerPoint, POTX),
        (
            "ppt/presentation.xml",
            "application/vnd.ms-powerpoint.presentation.macroenabled.main+xml",
        ) => (PowerPoint, PPTM),
        (
            "ppt/presentation.xml",
            "application/vnd.ms-powerpoint.slideshow.macroenabled.main+xml",
        ) => (PowerPoint, PPSM),
        (
            "ppt/presentation.xml",
            "application/vnd.ms-powerpoint.template.macroenabled.main+xml",
        ) => (PowerPoint, POTM),
        _ => return None,
    };
    Some(OoxmlDetection { family, profile })
}

impl<R: Read + Seek> OoxmlSession<R> {
    pub fn detect_profile(&mut self, context: &ProbeContext) -> Result<OoxmlDetection> {
        if let Some(detected) = &self.detection {
            return Ok(detected.clone());
        }
        let candidates = MAIN_PARTS
            .into_iter()
            .filter(|part| self.has_entry(part))
            .collect::<Vec<_>>();
        if !self.has_entry(TYPES) {
            return Err(if candidates.is_empty() {
                DeckProbeError::UnsupportedFormat("ZIP has no supported document markers".into())
            } else {
                DeckProbeError::MalformedInput(format!("missing {TYPES}"))
            });
        }
        let types = self.part_content_types(context)?;
        // A root relationship can disambiguate an embedded workbook from
        // the outer document. Minimal packages may omit this relationship.
        let root = self
            .read_text(context, ROOT_RELS)?
            .map(|xml| office_relationship(&xml, context))
            .transpose()?
            .flatten();
        self.root_conformance = root.as_ref().map(|rel| rel.conformance);
        // OPC part names are case-insensitive.
        let linked = root.as_ref().map(|rel| {
            candidates
                .iter()
                .copied()
                .find(|part| part.eq_ignore_ascii_case(&rel.target))
                .unwrap_or(&rel.target)
        });
        let main = match (linked, candidates.as_slice()) {
            (Some(target), _) if candidates.contains(&target) => target,
            (Some(target), _) if self.stored_name(target).is_none() => {
                return Err(DeckProbeError::MalformedInput(
                    "officeDocument references a missing main part".into(),
                ));
            }
            (Some(_), _) => {
                return Err(DeckProbeError::UnsupportedFormat(
                    "unsupported officeDocument main part".into(),
                ));
            }
            (None, [only]) => *only,
            (None, []) if MAIN_PARTS.iter().any(|k| types.overrides.contains_key(*k)) => {
                return Err(DeckProbeError::MalformedInput(
                    "declared Office main part is missing".into(),
                ));
            }
            (None, []) => {
                return Err(DeckProbeError::UnsupportedFormat(
                    "OPC package contains no supported Office main part".into(),
                ));
            }
            (None, _) => {
                return Err(DeckProbeError::MalformedInput(
                    "ambiguous Office main parts without a unique root relationship".into(),
                ));
            }
        };
        let extension = main.rsplit_once('.').map_or("", |(_, extension)| extension);
        let (key, content_type) = types
            .overrides
            .get_key_value(main)
            .or_else(|| types.defaults.get_key_value(extension))
            .ok_or_else(|| DeckProbeError::MalformedInput(format!("no content type for {main}")))?;
        if types.conflicts.contains(key) {
            return Err(DeckProbeError::MalformedInput(format!(
                "conflicting content types for {main}"
            )));
        }
        let detected = main_profile(main, content_type).ok_or_else(|| {
            if MAIN_PARTS
                .iter()
                .any(|part| main_profile(part, content_type).is_some())
            {
                DeckProbeError::MalformedInput(format!("content type conflicts with {main}"))
            } else {
                DeckProbeError::UnsupportedFormat(format!(
                    "unsupported Office content type for {main}"
                ))
            }
        })?;
        context.check_time()?;
        self.detection = Some(detected.clone());
        Ok(detected)
    }
}

struct OfficeRelationship {
    target: String,
    conformance: &'static str,
}

fn office_relationship(xml: &str, context: &ProbeContext) -> Result<Option<OfficeRelationship>> {
    let mut target = None;
    visit_entries(
        xml,
        "Relationships",
        "http://schemas.openxmlformats.org/package/2006/relationships",
        &mut || context.check_time(),
        |name, attrs| {
            if name == "Relationship" {
                let conformance = match attrs.get("Type").map(String::as_str) {
                    Some(
                        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument",
                    ) => "transitional",
                    Some(
                        "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument",
                    ) => "strict",
                    _ => return Ok(()),
                };
                let Some(raw) = attrs.get("Target") else {
                    return Err(DeckProbeError::MalformedInput(
                        "missing officeDocument target".into(),
                    ));
                };
                // Some producers write Windows separators.
                let raw = raw.replace('\\', "/");
                let decoded = percent_decode(&raw);
                if attrs
                    .get("TargetMode")
                    .is_some_and(|mode| !mode.eq_ignore_ascii_case("internal"))
                    || decoded.is_empty()
                    || decoded.contains([':', '\\', '?', '#'])
                    || decoded.starts_with("//")
                    || decoded.split('/').any(|p| p == "..")
                {
                    return Err(DeckProbeError::MalformedInput(
                        "officeDocument must reference an internal main part".into(),
                    ));
                }
                let found = OfficeRelationship {
                    target: resolve_part_target("", &raw),
                    conformance,
                };
                // Repeating the same relationship is harmless.
                match &target {
                    None => target = Some(found),
                    Some(first) if first.target.eq_ignore_ascii_case(&found.target) => {}
                    Some(_) => {
                        return Err(DeckProbeError::MalformedInput(
                            "multiple officeDocument root relationships".into(),
                        ));
                    }
                }
            }
            Ok(())
        },
    )?;
    Ok(target)
}

pub(super) fn parse_part_content_types(
    xml: &str,
    check: &mut impl FnMut() -> Result<()>,
) -> Result<PartContentTypes> {
    let mut types = PartContentTypes::default();
    visit_entries(
        xml,
        "Types",
        "http://schemas.openxmlformats.org/package/2006/content-types",
        check,
        |name, attrs| {
            let (table, key) = match name {
                "Default" => (&mut types.defaults, "Extension"),
                "Override" => (&mut types.overrides, "PartName"),
                _ => return Ok(()),
            };
            let (Some(part), Some(content)) = (attrs.get(key), attrs.get("ContentType")) else {
                return Ok(());
            };
            // Extensions compare without case, so `jpg` and `JPG` are one entry.
            let part = part.trim_start_matches('/').to_ascii_lowercase();
            let content = content.split(';').next().unwrap_or_default();
            let content = content.trim().to_ascii_lowercase();
            if let Some(previous) = table.insert(part.clone(), content.clone())
                && previous != content
            {
                types.conflicts.insert(part);
            }
            Ok(())
        },
    )?;
    Ok(types)
}

// Both OPC manifests are flat. Read only direct children of the expected root
// in the expected namespace. Skip everything else: office suites open files
// with extra markup, and it cannot change what the known entries say.
fn visit_entries(
    xml: &str,
    root: &str,
    namespace: &str,
    check: &mut impl FnMut() -> Result<()>,
    mut visit: impl FnMut(&str, &BTreeMap<String, String>) -> Result<()>,
) -> Result<()> {
    let invalid = || DeckProbeError::MalformedInput(format!("invalid OPC {root} XML"));
    let mut reader = NsReader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    let mut seen_root = false;
    let mut depth = 0usize;
    let mut events = 0usize;
    loop {
        events += 1;
        if events.is_multiple_of(512) {
            check()?;
        }
        let (ns, event) = reader.read_resolved_event().map_err(|_| invalid())?;
        match event {
            Event::Start(start) => {
                let valid_ns = match ns {
                    ResolveResult::Bound(uri) => uri.as_ref() == namespace.as_bytes(),
                    ResolveResult::Unbound => true,
                    ResolveResult::Unknown(_) => false,
                };
                let local = start.local_name();
                let name = std::str::from_utf8(local.as_ref()).map_err(|_| invalid())?;
                if depth == 0 && (seen_root || !valid_ns || name != root) {
                    return Err(invalid());
                }
                seen_root = true;
                depth += 1;
                if depth != 2 || !valid_ns {
                    continue;
                }
                let mut attributes = BTreeMap::new();
                for (i, attr) in start.attributes().enumerate() {
                    if i >= 64 {
                        return Err(invalid());
                    }
                    let attr = attr.map_err(|_| invalid())?;
                    let key = std::str::from_utf8(attr.key.as_ref()).map_err(|_| invalid())?;
                    let value = attr
                        .decode_and_unescape_value(reader.decoder())
                        .map_err(|_| invalid())?;
                    attributes.insert(key.to_owned(), value.into_owned());
                }
                visit(name, &attributes)?;
            }
            Event::End(_) => depth = depth.checked_sub(1).ok_or_else(invalid)?,
            Event::Eof if seen_root && depth == 0 => return check(),
            Event::Eof => return Err(invalid()),
            _ => {}
        }
    }
}
