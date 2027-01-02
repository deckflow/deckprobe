mod drawing_objects;

use std::collections::BTreeSet;

use deckprobe_core::{
    Confidence, DeckProbeError, Evidence, ExecutionPlan, FormatDriver, FormatProfile, OptionSpec,
    PathDescriptor, ProbeContext, ProbeLevel, ProbeRequest, Result, TargetScope, TargetSpec,
    common_target_specs,
};
use deckprobe_format_ooxml::{
    OoxmlSession, app_properties_targets, common_path_targets, core_properties_targets,
    count_unique_parts, first_element_attributes, identity_path_evidence, inventory_targets,
    office_target_specs, package_security_targets, readability_security_targets, run_selected_path,
    selected_security_targets,
};
use serde_json::json;

pub struct ExcelDriver {
    profile: FormatProfile,
    prepared: deckprobe_core::Prepared<deckprobe_format_ooxml::PackageSession>,
}

impl ExcelDriver {
    pub fn new(profile: FormatProfile) -> Self {
        Self {
            profile,
            prepared: Default::default(),
        }
    }

    pub fn from_session(
        context: &ProbeContext,
        profile: FormatProfile,
        session: deckprobe_format_ooxml::PackageSession,
    ) -> Self {
        Self {
            profile,
            prepared: deckprobe_core::Prepared::new(context, session),
        }
    }

    fn excel_targets() -> Vec<TargetSpec> {
        use ProbeLevel::{Deep, Metadata};
        use TargetScope::Format;
        vec![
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
                "excel.hidden_sheet_count",
                "Hidden and veryHidden sheet count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "excel.defined_name_count",
                "Workbook defined-name count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "excel.shared_string_count",
                "Unique shared string count",
                "u64|null",
                Format,
                Deep,
            ),
            TargetSpec::new(
                "excel.table_count",
                "Native table part count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "excel.is_template",
                "Whether profile is an Excel template",
                "bool",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "excel.binary_workbook",
                "Whether workbook main part is binary",
                "bool",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "excel.chart_part_count",
                "Unique Excel chart XML part count (not chart instance count)",
                "u64",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "excel.pivot_table_part_count",
                "Unique Excel pivot-table definition part count (not pivot instance count)",
                "u64",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "excel.unique_image_asset_count",
                "Unique image asset part count in the Excel package (not image instance count)",
                "u64",
                Format,
                Metadata,
            ),
        ]
    }

    fn workbook_path(request: &ProbeRequest) -> &str {
        request
            .format_options
            .get("excel.workbook_path")
            .map(String::as_str)
            .unwrap_or("auto")
    }
}

impl FormatDriver for ExcelDriver {
    fn id(&self) -> &'static str {
        "excel"
    }

    fn profile(&self) -> &FormatProfile {
        &self.profile
    }

    fn targets(&self) -> Vec<TargetSpec> {
        let mut targets = common_target_specs();
        targets.extend(office_target_specs());
        targets.extend(Self::excel_targets());
        targets.push(TargetSpec::new(
            drawing_objects::TARGET,
            "Drawing anchors on the sheets chosen with -O sheet=N, NAME or all: kind, cell markers, offsets, extent and part references (explicit only)",
            "object|null",
            TargetScope::Format,
            ProbeLevel::Metadata,
        ));
        targets
    }

    fn options(&self) -> Vec<OptionSpec> {
        vec![
            OptionSpec {
                key: "excel.workbook_path".to_owned(),
                description: "Select workbook.xml exact path or faster inventory estimate".to_owned(),
                value_type: "enum".to_owned(),
                default: "auto".to_owned(),
                allowed: vec!["auto".to_owned(), "xml".to_owned(), "inventory".to_owned()],
            },
            OptionSpec {
                key: drawing_objects::SHEET_OPTION.to_owned(),
                description: "Sheets excel.drawing_objects reads: N (one-based workbook order), a name (name:NAME when it looks numeric) or all".to_owned(),
                value_type: "string".to_owned(),
                default: "none".to_owned(),
                allowed: vec![],
            },
        ]
    }

    fn explicit_targets(&self) -> BTreeSet<String> {
        BTreeSet::from([drawing_objects::TARGET.to_owned()])
    }

    fn default_targets(&self, level: ProbeLevel) -> BTreeSet<String> {
        let mut targets = common_path_targets()
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<BTreeSet<_>>();
        if level >= ProbeLevel::Metadata {
            targets.extend(
                [
                    "document.title",
                    "document.author",
                    "document.application",
                    "security.has_macros",
                    "office.package_entry_count",
                    "excel.is_template",
                    "excel.binary_workbook",
                    "excel.table_count",
                ]
                .into_iter()
                .map(str::to_owned),
            );
            if self.profile.profile != "xlsb" {
                targets.extend(
                    [
                        "excel.sheet_count",
                        "excel.sheet_names",
                        "excel.hidden_sheet_count",
                    ]
                    .into_iter()
                    .map(str::to_owned),
                );
            }
        }
        if level >= ProbeLevel::Deep && self.profile.profile != "xlsb" {
            targets.insert("excel.shared_string_count".to_owned());
        }
        targets
    }

    fn paths(&self, request: &ProbeRequest) -> Result<Vec<PathDescriptor>> {
        self.validate_options(request)?;
        let mut paths = vec![
            PathDescriptor::new(
                "ooxml.identity",
                common_path_targets(),
                ProbeLevel::Header,
                Confidence::Exact,
                1,
            ),
            PathDescriptor::new(
                "ooxml.core_properties",
                core_properties_targets(),
                ProbeLevel::Metadata,
                Confidence::High,
                8,
            ),
            PathDescriptor::new(
                "ooxml.app_properties",
                app_properties_targets(),
                ProbeLevel::Metadata,
                Confidence::High,
                8,
            ),
            PathDescriptor::new(
                "ooxml.package_inventory",
                inventory_targets(),
                ProbeLevel::Metadata,
                Confidence::Exact,
                4,
            ),
            PathDescriptor::new(
                "ooxml.readability_security",
                readability_security_targets(),
                ProbeLevel::Metadata,
                Confidence::Exact,
                1,
            ),
            PathDescriptor::new(
                "ooxml.package_security",
                package_security_targets(),
                ProbeLevel::Metadata,
                Confidence::Exact,
                12,
            ),
            PathDescriptor::new(
                "ooxml.deep_security",
                selected_security_targets(request),
                ProbeLevel::Deep,
                Confidence::Exact,
                14,
            ),
            PathDescriptor::new(
                "excel.profile",
                &["excel.is_template", "excel.binary_workbook"],
                ProbeLevel::Metadata,
                Confidence::Exact,
                1,
            ),
            PathDescriptor::new(
                "excel.table_inventory",
                &["excel.table_count"],
                ProbeLevel::Metadata,
                Confidence::Exact,
                2,
            ),
            PathDescriptor::new(
                "excel.asset_inventory",
                &[
                    "excel.chart_part_count",
                    "excel.pivot_table_part_count",
                    "excel.unique_image_asset_count",
                ],
                ProbeLevel::Metadata,
                Confidence::Exact,
                2,
            ),
        ];
        if self.profile.profile != "xlsb" {
            if matches!(Self::workbook_path(request), "auto" | "xml") {
                paths.push(PathDescriptor::new(
                    "excel.workbook_xml",
                    &[
                        "excel.sheet_count",
                        "excel.sheet_names",
                        "excel.hidden_sheet_count",
                        "excel.defined_name_count",
                    ],
                    ProbeLevel::Metadata,
                    Confidence::Exact,
                    12,
                ));
            }
            if matches!(Self::workbook_path(request), "auto" | "inventory") {
                paths.push(PathDescriptor::new(
                    "excel.worksheet_inventory",
                    &["excel.sheet_count"],
                    ProbeLevel::Metadata,
                    Confidence::Medium,
                    2,
                ));
            }
            paths.push(PathDescriptor::new(
                "excel.shared_strings",
                &["excel.shared_string_count"],
                ProbeLevel::Deep,
                Confidence::Exact,
                20,
            ));
        }
        // The most expensive path, so it runs last: a budget it exhausts
        // cannot discard another path's results.
        paths.push(PathDescriptor::new(
            drawing_objects::TARGET,
            &[drawing_objects::TARGET],
            ProbeLevel::Metadata,
            Confidence::Exact,
            64,
        ));
        Ok(paths)
    }

    fn validate_options(&self, request: &ProbeRequest) -> Result<()> {
        for (key, value) in &request.format_options {
            let valid = match key.as_str() {
                "excel.workbook_path" => ["auto", "xml", "inventory"].contains(&value.as_str()),
                drawing_objects::SHEET_OPTION => {
                    drawing_objects::SheetSelection::parse(value).is_some()
                }
                _ => {
                    return Err(DeckProbeError::InvalidRequest(format!(
                        "unknown Excel option: {key}"
                    )));
                }
            };
            if !valid {
                return Err(DeckProbeError::InvalidRequest(format!(
                    "invalid {key}: {value}"
                )));
            }
        }
        Ok(())
    }

    fn execute(
        &self,
        context: &mut ProbeContext,
        request: &ProbeRequest,
        plan: &ExecutionPlan,
    ) -> Result<Vec<Evidence>> {
        let mut session = Some(match self.prepared.take(context)? {
            Some(session) => session,
            None => OoxmlSession::open(context)?,
        });
        session
            .as_mut()
            .expect("package session")
            .validate_profile(context, &self.profile)?;
        let mut output = Vec::new();
        for path in &plan.paths {
            context.check_time()?;
            match path.as_str() {
                "ooxml.identity" => output.extend(identity_path_evidence(context, &self.profile)),
                drawing_objects::TARGET => {
                    let value = drawing_objects::inventory(
                        session.as_mut().expect("package session"),
                        context,
                        request,
                    )?;
                    output.push(Evidence::resolved(
                        drawing_objects::TARGET,
                        value,
                        Confidence::Exact,
                        path,
                        "drawing parts of the selected stories or sheets",
                    ));
                }
                "ooxml.core_properties"
                | "ooxml.app_properties"
                | "ooxml.package_inventory"
                | "ooxml.readability_security"
                | "ooxml.package_security"
                | "ooxml.deep_security" => {
                    output.extend(run_selected_path(
                        path,
                        session.as_mut().expect("package session"),
                        context,
                        &self.profile,
                        request,
                    )?);
                }
                "excel.profile" => {
                    output.push(Evidence::resolved(
                        "excel.is_template",
                        matches!(self.profile.profile, "xltx" | "xltm"),
                        Confidence::Exact,
                        path,
                        "detected OOXML profile",
                    ));
                    output.push(Evidence::resolved(
                        "excel.binary_workbook",
                        self.profile.profile == "xlsb",
                        Confidence::Exact,
                        path,
                        "detected OOXML profile",
                    ));
                }
                "excel.table_inventory" => {
                    let count = session
                        .as_ref()
                        .expect("package session")
                        .entry_names()
                        .iter()
                        .filter(|name| name.starts_with("xl/tables/") && name.ends_with(".xml"))
                        .count();
                    output.push(Evidence::resolved(
                        "excel.table_count",
                        json!(count),
                        Confidence::Exact,
                        path,
                        "OPC entry inventory",
                    ));
                }
                "excel.asset_inventory" => {
                    let package = session.as_mut().expect("package session");
                    for target in request.targets.iter().chain(&plan.piggyback_targets) {
                        let (count, source) = match target.as_str() {
                            "excel.chart_part_count" => (
                                count_unique_parts(
                                    package.entry_names(),
                                    "xl/charts/chart",
                                    ".xml",
                                ),
                                "unique Excel chart XML parts",
                            ),
                            "excel.pivot_table_part_count" => (
                                count_unique_parts(
                                    package.entry_names(),
                                    "xl/pivotTables/pivotTable",
                                    ".xml",
                                ),
                                "unique Excel pivot-table definition parts",
                            ),
                            "excel.unique_image_asset_count" => (
                                package.unique_image_asset_part_count(context, "xl/media/")?,
                                "unique image asset parts under xl/media/",
                            ),
                            _ => continue,
                        };
                        output.push(Evidence::resolved(
                            target,
                            json!(count),
                            Confidence::Exact,
                            path,
                            source,
                        ));
                    }
                }
                "excel.worksheet_inventory" => {
                    let count = session
                        .as_ref()
                        .expect("package session")
                        .entry_names()
                        .iter()
                        .filter(|name| {
                            name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml")
                        })
                        .count();
                    output.push(Evidence::resolved(
                        "excel.sheet_count",
                        json!(count),
                        Confidence::Medium,
                        path,
                        "worksheet part inventory",
                    ));
                }
                "excel.workbook_xml" => {
                    let xml = session
                        .as_mut()
                        .expect("package session")
                        .read_shared(context, "xl/workbook.xml")?
                        .ok_or_else(|| {
                            DeckProbeError::MalformedInput("missing xl/workbook.xml".to_owned())
                        })?;
                    let targets = request.targets.iter().chain(&plan.piggyback_targets);
                    let wanted = |target: &str| targets.clone().any(|t| t == target);
                    let stats = workbook_statistics(
                        &xml,
                        wanted("excel.sheet_names"),
                        wanted("excel.hidden_sheet_count"),
                        || context.check_time(),
                    )?;
                    for target in targets {
                        let value = match target.as_str() {
                            "excel.sheet_count" => json!(stats.count),
                            "excel.sheet_names" => json!(stats.names),
                            "excel.hidden_sheet_count" => json!(stats.hidden),
                            "excel.defined_name_count" => json!(stats.defined),
                            _ => continue,
                        };
                        output.push(Evidence::resolved(
                            target,
                            value,
                            Confidence::Exact,
                            path,
                            "xl/workbook.xml",
                        ));
                    }
                }
                "excel.shared_strings" => {
                    let value = session
                        .as_mut()
                        .expect("package session")
                        .read_shared(context, "xl/sharedStrings.xml")?;
                    match value
                        .and_then(|xml| first_element_attributes(&xml, "sst"))
                        .and_then(|attributes| {
                            attributes
                                .get("uniquecount")
                                .or_else(|| attributes.get("count"))
                                .cloned()
                        })
                        .and_then(|value| value.parse::<u64>().ok())
                    {
                        Some(count) => output.push(Evidence::resolved(
                            "excel.shared_string_count",
                            json!(count),
                            Confidence::Exact,
                            path,
                            "xl/sharedStrings.xml",
                        )),
                        None => output.push(Evidence::unresolved(
                            "excel.shared_string_count",
                            deckprobe_core::TargetStatus::Unknown,
                            path,
                        )),
                    }
                }
                other => {
                    return Err(DeckProbeError::InvalidRequest(format!(
                        "unknown Excel path: {other}"
                    )));
                }
            }
        }
        Ok(output)
    }
}

#[derive(Default)]
struct WorkbookStatistics {
    count: usize,
    names: Vec<String>,
    hidden: usize,
    defined: usize,
}

fn workbook_statistics(
    xml: &str,
    names: bool,
    hidden: bool,
    mut check: impl FnMut() -> Result<()>,
) -> Result<WorkbookStatistics> {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_str(xml);
    let mut stats = WorkbookStatistics::default();
    let mut depth = 0usize;
    let mut steps = 0usize;
    loop {
        steps += 1;
        if steps.is_multiple_of(2048) {
            check()?;
        }
        let event = reader
            .read_event()
            .map_err(|e| DeckProbeError::MalformedInput(format!("invalid xl/workbook.xml: {e}")))?;
        if matches!(event, Event::Start(_)) {
            depth += 1;
        }
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let local = e.local_name();
                if local.as_ref().eq_ignore_ascii_case(b"definedName") {
                    stats.defined += 1;
                }
                if !local.as_ref().eq_ignore_ascii_case(b"sheet") {
                    continue;
                }
                stats.count += 1;
                if !names && !hidden {
                    continue;
                }
                for attr in e.attributes().with_checks(false) {
                    let attr = attr.map_err(|e| DeckProbeError::MalformedInput(e.to_string()))?;
                    let key = attr.key.local_name();
                    let name = names && key.as_ref().eq_ignore_ascii_case(b"name");
                    let state = hidden && key.as_ref().eq_ignore_ascii_case(b"state");
                    if !name && !state {
                        continue;
                    }
                    let value = attr
                        .decode_and_unescape_value(reader.decoder())
                        .map_err(|e| DeckProbeError::MalformedInput(e.to_string()))?;
                    if name {
                        stats.names.push(value.into_owned());
                    } else if value != "visible" {
                        stats.hidden += 1;
                    }
                }
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::Eof if depth > 0 => {
                return Err(DeckProbeError::MalformedInput(
                    "unclosed xl/workbook.xml element".into(),
                ));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    check()?;
    Ok(stats)
}

#[cfg(test)]
mod workbook_tests {
    use super::*;
    #[test]
    fn selected_sheet_attributes_and_defined_names() {
        let xml = r#"<workbook><sheets><x:sheet name="A&amp;B"/><sheet name="C" state="veryHidden"></sheet></sheets><definedNames><definedName/></definedNames></workbook>"#;
        let all = workbook_statistics(xml, true, true, || Ok(())).unwrap();
        assert_eq!((all.count, all.hidden, all.defined), (2, 1, 1));
        assert_eq!(all.names, ["A&B", "C"]);
        let minimal = workbook_statistics(xml, false, false, || Ok(())).unwrap();
        assert_eq!(minimal.count, 2);
        assert!(minimal.names.is_empty());
        assert!(workbook_statistics("<workbook><sheet/>", false, false, || Ok(())).is_err());
    }
}
