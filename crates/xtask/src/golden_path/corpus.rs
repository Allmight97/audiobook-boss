use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::Deserialize;
use walkdir::WalkDir;

use super::tools::{one_m4b, os_args, probe, within_tolerance, Capture, Harness, Probe};
use crate::Result;

pub(super) const LENGTH_TOLERANCE_SECONDS: f64 = 0.25;
const CHAPTER_START_TOLERANCE: f64 = 0.1;
const STAMPED_TAG_KEYS: [&str; 6] = [
    "encoder",
    "major_brand",
    "minor_version",
    "compatible_brands",
    "creation_time",
    "media_type",
];
const AUDIO_EXTENSIONS: [&str; 7] = ["m4b", "m4a", "mp3", "flac", "mka", "aac", "wav"];

pub(super) fn corpus_dir(value: Option<OsString>) -> Result<PathBuf> {
    let dir = value
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or("set ABB_CORPUS_DIR to a folder of audiobooks to run the corpus feature")?;
    if !dir.is_dir() {
        return Err(format!("ABB_CORPUS_DIR is not a folder: {}", dir.display()).into());
    }
    Ok(dir)
}

pub(super) fn same_length(a: f64, b: f64) -> bool {
    within_tolerance(a, b, LENGTH_TOLERANCE_SECONDS)
}

pub(super) fn decoded_seconds(ffmpeg_stderr: &str) -> Option<f64> {
    let (_, after) = ffmpeg_stderr.rsplit_once("time=")?;
    let stamp = after.split_whitespace().next()?;
    let mut parts = stamp.split(':').map(str::parse::<f64>);
    let (hours, minutes, seconds) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    Some(hours * 3_600.0 + minutes * 60.0 + seconds)
}

pub(super) fn chapter_lines(probe: &Probe) -> Result<Vec<(f64, String)>> {
    probe
        .chapters
        .iter()
        .map(|chapter| {
            let title = chapter.tags.get("title").cloned().unwrap_or_default();
            Ok((chapter.start_time.parse()?, title))
        })
        .collect()
}

pub(super) fn same_chapters(a: &[(f64, String)], b: &[(f64, String)]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|((sa, ta), (sb, tb))| {
            within_tolerance(*sa, *sb, CHAPTER_START_TOLERANCE) && ta == tb
        })
}

pub(super) fn tag_lines(probe: &Probe) -> Vec<String> {
    let mut lines: Vec<String> = probe
        .format
        .tags
        .iter()
        .map(|(key, value)| format!("{}={value}", key.to_lowercase()))
        .collect();
    lines.sort();
    lines
}

fn key(line: &str) -> &str {
    line.split_once('=').map_or(line, |(k, _)| k)
}

fn stamped(line: &str) -> bool {
    STAMPED_TAG_KEYS.contains(&key(line))
}

pub(super) fn lost_tags(source: &[String], output: &[String]) -> Vec<String> {
    source
        .iter()
        .filter(|line| !stamped(line) && !output.iter().any(|o| key(o) == key(line)))
        .cloned()
        .collect()
}

pub(super) fn changed_tags(source: &[String], output: &[String]) -> Vec<String> {
    source
        .iter()
        .filter(|line| !stamped(line) && !output.contains(line))
        .cloned()
        .collect()
}

#[derive(Deserialize)]
struct Session {
    titles: Option<Titles>,
}
#[derive(Deserialize)]
struct Titles {
    #[serde(default)]
    titles: Vec<Title>,
}
#[derive(Deserialize)]
struct Title {
    #[serde(default)]
    sources: Vec<Source>,
}
#[derive(Deserialize)]
struct Source {
    file: SessionFile,
}
#[derive(Deserialize)]
struct SessionFile {
    status: String,
}

pub(super) fn reimports_ready(json: &str) -> Result<bool> {
    let session: Session = serde_json::from_str(json)?;
    let titles = session.titles.map(|t| t.titles).unwrap_or_default();
    let files: Vec<&SessionFile> = titles
        .iter()
        .flat_map(|title| title.sources.iter().map(|source| &source.file))
        .collect();
    Ok(!files.is_empty() && files.iter().all(|f| f.status == "ready"))
}

fn duration_of(harness: &Harness, file: &Path, probed: &Probe) -> Result<f64> {
    let raw_adts = file
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("aac"));
    if !raw_adts {
        return probed.duration();
    }
    let out = harness
        .command("ffmpeg")
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(file)
        .args(["-f", "null", "-"])
        .output()?;
    decoded_seconds(&String::from_utf8_lossy(&out.stderr)).ok_or_else(|| {
        format!(
            "ffmpeg did not report a decoded length for {}",
            file.display()
        )
        .into()
    })
}

type Listing = Vec<(PathBuf, u64, Option<SystemTime>)>;

fn listing(dir: &Path) -> Result<Listing> {
    let mut entries = Vec::new();
    for entry in WalkDir::new(dir).sort_by_file_name() {
        let entry = entry?;
        if entry.file_type().is_file() {
            let meta = entry.metadata()?;
            entries.push((entry.into_path(), meta.len(), meta.modified().ok()));
        }
    }
    Ok(entries)
}

fn audio_files(listing: &Listing) -> Vec<PathBuf> {
    listing
        .iter()
        .map(|(path, _, _)| path)
        .filter(|path| {
            path.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        })
        .cloned()
        .collect()
}

struct Book<'a> {
    harness: &'a Harness,
    log: &'a File,
    n: usize,
    copy: PathBuf,
    title: String,
    title_args: Vec<OsString>,
}

impl Book<'_> {
    fn compare(&self, label: &str, output: &Path, keep_all: bool) -> Result<bool> {
        let mut log = self.log;
        let (source, out) = (
            probe(self.harness, &self.copy)?,
            probe(self.harness, output)?,
        );
        let mut ok = true;
        if out.tag("title") != Some(self.title.as_str()) {
            writeln!(log, "FAIL {label}: title is not {}", self.title)?;
            ok = false;
        }
        let (a, b) = (
            duration_of(self.harness, &self.copy, &source)?,
            duration_of(self.harness, output, &out)?,
        );
        if !same_length(a, b) {
            writeln!(log, "FAIL {label}: length {a} -> {b}")?;
            ok = false;
        }
        if !same_chapters(&chapter_lines(&source)?, &chapter_lines(&out)?) {
            writeln!(log, "FAIL {label}: chapters differ")?;
            ok = false;
        }
        Ok(self.compare_tags(label, &source, &out, keep_all)? && ok)
    }

    fn compare_tags(
        &self,
        label: &str,
        source: &Probe,
        out: &Probe,
        keep_all: bool,
    ) -> Result<bool> {
        let mut log = self.log;
        let slug = label.replace(' ', "-");
        let (from, to) = (tag_lines(source), tag_lines(out));
        fs::write(
            self.harness.evidence(&format!("corpus-{slug}.source.tags")),
            from.join("\n"),
        )?;
        fs::write(
            self.harness.evidence(&format!("corpus-{slug}.output.tags")),
            to.join("\n"),
        )?;
        let lost = lost_tags(&from, &to);
        let changed = changed_tags(&from, &to);
        if !changed.is_empty() {
            writeln!(
                log,
                "NOTE {label}: tag values rewritten (see corpus-{slug}.output.tags):\n{}",
                changed.join("\n")
            )?;
        }
        if lost.is_empty() {
            return Ok(true);
        }
        let verdict = if keep_all { "FAIL" } else { "NOTE" };
        writeln!(
            log,
            "{verdict} {label}: tags lost from the source:\n{}",
            lost.join("\n")
        )?;
        Ok(!keep_all)
    }

    fn run_mode(&self, mode: &str, flags: &[&str]) -> Result<bool> {
        let mut log = self.log;
        let n = self.n;
        let name = format!("corpus-{n}-{mode}");
        let out = self
            .harness
            .inputs
            .path()
            .join("corpus-out")
            .join(format!("{n}-{mode}"));
        let mut args = self.title_args.clone();
        args.extend(os_args(flags));
        args.extend([OsString::from("--out"), out.clone().into()]);
        args.extend([OsString::from("--export"), self.copy.clone().into()]);
        let evidence = self.harness.evidence(&format!("{name}.txt"));
        if self
            .harness
            .abb_dev(Some(&name), &args, Capture::Combined(&evidence))
            .is_err()
        {
            writeln!(log, "FAIL {n} {mode}: export failed (see {name}.txt)")?;
            return Ok(false);
        }
        let produced = match one_m4b(&out) {
            Ok(path) => path,
            Err(e) => {
                writeln!(log, "FAIL {n} {mode}: {e}")?;
                return Ok(false);
            }
        };
        if !self.compare(&format!("{n} {mode}"), &produced, mode == "preserve")? {
            return Ok(false);
        }
        self.reimport(&format!("{name}-again"), &produced)
    }

    fn reimport(&self, name: &str, produced: &Path) -> Result<bool> {
        let mut log = self.log;
        let json = self.harness.evidence(&format!("{name}.json"));
        let args = [OsString::from("--json"), produced.into()];
        if self
            .harness
            .abb_dev(Some(name), &args, Capture::Stdout(&json, self.log))
            .is_err()
        {
            writeln!(log, "FAIL {name}: the output does not import again")?;
            return Ok(false);
        }
        let ready = reimports_ready(&fs::read_to_string(&json)?)?;
        if !ready {
            writeln!(log, "FAIL {name}: the output re-imports as invalid")?;
        }
        Ok(ready)
    }
}

fn check_book(harness: &Harness, log: &File, n: usize, original: &Path) -> Result<bool> {
    let mut out = log;
    let name = original.file_name().ok_or("corpus file has no name")?;
    let dir = harness
        .inputs
        .path()
        .join("corpus-work")
        .join(n.to_string());
    fs::create_dir_all(&dir)?;
    let copy = dir.join(name);
    fs::copy(original, &copy)?;
    let found = probe(harness, &copy)?
        .tag("title")
        .unwrap_or_default()
        .to_owned();
    let (title, title_args) = if found.is_empty() {
        let title = format!("Corpus {n}");
        let args = os_args(&["--set", &format!("title={title}")]);
        (title, args)
    } else {
        (found, Vec::new())
    };
    writeln!(out, "== {n}: {}", name.to_string_lossy())?;
    let book = Book {
        harness,
        log,
        n,
        copy,
        title,
        title_args,
    };
    let mut ok = book.run_mode("encode", &["--intent", "encode", "--format", "m4b"])?;
    let preservable = original
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "m4b" | "m4a"));
    if preservable {
        ok &= book.run_mode("preserve", &["--intent", "preserve", "--format", "m4b"])?;
    }
    Ok(ok)
}

pub(super) fn run(harness: &Harness, log: &mut File) -> Result<()> {
    let dir = corpus_dir(env::var_os("ABB_CORPUS_DIR"))?;
    let before = listing(&dir)?;
    let files = audio_files(&before);
    let mut failed = 0;
    for (index, original) in files.iter().enumerate() {
        if !check_book(harness, log, index + 1, original)? {
            failed += 1;
        }
    }
    if files.is_empty() {
        return Err(format!("no audio files under {}", dir.display()).into());
    }
    if listing(&dir)? != before {
        return Err("the corpus folder changed during the run".into());
    }
    writeln!(log, "{} files, {failed} failed", files.len())?;
    if failed > 0 {
        return Err(format!("{failed} of {} corpus files failed", files.len()).into());
    }
    Ok(())
}
