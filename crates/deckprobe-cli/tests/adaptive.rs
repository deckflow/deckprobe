use deckprobe_core::{BudgetOverrides, DeckProbeError, ProbeLevel, ProbeOptions};
use deckprobe_engine::probe_bytes;
use std::sync::Arc;

fn large_pdf() -> Arc<[u8]> {
    let mut bytes = b"%PDF-1.4\n%".to_vec();
    bytes.resize(16 * 1024 * 1024 + 1, b' ');
    bytes.push(b'\n');
    let mut offsets = vec![];
    for object in [
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
        "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n",
        "3 0 obj\n<< /Type /Page /Parent 2 0 R >>\nendobj\n",
    ] {
        offsets.push(bytes.len());
        bytes.extend(object.as_bytes());
    }
    let xref = bytes.len();
    bytes.extend(b"xref\n0 4\n0000000000 65535 f \n");
    for offset in offsets {
        bytes.extend(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend(
        format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    bytes.into()
}

#[test]
fn full_input_reservation_is_selective_and_respects_overrides() {
    let bytes = large_pdf();
    let len = bytes.len() as u64;
    let request = ProbeOptions {
        targets: vec!["page_count".into()],
        ..Default::default()
    };
    let probe = |options| probe_bytes("upload.pdf", bytes.clone(), options);
    // Debug builds can spend over 500 ms scanning the synthetic 16 MiB
    // comment. Test the default clock separately without timing a parser.
    let report = probe(ProbeOptions {
        budget: BudgetOverrides {
            timeout_ms: Some(10000),
            ..Default::default()
        },
        ..request.clone()
    })
    .unwrap();
    assert_eq!(report.execution.actual_cost.physical_bytes_read, len);
    assert_eq!(report.diagnostics[0].code, "BUDGET_EXPANDED");
    assert!(report.diagnostics[0].message.contains("10000 ms"));
    assert_eq!(report.results["pdf.page_count"].value.as_ref().unwrap(), 1);
    for limit in [8, len - 1] {
        assert!(matches!(
            probe(ProbeOptions {
                budget: BudgetOverrides {
                    max_physical_bytes: Some(limit),
                    ..Default::default()
                },
                ..request.clone()
            }),
            Err(DeckProbeError::BudgetExceeded(_))
        ));
    }
    for options in [
        ProbeOptions {
            targets: vec!["format_profile".into()],
            ..Default::default()
        },
        ProbeOptions {
            plan_only: true,
            ..request.clone()
        },
        ProbeOptions {
            level: ProbeLevel::Header,
            targets: vec!["format_profile".into()],
            ..Default::default()
        },
    ] {
        let report = probe(options).unwrap();
        assert_eq!(report.execution.actual_cost.physical_bytes_read, 8);
        assert!(report.diagnostics.is_empty());
    }
}

#[test]
fn automatic_ceiling_and_explicit_timeout_are_hard_limits() {
    use deckprobe_core::{AUTO_READ_LIMIT, BoxedProbeReader, ProbeSource};
    struct Sparse(u64);
    impl ProbeSource for Sparse {
        fn display_name(&self) -> &str {
            "large.pdf"
        }
        fn source_kind(&self) -> &str {
            "memory"
        }
        fn len(&self) -> u64 {
            self.0
        }
        fn open(&self) -> deckprobe_core::Result<BoxedProbeReader> {
            Ok(Box::new(std::io::Cursor::new(b"%PDF-1.7")))
        }
    }
    let opts = ProbeOptions {
        targets: vec!["page_count".into()],
        ..Default::default()
    };
    let mut small = deckprobe_core::ProbeContext::from_source(
        Sparse(16 * 1024 * 1024 + 1),
        deckprobe_core::Budget::for_level(ProbeLevel::Metadata),
    )
    .unwrap();
    small.reserve_full_input(&opts).unwrap();
    assert_eq!(small.budget().timeout.as_millis(), 501);
    let err =
        deckprobe_engine::probe_source(Sparse(AUTO_READ_LIMIT + 1), opts.clone()).unwrap_err();
    assert!(matches!(err, DeckProbeError::BudgetExceeded(_)));
    let mut ctx = deckprobe_core::ProbeContext::from_source(
        Sparse(AUTO_READ_LIMIT),
        deckprobe_core::Budget::for_level(ProbeLevel::Metadata),
    )
    .unwrap();
    ctx.read_prefix(8).unwrap();
    ctx.reserve_full_input(&opts).unwrap();
    assert_eq!(ctx.budget().timeout.as_millis(), 900);
    assert_eq!(ctx.budget().max_physical_bytes, AUTO_READ_LIMIT);
    assert_eq!(ctx.cost_snapshot(false).physical_bytes_read, 8);
    assert!(matches!(
        deckprobe_engine::probe_source(
            Sparse(AUTO_READ_LIMIT),
            ProbeOptions {
                budget: BudgetOverrides {
                    timeout_ms: Some(0),
                    ..Default::default()
                },
                ..opts
            }
        ),
        Err(DeckProbeError::BudgetExceeded(_))
    ));
}

#[cfg(not(debug_assertions))]
#[test]
fn release_default_budget_handles_large_pdf() {
    let bytes = large_pdf();
    let len = bytes.len() as u64;
    let report = probe_bytes(
        "upload.pdf",
        bytes,
        ProbeOptions {
            targets: vec!["page_count".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(report.execution.actual_cost.physical_bytes_read, len);
    assert_eq!(
        report.results["pdf.page_count"].value,
        Some(serde_json::json!(1))
    );
    assert_eq!(report.diagnostics[0].code, "BUDGET_EXPANDED");
}
