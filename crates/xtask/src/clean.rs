use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{self, Command},
};

use clap::{arg, ArgMatches, Command as Cli};

use crate::{output, Result};

#[cfg(test)]
#[path = "clean_tests.rs"]
mod tests;

const FFMPEG_DIRS: &[&str] = &[
    "abb-ffmpeg-cache",
    "abb-ffmpeg-source",
    "abb-ffmpeg-upstream",
];
const DEBUG_BUDGET_KB: u64 = 14 * 1024 * 1024;
const WORKSPACE_PACKAGES: &[&str] = &["abb-media-pipeline", "abb-engine", "abb-app"];
const KEPT_RUNS: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    pub pid: u32,
    pub path: String,
}

pub struct Auto<'a> {
    pub budget_kb: u64,
    pub open: &'a dyn Fn() -> Result<Vec<Open>>,
    pub clean_workspace: &'a dyn Fn(&Path) -> Result<()>,
}

pub fn cli() -> Cli {
    Cli::new("clean")
        .about("Remove build output and machine-written logs; keep the FFmpeg cache and verification receipts")
        .arg(arg!(--all "Also remove the FFmpeg cache (bash scripts/setup.sh restores it)").conflicts_with("auto"))
        .arg(arg!(--auto "When target/debug is over 14 GB and no other process uses it, remove the frequently rebuilt workspace crates (all of target/debug if still over); keep the newest verification runs"))
}

pub fn run(root: &Path, matches: &ArgMatches) -> Result<()> {
    if matches.get_flag("auto") {
        return run_auto(root);
    }
    let all = matches.get_flag("all");
    clean(root, all, &system_open)?;
    println!(
        "{}",
        if all {
            "Cleaned. Run bash scripts/setup.sh to restore."
        } else {
            "Cleaned."
        }
    );
    Ok(())
}

pub fn run_auto(root: &Path) -> Result<()> {
    let auto = Auto {
        budget_kb: DEBUG_BUDGET_KB,
        open: &system_open,
        clean_workspace: &cargo_clean_workspace,
    };
    match auto_clean(root, &auto) {
        Ok(notes) => notes.iter().for_each(|note| println!("clean: {note}")),
        Err(error) => eprintln!("clean: skipped the automatic cleanup: {error}"),
    }
    Ok(())
}

fn remove(path: &Path) -> Result<()> {
    let removed = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match removed {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(format!("cannot remove {}: {error}", path.display()).into())
        }
        Ok(()) | Err(_) => Ok(()),
    }
}

fn entries(dir: &Path) -> Vec<fs::DirEntry> {
    let mut found: Vec<fs::DirEntry> = fs::read_dir(dir)
        .map(|read| read.filter_map(std::result::Result::ok).collect())
        .unwrap_or_default();
    found.sort_by_key(fs::DirEntry::file_name);
    found
}

fn run_dirs(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    entries(dir)
        .into_iter()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .map(|entry| entry.path())
        .collect()
}

fn runs_oldest_first(root: &Path) -> [Vec<PathBuf>; 2] {
    [
        run_dirs(&root.join(".logs/verification"), "run-"),
        run_dirs(&root.join(".logs/verify"), ""),
    ]
}

fn parse_lsof(text: &str) -> Vec<Open> {
    let mut pid = 0;
    text.lines()
        .filter_map(|line| {
            if let Some(value) = line.strip_prefix('p') {
                pid = value.parse().unwrap_or(0);
                return None;
            }
            let path = line.strip_prefix("n/")?;
            Some(Open {
                pid,
                path: format!("/{path}"),
            })
        })
        .collect()
}

fn linux_open(proc_root: &Path) -> Result<Vec<Open>> {
    let mut open = Vec::new();
    for entry in fs::read_dir(proc_root)?.filter_map(std::result::Result::ok) {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let dir = entry.path();
        let mut links = vec![dir.join("exe"), dir.join("cwd")];
        links.extend(entries(&dir.join("fd")).into_iter().map(|fd| fd.path()));
        open.extend(links.iter().filter_map(|link| {
            let target = fs::read_link(link).ok()?;
            Some(Open {
                pid,
                path: target.to_string_lossy().into_owned(),
            })
        }));
    }
    Ok(open)
}

fn system_open() -> Result<Vec<Open>> {
    if Path::new("/proc/self/exe").exists() {
        return linux_open(Path::new("/proc"));
    }
    let listed = output(Command::new("lsof").args(["-w", "-n", "-P", "-Fpn"]));
    match listed {
        Ok(text) => Ok(parse_lsof(&text)),
        Err(error) => Err(format!("lsof could not list running processes: {error}").into()),
    }
}

fn busy_path(dir: &Path, open: &dyn Fn() -> Result<Vec<Open>>) -> Result<Option<String>> {
    if !dir.exists() {
        return Ok(None);
    }
    let prefix = format!("{}/", fs::canonicalize(dir)?.display());
    let me = process::id();
    Ok(open()?
        .into_iter()
        .find(|held| held.pid != me && held.path.starts_with(&prefix))
        .map(|held| held.path))
}

fn remove_logs(root: &Path) -> Result<()> {
    let logs = root.join(".logs");
    for entry in entries(&logs) {
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            remove(&entry.path())?;
        }
    }
    remove(&logs.join("runs"))?;
    for run in runs_oldest_first(root).iter().flatten() {
        remove(run)?;
    }
    Ok(())
}

pub fn clean(root: &Path, all: bool, open: &dyn Fn() -> Result<Vec<Open>>) -> Result<()> {
    let target = root.join("target");
    if let Some(busy) = busy_path(&target, open)? {
        return Err(
            format!("A running process uses {busy} in this checkout. Nothing removed.").into(),
        );
    }
    for entry in entries(&target) {
        if !FFMPEG_DIRS.iter().any(|kept| entry.file_name() == **kept) {
            remove(&entry.path())?;
        }
    }
    remove_logs(root)?;
    if all {
        remove(&target)?;
    }
    Ok(())
}

fn size_kb(dir: &Path) -> Result<u64> {
    let listed = output(Command::new("du").arg("-sk").arg(dir))?;
    listed
        .split_whitespace()
        .next()
        .and_then(|size| size.parse().ok())
        .ok_or_else(|| format!("du could not size {}", dir.display()).into())
}

fn cargo_clean_workspace(root: &Path) -> Result<()> {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root)
        .args(["clean", "--locked", "--profile", "dev"]);
    for package in WORKSPACE_PACKAGES {
        cmd.args(["-p", package]);
    }
    output(&mut cmd).map(|_| ())
}

fn gigabytes(kb: u64) -> u64 {
    (kb + 512 * 1024) / (1024 * 1024)
}

pub fn auto_clean(root: &Path, auto: &Auto<'_>) -> Result<Vec<String>> {
    let mut notes = Vec::new();
    let old: Vec<PathBuf> = runs_oldest_first(root)
        .into_iter()
        .flat_map(|runs| {
            let extra = runs.len().saturating_sub(KEPT_RUNS);
            runs.into_iter().take(extra)
        })
        .collect();
    for run in &old {
        remove(run)?;
    }
    if !old.is_empty() {
        notes.push(format!("Removed {} old verification runs.", old.len()));
    }
    let debug = root.join("target/debug");
    if !debug.exists() {
        return Ok(notes);
    }
    let size = size_kb(&debug)?;
    if size <= auto.budget_kb {
        return Ok(notes);
    }
    let stays = format!("target/debug is {} GB, but it stays", gigabytes(size));
    match busy_path(&debug, auto.open) {
        Err(error) => {
            notes.push(format!(
                "{stays}: could not check for running processes ({error})."
            ));
            return Ok(notes);
        }
        Ok(Some(busy)) => {
            notes.push(format!("{stays}: a running process uses {busy}."));
            return Ok(notes);
        }
        Ok(None) => {}
    }
    if let Err(error) = (auto.clean_workspace)(root) {
        notes.push(format!("{stays}: {error}."));
        return Ok(notes);
    }
    let after = if debug.exists() { size_kb(&debug)? } else { 0 };
    notes.push(format!(
        "Removed ABB's frequently rebuilt crates from target/debug ({} GB to {} GB).",
        gigabytes(size),
        gigabytes(after)
    ));
    if after > auto.budget_kb {
        remove(&debug)?;
        notes.push(format!(
            "Removed target/debug, still over {} GB. The next build recompiles all Rust.",
            gigabytes(auto.budget_kb)
        ));
    }
    Ok(notes)
}
