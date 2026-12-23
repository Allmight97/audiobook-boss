mod corpus;
mod gui_smoke;
mod synthetic;
#[cfg(test)]
#[path = "golden_path_tests.rs"]
mod tests;
mod tools;

use std::{
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use clap::{arg, ArgMatches, Command as Cli};

use crate::{output, Result};
use tools::Harness;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Feature {
    Synthetic,
    Corpus,
    GuiSmoke,
}

impl Feature {
    fn name(self) -> &'static str {
        match self {
            Self::Synthetic => "synthetic",
            Self::Corpus => "corpus",
            Self::GuiSmoke => "gui-smoke",
        }
    }

    fn parse(name: &str) -> Result<Self> {
        match name {
            "synthetic" => Ok(Self::Synthetic),
            "corpus" => Ok(Self::Corpus),
            "gui-smoke" => Ok(Self::GuiSmoke),
            other => Err(format!("unknown golden-path feature: {other}").into()),
        }
    }
}

pub(super) fn selected_features(
    named: &[String],
    corpus_dir: Option<&OsString>,
) -> Result<Vec<Feature>> {
    if !named.is_empty() {
        return named.iter().map(|name| Feature::parse(name)).collect();
    }
    if corpus_dir.is_some_and(|dir| !dir.is_empty()) {
        return Ok(vec![Feature::Corpus]);
    }
    Ok(vec![Feature::Synthetic])
}

pub(super) fn utc_stamp(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or_default();
    let rest = seconds % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

fn setup_env(root: &Path) -> Result<Vec<(OsString, OsString)>> {
    let script = root.join("scripts/setup.sh");
    let dump = output(
        Command::new("bash")
            .arg("-c")
            .arg(r#"exports="$("$1" --print-env)" && eval "$exports" && env -0"#)
            .arg("bash")
            .arg(script),
    )?;
    Ok(dump
        .split('\0')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| (key.into(), value.into()))
        .collect())
}

pub fn cli() -> Cli {
    Cli::new("golden-path")
        .about("Run end-to-end Golden Path checks; with no feature runs synthetic, or corpus when ABB_CORPUS_DIR is set")
        .arg(
            arg!([FEATURE] ... "synthetic, corpus (needs ABB_CORPUS_DIR), or gui-smoke (macOS)")
                .value_parser(["synthetic", "corpus", "gui-smoke"]),
        )
}

fn run_feature(harness: &Harness, feature: Feature, log: &mut File) -> Result<()> {
    match feature {
        Feature::Synthetic => synthetic::run(harness, log),
        Feature::Corpus => corpus::run(harness, log),
        Feature::GuiSmoke => gui_smoke::run(harness, log),
    }
}

pub fn run(root: &Path, matches: &ArgMatches) -> Result<()> {
    let named: Vec<String> = matches
        .get_many::<String>("FEATURE")
        .map(|values| values.cloned().collect())
        .unwrap_or_default();
    let features = selected_features(&named, env::var_os("ABB_CORPUS_DIR").as_ref())?;
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let evidence = root.join(".logs/verify").join(utc_stamp(seconds));
    fs::create_dir_all(&evidence)?;
    let harness = Harness::new(root, setup_env(root)?, evidence.clone())?;
    let mut summary = OpenOptions::new()
        .create(true)
        .append(true)
        .open(evidence.join("summary.txt"))?;
    let mut failed = false;
    for feature in features {
        let log_path: PathBuf = evidence.join(format!("{}.log", feature.name()));
        let mut log = File::create(&log_path)?;
        let line = match run_feature(&harness, feature, &mut log) {
            Ok(()) => format!("PASS {}", feature.name()),
            Err(error) => {
                writeln!(log, "FAIL: {error}")?;
                failed = true;
                format!("FAIL {} (log: {})", feature.name(), log_path.display())
            }
        };
        println!("{line}");
        writeln!(summary, "{line}")?;
    }
    if failed {
        return Err(format!("golden path failed; evidence in {}", evidence.display()).into());
    }
    println!("evidence: {}", evidence.display());
    Ok(())
}
