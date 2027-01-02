use serde_json::Value;
use std::{
    fs::File,
    io::Write,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
use zip::{ZipWriter, write::SimpleFileOptions};

fn probe(args: &[&str], code: i32) -> Value {
    sample(args, code, "9", "")
}
fn sample(args: &[&str], code: i32, slides: &str, body: &str) -> Value {
    package(args, code, slides, body, false)
}
fn package(args: &[&str], code: i32, slides: &str, body: &str, corrupt: bool) -> Value {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "deckprobe-{}-{}.pptx",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut z = ZipWriter::new(File::create_new(&path).unwrap());
    let entries = [
        ("[Content_Types].xml", r#"<Types><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/></Types>"#.into()),
        ("docProps/core.xml", "<coreProperties><creator>Alice</creator><modified>2026-01-01</modified></coreProperties>".into()),
        ("docProps/app.xml", format!("<Properties><Slides>{slides}</Slides><Application>Test</Application><TotalTime>27</TotalTime></Properties>")),
        ("ppt/presentation.xml", r#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId3"/></p:sldIdLst><p:sldSz cx="9144000" cy="6858000"/></p:presentation>"#.into()),
        ("ppt/_rels/presentation.xml.rels", r#"<Relationships><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide7.xml"/></Relationships>"#.into()),
        ("ppt/slides/slide7.xml", format!(r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" show="0"><p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:sld>"#)),
    ];
    for (name, xml) in entries {
        let xml = if corrupt && name == "ppt/presentation.xml" {
            xml.replace("</p:presentation>", "")
        } else {
            xml
        };
        z.start_file(name, SimpleFileOptions::default()).unwrap();
        z.write_all(xml.as_bytes()).unwrap();
    }
    drop(z.finish().unwrap());
    let out = Command::new(env!("CARGO_BIN_EXE_deckprobe"))
        .args(args)
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
#[test]
fn shared_metadata() {
    let a = probe(&["-t", "document.author"], 0);
    let b = probe(&["-t", "document.author,document.modified_at"], 0);
    assert_eq!(a["execution"], b["execution"]);
    assert_eq!(b["results"]["document.author"]["value"], "Alice");
    assert_eq!(b["results"]["document.modified_at"]["value"], "2026-01-01");
}
#[test]
fn limits_and_errors() {
    assert_eq!(
        probe(&["--probe-size", "1"], 4)["error"]["code"],
        "BUDGET_EXCEEDED"
    );
    assert_eq!(
        probe(&["-t", "bogus"], 1)["error"]["code"],
        "UNSUPPORTED_TARGET"
    );
    assert_eq!(
        probe(&["-t", "document.title", "--strict"], 5)["status"],
        "partial"
    );
}
#[test]
fn shared_plan() {
    let d = probe(&["-t", "slide_count,slide_size", "--plan"], 0);
    assert_eq!(
        d["execution"]["paths"],
        serde_json::json!(["powerpoint.presentation_xml"])
    );
    assert_eq!(d["execution"]["estimated_cost"], 12);
}
#[test]
fn editing_time_shares_app_properties() {
    let d = probe(&["-t", "application,editing_minutes"], 0);
    assert_eq!(d["results"]["office.editing_minutes"]["value"], 27);
    assert_eq!(
        d["execution"]["paths"],
        serde_json::json!(["ooxml.app_properties"])
    );
}
#[test]
fn count_policy() {
    for stat in ["9", ""] {
        let d = sample(&["-t", "slide_count"], 0, stat, "");
        assert_eq!(d["results"]["powerpoint.slide_count"]["value"], 1);
    }
    let d = probe(&["-t", "slide_count", "--max-expanded-bytes", "320"], 0);
    assert_eq!(d["results"]["powerpoint.slide_count"]["value"], 9);
    assert_eq!(d["execution"]["paths"][0], "powerpoint.app_statistics");
    probe(
        &[
            "-t",
            "slide_count",
            "--max-expanded-bytes",
            "320",
            "--minimum-confidence",
            "exact",
        ],
        4,
    );
    let pinned = probe(
        &[
            "-t",
            "slide_count,slide_size",
            "-O",
            "slide_count_path=app-properties",
        ],
        0,
    );
    assert_eq!(pinned["results"]["powerpoint.slide_count"]["value"], 9);
}
#[test]
fn visibility_follows_relationships() {
    let d = probe(&["-t", "hidden_slide_count"], 0);
    assert_eq!(d["results"]["powerpoint.hidden_slide_count"]["value"], 1);
    let bad = sample(
        &["-t", "hidden_slide_count", "--strict"],
        5,
        "1",
        "<broken>",
    );
    assert_eq!(bad["status"], "partial");
}
const GROUP: &str = r#"<p:grpSp><p:pic/><p:pic/><p:sp/></p:grpSp>"#;
#[test]
fn content_counts() {
    let d = sample(&["-t", "slide_summary", "-O", "slides=1"], 0, "1", GROUP);
    let s = &d["results"]["powerpoint.slide_summary"]["value"]["slides"][0];
    assert_eq!(s["image_count"], 2);
    assert_eq!(s["object_count"], 4);
    assert_eq!(s["table_count"], 0);
    assert_eq!(s["hidden"], true);
    assert!(s.get("objects").is_none());
    probe(&["-t", "slide_summary"], 1);
}
#[test]
fn one_read_for_three_scopes() {
    let a = sample(&["-t", "slide_objects", "-O", "slides=1"], 0, "9", GROUP);
    for args in [
        vec![
            "-t",
            "slide_objects,slide_summary,slide_count",
            "-O",
            "slides=1",
        ],
        vec![
            "-t",
            "slide_objects",
            "-o",
            "slide_summary,slide_count",
            "-O",
            "slides=1",
        ],
    ] {
        let b = sample(&args, 0, "9", GROUP);
        assert_eq!(a["execution"]["actual_cost"], b["execution"]["actual_cost"]);
        assert_eq!(
            b["execution"]["paths"],
            serde_json::json!(["powerpoint.slide_objects"])
        );
        assert_eq!(b["results"]["powerpoint.slide_count"]["value"], 1);
        assert_eq!(
            b["results"]["powerpoint.slide_summary"]["value"]["slides"][0]["image_count"],
            2
        );
    }
}
#[test]
fn discovery_and_shortcuts() {
    let out = Command::new(env!("CARGO_BIN_EXE_deckprobe"))
        .args(["targets", "pptx"])
        .output()
        .unwrap();
    let catalog: Value = serde_json::from_slice(&out.stdout).unwrap();
    let entry = catalog["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == "powerpoint.slide_summary")
        .unwrap();
    assert_eq!(entry["query_scope"], "content");
    let args = entry["example_args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        probe(&args, 0)["results"],
        probe(&["--slides", "1"], 0)["results"]
    );
    probe(&["--slides", "0"], 1);
    probe(&["--slides", "1", "-O", "slides=2"], 1);
    probe(&["-t", "slide_summary", "--plan"], 1);
}
#[test]
fn incomplete_is_not_zero() {
    let d = probe(&["--slides", "2", "--strict"], 5);
    assert_eq!(d["status"], "partial");
    assert_eq!(d["diagnostics"][0]["code"], "SLIDES_UNAVAILABLE");
    let d = sample(&["--slides", "1", "--strict"], 5, "1", "<truncated>");
    assert!(
        d["results"]["powerpoint.slide_summary"]["value"]["slides"][0]
            .get("image_count")
            .is_none()
    );
    let d = package(&["-t", "slide_count"], 4, "9", "", true);
    assert_eq!(d["error"]["code"], "MALFORMED_INPUT");
}

#[test]
fn signature_count_leaves_slide_relationships_compressed() {
    let count = probe(
        &[
            "-l",
            "deep",
            "-t",
            "signature_count",
            "-o",
            "active_content_risk",
        ],
        0,
    );
    let risk = probe(
        &["-l", "deep", "-t", "signature_count,active_content_risk"],
        0,
    );
    assert_eq!(count["results"]["security.signature_count"]["value"], 0);
    assert!(
        count["results"]
            .get("security.active_content_risk")
            .is_none()
    );
    assert!(
        count["execution"]["actual_cost"]["expanded_bytes"]
            .as_u64()
            .unwrap()
            < risk["execution"]["actual_cost"]["expanded_bytes"]
                .as_u64()
                .unwrap()
    );
}
