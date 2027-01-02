use std::collections::{BTreeMap, BTreeSet};

use deckprobe_core::{
    BoxedProbeReader, BudgetedReader, Confidence, DeckProbeError, Evidence, ExecutionPlan,
    FormatDriver, FormatProfile, OptionSpec, PathDescriptor, Prepared, ProbeContext, ProbeLevel,
    ProbeRequest, Result, TargetScope, TargetSpec, TargetStatus, common_target_specs,
};
use office_oxide::cfb::{CfbReader, EntryType};
use office_oxide::doc::DocDocument;
use office_oxide::ppt::{PptDocument, TextType};
use office_oxide::xls::XlsDocument;
use serde_json::json;

type CompoundFile = CfbReader<BudgetedReader<BoxedProbeReader>>;

pub const LEGACY_DOC: FormatProfile = FormatProfile {
    driver: "office-legacy",
    format: "office-legacy",
    profile: "doc",
    mime_type: "application/msword",
    extensions: &["doc", "dot"],
};
pub const LEGACY_XLS: FormatProfile = FormatProfile {
    driver: "office-legacy",
    format: "office-legacy",
    profile: "xls",
    mime_type: "application/vnd.ms-excel",
    extensions: &["xls", "xlt"],
};
pub const LEGACY_PPT: FormatProfile = FormatProfile {
    driver: "office-legacy",
    format: "office-legacy",
    profile: "ppt",
    mime_type: "application/vnd.ms-powerpoint",
    extensions: &["ppt", "pps", "pot"],
};
pub const ENCRYPTED_OOXML: FormatProfile = FormatProfile {
    driver: "office-legacy",
    format: "office-open-xml",
    profile: "encrypted-ooxml",
    mime_type: "application/x-ole-storage",
    extensions: &[
        "docx", "docm", "dotx", "dotm", "xlsx", "xlsm", "xltx", "xltm", "xlsb", "pptx", "pptm",
        "ppsx", "ppsm", "potx", "potm",
    ],
};

pub struct OfficeLegacyDriver {
    prepared: Prepared<CompoundFile>,
    profile: FormatProfile,
}

impl OfficeLegacyDriver {
    pub fn new(profile: FormatProfile) -> Self {
        Self {
            profile,
            prepared: Prepared::default(),
        }
    }

    pub fn detect(context: &mut ProbeContext) -> Result<Self> {
        let (cfb, profile) = open_compound_file(context)?;
        Ok(Self {
            profile,
            prepared: Prepared::new(context, cfb),
        })
    }

    fn subtype_target(&self) -> &'static [&'static str] {
        match self.profile.profile {
            "doc" => &["word.is_template"],
            "xls" => &["excel.is_template"],
            "ppt" => &["powerpoint.presentation_kind"],
            _ => &[],
        }
    }

    fn profile_targets(&self) -> Vec<TargetSpec> {
        use ProbeLevel::Metadata;
        use TargetScope::Format;
        match self.profile.profile {
            "doc" => vec![
                TargetSpec::new(
                    "word.page_count",
                    "Last saved page count",
                    "u64|null",
                    Format,
                    Metadata,
                ),
                TargetSpec::new(
                    "word.word_count",
                    "Extracted word count",
                    "u64|null",
                    Format,
                    Metadata,
                ),
                TargetSpec::new(
                    "word.character_count",
                    "Extracted character count",
                    "u64|null",
                    Format,
                    Metadata,
                ),
                TargetSpec::new(
                    "word.paragraph_count",
                    "Extracted paragraph count",
                    "u64|null",
                    Format,
                    Metadata,
                ),
                TargetSpec::new(
                    "word.is_template",
                    "Whether the suffix is a Word template",
                    "bool",
                    Format,
                    Metadata,
                ),
            ],
            "xls" => vec![
                TargetSpec::new(
                    "excel.sheet_count",
                    "Workbook sheet count",
                    "u64|null",
                    Format,
                    Metadata,
                ),
                TargetSpec::new(
                    "excel.sheet_names",
                    "Workbook sheet names in order",
                    "string[]|null",
                    Format,
                    Metadata,
                ),
                TargetSpec::new(
                    "excel.is_template",
                    "Whether the suffix is an Excel template",
                    "bool",
                    Format,
                    Metadata,
                ),
                TargetSpec::new(
                    "excel.binary_workbook",
                    "Whether the workbook uses a binary main stream",
                    "bool",
                    Format,
                    Metadata,
                ),
            ],
            "ppt" => vec![
                TargetSpec::new(
                    "powerpoint.slide_count",
                    "Logical slide count",
                    "u64|null",
                    Format,
                    Metadata,
                ),
                TargetSpec::new(
                    "powerpoint.notes_slide_count",
                    "Slides with speaker notes",
                    "u64|null",
                    Format,
                    Metadata,
                ),
                TargetSpec::new(
                    "powerpoint.presentation_kind",
                    "Suffix hint only: presentation/show/template",
                    "string",
                    Format,
                    Metadata,
                ),
            ],
            _ => Vec::new(),
        }
    }

    fn statistic_targets(&self) -> &'static [&'static str] {
        match self.profile.profile {
            "doc" => &[
                "word.page_count",
                "word.word_count",
                "word.character_count",
                "word.paragraph_count",
            ],
            "xls" => &[
                "excel.sheet_count",
                "excel.sheet_names",
                "excel.binary_workbook",
            ],
            "ppt" => &["powerpoint.slide_count", "powerpoint.notes_slide_count"],
            _ => &[],
        }
    }
}

impl FormatDriver for OfficeLegacyDriver {
    fn id(&self) -> &'static str {
        "office-legacy"
    }

    fn profile(&self) -> &FormatProfile {
        &self.profile
    }

    fn targets(&self) -> Vec<TargetSpec> {
        let mut targets = common_target_specs();
        targets.extend([
            TargetSpec::new(
                "office.document_kind",
                "Office family: word/excel/powerpoint",
                "string",
                TargetScope::Office,
                ProbeLevel::Header,
            ),
            TargetSpec::new(
                "office.legacy_kind",
                "Validated legacy Word/Excel/PowerPoint kind",
                "string",
                TargetScope::Format,
                ProbeLevel::Header,
            ),
            TargetSpec::new(
                "office.cfb_container",
                "Compound File Binary container detected",
                "bool",
                TargetScope::Format,
                ProbeLevel::Header,
            ),
            TargetSpec::new(
                "office.cfb_entry_count",
                "CFB directory entry count",
                "u64",
                TargetScope::Format,
                ProbeLevel::Metadata,
            ),
            TargetSpec::new(
                "office.content_probe_supported",
                "Binary content probing available",
                "bool",
                TargetScope::Format,
                ProbeLevel::Header,
            ),
        ]);
        targets.extend(self.profile_targets());
        targets
    }

    fn options(&self) -> Vec<OptionSpec> {
        Vec::new()
    }

    fn default_targets(&self, level: ProbeLevel) -> BTreeSet<String> {
        let mut targets = [
            "document.format",
            "document.format_profile",
            "document.mime_type",
            "document.file_size",
            "document.extension",
            "document.extension_matches",
            "security.encrypted",
            "office.document_kind",
            "office.legacy_kind",
            "office.cfb_container",
            "office.content_probe_supported",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
        if level >= ProbeLevel::Metadata {
            targets.extend(
                [
                    "document.title",
                    "document.author",
                    "document.application",
                    "security.has_macros",
                    "office.cfb_entry_count",
                ]
                .into_iter()
                .map(str::to_owned),
            );
            targets.extend(
                self.statistic_targets()
                    .iter()
                    .map(|value| (*value).to_owned()),
            );
        }
        targets
    }

    fn paths(&self, request: &ProbeRequest) -> Result<Vec<PathDescriptor>> {
        self.validate_options(request)?;
        Ok(vec![
            PathDescriptor::new(
                "office_legacy.cfb_inventory",
                &[
                    "document.format",
                    "document.format_profile",
                    "document.mime_type",
                    "document.file_size",
                    "document.extension",
                    "document.extension_matches",
                    "security.encrypted",
                    "security.has_macros",
                    "security.password_protected",
                    "security.has_embedded_files",
                    "office.document_kind",
                    "office.legacy_kind",
                    "office.cfb_container",
                    "office.cfb_entry_count",
                    "office.content_probe_supported",
                ],
                ProbeLevel::Header,
                Confidence::Exact,
                4,
            ),
            PathDescriptor::new(
                "office_legacy.summary_information",
                &[
                    "document.title",
                    "document.subject",
                    "document.author",
                    "document.keywords",
                    "document.created_at",
                    "document.modified_at",
                    "document.application",
                    "word.page_count",
                    "word.word_count",
                    "word.character_count",
                ],
                ProbeLevel::Metadata,
                Confidence::High,
                8,
            ),
            PathDescriptor::new(
                "office_legacy.subtype_hint",
                self.subtype_target(),
                ProbeLevel::Metadata,
                Confidence::Low,
                1,
            ),
            PathDescriptor::new(
                "office_legacy.content_statistics",
                if self.profile.profile == "xls"
                    && request.targets.contains("excel.binary_workbook")
                    && !request.targets.contains("excel.sheet_count")
                    && !request.targets.contains("excel.sheet_names")
                {
                    &["excel.binary_workbook"]
                } else {
                    self.statistic_targets()
                },
                ProbeLevel::Metadata,
                Confidence::Exact,
                50,
            ),
        ])
    }

    fn validate_options(&self, request: &ProbeRequest) -> Result<()> {
        if let Some((key, value)) = request.format_options.iter().next() {
            return Err(DeckProbeError::InvalidRequest(format!(
                "unknown legacy option {key}={value}"
            )));
        }
        Ok(())
    }

    fn execute(
        &self,
        context: &mut ProbeContext,
        request: &ProbeRequest,
        plan: &ExecutionPlan,
    ) -> Result<Vec<Evidence>> {
        let mut output = Vec::new();
        let mut cfb = match self.prepared.take(context)? {
            Some(cfb) => cfb,
            None => {
                let (cfb, actual) = open_compound_file(context)?;
                if self.profile.profile != actual.profile {
                    return Err(DeckProbeError::MalformedInput(
                        "CFB root streams conflict with requested profile".into(),
                    ));
                }
                cfb
            }
        };

        let wanted =
            |t: &str| request.targets.contains(t) || plan.piggyback_targets.iter().any(|s| s == t);
        for path in &plan.paths {
            context.check_time()?;
            match path.as_str() {
                "office_legacy.cfb_inventory" => {
                    let kind = self.profile.profile;
                    let encrypted = kind == "encrypted-ooxml";
                    let need_macros = wanted("security.has_macros");
                    let need_embedded = wanted("security.has_embedded_files");
                    if need_macros || need_embedded {
                        let mut macros = false;
                        let mut embedded = false;
                        for entry in cfb.entries() {
                            let name = entry.name.to_ascii_lowercase();
                            macros |= need_macros && (name.contains("vba") || name == "macros");
                            embedded |= need_embedded
                                && (name.contains("objectpool")
                                    || name.contains("ole10native")
                                    || name.contains("package"));
                            if (!need_macros || macros) && (!need_embedded || embedded) {
                                break;
                            }
                        }
                        if need_macros {
                            output.push(Evidence::resolved(
                                "security.has_macros",
                                macros,
                                Confidence::Exact,
                                path,
                                "CFB directory inventory",
                            ));
                        }
                        if need_embedded {
                            output.push(Evidence::resolved(
                                "security.has_embedded_files",
                                embedded,
                                Confidence::Exact,
                                path,
                                "CFB embedded-object storage inventory",
                            ));
                        }
                    }
                    output.extend(deckprobe_core::identity_evidence(
                        context,
                        &self.profile,
                        path,
                    ));
                    output.extend([
                        if encrypted {
                            Evidence::resolved(
                                "security.encrypted",
                                true,
                                Confidence::Exact,
                                path,
                                "EncryptionInfo + EncryptedPackage streams",
                            )
                        } else {
                            Evidence::unresolved("security.encrypted", TargetStatus::Unknown, path)
                        },
                        if encrypted {
                            Evidence::resolved(
                                "security.password_protected",
                                true,
                                Confidence::Exact,
                                path,
                                "EncryptionInfo + EncryptedPackage streams",
                            )
                        } else {
                            Evidence::unresolved(
                                "security.password_protected",
                                TargetStatus::Unknown,
                                path,
                            )
                        },
                        Evidence::resolved(
                            "office.document_kind",
                            office_kind(kind),
                            Confidence::Exact,
                            path,
                            "validated CFB main stream",
                        ),
                        Evidence::resolved(
                            "office.legacy_kind",
                            kind,
                            Confidence::Exact,
                            path,
                            "validated CFB main stream",
                        ),
                        Evidence::resolved(
                            "office.cfb_container",
                            true,
                            Confidence::Exact,
                            path,
                            "CFB header and directory",
                        ),
                        Evidence::resolved(
                            "office.cfb_entry_count",
                            json!(
                                cfb.entries()
                                    .iter()
                                    .filter(|e| e.entry_type != EntryType::Empty)
                                    .count()
                            ),
                            Confidence::Exact,
                            path,
                            "CFB directory",
                        ),
                        Evidence::resolved(
                            "office.content_probe_supported",
                            !encrypted,
                            Confidence::Exact,
                            path,
                            "legacy parser capability",
                        ),
                    ]);
                }
                "office_legacy.summary_information" => {
                    let summary = cfb
                        .open_stream("\u{5}SummaryInformation")
                        .ok()
                        .map(|bytes| parse_summary_information(&bytes))
                        .unwrap_or_default();
                    output.extend(summary_evidence(&summary, path, self.profile.profile));
                }
                "office_legacy.subtype_hint" => {
                    let Some(&target) = self.subtype_target().first() else {
                        continue;
                    };
                    let extension = context.extension().unwrap_or_default();
                    let hint = match extension.as_str() {
                        "dot" | "xlt" => json!(true),
                        "doc" | "xls" => json!(false),
                        "pps" => json!("show"),
                        "pot" => json!("template"),
                        "ppt" => json!("presentation"),
                        _ => serde_json::Value::Null,
                    };
                    output.push(if self.profile.extensions.contains(&extension.as_str()) {
                        Evidence::resolved(
                            target,
                            hint,
                            Confidence::Low,
                            path,
                            "input extension only, subtype unverified",
                        )
                    } else {
                        Evidence::unresolved(target, TargetStatus::Unknown, path)
                    });
                }
                "office_legacy.content_statistics" => {
                    output.extend(content_statistics(context, &self.profile, path, &wanted)?);
                }
                other => {
                    return Err(DeckProbeError::InvalidRequest(format!(
                        "unknown legacy path: {other}"
                    )));
                }
            }
            context.check_time()?;
        }
        Ok(output)
    }
}

fn open_compound_file(context: &mut ProbeContext) -> Result<(CompoundFile, FormatProfile)> {
    // Validate sector exponents before the CFB reader uses them as shift counts.
    let header = context.read_prefix(34)?;
    if !matches!(header.get(30..34), Some([9 | 12, 0, 6, 0])) {
        return Err(DeckProbeError::MalformedInput(
            "invalid CFB sector sizes".into(),
        ));
    }
    let cfb = CfbReader::new(context.open_budgeted_reader()?)
        .map_err(|e| map_legacy_error(context, "cannot parse CFB directory", e))?;
    let entries = cfb.entries();
    let count = entries
        .iter()
        .filter(|item| item.entry_type != EntryType::Empty)
        .count();
    if count > context.budget().max_archive_entries {
        return Err(DeckProbeError::BudgetExceeded(format!(
            "CFB directory entries {} exceed budget {}",
            count,
            context.budget().max_archive_entries
        )));
    }
    let profile = identify_streams(entries)?;
    context.check_time()?;
    Ok((cfb, profile))
}

// A flat search would include documents in embedded storages. Inspect only
// the root sibling tree and bound traversal even for cyclic directory links.
fn identify_streams(entries: &[office_oxide::cfb::DirEntry]) -> Result<FormatProfile> {
    let root = entries
        .first()
        .filter(|entry| entry.entry_type == EntryType::RootStorage)
        .ok_or_else(|| DeckProbeError::MalformedInput("missing CFB root storage".into()))?;
    let mut pending = vec![root.child];
    let mut visited = vec![false; entries.len()];
    let mut streams = BTreeSet::new();
    while let Some(index) = pending.pop() {
        if index == u32::MAX {
            continue;
        }
        let index = index as usize;
        if index == 0 || index >= entries.len() || visited[index] {
            return Err(DeckProbeError::MalformedInput(
                "invalid CFB directory links".into(),
            ));
        }
        visited[index] = true;
        let item = &entries[index];
        pending.extend([item.left_sibling, item.right_sibling]);
        if item.entry_type == EntryType::Stream {
            streams.insert(item.name.to_ascii_lowercase());
        }
    }
    let mut candidates = Vec::new();
    if streams.contains("encryptioninfo") && streams.contains("encryptedpackage") {
        candidates.push(ENCRYPTED_OOXML);
    }
    if streams.contains("worddocument") {
        candidates.push(LEGACY_DOC);
    }
    if streams.contains("workbook") || streams.contains("book") {
        candidates.push(LEGACY_XLS);
    }
    if streams.contains("powerpoint document") || streams.contains("pp97_dualstorage") {
        candidates.push(LEGACY_PPT);
    }
    match candidates.as_slice() {
        [profile] => Ok(*profile),
        [] => Err(DeckProbeError::UnsupportedFormat(
            "CFB has no supported Office root streams".into(),
        )),
        _ => Err(DeckProbeError::MalformedInput(
            "ambiguous Office root streams in CFB".into(),
        )),
    }
}

fn office_kind(kind: &str) -> &str {
    match kind {
        "doc" => "word",
        "xls" => "excel",
        "ppt" => "powerpoint",
        _ => "encrypted",
    }
}

fn content_statistics(
    context: &ProbeContext,
    profile: &FormatProfile,
    path: &str,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<Vec<Evidence>> {
    let mut evidence = Vec::new();
    let mut add = |target: &str, value: serde_json::Value, source: &str| {
        evidence.push(Evidence::resolved(
            target,
            value,
            Confidence::Exact,
            path,
            source,
        ));
    };
    match profile.profile {
        "doc" => {
            let doc = DocDocument::from_reader(context.open_budgeted_reader()?)
                .map_err(|e| map_legacy_error(context, "cannot parse DOC content", e))?;
            let text = doc.plain_text_ref();
            if wanted("word.word_count") {
                add(
                    "word.word_count",
                    json!(text.split_whitespace().count()),
                    "DOC piece table",
                );
            }
            if wanted("word.character_count") {
                add(
                    "word.character_count",
                    json!(text.chars().count()),
                    "DOC piece table",
                );
            }
            if wanted("word.paragraph_count") {
                add(
                    "word.paragraph_count",
                    json!(text.lines().filter(|l| !l.trim().is_empty()).count()),
                    "DOC piece table",
                );
            }
        }
        "xls" => {
            // Detection already verified a root-level Workbook or Book stream.
            if wanted("excel.binary_workbook") {
                add("excel.binary_workbook", json!(true), "BIFF workbook stream");
            }
            if wanted("excel.sheet_count") || wanted("excel.sheet_names") {
                let doc = XlsDocument::from_reader(context.open_budgeted_reader()?)
                    .map_err(|e| map_legacy_error(context, "cannot parse XLS content", e))?;
                if wanted("excel.sheet_count") {
                    add(
                        "excel.sheet_count",
                        json!(doc.sheets.len()),
                        "BIFF workbook stream",
                    );
                }
                if wanted("excel.sheet_names") {
                    let names = doc
                        .sheets
                        .into_iter()
                        .map(|s| serde_json::Value::String(s.name))
                        .collect();
                    add(
                        "excel.sheet_names",
                        serde_json::Value::Array(names),
                        "BIFF workbook stream",
                    );
                }
            }
        }
        "ppt" => {
            let doc = PptDocument::from_reader(context.open_budgeted_reader()?)
                .map_err(|e| map_legacy_error(context, "cannot parse PPT content", e))?;
            if wanted("powerpoint.slide_count") {
                add(
                    "powerpoint.slide_count",
                    json!(doc.slides.len()),
                    "PPT persist directory",
                );
            }
            if wanted("powerpoint.notes_slide_count") {
                let notes = doc
                    .slides
                    .iter()
                    .filter(|slide| {
                        slide
                            .text_runs
                            .iter()
                            .any(|run| run.text_type == TextType::Notes)
                    })
                    .count();
                add(
                    "powerpoint.notes_slide_count",
                    json!(notes),
                    "PPT text records",
                );
            }
        }
        _ => {}
    }
    context.check_time()?;
    Ok(evidence)
}

#[derive(Debug, Clone)]
enum SummaryValue {
    Text(String),
    Number(u64),
}

fn parse_summary_information(bytes: &[u8]) -> BTreeMap<u32, SummaryValue> {
    let mut values = BTreeMap::new();
    if bytes.len() < 48 || bytes.get(0..2) != Some(&[0xfe, 0xff]) {
        return values;
    }
    let Some(section_offset) = read_u32(bytes, 44).map(|value| value as usize) else {
        return values;
    };
    let Some(property_count) = read_u32(bytes, section_offset + 4).map(|value| value as usize)
    else {
        return values;
    };
    for index in 0..property_count.min(256) {
        let entry = section_offset + 8 + index * 8;
        let Some(id) = read_u32(bytes, entry) else {
            break;
        };
        let Some(offset) = read_u32(bytes, entry + 4).map(|value| value as usize) else {
            break;
        };
        let value_offset = section_offset.saturating_add(offset);
        let Some(value_type) = read_u32(bytes, value_offset) else {
            continue;
        };
        let value = match value_type {
            2 => read_u16(bytes, value_offset + 4).map(|value| SummaryValue::Number(value as u64)),
            3 => read_u32(bytes, value_offset + 4).map(|value| SummaryValue::Number(value as u64)),
            30 => read_u32(bytes, value_offset + 4).and_then(|length| {
                let start = value_offset + 8;
                let end = start.checked_add(length as usize)?.min(bytes.len());
                (start <= end).then(|| {
                    let raw = &bytes[start..end];
                    SummaryValue::Text(
                        String::from_utf8_lossy(raw)
                            .trim_end_matches('\0')
                            .to_owned(),
                    )
                })
            }),
            31 => read_u32(bytes, value_offset + 4).and_then(|length| {
                let start = value_offset + 8;
                let end = start.checked_add(length as usize * 2)?.min(bytes.len());
                let words = bytes
                    .get(start..end)?
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes(*pair))
                    .take_while(|value| *value != 0)
                    .collect::<Vec<_>>();
                Some(SummaryValue::Text(String::from_utf16_lossy(&words)))
            }),
            _ => None,
        };
        if let Some(value) = value {
            values.insert(id, value);
        }
    }
    values
}

fn summary_evidence(
    summary: &BTreeMap<u32, SummaryValue>,
    path: &str,
    profile: &str,
) -> Vec<Evidence> {
    let mut output = Vec::new();
    for (target, id) in [
        ("document.title", 2),
        ("document.subject", 3),
        ("document.author", 4),
        ("document.keywords", 5),
        ("document.application", 18),
    ] {
        output.push(match summary.get(&id) {
            Some(SummaryValue::Text(value)) if !value.is_empty() => Evidence::resolved(
                target,
                value.clone(),
                Confidence::High,
                path,
                "SummaryInformation property set",
            ),
            _ => Evidence::unresolved(target, TargetStatus::Unknown, path),
        });
    }
    for target in ["document.created_at", "document.modified_at"] {
        output.push(Evidence::unresolved(target, TargetStatus::Unknown, path));
    }
    if profile == "doc" {
        for (target, id) in [
            ("word.page_count", 14),
            ("word.word_count", 15),
            ("word.character_count", 16),
        ] {
            if let Some(SummaryValue::Number(value)) = summary.get(&id) {
                output.push(Evidence::resolved(
                    target,
                    json!(value),
                    Confidence::High,
                    path,
                    "SummaryInformation saved statistic",
                ));
            }
        }
    }
    output
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let value = bytes.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([value[0], value[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let value = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([value[0], value[1], value[2], value[3]]))
}

fn map_legacy_error(
    context: &ProbeContext,
    prefix: &str,
    error: impl std::fmt::Display,
) -> DeckProbeError {
    let message = error.to_string();
    if let Some(reason) = context.budget_failure() {
        return DeckProbeError::BudgetExceeded(reason);
    }
    if context.check_time().is_err() || message.contains("deckprobe") {
        DeckProbeError::BudgetExceeded(message)
    } else {
        DeckProbeError::MalformedInput(format!("{prefix}: {message}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_parser_reads_strings_and_numbers() {
        let mut bytes = vec![0_u8; 128];
        bytes[0..2].copy_from_slice(&[0xfe, 0xff]);
        bytes[44..48].copy_from_slice(&48_u32.to_le_bytes());
        bytes[52..56].copy_from_slice(&2_u32.to_le_bytes());
        bytes[56..60].copy_from_slice(&2_u32.to_le_bytes());
        bytes[60..64].copy_from_slice(&24_u32.to_le_bytes());
        bytes[64..68].copy_from_slice(&15_u32.to_le_bytes());
        bytes[68..72].copy_from_slice(&40_u32.to_le_bytes());
        bytes[72..76].copy_from_slice(&31_u32.to_le_bytes());
        bytes[76..80].copy_from_slice(&4_u32.to_le_bytes());
        bytes[80..88].copy_from_slice(&[b'T', 0, b'e', 0, b's', 0, b't', 0]);
        bytes[88..92].copy_from_slice(&3_u32.to_le_bytes());
        bytes[92..96].copy_from_slice(&42_u32.to_le_bytes());
        let parsed = parse_summary_information(&bytes);
        assert!(matches!(parsed.get(&2), Some(SummaryValue::Text(value)) if value == "Test"));
        assert!(matches!(parsed.get(&15), Some(SummaryValue::Number(42))));
    }
}
