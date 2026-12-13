use super::{
    publish::{Asset, Plan, Release, Remote, State},
    version, PRODUCT_NAME,
};
use crate::{execute, output, Result};
use serde::Deserialize;
use std::{
    env,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    process::Command,
};

struct Github<'a> {
    repo: String,
    release: &'a Release,
    root: &'a Path,
}

#[derive(Deserialize)]
struct Reference {
    object: Object,
}
#[derive(Deserialize)]
struct Object {
    #[serde(rename = "type")]
    kind: String,
    sha: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Details {
    is_draft: bool,
    target_commitish: String,
    assets: Vec<Asset>,
    tag_name: String,
}

fn lookup(cmd: &mut Command) -> Result<Option<String>> {
    let out = cmd.output()?;
    if out.status.success() {
        return Ok(Some(String::from_utf8(out.stdout)?.trim().into()));
    }
    let err = String::from_utf8_lossy(&out.stderr);
    if err.contains("HTTP 404") || err.trim() == "release not found" {
        return Ok(None);
    }
    Err(format!("{cmd:?} failed: {err}").into())
}

impl Github<'_> {
    fn api(&self, path: &str) -> Command {
        let mut cmd = Command::new("gh");
        cmd.args(["api", &format!("repos/{}/{path}", self.repo)]);
        cmd
    }
    fn tag_name(&self) -> String {
        format!("v{}", self.release.version)
    }
    fn command(&self, action: &str) -> Command {
        let mut cmd = Command::new("gh");
        cmd.args(["release", action, &self.tag_name(), "--repo", &self.repo]);
        cmd
    }
    fn with_notes(&self, cmd: &mut Command) -> Result<()> {
        let notes = tempfile::NamedTempFile::new()?;
        fs::write(
            notes.path(),
            version::notes(self.root, &self.release.version)?,
        )?;
        execute(
            cmd.args([
                "--title",
                &format!("{PRODUCT_NAME} {}", self.tag_name()),
                "--notes-file",
            ])
            .arg(notes.path()),
        )
    }
}

impl Remote for Github<'_> {
    fn tag(&self) -> Result<Option<String>> {
        let Some(json) = lookup(&mut self.api(&format!("git/ref/tags/{}", self.tag_name())))?
        else {
            return Ok(None);
        };
        let mut reference: Reference = serde_json::from_str(&json)?;
        if reference.object.kind == "tag" {
            reference = serde_json::from_str(&output(
                &mut self.api(&format!("git/tags/{}", reference.object.sha)),
            )?)?;
        }
        if reference.object.kind != "commit" {
            return Err("Release tag does not resolve to a commit".into());
        }
        Ok(Some(reference.object.sha))
    }
    fn state(&self) -> Result<State> {
        let Some(json) = lookup(
            self.command("view")
                .args(["--json", "isDraft,assets,targetCommitish,tagName"]),
        )?
        else {
            return Ok(State::Missing);
        };
        let details: Details = serde_json::from_str(&json)?;
        if details.tag_name != self.tag_name() {
            return Err("Release tag changed during lookup".into());
        }
        Ok(if details.is_draft {
            State::Draft {
                target: details.target_commitish,
                assets: details.assets,
            }
        } else {
            State::Published(details.assets)
        })
    }
    fn draft(&mut self, existing_tag: bool) -> Result<()> {
        let mut cmd = self.command("create");
        cmd.args(["--draft", "--target", &self.release.head]);
        if existing_tag {
            cmd.arg("--verify-tag");
        }
        self.with_notes(&mut cmd)
    }
    fn upload(&mut self, path: &Path) -> Result<()> {
        execute(self.command("upload").arg(path))
    }
    fn publish(&mut self) -> Result<()> {
        self.with_notes(self.command("edit").arg("--draft=false"))
    }
}

pub(super) fn run(root: &Path, dir: Option<&Path>) -> Result<()> {
    if dir.is_some()
        && (env::var("GITHUB_EVENT_NAME").as_deref() != Ok("push")
            || env::var("GITHUB_REF").as_deref() != Ok("refs/heads/main"))
    {
        return Err("Refusing to publish outside a push to main".into());
    }
    let repo = env::var("GITHUB_REPOSITORY").map_err(|_| "Missing GITHUB_REPOSITORY")?;
    let head = output(
        Command::new("git")
            .current_dir(root)
            .args(["rev-parse", "HEAD"]),
    )?;
    if head.len() != 40
        || !head.bytes().all(|b| b.is_ascii_hexdigit())
        || env::var("GITHUB_SHA").is_ok_and(|sha| sha != head)
    {
        return Err("HEAD is not the workflow commit".into());
    }
    let release = Release {
        version: version::check(root)?,
        head,
    };
    let mut remote = Github {
        repo,
        release: &release,
        root,
    };
    if let Some(dir) = dir {
        return release.create(&mut remote, dir);
    }
    let publish = !matches!(release.plan(&remote)?, Plan::Skip);
    if publish {
        version::notes(root, &release.version)?;
    }
    println!("publish={publish}");
    if let Some(file) = env::var_os("GITHUB_OUTPUT") {
        writeln!(
            OpenOptions::new().create(true).append(true).open(file)?,
            "publish={publish}"
        )?;
    }
    Ok(())
}
