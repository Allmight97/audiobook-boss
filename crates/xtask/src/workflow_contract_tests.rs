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

#[test]
fn pr_replacement_and_cache_saves_survive_draft_and_failure_transitions() {
    for (before, after) in [
        ("ready_for_review", "edited"),
        ("converted_to_draft", "edited"),
        (", closed]", "]"),
        (
            "  pull_request:",
            "  pull_request:\n    paths-ignore: [docs]",
        ),
        ("  pull_request:", "  pull_request:\n    paths: [src]"),
        ("  pull_request:", "  merge_group:\n  pull_request:"),
        ("branches: [main]", "branches: [main, feature]"),
        ("github.workflow", "github.ref"),
        ("github.event.pull_request.number", "github.sha"),
        (
            "always() && matrix.native && steps.ffmpeg",
            "success() && matrix.native && steps.ffmpeg",
        ),
    ] {
        assert!(
            check(&CI.replacen(before, after, 1)).is_err(),
            "{before} -> {after}"
        );
    }
    let review = include_str!("../../../.github/workflows/claude-review.yml");
    assert!(check(&review.replace("ready_for_review, labeled", "synchronize, labeled")).is_err());
}

#[test]
fn release_dry_run_selects_bundle_inputs() -> crate::Result<()> {
    let workflow = include_str!("../../../.github/workflows/release.yml");
    let filter = workflow
        .split_once("if grep -Eq '")
        .expect("dry-run selector")
        .1
        .split_once('\'')
        .expect("filter end")
        .0;
    for (path, expected) in [
        ("crates/abb-app/src/platform/identity.rs", true),
        ("crates/abb-app/build.rs", true),
        ("crates/abb-app/icons/icon.icns", true),
        ("vendor/faac-sys/upstream/COPYING", true),
        ("vendor/opus/ABB-PROVENANCE.md", true),
        ("vendor/ffmpeg-sys-next-9.0.1/COPYING.LGPLv2.1", true),
        ("README.md", false),
    ] {
        let status = std::process::Command::new("bash")
            .args(["-c", r#"grep -Eq "$1" <<<"$2""#, "bash", filter, path])
            .status()?;
        assert_eq!(status.success(), expected, "{path}");
    }
    Ok(())
}
