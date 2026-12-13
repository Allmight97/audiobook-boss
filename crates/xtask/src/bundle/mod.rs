#[cfg(test)]
mod bundle_tests;
mod image;
mod metadata;

use crate::{execute, output, Result};
use clap::{arg, ArgMatches};
use metadata::{licenses, App};
use std::{fs, path::Path, process::Command};

#[expect(
    dead_code,
    reason = "The app also defines runtime-only identity helpers"
)]
mod identity {
    include!("../../../abb-app/src/platform/identity.rs");
}

pub(crate) use identity::PRODUCT_NAME;

pub(crate) fn cli() -> clap::Command {
    clap::Command::new("bundle")
        .arg(arg!(--release "Build the production app (default)").conflicts_with("debug"))
        .arg(arg!(--debug "Build the checkout-specific app"))
        .arg(arg!(--dmg "Create and inspect a disk image"))
        .arg(arg!(--"skip-build" "Package the existing binary or install the existing bundle"))
        .arg(arg!(--install "Replace the app in /Applications"))
        .arg(
            arg!(--"check-licenses" [APP] "Check the six bundled notices")
                .default_missing_value("")
                .conflicts_with_all(["dmg", "install", "skip-build"]),
        )
        .arg(arg!(--"verify-rebuild" "Check an unpacked source tree without Git").exclusive(true))
}

fn revision(root: &Path) -> Result<String> {
    if !root.join(".git").try_exists()? {
        return Ok("archive".into());
    }
    let head = output(
        Command::new("git")
            .current_dir(root)
            .args(["rev-parse", "HEAD"]),
    )?;
    let status = output(
        Command::new("git")
            .current_dir(root)
            .args(["status", "--porcelain"]),
    )?;
    Ok(format!(
        "{}{}",
        head.get(..12).ok_or("invalid HEAD")?,
        if status.is_empty() { "" } else { "-dirty" }
    ))
}

pub(crate) fn run(root: &Path, m: &ArgMatches) -> Result<()> {
    if m.get_flag("verify-rebuild") {
        return metadata::archive(root);
    }
    let debug = m.get_flag("debug");
    let target = root.join(if debug {
        "target/debug"
    } else {
        "target/release"
    });
    let app = App::new(root, debug)?;
    let dir = target.join("bundle/macos");
    let path = dir.join(app.filename());
    if let Some(custom) = m.get_one::<String>("check-licenses") {
        return licenses(
            root,
            if custom.is_empty() {
                &path
            } else {
                Path::new(custom)
            },
        );
    }
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("Packaging requires Apple Silicon macOS".into());
    }
    if m.get_flag("skip-build") && m.get_flag("install") {
        app.verify(&path)?;
    } else {
        if !m.get_flag("skip-build") {
            build(root, debug)?;
        }
        assemble(&app, &target, &dir, &path)?;
    }
    if m.get_flag("dmg") {
        image::create(&app, &path, &target.join("bundle/dmg"))?;
    }
    if m.get_flag("install") {
        install(&app, &path, Path::new("/Applications"))?;
    }
    Ok(())
}

fn build(root: &Path, debug: bool) -> Result<()> {
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(root)
        .env("ABB_BUILD_REVISION", revision(root)?)
        .args(["build", "--locked"]);
    if !debug {
        cargo.arg("--release");
    }
    execute(cargo.args(["-p", "abb-app"]))
}

fn assemble(app: &App, target: &Path, dir: &Path, path: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    let temp = tempfile::tempdir_in(dir)?;
    let staged = temp.path().join(app.filename());
    app.assemble(&staged, &target.join("abb-app"))?;
    execute(
        Command::new("codesign")
            .args(["--force", "--deep", "--sign", "-"])
            .arg(&staged),
    )?;
    app.verify(&staged)?;
    replace(&staged, path)?;
    println!("Verified {}", path.display());
    Ok(())
}

#[cfg(target_os = "macos")]
fn replace(from: &Path, to: &Path) -> Result<()> {
    use std::ffi::{c_char, CString};
    extern "C" {
        fn renamex_np(from: *const c_char, to: *const c_char, flags: u32) -> i32;
    }
    const RENAME_SWAP: u32 = 2;
    const RENAME_EXCL: u32 = 4;
    let flags = match to.symlink_metadata() {
        Ok(meta) if meta.is_dir() && to.join("Contents/MacOS/abb-app").is_file() => RENAME_SWAP,
        Ok(_) => return Err(format!("Refusing to replace unexpected {}", to.display()).into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => RENAME_EXCL,
        Err(e) => return Err(e.into()),
    };
    let from = CString::new(from.as_os_str().as_encoded_bytes())?;
    let to = CString::new(to.as_os_str().as_encoded_bytes())?;
    #[expect(
        clippy::undocumented_unsafe_blocks,
        reason = "Both CStrings stay alive and NUL-terminated for the synchronous Darwin rename"
    )]
    let result = unsafe { renamex_np(from.as_ptr(), to.as_ptr(), flags) };
    if result != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn replace(_: &Path, _: &Path) -> Result<()> {
    Err("Requires macOS".into())
}

fn install(app: &App, source: &Path, dir: &Path) -> Result<()> {
    let temp = tempfile::tempdir_in(dir)?;
    let staged = temp.path().join(app.filename());
    let dest = dir.join(app.filename());
    execute(Command::new("ditto").arg(source).arg(&staged))?;
    app.verify(&staged)?;
    replace(&staged, &dest)?;
    if let Err(err) = register(&dest) {
        let restore = if staged.exists() {
            replace(&staged, &dest)
        } else {
            replace(&dest, &staged)
        };
        if let Err(failure) = restore {
            return Err(format!(
                "{err}. Rollback failed: {failure}. Recovery directory: {}",
                temp.keep().display()
            )
            .into());
        }
        return Err(err);
    }
    temp.close()?;
    println!("Installed {}", dest.display());
    Ok(())
}

fn register(path: &Path) -> Result<()> {
    execute(Command::new("/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister").arg("-f").arg(path))?;
    execute(Command::new("mdimport").arg(path))
}
