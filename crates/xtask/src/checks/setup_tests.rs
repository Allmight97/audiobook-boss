use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use crate::Result;

const PRELUDE: &str = "source <(sed '/^require_prerequisites$/,$d' scripts/setup.sh)\n";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn isolated(cmd: &mut Command) -> &mut Command {
    cmd.env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .env_remove("ABB_TOOLS_BIN")
}

fn capture(cmd: &mut Command) -> Result<(i32, String)> {
    let out = cmd.output()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Ok((out.status.code().ok_or("killed by signal")?, text))
}

fn run(cmd: &mut Command) -> Result<(i32, String)> {
    capture(isolated(cmd))
}

fn setup(body: &str, home: &Path, tools: Option<&Path>) -> Result<(i32, String)> {
    let mut cmd = Command::new("bash");
    cmd.current_dir(repo_root())
        .arg("-c")
        .arg(format!("{PRELUDE}{body}"))
        .env("HOME", home);
    isolated(&mut cmd);
    if let Some(tools) = tools {
        cmd.env("ABB_TOOLS_BIN", tools);
    }
    capture(&mut cmd)
}

fn script(path: &Path, body: &str) -> Result<()> {
    fs::write(path, format!("#!/bin/bash\n{body}"))?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

fn git(root: &Path, args: &[&str]) -> Result<()> {
    let (code, text) = run(Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args))?;
    if code != 0 {
        return Err(format!("git {args:?}: {text}").into());
    }
    Ok(())
}

fn hooks_installed(root: &Path) -> Result<bool> {
    let body = format!("git_hooks_installed {}", root.display());
    Ok(setup(&body, root, None)?.0 == 0)
}

#[test]
fn hooks_accept_repo_path_and_cursor_wrapper_that_still_runs_them() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    git(&root, &["init", "-q"])?;
    assert!(!hooks_installed(&root)?);
    git(&root, &["config", "core.hooksPath", ".githooks"])?;
    assert!(hooks_installed(&root)?);
    let absolute = root.join(".githooks");
    git(
        &root,
        &["config", "core.hooksPath", &absolute.to_string_lossy()],
    )?;
    assert!(hooks_installed(&root)?);
    let wrapper = root.join("cursor-hooks");
    fs::create_dir(&wrapper)?;
    let original = wrapper.join(".cursor-original-hooks-path");
    fs::write(&original, format!("{}\n", absolute.display()))?;
    git(
        &root,
        &["config", "core.hooksPath", &wrapper.to_string_lossy()],
    )?;
    assert!(hooks_installed(&root)?);
    fs::write(&original, ".githooks\n")?;
    assert!(hooks_installed(&root)?);
    fs::write(&original, "/tmp/other-hooks\n")?;
    assert!(!hooks_installed(&root)?);
    Ok(())
}

#[test]
fn tools_folder_defaults_to_abb_owned_path_and_honors_override() -> Result<()> {
    let home = tempfile::tempdir()?;
    let print = "printf '%s\\n' \"${tools_bin}\"";
    let (code, text) = setup(print, home.path(), None)?;
    assert_eq!(code, 0, "{text}");
    let default = home.path().join(".local/share/audiobook-boss/bin");
    assert_eq!(
        text.lines().next(),
        Some(default.to_string_lossy().as_ref())
    );
    let custom = home.path().join("tools-override");
    let (code, text) = setup(print, home.path(), Some(&custom))?;
    assert_eq!(code, 0, "{text}");
    assert_eq!(text.lines().next(), Some(custom.to_string_lossy().as_ref()));
    Ok(())
}

fn ensure_zizmor_with(installed: Option<&str>) -> Result<(i32, String)> {
    let home = tempfile::tempdir()?;
    let bin = home.path().join("bin");
    fs::create_dir(&bin)?;
    if let Some(version) = installed {
        script(&bin.join("zizmor"), &format!("echo \"zizmor {version}\"\n"))?;
    }
    setup(
        "install_pinned_binary() { echo \"DOWNLOAD $3 $4\"; exit 42; }\nensure_zizmor",
        home.path(),
        Some(&bin),
    )
}

#[test]
fn zizmor_keeps_pinned_binary_and_downloads_checksummed_release_otherwise() -> Result<()> {
    let version = pin("zizmor_version")?;
    let (code, text) = ensure_zizmor_with(Some(&version))?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains(&format!("Using zizmor {version}")), "{text}");
    for installed in [None, Some("0.0.1")] {
        let (code, text) = ensure_zizmor_with(installed)?;
        assert_eq!(code, 42, "{text}");
        let url = format!(
            "DOWNLOAD https://github.com/zizmorcore/zizmor/releases/download/v{version}/zizmor-"
        );
        assert!(text.contains(&url), "{text}");
        let sha = text.trim_end().rsplit(' ').next().ok_or("no checksum")?;
        assert!(
            sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
            "{text}"
        );
    }
    Ok(())
}

fn pin(name: &str) -> Result<String> {
    let text = fs::read_to_string(repo_root().join("scripts/setup.sh"))?;
    let prefix = format!("{name}=");
    Ok(text
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .ok_or_else(|| format!("setup.sh lacks {name}"))?
        .to_owned())
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[test]
fn ffmpeg_readback_pins_month_end_release_on_major_nine() -> Result<()> {
    let release = pin("ffmpeg_cli_release")?;
    let date = release
        .strip_prefix("autobuild-")
        .ok_or("expected autobuild-YYYY-MM-DD-HH-MM")?;
    let parts = date
        .split('-')
        .map(str::parse::<u32>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let [year, month, day, hour, minute] = parts[..] else {
        return Err(format!("expected autobuild-YYYY-MM-DD-HH-MM, got {release}").into());
    };
    assert!(
        (1..=12).contains(&month) && hour < 24 && minute < 60,
        "{release}"
    );
    assert_eq!(
        day,
        days_in_month(year, month),
        "daily FFmpeg-Builds releases expire after 14 days; {release} is not the last day of its month"
    );
    let branch = pin("ffmpeg_cli_branch")?;
    let minor = branch.strip_prefix("9.").ok_or("branch must be 9.x")?;
    assert!(!minor.is_empty() && minor.bytes().all(|b| b.is_ascii_digit()));
    let build = pin("ffmpeg_cli_build")?;
    assert!(
        build.starts_with(&format!("n{branch}.")) || build.starts_with(&format!("n{branch}-")),
        "{build}"
    );
    Ok(())
}

fn readback_cli(version: &str) -> Result<(i32, String)> {
    let home = tempfile::tempdir()?;
    let tools = home.path().join("tools");
    fs::create_dir(&tools)?;
    for name in ["ffmpeg", "ffprobe"] {
        let body = format!("echo \"ffmpeg version {version} Copyright\"\n");
        script(&tools.join(name), &body)?;
    }
    setup(
        "is_darwin() { return 1; }\n\
         uname() { if [[ \"$1\" == -m ]]; then printf x86_64; else printf Linux; fi; }\n\
         fetch_verified() { printf 'DOWNLOAD %s %s\\n' \"$1\" \"$2\"; exit 42; }\n\
         ensure_readback_cli",
        home.path(),
        Some(&tools),
    )
}

#[test]
fn ffmpeg_readback_installs_pinned_build_unless_tools_folder_has_it() -> Result<()> {
    let (release, build, branch) = (
        pin("ffmpeg_cli_release")?,
        pin("ffmpeg_cli_build")?,
        pin("ffmpeg_cli_branch")?,
    );
    let (code, text) = readback_cli("n9.0.1-1-g0000000000-20261001")?;
    assert_eq!(code, 42, "{text}");
    let expected = format!("DOWNLOAD https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/{release} ffmpeg-{build}-linux64-gpl-{branch}.tar.xz");
    assert!(text.contains(&expected), "{text}");
    let (code, text) = readback_cli(&format!("{build}-20261031"))?;
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("DOWNLOAD"), "{text}");
    assert!(
        text.contains(&format!("Using FFmpeg readback CLI {build}")),
        "{text}"
    );
    Ok(())
}

#[test]
fn ci_installs_pinned_tools_through_setup() -> Result<()> {
    let workflow = fs::read_to_string(repo_root().join(".github/workflows/ci.yml"))?;
    for banned in ["taiki-e/install-action", "cargo-audit@", "cargo-deny@"] {
        assert!(!workflow.contains(banned), "{banned}");
    }
    assert!(workflow.contains("bash scripts/setup.sh supply-chain"));
    Ok(())
}

struct HookRepo {
    _dir: tempfile::TempDir,
    root: PathBuf,
    calls: PathBuf,
}

fn hook_repo() -> Result<HookRepo> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    for sub in ["bin", ".githooks"] {
        fs::create_dir(root.join(sub))?;
    }
    fs::copy(
        repo_root().join(".githooks/pre-commit"),
        root.join(".githooks/pre-commit"),
    )?;
    let calls = root.join("cargo-calls");
    script(
        &root.join("bin/cargo"),
        &format!(
            "echo \"$*\" >> {}\nif grep -rqs BAD --include='*.rs' .; then exit 11; fi\n",
            calls.display()
        ),
    )?;
    fs::write(root.join(".gitignore"), "bin/\ncargo-calls\n")?;
    git(&root, &["init", "-q"])?;
    Ok(HookRepo {
        _dir: dir,
        root,
        calls,
    })
}

fn pre_commit(repo: &HookRepo) -> Result<(i32, String)> {
    let path = format!(
        "{}:{}",
        repo.root.join("bin").display(),
        std::env::var("PATH")?
    );
    run(Command::new("bash")
        .current_dir(&repo.root)
        .arg(".githooks/pre-commit")
        .env("PATH", path))
}

#[test]
fn pre_commit_checks_staged_bytes_not_working_bytes() -> Result<()> {
    for (staged, working, expected) in [("GOOD", "BAD", 0), ("BAD", "GOOD", 11)] {
        let repo = hook_repo()?;
        let candidate = repo.root.join("candidate.rs");
        fs::write(&candidate, format!("{staged}\n"))?;
        git(&repo.root, &["add", "."])?;
        fs::write(&candidate, format!("{working}\n"))?;
        let (code, text) = pre_commit(&repo)?;
        assert_eq!(code, expected, "staged {staged}: {text}");
        assert!(fs::read_to_string(&repo.calls)?.contains("fmt --all -- --check"));
    }
    Ok(())
}

#[test]
fn pre_commit_runs_staged_checks_for_deletion_only_commits() -> Result<()> {
    let repo = hook_repo()?;
    fs::write(repo.root.join("notes.txt"), "plain text\n")?;
    git(&repo.root, &["add", "."])?;
    git(&repo.root, &["commit", "-q", "-m", "base", "--no-verify"])?;
    git(&repo.root, &["rm", "-q", "notes.txt"])?;
    let (code, text) = pre_commit(&repo)?;
    assert_eq!(code, 0, "{text}");
    assert!(
        fs::read_to_string(&repo.calls)?
            .contains("run --locked --quiet -p xtask -- check --staged"),
        "{text}"
    );
    Ok(())
}

#[test]
fn linux_tooling_reports_missing_hook_linkers() -> Result<()> {
    let home = tempfile::tempdir()?;
    let (code, text) = setup(
        r#"
is_linux() { return 0; }
owns_git_hooks() { return 1; }
zizmor_ready() { return 0; }
missing_apt_packages() { printf '%s\n' "$@"; }
check_tooling
exit "$missing"
"#,
        home.path(),
        None,
    )?;
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("clang mold"), "{text}");
    Ok(())
}

#[test]
fn tooling_check_reports_missing_actionlint_and_shellcheck() -> Result<()> {
    let home = tempfile::tempdir()?;
    let check = |absent: &str| {
        let body = format!(
            "is_linux() {{ return 1; }}\n\
             owns_git_hooks() {{ return 1; }}\n\
             zizmor_ready() {{ return 0; }}\n\
             have() {{ [[ \" {absent} \" != *\" $1 \"* ]]; }}\n\
             check_tooling\n\
             exit \"$missing\""
        );
        setup(&body, home.path(), None)
    };
    let (code, text) = check("")?;
    assert_eq!(code, 0, "{text}");
    for tool in ["actionlint", "shellcheck"] {
        let (code, text) = check(tool)?;
        assert_eq!(code, 1, "{text}");
        assert!(text.contains(&format!("MISSING {tool} ")), "{text}");
    }
    Ok(())
}

#[test]
fn print_env_puts_abb_opus_first_once() -> Result<()> {
    let home = tempfile::tempdir()?;
    let version = pin("opus_version")?;
    let opus = home.path().join(format!("opus-{version}/lib/pkgconfig"));
    let opus = opus.to_string_lossy();
    for (before, rest) in [
        (String::new(), ""),
        (opus.to_string(), ""),
        ("/a b:/c".to_owned(), ":/a b:/c"),
        (format!("/a b:{opus}:{opus}:/c"), ":/a b:/c"),
    ] {
        let mut cmd = Command::new("bash");
        isolated(&mut cmd)
            .current_dir(repo_root())
            .args([
                "-c",
                "exports=\"$(bash scripts/setup.sh --print-env)\" && eval \"$exports\" && printf '%s' \"$PKG_CONFIG_PATH\"",
            ])
            .env("ABB_TOOLS_BIN", home.path().join("bin"))
            .env("PKG_CONFIG_PATH", &before);
        let (code, text) = capture(&mut cmd)?;
        assert_eq!(code, 0, "{text}");
        assert_eq!(text, format!("{opus}{rest}"), "from {before}");
    }
    Ok(())
}

#[test]
fn failing_print_env_stops_every_caller() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let scripts = dir.path().join("scripts");
    let bin = dir.path().join("bin");
    fs::create_dir(&scripts)?;
    fs::create_dir(&bin)?;
    script(
        &scripts.join("setup.sh"),
        "[ \"${1:-}\" = --print-env ] || exit 0\necho 'setup broke' >&2\nexit 7\n",
    )?;
    script(&bin.join("sudo"), "echo 'sudo ran'\nexit 9\n")?;
    script(&bin.join("cargo"), "echo 'cargo ran'\nexit 9\n")?;
    fs::copy(
        repo_root().join("scripts/abb-dev.sh"),
        scripts.join("abb-dev.sh"),
    )?;

    let error = super::tools::setup_env(dir.path())
        .expect_err("a failed --print-env must fail")
        .to_string();
    assert!(error.contains("setup broke"), "{error}");

    let path = format!("{}:{}", bin.display(), std::env::var("PATH")?);
    let (code, text) = run(Command::new("bash")
        .arg(scripts.join("abb-dev.sh"))
        .env("PATH", &path))?;
    assert_eq!((code, text.as_str()), (7, "setup broke\n"));

    let env_file = dir.path().join("claude-env");
    let (code, text) = run(Command::new("bash")
        .arg(repo_root().join(".claude/hooks/session-start.sh"))
        .env("CLAUDE_CODE_REMOTE", "true")
        .env("CLAUDE_PROJECT_DIR", dir.path())
        .env("CLAUDE_ENV_FILE", &env_file))?;
    assert_eq!((code, text.as_str()), (7, "setup broke\n"));
    assert!(!env_file.exists());

    let cursor = fs::read_to_string(repo_root().join(".cursor/environment.json"))?;
    let cursor: serde_json::Value = serde_json::from_str(&cursor)?;
    let install = cursor["install"].as_str().ok_or("no install command")?;
    let (code, text) = run(Command::new("bash")
        .current_dir(dir.path())
        .args(["-c", install])
        .env("HOME", dir.path())
        .env("PATH", &path))?;
    assert_eq!((code, text.as_str()), (7, "setup broke\n"));
    Ok(())
}
