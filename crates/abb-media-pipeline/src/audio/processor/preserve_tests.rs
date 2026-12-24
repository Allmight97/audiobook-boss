use super::*;
use crate::execution::OutputConfig;
use crate::test_cases::support::session::{idle_session, session_with};
use abb_test_fixtures::wav::SAMPLE_RATE;

use std::sync::Arc;
use tokio_util::sync::CancellationToken;

fn inspect_source_fingerprint(path: &std::path::Path) -> String {
    crate::metadata::inspect_chapter_source(path, 1_000, false, &mut Vec::new())
        .expect("inspect source identity")
        .0
        .source_fingerprint
}

#[test]
fn a_copy_reports_progress_only_inside_the_interval_it_was_given() {
    let tmp = tempfile::tempdir().expect("copy workspace");
    let source = tmp.path().join("source.m4a");
    std::fs::write(&source, vec![7_u8; 2 * 1024 * 1024]).expect("write source");
    let fingerprint = inspect_source_fingerprint(&source);
    let observed = Arc::new(std::sync::Mutex::new(Vec::new()));
    let events = observed.clone();
    let mut context = ProcessingContext::new_headless_with_workspace_root(
        Arc::new(idle_session()),
        SAMPLE_RATE,
        OutputConfig::new(tmp.path().join("out.m4b")),
        tmp.path().join("workspace"),
    );
    context.progress_listener = Arc::new(move |event| {
        events
            .lock()
            .expect("capture progress")
            .push(event.percentage)
    });
    copy_with_cancellation(
        &source,
        &fingerprint,
        &tmp.path().join("staged.m4a"),
        &context,
        0.25..0.5,
    )
    .expect("copy source");

    let progress = observed.lock().expect("read progress");
    let interval = crate::execution::converting_percentage(0.25)
        ..=crate::execution::converting_percentage(0.5);
    assert!(
        progress.len() >= 2
            && progress.iter().all(|percent| interval.contains(percent))
            && progress.windows(2).all(|pair| pair[0] <= pair[1]),
        "{progress:?}"
    );
}

#[cfg(unix)]
#[test]
fn preserve_copy_rejects_a_source_replaced_with_a_symlink_after_inspection() {
    let tmp = tempfile::tempdir().expect("copy workspace");
    let source = tmp.path().join("source.m4a");
    let replacement = tmp.path().join("replacement.m4a");
    let staged = tmp.path().join("staged.m4a");
    std::fs::write(&source, b"inspected source").expect("write source");
    let inspected_path = crate::audio::validate_input_audio_path(&source)
        .expect("source accepted before scheduler wait");
    let source_fingerprint = inspect_source_fingerprint(&inspected_path);
    std::fs::write(&replacement, b"replacement audio").expect("write replacement");
    std::fs::remove_file(&source).expect("remove old source");
    std::os::unix::fs::symlink(&replacement, &source).expect("replace source with symlink");
    let context = ProcessingContext::new_headless_with_workspace_root(
        Arc::new(idle_session()),
        SAMPLE_RATE,
        OutputConfig::new(tmp.path().join("final.m4a")),
        tmp.path().join("workspace"),
    );
    let error = copy_with_cancellation(
        &inspected_path,
        &source_fingerprint,
        &staged,
        &context,
        0.0..1.0,
    )
    .expect_err("queued replacement must be rejected before copying");
    assert!(matches!(error, MediaError::InvalidInput(message) if message.contains("Symlinks")));
    assert!(!staged.exists());
    assert_eq!(
        std::fs::read(replacement).expect("unchanged replacement"),
        b"replacement audio"
    );
}

#[tokio::test]
async fn preserve_copy_stops_after_cancellation_during_progress() {
    let tmp = tempfile::tempdir().expect("copy workspace");
    let source = tmp.path().join("source.m4a");
    let staged = tmp.path().join("staged.m4a");
    std::fs::write(&source, vec![7_u8; 4 * 1024 * 1024]).expect("write copy source");
    let source_fingerprint = inspect_source_fingerprint(&source);
    let cancelled = CancellationToken::new();
    let mut context = ProcessingContext::new_headless_with_workspace_root(
        Arc::new(session_with(cancelled.clone())),
        SAMPLE_RATE,
        OutputConfig::new(tmp.path().join("final.m4a")),
        tmp.path().join("workspace"),
    );
    context.progress_listener = Arc::new(move |_| {
        cancelled.cancel();
    });
    let error = copy_with_cancellation(&source, &source_fingerprint, &staged, &context, 0.0..1.0)
        .expect_err("copy must observe cancellation");
    assert!(matches!(error, MediaError::Cancellation(_)));
    let copied_bytes = std::fs::metadata(&staged).expect("partial copy").len();
    assert!(copied_bytes > 0 && copied_bytes < 4 * 1024 * 1024);
    assert_eq!(
        std::fs::metadata(&source).expect("original source").len(),
        4 * 1024 * 1024
    );
}

#[test]
fn preserve_copy_rejects_a_source_truncated_or_overwritten_during_copy() {
    const SIZE: usize = 4 * 1024 * 1024;
    for (change, replacement) in [("truncated", Vec::new()), ("same size", vec![9_u8; SIZE])] {
        let tmp = tempfile::tempdir().expect("copy workspace");
        let source = tmp.path().join("source.m4a");
        std::fs::write(&source, vec![7_u8; SIZE]).expect("write copy source");
        let source_fingerprint = inspect_source_fingerprint(&source);
        let mut context = ProcessingContext::new_headless_with_workspace_root(
            Arc::new(idle_session()),
            SAMPLE_RATE,
            OutputConfig::new(tmp.path().join("final.m4a")),
            tmp.path().join("workspace"),
        );
        let (changed, bytes) = (source.clone(), replacement.clone());
        context.progress_listener = Arc::new(move |_| {
            let mut file = std::fs::File::create(&changed).expect("open source during copy");
            file.write_all(&bytes).expect("change source during copy");
            file.set_modified(
                std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1),
            )
            .expect("set source mtime");
        });

        let error = copy_with_cancellation(
            &source,
            &source_fingerprint,
            &tmp.path().join("staged.m4a"),
            &context,
            0.0..1.0,
        )
        .expect_err(change);

        assert!(
            matches!(&error, MediaError::InvalidInput(message) if message.contains("changed since")),
            "{change}: {error}"
        );
        assert!(
            std::fs::read(&source).expect("changed source") == replacement,
            "{change}"
        );
    }
}
