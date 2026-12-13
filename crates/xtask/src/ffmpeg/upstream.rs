use std::{collections::HashSet, fs, path::Path, process::Command};

use super::{pinned, used_files::parse_used_files, SYS_CRATE};
use crate::{output, Result};

const UPSTREAM_URL: &str = "https://github.com/FFmpeg/FFmpeg.git";
const CACHE_DIRECTORY: &str = "target/abb-ffmpeg-upstream";
const RENAME_ROOTS: [&str; 5] = [
    "compat",
    "libavcodec",
    "libavformat",
    "libavutil",
    "libswresample",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Commit {
    pub hash: String,
    pub date: String,
    pub subject: String,
}

pub(super) struct Report {
    pub pin: String,
    pub head: String,
    pub commits: Vec<Commit>,
}

pub(super) fn watched_paths(used: &[String], renames: &str) -> Vec<String> {
    let listed: HashSet<&str> = used.iter().map(String::as_str).collect();
    let moved = renames.lines().filter_map(|line| {
        let mut fields = line.split('\t');
        let (status, from, to) = (fields.next()?, fields.next()?, fields.next()?);
        (status.starts_with('R') && !to.is_empty() && listed.contains(from)).then_some(to)
    });
    let mut seen = HashSet::new();
    used.iter()
        .map(String::as_str)
        .chain(moved)
        .filter(|file| seen.insert(*file))
        .map(|file| format!(":(literal){file}"))
        .collect()
}

pub(super) fn parse_commits(log: &str) -> Vec<Commit> {
    log.lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut fields = line.splitn(3, '\t');
            Commit {
                hash: fields.next().unwrap_or_default().to_owned(),
                date: fields.next().unwrap_or_default().to_owned(),
                subject: fields.next().unwrap_or_default().to_owned(),
            }
        })
        .collect()
}

fn short(sha: &str) -> &str {
    sha.get(..10).unwrap_or(sha)
}

pub(super) fn render_report(report: &Report) -> String {
    let mut lines = vec![
        "# FFmpeg upstream watch".to_owned(),
        String::new(),
        format!(
            "Pinned: `{}`. Master head: `{}`.",
            short(&report.pin),
            short(&report.head)
        ),
        String::new(),
    ];
    if report.commits.is_empty() {
        lines.push("no relevant upstream changes".to_owned());
    } else {
        lines.push(format!(
            "{} commit(s) after the pin touch sources ABB's build can compile:",
            report.commits.len()
        ));
        lines.push(String::new());
        lines.push("| Commit | Date | Subject |".to_owned());
        lines.push("| --- | --- | --- |".to_owned());
        lines.extend(report.commits.iter().map(|commit| {
            format!(
                "| `{}` | {} | {} |",
                short(&commit.hash),
                commit.date,
                commit.subject.replace('|', "\\|")
            )
        }));
    }
    lines.join("\n")
}

fn git(cache: &Path, args: &[&str]) -> Result<String> {
    output(Command::new("git").current_dir(cache).args(args))
}

fn ensure_clone(cache: &Path) -> Result<()> {
    if cache.join("HEAD").exists() {
        git(
            cache,
            &["fetch", "--quiet", "origin", "master:refs/heads/master"],
        )?;
        return Ok(());
    }
    output(
        Command::new("git")
            .args([
                "clone",
                "--quiet",
                "--bare",
                "--filter=blob:none",
                "--single-branch",
                "--branch=master",
                UPSTREAM_URL,
            ])
            .arg(cache),
    )?;
    Ok(())
}

pub(super) fn build_report(root: &Path) -> Result<Report> {
    let pin = pinned(root)?;
    let used = parse_used_files(&fs::read_to_string(
        root.join(SYS_CRATE).join("ffmpeg-used-files.txt"),
    )?);
    let cache = root.join(CACHE_DIRECTORY).join("FFmpeg.git");
    ensure_clone(&cache)?;
    let mut diff = vec![
        "diff",
        "--find-renames",
        "--name-status",
        "--diff-filter=R",
        &pin,
        "master",
        "--",
    ];
    diff.extend(RENAME_ROOTS);
    let renames = git(&cache, &diff)?;
    let head = git(&cache, &["rev-parse", "master"])?;
    let range = format!("{pin}..master");
    let watched = watched_paths(&used, &renames);
    let mut log = vec!["log", "--format=%H%x09%cs%x09%s", &range, "--"];
    log.extend(watched.iter().map(String::as_str));
    let commits = parse_commits(&git(&cache, &log)?);
    Ok(Report { pin, head, commits })
}
