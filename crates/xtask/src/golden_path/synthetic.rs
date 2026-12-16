use std::{
    ffi::OsString,
    fs::{self, File},
    path::{Path, PathBuf},
};

use super::tools::{
    ensure, m4b_files, one_m4b, os_args, probe, run_captured, within_tolerance, write, Capture,
    Harness,
};
use crate::Result;

const CHAPTERS: &str = ";FFMETADATA1
title=Synthetic Original
artist=Synth Author
album=Synthetic Original

[CHAPTER]
TIMEBASE=1/1000
START=0
END=1500
title=Chapter 1

[CHAPTER]
TIMEBASE=1/1000
START=1500
END=3000
title=Chapter 2
";

struct Synthetic<'a> {
    harness: &'a Harness,
    log: &'a File,
    work: PathBuf,
    book: PathBuf,
    part1: PathBuf,
    part2: PathBuf,
}

fn with_paths(args: &[&str], paths: &[&Path]) -> Vec<OsString> {
    let mut all = os_args(args);
    all.extend(paths.iter().map(|path| path.as_os_str().to_owned()));
    all
}

impl Synthetic<'_> {
    fn ffmpeg(&self, args: &[&str], out: &Path) -> Result<()> {
        let mut cmd = self.harness.command("ffmpeg");
        cmd.args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .arg(out);
        run_captured(&mut cmd, Capture::Log(self.log))
    }

    fn generate(&self) -> Result<()> {
        let meta = self.work.join("chapters.ffmeta");
        write(&meta, CHAPTERS)?;
        let mp3 = [
            "-c:a",
            "libmp3lame",
            "-b:a",
            "128k",
            "-ar",
            "44100",
            "-ac",
            "1",
        ];
        for (tone, part) in [("440", &self.part1), ("660", &self.part2)] {
            let source = format!("sine=frequency={tone}:duration=2");
            let mut args = vec!["-f", "lavfi", "-i", &source];
            args.extend(mp3);
            self.ffmpeg(&args, part)?;
        }
        let meta = meta.to_string_lossy();
        self.ffmpeg(
            &[
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=520:duration=3",
                "-i",
                &meta,
                "-map",
                "0:a",
                "-map_metadata",
                "1",
                "-c:a",
                "aac",
                "-b:a",
                "64k",
                "-ar",
                "44100",
                "-ac",
                "1",
                "-f",
                "ipod",
            ],
            &self.book,
        )
    }

    fn step(&self, state: &str, args: Vec<OsString>) -> Result<()> {
        let evidence = self.harness.evidence(&format!("{state}.txt"));
        self.harness
            .abb_dev(Some(state), &args, Capture::Combined(&evidence))
            .map_err(|e| format!("{state} failed (see {state}.txt): {e}").into())
    }

    fn reimport(&self, state: &str, file: &Path) -> Result<()> {
        let evidence = self.harness.evidence(&format!("{state}.json"));
        self.harness.abb_dev(
            Some(state),
            &with_paths(&["--json"], &[file]),
            Capture::Stdout(&evidence, self.log),
        )
    }

    fn save(&self) -> Result<()> {
        let editable = self.work.join("editable.m4b");
        fs::copy(&self.book, &editable)?;
        self.step(
            "synthetic-save",
            with_paths(
                &[
                    "--set",
                    "title=Edited Title",
                    "--set",
                    "author=Edited Author",
                    "--save",
                ],
                &[&editable],
            ),
        )?;
        let saved = probe(self.harness, &editable)?;
        ensure(saved.tag("title") == Some("Edited Title"), || {
            "save did not persist title".into()
        })?;
        ensure(saved.tag("artist") == Some("Edited Author"), || {
            "save did not persist author".into()
        })?;
        self.reimport("synthetic-save-reimport", &editable)
    }

    fn export(&self, state: &str, flags: &[&str], out: &Path, inputs: &[&Path]) -> Result<PathBuf> {
        let mut args = os_args(flags);
        args.extend(with_paths(&["--out"], &[out]));
        args.extend(with_paths(&["--export"], inputs));
        self.step(state, args)?;
        one_m4b(out).map_err(|e| format!("{state}: {e}").into())
    }

    fn check_book(&self, label: &str, expected: f64, tolerance: f64, file: &Path) -> Result<()> {
        let found = probe(self.harness, file)?;
        let duration = found.duration()?;
        ensure(within_tolerance(expected, duration, tolerance), || {
            format!("{label} duration drifted: {expected} -> {duration}")
        })?;
        ensure(found.chapters.len() == 2, || {
            format!("{label} expected 2 chapters, got {}", found.chapters.len())
        })
    }

    fn preserve_and_encode(&self) -> Result<()> {
        let book_length = probe(self.harness, &self.book)?.duration()?;
        let preserve = ["--intent", "preserve"];
        let preserved = self.export(
            "synthetic-preserve",
            &preserve,
            &self.work.join("out-preserve"),
            &[&self.book],
        )?;
        self.check_book("preserve", book_length, 0.25, &preserved)?;
        self.reimport("synthetic-preserve-reimport", &preserved)?;
        let preserved_2 = self.export(
            "synthetic-preserve-2",
            &preserve,
            &self.work.join("out-preserve-2"),
            &[&self.book],
        )?;
        self.parity(&preserved, &preserved_2)?;
        let encoded = self.export(
            "synthetic-encode",
            &["--intent", "encode", "--format", "m4b", "--bitrate", "64"],
            &self.work.join("out-encode"),
            &[&self.book],
        )?;
        self.check_book("encode", book_length, 0.25, &encoded)?;
        self.reimport("synthetic-encode-reimport", &encoded)
    }

    fn parity(&self, first: &Path, second: &Path) -> Result<()> {
        let reference = self.harness.evidence("synthetic-parity.json");
        for (mode, file) in [("record", first), ("check", second)] {
            let mut args = os_args(&["parity", mode]);
            args.extend(with_paths(&[], &[file]));
            args.extend(with_paths(&["--reference"], &[&reference]));
            let evidence = self
                .harness
                .evidence(&format!("synthetic-parity-{mode}.txt"));
            self.harness
                .abb_dev(None, &args, Capture::Combined(&evidence))?;
        }
        Ok(())
    }

    fn merge(&self) -> Result<()> {
        let out = self.work.join("out-merge");
        let merge = [
            "--merge",
            "--set",
            "title=Merged Synth",
            "--set",
            "author=Synth Author",
            "--format",
            "m4b",
            "--intent",
            "encode",
        ];
        let parts: [&Path; 2] = [&self.part1, &self.part2];
        let merged = self.export("synthetic-merge", &merge, &out, &parts)?;
        self.check_book("merge", 4.0, 0.35, &merged)?;
        self.reimport("synthetic-merge-reimport", &merged)?;
        let mut collide = os_args(&merge);
        collide.extend(os_args(&["--on-collision", "rename"]));
        collide.extend(with_paths(&["--out"], &[&out]));
        collide.extend(with_paths(&["--export"], &parts));
        self.step("synthetic-collision", collide)?;
        let count = m4b_files(&out)?.len();
        ensure(count == 2, || {
            format!("collision rename expected 2 m4b files, found {count}")
        })
    }
}

pub(super) fn run(harness: &Harness, log: &mut File) -> Result<()> {
    let work = harness.inputs.path().join("synthetic");
    fs::create_dir_all(&work)?;
    let synthetic = Synthetic {
        harness,
        log,
        book: work.join("book.m4b"),
        part1: work.join("part1.mp3"),
        part2: work.join("part2.mp3"),
        work,
    };
    synthetic.generate()?;
    synthetic.save()?;
    synthetic.preserve_and_encode()?;
    synthetic.merge()
}
