use super::{asset_name, digest};
use crate::Result;
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Clone, Deserialize)]
pub(super) struct Asset {
    pub name: String,
    pub digest: Option<String>,
}

#[derive(Clone)]
pub(super) enum State {
    Missing,
    Draft { target: String, assets: Vec<Asset> },
    Published(Vec<Asset>),
}

pub(super) trait Remote {
    fn tag(&self) -> Result<Option<String>>;
    fn state(&self) -> Result<State>;
    fn draft(&mut self, existing_tag: bool) -> Result<()>;
    fn upload(&mut self, path: &Path) -> Result<()>;
    fn publish(&mut self) -> Result<()>;
}

pub(super) struct Release {
    pub head: String,
    pub version: String,
}

pub(super) enum Plan {
    Skip,
    New { existing_tag: bool },
    Resume(Vec<Asset>),
}

impl Release {
    fn names(&self) -> [String; 2] {
        let asset = asset_name(&self.version);
        let checksum = format!("{asset}.sha256");
        [asset, checksum]
    }
    pub fn plan(&self, remote: &impl Remote) -> Result<Plan> {
        let tag = remote.tag()?;
        let state = remote.state()?;
        if let State::Published(assets) = state {
            if self
                .names()
                .iter()
                .all(|name| assets.iter().any(|asset| asset.name == *name))
            {
                return Ok(Plan::Skip);
            }
            return Err(
                "Published release lacks the expected DMG or checksum and cannot be edited".into(),
            );
        }
        if let Some(sha) = &tag {
            if !sha.eq_ignore_ascii_case(&self.head) {
                return Err(format!(
                    "Unfinished release belongs to {sha}, expected {}",
                    self.head
                )
                .into());
            }
        }
        if let State::Draft { target, assets } = state {
            if !target.eq_ignore_ascii_case(&self.head) {
                return Err(format!("Draft targets {target}, expected {}", self.head).into());
            }
            return Ok(Plan::Resume(assets));
        }
        Ok(Plan::New {
            existing_tag: tag.is_some(),
        })
    }

    fn staged(&self, dir: &Path) -> Result<[String; 2]> {
        let [asset, sum] = self.names();
        let entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
        if entries
            .iter()
            .filter(|e| e.path().extension().is_some_and(|x| x == "dmg"))
            .count()
            != 1
        {
            return Err(format!("Expected exactly one staged DMG named {asset}").into());
        }
        let sha = digest(&dir.join(&asset))?;
        if fs::read_to_string(dir.join(&sum))? != format!("{sha}  {asset}\n") {
            return Err("Staged DMG and checksum disagree".into());
        }
        Ok([sha, digest(&dir.join(sum))?])
    }

    fn missing(&self, assets: &[Asset], digests: &[String; 2]) -> Result<Vec<String>> {
        let mut missing = Vec::new();
        for (name, sha) in self.names().into_iter().zip(digests) {
            match assets.iter().find(|a| a.name == name) {
                Some(asset) if asset.digest.as_deref() != Some(&format!("sha256:{sha}")) => {
                    return Err(format!("Remote digest missing or mismatched for {name}").into())
                }
                Some(_) => (),
                None => missing.push(name),
            }
        }
        Ok(missing)
    }

    pub fn create(&self, remote: &mut impl Remote, dir: &Path) -> Result<()> {
        let plan = self.plan(remote)?;
        let (assets, hashes) = match plan {
            Plan::Skip => return Ok(()),
            Plan::Resume(assets) => (assets, self.staged(dir)?),
            Plan::New { existing_tag } => {
                let hashes = self.staged(dir)?;
                remote.draft(existing_tag)?;
                let Plan::Resume(assets) = self.plan(remote)? else {
                    return Err("Expected a matching draft before upload".into());
                };
                (assets, hashes)
            }
        };
        for name in self.missing(&assets, &hashes)? {
            remote.upload(&dir.join(name))?;
        }
        let Plan::Resume(assets) = self.plan(remote)? else {
            return Err("Expected a matching draft after upload".into());
        };
        if !self.missing(&assets, &hashes)?.is_empty() {
            return Err("Draft upload incomplete".into());
        }
        self.publish(remote, &hashes)
    }

    fn publish(&self, remote: &mut impl Remote, hashes: &[String; 2]) -> Result<()> {
        remote.publish()?;
        let State::Published(assets) = remote.state()? else {
            return Err("Release was not published".into());
        };
        if !self.missing(&assets, hashes)?.is_empty() {
            return Err("Published release lacks staged assets".into());
        }
        Ok(())
    }
}
