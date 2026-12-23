use std::{fs, path::Path};

use regex::Regex;
use serde::Deserialize;

use super::{Gh, SYS_CRATE};
use crate::Result;

type Version = (u64, u64, u64);

pub(super) const LAST_REJECTED_RELEASE: Version = (9, 1, 0);

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

pub(super) fn releases_after(refs: &str, last: Version) -> Result<Vec<String>> {
    let pattern = Regex::new(r"^refs/tags/(n(\d+)\.(\d+)(?:\.(\d+))?)$")?;
    let mut tags = Vec::new();
    for line in refs.lines() {
        let Some(caps) = pattern.captures(line) else {
            continue;
        };
        let number =
            |i: usize| -> Result<u64> { Ok(caps.get(i).map_or(Ok(0), |m| m.as_str().parse())?) };
        let version = (number(2)?, number(3)?, number(4)?);
        if version > last {
            tags.push((version, caps[1].to_owned()));
        }
    }
    tags.sort();
    Ok(tags.into_iter().map(|(_, tag)| tag).collect())
}

fn contains_pin(tag: &str, pin: &str, gh: &impl Gh) -> Result<bool> {
    let endpoint = format!("repos/FFmpeg/FFmpeg/compare/{pin}...{tag}?per_page=1");
    let status = gh.call(&strings(&["api", &endpoint, "--jq", ".status"]), None)?;
    Ok(status == "ahead" || status == "identical")
}

fn short(sha: &str) -> &str {
    sha.get(..10).unwrap_or(sha)
}

fn release_heading(tag: &str) -> String {
    format!("FFmpeg `{tag}` is released.")
}

pub(super) fn release_check_comment(tag: &str, pin: &str, contains_pin: bool) -> String {
    let heading = release_heading(tag);
    let pin = short(pin);
    if contains_pin {
        format!("{heading} It contains ABB's pinned commit `{pin}`, so it has every fix ABB builds today.\n\nNext step: follow \"Moving to a release\" in this issue.")
    } else {
        format!("{heading} It does not contain ABB's pinned commit `{pin}`, but it may carry the same fixes under other commit IDs.\n\nNext step: check it against the table in this issue.")
    }
}

#[derive(Deserialize)]
struct Comment {
    body: String,
}

pub(super) fn sync_release_check(
    pin: &str,
    issue: u64,
    gh: &impl Gh,
    slug: &str,
) -> Result<String> {
    let issue_path = format!("repos/{slug}/issues/{issue}");
    let state = gh.call(&strings(&["api", &issue_path, "--jq", ".state"]), None)?;
    if state != "open" {
        return Ok(format!("issue #{issue} is {state}; skipping release check"));
    }
    let refs = gh.call(
        &strings(&[
            "api",
            "--paginate",
            "repos/FFmpeg/FFmpeg/git/matching-refs/tags/n",
            "--jq",
            ".[].ref",
        ]),
        None,
    )?;
    let releases = releases_after(&refs, LAST_REJECTED_RELEASE)?;
    if releases.is_empty() {
        return Ok("no new FFmpeg release".into());
    }
    let comments_path = format!("{issue_path}/comments?per_page=100");
    let comments = gh.call(
        &strings(&[
            "api",
            "--paginate",
            &comments_path,
            "--jq",
            r#".[] | {body: (.body // "")}"#,
        ]),
        None,
    )?;
    let noted = comments
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| Ok(serde_json::from_str::<Comment>(line)?.body))
        .collect::<Result<Vec<_>>>()?;
    let mut posted = Vec::new();
    for tag in releases {
        let heading = release_heading(&tag);
        if noted.iter().any(|body| body.starts_with(&heading)) {
            continue;
        }
        let comment = release_check_comment(&tag, pin, contains_pin(&tag, pin, gh)?);
        let body = serde_json::json!({ "body": comment }).to_string();
        let post_path = format!("{issue_path}/comments");
        gh.call(
            &strings(&["api", "--method", "POST", &post_path, "--input", "-"]),
            Some(&body),
        )?;
        posted.push(tag);
    }
    if posted.is_empty() {
        return Ok(format!("issue #{issue} already notes every new release"));
    }
    Ok(format!(
        "commented on issue #{issue} for {}",
        posted.join(", ")
    ))
}

pub(super) fn with_notice_commit(notice: &str, pinned: &str, commit: &str) -> Result<String> {
    if !notice.contains(pinned) {
        return Err(format!(
            "{SYS_CRATE}/ABB-PROVENANCE.md does not name the pinned commit {pinned}."
        )
        .into());
    }
    Ok(notice.replace(pinned, commit))
}

pub(super) fn move_pin(root: &Path, commitish: &str, gh: &impl Gh) -> Result<String> {
    if !Regex::new(r"^(?:[0-9a-f]{7,40}|n\d+\.\d+(?:\.\d+)?)$")?.is_match(commitish) {
        return Err(format!(
            "ffmpeg pin needs an FFmpeg commit hash or release tag (nX.Y or nX.Y.Z), got '{commitish}'."
        )
        .into());
    }
    let endpoint = format!("repos/FFmpeg/FFmpeg/commits/{commitish}");
    let commit = gh.call(&strings(&["api", &endpoint, "--jq", ".sha"]), None)?;
    if !Regex::new(r"^[0-9a-f]{40}$")?.is_match(&commit) {
        return Err(format!("Expected 40-character SHA for '{commitish}', got '{commit}'.").into());
    }
    let revision = root.join(SYS_CRATE).join("ffmpeg-revision");
    let notice = root.join(SYS_CRATE).join("ABB-PROVENANCE.md");
    let named = with_notice_commit(
        &fs::read_to_string(&notice)?,
        fs::read_to_string(&revision)?.trim(),
        &commit,
    )?;
    fs::write(&revision, format!("{commit}\n"))?;
    fs::write(&notice, named)?;
    Ok(format!("Pinned FFmpeg {commit}"))
}
