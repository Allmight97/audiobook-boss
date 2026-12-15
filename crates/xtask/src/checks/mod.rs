mod comments;
mod file_size;
mod git;
mod guidance;
mod mistakes;
mod tiers;
mod tools;
mod workflows;

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "setup_tests.rs"]
mod setup_tests;

use std::path::Path;

use clap::{arg, ArgMatches, Command};
use regex::Regex;

use crate::Result;

pub use git::default_base;
pub use tools::apply_setup_env;

pub(crate) fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("static pattern compiles")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub file: String,
    pub line: usize,
    pub message: String,
}

impl Finding {
    pub fn new(file: &str, line: usize, message: impl Into<String>) -> Self {
        Self {
            file: file.to_owned(),
            line,
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Against(String),
    Staged,
}

pub fn report(check: &str, findings: &[Finding]) -> Result<()> {
    for finding in findings {
        eprintln!("{}:{}: {}", finding.file, finding.line, finding.message);
    }
    if findings.is_empty() {
        println!("[check {check}] OK");
        return Ok(());
    }
    Err(format!("check {check}: {} finding(s)", findings.len()).into())
}

fn against() -> clap::Arg {
    arg!(--against <BASE> "Compare with the merge-base of BASE and HEAD (default: ABB_FILE_SIZE_BASE, origin/main, or HEAD)")
}

fn staged() -> clap::Arg {
    arg!(--staged "Check the staged index").conflicts_with("against")
}

pub fn cli() -> Command {
    Command::new("check")
        .about("Run repository policy and structural checks")
        .arg(arg!(--staged "Run the pre-commit checks (file-size, mistakes with comments, guidance) on the staged index"))
        .args_conflicts_with_subcommands(true)
        .subcommand(Command::new("tiers").about("Check crate dependency tiers"))
        .subcommand(
            Command::new("file-size")
                .about("Ratchet source files to 8,000 tokens (bytes / 4)")
                .arg(against())
                .arg(staged()),
        )
        .subcommand(
            Command::new("comments")
                .about("Reject comments outside the allowlist")
                .arg(arg!(--staged "Check the staged index")),
        )
        .subcommand(
            Command::new("mistakes")
                .about("Check known mistakes, comments, frozen samples, pins, and the version")
                .arg(against())
                .arg(staged()),
        )
        .subcommand(Command::new("guidance").about("Check Markdown homes and guidance text"))
        .subcommand(Command::new("workflows").about("Run actionlint, zizmor, and the workflow contract"))
        .subcommand(
            Command::new("all")
                .about("Run tiers, file-size, mistakes, guidance, and workflows")
                .arg(against()),
        )
}

fn scope(root: &Path, matches: &ArgMatches) -> Scope {
    if matches.get_flag("staged") {
        return Scope::Staged;
    }
    Scope::Against(base(root, matches))
}

fn base(root: &Path, matches: &ArgMatches) -> String {
    matches
        .get_one::<String>("against")
        .cloned()
        .unwrap_or_else(|| default_base(root))
}

pub fn run(root: &Path, matches: &ArgMatches) -> Result<()> {
    match matches.subcommand() {
        Some(("tiers", _)) => tiers::run(root),
        Some(("file-size", m)) => file_size::run(root, &scope(root, m)),
        Some(("comments", m)) => comments_run(root, m.get_flag("staged")),
        Some(("mistakes", m)) => mistakes::run(root, &scope(root, m)),
        Some(("guidance", _)) => guidance::run(root),
        Some(("workflows", _)) => workflows::run(root),
        Some(("all", m)) => all(root, &base(root, m)),
        _ if matches.get_flag("staged") => staged_checks(root),
        _ => Err("name a check (tiers, file-size, comments, mistakes, guidance, workflows, all) or pass --staged".into()),
    }
}

fn comments_run(root: &Path, staged: bool) -> Result<()> {
    let tree = if staged {
        git::Tree::Index
    } else {
        git::Tree::Worktree
    };
    report("comments", &comment_findings(root, tree)?)
}

pub fn comment_findings(root: &Path, tree: git::Tree) -> Result<Vec<Finding>> {
    let files: Vec<String> = git::tracked(root)?
        .into_iter()
        .filter(|file| comments::is_policy_file(file))
        .collect();
    let texts = git::contents(root, tree, &files)?;
    Ok(files
        .iter()
        .filter_map(|file| texts.get(file).map(|text| comments::findings(file, text)))
        .flatten()
        .collect())
}

type Step<'a> = (&'a str, Box<dyn Fn() -> Result<()> + 'a>);

fn run_steps(steps: Vec<Step<'_>>) -> Result<()> {
    let failed: Vec<String> = steps
        .into_iter()
        .filter_map(|(name, step)| {
            step().err().map(|error| {
                eprintln!("[check {name}] FAIL: {error}");
                name.to_owned()
            })
        })
        .collect();
    if failed.is_empty() {
        return Ok(());
    }
    Err(format!("checks failed: {}", failed.join(", ")).into())
}

fn staged_checks(root: &Path) -> Result<()> {
    run_steps(vec![
        (
            "file-size",
            Box::new(|| file_size::run(root, &Scope::Staged)),
        ),
        ("mistakes", Box::new(|| mistakes::run(root, &Scope::Staged))),
        ("guidance", Box::new(|| guidance::run(root))),
    ])
}

pub fn all(root: &Path, base: &str) -> Result<()> {
    let scope = Scope::Against(base.to_owned());
    run_steps(vec![
        ("tiers", Box::new(|| tiers::run(root))),
        ("file-size", Box::new(|| file_size::run(root, &scope))),
        ("mistakes", Box::new(|| mistakes::run(root, &scope))),
        ("guidance", Box::new(|| guidance::run(root))),
        ("workflows", Box::new(|| workflows::run(root))),
    ])
}
