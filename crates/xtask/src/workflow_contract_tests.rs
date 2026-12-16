use super::{check, check_workflows};
use std::path::Path;

const CI: &str = include_str!("../../../.github/workflows/ci.yml");
const REVIEW: &str = include_str!("../../../.github/workflows/claude-review.yml");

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
    for (workflow, before, after, reason) in [
        (CI, "ubuntu-24.04", "ubuntu-latest", "runs-on"),
        (CI, "ubuntu-24.04", "windows-2025", "runs-on"),
        (
            CI,
            "timeout-minutes: 45",
            "name: no timeout",
            "timeout-minutes",
        ),
        (
            CI,
            "cache-workspace-crates: false",
            "cache-workspace-crates: true",
            "cache-workspace-crates",
        ),
        (
            CI,
            "cache-on-failure: true",
            "cache-on-failure: false",
            "cache-on-failure",
        ),
        (
            CI,
            "if: always() && steps.ffmpeg-trees",
            "if: success() && steps.ffmpeg-trees",
            "always()",
        ),
        (
            CI,
            "permissions: {}\n",
            "permissions: {}\nconcurrency:\n  group: ci\n  cancel-in-progress: true\n",
            "cancel-in-progress",
        ),
        (CI, "on:\n", "on:\n  merge_group:\n", "merge_group"),
        (
            REVIEW,
            "github.event.pull_request.draft != true",
            "true",
            "draft",
        ),
        (
            REVIEW,
            "github.event.pull_request.draft != true",
            "github.event.pull_request.draft != true || true",
            "draft",
        ),
        (
            REVIEW,
            "ready_for_review, labeled",
            "synchronize, labeled",
            "event types",
        ),
        (
            REVIEW,
            "github.event.pull_request.number",
            "github.sha",
            "concurrency group",
        ),
    ] {
        let bad = workflow.replacen(before, after, 1);
        assert_ne!(bad, workflow, "{before} not found");
        let error = check(&bad).expect_err(before);
        assert!(error.to_string().contains(reason), "{before}: {error}");
    }
}
