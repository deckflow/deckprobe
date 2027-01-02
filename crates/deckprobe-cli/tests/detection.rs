//! Regression tests for the shared native, memory and streaming dispatch path.
use std::{
    io::{Cursor, Write},
    process::{Command, Stdio},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use deckprobe_core::{BudgetOverrides, DeckProbeError, ProbeLevel, ProbeOptions};
use deckprobe_engine::{probe_bytes, values_report};
use serde_json::{Value, json};
use zip::{ZipWriter, write::SimpleFileOptions};

const PPT: &str = "ppt/presentation.xml";
const XLS: &str = "xl/workbook.xml";
const PRESENTATION: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";
const WORKBOOK: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
const TYPES: &str = "[Content_Types].xml";
const PDF: &[u8] = b"%PDF-1.7\n";

fn header() -> ProbeOptions {
    ProbeOptions {
        targets: vec!["@header".into()],
        level: ProbeLevel::Header,
        ..Default::default()
    }
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for &(name, bytes) in entries {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn manifest(parts: &[(&str, &str)]) -> String {
    let mut types = String::from(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    );
    for (part, mime) in parts {
        types.push_str(&format!(
            r#"<Override PartName="/{part}" ContentType="{mime}"/>"#
        ));
    }
    types.push_str("</Types>");
    types
}

#[test]
fn all_office_profiles_come_from_the_main_part() {
    let word = "word/document.xml";
    let cases = [
        (
            word,
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
            "docx",
        ),
        (
            word,
            "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml",
            "dotx",
        ),
        (
            word,
            "application/vnd.ms-word.document.macroEnabled.main+xml",
            "docm",
        ),
        (
            word,
            "application/vnd.ms-word.template.macroEnabledTemplate.main+xml",
            "dotm",
        ),
        (XLS, WORKBOOK, "xlsx"),
        (
            XLS,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml",
            "xltx",
        ),
        (
            XLS,
            "application/vnd.ms-excel.sheet.macroEnabled.main+xml",
            "xlsm",
        ),
        (
            XLS,
            "application/vnd.ms-excel.template.macroEnabled.main+xml",
            "xltm",
        ),
        (
            "xl/workbook.bin",
            "application/vnd.ms-excel.sheet.binary.macroEnabled.main",
            "xlsb",
        ),
        (PPT, PRESENTATION, "pptx"),
        (
            PPT,
            "application/vnd.openxmlformats-officedocument.presentationml.slideshow.main+xml",
            "ppsx",
        ),
        (
            PPT,
            "application/vnd.openxmlformats-officedocument.presentationml.template.main+xml",
            "potx",
        ),
        (
            PPT,
            "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml",
            "pptm",
        ),
        (
            PPT,
            "application/vnd.ms-powerpoint.slideshow.macroEnabled.main+xml",
            "ppsm",
        ),
        (
            PPT,
            "application/vnd.ms-powerpoint.template.macroEnabled.main+xml",
            "potm",
        ),
    ];
    for (part, mime, profile) in cases {
        let types = manifest(&[
            (part, mime),
            (
                "embedded/other.xml",
                "application/vnd.ms-word.document.macroEnabled.main+xml",
            ),
        ]);
        let bytes = zip(&[
            (TYPES, types.as_bytes()),
            (part, b"<root/>"),
            ("embedded/vbaProject.bin", b"test"),
        ]);
        let correct = probe_bytes(
            format!("report.{}", profile.to_uppercase()),
            &bytes[..],
            header(),
        )
        .unwrap();
        assert_eq!(correct.driver.profile, profile);
        assert_eq!(
            correct.results["document.extension_matches"].value,
            Some(json!(true))
        );
        assert!(correct.diagnostics.is_empty());
        assert_eq!(
            correct.execution.actual_cost.expanded_bytes,
            types.len() as u64
        );
        for (name, notice) in [
            ("copy.pdf", "EXTENSION_MISMATCH"),
            ("copy", "EXTENSION_MISSING"),
            ("copy.bin", "EXTENSION_MISMATCH"),
        ] {
            let report = probe_bytes(name, &bytes[..], header()).unwrap();
            assert_eq!(report.driver.profile, profile);
            assert_eq!(
                report.results["document.extension_matches"].value,
                Some(json!(false))
            );
            assert_eq!(report.diagnostics[0].code, notice);
            assert_eq!(
                report.execution.actual_cost.physical_bytes_read,
                correct.execution.actual_cost.physical_bytes_read
            );
        }
    }
}

#[test]
fn root_relationship_disambiguates_or_rejects_competing_candidates() {
    let types = manifest(&[(PPT, PRESENTATION), (XLS, WORKBOOK)]);
    let mut entries: Vec<(&str, &[u8])> = vec![
        (TYPES, types.as_bytes()),
        (PPT, b"<presentation/>"),
        (XLS, b"<workbook/>"),
    ];
    let ambiguous = zip(&entries);
    for name in ["deck.pptx", "book.xlsx", "anonymous"] {
        let result = probe_bytes(name, &ambiguous[..], header());
        assert!(matches!(result, Err(DeckProbeError::MalformedInput(_))));
    }
    let rel = |target: &str| {
        format!(
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="{target}"/>"#
        )
    };
    let document = format!(
        "<Relationships>{}</Relationships>",
        rel("/ppt/presentation.xml")
    );
    entries.push(("_rels/.rels", document.as_bytes()));
    let report = probe_bytes("book.xlsx", zip(&entries), header()).unwrap();
    assert_eq!(report.driver.profile, "pptx");
    assert_eq!(
        report.execution.actual_cost.expanded_bytes,
        (types.len() + document.len()) as u64
    );
    entries.pop();
    for bad in [
        rel("missing.xml"),
        rel("https://example.org/book.xlsx"),
        rel("%2F%2Fppt/presentation.xml"),
        rel("%2e%2e/ppt/presentation.xml"),
        rel(PPT) + &rel(XLS),
        rel(PPT).replace("/>", r#" TargetMode="External"/>"#),
    ] {
        let xml = format!("<Relationships>{bad}</Relationships>");
        let mut conflicting = entries.clone();
        conflicting.push(("_rels/.rels", xml.as_bytes()));
        assert!(matches!(
            probe_bytes("x.pptx", zip(&conflicting), header()),
            Err(DeckProbeError::MalformedInput(_))
        ));
    }
    entries.push(("Index/Document.iwa", b""));
    assert!(matches!(
        probe_bytes("x.key", zip(&entries), header()),
        Err(DeckProbeError::MalformedInput(_))
    ));
}

#[test]
fn namespaced_opc_roots_share_evidence_with_inventory_and_ignore_comments() {
    let types = format!(
        r#"<c:Types xmlns:c="http://schemas.openxmlformats.org/package/2006/content-types">
      <!--purl.oclc.org/ooxml ... <Override PartName="/{PPT}" ContentType="{PRESENTATION}"/>-->
      <c:Default Extension="XML" ContentType="{WORKBOOK}"/>
    </c:Types>"#
    );
    for (base, expected) in [
        (
            "http://schemas.openxmlformats.org/officeDocument/2006",
            "transitional",
        ),
        ("http://purl.oclc.org/ooxml/officeDocument", "strict"),
    ] {
        let rels = format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
            <Relationship Id="w" Type="{base}/relationships/officeDocument" Target="./xl/workbook.xml"/>
        </Relationships>"#
        );
        let limit = (types.len() + rels.len()) as u64;
        let bytes = zip(&[
            (TYPES, types.as_bytes()),
            (XLS, b"<workbook/>"),
            ("_rels/.rels", rels.as_bytes()),
        ]);
        let report = probe_bytes(
            "x.pptx",
            bytes,
            ProbeOptions {
                targets: vec![
                    "format_profile".into(),
                    "conformance".into(),
                    "package_entry_count".into(),
                ],
                budget: BudgetOverrides {
                    max_expanded_bytes: Some(limit),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(report.driver.profile, "xlsx");
        assert_eq!(
            report.results["office.conformance"].value,
            Some(json!(expected))
        );
        assert_eq!(report.execution.actual_cost.expanded_bytes, limit);
    }
}

#[test]
fn invalid_or_ambiguous_evidence_is_never_rescued_by_a_suffix() {
    for xml in [
        manifest(&[(PPT, PRESENTATION), (PPT, WORKBOOK)]),
        manifest(&[(PPT, WORKBOOK)]),
        manifest(&[("other.xml", PRESENTATION)]),
        manifest(&[(PPT, PRESENTATION)]).replace("</Types>", ""),
        manifest(&[(PPT, PRESENTATION)]).replace("content-types", "unrelated"),
        format!("<Types><!--{PRESENTATION}--></Types>"),
    ] {
        let bytes = zip(&[(TYPES, xml.as_bytes()), (PPT, b"<presentation/>")]);
        assert!(matches!(
            probe_bytes("valid.pptx", bytes, header()),
            Err(DeckProbeError::MalformedInput(_))
        ));
    }
    for bytes in [
        zip(&[("README.txt", b"ordinary ZIP")]),
        b"hello %PDF-1.7".to_vec(),
        vec![],
    ] {
        assert!(matches!(
            probe_bytes("file.pptx", bytes, header()),
            Err(DeckProbeError::UnsupportedFormat(_))
        ));
    }
    assert!(matches!(
        probe_bytes("file.pdf", &b"%PDF-bad"[..], header()),
        Err(DeckProbeError::MalformedInput(_))
    ));
}

#[test]
fn harmless_manifest_irregularities_keep_the_document_readable() {
    let image =
        |extension: &str| format!(r#"<Default Extension="{extension}" ContentType="image/jpeg"/>"#);
    let types = manifest(&[(PPT, PRESENTATION)]);
    let with = |extra: &str| types.replace("</Types>", &format!("{extra}</Types>"));
    let parameters = format!("{PRESENTATION}; charset=utf-8");
    for xml in [
        with(&(image("jpg") + &image("JPG"))),
        with(&image("jpg").replace("image/jpeg", "image/png")).replace("<Types", "<!-- --><Types"),
        with(&(image("jpg") + &image("jpg").replace("image/jpeg", "image/pjpeg"))),
        manifest(&[(PPT, PRESENTATION), ("PPT/Presentation.xml", PRESENTATION)]),
        manifest(&[(PPT, &parameters)]),
        with(r#"<Default Extension="bin"/>"#),
        with("stray text"),
        with(r#"<x:note xmlns:x="urn:example"><x:item>1</x:item></x:note>"#),
        format!("<!DOCTYPE Types>{types}"),
    ] {
        let bytes = zip(&[(TYPES, xml.as_bytes()), (PPT, b"<presentation/>")]);
        let report = probe_bytes("anonymous", bytes, header()).expect(&xml);
        assert_eq!(report.driver.profile, "pptx", "{xml}");
    }

    let link = |target: &str| {
        format!(
            r#"<Relationship Id="a" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="{target}"/>"#
        )
    };
    for links in [
        link("PPT/Presentation.xml"),
        link(r"ppt\presentation.xml"),
        link(PPT) + &link("/ppt/presentation.xml"),
        link(PPT) + r#"<x:extra xmlns:x="urn:example"/>"#,
    ] {
        let rels = format!("<Relationships>{links}</Relationships>");
        let bytes = zip(&[
            (TYPES, types.as_bytes()),
            (PPT, b"<presentation/>"),
            ("_rels/.rels", rels.as_bytes()),
        ]);
        let report = probe_bytes("anonymous", bytes, header()).expect(&links);
        assert_eq!(report.driver.profile, "pptx", "{links}");
    }
}

#[test]
fn detection_is_bounded_reused_and_precedes_planning() {
    let types = manifest(&[(PPT, PRESENTATION)]);
    let bytes = zip(&[(TYPES, types.as_bytes()), (PPT, b"<presentation/>")]);
    let options = ProbeOptions {
        plan_only: true,
        targets: vec!["slide_count".into()],
        ..Default::default()
    };
    let plan = probe_bytes("wrong.xlsx", &bytes[..], options.clone()).unwrap();
    assert_eq!(plan.execution.paths, ["powerpoint.presentation_xml"]);
    assert_eq!(
        plan.execution.actual_cost.expanded_bytes,
        types.len() as u64
    );
    let n = plan.execution.actual_cost.physical_bytes_read;
    for budget in [
        BudgetOverrides {
            max_physical_bytes: Some(n - 1),
            ..Default::default()
        },
        BudgetOverrides {
            max_expanded_bytes: Some(types.len() as u64 - 1),
            ..Default::default()
        },
        BudgetOverrides {
            max_archive_entries: Some(1),
            ..Default::default()
        },
    ] {
        let result = probe_bytes(
            "input",
            &bytes[..],
            ProbeOptions {
                budget,
                ..options.clone()
            },
        );
        assert!(
            matches!(result, Err(DeckProbeError::BudgetExceeded(_))),
            "{result:?}"
        );
    }
    let report = probe_bytes(
        "input",
        &bytes[..],
        ProbeOptions {
            budget: BudgetOverrides {
                max_physical_bytes: Some(n),
                max_expanded_bytes: Some(types.len() as u64),
                ..Default::default()
            },
            ..header()
        },
    )
    .unwrap();
    assert_eq!(report.execution.actual_cost.physical_bytes_read, n);
}

#[test]
fn input_format_and_extension_are_independent_assertions() {
    let pdf = ProbeOptions {
        input_format: Some("pdf".into()),
        ..header()
    };
    let report = probe_bytes("wrong.docx", PDF, pdf.clone()).unwrap();
    assert_eq!(report.driver.profile, "pdf");
    assert_eq!(
        report.execution.actual_cost.physical_bytes_read,
        PDF.len() as u64
    );
    assert_eq!(
        values_report(&report)["diagnostics"][0]["code"],
        "EXTENSION_MISMATCH"
    );
    let strict = ProbeOptions {
        require_extension_match: true,
        ..pdf
    };
    probe_bytes("ok.PDF", PDF, strict.clone()).unwrap();
    for name in ["wrong.docx", "bytes", "name."] {
        assert!(matches!(
            probe_bytes(name, PDF, strict.clone()),
            Err(DeckProbeError::InvalidRequest(_))
        ));
    }
    assert!(matches!(
        probe_bytes(
            "wrong.pptx",
            PDF,
            ProbeOptions {
                input_format: Some("pptx".into()),
                ..header()
            }
        ),
        Err(DeckProbeError::InvalidRequest(_))
    ));
}

fn stdin(args: &[&str], data: &[u8], code: i32) -> Vec<Value> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_deckprobe"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    cmd.stdin.take().unwrap().write_all(data).unwrap();
    let output = cmd.wait_with_output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn renamed_slide_queries_resolve_aliases_and_optional_counts_after_identification() {
    let types = manifest(&[(PPT, PRESENTATION)]);
    let bytes = zip(&[
        (TYPES, types.as_bytes()),
        (PPT, br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="s"/></p:sldIdLst></p:presentation>"#),
        ("ppt/_rels/presentation.xml.rels", br#"<Relationships><Relationship Id="s" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide4.xml"/></Relationships>"#),
        ("ppt/slides/slide4.xml", br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:pic><p:nvPicPr><p:cNvPr id="4" name="Photo"/></p:nvPicPr></p:pic></p:spTree></p:cSld></p:sld>"#)
    ]);
    let mut args = vec![
        "--slides",
        "1",
        "-t",
        "slide_objects",
        "-o",
        "slide_summary,slide_count",
        "--strict",
        "-f",
        "pptx",
        "-",
    ];
    for name in [None, Some("file.docx")] {
        if let Some(name) = name {
            args.extend(["-n", name]);
        }
        let report = &stdin(&args, &bytes, 0)[0];
        assert_eq!(report["driver"]["profile"], "pptx");
        assert_eq!(
            report["execution"]["paths"],
            json!(["powerpoint.slide_objects"])
        );
        assert_eq!(report["results"]["powerpoint.slide_count"]["value"], 1);
        assert_eq!(
            report["results"]["powerpoint.slide_summary"]["value"]["slides"][0]["image_count"],
            1
        );
        assert_eq!(
            report["results"]["powerpoint.slide_objects"]["value"]["slides"][0]["object_count"],
            1
        );
    }
}

#[test]
fn anonymous_stdin_and_mixed_jsonl_are_content_driven() {
    let reports = stdin(&["-t", "format_profile", "--probe-size", "9", "-"], PDF, 0);
    assert_eq!(reports[0]["driver"]["profile"], "pdf");
    assert_eq!(reports[0]["diagnostics"][0]["code"], "EXTENSION_MISSING");
    assert_eq!(
        stdin(
            &["-t", "format_profile", "--require-extension-match", "-"],
            PDF,
            1
        )[0]["error"]["code"],
        "INVALID_REQUEST"
    );
    let encoded = STANDARD.encode(PDF);
    let jsonl = format!(
        "{}\n{}\n{}",
        json!({"data_base64":encoded}),
        json!({"data_base64":"YWJj"}),
        json!({"name":"deck.pptx","data_base64":encoded})
    );
    let rows = stdin(
        &["--jsonl", "--view", "values", "-t", "format_profile"],
        jsonl.as_bytes(),
        3,
    );
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["values"]["document.format_profile"], "pdf");
    assert_eq!(rows[1]["error"]["code"], "UNSUPPORTED_FORMAT");
    assert_eq!(rows[2]["diagnostics"][0]["code"], "EXTENSION_MISMATCH");
}

// Directory-only CFB v3, one FAT sector and one directory sector. Stream
// contents are deliberately empty so a header probe cannot rely on Office parsers.
fn compound(names: &[&str]) -> Vec<u8> {
    assert!((1..=3).contains(&names.len()));
    let mut data = vec![0u8; 1536];
    data[..8].copy_from_slice(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    for (i, n) in [0x3eu16, 3, 0xfffe, 9, 6].iter().enumerate() {
        data[24 + i * 2..26 + i * 2].copy_from_slice(&n.to_le_bytes());
    }
    let end = 0xffff_fffeu32;
    data[76..1024].fill(0xff);
    for (offset, n) in [
        (44, 1),
        (48, 1),
        (56, 4096),
        (60, end),
        (68, end),
        (76, 0),
        (512, 0xffff_fffd),
        (516, end),
    ] {
        data[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
    }
    for (index, name) in std::iter::once(&"Root Entry").chain(names).enumerate() {
        let entry = &mut data[1024 + index * 128..][..128];
        for (i, ch) in name.encode_utf16().enumerate() {
            entry[2 * i..2 * i + 2].copy_from_slice(&ch.to_le_bytes());
        }
        entry[64] = (2 * (name.len() + 1)) as u8;
        entry[66] = if index == 0 { 5 } else { 2 };
        entry[67] = 1;
        entry[68..80].fill(0xff);
        if index == 0 {
            entry[76..80].copy_from_slice(&1u32.to_le_bytes());
        } else if index < names.len() {
            entry[72..76].copy_from_slice(&(index as u32 + 1).to_le_bytes());
        }
        entry[116..120].copy_from_slice(&end.to_le_bytes());
    }
    data
}

#[test]
fn ole_identity_uses_only_root_streams_and_preserves_encrypted_uncertainty() {
    for (stream, profile) in [
        ("WordDocument", "doc"),
        ("Workbook", "xls"),
        ("Book", "xls"),
        ("PowerPoint Document", "ppt"),
    ] {
        let bytes = compound(&[stream]);
        let report = probe_bytes("wrong.xlsx", &bytes[..], header()).unwrap();
        assert_eq!(report.driver.profile, profile);
        assert_eq!(
            report.execution.actual_cost.physical_bytes_read,
            bytes.len() as u64
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == "EXTENSION_MISMATCH")
        );
        assert!(matches!(
            probe_bytes(
                "input",
                &bytes[..],
                ProbeOptions {
                    budget: BudgetOverrides {
                        max_archive_entries: Some(1),
                        ..Default::default()
                    },
                    ..header()
                }
            ),
            Err(DeckProbeError::BudgetExceeded(_))
        ));
    }
    let encrypted = compound(&["EncryptionInfo", "EncryptedPackage"]);
    for name in ["attachment", "doc.docx", "guess.xls", "book.xlsx"] {
        let report = probe_bytes(name, &encrypted[..], header()).unwrap();
        assert_eq!(report.driver.profile, "encrypted-ooxml");
        assert_eq!(
            report.results["security.encrypted"].value,
            Some(json!(true))
        );
    }
    let mut nested = compound(&["PowerPoint Document", "Storage", "Workbook"]);
    // Move Workbook under the second entry's child subtree.
    let storage = &mut nested[1280..1408];
    storage[66] = 1;
    storage[72..76].fill(0xff);
    storage[76..80].copy_from_slice(&3u32.to_le_bytes());
    assert_eq!(
        probe_bytes("x.xls", nested, header())
            .unwrap()
            .driver
            .profile,
        "ppt"
    );
    for stream in ["EncryptionInfo", "EncryptedPackage", "Summary"] {
        assert!(matches!(
            probe_bytes("x.docx", compound(&[stream]), header()),
            Err(DeckProbeError::UnsupportedFormat(_))
        ));
    }
    let mut invalid_sizes = compound(&["WordDocument"]);
    invalid_sizes[30] = 255;
    let mut cycle = compound(&["Workbook"]);
    cycle[1152 + 72..1152 + 76].copy_from_slice(&1u32.to_le_bytes());
    for invalid in [
        invalid_sizes,
        cycle,
        compound(&["Workbook", "WordDocument"]),
    ] {
        assert!(matches!(
            probe_bytes("x.doc", invalid, header()),
            Err(DeckProbeError::MalformedInput(_))
        ));
    }
}

#[test]
fn legacy_subtype_never_acquires_exact_confidence_from_a_name() {
    use deckprobe_core::Confidence;
    let bytes = compound(&["PowerPoint Document"]);
    let options = ProbeOptions {
        targets: vec!["presentation_kind".into()],
        minimum_confidence: Confidence::Low,
        ..Default::default()
    };
    let ppt = probe_bytes("show.pps", &bytes[..], options.clone()).unwrap();
    let hint = &ppt.results["powerpoint.presentation_kind"];
    assert_eq!(hint.confidence, Confidence::Low);
    assert_eq!(hint.value, Some(json!("show")));
    let wrong = probe_bytes("show.doc", &bytes[..], options).unwrap();
    assert_eq!(wrong.results["powerpoint.presentation_kind"].value, None);
}

// Uncompressed IWA frame with a sequence of ArchiveInfo headers and empty payloads.
fn iwa(types: &[u16]) -> Vec<u8> {
    let mut data = vec![1, 0, 0, 0];
    for (index, typ) in types.iter().copied().enumerate() {
        let mut message = vec![8];
        if typ < 128 {
            message.push(typ as u8);
        } else {
            message.extend([(typ as u8 & 127) | 128, (typ >> 7) as u8]);
        }
        message.extend([24, 0]);
        let n = message.len() as u8;
        data.extend([4 + n, 8, index as u8 + 1, 18, n]);
        data.extend(message);
    }
    data[1] = (data.len() - 4) as u8;
    data
}

#[test]
fn iwork_uses_root_messages_and_components_even_without_a_name() {
    let package = |doc: &[u8], component| {
        zip(&[
            ("Index/Document.iwa", doc),
            ("Metadata/Properties.plist", b"<plist><dict/></plist>"),
            (component, b""),
        ])
    };
    for (profile, types, component) in [
        ("key", &[1, 2][..], "Index/Slide-12.iwa"),
        ("numbers", &[1, 2], "Index/Tables/Tile.iwa"),
        ("pages", &[10_000], "Index/DocumentStylesheet.iwa"),
    ] {
        let raw = iwa(types);
        let bytes = package(&raw, component);
        let expanded = (raw.len() * 2 - 4) as u64;
        for name in ["no-extension", "wrong.xlsx"] {
            let report = probe_bytes(
                name,
                &bytes[..],
                ProbeOptions {
                    budget: BudgetOverrides {
                        max_expanded_bytes: Some(expanded),
                        ..Default::default()
                    },
                    ..header()
                },
            )
            .unwrap();
            assert_eq!(report.driver.profile, profile);
            assert_eq!(report.execution.actual_cost.expanded_bytes, expanded);
        }
    }
    for invalid in [
        package(&iwa(&[10_000, 1]), "Index/Slide.iwa"),
        package(&iwa(&[1]), "Index/Tables/Tile.iwa"),
        package(&iwa(&[2]), "Index/Slide.iwa"),
        zip(&[
            ("Index/Document.iwa", &iwa(&[1, 2])),
            ("Index/Slide.iwa", b""),
        ]),
    ] {
        assert!(matches!(
            probe_bytes("a.key", invalid, header()),
            Err(DeckProbeError::MalformedInput(_))
        ));
    }
}

#[test]
fn office_owner_records_are_private_skippable_and_content_driven() {
    for field in [54, 55] {
        let mut record = vec![0x20; field * 3];
        record[..6].copy_from_slice(b"\x05Alice");
        record[field..field + 12].copy_from_slice(b"\x05\0A\0l\0i\0c\0e\0");
        for name in ["~$example.xlsx", "upload", "file.bin"] {
            assert!(matches!(
                probe_bytes(name, &record[..], header()),
                Err(DeckProbeError::OfficeLockFile)
            ));
        }
        let batch = format!(
            "{}\n{}",
            json!({"name":"~$example.xlsx","data_base64":STANDARD.encode(&record)}),
            json!({"name":"~$real.pdf","data_base64":STANDARD.encode(PDF)})
        );
        let rows = stdin(&["--jsonl", "-t", "format_profile"], batch.as_bytes(), 3);
        assert_eq!(rows[0]["error"]["code"], "OFFICE_LOCK_FILE");
        assert!(!rows[0].to_string().contains("Alice"));
        assert_eq!(rows[1]["driver"]["profile"], "pdf");
        record[field + 2] = b'Z';
        assert!(matches!(
            probe_bytes("~$fake.xlsx", record, header()),
            Err(DeckProbeError::UnsupportedFormat(_))
        ));
    }
    let mut non_ascii = vec![0; 162];
    non_ascii[..5].copy_from_slice(&[4, 0xd6, 0xd0, 0xce, 0xc4]);
    non_ascii[54..60].copy_from_slice(&[2, 0, 0x2d, 0x4e, 0x87, 0x65]);
    assert!(matches!(
        probe_bytes("~$example.docx", non_ascii, header()),
        Err(DeckProbeError::OfficeLockFile)
    ));
    assert!(matches!(
        probe_bytes("~$example.docx", vec![0; 162], header()),
        Err(DeckProbeError::UnsupportedFormat(_))
    ));
}

#[test]
fn binary_workbook_does_not_require_a_cell_parser() {
    let bytes = compound(&["Workbook"]);
    let report = probe_bytes(
        "a.xls",
        bytes,
        ProbeOptions {
            targets: vec!["binary_workbook".into()],
            optional_targets: vec!["sheet_count".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        report.results["excel.binary_workbook"].value,
        Some(serde_json::json!(true))
    );
    assert!(report.execution.piggyback_targets.is_empty());
}

#[test]
fn missing_saved_word_statistics_share_the_structural_fallback() {
    let main = "word/document.xml";
    let types = manifest(&[(
        main,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
    )]);
    let doc = zip(&[
        (TYPES, types.as_bytes()),
        (
            main,
            b"<document><body><p><r><t>two words</t></r></p><tbl/></body></document>",
        ),
    ]);
    let report = probe_bytes(
        "sample.docx",
        doc,
        ProbeOptions {
            level: ProbeLevel::Deep,
            targets: [
                "paragraph_count",
                "word_count",
                "character_count",
                "table_count",
            ]
            .map(String::from)
            .to_vec(),
            ..Default::default()
        },
    )
    .unwrap();
    for (target, n) in [
        ("word.word_count", 2),
        ("word.character_count", 8),
        ("word.paragraph_count", 1),
        ("word.table_count", 1),
    ] {
        assert_eq!(report.results[target].value, Some(json!(n)), "{target}");
    }
}
