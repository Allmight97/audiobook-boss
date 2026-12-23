use super::{identity, App, Result};
use std::path::Path;

#[test]
fn checkout_identity_matches_the_app_exactly() -> Result<()> {
    let sample = identity::launch_identity(true, Path::new("/tmp/checkout"), None);
    assert_eq!(sample.identifier, "com.audiobook-boss.dev.69901e25c3c9");
    assert_eq!(sample.product_name, "AudioBook Boss Dev 69901e");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let app = App::new(&root, true)?;
    assert_eq!(
        app.identity,
        identity::launch_identity(true, &root.canonicalize()?, None)
    );
    Ok(())
}

#[test]
fn plist_preserves_document_types_and_rejects_build_owned_keys() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let app = App::new(&root, false)?;
    let xml = app.plist(include_str!("../../../abb-app/Info.plist"))?;
    assert!(xml.contains("<key>CFBundleDocumentTypes</key>"));
    assert!(xml.contains("<string>com.audiobook-boss</string>"));
    assert!(xml.contains("<string>public.mpeg-4-audio</string>"));
    let role = "<key>CFBundleTypeRole</key>";
    assert!(xml.contains(role));
    for document in xml.split(role).skip(1) {
        let entry = document.split_once("</dict>").expect("document type").0;
        let rank = entry
            .split_once("<key>LSHandlerRank</key>")
            .expect("handler rank")
            .1;
        assert!(rank.trim_start().starts_with("<string>Alternate</string>"));
    }
    assert!(app
        .plist("<dict><key>CFBundleVersion</key></dict>")
        .is_err());
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn failed_swap_preserves_old_app_and_success_keeps_rollback_copy() -> Result<()> {
    use std::fs;
    let temp = tempfile::tempdir()?;
    let old = temp.path().join("installed.app");
    let new = temp.path().join("stage.app");
    let exe = "Contents/MacOS/abb-app";
    fs::create_dir_all(old.join("Contents/MacOS"))?;
    fs::write(old.join(exe), "old")?;
    assert!(super::replace(&new, &old).is_err());
    assert_eq!(fs::read_to_string(old.join(exe))?, "old");
    fs::create_dir_all(new.join("Contents/MacOS"))?;
    fs::write(new.join(exe), "new")?;
    super::replace(&new, &old)?;
    assert_eq!(fs::read_to_string(old.join(exe))?, "new");
    assert_eq!(fs::read_to_string(new.join(exe))?, "old");
    super::replace(&new, &old)?;
    assert_eq!(fs::read_to_string(old.join(exe))?, "old");
    Ok(())
}

#[test]
fn unpacking_inside_a_repository_leaves_parent_hooks_untouched() -> Result<()> {
    use crate::{execute, output, outside_hooks};
    use std::{fs, process::Command};
    let parent = tempfile::tempdir()?;
    let archive = parent.path().join("archive");
    fs::create_dir(&archive)?;
    execute(
        outside_hooks(&mut Command::new("git"))
            .current_dir(parent.path())
            .args(["init", "-q"]),
    )?;
    execute(
        outside_hooks(&mut Command::new("git"))
            .current_dir(parent.path())
            .args(["config", "core.hooksPath", "parent-hooks"]),
    )?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    execute(
        outside_hooks(&mut Command::new("bash"))
            .current_dir(root)
            .args([
                "-c",
                r#"source <(sed '/^require_prerequisites$/,$d' scripts/setup.sh)
repo_root="$ARCHIVE"
install_git_hooks"#,
            ])
            .env("ARCHIVE", &archive),
    )?;
    assert_eq!(super::revision(&archive)?, "archive");
    assert_eq!(
        output(
            outside_hooks(&mut Command::new("git"))
                .current_dir(parent.path())
                .args(["config", "--local", "core.hooksPath"])
        )?,
        "parent-hooks"
    );
    Ok(())
}
