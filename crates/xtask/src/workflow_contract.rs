use std::{fs, path::Path};

use crate::Result;

pub fn check_workflows(root: &Path) -> crate::Result<()> {
    for entry in fs::read_dir(root.join(".github/workflows"))? {
        let path = entry?.path();
        if matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("yml" | "yaml")
        ) {
            check(&fs::read_to_string(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn blocks<'a>(mut lines: &'a [&'a str]) -> impl Iterator<Item = (&'a str, &'a [&'a str])> {
    std::iter::from_fn(move || {
        let (first, rest) = lines.split_first()?;
        let end = rest
            .iter()
            .position(|l| indent(l) <= indent(first))
            .unwrap_or(rest.len());
        lines = &rest[end..];
        Some((first.trim(), &rest[..end]))
    })
}

fn field<'a>(lines: &'a [&'a str], key: &str) -> (&'a str, &'a [&'a str]) {
    blocks(lines)
        .find_map(|(line, children)| {
            let (name, value) = line.split_once(':')?;
            (name.trim_matches(['\'', '"']) == key).then_some((value.trim(), children))
        })
        .unwrap_or_default()
}

fn triggered(lines: &[&str], name: &str) -> bool {
    let (short, events) = field(lines, "on");
    short
        .split([',', '[', ']', ' '])
        .chain(blocks(events).map(|(key, _)| {
            key.split(':')
                .next()
                .unwrap_or_default()
                .trim_start_matches("- ")
        }))
        .any(|event| event.trim_matches(['\'', '"']) == name)
}

fn check(text: &str) -> Result<()> {
    let lines = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>();
    let pr = triggered(&lines, "pull_request");
    let events = field(&lines, "on").1;
    let (inline, branches) = field(events, "pull_request");
    if inline.contains("branches")
        || blocks(branches)
            .any(|(key, _)| key.starts_with("branches:") || key.starts_with("branches-ignore:"))
    {
        return Err("pull_request branches filters skip stacked PRs".into());
    }
    let (push, config) = field(events, "push");
    let (branches, list) = field(config, "branches");
    if triggered(&lines, "push")
        && (push.contains("main")
            || branches.contains("main")
            || list.iter().any(|l| l.contains("main"))
            || (branches.is_empty() && list.is_empty()))
    {
        for line in &lines {
            if let Some(value) = line.trim().strip_prefix("cancel-in-progress:") {
                if !matches!(
                    value.trim(),
                    "false" | "${{ github.event_name == 'pull_request' }}"
                ) {
                    return Err("cancel-in-progress must protect main pushes".into());
                }
            }
        }
    }
    let jobs = field(&lines, "jobs").1;
    if jobs.is_empty() {
        return Err("missing jobs".into());
    }
    for (name, job) in blocks(jobs) {
        check_job(job, pr).map_err(|e| format!("{name} {e}"))?;
    }
    Ok(())
}

fn guarded(condition: &str) -> bool {
    let body = condition
        .trim_start_matches("${{")
        .trim_end_matches("}}")
        .trim();
    let mut depth = 0_usize;
    let mut start = 0;
    let mut found = false;
    for (i, c) in body.char_indices().chain([(body.len(), '&')]) {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '|' if depth == 0 && body[i..].starts_with("||") => return false,
            '&' if depth == 0 && (i == body.len() || body[i..].starts_with("&&")) => {
                found |= matches!(
                    body[start..i].trim(),
                    "github.event.pull_request.draft != true" | "github.event.action == 'closed'"
                );
                start = i + 2;
            }
            _ => {}
        }
    }
    found
}

fn check_job(job: &[&str], pr: bool) -> Result<()> {
    let runner = field(job, "runs-on").0;
    let matrix = field(field(job, "strategy").1, "matrix").0;
    let planned =
        runner == "${{ matrix.os }}" && matrix == "${{ fromJSON(needs.changes.outputs.matrix) }}";
    if !planned && !matches!(runner, "ubuntu-24.04" | "xcode-27") {
        return Err(format!("unpinned runs-on: {runner}").into());
    }
    if field(job, "timeout-minutes")
        .0
        .parse::<u32>()
        .unwrap_or_default()
        == 0
    {
        return Err("missing positive timeout-minutes".into());
    }
    let (condition, body) = field(job, "if");
    let condition = if condition.starts_with(['>', '|']) {
        body.join(" ")
    } else {
        condition.to_owned()
    };
    if pr && !guarded(&condition) {
        return Err("missing draft guard".into());
    }
    let mut full = false;
    for (first, rest) in blocks(field(job, "steps").1) {
        let uses = first
            .strip_prefix("- uses: ")
            .unwrap_or_else(|| field(rest, "uses").0);
        let inputs = field(rest, "with").1;
        if uses.starts_with("Swatinem/rust-cache@") {
            for (key, expected) in [
                ("cache-workspace-crates", "false"),
                ("cache-on-failure", "true"),
            ] {
                if field(inputs, key).0 != expected {
                    return Err(format!("rust-cache requires {key}: {expected}").into());
                }
            }
        }
        full |= uses.starts_with("actions/checkout@") && field(inputs, "fetch-depth").0 == "0";
    }
    let fetch = job.iter().any(|l| {
        l.contains("git fetch")
            && (l.contains("$BASE")
                || l.contains("${BASE}")
                || l.contains("github.event.pull_request.base.sha")
                || l.contains("--unshallow"))
    });
    if !full
        && !fetch
        && job
            .iter()
            .any(|l| l.contains("github.event.pull_request.base.sha"))
    {
        return Err("shallow checkout needs base SHA fetch or full history".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "workflow_contract_tests.rs"]
mod tests;
