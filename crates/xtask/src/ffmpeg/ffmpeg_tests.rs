use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

use regex::Regex;
use tempfile::TempDir;

use super::{
    release::{
        find_containing_release, move_pin, parse_release_tags, release_branch_for_tag,
        release_check_comment, sync_release_check, with_notice_commit,
    },
    upstream::{parse_commits, render_report, watched_paths, Commit, Report},
    used_files::{
        check_components, compare_used_files, dependency_paths, parse_used_files,
        render_used_files, UsedFilesCheck,
    },
    Gh, SYS_CRATE,
};
use crate::Result;

const PIN: &str = "05c674c9132eb13e65e3fb6e9b4cf1cad1219fd5";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).expect("read")
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn build_rs_components_match_the_provenance_table_apart_from_configure_selected() {
    let sys = repo_root().join(SYS_CRATE);
    check_components(&read(&sys, "build.rs"), &read(&sys, "ABB-PROVENANCE.md"))
        .expect("components match");
    let drifted = check_components(
        r#"const ABB: &[(&str, &[&str])] = &[("encoder", &["aac"]), ("muxer", &["mp4"])];"#,
        "| Encoders | `aac` | x |\n",
    );
    assert!(drifted
        .expect_err("drift")
        .to_string()
        .contains("build.rs only: [muxer mp4]"));
}

#[test]
fn dependency_paths_read_sources_and_headers_without_system_headers() {
    let dependencies = [
        "libavformat/aacdec.o: \\",
        "  /Applications/Xcode.app/SDKs/MacOSX.sdk/usr/include/stdio.h \\",
        "  libavformat/aacdec.c ./libavutil/avassert.h config.h \\",
        "  libavutil/aarch64/intreadwrite.h",
        "libavutil/avassert.h:",
    ]
    .join("\n");
    assert_eq!(
        dependency_paths(&dependencies),
        strings(&[
            "libavformat/aacdec.c",
            "libavutil/avassert.h",
            "config.h",
            "libavutil/aarch64/intreadwrite.h",
        ])
    );
}

#[test]
fn compare_names_unlisted_compiled_files_and_listed_files_gone_from_the_pin() {
    let tracked: HashSet<String> = strings(&[
        "libavcodec/aacenc.c",
        "libavcodec/x86/aacencdsp.asm",
        "libavutil/log.h",
    ])
    .into_iter()
    .collect();
    let used: BTreeSet<String> = strings(&["libavcodec/aacenc.c", "libavcodec/x86/aacencdsp.asm"])
        .into_iter()
        .collect();
    assert_eq!(
        compare_used_files(
            &strings(&["libavcodec/aacenc.c", "libavformat/vorbiscomment.c"]),
            &used,
            &tracked,
        ),
        UsedFilesCheck {
            unlisted: strings(&["libavcodec/x86/aacencdsp.asm"]),
            gone: strings(&["libavformat/vorbiscomment.c"]),
        }
    );
}

#[test]
fn used_files_are_written_sorted_once_per_file() {
    assert_eq!(render_used_files(["b.c", "a.h", "b.c"]), "a.h\nb.c\n");
    assert_eq!(parse_used_files("a.h\nb.c\n"), strings(&["a.h", "b.c"]));
}

#[test]
fn watched_paths_follow_renames_of_listed_files_only() {
    let renames = "R100\tlibavformat/vorbiscomment.c\tlibavformat/vorbis/comment/write.c\nR097\tlibavcodec/x86/cabac.h\tlibavcodec/x86/cabac_new.h";
    assert_eq!(
        watched_paths(
            &strings(&["libavformat/vorbiscomment.c", "libavformat/movenc.c"]),
            renames
        ),
        strings(&[
            ":(literal)libavformat/vorbiscomment.c",
            ":(literal)libavformat/movenc.c",
            ":(literal)libavformat/vorbis/comment/write.c",
        ])
    );
    assert_eq!(
        watched_paths(&strings(&["libavformat/movenc.c"]), ""),
        strings(&[":(literal)libavformat/movenc.c"])
    );
}

fn commit(hash: &str, date: &str, subject: &str) -> Commit {
    Commit {
        hash: hash.into(),
        date: date.into(),
        subject: subject.into(),
    }
}

#[test]
fn commits_split_on_tabs_and_keep_tabs_in_a_subject() {
    assert_eq!(
        parse_commits("abc123\t2026-11-10\tavcodec/aac: fix\nfff000\t2026-11-09\ta\tb\n"),
        vec![
            commit("abc123", "2026-11-10", "avcodec/aac: fix"),
            commit("fff000", "2026-11-09", "a\tb"),
        ]
    );
    assert!(parse_commits("").is_empty());
}

#[test]
fn report_says_when_nothing_changed_and_escapes_table_bars() {
    let mut report = Report {
        pin: "49a3b1f259e1c34033bf6cca4091a4cb07ebf90d".into(),
        head: "1".repeat(40),
        commits: vec![],
    };
    assert!(render_report(&report).contains("no relevant upstream changes"));
    report.commits = vec![commit("abcdef0123456789", "2026-11-10", "aac | fix")];
    let text = render_report(&report);
    assert!(text.contains("| `abcdef0123` | 2026-11-10 | aac \\| fix |"));
    assert!(!text.contains("no relevant upstream changes"));
}

fn refs(tags: &[&str]) -> String {
    tags.iter()
        .map(|tag| format!("refs/tags/{tag}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn release_tags_at_or_above_major_nine_sort_newest_first_without_dev_tags() {
    let text = refs(&[
        "n8.1.3", "n9.0", "n9.0.2", "n9.1", "n9.1-dev", "n9.2-dev", "n9.2", "n9.2.10", "n10.0",
    ]);
    assert_eq!(
        parse_release_tags(&text, 9).expect("tags"),
        strings(&["n10.0", "n9.2.10", "n9.2", "n9.1", "n9.0.2", "n9.0"])
    );
}

#[test]
fn release_tags_map_to_their_release_branch() {
    assert_eq!(release_branch_for_tag("n9.2").expect("tag"), "release/9.2");
    assert_eq!(
        release_branch_for_tag("n9.2.1").expect("tag"),
        "release/9.2"
    );
    assert_eq!(
        release_branch_for_tag("n9.2-dev")
            .expect_err("dev")
            .to_string(),
        "Not an FFmpeg release tag: 'n9.2-dev'."
    );
}

#[derive(Default)]
struct FakeGh {
    issue_state: Option<&'static str>,
    tags: Vec<&'static str>,
    compare: HashMap<&'static str, &'static str>,
    comments: Vec<String>,
    calls: RefCell<Vec<(Vec<String>, Option<String>)>>,
}

impl FakeGh {
    fn posted(&self) -> Option<(Vec<String>, Option<String>)> {
        self.calls
            .borrow()
            .iter()
            .find(|(args, _)| args.iter().any(|a| a == "POST"))
            .cloned()
    }
}

impl Gh for FakeGh {
    fn call(&self, args: &[String], input: Option<&str>) -> Result<String> {
        self.calls
            .borrow_mut()
            .push((args.to_vec(), input.map(str::to_owned)));
        if args.iter().any(|a| a == "POST") {
            return Ok("{}".into());
        }
        let endpoint = args
            .iter()
            .find(|a| a.starts_with("repos/"))
            .cloned()
            .unwrap_or_default();
        if endpoint == "repos/o/r/issues/669" {
            return Ok(self.issue_state.unwrap_or("open").into());
        }
        if endpoint == "repos/FFmpeg/FFmpeg/git/matching-refs/tags/n" {
            return Ok(refs(&self.tags));
        }
        let compare = Regex::new(r"repos/FFmpeg/FFmpeg/compare/[^.]+\.\.\.([^?]+)")?;
        if let Some(caps) = compare.captures(&endpoint) {
            return Ok(self
                .compare
                .get(&caps[1])
                .unwrap_or(&"diverged")
                .to_string());
        }
        if endpoint.starts_with("repos/o/r/issues/669/comments") {
            return Ok(self
                .comments
                .iter()
                .map(|body| serde_json::json!({ "body": body }).to_string())
                .collect::<Vec<_>>()
                .join("\n"));
        }
        Err(format!("Unexpected gh call: {}", args.join(" ")).into())
    }
}

fn fake(tags: &[&'static str], compare: &[(&'static str, &'static str)]) -> FakeGh {
    FakeGh {
        tags: tags.to_vec(),
        compare: compare.iter().copied().collect(),
        ..FakeGh::default()
    }
}

#[test]
fn no_release_when_every_tag_is_diverged_or_behind() {
    let gh = fake(
        &["n9.0", "n9.1", "n9.2-dev"],
        &[("n9.0", "behind"), ("n9.1", "diverged")],
    );
    assert_eq!(find_containing_release(PIN, &gh).expect("check"), None);
}

#[test]
fn newest_release_whose_compare_is_ahead_or_identical_wins() {
    let gh = fake(
        &["n9.1", "n9.2", "n9.2.1"],
        &[
            ("n9.1", "diverged"),
            ("n9.2", "identical"),
            ("n9.2.1", "ahead"),
        ],
    );
    assert_eq!(
        find_containing_release(PIN, &gh).expect("check"),
        Some("n9.2.1".into())
    );
}

#[test]
fn release_check_stays_silent_when_no_tag_contains_the_pin() {
    let gh = fake(&["n9.1", "n9.2-dev"], &[("n9.1", "diverged")]);
    assert_eq!(
        sync_release_check(PIN, 669, &gh, "o/r").expect("check"),
        "no FFmpeg release tag contains pin 05c674c913"
    );
    assert!(gh.posted().is_none());
}

#[test]
fn release_check_posts_one_comment_once_a_tag_contains_the_pin() {
    let gh = fake(
        &["n9.1", "n9.2"],
        &[("n9.1", "diverged"), ("n9.2", "ahead")],
    );
    assert_eq!(
        sync_release_check(PIN, 669, &gh, "o/r").expect("check"),
        "commented on issue #669 for n9.2 (release/9.2)"
    );
    let (args, input) = gh.posted().expect("posted");
    assert_eq!(
        args,
        strings(&[
            "api",
            "--method",
            "POST",
            "repos/o/r/issues/669/comments",
            "--input",
            "-"
        ])
    );
    let body: serde_json::Value = serde_json::from_str(&input.expect("input")).expect("json body");
    assert_eq!(
        body,
        serde_json::json!({ "body": release_check_comment("n9.2", PIN).expect("comment") })
    );
}

#[test]
fn release_check_skips_when_the_issue_already_notes_the_branch() {
    let mut gh = fake(
        &["n9.2", "n9.2.1"],
        &[("n9.2", "ahead"), ("n9.2.1", "ahead")],
    );
    gh.comments = vec![release_check_comment("n9.2", PIN).expect("comment")];
    assert_eq!(
        sync_release_check(PIN, 669, &gh, "o/r").expect("check"),
        "issue #669 already notes release/9.2"
    );
    assert!(gh.posted().is_none());
}

#[test]
fn release_check_skips_a_closed_issue() {
    let mut gh = fake(&["n9.2"], &[("n9.2", "ahead")]);
    gh.issue_state = Some("closed");
    assert_eq!(
        sync_release_check(PIN, 669, &gh, "o/r").expect("check"),
        "issue #669 is closed; skipping release check"
    );
    assert_eq!(gh.calls.borrow().len(), 1);
}

const REVISION: &str = "49a3b1f259aa00bb11cc22dd33ee44ff55667788";

struct ShaGh(RefCell<Vec<Vec<String>>>);

impl Gh for ShaGh {
    fn call(&self, args: &[String], _: Option<&str>) -> Result<String> {
        self.0.borrow_mut().push(args.to_vec());
        Ok(REVISION.into())
    }
}

fn fake_repo() -> TempDir {
    let dir = TempDir::new().expect("temp");
    let sys = dir.path().join(SYS_CRATE);
    fs::create_dir_all(&sys).expect("dirs");
    fs::create_dir_all(dir.path().join("scripts")).expect("dirs");
    fs::write(dir.path().join("scripts/setup.sh"), "setup\n").expect("setup");
    for file in ["ffmpeg-revision", "ABB-PROVENANCE.md"] {
        fs::copy(repo_root().join(SYS_CRATE).join(file), sys.join(file)).expect("copy");
    }
    dir
}

#[test]
fn pin_updates_revision_and_notice_without_touching_setup() {
    let repo = fake_repo();
    let gh = ShaGh(RefCell::default());
    assert_eq!(
        move_pin(repo.path(), "49a3b1f259", &gh).expect("pin"),
        format!("Pinned FFmpeg {REVISION}")
    );
    let sys = repo.path().join(SYS_CRATE);
    assert_eq!(read(&sys, "ffmpeg-revision"), format!("{REVISION}\n"));
    assert!(
        read(&sys, "ABB-PROVENANCE.md").contains(&format!("built from FFmpeg commit `{REVISION}`"))
    );
    assert_eq!(read(repo.path(), "scripts/setup.sh"), "setup\n");
}

#[test]
fn pin_accepts_a_release_tag() {
    let repo = fake_repo();
    let gh = ShaGh(RefCell::default());
    move_pin(repo.path(), "n9.2", &gh).expect("pin");
    assert_eq!(
        gh.0.borrow().first().cloned(),
        Some(strings(&[
            "api",
            "repos/FFmpeg/FFmpeg/commits/n9.2",
            "--jq",
            ".sha"
        ]))
    );
}

#[test]
fn pin_rejects_a_non_commit_ref_without_changing_files() {
    let repo = fake_repo();
    let gh = ShaGh(RefCell::default());
    assert_eq!(
        move_pin(repo.path(), "master", &gh)
            .expect_err("rejected")
            .to_string(),
        "ffmpeg pin needs an FFmpeg commit hash or release tag (nX.Y or nX.Y.Z), got 'master'."
    );
    assert_eq!(
        read(&repo.path().join(SYS_CRATE), "ffmpeg-revision"),
        read(&repo_root().join(SYS_CRATE), "ffmpeg-revision")
    );
}

#[test]
fn the_shipped_notice_names_the_pinned_commit() {
    let sys = repo_root().join(SYS_CRATE);
    let pinned = read(&sys, "ffmpeg-revision");
    assert!(read(&sys, "ABB-PROVENANCE.md")
        .contains(&format!("built from FFmpeg commit `{}`", pinned.trim())));
}

#[test]
fn pin_refuses_a_notice_that_does_not_name_the_pinned_commit() {
    let pinned = "a".repeat(40);
    assert!(
        with_notice_commit("built from FFmpeg master", &pinned, REVISION)
            .expect_err("refused")
            .to_string()
            .contains(&format!("does not name the pinned commit {pinned}"))
    );
}
