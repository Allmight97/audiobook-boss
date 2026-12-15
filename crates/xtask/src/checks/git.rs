use std::{
    collections::HashMap,
    env, fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use crate::Result;

pub fn raw(root: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>> {
    let mut child = Command::new("git")
        .current_dir(root)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git {}: {e}", args.join(" ")))?;
    let stdin = child.stdin.take();
    let out = std::thread::scope(|scope| -> Result<std::process::Output> {
        let writer = scope.spawn(move || match (input, stdin) {
            (Some(bytes), Some(mut pipe)) => pipe.write_all(bytes),
            _ => Ok(()),
        });
        let out = child.wait_with_output();
        writer.join().map_err(|_| "git stdin writer panicked")??;
        Ok(out?)
    })?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed ({}): {}",
            args.join(" "),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )
        .into());
    }
    Ok(out.stdout)
}

pub fn text(root: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&raw(root, args, None)?).into_owned())
}

pub fn null_list(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

pub fn tracked(root: &Path) -> Result<Vec<String>> {
    Ok(null_list(&raw(root, &["ls-files", "-z"], None)?))
}

pub fn resolve(root: &Path, rev: &str) -> Result<String> {
    let spec = format!("{rev}^{{commit}}");
    text(root, &["rev-parse", "--verify", "--end-of-options", &spec])
        .map(|sha| sha.trim().to_owned())
        .map_err(|_| {
            format!("base {rev} is not in this checkout. Fetch it and rerun; a missing base fails closed.").into()
        })
}

pub fn merge_base(root: &Path, rev: &str) -> Result<String> {
    let sha = resolve(root, rev)?;
    text(root, &["merge-base", "--", &sha, "HEAD"])
        .map(|base| base.trim().to_owned())
        .map_err(|_| {
            format!("no merge base between {rev} and HEAD. Fetch the base with its ancestry; a missing history fails closed.").into()
        })
}

pub fn staged_base(root: &Path) -> String {
    merge_base(root, "origin/main").unwrap_or_else(|_| "HEAD".to_owned())
}

pub fn default_base(root: &Path) -> String {
    match env::var("ABB_FILE_SIZE_BASE") {
        Ok(base) if !base.trim().is_empty() => base.trim().to_owned(),
        _ if resolve(root, "origin/main").is_ok() => "origin/main".to_owned(),
        _ => "HEAD".to_owned(),
    }
}

pub struct Change {
    pub status: char,
    pub path: String,
    pub origin: Option<String>,
}

pub fn name_status(text: &str) -> Vec<Change> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let status = fields.next()?.chars().next()?;
            let first = fields.next()?.to_owned();
            Some(match (status, fields.next()) {
                ('R' | 'C', Some(second)) => Change {
                    status,
                    path: second.to_owned(),
                    origin: Some(first),
                },
                _ => Change {
                    status,
                    path: first,
                    origin: None,
                },
            })
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tree {
    Worktree,
    Index,
}

pub fn contents(root: &Path, tree: Tree, files: &[String]) -> Result<HashMap<String, String>> {
    match tree {
        Tree::Worktree => Ok(files
            .iter()
            .filter_map(|file| {
                let bytes = fs::read(root.join(file)).ok()?;
                Some((file.clone(), String::from_utf8_lossy(&bytes).into_owned()))
            })
            .collect()),
        Tree::Index => index_contents(root, files),
    }
}

fn index_contents(root: &Path, files: &[String]) -> Result<HashMap<String, String>> {
    let request: String = files.iter().map(|file| format!(":{file}\n")).collect();
    let out = raw(root, &["cat-file", "--batch"], Some(request.as_bytes()))?;
    let mut found = HashMap::new();
    let mut at = 0;
    for file in files {
        let Some(newline) = out[at..].iter().position(|b| *b == b'\n') else {
            break;
        };
        let header = String::from_utf8_lossy(&out[at..at + newline]).into_owned();
        at += newline + 1;
        if header.ends_with(" missing") || header.ends_with(" ambiguous") {
            continue;
        }
        let size: usize = header
            .rsplit(' ')
            .next()
            .and_then(|size| size.parse().ok())
            .ok_or_else(|| format!("git cat-file: unexpected header {header}"))?;
        let body = out
            .get(at..at + size)
            .ok_or("git cat-file: truncated output")?;
        found.insert(file.clone(), String::from_utf8_lossy(body).into_owned());
        at += size + 1;
    }
    Ok(found)
}

pub fn marked_generated_or_vendored(root: &Path, paths: &[String]) -> Result<Vec<String>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let input = paths.join("\0");
    let out = raw(
        root,
        &[
            "check-attr",
            "--cached",
            "-z",
            "--stdin",
            "linguist-generated",
            "linguist-vendored",
        ],
        Some(input.as_bytes()),
    )?;
    let fields: Vec<String> = out
        .split(|b| *b == 0)
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect();
    Ok(fields
        .chunks(3)
        .filter(|triple| triple.len() == 3 && (triple[2] == "true" || triple[2] == "set"))
        .map(|triple| triple[0].clone())
        .collect())
}
