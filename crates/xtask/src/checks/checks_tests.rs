use std::{collections::HashSet, fs, path::Path, process::Command};

use super::*;

fn git_in(dir: &Path, args: &[&str]) {
    let status = crate::outside_hooks(&mut Command::new("git"))
        .current_dir(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .map(|out| out.status.success());
    assert_eq!(status.ok(), Some(true), "git {args:?}");
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    git_in(dir.path(), &["init", "-q", "-b", "main"]);
    fs::write(dir.path().join("big.rs"), "x".repeat(40_000)).expect("write");
    fs::write(dir.path().join("small.rs"), "fn f() {}\n").expect("write");
    git_in(dir.path(), &["add", "."]);
    git_in(dir.path(), &["commit", "-q", "-m", "base"]);
    dir
}

#[test]
fn file_size_ratchets_new_and_grown_files_only() {
    assert!(file_size::over_budget(32_001, None));
    assert!(!file_size::over_budget(32_000, None));
    assert!(file_size::over_budget(40_001, Some(40_000)));
    assert!(!file_size::over_budget(40_000, Some(40_000)));
    assert!(file_size::over_budget(32_001, Some(100)));
    for (path, source) in [
        ("a.rs", true),
        ("b.yml", true),
        ("c.toml", true),
        ("d.sh", true),
        ("e.png", false),
        ("f.md", false),
    ] {
        assert_eq!(file_size::is_source(path), source, "{path}");
    }
    let shown = file_size::describe(&file_size::Over {
        path: "a.rs".into(),
        bytes: 40_004,
        before: Some(40_000),
    });
    assert!(shown.contains("~10,001 tokens") && shown.contains("Cut at least 4 bytes"));
}

#[test]
fn file_size_checks_the_staged_index_against_the_base() {
    let dir = repo();
    let root = dir.path();
    assert!(file_size::run(root, &Scope::Staged).is_ok());
    fs::write(root.join("big.rs"), "x".repeat(40_001)).expect("write");
    fs::write(root.join("vendored.rs"), "x".repeat(40_000)).expect("write");
    fs::write(
        root.join(".gitattributes"),
        "vendored.rs linguist-vendored\n",
    )
    .expect("write");
    git_in(root, &["add", "."]);
    assert!(file_size::run(root, &Scope::Staged).is_err());
    fs::write(root.join("big.rs"), "x".repeat(39_000)).expect("write");
    git_in(root, &["add", "."]);
    assert!(file_size::run(root, &Scope::Staged).is_ok());
}

#[test]
fn file_size_fails_closed_on_a_missing_base() {
    let dir = repo();
    let error =
        file_size::run(dir.path(), &Scope::Against("missing".into())).expect_err("fails closed");
    assert!(error.to_string().contains("fails closed"));
    fs::write(dir.path().join("new.rs"), "x".repeat(33_000)).expect("write");
    git_in(dir.path(), &["add", "."]);
    git_in(dir.path(), &["commit", "-q", "-m", "grow"]);
    assert!(file_size::run(dir.path(), &Scope::Against("HEAD~1".into())).is_err());
    assert!(file_size::run(dir.path(), &Scope::Against("HEAD".into())).is_ok());
}

#[test]
fn reads_staged_contents_from_the_index() {
    let dir = repo();
    fs::write(dir.path().join("small.rs"), "fn g() {}\n").expect("write");
    let files = vec!["small.rs".to_owned(), "gone.rs".to_owned()];
    let index = git::contents(dir.path(), git::Tree::Index, &files).expect("index");
    assert_eq!(
        index.get("small.rs").map(String::as_str),
        Some("fn f() {}\n")
    );
    assert!(!index.contains_key("gone.rs"));
    let worktree = git::contents(dir.path(), git::Tree::Worktree, &files).expect("worktree");
    assert_eq!(
        worktree.get("small.rs").map(String::as_str),
        Some("fn g() {}\n")
    );
}

#[test]
fn tiers_reads_forbidden_names_from_cargo_tree() {
    let tree =
        "abb-app v1.0.0 (/x)\nabb-engine v0.1.0 (/y)\ngpui v0.3.0\nabb-media-pipeline v0.1.0\n";
    let rules = tiers::rules(&["abb-media-core".to_owned()]);
    let direct = rules
        .iter()
        .find(|r| r.krate == "abb-app" && r.direct_fix == Some("reach media through abb_engine."))
        .expect("rule");
    assert_eq!(
        tiers::hits(tree, &direct.forbidden, true).expect("hits"),
        ["abb-media-pipeline"]
    );
    let xtask = rules
        .iter()
        .find(|r| r.krate == "xtask")
        .expect("xtask rule");
    assert_eq!(
        tiers::hits(tree, &xtask.forbidden, false).expect("hits"),
        ["abb-app", "abb-engine", "abb-media-pipeline", "gpui"]
    );
    assert!(rules.iter().any(|r| r.krate == "abb-media-core"));
}

#[test]
fn guidance_keeps_markdown_in_its_homes() {
    let tracked: Vec<String> = [
        "README.md",
        "AGENTS.md",
        "docs/specs/plan.md",
        "crates/x/AGENTS.md",
        "vendor/x/AGENTS.md",
        ".agents/skills/abb-gpui/SKILL.md",
        ".agents/skills/abb-gpui/VISUAL-QA.md",
        ".agents/skills/abb-gpui/notes.md",
        ".agents/stray.md",
        "notes.md",
        "docs/guide.md",
        "CLAUDE.md",
    ]
    .map(String::from)
    .to_vec();
    let found: Vec<String> = guidance::markdown_home_findings(&tracked)
        .into_iter()
        .map(|f| f.file)
        .collect();
    assert_eq!(
        found,
        [
            "crates/x/AGENTS.md",
            "vendor/x/AGENTS.md",
            ".agents/skills/abb-gpui/notes.md",
            ".agents/stray.md",
            "notes.md",
            "docs/guide.md",
            "CLAUDE.md"
        ]
    );
}

#[test]
fn guidance_limits_the_agent_guide_to_a_thousand_words() {
    assert!(guidance::agent_guide_size_finding(&"word ".repeat(1000)).is_none());
    assert!(guidance::agent_guide_size_finding(&"word\n".repeat(1001)).is_some());
}

#[test]
fn guidance_checks_gpui_kit_upstream_links_match_the_gpui_base_release() {
    let locked = "[[package]]\nname = \"gpui-base\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
    assert_eq!(guidance::gpui_base_tag(locked).as_deref(), Some("v1.0.0"));
    let git = "[[package]]\nname = \"gpui-base\"\nversion = \"0.13.0\"\nsource = \"git+https://github.com/longbridge/gpui-kit?rev=243d1a4#243d1a4\"\n";
    assert_eq!(guidance::gpui_base_tag(git), None);
    let text = "Good: https://github.com/longbridge/gpui-kit/tree/v1.0.0/skills\nStale: https://github.com/longbridge/gpui-kit/blob/243d1a42e1aadb7af1addfb6c149e9af45ad81c2/skills/gpui-kit/SKILL.md\n";
    let findings =
        guidance::gpui_kit_ref_findings(".agents/skills/abb-gpui/SKILL.md", text, "v1.0.0");
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].line, 2);
    assert!(findings[0].message.contains("243d1a42e"));
}

#[test]
fn guidance_rejects_copied_commands_trigger_lists_and_missing_paths() {
    let existing: HashSet<&str> = [
        "crates/x/src/lib.rs",
        "scripts/setup.sh",
        "crates/x/README.md",
    ]
    .into();
    let exists = |path: &str| existing.contains(path);
    let context = guidance::Context {
        top_level: ["crates", "scripts"].map(String::from).into(),
        exists: &exists,
    };
    let check = |text: &str| -> Vec<usize> {
        guidance::check_guidance("crates/x/AGENTS.md", text, &context)
            .iter()
            .map(|f| f.line)
            .collect()
    };
    assert_eq!(
        check("Run `cargo test -p x`.\nRun `cargo xtask verify core`.\n"),
        [1]
    );
    assert_eq!(check("```\ncargo clippy --all\n```\n"), [2]);
    assert_eq!(
        check("See `crates/x/src/lib.rs:4` and `README.md`.\n"),
        [] as [usize; 0]
    );
    assert_eq!(
        check("See `crates/x/src/gone.rs`.\nSee `other/x.rs` and `src/lib.rs`.\n"),
        [1]
    );
    assert_eq!(check("CI cancels with cancel-in-progress.\n"), [1]);
    assert_eq!(guidance::normalize("crates/x/../y/./z.rs"), "crates/y/z.rs");
}

#[test]
fn guidance_checks_script_commands_and_relative_links() -> Result<()> {
    let dir = repo();
    let root = dir.path();
    fs::create_dir(root.join("scripts"))?;
    fs::write(root.join("scripts/setup.sh"), "")?;
    fs::write(root.join("AGENTS.md"), "")?;
    let lock = |source: &str| {
        format!("[[package]]\nname = \"gpui-base\"\nversion = \"1.0.0\"\nsource = \"{source}\"\n")
    };
    fs::write(
        root.join("Cargo.lock"),
        lock("registry+https://github.com/rust-lang/crates.io-index"),
    )?;
    fs::create_dir(root.join("docs"))?;
    let guide = root.join("docs/DECISIONS.md");
    fs::write(&guide, "")?;
    git_in(root, &["add", "."]);
    for (text, valid) in [
        ("`bash scripts/setup.sh rust`", true),
        ("`bash scripts/obsolete.sh engine`", false),
        ("`rustc scripts/missing.rs -o planner`", false),
        ("`bun scripts/missing.ts`", false),
        ("```sh\nbash scripts/missing.sh\n```", false),
        ("[root](../AGENTS.md#proof)", true),
        ("[missing](../gone.md)", false),
        ("[external](https://example.org/docs)", true),
        (
            "<https://github.com/longbridge/gpui-kit/tree/v1.0.0/skills>",
            true,
        ),
        (
            "<https://github.com/longbridge/gpui-kit/tree/v0.13.0/skills>",
            false,
        ),
    ] {
        fs::write(&guide, text)?;
        assert_eq!(guidance::run(root).is_ok(), valid, "{text}");
    }
    fs::write(&guide, "")?;
    fs::write(
        root.join("Cargo.lock"),
        lock("git+https://github.com/longbridge/gpui-kit?rev=243d1a4#243d1a4"),
    )?;
    assert!(
        guidance::run(root).is_err(),
        "a git pin turns the link check off"
    );
    fs::write(&guide, [0xff])?;
    assert!(guidance::run(root).is_err());
    Ok(())
}

#[test]
fn parses_renames_in_name_status() {
    let changes = git::name_status("R090\told.rs\tnew.rs\nM\ta.rs\n");
    assert_eq!(changes[0].path, "new.rs");
    assert_eq!(changes[0].origin.as_deref(), Some("old.rs"));
    assert_eq!(
        (changes[1].status, changes[1].origin.is_none()),
        ('M', true)
    );
}

#[test]
fn check_requires_a_named_check_or_staged() {
    let root = Path::new(".");
    let matches = cli().try_get_matches_from(["check"]).expect("parse");
    assert!(run(root, &matches).is_err());
    assert!(cli()
        .try_get_matches_from(["check", "file-size", "--staged", "--against", "main"])
        .is_err());
}
