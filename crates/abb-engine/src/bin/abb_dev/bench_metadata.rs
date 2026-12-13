use std::fs;
use std::path::{Path, PathBuf};

use abb_media_pipeline::metadata::{digest_media_data, MediaDataDigest, TopLevelBox};
use serde::Serialize;

#[path = "bench_child.rs"]
mod child;
pub(crate) use child::ChildRun;
use child::{metadata_stages, SaveRequest, StageTiming};

pub(crate) const USAGE: &str = "\
Usage: abb-dev bench-metadata [<file>...] [options]

Times metadata saves through 'abb-dev --save' in a fresh process per run, on
temporary copies; the files given are only read. Each file gets one cold run
and then --runs warm runs in each target folder. Every run must exit cleanly,
write metadata, and keep each mdat payload byte-identical, or the bench fails.
With no file, it uses the repository's untagged.m4b fixture.

  --runs <n>          Warm runs per file and folder (default 3).
  --target-dir <dir>  Folder that holds the copies, such as a local disk or
                      an SMB mount. Repeatable; default: the temp folder.
  --edit <mode>       same-size, grow, or clear (default grow). clear needs
                      a source that has a description, genre, or narrator.
  --json              Print every run as JSON.
";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum EditMode {
    SameSize,
    Grow,
    Clear,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Options {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) runs: usize,
    pub(crate) target_dirs: Vec<PathBuf>,
    pub(crate) edit: EditMode,
    pub(crate) json: bool,
}

fn edit_mode(name: &str) -> Result<EditMode, String> {
    match name {
        "same-size" => Ok(EditMode::SameSize),
        "grow" => Ok(EditMode::Grow),
        "clear" => Ok(EditMode::Clear),
        other => Err(format!("unknown edit mode '{other}'")),
    }
}

pub(crate) fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        files: Vec::new(),
        runs: 3,
        target_dirs: Vec::new(),
        edit: EditMode::Grow,
        json: false,
    };
    while let Some(arg) = args.next() {
        let mut value = |flag: &str| args.next().ok_or_else(|| format!("{flag} needs a value"));
        match arg.as_str() {
            "--runs" => {
                let runs = value("--runs")?;
                options.runs = runs
                    .parse()
                    .ok()
                    .filter(|runs| *runs > 0)
                    .ok_or_else(|| format!("bad run count '{runs}'"))?;
            }
            "--target-dir" => options.target_dirs.push(value("--target-dir")?.into()),
            "--edit" => options.edit = edit_mode(&value("--edit")?)?,
            "--json" => options.json = true,
            flag if flag.starts_with("--") => return Err(format!("unknown option '{flag}'")),
            _ => options.files.push(arg.into()),
        }
    }
    if options.files.is_empty() {
        options.files.push(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../abb-media-pipeline/tests/support/untagged.m4b"),
        );
    }
    if options.target_dirs.is_empty() {
        options.target_dirs.push(std::env::temp_dir());
    }
    Ok(options)
}

pub(crate) fn edit_args(mode: EditMode, iteration: usize) -> Vec<String> {
    let set = |edit: String| ["--set".to_string(), edit];
    match mode {
        EditMode::SameSize => set(format!("title=BenchSameSize{iteration:04}")).to_vec(),
        EditMode::Grow => [
            set(format!("title=Bench Title Iteration {iteration} Extended")),
            set(format!("description={}", "Bench growth text. ".repeat(400))),
        ]
        .concat(),
        EditMode::Clear => ["description=", "genre=", "narrator="]
            .into_iter()
            .flat_map(|edit| set(edit.to_string()))
            .collect(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RunKind {
    Cold,
    Warm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum AudioCheck {
    Unchanged,
    Changed {
        before: Vec<String>,
        after: Vec<String>,
    },
    Unreadable {
        error: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct RunRecord {
    pub(crate) location: String,
    pub(crate) file: String,
    pub(crate) file_bytes: u64,
    pub(crate) run_kind: RunKind,
    pub(crate) iteration: usize,
    pub(crate) exit_code: Option<i32>,
    pub(crate) wall_ms: u64,
    pub(crate) max_rss_mb: Option<f64>,
    pub(crate) layout_before: String,
    pub(crate) layout_after: String,
    pub(crate) free_bytes_before: u64,
    pub(crate) free_bytes_after: u64,
    pub(crate) audio: AudioCheck,
    pub(crate) stages: Vec<StageTiming>,
}

pub(crate) fn layout(boxes: &[TopLevelBox]) -> &'static str {
    let position = |fourcc: &str| boxes.iter().position(|head| head.fourcc == fourcc);
    match (position("moov"), position("mdat")) {
        (None, _) => "no_moov",
        (Some(moov), _) if moov + 1 == boxes.len() => "moov_end",
        (Some(moov), Some(mdat)) if moov < mdat => "moov_front",
        (Some(_), _) => "moov_mid",
    }
}

fn free_bytes(boxes: &[TopLevelBox]) -> u64 {
    boxes
        .iter()
        .filter(|head| head.fourcc == "free" || head.fourcc == "skip")
        .map(|head| head.size)
        .sum()
}

pub(crate) fn audio_check(
    before: &MediaDataDigest,
    after: Result<&MediaDataDigest, String>,
) -> AudioCheck {
    match after {
        Err(error) => AudioCheck::Unreadable { error },
        Ok(after) if after.mdat_sha256 == before.mdat_sha256 => AudioCheck::Unchanged,
        Ok(after) => AudioCheck::Changed {
            before: before.mdat_sha256.clone(),
            after: after.mdat_sha256.clone(),
        },
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(parent: &Path) -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let dir = parent.join(format!(".abb-bench-{}-{nanos}", std::process::id()));
        fs::create_dir(&dir)
            .map_err(|error| format!("could not make {}: {error}", dir.display()))?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("abb-dev: could not remove {}: {error}", self.0.display());
        }
    }
}

pub(crate) type Saver<'a> = dyn Fn(&SaveRequest<'_>) -> Result<ChildRun, String> + 'a;

struct Run<'a> {
    location: &'a Path,
    source: &'a Path,
    iteration: usize,
    edit: EditMode,
}

fn bench_once(scratch: &Path, run: &Run<'_>, save: &Saver<'_>) -> Result<RunRecord, String> {
    let name = run
        .source
        .file_name()
        .ok_or_else(|| format!("{} names no file", run.source.display()))?
        .to_string_lossy()
        .into_owned();
    let copy = scratch.join(format!("{}-{name}", run.iteration));
    let state_dir = scratch.join(format!("state-{}", run.iteration));
    let file_bytes = fs::copy(run.source, &copy)
        .map_err(|error| format!("could not copy {}: {error}", run.source.display()))?;
    let before = digest_media_data(&copy).map_err(|error| {
        format!(
            "{}: no baseline mdat digest, so the bench cannot prove the audio survives: {error}",
            run.source.display()
        )
    })?;
    let edits = edit_args(run.edit, run.iteration);
    let child = save(&SaveRequest {
        copy: &copy,
        edits: &edits,
        state_dir: &state_dir,
    })?;
    let after = digest_media_data(&copy).map_err(|error| error.to_string());
    let after_boxes = after.as_ref().map_or(&[][..], |digest| &digest.boxes);
    let record = RunRecord {
        location: run.location.display().to_string(),
        file: name,
        file_bytes,
        run_kind: if run.iteration == 0 {
            RunKind::Cold
        } else {
            RunKind::Warm
        },
        iteration: run.iteration,
        exit_code: child.exit_code,
        wall_ms: u64::try_from(child.wall.as_millis()).unwrap_or(u64::MAX),
        max_rss_mb: child
            .max_rss_bytes
            .map(|bytes| (bytes as f64 / 1_048_576.0 * 10.0).round() / 10.0),
        layout_before: layout(&before.boxes).to_string(),
        layout_after: layout(after_boxes).to_string(),
        free_bytes_before: free_bytes(&before.boxes),
        free_bytes_after: free_bytes(after_boxes),
        audio: audio_check(&before, after.as_ref().map_err(Clone::clone)),
        stages: metadata_stages(&child.stderr),
    };
    for (path, removed) in [
        (&copy, fs::remove_file(&copy)),
        (&state_dir, fs::remove_dir_all(&state_dir)),
    ] {
        let missing = |error: &std::io::Error| error.kind() == std::io::ErrorKind::NotFound;
        if let Err(error) =
            removed.or_else(|error| if missing(&error) { Ok(()) } else { Err(error) })
        {
            eprintln!("abb-dev: could not remove {}: {error}", path.display());
        }
    }
    Ok(record)
}

pub(crate) fn bench(options: &Options, save: &Saver<'_>) -> Result<Vec<RunRecord>, String> {
    let mut records = Vec::new();
    for location in &options.target_dirs {
        let scratch = Scratch::new(location)?;
        for source in &options.files {
            for iteration in 0..=options.runs {
                let run = Run {
                    location,
                    source,
                    iteration,
                    edit: options.edit,
                };
                records.push(bench_once(&scratch.0, &run, save)?);
            }
        }
    }
    Ok(records)
}

pub(crate) fn failures(records: &[RunRecord]) -> Vec<String> {
    records
        .iter()
        .flat_map(|record| {
            let run = format!(
                "{} {} {:?}#{}",
                record.location, record.file, record.run_kind, record.iteration
            );
            let wrote = record
                .stages
                .iter()
                .any(|stage| stage.stage == "metadata_replace" && stage.status == "ok");
            [
                (record.exit_code != Some(0))
                    .then(|| format!("{run}: abb-dev exited {:?}", record.exit_code)),
                (record.audio != AudioCheck::Unchanged)
                    .then(|| format!("{run}: mdat audio check {:?}", record.audio)),
                (!wrote).then(|| format!("{run}: no finished metadata_replace was logged")),
            ]
        })
        .flatten()
        .collect()
}

fn stage_summary(stages: &[StageTiming]) -> String {
    stages
        .iter()
        .map(|stage| {
            let name = stage.stage.trim_start_matches("metadata_");
            let strategy = stage
                .fields
                .get("strategy")
                .map(|strategy| format!("({strategy})"))
                .unwrap_or_default();
            let elapsed = stage
                .elapsed_ms
                .map_or_else(|| "?".to_string(), |ms| ms.to_string());
            format!("{name}{strategy}={elapsed}ms")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn print_summary(records: &[RunRecord]) {
    for record in records {
        let rss = record
            .max_rss_mb
            .map_or_else(|| "-".to_string(), |mb| format!("{mb}MB"));
        let audio = match &record.audio {
            AudioCheck::Unchanged => "ok",
            AudioCheck::Changed { .. } => "MISMATCH",
            AudioCheck::Unreadable { .. } => "UNREADABLE",
        };
        println!(
            "{}\t{} ({:.1}MB)\t{:?}#{}\texit={:?}\twall={}ms\trss={rss}\tlayout={}->{}\taudio={audio}\t{}",
            record.location,
            record.file,
            record.file_bytes as f64 / 1_048_576.0,
            record.run_kind,
            record.iteration,
            record.exit_code,
            record.wall_ms,
            record.layout_before,
            record.layout_after,
            stage_summary(&record.stages)
        );
    }
}

pub(crate) fn run(options: &Options) -> Result<(), String> {
    let abb_dev = std::env::current_exe()
        .map_err(|error| format!("could not find the abb-dev executable: {error}"))?;
    if !child::rss_available() {
        eprintln!("abb-dev: peak memory is unavailable because /usr/bin/time is missing");
    }
    let records = bench(options, &|request| child::save_in_child(&abb_dev, request))?;
    if options.json {
        let json = serde_json::to_string_pretty(&records)
            .map_err(|error| format!("could not print the runs: {error}"))?;
        println!("{json}");
    } else {
        print_summary(&records);
    }
    let failed = failures(&records);
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("\n"))
    }
}

#[cfg(test)]
#[path = "bench_metadata_tests.rs"]
mod tests;
