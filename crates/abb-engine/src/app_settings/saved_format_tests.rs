use super::*;
use tempfile::TempDir;

const NEWEST_SAMPLE: &str = include_str!("saved_settings/press-quit-twice.toml");
const ALL_DEFAULTS_SAMPLE: &str = include_str!("saved_settings/all-defaults.toml");

fn without_comment_header(sample: &str) -> &str {
    let mut rest = sample;
    while rest.starts_with('#') {
        rest = rest.split_once('\n').map_or("", |(_, tail)| tail);
    }
    if rest.len() == sample.len() {
        return sample;
    }
    rest.strip_prefix('\n').unwrap_or(rest)
}

fn load_text(content: &str) -> storage::Loaded {
    let temp = TempDir::new().expect("temp dir");
    std::fs::write(temp.path().join("settings.toml"), content).expect("write settings");
    storage::load(temp.path())
}

fn saved_text(settings: &AppSettings) -> String {
    let temp = TempDir::new().expect("temp dir");
    storage::save(temp.path(), settings).expect("save");
    std::fs::read_to_string(temp.path().join("settings.toml")).expect("read saved file")
}

#[test]
fn saving_what_the_newest_sample_holds_writes_the_sample_bytes() {
    let loaded = load_text(NEWEST_SAMPLE);
    assert!(loaded.reset.is_empty());

    assert_eq!(
        saved_text(&loaded.settings),
        without_comment_header(NEWEST_SAMPLE)
    );
}

#[test]
fn saving_every_default_writes_the_all_defaults_sample_bytes() {
    assert_eq!(
        saved_text(&AppSettings::default()),
        without_comment_header(ALL_DEFAULTS_SAMPLE)
    );
}

fn newest_sample_with(section: &str, value: toml::Value) -> storage::Loaded {
    let mut table: toml::Table = toml::from_str(NEWEST_SAMPLE).expect("sample is toml");
    table.insert(section.to_string(), value);
    load_text(&toml::to_string(&table).expect("write table"))
}

#[test]
fn a_general_that_is_not_a_section_resets_every_general_setting() {
    let loaded = newest_sample_with("general", 5.into());

    assert_eq!(
        loaded.reset,
        vec![
            SettingsUnit::KeepAwake,
            SettingsUnit::PressQuitTwice,
            SettingsUnit::JobLimit,
            SettingsUnit::AcquisitionLane,
            SettingsUnit::AacDecoder,
        ]
    );
    let defaults = AppSettings::default();
    let expected = AppSettings {
        keep_awake_while_working: defaults.keep_awake_while_working,
        press_quit_twice: defaults.press_quit_twice,
        max_concurrent_jobs: defaults.max_concurrent_jobs,
        default_acquisition_lane: defaults.default_acquisition_lane,
        aac_decoder: defaults.aac_decoder,
        ..load_text(NEWEST_SAMPLE).settings
    };
    assert_eq!(loaded.settings, expected);
}
