use std::time::Duration;

use super::*;

fn arguments(line: &str) -> impl Iterator<Item = String> + '_ {
    line.split_whitespace().map(str::to_string)
}

fn mp4_box(fourcc: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let size = u32::try_from(8 + content.len()).expect("small box");
    [&size.to_be_bytes()[..], fourcc, content].concat()
}

fn m4b(moov: &[u8], mdats: &[&[u8]]) -> Vec<u8> {
    let mut bytes = [mp4_box(b"ftyp", b"M4A \0\0\0\0"), mp4_box(b"moov", moov)].concat();
    for mdat in mdats {
        bytes.extend(mp4_box(b"mdat", mdat));
    }
    bytes
}

const LOGGED_SAVE: &str = "\
[INFO] media_stage stage=metadata_mp4_tags status=start artifact=a1 file=\"x\"
[INFO] media_stage stage=metadata_mp4_tags status=ok artifact=a1 elapsed_ms=7 strategy=in_place fs=apfs
[INFO] media_stage stage=encode_mux status=ok artifact=a2 elapsed_ms=9
[INFO] media_stage stage=metadata_replace status=ok artifact=a1 elapsed_ms=1
";

const SKIPPED_SAVE: &str = "\
[INFO] media_stage stage=metadata_plan_read status=ok artifact=a1 elapsed_ms=0 skipped=true
";

fn saved(stderr: &str, exit_code: i32) -> ChildRun {
    ChildRun {
        exit_code: Some(exit_code),
        wall: Duration::from_millis(12),
        max_rss_bytes: Some(3 * 1_048_576),
        stderr: stderr.to_string(),
    }
}

fn rewrite(request: &SaveRequest<'_>, bytes: &[u8]) -> Result<(), String> {
    assert!(request.edits.iter().any(|edit| edit == "--set"));
    std::fs::write(request.copy, bytes).map_err(|error| error.to_string())
}

fn bench_with(source: &[u8], save: &Saver<'_>) -> (tempfile::TempDir, Vec<RunRecord>) {
    let root = tempfile::tempdir().expect("temp dir");
    let file = root.path().join("book.m4b");
    std::fs::write(&file, source).expect("write source");
    let target = root.path().join("target");
    std::fs::create_dir(&target).expect("make target");
    let options = Options {
        files: vec![file.clone()],
        runs: 2,
        target_dirs: vec![target.clone()],
        edit: EditMode::Grow,
        json: false,
    };
    let records = bench(&options, save).expect("bench runs");
    assert_eq!(std::fs::read(&file).expect("read source"), source);
    assert_eq!(
        std::fs::read_dir(&target).expect("list target").count(),
        0,
        "the scratch folder is removed"
    );
    (root, records)
}

#[test]
fn a_save_that_keeps_every_mdat_passes_with_cold_and_warm_runs() {
    let source = m4b(&[1; 8], &[b"audio-one", b"audio-two"]);
    let moved = m4b(&[2; 64], &[b"audio-one", b"audio-two"]);
    let (_root, records) = bench_with(&source, &|request| {
        rewrite(request, &moved)?;
        Ok(saved(LOGGED_SAVE, 0))
    });

    assert_eq!(records.len(), 3);
    assert_eq!(records[0].run_kind, RunKind::Cold);
    assert!(records[1..].iter().all(|run| run.run_kind == RunKind::Warm));
    let first = &records[0];
    assert_eq!(first.audio, AudioCheck::Unchanged);
    assert_eq!(first.max_rss_mb, Some(3.0));
    assert_eq!(first.wall_ms, 12);
    assert_eq!(first.layout_before, "moov_front");
    assert_eq!(first.stages.len(), 2);
    assert_eq!(first.stages[0].stage, "metadata_mp4_tags");
    assert_eq!(first.stages[0].elapsed_ms, Some(7));
    assert_eq!(
        first.stages[0].fields.get("strategy").map(String::as_str),
        Some("in_place")
    );
    assert!(failures(&records).is_empty(), "{:?}", failures(&records));
}

#[test]
fn a_changed_second_mdat_or_a_lost_mdat_fails_the_bench() {
    let source = m4b(&[1; 8], &[b"audio-one", b"audio-two"]);
    let changed = m4b(&[1; 8], &[b"audio-one", b"audio-TWO"]);
    let (_root, records) = bench_with(&source, &|request| {
        rewrite(request, &changed)?;
        Ok(saved(LOGGED_SAVE, 0))
    });
    let AudioCheck::Changed { before, after } = &records[0].audio else {
        panic!("{:?}", records[0].audio);
    };
    assert_eq!(before[0], after[0]);
    assert_ne!(before[1], after[1]);
    assert_eq!(failures(&records).len(), 3);

    let (_root, records) = bench_with(&source, &|request| {
        rewrite(request, &m4b(&[1; 8], &[]))?;
        Ok(saved(LOGGED_SAVE, 0))
    });
    assert!(
        matches!(&records[0].audio, AudioCheck::Unreadable { error } if error.contains("no mdat")),
        "{:?}",
        records[0].audio
    );
}

#[test]
fn a_failed_or_silent_save_fails_the_bench() {
    let source = m4b(&[1; 8], &[b"audio"]);
    let (_root, records) = bench_with(&source, &|_| Ok(saved(SKIPPED_SAVE, 1)));
    let failed = failures(&records);
    assert_eq!(failed.len(), 6, "{failed:?}");
    assert!(failed[0].contains("exited Some(1)"), "{failed:?}");
    assert!(
        failed[1].contains("no finished metadata_replace"),
        "{failed:?}"
    );
}

#[test]
fn a_source_without_a_baseline_mdat_is_refused_before_any_save() {
    let root = tempfile::tempdir().expect("temp dir");
    let file = root.path().join("broken.m4b");
    std::fs::write(&file, m4b(&[1; 8], &[])).expect("write source");
    let options = Options {
        files: vec![file],
        runs: 1,
        target_dirs: vec![root.path().to_path_buf()],
        edit: EditMode::SameSize,
        json: false,
    };
    let error = bench(&options, &|_| panic!("no save without a baseline"))
        .expect_err("refused without a baseline");
    assert!(error.contains("no baseline mdat digest"), "{error}");
}

#[test]
fn layouts_name_where_the_movie_box_sits() {
    let boxes = |names: &[&str]| -> Vec<TopLevelBox> {
        names
            .iter()
            .map(|name| TopLevelBox {
                fourcc: (*name).to_string(),
                offset: 0,
                size: 8,
            })
            .collect()
    };
    assert_eq!(layout(&boxes(&["ftyp", "moov", "mdat"])), "moov_front");
    assert_eq!(layout(&boxes(&["ftyp", "mdat", "moov"])), "moov_end");
    assert_eq!(
        layout(&boxes(&["ftyp", "mdat", "moov", "free"])),
        "moov_mid"
    );
    assert_eq!(layout(&boxes(&["ftyp", "mdat"])), "no_moov");
}

#[test]
fn options_parse_runs_folders_and_edit_modes() {
    let options = parse(arguments(
        "a.m4b --runs 5 --target-dir /local --target-dir /smb --edit same-size --json",
    ))
    .expect("parse");
    assert_eq!(
        options,
        Options {
            files: vec!["a.m4b".into()],
            runs: 5,
            target_dirs: vec!["/local".into(), "/smb".into()],
            edit: EditMode::SameSize,
            json: true,
        }
    );
    let defaults = parse(arguments("")).expect("defaults");
    assert!(defaults.files[0].ends_with("tests/support/untagged.m4b"));
    assert_eq!(defaults.target_dirs, [std::env::temp_dir()]);
    assert_eq!((defaults.runs, defaults.edit), (3, EditMode::Grow));
    for bad in [
        "--runs 0",
        "--runs x",
        "--edit huge",
        "--bogus",
        "--target-dir",
    ] {
        assert!(parse(arguments(bad)).is_err(), "{bad}");
    }
}

#[test]
fn edit_modes_keep_same_size_titles_and_clear_optional_fields() {
    let same = |iteration| edit_args(EditMode::SameSize, iteration);
    assert_eq!(same(1)[1].len(), same(42)[1].len());
    assert!(edit_args(EditMode::Grow, 0)[3].len() > 4096);
    assert_eq!(
        edit_args(EditMode::Clear, 0),
        [
            "--set",
            "description=",
            "--set",
            "genre=",
            "--set",
            "narrator="
        ]
    );
}

#[test]
fn peak_memory_reads_both_time_formats() {
    assert_eq!(
        child::max_rss_bytes("  5242880  maximum resident set size\n"),
        Some(5_242_880)
    );
    assert_eq!(
        child::max_rss_bytes("\tMaximum resident set size (kbytes): 2048\n"),
        Some(2_097_152)
    );
    assert_eq!(child::max_rss_bytes("nothing here"), None);
}
