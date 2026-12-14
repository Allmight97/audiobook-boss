mod records;
mod rules;
mod structure;

#[cfg(test)]
#[path = "mistakes_tests.rs"]
mod tests;

use std::path::Path;

use super::{comment_findings, git, report, Finding, Scope};
use crate::Result;

fn skips(rule: &rules::Rule, file: &str, line: &str) -> bool {
    let commented = rule
        .comment
        .is_some_and(|marker| line.trim_start().starts_with(marker));
    commented || rule.recorded.is_some_and(|recorded| recorded(file, line))
}

pub fn check_file(file: &str, text: &str) -> Vec<Finding> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut findings = structure::test_module_findings(file, &lines);
    findings.extend(structure::ffmpeg_pointer_findings(file, &lines));
    findings.extend(structure::processing_reexport_findings(file, text));
    findings.extend(structure::cargo_pin_findings(file, text));
    findings.extend(structure::raw_color_findings(file, text));
    let active: Vec<&rules::Rule> = rules::RULES
        .iter()
        .filter(|rule| (rule.applies)(file))
        .collect();
    if active.is_empty() {
        return findings;
    }
    let mut inside_capture = false;
    for (index, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with(')') {
            inside_capture = false;
        }
        for rule in active.iter().filter(|rule| !skips(rule, file, line)) {
            if let Some(found) = (rule.find)(line, inside_capture) {
                findings.push(Finding::new(
                    file,
                    index + 1,
                    format!("`{found}` {}", rule.message),
                ));
            }
        }
        if line.trim_end().ends_with("$(") {
            inside_capture = true;
        }
    }
    findings
}

fn scanned(file: &str) -> bool {
    rules::owned_rust(file)
        || Path::new(file)
            .file_name()
            .is_some_and(|name| name == "Cargo.toml")
        || rules::RULES.iter().any(|rule| (rule.applies)(file))
}

fn version_check(root: &Path) -> Result<()> {
    let matches = crate::release::cli().try_get_matches_from(["release", "version-check"])?;
    crate::release::run(root, &matches)
}

fn version_findings(root: &Path) -> Vec<Finding> {
    match version_check(root) {
        Ok(()) => Vec::new(),
        Err(error) => vec![Finding::new("CHANGELOG.md", 1, format!(
            "version check failed: {error}. Fix: set every version file to the same x.y.z with `cargo xtask release bump <x.y.z>`, fetch the tags, and give an unreleased version a non-empty '## [x.y.z]' CHANGELOG.md section."
        ))],
    }
}

pub fn findings(root: &Path, scope: &Scope) -> Result<Vec<Finding>> {
    let tree = match scope {
        Scope::Staged => git::Tree::Index,
        Scope::Against(_) => git::Tree::Worktree,
    };
    let files: Vec<String> = git::tracked(root)?
        .into_iter()
        .filter(|file| scanned(file))
        .collect();
    let texts = git::contents(root, tree, &files)?;
    let mut findings: Vec<Finding> = files
        .iter()
        .filter_map(|file| texts.get(file).map(|text| check_file(file, text)))
        .flatten()
        .collect();
    findings.extend(comment_findings(root, tree)?);
    findings.extend(records::stale_findings(root)?);
    findings.extend(records::sample_findings(root, scope)?);
    findings.extend(version_findings(root));
    Ok(findings)
}

pub fn run(root: &Path, scope: &Scope) -> Result<()> {
    report("mistakes", &findings(root, scope)?)
}
