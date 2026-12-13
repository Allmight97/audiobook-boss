use super::{
    asset_name, digest,
    publish::{Asset, Plan, Release, Remote, State},
    stage, version, PRODUCT_NAME,
};
use crate::Result;
use std::{fs, path::Path};
use tempfile::TempDir;

struct Fake {
    tag: Option<String>,
    state: State,
    writes: Vec<String>,
}
impl Remote for Fake {
    fn tag(&self) -> Result<Option<String>> {
        Ok(self.tag.clone())
    }
    fn state(&self) -> Result<State> {
        Ok(self.state.clone())
    }
    fn draft(&mut self, existing_tag: bool) -> Result<()> {
        assert_eq!(existing_tag, self.tag.is_some());
        self.writes.push("draft".into());
        self.state = State::Draft {
            target: "head".into(),
            assets: vec![],
        };
        Ok(())
    }
    fn upload(&mut self, path: &Path) -> Result<()> {
        let State::Draft { assets, .. } = &mut self.state else {
            return Err("Expected draft".into());
        };
        let name = path
            .file_name()
            .ok_or("No filename")?
            .to_string_lossy()
            .into_owned();
        self.writes.push(name.clone());
        assets.push(Asset {
            name,
            digest: Some(format!("sha256:{}", digest(path)?)),
        });
        Ok(())
    }
    fn publish(&mut self) -> Result<()> {
        let State::Draft { assets, .. } = &self.state else {
            return Err("Expected draft".into());
        };
        assert_eq!(assets.len(), 2);
        self.state = State::Published(assets.clone());
        self.writes.push("publish".into());
        Ok(())
    }
}

fn fixture() -> Result<(TempDir, Release, Fake)> {
    let root = tempfile::tempdir()?;
    let images = root.path().join("target/release/bundle/dmg");
    fs::create_dir_all(&images)?;
    fs::write(
        images.join(format!("{PRODUCT_NAME}_1.2.3_aarch64.dmg")),
        b"abc",
    )?;
    stage(root.path(), "1.2.3", Some(root.path()))?;
    let release = Release {
        head: "head".into(),
        version: "1.2.3".into(),
    };
    let fake = Fake {
        tag: None,
        state: State::Missing,
        writes: vec![],
    };
    Ok((root, release, fake))
}

#[test]
fn fresh_publish_then_skip_on_later_push() -> Result<()> {
    let (root, release, mut remote) = fixture()?;
    release.create(&mut remote, root.path())?;
    assert_eq!(
        remote.writes,
        [
            "draft",
            "AudioBook.Boss_1.2.3_aarch64.dmg",
            "AudioBook.Boss_1.2.3_aarch64.dmg.sha256",
            "publish"
        ]
    );
    remote.tag = Some("earlier".into());
    assert!(matches!(release.plan(&remote)?, Plan::Skip));
    release.create(&mut remote, root.path())?;
    assert_eq!(remote.writes.len(), 4);
    Ok(())
}

#[test]
fn matching_draft_uploads_only_missing_checksum() -> Result<()> {
    let (root, release, mut remote) = fixture()?;
    remote.state = State::Draft {
        target: "head".into(),
        assets: vec![Asset {
            name: asset_name("1.2.3"),
            digest: Some(
                "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            ),
        }],
    };
    release.create(&mut remote, root.path())?;
    assert_eq!(
        remote.writes,
        ["AudioBook.Boss_1.2.3_aarch64.dmg.sha256", "publish"]
    );
    Ok(())
}

#[test]
fn missing_or_mismatched_remote_digest_prevents_all_writes() -> Result<()> {
    let (root, release, mut remote) = fixture()?;
    for name in [
        asset_name("1.2.3"),
        format!("{}.sha256", asset_name("1.2.3")),
    ] {
        for digest in [None, Some("sha256:wrong".into())] {
            remote.state = State::Draft {
                target: "head".into(),
                assets: vec![Asset {
                    name: name.clone(),
                    digest,
                }],
            };
            assert!(release.create(&mut remote, root.path()).is_err());
            assert!(remote.writes.is_empty());
        }
    }
    Ok(())
}

#[test]
fn refuses_foreign_draft_unfinished_tag_and_incomplete_publication() -> Result<()> {
    let (root, release, mut remote) = fixture()?;
    remote.state = State::Draft {
        target: "elsewhere".into(),
        assets: vec![],
    };
    assert!(release.create(&mut remote, root.path()).is_err());
    remote.state = State::Missing;
    remote.tag = Some("elsewhere".into());
    assert!(release.create(&mut remote, root.path()).is_err());
    remote.tag = Some("head".into());
    remote.state = State::Published(vec![]);
    assert!(release.create(&mut remote, root.path()).is_err());
    assert!(remote.writes.is_empty());
    Ok(())
}

#[test]
fn local_checksum_verified_before_drafting() -> Result<()> {
    let (root, release, mut remote) = fixture()?;
    fs::write(root.path().join(asset_name("1.2.3")), b"changed")?;
    assert!(release.create(&mut remote, root.path()).is_err());
    assert!(remote.writes.is_empty());
    Ok(())
}

#[test]
fn bump_changes_only_app_and_handles_absent_package_json() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir_all(root.join("crates/abb-app"))?;
    fs::write(
        root.join("crates/abb-app/Cargo.toml"),
        "[package]\nname = \"abb-app\"\nversion = \"1.0.0\"\n",
    )?;
    let lock="[[package]]\nname = \"abb-app\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"other\"\nversion = \"1.0.0\"\n";
    fs::write(root.join("Cargo.lock"), lock)?;
    version::bump(root, "1.2.3")?;
    assert_eq!(
        fs::read_to_string(root.join("Cargo.lock"))?,
        lock.replacen("1.0.0", "1.2.3", 1)
    );
    fs::write(root.join("package.json"), r#"{"version":"1.2.3"}"#)?;
    version::bump(root, "2.0.0")?;
    assert_eq!(
        fs::read_to_string(root.join("package.json"))?,
        r#"{"version":"2.0.0"}"#
    );
    assert!(version::bump(root, "v2.0.0").is_err());
    Ok(())
}

#[test]
fn notes_require_nonempty_exact_section() -> Result<()> {
    let root = tempfile::tempdir()?;
    let file = root.path().join("CHANGELOG.md");
    fs::write(&file, "## [1.2.3]\n\n## [1.2.2]\nolder")?;
    assert!(version::notes(root.path(), "1.2.3").is_err());
    fs::write(
        file,
        "## [1.2.3] - 2026-02-10\n\n### Fixed\n\nFix\n\n## [1.2.2]\nolder",
    )?;
    assert_eq!(version::notes(root.path(), "1.2.3")?, "### Fixed\n\nFix\n");
    Ok(())
}
