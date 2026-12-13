use super::{
    identity::{launch_identity, LaunchIdentity},
    revision,
};
use crate::{execute, output, release::version, Result};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::Path,
    process::Command,
};
use walkdir::WalkDir;

const LICENSE_RESOURCES: [(&str, &str); 6] = [
    ("vendor/faac-sys/upstream/COPYING", "FAAC-LGPL-2.1.txt"),
    ("vendor/faac-sys/ABB-PROVENANCE.md", "FAAC-source.md"),
    (
        "vendor/ffmpeg-sys-next-9.0.1/COPYING.LGPLv2.1",
        "FFmpeg-LGPL-2.1.txt",
    ),
    (
        "vendor/ffmpeg-sys-next-9.0.1/ABB-PROVENANCE.md",
        "FFmpeg-source.md",
    ),
    ("vendor/opus/COPYING", "Opus-BSD.txt"),
    ("vendor/opus/ABB-PROVENANCE.md", "Opus-source.md"),
];

pub(super) struct App<'a> {
    root: &'a Path,
    pub identity: LaunchIdentity,
    pub version: String,
}
impl<'a> App<'a> {
    pub fn new(root: &'a Path, debug: bool) -> Result<Self> {
        let version = version::manifest(root)?;
        version::validate(&version)?;
        Ok(Self {
            root,
            identity: launch_identity(debug, &root.canonicalize()?, None),
            version,
        })
    }
    pub fn filename(&self) -> String {
        format!("{}.app", self.identity.product_name)
    }
    pub fn plist(&self, template: &str) -> Result<String> {
        let name = &self.identity.product_name;
        let fields = [
            ("CFBundleDevelopmentRegion", "en"),
            ("CFBundleDisplayName", name),
            ("CFBundleExecutable", "abb-app"),
            ("CFBundleIconFile", "icon.icns"),
            ("CFBundleIdentifier", &self.identity.identifier),
            ("CFBundleInfoDictionaryVersion", "6.0"),
            ("CFBundleName", name),
            ("CFBundlePackageType", "APPL"),
            ("CFBundleShortVersionString", &self.version),
            ("CFBundleVersion", &self.version),
            ("LSApplicationCategoryType", "public.app-category.utilities"),
            ("LSMinimumSystemVersion", "13.0"),
            ("NSHighResolutionCapable", "true"),
        ];
        let (before, after) = template
            .split_once("<dict>")
            .ok_or("Info.plist lacks a dictionary")?;
        let mut xml = format!("{before}<dict>");
        for (key, value) in fields {
            if template
                .split("<key>")
                .skip(1)
                .any(|s| s.split_once("</key>").is_some_and(|(k, _)| k.trim() == key))
            {
                return Err(format!("Info.plist already defines build-owned key {key}").into());
            }
            let escaped = value
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;");
            let element = if key == "NSHighResolutionCapable" {
                "<true/>".into()
            } else {
                format!("<string>{escaped}</string>")
            };
            xml.push_str(&format!("\n\t<key>{key}</key>\n\t{element}"));
        }
        xml.push_str(after);
        Ok(xml)
    }
    fn render(&self) -> Result<String> {
        self.plist(&fs::read_to_string(
            self.root.join("crates/abb-app/Info.plist"),
        )?)
    }
    pub fn assemble(&self, path: &Path, binary: &Path) -> Result<()> {
        let contents = path.join("Contents");
        let resources = contents.join("Resources");
        fs::create_dir_all(resources.join("licenses"))?;
        fs::create_dir_all(contents.join("MacOS"))?;
        let executable = contents.join("MacOS/abb-app");
        fs::copy(binary, &executable).map_err(|e| format!("Copy {}: {e}", binary.display()))?;
        fs::set_permissions(executable, fs::Permissions::from_mode(0o755))?;
        fs::copy(
            self.root.join("crates/abb-app/icons/icon.icns"),
            resources.join("icon.icns"),
        )?;
        for (source, file) in LICENSE_RESOURCES {
            fs::copy(
                self.root.join(source),
                resources.join("licenses").join(file),
            )?;
        }
        fs::write(contents.join("Info.plist"), self.render()?)?;
        fs::write(contents.join("PkgInfo"), "APPL????")?;
        Ok(())
    }
    pub fn verify(&self, path: &Path) -> Result<()> {
        let contents = path.join("Contents");
        let plist = contents.join("Info.plist");
        execute(Command::new("plutil").arg("-lint").arg(&plist))?;
        if fs::read_to_string(plist)? != self.render()? {
            return Err("Unexpected Info.plist contents".into());
        }
        let exe = contents.join("MacOS/abb-app");
        let entries = fs::read_dir(contents.join("MacOS"))?.collect::<std::io::Result<Vec<_>>>()?;
        if entries.len() != 1 || !exe.symlink_metadata()?.is_file() {
            return Err("Expected only abb-app in Contents/MacOS".into());
        }
        if output(Command::new("lipo").arg("-archs").arg(&exe))? != "arm64" {
            return Err("Expected arm64 only".into());
        }
        let links = output(Command::new("otool").arg("-L").arg(&exe))?;
        for line in links.lines().skip(1).map(str::trim) {
            if !line.starts_with("/System/Library/") && !line.starts_with("/usr/lib/") {
                return Err(format!("External library: {line}").into());
            }
        }
        execute(
            Command::new("codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(path),
        )?;
        licenses(self.root, path)
    }
}

pub(super) fn licenses(root: &Path, path: &Path) -> Result<()> {
    let dir = path.join("Contents/Resources/licenses");
    for (source, file) in LICENSE_RESOURCES {
        let shipped = dir.join(file);
        if !shipped.symlink_metadata().is_ok_and(|m| m.is_file())
            || fs::read(&shipped)? != fs::read(root.join(source))?
        {
            return Err(format!("{} missing or differs from {source}", shipped.display()).into());
        }
    }
    let pin = fs::read_to_string(root.join("vendor/ffmpeg-sys-next-9.0.1/ffmpeg-revision"))?;
    if pin.trim().is_empty()
        || !fs::read_to_string(dir.join("FFmpeg-source.md"))?.contains(pin.trim())
    {
        return Err("FFmpeg notice lacks pinned revision".into());
    }
    if !fs::read_to_string(dir.join("Opus-source.md"))?.contains("https://github.com/xiph/opus") {
        return Err("Opus source notice lacks upstream URL".into());
    }
    println!("Verified six license resources in {}", path.display());
    Ok(())
}

pub(super) fn archive(root: &Path) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let copy = temp.path();
    for entry in WalkDir::new(root).into_iter().filter_entry(|e| {
        !matches!(
            e.file_name().to_str(),
            Some(
                ".git"
                    | "target"
                    | "node_modules"
                    | ".logs"
                    | ".agents"
                    | ".claude"
                    | ".cursor"
                    | ".vscode"
            )
        )
    }) {
        let entry = entry?;
        let dest = copy.join(entry.path().strip_prefix(root)?);
        if entry.file_type().is_dir() {
            fs::create_dir_all(dest)?;
        } else if entry.file_type().is_file() {
            fs::copy(entry.path(), dest)?;
        }
    }
    if root.join("node_modules").is_dir() {
        symlink(root.join("node_modules"), copy.join("node_modules"))?;
    }
    execute(
        Command::new("bash")
            .current_dir(copy)
            .args(["scripts/setup.sh", "--check"]),
    )?;
    if revision(copy)? != "archive" {
        return Err("Archive unexpectedly has a Git revision".into());
    }
    let app = App::new(copy, false)?;
    let path = copy.join(app.filename());
    app.assemble(&path, &std::env::current_exe()?)?;
    licenses(copy, &path)?;
    execute(
        Command::new("plutil")
            .arg("-lint")
            .arg(path.join("Contents/Info.plist")),
    )
}
