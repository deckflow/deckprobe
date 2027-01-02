mod slide_motion;
mod slide_objects;

use std::collections::BTreeSet;

use deckprobe_core::{
    Confidence, DeckProbeError, Evidence, ExecutionPlan, FormatDriver, FormatProfile, OptionSpec,
    PathDescriptor, ProbeContext, ProbeLevel, ProbeRequest, Result, TargetScope, TargetSpec,
    common_target_specs,
};
use deckprobe_format_ooxml::tree::{Node, Ns, TreeError, parse_projected};
use deckprobe_format_ooxml::{
    OoxmlSession, app_properties_targets, common_path_targets, core_properties_targets,
    count_unique_parts, identity_path_evidence, inventory_targets, office_target_specs,
    package_security_targets, readability_security_targets, run_selected_path,
    selected_security_targets,
};
use serde_json::json;

pub struct PowerPointDriver {
    profile: FormatProfile,
    prepared: deckprobe_core::Prepared<deckprobe_format_ooxml::PackageSession>,
}

impl PowerPointDriver {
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

    fn powerpoint_targets() -> Vec<TargetSpec> {
        use ProbeLevel::Metadata;
        use TargetScope::Format;
        vec![
            TargetSpec::new(
                "powerpoint.slide_count",
                "Logical slide count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.hidden_slide_count",
                "Slides marked hidden",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.master_count",
                "Slide master part count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.layout_count",
                "Slide layout part count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.notes_slide_count",
                "Notes slide part count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.slide_size",
                "Slide size in EMU and points",
                "object|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.aspect_ratio",
                "Reduced slide aspect ratio",
                "object|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.orientation",
                "landscape/portrait/square",
                "string|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.presentation_kind",
                "presentation/show/template",
                "string",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.smartart_data_part_count",
                "Unique declared and present SmartArt data parts (not visible instances)",
                "u64",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.chart_part_count",
                "Unique PowerPoint chart XML part count (not chart instance count)",
                "u64",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.unique_image_asset_count",
                "Unique image asset part count in the PowerPoint package (not image instance count)",
                "u64",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.unique_media_asset_count",
                "Unique audio/video media asset part count (images excluded; not media instance count)",
                "u64",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                slide_objects::SUMMARY,
                "Per-slide object, image, table and chart counts by kind (requires -O slides=N, N-M or all)",
                "object|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                slide_objects::TARGET,
                "Per-slide drawing objects: identity, group tree, placement and part references (explicit only; needs -O slides=N, N-M or all)",
                "object|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                slide_motion::TARGET,
                "Per-slide transition, timing tree, animation targets and builds as stored (explicit only; needs -O slides=N, N-M or all)",
                "object|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "powerpoint.comment_part_count",
                "Unique PowerPoint comment XML part count (not logical comment count)",
                "u64",
                Format,
                Metadata,
            ),
        ]
    }

    fn slide_count_path(request: &ProbeRequest) -> &str {
        request
            .format_options
            .get("powerpoint.slide_count_path")
            .map(String::as_str)
            .unwrap_or("auto")
    }
}

impl FormatDriver for PowerPointDriver {
    fn id(&self) -> &'static str {
        "powerpoint"
    }

    fn profile(&self) -> &FormatProfile {
        &self.profile
    }

    fn targets(&self) -> Vec<TargetSpec> {
        let mut targets = common_target_specs();
        targets.extend(office_target_specs());
        targets.extend(Self::powerpoint_targets());
        targets
    }

    fn options(&self) -> Vec<OptionSpec> {
        vec![
            OptionSpec {
                key: "powerpoint.slide_count_path".to_owned(),
                description: "Use saved app property for speed or presentation.xml for exact count"
                    .to_owned(),
                value_type: "enum".to_owned(),
                default: "auto".to_owned(),
                allowed: vec![
                    "auto".to_owned(),
                    "app-properties".to_owned(),
                    "presentation-xml".to_owned(),
                ],
            },
            OptionSpec {
                key: slide_objects::SLIDES_OPTION.to_owned(),
                description: "Slides for slide_summary, slide_objects and slide_motion: N or N-M (one-based, presentation order) or all"
                    .to_owned(),
                value_type: "string".to_owned(),
                default: "none".to_owned(),
                allowed: vec![],
            },
            OptionSpec {
                key: slide_objects::PREVIEW_OPTION.to_owned(),
                description: format!(
                    "Characters of text preview per object in powerpoint.slide_objects (0 to {})",
                    slide_objects::MAX_PREVIEW_CHARS
                ),
                value_type: "u64".to_owned(),
                default: "0".to_owned(),
                allowed: vec![],
            },
        ]
    }

    fn explicit_targets(&self) -> BTreeSet<String> {
        BTreeSet::from([
            slide_objects::SUMMARY.to_owned(),
            slide_objects::TARGET.to_owned(),
            slide_motion::TARGET.to_owned(),
        ])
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
                    "powerpoint.slide_count",
                    "powerpoint.master_count",
                    "powerpoint.layout_count",
                    "powerpoint.slide_size",
                    "powerpoint.aspect_ratio",
                    "powerpoint.orientation",
                    "powerpoint.presentation_kind",
                ]
                .into_iter()
                .map(str::to_owned),
            );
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
                "powerpoint.profile",
                &["powerpoint.presentation_kind"],
                ProbeLevel::Metadata,
                Confidence::Exact,
                1,
            ),
            PathDescriptor::new(
                "powerpoint.part_inventory",
                &[
                    "powerpoint.master_count",
                    "powerpoint.layout_count",
                    "powerpoint.notes_slide_count",
                ],
                ProbeLevel::Metadata,
                Confidence::Exact,
                2,
            ),
            PathDescriptor::new(
                "powerpoint.asset_inventory",
                &[
                    "powerpoint.smartart_data_part_count",
                    "powerpoint.chart_part_count",
                    "powerpoint.unique_image_asset_count",
                    "powerpoint.unique_media_asset_count",
                    "powerpoint.comment_part_count",
                ],
                ProbeLevel::Metadata,
                Confidence::Exact,
                2,
            ),
        ];
        paths.push(PathDescriptor::new(
            slide_objects::VISIBILITY,
            &[slide_objects::VISIBILITY],
            ProbeLevel::Metadata,
            Confidence::Exact,
            24,
        ));
        for target in [
            slide_objects::SUMMARY,
            slide_objects::TARGET,
            slide_motion::TARGET,
        ] {
            let mut fields = vec![target];
            if target == slide_objects::TARGET {
                fields.push(slide_objects::SUMMARY)
            }
            // Never schedule an inventory just to answer a file-level question.
            if request.targets.contains(target) && Self::slide_count_path(request) == "auto" {
                fields.push("powerpoint.slide_count");
            }
            paths.push(PathDescriptor::new(
                target,
                &fields,
                ProbeLevel::Metadata,
                Confidence::Exact,
                if target == slide_objects::SUMMARY {
                    10
                } else {
                    16
                },
            ));
        }
        if Self::slide_count_path(request) == "app-properties" {
            paths.push(PathDescriptor::new(
                "powerpoint.app_statistics",
                &["powerpoint.slide_count"],
                ProbeLevel::Metadata,
                Confidence::High,
                4,
            ));
        }
        {
            let mut fields = vec![
                "powerpoint.slide_size",
                "powerpoint.aspect_ratio",
                "powerpoint.orientation",
            ];
            if Self::slide_count_path(request) != "app-properties" {
                fields.push("powerpoint.slide_count")
            }
            paths.push(PathDescriptor::new(
                "powerpoint.presentation_xml",
                &fields,
                ProbeLevel::Metadata,
                Confidence::Exact,
                12,
            ));
        }
        Ok(paths)
    }

    fn validate_options(&self, request: &ProbeRequest) -> Result<()> {
        for (key, value) in &request.format_options {
            let valid = match key.as_str() {
                "powerpoint.slide_count_path" => {
                    ["auto", "app-properties", "presentation-xml"].contains(&value.as_str())
                }
                slide_objects::SLIDES_OPTION => slide_objects::Selection::parse(value).is_some(),
                slide_objects::PREVIEW_OPTION => {
                    slide_objects::parse_preview_chars(value).is_some()
                }
                _ => {
                    return Err(DeckProbeError::InvalidRequest(format!(
                        "unknown PowerPoint option: {key}"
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
        self.execute_adaptive(context, request, &mut plan.clone())
    }
    fn execute_adaptive(
        &self,
        context: &mut ProbeContext,
        request: &ProbeRequest,
        plan: &mut ExecutionPlan,
    ) -> Result<Vec<Evidence>> {
        let mut session = Some(match self.prepared.take(context)? {
            Some(session) => session,
            None => OoxmlSession::open(context)?,
        });
        session
            .as_mut()
            .expect("package session")
            .validate_profile(context, &self.profile)?;
        let package = session.as_mut().expect("package session");
        if plan.paths == ["powerpoint.presentation_xml"]
            && request.targets.len() == 1
            && request.targets.contains("powerpoint.slide_count")
            && Self::slide_count_path(request) == "auto"
            && request.minimum_confidence_for("powerpoint.slide_count") <= Confidence::High
            && !package.fits(context, "ppt/presentation.xml")
            && package.fits(context, "docProps/app.xml")
        {
            plan.paths = vec!["powerpoint.app_statistics".into()];
            plan.estimated_cost = 4;
            plan.piggyback_targets.clear();
        }
        let mut output = Vec::new();
        for path in &plan.paths {
            context.check_time()?;
            match path.as_str() {
                "ooxml.identity" => output.extend(identity_path_evidence(context, &self.profile)),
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
                "powerpoint.profile" => {
                    let kind = match self.profile.profile {
                        "ppsx" | "ppsm" => "show",
                        "potx" | "potm" => "template",
                        _ => "presentation",
                    };
                    output.push(Evidence::resolved(
                        "powerpoint.presentation_kind",
                        kind,
                        Confidence::Exact,
                        path,
                        "detected OOXML profile",
                    ));
                }
                "powerpoint.part_inventory" => {
                    let names = session.as_ref().expect("package session").entry_names();
                    let master_count = count_parts(names, "ppt/slideMasters/slideMaster", ".xml");
                    let layout_count = count_parts(names, "ppt/slideLayouts/slideLayout", ".xml");
                    let notes_count = count_parts(names, "ppt/notesSlides/notesSlide", ".xml");
                    output.extend([
                        Evidence::resolved(
                            "powerpoint.master_count",
                            json!(master_count),
                            Confidence::Exact,
                            path,
                            "OPC entry inventory",
                        ),
                        Evidence::resolved(
                            "powerpoint.layout_count",
                            json!(layout_count),
                            Confidence::Exact,
                            path,
                            "OPC entry inventory",
                        ),
                        Evidence::resolved(
                            "powerpoint.notes_slide_count",
                            json!(notes_count),
                            Confidence::Exact,
                            path,
                            "OPC entry inventory",
                        ),
                    ]);
                }
                "powerpoint.asset_inventory" => {
                    let smartart_count = session.as_mut().expect("package session")
                        .unique_content_type_part_count(context,
                            "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml")?;
                    let image_count = session
                        .as_mut()
                        .expect("package session")
                        .unique_image_asset_part_count(context, "ppt/media/")?;
                    let media_count = session
                        .as_mut()
                        .expect("package session")
                        .unique_media_asset_part_count(context, "ppt/media/")?;
                    let names = session.as_ref().expect("package session").entry_names();
                    output.extend([
                        Evidence::resolved(
                            "powerpoint.smartart_data_part_count",
                            json!(smartart_count),
                            Confidence::Exact,
                            path,
                            "declared and present unique SmartArt data parts",
                        ),
                        Evidence::resolved(
                            "powerpoint.chart_part_count",
                            json!(count_unique_parts(names, "ppt/charts/chart", ".xml")),
                            Confidence::Exact,
                            path,
                            "unique PowerPoint chart XML parts",
                        ),
                        Evidence::resolved(
                            "powerpoint.unique_image_asset_count",
                            json!(image_count),
                            Confidence::Exact,
                            path,
                            "unique image asset parts under ppt/media/",
                        ),
                        Evidence::resolved(
                            "powerpoint.unique_media_asset_count",
                            json!(media_count),
                            Confidence::Exact,
                            path,
                            "unique audio/video asset parts under ppt/media/",
                        ),
                        Evidence::resolved(
                            "powerpoint.comment_part_count",
                            json!(count_unique_parts(names, "ppt/comments/", ".xml")),
                            Confidence::Exact,
                            path,
                            "unique PowerPoint comment XML parts",
                        ),
                    ]);
                }
                slide_objects::VISIBILITY => {
                    let value = slide_objects::inventory(
                        session.as_mut().expect("package session"),
                        context,
                        request,
                        slide_objects::Mode::Visibility,
                    )?;
                    output.push(if value["complete"] == true {
                        let count = value["slides"]
                            .as_array()
                            .expect("slide list")
                            .iter()
                            .filter(|s| s["hidden"] == true)
                            .count();
                        Evidence::resolved(
                            path,
                            count,
                            Confidence::Exact,
                            path,
                            "presentation relationships and slide root show attributes",
                        )
                    } else {
                        Evidence::unresolved(path, deckprobe_core::TargetStatus::Unknown, path)
                    });
                }
                slide_objects::SUMMARY | slide_objects::TARGET | slide_motion::TARGET => {
                    let mode = if path == slide_objects::SUMMARY {
                        slide_objects::Mode::Summary
                    } else if path == slide_objects::TARGET {
                        slide_objects::Mode::Objects
                    } else {
                        slide_objects::Mode::Motion
                    };
                    let value = slide_objects::inventory(
                        session.as_mut().expect("package session"),
                        context,
                        request,
                        mode,
                    )?;
                    let wanted = |field: &str| {
                        request.targets.contains(field)
                            || plan.piggyback_targets.iter().any(|v| v == field)
                    };
                    if mode == slide_objects::Mode::Objects && wanted(slide_objects::SUMMARY) {
                        output.push(Evidence::resolved(
                            slide_objects::SUMMARY,
                            slide_objects::summarize(&value),
                            Confidence::Exact,
                            path,
                            "selected slide drawing objects",
                        ));
                    }
                    if Self::slide_count_path(request) == "auto"
                        && wanted("powerpoint.slide_count")
                        && let Some(count) = value["slide_count"].as_u64()
                        && (count > 0 || value["complete"] == true)
                    {
                        output.push(Evidence::resolved(
                            "powerpoint.slide_count",
                            count,
                            Confidence::Exact,
                            path,
                            "ppt/presentation.xml",
                        ));
                    }
                    output.push(Evidence::resolved(
                        mode.target(),
                        value,
                        Confidence::Exact,
                        path,
                        "ppt/presentation.xml and the selected slide parts",
                    ));
                }
                "powerpoint.app_statistics" => {
                    let properties = session
                        .as_mut()
                        .expect("package session")
                        .properties(context, "docProps/app.xml")?;
                    match properties
                        .get("slides")
                        .and_then(|value| value.parse::<u64>().ok())
                    {
                        Some(count) => output.push(Evidence::resolved(
                            "powerpoint.slide_count",
                            json!(count),
                            Confidence::High,
                            path,
                            "docProps/app.xml saved statistic",
                        )),
                        None => output.push(Evidence::unresolved(
                            "powerpoint.slide_count",
                            deckprobe_core::TargetStatus::Unknown,
                            path,
                        )),
                    }
                }
                "powerpoint.presentation_xml" => {
                    let xml = session
                        .as_mut()
                        .expect("package session")
                        .read_text(context, "ppt/presentation.xml")?
                        .ok_or_else(|| {
                            DeckProbeError::MalformedInput(
                                "missing ppt/presentation.xml".to_owned(),
                            )
                        })?;
                    // Only the canonical p:presentation/p:sldIdLst lists slides.
                    // Section lists (p14:sectionLst) reference the same IDs again.
                    let mut count = 0usize;
                    let root = parse_projected(
                        &xml,
                        &mut || context.check_time().err().map(|e| e.to_string()),
                        |parents, ns, name| {
                            if ns != Ns::P {
                                return false;
                            }
                            match parents {
                                [root] if name == b"sldIdLst" => {
                                    root.child(Ns::P, "sldIdLst").is_none()
                                }
                                [_] if name == b"sldSz" => true,
                                [_, list] if list.is(Ns::P, "sldIdLst") && name == b"sldId" => {
                                    count += 1;
                                    false
                                }
                                _ => false,
                            }
                        },
                    )
                    .map_err(|e| match e {
                        TreeError::Budget(m) | TreeError::TooLarge(m) => {
                            DeckProbeError::BudgetExceeded(m)
                        }
                        TreeError::Malformed(m) => DeckProbeError::MalformedInput(m),
                    })?;
                    if !root.is(Ns::P, "presentation") {
                        return Err(DeckProbeError::MalformedInput(
                            "expected presentation root".into(),
                        ));
                    }
                    context.check_time()?;
                    if Self::slide_count_path(request) != "app-properties" {
                        output.push(Evidence::resolved(
                            "powerpoint.slide_count",
                            json!(count),
                            Confidence::Exact,
                            path,
                            "ppt/presentation.xml",
                        ));
                    }
                    match root.child(Ns::P, "sldSz").and_then(parse_slide_size) {
                        Some((width, height)) => {
                            let divisor = gcd(width, height).max(1);
                            let orientation = match width.cmp(&height) {
                                std::cmp::Ordering::Greater => "landscape",
                                std::cmp::Ordering::Less => "portrait",
                                std::cmp::Ordering::Equal => "square",
                            };
                            output.extend([
                                Evidence::resolved(
                                    "powerpoint.slide_size",
                                    json!({
                                        "width_emu": width, "height_emu": height,
                                        "width_pt": width as f64 / 12700.0,
                                        "height_pt": height as f64 / 12700.0
                                    }),
                                    Confidence::Exact,
                                    path,
                                    "ppt/presentation.xml p:sldSz",
                                ),
                                Evidence::resolved(
                                    "powerpoint.aspect_ratio",
                                    json!({
                                        "width": width / divisor, "height": height / divisor,
                                        "decimal": width as f64 / height as f64
                                    }),
                                    Confidence::Exact,
                                    path,
                                    "ppt/presentation.xml p:sldSz",
                                ),
                                Evidence::resolved(
                                    "powerpoint.orientation",
                                    orientation,
                                    Confidence::Exact,
                                    path,
                                    "ppt/presentation.xml p:sldSz",
                                ),
                            ]);
                        }
                        None => {
                            for target in [
                                "powerpoint.slide_size",
                                "powerpoint.aspect_ratio",
                                "powerpoint.orientation",
                            ] {
                                output.push(Evidence::unresolved(
                                    target,
                                    deckprobe_core::TargetStatus::Unknown,
                                    path,
                                ));
                            }
                        }
                    }
                }
                other => {
                    return Err(DeckProbeError::InvalidRequest(format!(
                        "unknown PowerPoint path: {other}"
                    )));
                }
            }
        }
        Ok(output)
    }
}

fn count_parts(names: &[String], prefix: &str, suffix: &str) -> usize {
    names
        .iter()
        .filter(|name| name.starts_with(prefix) && name.ends_with(suffix))
        .count()
}

fn parse_slide_size(size: &Node) -> Option<(u64, u64)> {
    let width = size.attr("cx")?.parse().ok()?;
    let height = size.attr("cy")?.parse().ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

fn gcd(mut left: u64, mut right: u64) -> u64 {
    while right != 0 {
        let next = left % right;
        left = right;
        right = next;
    }
    left
}
