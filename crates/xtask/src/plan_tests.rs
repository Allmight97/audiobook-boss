use super::{
    cli,
    core::{
        self,
        Lane::{Apple, Core, Engine, Host, Media, SupplyChain, Tooling},
    },
    lane_input_files, required_lanes_for_base, ALL_LANES,
};
use serde_json::json;
use std::{fs, path::Path, process::Command};

#[test]
fn covers_tracked_paths_and_explains_exemptions() -> crate::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert_eq!(
        core::LANES.iter().map(|l| l.name()).collect::<Vec<_>>(),
        ALL_LANES
    );
    for file in core::repository(&root)?.split_terminator('\0') {
        assert!(!core::explain(file).ends_with("  unmapped"), "{file}");
    }
    assert!(core::NO_LANE_RULES
        .iter()
        .all(|(_, r)| !r.trim().is_empty()));
    assert!(core::explain("CHANGELOG.md").contains("no-lane  CHANGELOG.md  release history"));
    Ok(())
}

#[test]
fn globstars_cross_zero_or_more_directories_and_match_dotfiles() {
    for (pattern, path, expected) in [
        (".github/**", ".github/workflows/ci.yml", true),
        ("crates/**/*.md", "crates/.hidden.md", true),
        ("crates/**/*.md", "crates/a/b/c.md", true),
        ("crates/**/*.md", "crates/a/b/c.rs", false),
        ("*.rs", "src/lib.rs", false),
        ("a?c", "aéc", true),
        ("a?c", "ac", false),
        ("a*b*c", "abc", true),
        ("a*", "a", true),
        ("**/file", "file", true),
        ("**/file", "profile", false),
        ("**/*.md", ".hidden/.docs.md", true),
    ] {
        assert_eq!(core::glob(pattern, path), expected, "{pattern} {path}");
    }
    assert_eq!(
        core::match_rules(
            &["!crates/xtask/**", "crates/**"],
            "crates/xtask/src/lib.rs"
        ),
        None
    );
    assert_eq!(core::match_rules(&["!a"], "b"), None);
}

#[test]
fn xtask_isolated_except_for_shared_checks() {
    for (path, expected) in [
        ("crates/xtask/src/lib.rs", vec![Tooling]),
        ("crates/xtask/src/complexity/mod.rs", vec![Core, Tooling]),
        ("crates/xtask/src/checks/tiers.rs", vec![Core, Tooling]),
        ("crates/xtask/src/ffmpeg/mod.rs", vec![Engine, Tooling]),
        ("crates/abb-media-core/AGENTS.md", vec![Tooling]),
        (
            "crates/abb-engine/src/lib.rs",
            vec![Core, Engine, Media, Host, Tooling],
        ),
        (
            "crates/abb-media-pipeline/src/lib.rs",
            vec![Core, Engine, Media, Host, Apple, Tooling],
        ),
        ("crates/xtask/src/verify.rs", core::LANES.to_vec()),
        ("scripts/ci-plan.rs", core::LANES.to_vec()),
        ("site/index.md", vec![]),
    ] {
        assert_eq!(
            core::LANES
                .iter()
                .copied()
                .filter(|l| l.matched(path).is_some())
                .collect::<Vec<_>>(),
            expected,
            "{path}"
        );
    }
}

#[test]
fn cli_accepts_both_paths_and_rejects_conflicting_modes() -> crate::Result<()> {
    let args = cli().try_get_matches_from(["plan", "--explain", "LICENSE", "scripts/setup.sh"])?;
    assert_eq!(args.get_many::<String>("explain").expect("paths").len(), 2);
    assert_eq!(
        core::explain("crates/xtask/src/lib.rs"),
        "crates/xtask/src/lib.rs\n  tooling  crates/**"
    );
    assert!(cli()
        .try_get_matches_from(["plan", "--advisories"])?
        .get_flag("advisories"));
    assert!(cli()
        .try_get_matches_from(["plan", "--advisories", "HEAD"])
        .is_err());
    assert!(cli().try_get_matches_from(["plan", "--explain"]).is_err());
    assert!(cli()
        .try_get_matches_from(["plan", "needed", "HEAD"])
        .is_ok());
    Ok(())
}

#[test]
fn jobs_follow_platform_and_native_requirements() -> crate::Result<()> {
    for (lanes, expected) in [
        (vec![SupplyChain], json!([])),
        (
            vec![Core],
            json!([{"os":"macos-26","lanes":["core"],"native":false}]),
        ),
        (
            vec![Engine, Media],
            json!([
                {"os":"ubuntu-24.04","lanes":["engine","media"],"native":true},
                {"os":"macos-26","lanes":["engine","media","apple"],"native":true}
            ]),
        ),
        (
            vec![Host],
            json!([
                {"os":"ubuntu-24.04","lanes":["host"],"native":true},
                {"os":"macos-26","lanes":["host"],"native":true}
            ]),
        ),
    ] {
        let output = core::outputs(&lanes);
        let data = output
            .lines()
            .filter_map(|l| l.split_once('='))
            .collect::<std::collections::HashMap<_, _>>();
        let matrix: serde_json::Value = serde_json::from_str(data["matrix"])?;
        let plan: serde_json::Value = serde_json::from_str(data["plan"])?;
        assert_eq!(matrix["include"], expected);
        assert_eq!(plan["rust"], expected);
        assert_eq!(
            data["supply_chain"],
            lanes.contains(&SupplyChain).to_string()
        );
        assert_eq!(data["rust_needed"], (expected != json!([])).to_string());
    }
    Ok(())
}

fn git(root: &Path, args: &[&str]) -> crate::Result<String> {
    crate::output(
        Command::new("git")
            .current_dir(root)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args),
    )
}

#[test]
fn stacked_base_staged_dirty_untracked_deleted_and_unmapped() -> crate::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"])?;
    fs::create_dir_all(root.join("crates/xtask/src/checks"))?;
    fs::write(root.join("crates/xtask/src/checks/tiers.rs"), "old")?;
    fs::write(root.join("unknown.file"), "gone")?;
    git(root, &["add", "."])?;
    let tree = git(root, &["write-tree"])?;
    let head = git(root, &["commit-tree", &tree, "-m", "start"])?;
    git(root, &["update-ref", "HEAD", &head])?;
    fs::write(root.join("Cargo.toml"), "base only")?;
    git(root, &["add", "."])?;
    let advanced = git(root, &["write-tree"])?;
    let base = git(
        root,
        &["commit-tree", &advanced, "-p", &head, "-m", "advanced"],
    )?;
    git(root, &["rm", "-qf", "Cargo.toml", "unknown.file"])?;
    assert!(required_lanes_for_base(root, &base)?.is_empty());
    fs::remove_file(root.join("crates/xtask/src/checks/tiers.rs"))?;
    assert_eq!(required_lanes_for_base(root, &base)?, ["core", "tooling"]);
    fs::write(root.join("deny.toml"), "new")?;
    assert_eq!(
        required_lanes_for_base(root, &base)?,
        ["core", "tooling", "supply-chain"]
    );
    git(root, &["add", "deny.toml"])?;
    assert_eq!(
        required_lanes_for_base(root, &base)?,
        ["core", "tooling", "supply-chain"]
    );
    assert_eq!(lane_input_files(root, "supply-chain")?, ["deny.toml"]);
    assert!(lane_input_files(root, "typo").is_err());
    fs::write(root.join("unmapped.file"), "new")?;
    assert!(required_lanes_for_base(root, &base)
        .expect_err("unmapped")
        .to_string()
        .contains("unmapped.file"));
    git(root, &["add", "unmapped.file"])?;
    assert!(required_lanes_for_base(root, &base).is_err());
    Ok(())
}
