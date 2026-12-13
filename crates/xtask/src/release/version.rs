use crate::{output, Result};
use std::process::Command;
use std::{fs, path::Path};
use toml_edit::{DocumentMut, Table};
const MANIFEST: &str = "crates/abb-app/Cargo.toml";
pub(crate) fn manifest(root: &Path) -> Result<String> {
    let doc: toml::Table = toml::from_str(&fs::read_to_string(root.join(MANIFEST))?)?;
    let package = doc.get("package").ok_or("Missing [package]")?;
    if package.get("name").and_then(toml::Value::as_str) != Some("abb-app") {
        return Err("Expected abb-app package".into());
    }
    Ok(package
        .get("version")
        .and_then(toml::Value::as_str)
        .ok_or("Missing abb-app version")?
        .into())
}

fn numbers(version: &str) -> Option<[u64; 3]> {
    version
        .split('.')
        .map(|part| {
            if part.is_empty()
                || !part.bytes().all(|b| b.is_ascii_digit())
                || (part.len() > 1 && part.starts_with('0'))
            {
                None
            } else {
                part.parse().ok()
            }
        })
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()
}

pub(crate) fn validate(version: &str) -> Result<()> {
    numbers(version).ok_or_else(|| format!("Expected version x.y.z, got {version}"))?;
    Ok(())
}

fn lock_app(doc: &mut DocumentMut) -> Result<&mut Table> {
    let mut apps = doc
        .get_mut("package")
        .and_then(|v| v.as_array_of_tables_mut())
        .ok_or("Missing Cargo.lock packages")?
        .iter_mut()
        .filter(|p| p.get("name").and_then(|v| v.as_str()) == Some("abb-app"));
    let app = apps.next().ok_or("Cargo.lock lacks abb-app")?;
    if apps.next().is_some() {
        return Err("Multiple abb-app packages in Cargo.lock".into());
    }
    Ok(app)
}

fn json_version(text: &str) -> Result<String> {
    let json: serde_json::Value = serde_json::from_str(text)?;
    Ok(json["version"]
        .as_str()
        .ok_or("Missing package.json version")?
        .into())
}

fn surfaces(root: &Path, change: Option<&str>) -> Result<String> {
    let current = manifest(root)?;
    let mut lock = fs::read_to_string(root.join("Cargo.lock"))?.parse::<DocumentMut>()?;
    let app = lock_app(&mut lock)?;
    let locked = app
        .get("version")
        .and_then(|v| v.as_str())
        .ok_or("Missing abb-app lock version")?;
    if change.is_none() && current != locked {
        return Err(format!("Cargo.lock has {locked}, expected {current}").into());
    }
    let mut edits = Vec::new();
    let package = root.join("package.json");
    if package.try_exists()? {
        if let Some(updated) = package_json(&package, &current, change)? {
            edits.push((package, updated));
        }
    }
    if let Some(next) = change {
        let mut doc = fs::read_to_string(root.join(MANIFEST))?.parse::<DocumentMut>()?;
        doc["package"]["version"] = toml_edit::value(next);
        app["version"] = toml_edit::value(next);
        edits.push((root.join(MANIFEST), doc.to_string()));
        edits.push((root.join("Cargo.lock"), lock.to_string()));
        for (file, text) in edits {
            fs::write(file, text)?;
        }
        return Ok(next.into());
    }
    validate(&current)?;
    Ok(current)
}

pub(super) fn bump(root: &Path, next: &str) -> Result<()> {
    validate(next)?;
    surfaces(root, Some(next))?;
    if surfaces(root, None)? != next {
        return Err("Version bump failed".into());
    }
    println!("Bumped abb-app to {next}");
    Ok(())
}

pub(super) fn notes(root: &Path, version: &str) -> Result<String> {
    let changelog = fs::read_to_string(root.join("CHANGELOG.md"))?;
    let heading = format!("## [{version}]");
    let mut lines = changelog.lines();
    let line = lines
        .find(|line| *line == heading || line.starts_with(&format!("{heading} ")))
        .ok_or_else(|| format!("CHANGELOG.md missing {heading}"))?;
    if line != heading {
        let date = line
            .strip_prefix(&format!("{heading} - "))
            .ok_or("Expected changelog date YYYY-MM-DD")?;
        if date.len() != 10
            || !date.bytes().enumerate().all(|(i, b)| {
                if i == 4 || i == 7 {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            })
        {
            return Err(format!("Invalid changelog date {date}").into());
        }
    }
    let body = lines
        .take_while(|line| !line.starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n");
    if body.trim().is_empty() {
        return Err(format!("Empty CHANGELOG.md section {heading}").into());
    }
    Ok(format!("{}\n", body.trim()))
}

pub(super) fn check(root: &Path) -> Result<String> {
    let current = surfaces(root, None)?;
    let tags = output(
        Command::new("git")
            .current_dir(root)
            .args(["tag", "--list", "v*"]),
    )?;
    let latest = tags
        .lines()
        .filter_map(|tag| numbers(tag.strip_prefix('v')?))
        .max()
        .ok_or("No stable vX.Y.Z tag. Fetch tags before checking versions")?;
    if Some(latest) != numbers(&current) {
        notes(root, &current)?;
    }
    Ok(current)
}

fn package_json(package: &Path, current: &str, change: Option<&str>) -> Result<Option<String>> {
    let text = fs::read_to_string(package)?;
    let old = json_version(&text)?;
    if let Some(next) = change {
        let (before, after) = text
            .split_once("\"version\"")
            .ok_or("Missing package.json version")?;
        let updated = format!(
            "{before}\"version\"{}",
            after.replacen(&format!("\"{old}\""), &format!("\"{next}\""), 1)
        );
        if json_version(&updated)? != next {
            return Err("Cannot update top-level package.json version".into());
        }
        return Ok(Some(updated));
    } else if old != current {
        return Err(format!("package.json has {old}, expected {current}").into());
    }
    Ok(None)
}
