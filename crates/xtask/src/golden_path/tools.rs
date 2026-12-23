use std::{
    cell::OnceCell,
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::Deserialize;
use tempfile::TempDir;
use walkdir::WalkDir;

use crate::Result;

pub(super) struct Harness {
    pub root: PathBuf,
    pub env: Vec<(OsString, OsString)>,
    pub evidence: PathBuf,
    pub state: TempDir,
    pub inputs: TempDir,
    abb_dev: OnceCell<PathBuf>,
}

pub(super) enum Capture<'a> {
    Combined(&'a Path),
    Stdout(&'a Path, &'a File),
    Log(&'a File),
}

impl Harness {
    pub fn new(root: &Path, env: Vec<(OsString, OsString)>, evidence: PathBuf) -> Result<Self> {
        Ok(Self {
            root: root.to_path_buf(),
            env,
            evidence,
            state: tempfile::Builder::new()
                .prefix("abb-verify-state.")
                .tempdir()?,
            inputs: tempfile::Builder::new()
                .prefix("abb-verify-in.")
                .tempdir()?,
            abb_dev: OnceCell::new(),
        })
    }

    pub fn command(&self, program: &str) -> Command {
        let mut cmd = Command::new(self.resolve(program));
        cmd.envs(self.env.iter().map(|(k, v)| (k, v)));
        cmd
    }

    fn resolve(&self, program: &str) -> PathBuf {
        let path = self
            .env
            .iter()
            .find(|(key, _)| key == "PATH")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        std::env::split_paths(&path)
            .map(|dir| dir.join(program))
            .find(|candidate| candidate.is_file())
            .unwrap_or_else(|| program.into())
    }

    pub fn evidence(&self, name: &str) -> PathBuf {
        self.evidence.join(name)
    }

    fn abb_dev_binary(&self) -> Result<&PathBuf> {
        if let Some(path) = self.abb_dev.get() {
            return Ok(path);
        }
        let mut cargo = self.command("cargo");
        cargo.current_dir(&self.root).args([
            "build",
            "--locked",
            "-p",
            "abb-engine",
            "--bin",
            "abb-dev",
        ]);
        crate::execute(&mut cargo)?;
        let target = self
            .env
            .iter()
            .find(|(key, _)| key == "CARGO_TARGET_DIR")
            .map_or_else(|| self.root.join("target"), |(_, v)| self.root.join(v));
        Ok(self.abb_dev.get_or_init(|| target.join("debug/abb-dev")))
    }

    pub fn abb_dev(&self, state: Option<&str>, args: &[OsString], capture: Capture) -> Result<()> {
        let mut cmd = Command::new(self.abb_dev_binary()?);
        cmd.envs(self.env.iter().map(|(k, v)| (k, v)));
        if let Some(name) = state {
            cmd.arg("--state-dir").arg(self.state.path().join(name));
        }
        cmd.args(args);
        run_captured(&mut cmd, capture)
    }

    pub fn reimports(&self, state: &str, file: &Path, log: &File) -> Result<bool> {
        let evidence = self.evidence(&format!("{state}.txt"));
        self.abb_dev(
            Some(state),
            &[file.as_os_str().to_owned()],
            Capture::Stdout(&evidence, log),
        )?;
        Ok(all_titles_ready(&fs::read_to_string(&evidence)?))
    }
}

pub(super) fn all_titles_ready(session: &str) -> bool {
    let mut lines = session
        .lines()
        .skip_while(|line| !line.starts_with("Titles: "));
    let count = lines
        .next()
        .and_then(|line| line.strip_prefix("Titles: ")?.parse::<usize>().ok())
        .unwrap_or_default();
    let titles: Vec<&str> = lines.take(count).collect();
    count > 0 && titles.len() == count && titles.iter().all(|line| !line.ends_with("  [invalid]"))
}

pub(super) fn run_captured(cmd: &mut Command, capture: Capture) -> Result<()> {
    let (stdout, stderr) = match capture {
        Capture::Combined(path) => {
            let file = File::create(path)?;
            (file.try_clone()?, file)
        }
        Capture::Stdout(path, log) => (File::create(path)?, log.try_clone()?),
        Capture::Log(log) => (log.try_clone()?, log.try_clone()?),
    };
    let status = cmd
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr)
        .status()?;
    if !status.success() {
        return Err(format!("{} failed ({status})", crate::described(cmd)).into());
    }
    Ok(())
}

pub(super) fn os_args(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct Probe {
    #[serde(default)]
    pub format: ProbeFormat,
    #[serde(default)]
    pub chapters: Vec<ProbeChapter>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct ProbeFormat {
    pub duration: Option<String>,
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct ProbeChapter {
    pub start_time: String,
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
}

impl Probe {
    pub fn parse(json: &str) -> Result<Self> {
        Ok(serde_json::from_str(json)?)
    }

    pub fn duration(&self) -> Result<f64> {
        Ok(self
            .format
            .duration
            .as_deref()
            .ok_or("ffprobe reported no duration")?
            .parse()?)
    }

    pub fn tag(&self, key: &str) -> Option<&str> {
        self.format
            .tags
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.as_str())
    }
}

pub(super) fn probe(harness: &Harness, file: &Path) -> Result<Probe> {
    let out = harness
        .command("ffprobe")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-show_format",
            "-show_chapters",
        ])
        .args(["-of", "json"])
        .arg(file)
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "ffprobe {} failed: {}",
            file.display(),
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Probe::parse(&String::from_utf8(out.stdout)?)
}

pub(super) fn within_tolerance(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

pub(super) fn one_m4b(dir: &Path) -> Result<PathBuf> {
    let found = m4b_files(dir)?;
    match found.as_slice() {
        [only] => Ok(only.clone()),
        _ => Err(format!("expected one m4b in {}, found: {found:?}", dir.display()).into()),
    }
}

pub(super) fn m4b_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in WalkDir::new(dir).sort_by_file_name() {
        let entry = entry?;
        if entry.file_type().is_file() && entry.path().extension().is_some_and(|e| e == "m4b") {
            found.push(entry.into_path());
        }
    }
    Ok(found)
}

pub(super) fn ensure(condition: bool, message: impl FnOnce() -> String) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(message().into())
    }
}

pub(super) fn write(path: &Path, text: &str) -> Result<()> {
    fs::write(path, text)?;
    Ok(())
}
