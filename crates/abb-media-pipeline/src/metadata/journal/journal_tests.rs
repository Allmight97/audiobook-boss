use super::*;
use crate::metadata::mp4::writer::{plan_mp4_patch_for_tag, ByteEdit};
use crate::metadata::mp4::{self, ilst::TITLE_ATOM, AtomData, AtomIdent};
use crate::metadata::{
    read_metadata, save_metadata_intent, source_fingerprint, MetadataIntentPatch, PatchOp,
};
use abb_test_fixtures::media::{assert_ffprobe_tag, ffmpeg, ffprobe_format_tags};
use std::fs;
use std::io::Write;
use tempfile::TempDir;

const UNTAGGED_M4B: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/untagged.m4b");

fn surgical_plan_for_title(path: &Path, title: &str) -> SurgicalPatch {
    let mut tag = mp4::read_tag(path).expect("read tag");
    tag.set_fourcc_utf8(TITLE_ATOM, title);
    plan_mp4_patch_for_tag(path, &tag).expect("plan")
}

fn assert_set_aside(target: &Path) {
    let journal = journal_path_for(target).expect("journal path");
    let kept = fs::read(&journal).expect("read the journal");
    let before = fs::read(target).expect("read the target");

    assert_eq!(
        recover_if_present(target).expect("recover"),
        RecoveryOutcome::SetAside
    );

    assert!(!journal.exists(), "the journal no longer blocks the file");
    let stem = journal.file_stem().expect("stem").to_string_lossy();
    let aside: Vec<_> = fs::read_dir(target.parent().expect("folder"))
        .expect("list the folder")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "unmatched"))
        .filter(|path| path.to_string_lossy().contains(stem.as_ref()))
        .collect();
    assert_eq!(aside.len(), 1, "{aside:?}");
    assert_eq!(fs::read(&aside[0]).expect("read the kept journal"), kept);
    assert_eq!(fs::read(target).expect("reread the target"), before);
}

#[test]
fn recover_discards_corrupt_or_truncated_journal_and_preserves_target() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("book.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let before = fs::read(&target).expect("before");

    let jpath = journal_path_for(&target).expect("jpath");
    fs::write(&jpath, b"ABBJRN01corrupt").expect("write truncated journal");
    assert_eq!(
        recover_if_present(&target).expect("recover"),
        RecoveryOutcome::DiscardedCorrupt
    );
    assert!(!jpath.exists());
    assert_eq!(fs::read(&target).expect("after"), before);
}

fn locked(target: &Path) -> File {
    try_lock_for_patch(target)
        .expect("open target")
        .expect("lock target")
}

#[test]
fn journaled_patch_recovers_after_simulated_mid_write_crash_including_shrunk_tail() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("book.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");

    let mut initial = mp4::read_tag(&target).expect("read");
    initial.set_fourcc_utf8(
        TITLE_ATOM,
        "A Very Long Initial Title That Expands Moov Before Shrink",
    );
    initial.set_data(
        AtomIdent::freeform("com.apple.iTunes", "series"),
        AtomData::Utf8("Long Series Name".to_string()),
    );
    mp4::write_tag(&target, &initial).expect("write long");
    let original = fs::read(&target).expect("original");
    let fp = source_fingerprint(&target).expect("fp");
    let jpath = journal_path_for(&target).expect("jpath");

    let patch = surgical_plan_for_title(&target, "Tiny");
    assert!(patch.final_len < original.len() as u64);

    let err = apply_journaled_patch_locked_with_hooks(
        locked(&target),
        &target,
        &patch,
        &fp,
        || {},
        || {
            Err(MediaError::General(
                "simulated power loss after set_len".into(),
            ))
        },
    )
    .expect_err("simulated crash fails");
    assert!(err.to_string().contains("simulated power loss"));
    assert!(!jpath.exists());
    assert_eq!(fs::read(&target).expect("rolled back"), original);
}

#[test]
fn before_commit_external_edit_aborts_without_modifying_target() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("book.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let fp = source_fingerprint(&target).expect("fp");
    let patch = surgical_plan_for_title(&target, "Should Abort");
    let jpath = journal_path_for(&target).expect("jpath");

    let err = apply_journaled_patch_locked_with_hooks(
        locked(&target),
        &target,
        &patch,
        &fp,
        || {
            let file = OpenOptions::new().write(true).open(&target).expect("open");
            file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
                .expect("bump mtime");
        },
        || Ok(()),
    )
    .expect_err("fingerprint change must abort");
    assert!(err.to_string().contains("changed while ABB was using it"));
    assert!(!jpath.exists());
}

#[test]
fn refuses_edit_overlapping_mdat() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("book.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let fp = source_fingerprint(&target).expect("fp");
    let bad = SurgicalPatch {
        edits: vec![ByteEdit {
            offset: 100,
            data: vec![1, 2, 3],
        }],
        final_len: 200,
        layout_before: "moov_end",
        layout_after: "moov_end",
        mdat_ranges: vec![(90, 150)],
        bytes_written: 3,
    };
    let err = apply_journaled_patch_locked(locked(&target), &target, &bad, &fp, || {})
        .expect_err("overlapping mdat must be refused");
    assert!(err.to_string().contains("overlapping mdat"), "{err}");
}

#[cfg(unix)]
#[test]
fn flock_unsupported_classification_matches_lockless_mount_errnos() {
    for errno in [
        rustix::io::Errno::OPNOTSUPP,
        rustix::io::Errno::NOTSUP,
        rustix::io::Errno::NOLCK,
        rustix::io::Errno::NOSYS,
    ] {
        assert!(is_flock_unsupported(errno), "{errno:?}");
    }
    for errno in [rustix::io::Errno::ACCESS, rustix::io::Errno::BADF] {
        assert!(!is_flock_unsupported(errno), "{errno:?}");
    }
}

#[test]
fn rollback_and_fail_error_redacts_parent_directory_paths() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("book.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let jpath = journal_path_for(&target).expect("jpath");
    let file = File::open(&target).expect("open");
    let parsed = ParsedJournal {
        original_file_len: 128,
        target_file_len: 128,
        anchors: Vec::new(),
        extents: vec![JournalExtent {
            offset: 0,
            pre_bytes: vec![1, 2, 3, 4],
            post_bytes: vec![0, 0, 0, 0],
        }],
    };
    let err = rollback_and_fail(
        file,
        &jpath,
        &target,
        &parsed,
        MediaError::General("write boom".to_string()),
    )
    .expect_err("rollback must fail on read-only fd");
    let msg = err.to_string();
    let parent = dir.path().to_string_lossy();
    assert!(!msg.contains(parent.as_ref()), "leaked parent dir: {msg}");
    assert!(msg.contains("book.m4b"), "{msg}");
    assert!(msg.contains(".abb_journal_"), "{msg}");
    assert!(msg.contains(".jrn"), "{msg}");
}

#[test]
fn a_journal_is_set_aside_when_its_target_was_replaced_or_retagged_externally() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("replaced.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let patch = surgical_plan_for_title(&target, "Title Before Replacement");
    plant_interrupted_patch_for_test(&target, &patch);

    let mut different_len = fs::read(UNTAGGED_M4B).expect("read");
    different_len.extend_from_slice(b"extra-replaced-bytes");
    fs::write(&target, &different_len).expect("replace with different len");
    assert_set_aside(&target);

    let same_len_target = dir.path().join("retagged-same-len.m4b");
    fs::copy(UNTAGGED_M4B, &same_len_target).expect("copy");
    let same_patch = surgical_plan_for_title(&same_len_target, "Expected Interrupted Title");
    plant_interrupted_patch_for_test(&same_len_target, &same_patch);
    let first_extent = &same_patch.edits[0];
    let mut external_bytes = fs::read(&same_len_target).expect("read");
    external_bytes[first_extent.offset as usize] ^= 0x5A;
    fs::write(&same_len_target, &external_bytes).expect("write externally altered bytes");

    assert_set_aside(&same_len_target);
}

#[test]
fn a_fresh_copy_under_an_interrupted_books_name_imports_reads_and_saves() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("book.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let patch = surgical_plan_for_title(&target, "Interrupted");
    plant_interrupted_patch_for_test(&target, &patch);
    ffmpeg([
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "sine=d=3",
        "-c:a",
        "aac",
        "-metadata",
        "title=Fresh",
        "-f",
        "mp4",
        target.to_str().expect("utf8 path"),
    ]);

    let info = crate::audio::get_file_list_info(
        std::slice::from_ref(&target),
        crate::audio::AacDecoder::Auto,
    )
    .expect("import");
    assert!(info.files[0].is_ready(), "{:?}", info.files[0].status);
    let read = read_metadata(&target).expect("read");
    assert_eq!(read.title.as_deref(), Some("Fresh"));
    save_metadata_intent(
        &target,
        &MetadataIntentPatch {
            genre: Some(PatchOp::Set("Mystery".into())),
            ..Default::default()
        },
    )
    .expect("save");
    let saved = read_metadata(&target).expect("reread");
    assert_eq!(saved.title.as_deref(), Some("Fresh"));
    assert_eq!(saved.genre.as_deref(), Some("Mystery"));
}

#[test]
fn recover_handles_unstarted_and_partial_multi_extent_journals() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("multi.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let original = fs::read(&target).expect("original");
    let multi_patch = SurgicalPatch {
        edits: vec![
            ByteEdit {
                offset: 0,
                data: vec![0xAA, 0xBB, 0xCC, 0xDD],
            },
            ByteEdit {
                offset: 8,
                data: vec![0x11, 0x22, 0x33, 0x44],
            },
        ],
        final_len: original.len() as u64,
        layout_before: "moov_end",
        layout_after: "moov_end",
        mdat_ranges: Vec::new(),
        bytes_written: 8,
    };

    let jpath = journal_path_for(&target).expect("jpath");
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&target)
        .expect("open");
    let (_, _, journal_bytes) =
        capture_journal(&mut file, original.len() as u64, &multi_patch).expect("capture");
    drop(file);
    fs::write(&jpath, &journal_bytes).expect("plant unstarted journal");

    assert_eq!(
        recover_if_present(&target).expect("unstarted cleanup"),
        RecoveryOutcome::RolledBack
    );
    assert!(!jpath.exists());
    assert_eq!(fs::read(&target).expect("unchanged original"), original);

    fs::write(&jpath, &journal_bytes).expect("plant partial journal");
    let mut partial = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&target)
        .expect("open partial");
    partial.seek(SeekFrom::Start(0)).expect("seek");
    partial
        .write_all(&[0xAA, 0xBB, 0xCC, 0xDD])
        .expect("write first extent only");
    partial.flush().expect("flush");
    drop(partial);

    assert_eq!(
        recover_if_present(&target).expect("partial rollback"),
        RecoveryOutcome::RolledBack
    );
    assert!(!jpath.exists());
    assert_eq!(fs::read(&target).expect("restored original"), original);
}

#[test]
fn long_filenames_near_name_max_save_across_mp4_and_mp3() {
    let dir = TempDir::new().expect("temp dir");
    let long_stem = "Б".repeat(120);
    let m4b_path = dir.path().join(format!("{long_stem}.m4b"));
    assert_eq!(
        m4b_path
            .file_name()
            .expect("file name")
            .as_encoded_bytes()
            .len(),
        244
    );
    fs::copy(UNTAGGED_M4B, &m4b_path).expect("copy m4b");
    let jpath = journal_path_for(&m4b_path).expect("jpath");
    assert!(jpath.file_name().expect("jname").len() < 64);

    save_metadata_intent(
        &m4b_path,
        &MetadataIntentPatch {
            title: Some(PatchOp::Set("Long Filename M4B".into())),
            ..Default::default()
        },
    )
    .expect("save m4b");
    assert_ffprobe_tag(
        &ffprobe_format_tags(&m4b_path),
        "title",
        "Long Filename M4B",
    );

    let mp3_path = dir.path().join(format!("{long_stem}.mp3"));
    ffmpeg([
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "anullsrc=r=44100:cl=mono",
        "-t",
        "0.2",
        "-c:a",
        "libmp3lame",
        mp3_path.to_str().expect("utf8 path"),
    ]);
    save_metadata_intent(
        &mp3_path,
        &MetadataIntentPatch {
            title: Some(PatchOp::Set("Long Filename MP3".into())),
            ..Default::default()
        },
    )
    .expect("save mp3");
    assert_ffprobe_tag(
        &ffprobe_format_tags(&mp3_path),
        "title",
        "Long Filename MP3",
    );
}

#[cfg(unix)]
#[test]
fn lock_exclusive_with_budget_times_out_when_locked_by_another_handle() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("locked.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let holder = File::open(&target).expect("open holder");
    rustix::fs::flock(&holder, rustix::fs::FlockOperation::LockExclusive).expect("hold lock");

    let contender = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&target)
        .expect("open contender");
    let err = lock_exclusive_with_budget(
        &contender,
        &target,
        Duration::from_millis(40),
        Duration::from_millis(10),
    )
    .expect_err("contender must time out");
    assert!(
        err.to_string()
            .contains("Timed out waiting for exclusive file lock"),
        "{err}"
    );
}

#[test]
fn recover_rolls_back_partial_mid_extent_in_place_write() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("partial-inplace.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");

    let mut initial = mp4::read_tag(&target).expect("read");
    initial.set_fourcc_utf8(TITLE_ATOM, "A".repeat(80));
    mp4::write_tag(&target, &initial).expect("seed long title");
    let original = fs::read(&target).expect("original");

    let patch = surgical_plan_for_title(&target, &"B".repeat(80));
    assert_eq!(patch.final_len, original.len() as u64);
    assert_eq!(patch.edits.len(), 1);
    assert!(patch.edits[0].data.len() > 32);

    let jpath = journal_path_for(&target).expect("jpath");
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&target)
        .expect("open");
    let (_, _, journal_bytes) =
        capture_journal(&mut file, original.len() as u64, &patch).expect("capture");
    let first_diff = patch.edits[0]
        .data
        .iter()
        .zip(original[patch.edits[0].offset as usize..].iter())
        .position(|(a, b)| a != b)
        .expect("must have differing bytes");
    let partial_end = (first_diff + 16).min(patch.edits[0].data.len() - 8);
    assert!(partial_end > first_diff);
    assert!(
        patch.edits[0].data[partial_end..]
            != original[patch.edits[0].offset as usize + partial_end..]
    );
    file.seek(SeekFrom::Start(patch.edits[0].offset))
        .expect("seek");
    file.write_all(&patch.edits[0].data[..partial_end])
        .expect("partial write");
    file.flush().expect("flush");
    drop(file);
    fs::write(&jpath, &journal_bytes).expect("plant journal");

    assert_eq!(
        recover_if_present(&target).expect("recover partial in-place"),
        RecoveryOutcome::RolledBack
    );
    assert!(!jpath.exists());
    assert_eq!(fs::read(&target).expect("restored"), original);
}

#[test]
fn recover_rolls_back_partial_extending_write_and_tombstoned_relocation() {
    let dir = TempDir::new().expect("temp dir");
    let grow_target = dir.path().join("partial-grow.m4b");
    fs::copy(UNTAGGED_M4B, &grow_target).expect("copy");
    let grow_original = fs::read(&grow_target).expect("original");
    let grow_patch = surgical_plan_for_title(&grow_target, &"Extended Title ".repeat(12));
    assert_eq!(grow_patch.edits.len(), 1);
    assert!(grow_patch.final_len > grow_original.len() as u64 + 64);

    let grow_jpath = journal_path_for(&grow_target).expect("grow jpath");
    let mut grow_file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&grow_target)
        .expect("open grow");
    let (_, _, grow_journal_bytes) =
        capture_journal(&mut grow_file, grow_original.len() as u64, &grow_patch).expect("capture");
    let partial_grow_len = (grow_original.len() as u64 - grow_patch.edits[0].offset) as usize + 16;
    grow_file
        .seek(SeekFrom::Start(grow_patch.edits[0].offset))
        .expect("seek grow");
    grow_file
        .write_all(&grow_patch.edits[0].data[..partial_grow_len])
        .expect("partial grow write");
    grow_file.flush().expect("flush");
    drop(grow_file);
    fs::write(&grow_jpath, &grow_journal_bytes).expect("plant grow journal");

    assert_eq!(
        recover_if_present(&grow_target).expect("recover partial grow"),
        RecoveryOutcome::RolledBack
    );
    assert!(!grow_jpath.exists());
    assert_eq!(
        fs::read(&grow_target).expect("restored grow"),
        grow_original
    );

    let reloc_target = dir.path().join("partial-reloc.m4b");
    ffmpeg([
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=44100:duration=0.4",
        "-c:a",
        "aac",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
        reloc_target.to_str().expect("utf8 path"),
    ]);
    let reloc_original = fs::read(&reloc_target).expect("reloc original");
    let reloc_patch = surgical_plan_for_title(&reloc_target, &"Relocated Title ".repeat(30));
    assert!(reloc_patch.edits.len() >= 2);
    assert_eq!(reloc_patch.layout_before, "moov_front");
    assert_eq!(reloc_patch.layout_after, "moov_end");
    assert!(reloc_patch.final_len > reloc_original.len() as u64 + 64);

    let reloc_jpath = journal_path_for(&reloc_target).expect("reloc jpath");
    let mut reloc_file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&reloc_target)
        .expect("open reloc");
    let (_, _, reloc_journal_bytes) =
        capture_journal(&mut reloc_file, reloc_original.len() as u64, &reloc_patch)
            .expect("capture reloc");
    reloc_file
        .seek(SeekFrom::Start(reloc_patch.edits[0].offset))
        .expect("seek tombstone");
    reloc_file
        .write_all(&reloc_patch.edits[0].data)
        .expect("write tombstone");
    let eof_edit = reloc_patch.edits.last().expect("eof edit");
    reloc_file
        .seek(SeekFrom::Start(eof_edit.offset))
        .expect("seek eof");
    reloc_file
        .write_all(&eof_edit.data[..32])
        .expect("partial eof bytes");
    reloc_file
        .write_all(&[0u8; 16])
        .expect("zero extended tail");
    reloc_file.flush().expect("flush");
    drop(reloc_file);
    fs::write(&reloc_jpath, &reloc_journal_bytes).expect("plant reloc journal");

    assert_eq!(
        recover_if_present(&reloc_target).expect("recover partial relocation"),
        RecoveryOutcome::RolledBack
    );
    assert!(!reloc_jpath.exists());
    assert_eq!(
        fs::read(&reloc_target).expect("restored reloc"),
        reloc_original
    );
}

#[test]
fn a_journal_is_set_aside_when_the_audio_was_replaced_at_the_same_length() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("anchor-tamper.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let patch = surgical_plan_for_title(&target, "Same Length Replacement Check");
    assert!(!patch.mdat_ranges.is_empty());

    let jpath = journal_path_for(&target).expect("jpath");
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&target)
        .expect("open");
    let original_len = file.metadata().expect("meta").len();
    let (_, _, journal_bytes) = capture_journal(&mut file, original_len, &patch).expect("capture");
    drop(file);
    fs::write(&jpath, &journal_bytes).expect("plant journal");

    let (mdat_start, mdat_end) = patch.mdat_ranges[0];
    assert!(mdat_end > mdat_start + 32);
    let mut tampered = fs::read(&target).expect("read target");
    tampered[(mdat_start + 16) as usize] ^= 0xA5;
    fs::write(&target, &tampered).expect("write tampered mdat");

    assert_set_aside(&target);
}

#[test]
fn recover_restores_shrinking_patch_after_interrupted_rollback_zero_tail() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("shrink-double-crash.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");

    let mut initial = mp4::read_tag(&target).expect("read");
    initial.set_fourcc_utf8(
        TITLE_ATOM,
        "A Very Long Initial Title That Expands Moov Before Shrink",
    );
    initial.set_data(
        AtomIdent::freeform("com.apple.iTunes", "series"),
        AtomData::Utf8("Long Series Name".to_string()),
    );
    mp4::write_tag(&target, &initial).expect("write long");
    let original = fs::read(&target).expect("original");
    let patch = surgical_plan_for_title(&target, "Tiny");
    assert!(patch.final_len < original.len() as u64);

    plant_interrupted_patch_for_test(&target, &patch);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&target)
        .expect("open shrunk");
    file.set_len(original.len() as u64)
        .expect("simulate interrupted rollback zero-extension");
    drop(file);

    assert_eq!(
        recover_if_present(&target).expect("recover interrupted rollback"),
        RecoveryOutcome::RolledBack
    );
    assert!(!journal_path_for(&target).expect("jpath").exists());
    assert_eq!(fs::read(&target).expect("restored"), original);
}

#[test]
fn journal_wire_format_v1_fixture_round_trips_byte_for_byte() {
    let anchor = JournalAnchor {
        offset: 0,
        len: 4,
        sha256: [0x11; 32],
    };
    let extent = JournalExtent {
        offset: 4,
        pre_bytes: vec![0xAA, 0xBB],
        post_bytes: vec![0xCC],
    };
    let encoded = encode_journal(6, 5, &[anchor], &[extent]).expect("encode");
    let mut expected = Vec::new();
    expected.extend_from_slice(b"ABBJRN01");
    expected.extend_from_slice(&6u64.to_be_bytes());
    expected.extend_from_slice(&5u64.to_be_bytes());
    expected.extend_from_slice(&1u32.to_be_bytes());
    expected.extend_from_slice(&0u64.to_be_bytes());
    expected.extend_from_slice(&4u32.to_be_bytes());
    expected.extend_from_slice(&[0x11; 32]);
    expected.extend_from_slice(&1u32.to_be_bytes());
    expected.extend_from_slice(&4u64.to_be_bytes());
    expected.extend_from_slice(&2u32.to_be_bytes());
    expected.extend_from_slice(&[0xAA, 0xBB]);
    expected.extend_from_slice(&1u32.to_be_bytes());
    expected.extend_from_slice(&[0xCC]);
    let checksum: [u8; 32] = Sha256::digest(&expected).into();
    expected.extend_from_slice(&checksum);
    assert_eq!(encoded, expected);
    let parsed = parse_and_verify_journal(&encoded).expect("parse v1 fixture");
    assert_eq!(parsed.original_file_len, 6);
    assert_eq!(parsed.target_file_len, 5);
    assert_eq!(parsed.anchors.len(), 1);
    assert_eq!(parsed.extents.len(), 1);
    assert_eq!(parsed.extents[0].pre_bytes, vec![0xAA, 0xBB]);
    assert_eq!(parsed.extents[0].post_bytes, vec![0xCC]);
}

#[cfg(unix)]
#[test]
fn recover_repairs_multi_link_damaged_inode_and_sets_aside_foreign_multi_link_journal() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("book.m4b");
    let sibling = dir.path().join("sibling.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let original_bytes = fs::read(&target).expect("read original");
    let patch = surgical_plan_for_title(&target, "Interrupted");
    plant_interrupted_patch_for_test(&target, &patch);
    let jpath = journal_path_for(&target).expect("jpath");

    fs::hard_link(&target, &sibling).expect("create hard link");

    assert_eq!(
        recover_if_present(&target).expect("multi-link damaged inode recovers"),
        RecoveryOutcome::RolledBack
    );
    assert!(!jpath.exists(), "journal removed after rollback");
    assert_eq!(fs::read(&target).expect("target"), original_bytes);
    assert_eq!(fs::read(&sibling).expect("sibling"), original_bytes);

    let foreign = dir.path().join("foreign.m4b");
    let foreign_sibling = dir.path().join("foreign-sibling.m4b");
    fs::copy(UNTAGGED_M4B, &foreign).expect("copy foreign");
    let foreign_patch = surgical_plan_for_title(&foreign, "Stale");
    plant_interrupted_patch_for_test(&foreign, &foreign_patch);
    let replacement = dir.path().join("replacement.m4b");
    fs::copy(UNTAGGED_M4B, &replacement).expect("copy replacement");
    let mut replacement_bytes = fs::read(&replacement).expect("read replacement");
    replacement_bytes[0] ^= 0xFF;
    fs::write(&replacement, &replacement_bytes).expect("modify replacement");
    fs::remove_file(&foreign).expect("remove original foreign");
    fs::hard_link(&replacement, &foreign).expect("link replacement");
    fs::hard_link(&replacement, &foreign_sibling).expect("second hard link");

    assert_eq!(
        recover_if_present(&foreign).expect("unmatched multi-link sets journal aside"),
        RecoveryOutcome::SetAside
    );
    assert_eq!(fs::read(&foreign).expect("foreign"), replacement_bytes);
    assert_eq!(
        fs::read(&foreign_sibling).expect("foreign sibling"),
        replacement_bytes
    );
}

#[cfg(unix)]
#[test]
fn recover_discards_corrupt_journal_for_readonly_target_and_refuses_readonly_rollback() {
    let dir = TempDir::new().expect("temp dir");
    let target = dir.path().join("readonly.m4b");
    fs::copy(UNTAGGED_M4B, &target).expect("copy");
    let jpath = journal_path_for(&target).expect("jpath");
    fs::write(&jpath, b"corrupt-journal-bytes").expect("write corrupt journal");

    let outcome = recover_with_readonly_target(
        &target,
        &jpath,
        io::Error::new(io::ErrorKind::PermissionDenied, "read-only file"),
    )
    .expect("corrupt journal discarded on readonly target");
    assert_eq!(outcome, RecoveryOutcome::DiscardedCorrupt);
    assert!(!jpath.exists(), "corrupt journal removed");
    let metadata = crate::metadata::read_metadata(&target).expect("read metadata succeeds");
    assert!(metadata.title.is_none());

    let patch = surgical_plan_for_title(&target, "NeedsRollback");
    plant_interrupted_patch_for_test(&target, &patch);
    let err = recover_with_readonly_target(
        &target,
        &jpath,
        io::Error::new(io::ErrorKind::PermissionDenied, "read-only file"),
    )
    .expect_err(
        "interrupted write on readonly target must still fail instead of skipping rollback",
    );
    assert!(
        matches!(err, MediaError::Io(ref io_err) if io_err.kind() == io::ErrorKind::PermissionDenied)
    );
}

#[cfg(unix)]
#[test]
fn sync_parent_dir_strict_ignores_permission_denied_on_open_and_propagates_io_errors() {
    assert!(sync_dir_strict_from_open(Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        "non-listable directory",
    )))
    .is_ok());

    let io_err = sync_dir_strict_from_open(Err(io::Error::from_raw_os_error(
        rustix::io::Errno::IO.raw_os_error(),
    )))
    .expect_err("genuine EIO on parent directory open must propagate");
    assert!(matches!(io_err, MediaError::Io(_)));
}
