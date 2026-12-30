use std::{collections::BTreeSet, fs, path::Path, process::Command};

use regex::Regex;

use super::{git, report, Finding};
use crate::{output, Result};

const UI: &str = "gpui|gpui_.*|gpui-.*";
const FIXTURES: &str = "abb-test-fixtures";
const KEYRING: &str = "keyring|keyring-core|.*-keyring-store";
const CALL_FFMPEG: &str = "call abb_ffmpeg.";

pub struct Rule {
    pub krate: String,
    pub forbidden: String,
    pub direct_fix: Option<&'static str>,
}

fn rule(krate: &str, forbidden: &str, direct_fix: Option<&'static str>) -> Rule {
    Rule {
        krate: krate.to_owned(),
        forbidden: format!("^(?:{forbidden})$"),
        direct_fix,
    }
}

pub fn rules(cores: &[String]) -> Vec<Rule> {
    let mut rules = vec![
        rule("abb-engine", &format!("{UI}|{FIXTURES}"), None),
        rule(
            "abb-media-pipeline",
            &format!(
                "abb-engine|abb-audible-core|{UI}|{KEYRING}|reqwest|secrecy|aws-lc-rs|{FIXTURES}"
            ),
            None,
        ),
        rule("abb-app", FIXTURES, None),
        rule(
            FIXTURES,
            "abb-engine|abb-media-pipeline|abb-ffmpeg|abb-.*-core|abb-app",
            None,
        ),
        rule("abb-engine", "ffmpeg-(?:sys-)?next", Some(CALL_FFMPEG)),
        rule(
            "abb-engine",
            "abb-ffmpeg",
            Some("reach media operations through abb_media_pipeline."),
        ),
        rule(
            "abb-media-pipeline",
            "ffmpeg-(?:sys-)?next",
            Some(CALL_FFMPEG),
        ),
        rule("abb-app", "ffmpeg-(?:sys-)?next", Some(CALL_FFMPEG)),
        rule(
            "abb-app",
            "abb-media-pipeline",
            Some("reach media through abb_engine."),
        ),
        rule(
            "abb-ffmpeg",
            &format!("abb-engine|abb-media-pipeline|abb-.*-core|{FIXTURES}|abb-app|faac-sys"),
            None,
        ),
        rule(
            "xtask",
            &format!("{UI}|abb-app|abb-engine|abb-ffmpeg|abb-media-pipeline"),
            None,
        ),
    ];
    let core_forbidden = format!(
        "{UI}|{FIXTURES}|abb-ffmpeg|ffmpeg-next|ffmpeg-sys-next|{KEYRING}|abb-engine|abb-media-pipeline"
    );
    rules.extend(cores.iter().map(|core| rule(core, &core_forbidden, None)));
    rules
}

pub fn hits(tree: &str, forbidden: &str, direct: bool) -> Result<Vec<String>> {
    let pattern = Regex::new(forbidden)?;
    let names: BTreeSet<&str> = tree
        .lines()
        .skip(usize::from(direct))
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| pattern.is_match(name))
        .collect();
    Ok(names.into_iter().map(str::to_owned).collect())
}

fn cores(root: &Path) -> Result<Vec<String>> {
    let mut cores: Vec<String> = fs::read_dir(root.join("crates"))?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("abb-") && name.ends_with("-core"))
        .filter(|name| root.join("crates").join(name).join("Cargo.toml").is_file())
        .collect();
    cores.sort();
    Ok(cores)
}

fn tree(root: &Path, krate: &str, direct: bool) -> Result<String> {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root).args([
        "tree", "--locked", "-p", krate, "-e", "normal", "--target", "all", "--prefix", "none",
        "--format", "{p}",
    ]);
    if direct {
        cmd.args(["--depth", "1"]);
    }
    output(&mut cmd)
}

fn rule_findings(root: &Path, rule: &Rule) -> Result<Option<Finding>> {
    let found = hits(
        &tree(root, &rule.krate, rule.direct_fix.is_some())?,
        &rule.forbidden,
        rule.direct_fix.is_some(),
    )?;
    if found.is_empty() {
        return Ok(None);
    }
    let message = match rule.direct_fix {
        Some(fix) => format!(
            "{} must not depend directly on: {}. Fix: {fix}",
            rule.krate,
            found.join(" ")
        ),
        None => format!("{} must not depend on: {}", rule.krate, found.join(" ")),
    };
    Ok(Some(Finding::new(
        &format!("crates/{}/Cargo.toml", rule.krate),
        1,
        message,
    )))
}

fn raw_ffmpeg(root: &Path) -> Result<Vec<Finding>> {
    let out = git::raw(
        root,
        &[
            "grep",
            "-lE",
            "ffmpeg_(sys_)?next",
            "--",
            "crates/*.rs",
            ":!crates/abb-ffmpeg",
        ],
        None,
    );
    let listed = match out {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) if error.to_string().contains("(exit status: 1)") => String::new(),
        Err(error) => return Err(error),
    };
    Ok(listed
        .lines()
        .map(|file| {
            Finding::new(file, 1, "uses raw FFmpeg outside abb-ffmpeg. Fix: call abb_ffmpeg, and add the operation there if it is missing.")
        })
        .collect())
}

pub fn run(root: &Path) -> Result<()> {
    let mut findings = Vec::new();
    for rule in rules(&cores(root)?) {
        findings.extend(rule_findings(root, &rule)?);
    }
    findings.extend(raw_ffmpeg(root)?);
    report("tiers", &findings)
}
