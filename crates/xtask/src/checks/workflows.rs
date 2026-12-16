use std::{path::Path, process::Command};

use crate::{execute, Result};

const TOOLS: &[(&str, &[&str])] = &[
    ("actionlint", &[]),
    ("zizmor", &["--offline", ".github/workflows"]),
];

pub fn run(root: &Path) -> Result<()> {
    for (tool, args) in TOOLS {
        execute(Command::new(tool).current_dir(root).args(*args)).map_err(|e| {
            format!(
                "{tool}: {e}. If {tool} is missing, install it with: bash scripts/setup.sh tooling"
            )
        })?;
    }
    crate::workflow_contract::check_workflows(root)?;
    println!("[check workflows] OK");
    Ok(())
}
