use std::{collections::BTreeSet, fs, path::Path};

use super::super::{git, Finding, Scope};
use crate::Result;

pub struct LineRecord {
    pub file: &'static str,
    pub anchor: &'static str,
    pub reason: &'static str,
}

pub const CARGO_EXACT_PIN_REASONS: &[(&str, &str)] = &[
    ("gpui", "pre-1.0 GUI runtime that breaks across minor releases and must match gpui-base; unpin when gpui 1.0 is stable"),
    ("gpui_platform", "same synchronized GPUI release family as gpui; unpin when gpui 1.0 is stable"),
];

pub const GNU_ALLOWANCES: &[LineRecord] = &[
    LineRecord {
        file: "scripts/setup.sh",
        anchor: "mapfile -t missing_packages",
        reason: "runs only inside the is_linux branch",
    },
    LineRecord {
        file: "scripts/setup.sh",
        anchor: "mapfile -t missing <",
        reason: "install_linux_packages runs only on Linux",
    },
];

pub const SILENCE_ALLOWANCES: &[LineRecord] = &[
    LineRecord {
        file: "scripts/setup.sh",
        anchor: "version=\"$(\"$@\" --version 2>/dev/null",
        reason: "no version reads as unsupported Node, which the caller reports",
    },
    LineRecord {
        file: "scripts/setup.sh",
        anchor: "brew --prefix ffmpeg 2>/dev/null)\" || return 1",
        reason: "brew errors when ffmpeg is absent; absent is the answer",
    },
    LineRecord {
        file: "scripts/setup.sh",
        anchor: "config --local --get core.hooksPath || true",
        reason: "an unset key exits 1 and means not installed",
    },
    LineRecord {
        file: "scripts/setup.sh",
        anchor: "dpkg-query -W -f='${Status}'",
        reason: "an unknown package exits nonzero and means install it",
    },
    LineRecord {
        file: "scripts/setup.sh",
        anchor: "command -v ffmpeg:",
        reason: "diagnostic line; \"missing\" is the answer",
    },
    LineRecord {
        file: "scripts/setup.sh",
        anchor: "command -v ffprobe:",
        reason: "diagnostic line; \"missing\" is the answer",
    },
    LineRecord {
        file: "scripts/setup.sh",
        anchor: "brew --prefix ffmpeg:",
        reason: "diagnostic line; \"missing\" is the answer",
    },
    LineRecord {
        file: "scripts/setup.sh",
        anchor: "cat-file -e \"${commit}^{commit}\" 2>/dev/null",
        reason: "a missing mirror exits nonzero and means fetch it",
    },
];

pub const PERMISSION_FAKE_SITES: &[LineRecord] = &[
    LineRecord {
        file: "crates/abb-engine/src/app_settings/contract_tests.rs",
        anchor: "from_mode(0o000)",
        reason: "the test returns early when root can still read it",
    },
    LineRecord {
        file: "crates/abb-engine/tests/all_tests.rs",
        anchor: "from_mode(0o444)",
        reason: "as root, abb-dev runs as nobody, which cannot write it",
    },
];

pub const FILE_PIN_REASONS: &[LineRecord] = &[LineRecord {
    file: "rust-toolchain.toml",
    anchor: "channel = \"",
    reason: "one exact Rust release, so every agent and CI compile with the same rustc; unpin when the owner moves to a newer Rust",
}];

const TABLES: &[(&str, &[LineRecord])] = &[
    ("GNU_ALLOWANCES", GNU_ALLOWANCES),
    ("SILENCE_ALLOWANCES", SILENCE_ALLOWANCES),
    ("PERMISSION_FAKE_SITES", PERMISSION_FAKE_SITES),
    ("FILE_PIN_REASONS", FILE_PIN_REASONS),
];

const SAMPLES_DIR: &str = "crates/abb-engine/src/app_settings/saved_settings/";

pub fn recorded(records: &[LineRecord], file: &str, line: &str) -> bool {
    records
        .iter()
        .any(|record| record.file == file && line.contains(record.anchor))
}

pub fn stale_records(file: &str, text: &str, table: &str, records: &[LineRecord]) -> Vec<Finding> {
    records
        .iter()
        .filter(|record| record.file == file && !text.contains(record.anchor))
        .map(|record| {
            Finding::new(file, 1, format!(
                "`{}` no longer contains `{}`. Fix: update that anchor in {table} in crates/xtask/src/checks/mistakes/records.rs. Recorded reason: {}",
                record.file, record.anchor, record.reason
            ))
        })
        .collect()
}

pub fn stale_findings(root: &Path) -> Result<Vec<Finding>> {
    let mut findings = Vec::new();
    for (table, records) in TABLES {
        let files: BTreeSet<&str> = records.iter().map(|record| record.file).collect();
        for file in files {
            let text = fs::read_to_string(root.join(file)).unwrap_or_default();
            findings.extend(stale_records(file, &text, table, records));
        }
    }
    Ok(findings)
}

pub fn frozen_sample_findings(name_status: &str) -> Vec<Finding> {
    git::name_status(name_status)
        .into_iter()
        .filter(|change| change.status != 'A')
        .filter_map(|change| {
            let file = change.origin.as_deref().unwrap_or(&change.path);
            if !file.starts_with(SAMPLES_DIR) {
                return None;
            }
            let verb = match change.status {
                'M' => "modified",
                'D' => "deleted",
                'R' => "renamed",
                _ => "changed",
            };
            Some(Finding::new(file, 1, format!(
                "was {verb}. Samples are frozen saved-settings files from real releases. Fix: restore it and add a new sample instead, so every release's saved file keeps loading."
            )))
        })
        .collect()
}

pub fn sample_findings(root: &Path, scope: &Scope) -> Result<Vec<Finding>> {
    let diff = match scope {
        Scope::Staged => {
            let base = git::staged_base(root);
            git::text(
                root,
                &["diff", "--cached", "--find-renames", "--name-status", &base],
            )?
        }
        Scope::Against(rev) => {
            let base = git::merge_base(root, rev).map_err(|e| format!("check mistakes: {e}"))?;
            git::text(
                root,
                &["diff", "--find-renames", "--name-status", &base, "HEAD"],
            )?
        }
    };
    Ok(frozen_sample_findings(&diff))
}
