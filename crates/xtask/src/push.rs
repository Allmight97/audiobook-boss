use std::path::Path;

use crate::{git, plan, Result};

#[cfg(test)]
#[path = "push_tests.rs"]
mod tests;

pub fn commit(root: &Path, refs: &str) -> Result<Option<String>> {
    let head = git(root, &["rev-parse", "HEAD"])?;
    let mut pushed = refs.trim().is_empty().then(|| head.clone());
    for line in refs.lines() {
        let fields: Vec<&str> = line.rsplitn(4, ' ').collect();
        let [_, remote_ref, oid, _] = fields[..] else {
            return Err(format!("unexpected pre-push input: {line}").into());
        };
        if !remote_ref.starts_with("refs/heads/") || oid.bytes().all(|b| b == b'0') {
            continue;
        }
        require_head(&head, oid)?;
        pushed = Some(head.clone());
    }
    Ok(pushed)
}

fn require_head(head: &str, commit: &str) -> Result<()> {
    if head == commit {
        return Ok(());
    }
    Err(format!(
        "push refused: it sends commit {commit}, but {head} is checked out and verification reads the checked-out files. Check out the commit you are pushing, then push again."
    )
    .into())
}

pub fn require_committed(root: &Path, commit: &str, lanes: &[String]) -> Result<()> {
    require_head(&git(root, &["rev-parse", "HEAD"])?, commit)?;
    let files = plan::uncommitted_inputs(root, lanes)?;
    if files.is_empty() {
        return Ok(());
    }
    Err(format!(
        "push refused: these uncommitted files feed the lanes this push needs ({}), so a pass would not prove commit {commit}:\n  {}\nCommit them if the push needs them. Otherwise set them aside with git stash push --include-untracked -- <files>, then push again.",
        lanes.join(", "),
        files.join("\n  ")
    )
    .into())
}
