use std::{fs, path::Path, process};

use super::*;

fn touch(root: &Path, path: &str, bytes: usize) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
    fs::write(file, vec![b'x'; bytes]).expect("write");
}

fn checkout() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    for path in [
        "target/debug/xtask",
        "target/release/app",
        "target/abb-ffmpeg-cache/lib.a",
        "target/abb-ffmpeg-source/x.c",
        "target/abb-ffmpeg-upstream/y.c",
        ".logs/verification/receipts/macos-aarch64-core.json",
        ".logs/verification/run-1/core.log",
        ".logs/verify/a/log",
        ".logs/runs/x.log",
        ".logs/app/native.log",
        ".logs/debug.log",
    ] {
        touch(root, path, 16);
    }
    dir
}

fn nobody() -> Result<Vec<Open>> {
    Ok(Vec::new())
}

fn exists(root: &Path, path: &str) -> bool {
    root.join(path).exists()
}

#[test]
fn removes_build_output_and_machine_logs_but_keeps_ffmpeg_and_receipts() {
    let dir = checkout();
    let root = dir.path();
    clean(root, false, &nobody).expect("clean");
    for kept in [
        "target/abb-ffmpeg-cache/lib.a",
        "target/abb-ffmpeg-source/x.c",
        "target/abb-ffmpeg-upstream/y.c",
        ".logs/verification/receipts/macos-aarch64-core.json",
        ".logs/app/native.log",
    ] {
        assert!(exists(root, kept), "{kept}");
    }
    for gone in [
        "target/debug",
        "target/release",
        ".logs/verification/run-1",
        ".logs/verify/a",
        ".logs/runs",
        ".logs/debug.log",
    ] {
        assert!(!exists(root, gone), "{gone}");
    }
    clean(root, true, &nobody).expect("clean all");
    assert!(!exists(root, "target"));
    assert!(exists(
        root,
        ".logs/verification/receipts/macos-aarch64-core.json"
    ));
}

#[test]
fn refuses_when_another_process_holds_target_but_not_for_itself() {
    let dir = checkout();
    let root = dir.path();
    let held = format!(
        "{}/debug/xtask",
        fs::canonicalize(root.join("target"))
            .expect("real")
            .display()
    );
    let mine = {
        let held = held.clone();
        move || {
            Ok(vec![Open {
                pid: process::id(),
                path: held.clone(),
            }])
        }
    };
    let other = move || {
        Ok(vec![Open {
            pid: process::id() + 1,
            path: held.clone(),
        }])
    };
    let error = clean(root, false, &other).expect_err("busy");
    assert!(error.to_string().contains("Nothing removed"));
    assert!(exists(root, "target/debug/xtask"));
    clean(root, false, &mine).expect("own process is not busy");
    assert!(!exists(root, "target/debug"));
}

#[test]
fn reads_process_ids_and_paths_from_lsof() {
    let parsed = parse_lsof("p12\nfcwd\nn/a/b\nftxt\nn/c\np13\nn/d\nnpipe\n");
    let pairs: Vec<(u32, &str)> = parsed.iter().map(|o| (o.pid, o.path.as_str())).collect();
    assert_eq!(pairs, [(12, "/a/b"), (12, "/c"), (13, "/d")]);
}

#[test]
fn auto_keeps_the_newest_runs_and_shrinks_an_idle_oversized_debug() {
    let dir = checkout();
    let root = dir.path();
    for run in 2..=8 {
        touch(root, &format!(".logs/verification/run-{run}/core.log"), 1);
    }
    touch(root, "target/debug/deps/big", 64 * 1024);
    let cleaned = std::cell::Cell::new(false);
    let workspace = |_: &Path| -> Result<()> {
        cleaned.set(true);
        Ok(())
    };
    let auto = Auto {
        budget_kb: 0,
        open: &nobody,
        clean_workspace: &workspace,
    };
    let notes = auto_clean(root, &auto).expect("auto");
    assert!(cleaned.get());
    assert!(notes[0].contains("Removed 3 old verification runs"));
    assert!(!exists(root, ".logs/verification/run-3") && exists(root, ".logs/verification/run-4"));
    assert!(!exists(root, "target/debug"));
    assert!(exists(
        root,
        ".logs/verification/receipts/macos-aarch64-core.json"
    ));
}

#[test]
fn auto_leaves_debug_alone_while_another_process_uses_it() {
    let dir = checkout();
    let root = dir.path();
    touch(root, "target/debug/deps/big", 64 * 1024);
    let held = format!(
        "{}/xtask",
        fs::canonicalize(root.join("target/debug"))
            .expect("real")
            .display()
    );
    let other = move || {
        Ok(vec![Open {
            pid: process::id() + 1,
            path: held.clone(),
        }])
    };
    let fail = |_: &Path| -> Result<()> { Err("must not run".into()) };
    let auto = Auto {
        budget_kb: 0,
        open: &other,
        clean_workspace: &fail,
    };
    let notes = auto_clean(root, &auto).expect("auto");
    assert!(notes
        .iter()
        .any(|note| note.contains("a running process uses")));
    assert!(exists(root, "target/debug/deps/big"));
    let roomy = Auto {
        budget_kb: u64::MAX,
        open: &other,
        clean_workspace: &fail,
    };
    assert!(auto_clean(root, &roomy).expect("auto").is_empty());
}

#[test]
fn the_running_xtask_never_counts_its_own_executable_as_busy() {
    let exe = fs::canonicalize(std::env::current_exe().expect("exe")).expect("real exe");
    let seen = system_open().expect("list open files");
    let exe_text = exe.to_string_lossy();
    assert!(seen
        .iter()
        .any(|held| held.pid == process::id() && held.path == exe_text));
    let busy = busy_path(exe.parent().expect("dir"), &system_open).expect("scan");
    assert_ne!(busy.as_deref(), Some(exe_text.as_ref()));
}
