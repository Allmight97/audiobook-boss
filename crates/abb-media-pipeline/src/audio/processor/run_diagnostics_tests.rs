use super::*;

#[test]
fn output_observation_reads_media_instead_of_requested_settings() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let path = directory.path().join("observed.wav");
    let data_size = 16_000u32;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_size).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8_000u32.to_le_bytes());
    wav.extend_from_slice(&16_000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());
    wav.resize(wav.len() + data_size as usize, 0);
    std::fs::write(&path, &wav).expect("write wave");
    let record = observe_output(&path).expect("read media properties");
    assert!(record.contains("sample_rate=8000 channels=1 duration_seconds=Some(1.0)"));
    assert!(record.contains("stream_bitrate_bps=Some(128000)"));
    assert_eq!(std::fs::read(&path).expect("read unchanged media"), wav);
    std::fs::write(&path, b"invalid media").expect("replace fixture");
    assert!(observe_output(&path).is_err());
}

fn records_naming(needle: &str) -> Vec<String> {
    abb_test_fixtures::log_capture::install();
    abb_test_fixtures::log_capture::records()
        .into_iter()
        .filter(|message| message.contains(needle))
        .collect()
}

#[test]
fn an_output_observation_reaches_the_encoding_run_log_once() {
    records_naming("");
    let directory = tempfile::tempdir().expect("fixture directory");
    let staged = directory.path().join("staged.wav");
    abb_test_fixtures::wav::write_wav(&staged, 1, None, None);
    let final_path = directory.path().join("observed-once-book.m4b");
    let context = crate::execution::ProcessingContext::new_headless_with_workspace_root(
        std::sync::Arc::new(crate::test_cases::support::session::idle_session()),
        abb_test_fixtures::wav::SAMPLE_RATE,
        crate::execution::OutputConfig::new(&final_path),
        directory.path().to_path_buf(),
    );

    log_output_observation(&context, &staged);

    let records = records_naming("observed-once-book.m4b");
    assert_eq!(records.len(), 1, "{records:?}");
    assert!(
        records[0].starts_with("audio_output job_id=unscoped"),
        "{records:?}"
    );
    assert!(records[0].contains("status=observed"), "{records:?}");
}

#[test]
fn run_records_are_emitted_when_the_encoding_run_target_is_enabled() {
    records_naming("");
    assert!(encoding_log_enabled());
    append_run_record(|| "--- probe run record-target-check ---".to_string());
    assert_eq!(
        records_naming("record-target-check"),
        ["--- probe run record-target-check ---"]
    );
}
