use super::*;
use tempfile::TempDir;

#[test]
fn rejects_existing_staging_entry() {
    let root = TempDir::new().expect("temp root");
    let session_id = Uuid::nil();
    let workspace_root = root.path().join("processing").join("sessions");
    let staging_dir = workspace_root.join(format!("{STAGING_DIR_PREFIX}{session_id}"));
    std::fs::create_dir_all(&staging_dir).expect("occupied staging folder");

    let err = create_processing_workspace_dir(session_id, &workspace_root)
        .expect_err("existing staging entry should fail");

    assert!(
        err.to_string().contains("processing session workspace"),
        "error should identify staging creation"
    );
}

#[test]
fn cleanup_refuses_out_of_root_session() {
    let root = TempDir::new().expect("root");
    let outside = TempDir::new().expect("outside");
    let session = outside.path().join("session");
    std::fs::create_dir_all(&session).expect("session");

    let err = purge_processing_session(root.path(), &session)
        .expect_err("out of root cleanup should fail");

    assert!(
        err.to_string()
            .contains("outside ABB processing workspace root"),
        "unexpected error: {err}"
    );
    assert!(session.exists(), "outside session must not be removed");
}

#[cfg(unix)]
#[test]
fn cleanup_refuses_symlink_session() {
    let root = TempDir::new().expect("root");
    let target = root.path().join("target");
    let link = root.path().join("link");
    std::fs::create_dir_all(&target).expect("target");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");

    let err =
        purge_processing_session(root.path(), &link).expect_err("symlink cleanup should fail");

    assert!(
        err.to_string().contains("symlink"),
        "unexpected error: {err}"
    );
    assert!(target.exists(), "target must not be removed");
}

#[cfg(unix)]
#[test]
fn startup_clears_every_abandoned_session_past_entries_that_are_not_sessions() {
    let cache = TempDir::new().expect("cache");
    let kept = cache.path().join("elsewhere");
    std::fs::create_dir(&kept).expect("link target");
    let workspace_root = cache.path().join("sessions");
    for index in 0..8 {
        create_processing_workspace_dir(Uuid::from_u128(index), &workspace_root).expect("session");
        std::fs::write(workspace_root.join(format!(".DS_Store{index}")), b"finder")
            .expect("stray file");
    }
    std::os::unix::fs::symlink(&kept, workspace_root.join("link")).expect("stray link");

    cleanup_abandoned_processing_sessions(&workspace_root).expect("sweep");

    let left = abb_test_fixtures::fs_listing::names_in(&workspace_root);
    assert_eq!(left.len(), 9, "{left:?}");
    assert!(
        left.iter()
            .all(|name| name.starts_with(".DS_Store") || name == "link"),
        "{left:?}"
    );
    assert!(kept.exists());
}

#[cfg(unix)]
#[test]
fn startup_refuses_a_symlinked_workspace_root() {
    let cache = TempDir::new().expect("cache");
    let target = cache.path().join("elsewhere");
    let workspace_root = cache.path().join("sessions");
    std::fs::create_dir_all(target.join("kept")).expect("target");
    std::os::unix::fs::symlink(&target, &workspace_root).expect("symlink");

    let error =
        cleanup_abandoned_processing_sessions(&workspace_root).expect_err("symlinked root refused");

    assert!(error.to_string().contains("symlink"), "{error}");
    assert!(target.join("kept").exists());
    assert!(std::fs::symlink_metadata(&workspace_root)
        .expect("workspace root")
        .file_type()
        .is_symlink());
}
