mod github;
mod publish;
#[cfg(test)]
mod release_tests;
pub(crate) mod version;

use crate::{bundle::PRODUCT_NAME, Result};
use clap::{arg, ArgMatches, Command};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

pub(crate) fn cli() -> Command {
    Command::new("release")
        .subcommand_required(true)
        .subcommand(
            Command::new("version-check")
                .arg(arg!(--print "Print the checked version").conflicts_with("notes"))
                .arg(arg!(--notes "Print changelog notes")),
        )
        .subcommand(Command::new("bump").arg(arg!(<VERSION>)))
        .subcommand(
            Command::new("stage-dmg")
                .arg(
                    arg!(--version <VERSION>)
                        .required_unless_present("tag")
                        .conflicts_with("tag"),
                )
                .arg(arg!(--tag <TAG>))
                .arg(arg!(--stage <DIR>)),
        )
        .subcommand(Command::new("plan"))
        .subcommand(Command::new("create").arg(arg!(<DIR>)))
}

pub(crate) fn run(root: &Path, args: &ArgMatches) -> Result<()> {
    match args.subcommand() {
        Some(("version-check", m)) => {
            let v = version::check(root)?;
            if m.get_flag("print") {
                println!("{v}");
            }
            if m.get_flag("notes") {
                print!("{}", version::notes(root, &v)?);
            }
            Ok(())
        }
        Some(("bump", m)) => version::bump(
            root,
            m.get_one::<String>("VERSION").ok_or("Missing version")?,
        ),
        Some(("stage-dmg", m)) => {
            let v = match m.get_one::<String>("tag") {
                Some(tag) => tag.strip_prefix('v').ok_or("Expected vX.Y.Z tag")?,
                None => m.get_one::<String>("version").ok_or("Missing version")?,
            };
            stage(root, v, m.get_one::<String>("stage").map(Path::new))
        }
        Some(("plan", _)) => github::run(root, None),
        Some(("create", m)) => github::run(
            root,
            Some(Path::new(
                m.get_one::<String>("DIR").ok_or("Missing directory")?,
            )),
        ),
        _ => Err("Missing release subcommand".into()),
    }
}

fn asset_name(version: &str) -> String {
    format!("{PRODUCT_NAME}_{version}_aarch64.dmg").replace(' ', ".")
}

fn digest(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut buffer = [0; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hex::encode(hash.finalize()))
}

fn stage(root: &Path, version: &str, stage: Option<&Path>) -> Result<()> {
    version::validate(version)?;
    let dir = root.join("target/release/bundle/dmg");
    let prefix = format!("{PRODUCT_NAME}_{version}_");
    let source = dir.join(format!("{prefix}aarch64.dmg"));
    let entries = fs::read_dir(&dir)?.collect::<std::io::Result<Vec<_>>>()?;
    if !source.is_file()
        || entries
            .iter()
            .filter(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                name.starts_with(&prefix) && name.ends_with(".dmg")
            })
            .count()
            != 1
    {
        return Err(format!(
            "Expected exactly one arm64 DMG for {version} in {}",
            dir.display()
        )
        .into());
    }
    let asset = asset_name(version);
    let path = if let Some(dest) = stage {
        fs::create_dir_all(dest)?;
        let file = dest.join(&asset);
        fs::copy(source, &file)?;
        file
    } else {
        source
    };
    let sha = digest(&path)?;
    if let Some(dest) = stage {
        fs::write(
            dest.join(format!("{asset}.sha256")),
            format!("{sha}  {asset}\n"),
        )?;
    }
    println!("asset={asset}\nsha256={sha}\npath={}", path.display());
    Ok(())
}
