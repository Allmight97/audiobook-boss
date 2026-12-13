use std::{fs, path::Path};

use regex::Regex;
use serde::Deserialize;

use super::{Gh, SYS_CRATE};
use crate::Result;

const MIN_RELEASE_MAJOR: u64 = 9;

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

pub(super) fn parse_release_tags(refs: &str, min_major: u64) -> Result<Vec<String>> {
    let pattern = Regex::new(r"^refs/tags/(n(\d+)\.(\d+)(?:\.(\d+))?)$")?;
    let mut tags = Vec::new();
    for line in refs.lines() {
        let Some(caps) = pattern.captures(line) else {
            continue;
        };
        let number =
            |i: usize| -> Result<u64> { Ok(caps.get(i).map_or(Ok(0), |m| m.as_str().parse())?) };
        let version = (number(2)?, number(3)?, number(4)?);
        if version.0 >= min_major {
            tags.push((version, caps[1].to_owned()));
        }
    }
    tags.sort_by_key(|tag| std::cmp::Reverse(tag.0));
    Ok(tags.into_iter().map(|(_, tag)| tag).collect())
}

pub(super) fn release_branch_for_tag(tag: &str) -> Result<String> {
    let caps = Regex::new(r"^n(\d+)\.(\d+)(?:\.\d+)?$")?
        .captures(tag)
        .ok_or_else(|| format!("Not an FFmpeg release tag: '{tag}'."))?;
    Ok(format!("release/{}.{}", &caps[1], &caps[2]))
}

pub(super) fn find_containing_release(pin: &str, gh: &impl Gh) -> Result<Option<String>> {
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
    for tag in parse_release_tags(&refs, MIN_RELEASE_MAJOR)? {
        let endpoint = format!("repos/FFmpeg/FFmpeg/compare/{pin}...{tag}?per_page=1");
        let status = gh.call(&strings(&["api", &endpoint, "--jq", ".status"]), None)?;
        if status == "ahead" || status == "identical" {
            return Ok(Some(tag));
        }
    }
    Ok(None)
}

fn short(sha: &str) -> &str {
    sha.get(..10).unwrap_or(sha)
}

pub(super) fn release_check_comment(tag: &str, pin: &str) -> Result<String> {
    let branch = release_branch_for_tag(tag)?;
    Ok(format!(
        "FFmpeg `{tag}` contains the pinned commit `{}`, so `{branch}` is eligible to replace the `master` pin.\n\nNext step: follow `Moving the pin` in `{SYS_CRATE}/ABB-PROVENANCE.md` (export parity input first, then `cargo xtask ffmpeg pin {tag}`), update or remove `.github/workflows/ffmpeg-upstream.yml`, and close this issue once landed.",
        short(pin)
    ))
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
    let Some(tag) = find_containing_release(pin, gh)? else {
        return Ok(format!("no FFmpeg release tag contains pin {}", short(pin)));
    };
    let branch = release_branch_for_tag(&tag)?;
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
    let marker = format!("`{branch}`");
    for line in comments.lines().filter(|line| !line.is_empty()) {
        if serde_json::from_str::<Comment>(line)?
            .body
            .contains(&marker)
        {
            return Ok(format!("issue #{issue} already notes {branch}"));
        }
    }
    let body = serde_json::json!({ "body": release_check_comment(&tag, pin)? }).to_string();
    let post_path = format!("{issue_path}/comments");
    gh.call(
        &strings(&["api", "--method", "POST", &post_path, "--input", "-"]),
        Some(&body),
    )?;
    Ok(format!("commented on issue #{issue} for {tag} ({branch})"))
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
