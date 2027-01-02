// Blank one-page PDFs made with PyMuPDF, AES-256, permissions=0 and
// random owner credentials. Only locked.pdf requires a user password.
use deckprobe_core::ProbeOptions;
use deckprobe_engine::probe_bytes;
use serde_json::json;

const RESTRICTED: &[u8] = include_bytes!("fixtures/restricted.pdf");
const LOCKED: &[u8] = include_bytes!("fixtures/locked.pdf");

#[test]
fn encryption_and_page_access_are_independent() {
    for (bytes, locked) in [(LOCKED, true), (RESTRICTED, false)] {
        let report = probe_bytes(
            "anonymous",
            bytes,
            ProbeOptions {
                targets: [
                    "encrypted",
                    "password_protected",
                    "page_count",
                    "page_tree_readable",
                ]
                .map(String::from)
                .to_vec(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            report.execution.actual_cost.physical_bytes_read,
            bytes.len() as u64
        );
        assert_eq!(
            report
                .execution
                .paths
                .iter()
                .filter(|s| s.as_str() == "pdf.compatibility")
                .count(),
            1
        );
        for (k, v) in [
            ("security.encrypted", true),
            ("security.password_protected", locked),
            ("pdf.page_tree_readable", !locked),
        ] {
            assert_eq!(report.results[k].value, Some(json!(v)));
        }
        assert_eq!(
            report.results["pdf.page_count"].value,
            (!locked).then(|| json!(1))
        );
    }
}

#[test]
fn encryption_flag_alone_needs_no_second_parser() {
    let report = probe_bytes(
        "fake.docx",
        RESTRICTED,
        ProbeOptions {
            targets: vec!["encrypted".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(report.execution.paths, ["pdf.document_structure"]);
    assert_eq!(
        report.results["security.encrypted"].value,
        Some(json!(true))
    );
}

#[test]
fn inconsistent_restricted_tree_stays_unknown() {
    for (from, to) in [
        ("/Count 1", "/Count 2"),
        ("/Type/Page/", "/Type/Fake/"),
        ("/Type/Pages/", "/Type/Other/"),
        ("/Kids[4 0 R]", "/Kids[9 0 R]"),
        ("/Kids[4 0 R]", "/Kids[2 0 R]"),
    ] {
        let mut broken = RESTRICTED.to_vec();
        let i = broken
            .windows(from.len())
            .position(|s| s == from.as_bytes())
            .unwrap();
        broken[i..i + from.len()].copy_from_slice(to.as_bytes());
        let report = probe_bytes(
            "broken.pdf",
            broken,
            ProbeOptions {
                targets: vec![
                    "page_tree_readable".into(),
                    "page_count".into(),
                    "password_protected".into(),
                ],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            report
                .execution
                .paths
                .iter()
                .any(|s| s == "pdf.compatibility")
        );
        assert_eq!(
            report.results["security.password_protected"].value,
            Some(json!(false))
        );
        for k in ["pdf.page_tree_readable", "pdf.page_count"] {
            assert!(report.results[k].value.is_none());
        }
    }
}

#[test]
fn page_text_does_not_define_xref_kind() {
    let mut bytes = RESTRICTED.to_vec();
    let i = bytes.windows(9).position(|s| s == b"startxref").unwrap();
    bytes.splice(i..i, b"% /Type /XRef\n".iter().copied());
    let report = probe_bytes(
        "comment.pdf",
        bytes,
        ProbeOptions {
            targets: vec!["xref_type".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(report.results["pdf.xref_type"].value, Some(json!("table")));
}

#[test]
fn optional_access_reuses_evidence_without_opening_again() {
    for targets in [
        vec!["page_count"],
        vec!["has_digital_signature", "page_count"],
        vec!["encrypted"],
    ] {
        let needs_count = targets.contains(&"page_count");
        let report = probe_bytes(
            "in.pdf",
            RESTRICTED,
            ProbeOptions {
                targets: targets.into_iter().map(String::from).collect(),
                optional_targets: [
                    "password_protected",
                    "page_tree_readable",
                    "form_field_count",
                    "annotation_count",
                ]
                .map(String::from)
                .to_vec(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            report.results["security.password_protected"].value,
            needs_count.then_some(json!(false))
        );
        assert_eq!(
            report
                .execution
                .paths
                .iter()
                .any(|s| s == "pdf.compatibility"),
            needs_count
        );
        assert_eq!(
            report.results.contains_key("pdf.page_tree_readable"),
            needs_count
        );
        assert!(!report.results.contains_key("pdf.form_field_count"));
        assert!(!report.results.contains_key("pdf.annotation_count"));
    }
}
