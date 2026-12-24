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
        move_pin, release_check_comment, releases_after, sync_release_check, LAST_REJECTED_RELEASE,
    },
    upstream::watched_paths,
    used_files::{check_components, compare_used_files, dependency_paths, UsedFilesCheck},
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
fn a_build_rs_component_missing_from_the_provenance_table_is_named() {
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

fn refs(tags: &[&str]) -> String {
    tags.iter()
        .map(|tag| format!("refs/tags/{tag}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn releases_after_nine_one_sort_oldest_first_without_dev_tags() {
    let text = refs(&[
        "n8.1.3", "n9.0.4", "n9.1", "n9.1-dev", "n9.1.1", "n9.2-dev", "n10.0", "n9.2.10", "n9.2",
    ]);
    assert_eq!(
        releases_after(&text, LAST_REJECTED_RELEASE).expect("tags"),
        strings(&["n9.1.1", "n9.2", "n9.2.10", "n10.0"])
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
    fn posted(&self) -> Vec<String> {
        self.calls
            .borrow()
            .iter()
            .filter(|(args, _)| args.iter().any(|a| a == "POST"))
            .map(|(args, input)| {
                assert_eq!(
                    args[..],
                    strings(&[
                        "api",
                        "--method",
                        "POST",
                        "repos/o/r/issues/669/comments",
                        "--input",
                        "-"
                    ])
                );
                let body: serde_json::Value =
                    serde_json::from_str(input.as_deref().expect("input")).expect("json body");
                body["body"].as_str().expect("comment text").to_owned()
            })
            .collect()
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
fn release_check_reports_each_new_release_and_whether_it_contains_the_pin() {
    let gh = fake(
        &["n9.1", "n9.1.1", "n9.2"],
        &[("n9.1.1", "diverged"), ("n9.2", "ahead")],
    );
    assert_eq!(
        sync_release_check(PIN, 669, &gh, "o/r").expect("check"),
        "commented on issue #669 for n9.1.1, n9.2"
    );
    assert_eq!(
        gh.posted(),
        [
            release_check_comment("n9.1.1", PIN, false),
            release_check_comment("n9.2", PIN, true),
        ]
    );
}

#[test]
fn release_check_reports_a_release_once() {
    let mut gh = fake(&["n9.2", "n9.2.1"], &[("n9.2.1", "identical")]);
    gh.comments = vec![release_check_comment("n9.2", PIN, false)];
    assert_eq!(
        sync_release_check(PIN, 669, &gh, "o/r").expect("check"),
        "commented on issue #669 for n9.2.1"
    );
    assert_eq!(gh.posted(), [release_check_comment("n9.2.1", PIN, true)]);

    gh.calls.borrow_mut().clear();
    gh.comments.push(release_check_comment("n9.2.1", PIN, true));
    assert_eq!(
        sync_release_check(PIN, 669, &gh, "o/r").expect("check"),
        "issue #669 already notes every new release"
    );
    assert!(gh.posted().is_empty());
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

struct ShaGh(&'static str);

impl Gh for ShaGh {
    fn call(&self, args: &[String], _: Option<&str>) -> Result<String> {
        assert!(args[1].ends_with(&format!("/commits/{}", self.0)));
        Ok(REVISION.into())
    }
}

fn fake_repo() -> TempDir {
    let dir = TempDir::new().expect("temp");
    let sys = dir.path().join(SYS_CRATE);
    fs::create_dir_all(&sys).expect("dirs");
    for file in ["ffmpeg-revision", "ABB-PROVENANCE.md"] {
        fs::copy(repo_root().join(SYS_CRATE).join(file), sys.join(file)).expect("copy");
    }
    dir
}

#[test]
fn pin_updates_revision_and_notice_from_a_commit_or_a_release_tag() {
    for reference in ["49a3b1f259", "n9.2"] {
        let repo = fake_repo();
        assert_eq!(
            move_pin(repo.path(), reference, &ShaGh(reference)).expect("pin"),
            format!("Pinned FFmpeg {REVISION}")
        );
        let sys = repo.path().join(SYS_CRATE);
        assert_eq!(read(&sys, "ffmpeg-revision"), format!("{REVISION}\n"));
        assert!(read(&sys, "ABB-PROVENANCE.md")
            .contains(&format!("built from FFmpeg commit `{REVISION}`")));
    }
}

#[test]
fn pin_rejects_a_non_commit_ref_without_changing_files() {
    let repo = fake_repo();
    let error = move_pin(repo.path(), "master", &ShaGh("master")).expect_err("rejected");
    assert!(error.to_string().contains("'master'"), "{error}");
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
