use abb_engine::app_settings::{SettingsRecovery, SettingsUnit};

use super::{format_bitrate, format_duration, format_file_size, recovery_text};

#[test]
fn durations_read_like_the_solid_list() {
    assert_eq!(format_duration(0.0), "---");
    assert_eq!(format_duration(f64::NAN), "---");
    assert_eq!(format_duration(65.9), "1:05");
    assert_eq!(format_duration(3725.0), "1:02:05");
}

#[test]
fn sizes_and_bitrates_read_like_the_solid_inspector() {
    assert_eq!(format_file_size(512.0), "512.0 B");
    assert_eq!(format_file_size(1536.0), "1.5 KB");
    assert_eq!(
        format_file_size(5.0 * 1024.0 * 1024.0 * 1024.0 * 1024.0),
        "5120.0 GB"
    );
    assert_eq!(format_bitrate(Some(64_000)), "64 kbps");
    assert_eq!(format_bitrate(Some(128_456)), "128.5 kbps");
    assert_eq!(format_bitrate(Some(0)), "N/A");
    assert_eq!(format_bitrate(None), "N/A");
}

#[test]
fn recovery_names_each_reset_setting_and_the_kept_file() {
    let text = recovery_text(&SettingsRecovery {
        reset: vec![SettingsUnit::JobLimit, SettingsUnit::IndexerConnection],
        set_aside_as: None,
    });
    assert_eq!(
        text,
        "ABB no longer accepts these saved settings, so they are back to their defaults: \
         number of jobs, Indexer URL and categories. A saved Indexer API key stays stored; \
         enter the same URL to use it."
    );
    let set_aside = recovery_text(&SettingsRecovery {
        reset: Vec::new(),
        set_aside_as: Some("settings.broken.json".into()),
    });
    assert!(
        set_aside.contains("The file was kept as settings.broken.json"),
        "{set_aside}"
    );
}
