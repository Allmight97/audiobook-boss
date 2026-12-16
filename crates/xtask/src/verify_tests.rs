use std::{collections::BTreeMap, fs, os::unix::fs::PermissionsExt, path::Path};

use super::*;

fn programs(steps: &[Step]) -> Vec<String> {
    steps
        .iter()
        .map(|s| format!("{} {}", s.program, s.args.join(" ")))
        .collect()
}

fn receipt(status: Status, fingerprint: &str, tool: &str) -> Receipt {
    Receipt {
        inputs: Inputs {
            fingerprint: fingerprint.to_owned(),
            revision: "abc".to_owned(),
            os: "macos".to_owned(),
            arch: "aarch64".to_owned(),
            tools: BTreeMap::from([("cargo".to_owned(), tool.to_owned())]),
        },
        lane: "core".to_owned(),
        status,
        duration_seconds: 1,
        finished_at: "2026-01-01T00:00:00Z".to_owned(),
        log: ".logs/verification/run-x/core.log".to_owned(),
        observed_after: None,
    }
}

#[test]
fn lanes_run_rust_and_xtask_steps_without_bun_or_node() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for lane in plan::lane_names() {
        let steps = lane_steps(&root, lane, "origin/main").expect("steps");
        assert!(!steps.is_empty(), "{lane}");
        assert!(
            steps
                .iter()
                .all(|s| !matches!(s.program, "bun" | "node" | "bunx")),
            "{lane}"
        );
    }
    let core = programs(&lane_steps(&root, "core", "HEAD").expect("core"));
    assert!(core.contains(&"cargo xtask check tiers".to_owned()));
    assert!(core.contains(&"cargo xtask check-complexity".to_owned()));
    assert!(core
        .iter()
        .any(|s| s.starts_with("cargo test --locked -p abb-audible-core")
            && s.contains("-p abb-remote-source-core")));
    let tooling = programs(&lane_steps(&root, "tooling", "base-sha").expect("tooling"));
    assert!(tooling.contains(&"cargo xtask check all --against base-sha".to_owned()));
    assert!(tooling
        .iter()
        .any(|s| s.starts_with("shellcheck -S warning") && s.contains(".githooks/pre-commit")));
    assert_eq!(
        programs(&lane_steps(&root, "supply-chain", "HEAD").expect("supply")),
        ["cargo deny check advisories bans licenses sources"]
    );
    assert!(lane_steps(&root, "nope", "HEAD").is_err());
}

#[test]
fn filtered_test_lanes_demand_that_tests_ran() {
    let root = Path::new(".");
    for lane in ["media", "apple"] {
        let steps = lane_steps(root, lane, "HEAD").expect("steps");
        assert!(
            steps
                .iter()
                .filter(|s| s.args.contains(&"test".to_owned()))
                .all(|s| s.counted),
            "{lane}"
        );
    }
    let text = "test result: ok. 3 passed; 0 failed\nrunning\ntest result: ok. 0 passed; 0 failed\ntest result: ok. 4 passed;";
    assert_eq!(passed_tests(text), 7);
    assert_eq!(passed_tests("test result: FAILED. 2 passed; 1 failed"), 0);
}

#[test]
fn fingerprint_tracks_content_mode_deletion_and_context() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    fs::write(root.join("a.rs"), "one").expect("write");
    let files = ["a.rs".to_owned(), "gone.rs".to_owned()];
    let first = fingerprint_files(root, &files, "ctx");
    assert_eq!(
        first,
        fingerprint_files(root, &[files[1].clone(), files[0].clone()], "ctx")
    );
    assert_ne!(first, fingerprint_files(root, &files, "other"));
    fs::set_permissions(root.join("a.rs"), fs::Permissions::from_mode(0o755)).expect("chmod");
    let moded = fingerprint_files(root, &files, "ctx");
    assert_ne!(first, moded);
    fs::write(root.join("gone.rs"), "").expect("write");
    assert_ne!(moded, fingerprint_files(root, &files, "ctx"));
}

#[test]
fn only_a_complete_passing_receipt_skips_a_lane() {
    assert!(receipt_matches(
        Some(&receipt(Status::Pass, "f", "cargo 1")),
        "f"
    ));
    assert!(!receipt_matches(
        Some(&receipt(Status::Pass, "f", "cargo 1")),
        "g"
    ));
    assert!(!receipt_matches(
        Some(&receipt(Status::Fail, "f", "cargo 1")),
        "f"
    ));
    assert!(!receipt_matches(
        Some(&receipt(Status::Invalidated, "f", "cargo 1")),
        "f"
    ));
    assert!(!receipt_matches(
        Some(&receipt(Status::Pass, "f", "unavailable")),
        "f"
    ));
    assert!(!receipt_matches(None, "f"));
}

#[test]
fn receipts_round_trip_as_camel_case_json() {
    let mut written = receipt(Status::Invalidated, "f", "cargo 1");
    written.observed_after = Some(written.inputs.clone());
    let json = serde_json::to_string(&written).expect("json");
    assert!(
        json.contains("\"durationSeconds\":1")
            && json.contains("\"status\":\"invalidated\"")
            && json.contains("\"fingerprint\":\"f\"")
    );
    let read: Receipt = serde_json::from_str(&json).expect("parse");
    assert_eq!(read.observed_after, Some(written.inputs));
}

#[test]
fn formats_utc_dates() {
    assert_eq!(utc(0), [1970, 1, 1, 0, 0, 0]);
    assert_eq!(utc(951_782_400 + 3_723), [2000, 2, 29, 1, 2, 3]);
    assert_eq!(utc(1_798_761_599), [2026, 12, 31, 23, 59, 59]);
}

#[test]
fn selects_named_lanes_once_or_every_default_lane() {
    let root = Path::new(".");
    let named = cli()
        .try_get_matches_from(["verify", "core", "host", "core"])
        .expect("parse");
    assert_eq!(select(root, &named).expect("select"), ["core", "host"]);
    let all = cli().try_get_matches_from(["verify"]).expect("parse");
    let lanes = select(root, &all).expect("select");
    assert_eq!(
        lanes,
        ["core", "engine", "media", "host", "apple", "tooling"]
    );
    assert!(cli().try_get_matches_from(["verify", "bogus"]).is_err());
    assert!(cli()
        .try_get_matches_from(["verify", "core", "--changed", "main"])
        .is_err());
}
