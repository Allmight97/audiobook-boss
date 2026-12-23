use std::{env, path::Path, process::Command};

use crate::Result;

pub fn setup_env(root: &Path) -> Result<Vec<(String, String)>> {
    let out = Command::new("bash")
        .current_dir(root)
        .args([
            "-c",
            "exports=\"$(bash scripts/setup.sh --print-env)\" && eval \"$exports\" && env -0",
        ])
        .output()
        .map_err(|e| format!("bash scripts/setup.sh --print-env: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "bash scripts/setup.sh --print-env failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )
        .into());
    }
    Ok(out
        .stdout
        .split(|b| *b == 0)
        .filter_map(|entry| {
            let entry = String::from_utf8_lossy(entry);
            let (key, value) = entry.split_once('=')?;
            let changed = env::var(key).ok().as_deref() != Some(value);
            changed.then(|| (key.to_owned(), value.to_owned()))
        })
        .filter(|(key, _)| key == "PATH" || key == "PKG_CONFIG_PATH" || key.starts_with("ABB_"))
        .collect())
}

pub fn apply_setup_env(root: &Path) -> Result<()> {
    for (key, value) in setup_env(root)? {
        env::set_var(key, value);
    }
    Ok(())
}
