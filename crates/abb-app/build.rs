use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const REVISION_ENV: &str = "ABB_BUILD_REVISION";
const SHORT_SHA_LEN: usize = 12;

fn main() {
    enforce_supported_macos_target();
    emit_build_revision();
}

fn emit_build_revision() {
    println!("cargo:rerun-if-env-changed={REVISION_ENV}");
    let revision = env::var(REVISION_ENV)
        .ok()
        .filter(|revision| !revision.trim().is_empty())
        .unwrap_or_else(checkout_revision);
    println!("cargo:rustc-env={REVISION_ENV}={revision}");
}

fn checkout_revision() -> String {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let root = manifest.join("../..");
    let dot_git = root.join(".git");
    if !dot_git.exists() {
        return "archive".to_string();
    }
    watch_git_state(&dot_git);
    match (
        git(&root, &["rev-parse", "HEAD"]),
        git(&root, &["--no-optional-locks", "status", "--porcelain"]),
    ) {
        (Some(head), Some(status)) => {
            let sha: String = head.trim().chars().take(SHORT_SHA_LEN).collect();
            if status.trim().is_empty() {
                sha
            } else {
                format!("{sha}-dirty")
            }
        }
        (None, _) | (_, None) => {
            println!("cargo:warning=git could not read the checkout revision; using unknown");
            "unknown".to_string()
        }
    }
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn git_dir(dot_git: &Path) -> PathBuf {
    if dot_git.is_dir() {
        return dot_git.to_path_buf();
    }
    let pointer = fs::read_to_string(dot_git).unwrap_or_default();
    pointer
        .trim()
        .strip_prefix("gitdir:")
        .map(|dir| resolve(dot_git.parent().unwrap_or(dot_git), dir.trim()))
        .unwrap_or_else(|| dot_git.to_path_buf())
}

fn resolve(base: &Path, path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

fn watch(path: &Path) {
    println!("cargo:rerun-if-changed={}", path.display());
}

fn watch_git_state(dot_git: &Path) {
    if dot_git.is_file() {
        watch(dot_git);
    }
    let dir = git_dir(dot_git);
    let common = fs::read_to_string(dir.join("commondir"))
        .map(|common| resolve(&dir, common.trim()))
        .unwrap_or_else(|_| dir.clone());
    let head = dir.join("HEAD");
    watch(&head);
    watch(&dir.join("index"));
    watch(&common.join("packed-refs"));
    if let Some(reference) = fs::read_to_string(&head).ok().and_then(|head| {
        head.trim()
            .strip_prefix("ref:")
            .map(str::trim)
            .map(String::from)
    }) {
        watch(&common.join(reference));
    }
}

fn enforce_supported_macos_target() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }

    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "unknown".to_string());
    if target_arch != "aarch64" {
        panic!(
            "AudioBook Boss supports only Apple Silicon macOS builds. Refusing target architecture '{}'.",
            target_arch
        );
    }

    let host = env::var("HOST").unwrap_or_default();
    if host.ends_with("apple-darwin") && !host.starts_with("aarch64-") {
        panic!(
            "AudioBook Boss requires a native Apple Silicon Rust toolchain on macOS. Refusing host '{}'.",
            host
        );
    }
}
