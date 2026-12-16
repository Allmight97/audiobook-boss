use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

const TIME_TOOL: &str = "/usr/bin/time";
const RSS_FLAG: &str = if cfg!(target_os = "macos") {
    "-l"
} else {
    "-v"
};

pub(crate) struct SaveRequest<'a> {
    pub(crate) copy: &'a Path,
    pub(crate) edits: &'a [String],
    pub(crate) state_dir: &'a Path,
}

pub(crate) struct ChildRun {
    pub(crate) exit_code: Option<i32>,
    pub(crate) wall: Duration,
    pub(crate) max_rss_bytes: Option<u64>,
    pub(crate) stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct StageTiming {
    pub(crate) stage: String,
    pub(crate) status: String,
    pub(crate) elapsed_ms: Option<u64>,
    pub(crate) fields: BTreeMap<String, String>,
}

pub(crate) fn rss_available() -> bool {
    Path::new(TIME_TOOL).exists()
}

pub(crate) fn save_in_child(abb_dev: &Path, request: &SaveRequest<'_>) -> Result<ChildRun, String> {
    let mut args: Vec<OsString> = vec![request.copy.into()];
    args.extend(request.edits.iter().map(OsString::from));
    args.extend(["--save".into(), "--state-dir".into()]);
    args.push(request.state_dir.into());
    let timed = rss_available();
    let mut command = if timed {
        let mut command = Command::new(TIME_TOOL);
        command.arg(RSS_FLAG).arg(abb_dev);
        command
    } else {
        Command::new(abb_dev)
    };
    command
        .args(args)
        .env("RUST_LOG", "info")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let started = Instant::now();
    let output = command
        .output()
        .map_err(|error| format!("could not start {}: {error}", abb_dev.display()))?;
    let wall = started.elapsed();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    Ok(ChildRun {
        exit_code: output.status.code(),
        wall,
        max_rss_bytes: timed.then(|| max_rss_bytes(&stderr)).flatten(),
        stderr,
    })
}

pub(crate) fn max_rss_bytes(stderr: &str) -> Option<u64> {
    stderr.lines().map(str::trim).find_map(|line| {
        if let Some(bytes) = line.strip_suffix("maximum resident set size") {
            return bytes.trim().parse().ok();
        }
        line.strip_prefix("Maximum resident set size (kbytes):")
            .and_then(|kilobytes| kilobytes.trim().parse::<u64>().ok())
            .map(|kilobytes| kilobytes * 1024)
    })
}

pub(crate) fn metadata_stages(stderr: &str) -> Vec<StageTiming> {
    stderr.lines().filter_map(stage_line).collect()
}

fn stage_line(line: &str) -> Option<StageTiming> {
    let (_, rest) = line.split_once("media_stage ")?;
    let mut fields: BTreeMap<String, String> = rest
        .split_whitespace()
        .filter_map(|token| token.split_once('='))
        .filter(|(key, value)| !key.is_empty() && !value.is_empty())
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    let stage = fields.remove("stage")?;
    let status = fields.remove("status")?;
    if status == "start" || !stage.starts_with("metadata_") {
        return None;
    }
    let elapsed_ms = fields
        .remove("elapsed_ms")
        .and_then(|elapsed| elapsed.parse().ok());
    Some(StageTiming {
        stage,
        status,
        elapsed_ms,
        fields,
    })
}
