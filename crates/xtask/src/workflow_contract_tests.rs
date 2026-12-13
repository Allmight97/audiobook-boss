use super::{check, check_workflows};
use std::path::Path;

const CI: &str = include_str!("../../../.github/workflows/ci.yml");

#[test]
fn all_workflows_pass() -> crate::Result<()> {
    check_workflows(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .as_path(),
    )
}

#[test]
fn invalid_jobs_and_triggers_fail_in_their_own_scope() {
    for (before, after, reason) in [
        ("ubuntu-24.04", "ubuntu-latest", "runs-on"),
        ("ubuntu-24.04", "windows-2025", "runs-on"),
        ("timeout-minutes: 5", "name: no timeout", "timeout-minutes"),
        ("github.event.pull_request.draft != true", "true", "draft"),
        (
            "github.event.pull_request.draft != true",
            "github.event.pull_request.draft != true || true",
            "draft",
        ),
        (
            "cache-workspace-crates: false",
            "cache-workspace-crates: true",
            "cache-workspace-crates",
        ),
        (
            "cache-on-failure: true",
            "cache-on-failure: false",
            "cache-on-failure",
        ),
        ("fetch-depth: 0", "fetch-depth: 2", "shallow"),
        (
            "  pull_request:",
            "  pull_request:\n    branches: [main]",
            "branches",
        ),
        (
            "cancel-in-progress: ${{ github.event_name == 'pull_request' }}",
            "cancel-in-progress: true",
            "cancel-in-progress",
        ),
    ] {
        let bad = CI.replacen(before, after, 1);
        let error = check(&bad).expect_err(before);
        assert!(error.to_string().contains(reason), "{before}: {error}");
    }
}

#[test]
fn gate_requires_complete_outputs_and_success_for_selected_jobs() -> crate::Result<()> {
    let gate = CI
        .split_once("\n  gate:\n")
        .expect("gate job")
        .1
        .split_once("\n  cache-cleanup:")
        .expect("cleanup job")
        .0;
    assert!(!gate.contains("uses:"));
    let script = gate.split_once("run: |\n").expect("gate script").1;
    for (key, value, success) in [
        ("RUST_RESULT", "success", true),
        ("RUST_RESULT", "skipped", false),
        ("RUST_RESULT", "failure", false),
        ("RUST_RESULT", "cancelled", false),
        ("CHANGES", "failure", false),
        ("CORE", "", false),
        ("MATRIX", "", false),
        ("PLAN", "", false),
        ("SUPPLY", "true", false),
        ("TOOLING_RESULT", "success", true),
    ] {
        let output = std::process::Command::new("bash")
            .args(["-ec", script])
            .envs([
                ("CHANGES", "success"),
                ("PLAN", "{}"),
                ("MATRIX", "{}"),
                ("RUST", "true"),
                ("RUST_RESULT", "success"),
                ("CORE", "false"),
                ("CORE_RESULT", "skipped"),
                ("TOOLING", "false"),
                ("TOOLING_RESULT", "skipped"),
                ("SUPPLY", "false"),
                ("SUPPLY_RESULT", "skipped"),
            ])
            .env(key, value)
            .output()?;
        assert_eq!(
            output.status.success(),
            success,
            "{key}={value}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}
