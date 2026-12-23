use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{outside_hooks, verify, Result};

const ROOT: &str = "ABB_PUSH_TEST_ROOT";
const ARGS: &str = "ABB_PUSH_TEST_ARGS";
const BY_HAND: &str = "cargo xtask verify --changed origin/main";

#[test]
#[ignore = "the stub cargo in PushRepo runs this as the xtask binary"]
fn xtask_entry() -> Result<()> {
    let (Ok(root), Ok(args)) = (env::var(ROOT), env::var(ARGS)) else {
        return Ok(());
    };
    let matches = verify::cli().try_get_matches_from(args.split(' ').skip(1))?;
    verify::run(Path::new(&root), &matches)
}

struct PushRepo {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl PushRepo {
    fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let base = dir.path().canonicalize()?;
        let root = base.join("checkout");
        for sub in ["bin", ".githooks"] {
            fs::create_dir_all(root.join(sub))?;
        }
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.githooks/pre-push"),
            root.join(".githooks/pre-push"),
        )?;
        let own_copy = root.join("bin/xtask");
        fs::copy(env::current_exe()?, &own_copy)?;
        let cargo = root.join("bin/cargo");
        fs::write(
            &cargo,
            format!(
                r#"#!/usr/bin/env bash
case "$*" in
	xtask*) {ARGS}="$*" exec "{}" --exact {}::xtask_entry --ignored --nocapture ;;
	"deny check"*) echo run >>.logs/lane-runs; bash -c "${{DURING_LANE:-:}}"; ! grep -q BAD deny.toml ;;
	*) echo "stub 1" ;;
esac
"#,
                own_copy.display(),
                module_path!().trim_start_matches("xtask::")
            ),
        )?;
        fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755))?;
        let repo = Self { _dir: dir, root };
        repo.write("README.md", "start\n")?;
        repo.write("deny.toml", "start\n")?;
        repo.write(".gitignore", "bin/\n.logs/\ntarget/\n")?;
        repo.ok("git init -q -b main && git init -q --bare ../remote.git")?;
        repo.ok("git config core.hooksPath .githooks && git remote add origin ../remote.git")?;
        repo.commit("start")?;
        repo.ok("git push -q --no-verify -u origin main")?;
        Ok(repo)
    }

    fn write(&self, file: &str, text: &str) -> Result<()> {
        Ok(fs::write(self.root.join(file), text)?)
    }

    fn sh(&self, script: &str) -> Result<(bool, String)> {
        let path = format!("{}:{}", self.root.join("bin").display(), env::var("PATH")?);
        let mut command = Command::new("bash");
        outside_hooks(&mut command).env_remove("ABB_FILE_SIZE_BASE");
        for role in ["AUTHOR", "COMMITTER"] {
            command
                .env(format!("GIT_{role}_NAME"), "Test")
                .env(format!("GIT_{role}_EMAIL"), "test@example.invalid");
        }
        let out = command
            .current_dir(&self.root)
            .args(["-c", script])
            .env("PATH", path)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env(ROOT, &self.root)
            .output()?;
        let text = [out.stdout, out.stderr].concat();
        Ok((
            out.status.success(),
            String::from_utf8_lossy(&text).into_owned(),
        ))
    }

    fn ok(&self, script: &str) -> Result<String> {
        let (passed, text) = self.sh(script)?;
        assert!(passed, "{script}: {text}");
        Ok(text)
    }

    fn refused(&self, script: &str) -> Result<String> {
        let before = self.ok("git ls-remote origin")?;
        let (passed, text) = self.sh(script)?;
        assert!(!passed, "{script} should be refused: {text}");
        assert_eq!(before, self.ok("git ls-remote origin")?, "{script}");
        Ok(text)
    }

    fn commit(&self, message: &str) -> Result<String> {
        self.ok(&format!("git add . && git commit -qm {message}"))
    }

    fn lane_runs(&self) -> usize {
        fs::read_to_string(self.root.join(".logs/lane-runs")).map_or(0, |text| text.lines().count())
    }
}

#[test]
fn an_uncommitted_fix_does_not_let_a_broken_commit_through() -> Result<()> {
    let repo = PushRepo::new()?;
    repo.write("deny.toml", "BAD\n")?;
    repo.commit("broken")?;
    repo.refused("git push origin main")?;
    repo.write("deny.toml", "fixed\n")?;
    repo.ok(BY_HAND)?;
    for stage in ["true", "git add deny.toml"] {
        repo.ok(stage)?;
        let text = repo.refused("git push origin main")?;
        assert!(text.contains("  deny.toml"), "{text}");
        assert!(text.contains("git stash push"), "{text}");
    }
    Ok(())
}

#[test]
fn a_file_missing_from_the_commit_or_changed_mid_run_refuses_the_push() -> Result<()> {
    let repo = PushRepo::new()?;
    repo.write("deny.toml", "good\n")?;
    repo.commit("good")?;
    fs::create_dir_all(repo.root.join("crates/new"))?;
    repo.write("crates/new/Cargo.toml", "forgotten\n")?;
    let text = repo.refused("git push origin main")?;
    assert!(text.contains("  crates/new/Cargo.toml"), "{text}");
    assert_eq!(repo.lane_runs(), 0);
    fs::remove_dir_all(repo.root.join("crates"))?;
    let text = repo.refused(
        "DURING_LANE='git commit -q --no-verify --allow-empty -m other' git push origin main",
    )?;
    assert!(text.contains("is checked out"), "{text}");
    assert_eq!(repo.lane_runs(), 1);
    Ok(())
}

#[test]
fn only_branch_updates_must_match_the_checkout() -> Result<()> {
    let repo = PushRepo::new()?;
    repo.write("deny.toml", "good\n")?;
    repo.commit("good")?;
    repo.ok("git branch other HEAD~1 && git tag old HEAD~1 && git tag -a -m note noted")?;
    repo.write("deny.toml", "BAD\n")?;
    repo.ok("git push origin old noted")?;
    repo.ok("git push --no-verify origin other && git push origin --delete other")?;
    assert_eq!(repo.lane_runs(), 0);
    let text = repo.refused("git push origin other")?;
    assert!(text.contains("is checked out"), "{text}");
    let text = repo.refused(".githooks/pre-push </dev/null")?;
    assert!(text.contains("  deny.toml"), "{text}");
    Ok(())
}

#[test]
fn a_push_from_a_linked_worktree_keeps_lanes_out_of_the_shared_repository() -> Result<()> {
    let repo = PushRepo::new()?;
    repo.write("deny.toml", "good\n")?;
    repo.commit("good")?;
    repo.ok("git worktree add -q --detach ../linked && mkdir ../scratch")?;
    let before = fs::read_to_string(repo.root.join(".git/config"))?;
    let (pushed, text) = repo.sh(
        "cd ../linked && DURING_LANE='cd ../scratch && git init -q && git config core.hooksPath other' git push origin HEAD:refs/heads/main",
    )?;
    let after = fs::read_to_string(repo.root.join(".git/config"))?;
    assert_eq!(before, after, "{text}");
    assert!(pushed, "{text}");
    assert!(repo.root.join("../scratch/.git/config").exists());
    assert_eq!(repo.lane_runs(), 1);
    Ok(())
}

#[test]
fn a_clean_push_reuses_the_receipt_from_a_run_by_hand() -> Result<()> {
    let repo = PushRepo::new()?;
    repo.write("deny.toml", "good\n")?;
    repo.ok(BY_HAND)?;
    assert_eq!(repo.lane_runs(), 1);
    repo.commit("good")?;
    repo.write("README.md", "unfinished\n")?;
    let text = repo.ok("git push origin main")?;
    assert!(text.contains("current: supply-chain"), "{text}");
    assert_eq!(repo.lane_runs(), 1);
    Ok(())
}
