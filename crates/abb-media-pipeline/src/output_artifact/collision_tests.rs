use super::path_entry_exists;
use tempfile::TempDir;

#[cfg(unix)]
#[test]
fn path_entry_exists_treats_dangling_symlink_as_occupied() {
    let temp_dir = TempDir::new().expect("temp dir");
    let target = temp_dir.path().join("missing-target.m4b");
    let link = temp_dir.path().join("book.m4b");
    std::os::unix::fs::symlink(&target, &link).expect("create dangling symlink");

    assert!(path_entry_exists(&link).expect("inspect path"));
}
