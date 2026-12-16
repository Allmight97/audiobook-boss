use std::path::Path;

use super::{git, Scope};
use crate::Result;

pub const MAX_TOKENS: u64 = 8_000;
const MAX_BYTES: u64 = MAX_TOKENS * 4;
const SOURCE_EXTENSIONS: &[&str] = &[".rs", ".sh", ".toml", ".yml", ".yaml"];

const SPLIT_RULES: &str = "Split a file before adding to it:
  - Split by concept, never by line count: each new file owns one idea and is
    named for it. No part1/part2, utils, helpers, or misc files.
  - Move whole items (types with their impls, functions with the contract
    their callers rely on) and keep the public interface where callers
    already import it.
  - Move tests beside the code they test, grouped the way the code is.
  - Commit the split on its own, before the change that needed the room. A
    file may grow back up to its size at the merge-base with origin/main. A
    split must not change behaviour; prove it with the checks the repository
    already uses for that.";

#[derive(Debug, PartialEq, Eq)]
pub struct Over {
    pub path: String,
    pub bytes: u64,
    pub before: Option<u64>,
}

pub fn is_source(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    SOURCE_EXTENSIONS.iter().any(|ext| lower.ends_with(ext))
}

pub fn over_budget(bytes: u64, before: Option<u64>) -> bool {
    bytes > MAX_BYTES && before.is_none_or(|before| bytes > before)
}

fn tokens(bytes: u64) -> String {
    format!("~{} tokens", group((bytes + 2) / 4))
}

fn group(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn blob_bytes(root: &Path, spec: &str) -> Option<u64> {
    git::text(root, &["cat-file", "-s", spec])
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub fn describe(over: &Over) -> String {
    let (why, limit) = match over.before {
        Some(before) if before > MAX_BYTES => (
            format!("already over the budget at {}, so it may not grow; it does not have to get under the budget", tokens(before)),
            before,
        ),
        Some(before) => (format!("was {}, so it must fit the budget", tokens(before)), MAX_BYTES),
        None => ("a new file, so it must fit the budget".to_owned(), MAX_BYTES),
    };
    format!(
        "  {}: {}, {why}.\n    Cut at least {} bytes.",
        over.path,
        tokens(over.bytes),
        group(over.bytes.saturating_sub(limit))
    )
}

fn collect(
    root: &Path,
    changes: &[git::Change],
    current: &str,
    baseline: &str,
) -> Result<Vec<Over>> {
    let candidates: Vec<String> = changes
        .iter()
        .filter(|change| matches!(change.status, 'A' | 'M' | 'T' | 'R' | 'C'))
        .map(|change| change.path.clone())
        .filter(|path| is_source(path))
        .collect();
    let skipped = git::marked_generated_or_vendored(root, &candidates)?;
    let mut over = Vec::new();
    for change in changes
        .iter()
        .filter(|c| candidates.contains(&c.path) && !skipped.contains(&c.path))
    {
        let Some(bytes) = blob_bytes(root, &format!("{current}{}", change.path)) else {
            continue;
        };
        let origin = change.origin.as_deref().unwrap_or(&change.path);
        let before = blob_bytes(root, &format!("{baseline}{origin}"));
        if over_budget(bytes, before) {
            over.push(Over {
                path: change.path.clone(),
                bytes,
                before,
            });
        }
    }
    Ok(over)
}

pub fn run(root: &Path, scope: &Scope) -> Result<()> {
    let (over, compared) = match scope {
        Scope::Against(base) => {
            let baseline =
                git::merge_base(root, base).map_err(|e| format!("check file-size: {e}"))?;
            let diff = git::text(
                root,
                &["diff", "--find-renames", "--name-status", &baseline, "HEAD"],
            )?;
            let over = collect(
                root,
                &git::name_status(&diff),
                "HEAD:",
                &format!("{baseline}:"),
            )?;
            (
                over,
                format!("Compared with {baseline} (merge-base of {base} and HEAD)."),
            )
        }
        Scope::Staged => {
            let baseline = git::staged_base(root);
            let diff = git::text(
                root,
                &["diff", "--cached", "--find-renames", "--name-status"],
            )?;
            let over = collect(root, &git::name_status(&diff), ":", &format!("{baseline}:"))?;
            (
                over,
                format!("Compared with {baseline} (merge-base of origin/main and HEAD, or HEAD)."),
            )
        }
    };
    if over.is_empty() {
        println!("[check file-size] OK");
        return Ok(());
    }
    eprintln!(
        "Source files over the budget of {} (bytes / 4).\n{compared}",
        tokens(MAX_BYTES)
    );
    for file in &over {
        eprintln!("{}", describe(file));
    }
    eprintln!("\nMake room by moving a concept into its own file, not by squeezing code to fit.\n{SPLIT_RULES}");
    Err(format!("check file-size: {} file(s) over the budget", over.len()).into())
}
