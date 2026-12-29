use super::*;
use crate::audio::{AudioStatus, BitrateMode, ChannelConfig, EncoderSettings, EncoderType};
use crate::execution::OutputConfig;
use crate::test_cases::support::session::idle_session;
use abb_test_fixtures::wav::SAMPLE_RATE;

use std::path::PathBuf;
use std::sync::Arc;

#[test]
fn in_process_run_record_sanitizes_paths_and_names_the_encoder() {
    let settings = EncoderSettings {
        encoder_type: EncoderType::AacAt,
        bitrate_mode: BitrateMode::Cvbr,
        channels: ChannelConfig::Stereo,
        ..EncoderSettings::default()
    };
    let temp_output = PathBuf::from("/private/tmp/worker-output.m4b");
    let files = [AudioFile::new(
        PathBuf::from("/private/input/Book One.m4b"),
        AudioStatus::RemovedFinished,
    )];
    let workspace = tempfile::tempdir().expect("workspace root");
    let context = ProcessingContext::new_headless_with_workspace_root(
        Arc::new(idle_session()),
        SAMPLE_RATE,
        OutputConfig::new(Path::new("/tmp/final/Book.m4b")),
        workspace.path().to_path_buf(),
    );
    let mut diagnostics = EncodingRunDiagnostics {
        timing: super::super::run_diagnostics::RunTiming::start(),
        opened_encoder: Some("aac_at".to_string()),
        opened_rate: Some(44_100),
        opened_channels: Some(2),
        input_facts: Vec::new(),
        encoder_details: None,
    };

    let formatted = format_in_process_run(
        &context,
        &settings,
        12.5,
        &temp_output,
        &files,
        &diagnostics,
        &Ok(Vec::new()),
    );
    assert!(formatted.contains("status=success"));
    assert!(formatted.contains("encoder=aac_at"));
    assert!(formatted.contains("Book One.m4b"));
    assert!(formatted.contains("worker-output.m4b"));
    assert!(!formatted.contains("/private/input"));
    assert!(!formatted.contains("/private/tmp"));

    diagnostics.opened_encoder = None;
    let formatted = format_in_process_run(
        &context,
        &settings,
        12.5,
        &temp_output,
        &files,
        &diagnostics,
        &Err(MediaError::General("boom".into())),
    );
    assert!(formatted.contains("status=failed"));
    assert!(formatted.contains("encoder=unknown"));
}
