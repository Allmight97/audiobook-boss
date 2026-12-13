use super::App;
use crate::{execute, output, Result};
use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
};

struct Mount(PathBuf);
impl Mount {
    fn eject(&self) -> Result<()> {
        execute(Command::new("diskutil").arg("eject").arg(&self.0))
    }
    fn inspect(&self, app: &App) -> Result<()> {
        let info = output(
            Command::new("diskutil")
                .args(["info", "-plist"])
                .arg(&self.0),
        )?;
        let mut plist = tempfile::NamedTempFile::new()?;
        std::io::Write::write_all(&mut plist, info.as_bytes())?;
        let name = output(
            Command::new("plutil")
                .args(["-extract", "VolumeName", "raw", "-o", "-"])
                .arg(plist.path()),
        )?;
        if name != app.identity.product_name {
            return Err(format!("Unexpected volume name {name}").into());
        }
        if fs::read_link(self.0.join("Applications"))? != Path::new("/Applications") {
            return Err("Invalid Applications symlink".into());
        }
        app.verify(&self.0.join(app.filename()))
    }
}
impl Drop for Mount {
    fn drop(&mut self) {
        if self.0.exists() {
            if let Err(e) = self.eject() {
                eprintln!("Failed to eject {}: {e}", self.0.display());
            }
        }
    }
}

pub(super) fn create(app: &App, path: &Path, dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    let temp = tempfile::tempdir_in(dir)?;
    let stage = temp.path().join("stage");
    fs::create_dir(&stage)?;
    execute(
        Command::new("ditto")
            .arg(path)
            .arg(stage.join(app.filename())),
    )?;
    symlink("/Applications", stage.join("Applications"))?;
    let name = &app.identity.product_name;
    let image = temp.path().join("image.dmg");
    execute(
        Command::new("diskutil")
            .args([
                "image",
                "create",
                "from",
                "--format",
                "ULFO",
                "--volumeName",
                name,
            ])
            .arg(stage)
            .arg(&image),
    )?;
    execute(Command::new("hdiutil").arg("verify").arg(&image))?;
    let mount = temp.path().join("mount");
    fs::create_dir_all(&mount)?;
    output(
        Command::new("diskutil")
            .args([
                "image",
                "attach",
                "--readOnly",
                "--nobrowse",
                "--plist",
                "--mountPoint",
            ])
            .arg(&mount)
            .arg(&image),
    )?;
    let mounted = Mount(mount);
    mounted.inspect(app)?;
    mounted.eject()?;
    drop(mounted);
    let dest = dir.join(format!("{name}_{}_aarch64.dmg", app.version));
    #[expect(
        clippy::disallowed_methods,
        reason = "Atomically promote only the verified generated DMG on its own filesystem"
    )]
    fs::rename(image, &dest)?;
    println!("Verified {}", dest.display());
    Ok(())
}
