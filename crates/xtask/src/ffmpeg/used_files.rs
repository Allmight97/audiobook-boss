use std::{
    collections::{BTreeSet, HashSet},
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use regex::Regex;
use walkdir::WalkDir;

use super::{pinned, SYS_CRATE};
use crate::{git, output, Result};

const USED_FILES: &str = "vendor/ffmpeg-sys-next-9.0.1/ffmpeg-used-files.txt";

pub(super) fn dependency_paths(text: &str) -> Vec<String> {
    text.replace("\\\r\n", " ")
        .replace("\\\n", " ")
        .split_whitespace()
        .filter(|word| !word.ends_with(':') && !word.starts_with('/'))
        .map(|word| word.strip_prefix("./").unwrap_or(word).to_owned())
        .collect()
}

pub(super) fn parse_used_files(text: &str) -> Vec<String> {
    text.split('\n')
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn render_used_files<'a>(files: impl IntoIterator<Item = &'a str>) -> String {
    let sorted: BTreeSet<&str> = files.into_iter().collect();
    let mut text = sorted.into_iter().collect::<Vec<_>>().join("\n");
    text.push('\n');
    text
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct UsedFilesCheck {
    pub unlisted: Vec<String>,
    pub gone: Vec<String>,
}

pub(super) fn compare_used_files(
    listed: &[String],
    used: &BTreeSet<String>,
    tracked: &HashSet<String>,
) -> UsedFilesCheck {
    let names: HashSet<&String> = listed.iter().collect();
    UsedFilesCheck {
        unlisted: used
            .iter()
            .filter(|f| !names.contains(f))
            .cloned()
            .collect(),
        gone: listed
            .iter()
            .filter(|f| !tracked.contains(*f))
            .cloned()
            .collect(),
    }
}

pub(super) fn table_components(markdown: &str) -> Result<BTreeSet<String>> {
    let name = Regex::new(r"`([a-z0-9_]+)`")?;
    let mut found = BTreeSet::new();
    for line in markdown.lines() {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let kind = match cells.get(1).copied() {
            Some("Demuxers") => "demuxer",
            Some("Muxers") => "muxer",
            Some("Decoders") => "decoder",
            Some("Encoders") => "encoder",
            Some("Parsers") => "parser",
            Some("Bitstream filters") => "bsf",
            Some("Protocols") => "protocol",
            _ => continue,
        };
        let listed = cells.get(2).copied().unwrap_or_default();
        found.extend(
            name.captures_iter(listed)
                .map(|caps| format!("{kind} {}", &caps[1])),
        );
    }
    Ok(found)
}

pub(super) fn build_rs_components(text: &str) -> Result<BTreeSet<String>> {
    let group = Regex::new(r#"\(\s*"([a-z]+)",\s*&\[([^\]]*)\]"#)?;
    let name = Regex::new(r#""([a-z0-9_]+)""#)?;
    Ok(group
        .captures_iter(text)
        .flat_map(|caps| {
            let kind = caps[1].to_owned();
            name.captures_iter(caps.get(2).map_or("", |m| m.as_str()))
                .map(|n| format!("{kind} {}", &n[1]))
                .collect::<Vec<_>>()
        })
        .collect())
}

pub(super) fn check_components(build_rs: &str, provenance: &str) -> Result<()> {
    let selected = Regex::new(r"(?s)const CONFIGURE_SELECTED.*?\n\];")?
        .find(build_rs)
        .map_or("", |m| m.as_str());
    let selected = build_rs_components(selected)?;
    let listed: BTreeSet<String> = build_rs_components(build_rs)?
        .difference(&selected)
        .cloned()
        .collect();
    let table = table_components(provenance)?;
    if listed.is_empty() {
        return Err(format!("{SYS_CRATE}/build.rs lists no FFmpeg components").into());
    }
    if listed == table {
        return Ok(());
    }
    let only_build: Vec<_> = listed.difference(&table).cloned().collect();
    let only_table: Vec<_> = table.difference(&listed).cloned().collect();
    Err(format!(
        "{SYS_CRATE}/build.rs and ABB-PROVENANCE.md list different components. build.rs only: [{}]; provenance only: [{}]",
        only_build.join(", "),
        only_table.join(", ")
    )
    .into())
}

fn blob_hash(file: &Path) -> Result<String> {
    output(
        Command::new("git")
            .args(["hash-object", "--no-filters"])
            .arg(file),
    )
}

fn target_directory(root: &Path) -> PathBuf {
    root.join(env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into()))
}

fn profiles(target: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(target)? {
        let dir = entry?.path();
        if !dir.is_dir() {
            continue;
        }
        if dir.join("build").exists() {
            found.push(dir);
            continue;
        }
        for child in fs::read_dir(&dir)? {
            let child = child?.path();
            if child.is_dir() && child.join("build").exists() {
                found.push(child);
            }
        }
    }
    Ok(found)
}

fn tree_for_unit(target: &Path, unit: &Path, script: &str, pin: &str) -> Result<Option<PathBuf>> {
    let identity = unit.join("out/abb-build-identity.txt");
    if !identity.exists() || fs::read_to_string(&identity)?.lines().next() != Some(script) {
        return Ok(None);
    }
    let tree = target.join("abb-ffmpeg-cache").join(blob_hash(&identity)?);
    let stamp = tree.join("dist/abb-source-commit");
    let matches = stamp.exists() && fs::read_to_string(&stamp)?.starts_with(&format!("{pin}:"));
    Ok(matches.then_some(tree))
}

fn current_trees(root: &Path, pin: &str) -> Result<BTreeSet<PathBuf>> {
    let target = target_directory(root);
    let script = format!(
        "build-script={}",
        blob_hash(&root.join(SYS_CRATE).join("build.rs"))?
    );
    let mut trees = BTreeSet::new();
    for profile in profiles(&target)? {
        let build_root = profile.join("build/ffmpeg-sys-next");
        if !build_root.exists() {
            continue;
        }
        for unit in fs::read_dir(&build_root)? {
            if let Some(tree) = tree_for_unit(&target, &unit?.path(), &script, pin)? {
                trees.insert(tree);
            }
        }
    }
    Ok(trees)
}

fn source_dir_name(sys: &Path) -> Result<String> {
    let manifest: toml::Table = fs::read_to_string(sys.join("Cargo.toml"))?.parse()?;
    let version = manifest["package"]["version"]
        .as_str()
        .ok_or("ffmpeg-sys-next Cargo.toml has no package version")?;
    let mut parts = version.split('.');
    match (parts.next(), parts.next()) {
        (Some(major), Some(minor)) => Ok(format!("ffmpeg-{major}.{minor}")),
        _ => Err(format!("ffmpeg-sys-next version {version} lacks major.minor").into()),
    }
}

fn compiled_files(source: &Path) -> Result<(BTreeSet<String>, HashSet<String>)> {
    let tracked: HashSet<String> = git(source, &["ls-files"])?
        .lines()
        .map(str::to_owned)
        .collect();
    let mut used = BTreeSet::new();
    for entry in WalkDir::new(source) {
        let entry = entry?;
        if entry.path().extension().is_some_and(|ext| ext == "d") {
            let text = fs::read_to_string(entry.path())?;
            used.extend(
                dependency_paths(&text)
                    .into_iter()
                    .filter(|file| tracked.contains(file)),
            );
        }
    }
    Ok((used, tracked))
}

pub(super) fn run(root: &Path, write: bool) -> Result<String> {
    let sys = root.join(SYS_CRATE);
    check_components(
        &fs::read_to_string(sys.join("build.rs"))?,
        &fs::read_to_string(sys.join("ABB-PROVENANCE.md"))?,
    )?;
    let trees = current_trees(root, &pinned(root)?)?;
    if trees.is_empty() {
        return Err("No FFmpeg build of the current build.rs at the pin in this target directory. Build the engine first (cargo xtask verify engine).".into());
    }
    let file = root.join(USED_FILES);
    let listed = parse_used_files(&fs::read_to_string(&file)?);
    let mut used = BTreeSet::new();
    let mut tracked = HashSet::new();
    let source = source_dir_name(&sys)?;
    for tree in &trees {
        let (compiled, names) = compiled_files(&tree.join(&source))?;
        used.extend(compiled);
        tracked = names;
    }
    let check = compare_used_files(&listed, &used, &tracked);
    if write {
        let kept = listed.iter().filter(|name| tracked.contains(*name));
        fs::write(
            &file,
            render_used_files(kept.chain(used.iter()).map(String::as_str)),
        )?;
        return Ok(format!(
            "{USED_FILES}: added {}, removed {}.",
            check.unlisted.len(),
            check.gone.len()
        ));
    }
    if check.unlisted.is_empty() && check.gone.is_empty() {
        return Ok(format!(
            "{USED_FILES} covers the {} FFmpeg files this build compiles.",
            used.len()
        ));
    }
    let mut lines = vec![format!(
        "{USED_FILES} is out of date. Run cargo xtask ffmpeg used-files write on each platform that differs."
    )];
    lines.extend(
        check
            .unlisted
            .iter()
            .map(|n| format!("  compiled, not listed: {n}")),
    );
    lines.extend(
        check
            .gone
            .iter()
            .map(|n| format!("  listed, not in the pinned source: {n}")),
    );
    Err(lines.join("\n").into())
}
