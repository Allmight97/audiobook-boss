use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::app_settings::{
    AppSettings, ConcurrencyPreference, EncoderDefaults, IndexerConnection, OutputDefaults,
    PinnedDefaults, SettingsUnit, StartupBehavior,
};
use crate::remote_source::ProviderId;
use crate::{AppError, Result};
use abb_media_pipeline::audio::{
    AacDecoder, AudioIntent, AudiobookFormat, BitrateMode, ChannelConfig, EncoderSettings,
    EncoderType, FaacProfile, SampleRateConfig,
};
use abb_media_pipeline::output_artifact::{NamingPreset, OutputNamingConfig};

const SETTINGS_FILE_NAME: &str = "settings.toml";

pub(super) enum LoadIssue {
    CorruptSetAside(io::Result<Option<String>>),
    ReadFailed(io::Error),
}

pub(super) struct Loaded {
    pub(super) settings: AppSettings,
    pub(super) reset: Vec<SettingsUnit>,
    pub(super) issue: Option<LoadIssue>,
}

pub(super) fn load(config_dir: &Path) -> Loaded {
    let content = match std::fs::read_to_string(settings_path(config_dir)) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return recover(&toml::Table::new());
        }
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            log::warn!("App settings file is unusable; using defaults: {error}");
            return Loaded {
                settings: AppSettings::default(),
                reset: Vec::new(),
                issue: Some(LoadIssue::CorruptSetAside(set_aside(config_dir))),
            };
        }
        Err(error) => {
            log::warn!(
                "App settings file could not be read; using defaults without moving it: {error}"
            );
            return Loaded {
                settings: AppSettings::default(),
                reset: Vec::new(),
                issue: Some(LoadIssue::ReadFailed(error)),
            };
        }
    };
    match toml::from_str::<toml::Table>(&content) {
        Ok(table) => recover(&table),
        Err(error) => {
            log::warn!(
                "App settings file is unusable; using defaults: not valid TOML at {}",
                place_of(&error, &content)
            );
            Loaded {
                settings: AppSettings::default(),
                reset: Vec::new(),
                issue: Some(LoadIssue::CorruptSetAside(set_aside(config_dir))),
            }
        }
    }
}

fn place_of(error: &toml::de::Error, content: &str) -> String {
    match error.span().and_then(|span| content.get(..span.start)) {
        Some(before) => format!("line {}", before.matches('\n').count() + 1),
        None => "an unknown line".to_string(),
    }
}

fn recover(table: &toml::Table) -> Loaded {
    let defaults = AppSettings::default();
    let mut reset = Vec::new();
    let mut load = Loading {
        table,
        reset: &mut reset,
    };
    let settings = AppSettings {
        keep_awake_while_working: load
            .unit(SettingsUnit::KeepAwake, Ok)
            .unwrap_or(defaults.keep_awake_while_working),
        press_quit_twice: load
            .unit(SettingsUnit::PressQuitTwice, Ok)
            .unwrap_or(defaults.press_quit_twice),
        max_concurrent_jobs: load
            .unit(SettingsUnit::JobLimit, job_limit)
            .unwrap_or(defaults.max_concurrent_jobs),
        default_acquisition_lane: load
            .unit(SettingsUnit::AcquisitionLane, Ok)
            .unwrap_or(defaults.default_acquisition_lane),
        aac_decoder: load
            .unit(SettingsUnit::AacDecoder, Ok)
            .unwrap_or(defaults.aac_decoder),
        indexer_connection: load
            .unit::<Indexer, _>(SettingsUnit::IndexerConnection, IndexerConnection::try_from)
            .unwrap_or(defaults.indexer_connection),
        encoder_defaults: load
            .unit::<Audio, _>(SettingsUnit::EncoderDefaults, EncoderDefaults::try_from)
            .unwrap_or(defaults.encoder_defaults),
        output_defaults: load
            .unit(SettingsUnit::OutputDefaults, |output: Output| {
                Ok(output.into())
            })
            .unwrap_or(defaults.output_defaults),
        startup_behavior: load
            .unit(SettingsUnit::StartupBehavior, Ok)
            .unwrap_or(defaults.startup_behavior),
        pinned_defaults: load
            .unit::<Pinned, _>(SettingsUnit::PinnedDefaults, PinnedDefaults::try_from),
    };
    Loaded {
        settings,
        reset,
        issue: None,
    }
}

struct Loading<'a> {
    table: &'a toml::Table,
    reset: &'a mut Vec<SettingsUnit>,
}

impl Loading<'_> {
    fn unit<S: DeserializeOwned, T>(
        &mut self,
        unit: SettingsUnit,
        convert: impl FnOnce(S) -> std::result::Result<T, String>,
    ) -> Option<T> {
        read(self.table, unit.path(), convert).unwrap_or_else(|fault| {
            log::warn!("Saved setting {unit:?} is not usable; using its default: {fault}");
            self.reset.push(unit);
            None
        })
    }
}

fn read<S: DeserializeOwned, T>(
    table: &toml::Table,
    path: &[&str],
    convert: impl FnOnce(S) -> std::result::Result<T, String>,
) -> std::result::Result<Option<T>, &'static str> {
    let Some((key, sections)) = path.split_last() else {
        return Ok(None);
    };
    let mut current = table;
    for section in sections {
        match current.get(*section) {
            None => return Ok(None),
            Some(toml::Value::Table(inner)) => current = inner,
            Some(_) => return Err("its section is a plain value"),
        }
    }
    let Some(value) = current.get(*key) else {
        return Ok(None);
    };
    let saved = value
        .clone()
        .try_into::<S>()
        .map_err(|_| "it is incomplete or has the wrong type")?;
    convert(saved)
        .map(Some)
        .map_err(|_| "ABB does not accept its value")
}

pub(super) fn set_aside(config_dir: &Path) -> io::Result<Option<String>> {
    let path = settings_path(config_dir);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let name = format!("{SETTINGS_FILE_NAME}.unusable-{stamp}");
    match std::fs::hard_link(&path, config_dir.join(&name)) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    }
    log::warn!("Unusable settings file was kept as {name}");
    if let Err(error) = std::fs::remove_file(&path) {
        log::warn!("Unusable settings file could not be removed after it was kept: {error}");
    }
    Ok(Some(name))
}

pub(super) fn save(config_dir: &Path, settings: &AppSettings) -> Result<()> {
    let content = toml::to_string(&SavedSettings::from(settings))
        .map_err(|error| AppError::General(format!("Failed to write app settings: {error}")))?;
    abb_media_pipeline::file_replace::write_atomically(
        &settings_path(config_dir),
        content.as_bytes(),
    )?;
    Ok(())
}

fn settings_path(config_dir: &Path) -> PathBuf {
    config_dir.join(SETTINGS_FILE_NAME)
}

#[derive(Serialize)]
struct SavedSettings {
    general: General,
    audio: Audio,
    output: Output,
    indexer: Indexer,
    startup: Startup,
}

#[derive(Serialize, Deserialize)]
struct Indexer {
    url: Option<String>,
    categories: Vec<u32>,
}

#[derive(Serialize)]
struct General {
    keep_awake_while_working: bool,
    press_quit_twice: bool,
    max_concurrent_jobs: AutoOr<usize>,
    default_acquisition_lane: ProviderId,
    aac_decoder: AacDecoder,
}

#[derive(Serialize)]
struct Startup {
    behavior: StartupBehavior,
    pinned: Option<Pinned>,
}

#[derive(Serialize, Deserialize)]
struct Pinned {
    max_concurrent_jobs: AutoOr<usize>,
    audio: Audio,
    output: Output,
}

#[derive(Serialize, Deserialize)]
struct Audio {
    format: AudiobookFormat,
    intent: AudioIntent,
    sample_rate: AutoOr<u32>,
    encoder: Encoder,
}

#[derive(Serialize, Deserialize)]
struct Encoder {
    #[serde(rename = "type")]
    encoder_type: EncoderType,
    bitrate_kbps: u16,
    bitrate_mode: Mode,
    vbr_quality: Option<u16>,
    channels: ChannelConfig,
    native_aac_speed: u8,
    faac_profile: FaacProfile,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
enum AutoOr<T> {
    Auto(AutoWord),
    Value(T),
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AutoWord {
    Auto,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Cbr,
    Cvbr,
    Abr,
    Vbr,
    VbrTarget,
}

impl From<ConcurrencyPreference> for AutoOr<usize> {
    fn from(preference: ConcurrencyPreference) -> Self {
        match preference {
            ConcurrencyPreference::Auto => Self::Auto(AutoWord::Auto),
            ConcurrencyPreference::Fixed(count) => Self::Value(count),
        }
    }
}

fn job_limit(saved: AutoOr<usize>) -> std::result::Result<ConcurrencyPreference, String> {
    let preference = match saved {
        AutoOr::Auto(_) => ConcurrencyPreference::Auto,
        AutoOr::Value(count) => ConcurrencyPreference::Fixed(count),
    };
    preference.validate().map_err(|error| error.to_string())?;
    Ok(preference)
}

impl From<SampleRateConfig> for AutoOr<u32> {
    fn from(rate: SampleRateConfig) -> Self {
        match rate {
            SampleRateConfig::Auto => Self::Auto(AutoWord::Auto),
            SampleRateConfig::Explicit(hz) => Self::Value(hz),
        }
    }
}

impl From<AutoOr<u32>> for SampleRateConfig {
    fn from(saved: AutoOr<u32>) -> Self {
        match saved {
            AutoOr::Auto(_) => Self::Auto,
            AutoOr::Value(hz) => Self::Explicit(hz),
        }
    }
}

fn split_mode(mode: BitrateMode) -> (Mode, Option<u16>) {
    match mode {
        BitrateMode::Cbr => (Mode::Cbr, None),
        BitrateMode::Cvbr => (Mode::Cvbr, None),
        BitrateMode::Abr => (Mode::Abr, None),
        BitrateMode::Vbr(quality) => (Mode::Vbr, Some(quality)),
        BitrateMode::VbrTarget => (Mode::VbrTarget, None),
    }
}

fn join_mode(mode: Mode, vbr_quality: Option<u16>) -> std::result::Result<BitrateMode, String> {
    Ok(match mode {
        Mode::Cbr => BitrateMode::Cbr,
        Mode::Cvbr => BitrateMode::Cvbr,
        Mode::Abr => BitrateMode::Abr,
        Mode::Vbr => BitrateMode::Vbr(vbr_quality.ok_or("VBR quality is missing")?),
        Mode::VbrTarget => BitrateMode::VbrTarget,
    })
}

#[derive(Serialize, Deserialize)]
struct Output {
    folder: Option<String>,
    naming: Naming,
}

#[derive(Serialize, Deserialize)]
struct Naming {
    preset: NamingPreset,
    include_year: bool,
    custom_template: Option<String>,
}

impl From<&AppSettings> for SavedSettings {
    fn from(settings: &AppSettings) -> Self {
        let AppSettings {
            keep_awake_while_working,
            press_quit_twice,
            max_concurrent_jobs,
            encoder_defaults,
            output_defaults,
            startup_behavior,
            pinned_defaults,
            default_acquisition_lane,
            aac_decoder,
            indexer_connection,
        } = settings;
        Self {
            general: General {
                keep_awake_while_working: *keep_awake_while_working,
                press_quit_twice: *press_quit_twice,
                max_concurrent_jobs: (*max_concurrent_jobs).into(),
                default_acquisition_lane: *default_acquisition_lane,
                aac_decoder: *aac_decoder,
            },
            audio: Audio::from(encoder_defaults),
            output: Output::from(output_defaults),
            indexer: Indexer {
                url: indexer_connection.base_url.clone(),
                categories: indexer_connection.category_ids.clone(),
            },
            startup: Startup {
                behavior: *startup_behavior,
                pinned: pinned_defaults.as_ref().map(|pinned| Pinned {
                    max_concurrent_jobs: pinned.max_concurrent_jobs.into(),
                    audio: Audio::from(&pinned.encoder_defaults),
                    output: Output::from(&pinned.output_defaults),
                }),
            },
        }
    }
}

impl TryFrom<Indexer> for IndexerConnection {
    type Error = String;

    fn try_from(indexer: Indexer) -> std::result::Result<Self, String> {
        let mut connection = Self {
            base_url: indexer.url,
            category_ids: indexer.categories,
        };
        connection.validate().map_err(|error| error.to_string())?;
        Ok(connection)
    }
}

impl TryFrom<Pinned> for PinnedDefaults {
    type Error = String;

    fn try_from(pinned: Pinned) -> std::result::Result<Self, String> {
        Ok(Self {
            max_concurrent_jobs: job_limit(pinned.max_concurrent_jobs)?,
            encoder_defaults: pinned.audio.try_into()?,
            output_defaults: pinned.output.into(),
        })
    }
}

impl From<&EncoderDefaults> for Audio {
    fn from(defaults: &EncoderDefaults) -> Self {
        let settings = &defaults.settings;
        let (bitrate_mode, vbr_quality) = split_mode(settings.bitrate_mode);
        Self {
            format: defaults.format,
            intent: defaults.intent,
            sample_rate: defaults.sample_rate.into(),
            encoder: Encoder {
                encoder_type: settings.encoder_type,
                bitrate_kbps: settings.bitrate_kbps,
                bitrate_mode,
                vbr_quality,
                channels: settings.channels,
                native_aac_speed: settings.native_aac_speed,
                faac_profile: settings.faac_profile,
            },
        }
    }
}

impl TryFrom<Audio> for EncoderDefaults {
    type Error = String;

    fn try_from(audio: Audio) -> std::result::Result<Self, String> {
        let encoder = audio.encoder;
        let mut defaults = Self {
            format: audio.format,
            intent: audio.intent,
            sample_rate: audio.sample_rate.into(),
            settings: EncoderSettings {
                encoder_type: encoder.encoder_type,
                bitrate_kbps: encoder.bitrate_kbps,
                bitrate_mode: join_mode(encoder.bitrate_mode, encoder.vbr_quality)?,
                channels: encoder.channels,
                native_aac_speed: encoder.native_aac_speed,
                faac_profile: encoder.faac_profile,
            },
        };
        defaults.validate().map_err(|error| error.to_string())?;
        Ok(defaults)
    }
}

impl From<&OutputDefaults> for Output {
    fn from(defaults: &OutputDefaults) -> Self {
        let naming = &defaults.output_naming;
        Self {
            folder: defaults.output_directory.clone(),
            naming: Naming {
                preset: naming.preset,
                include_year: naming.include_year,
                custom_template: naming.custom_template.clone(),
            },
        }
    }
}

impl From<Output> for OutputDefaults {
    fn from(output: Output) -> Self {
        let mut defaults = Self {
            output_directory: output.folder,
            output_naming: OutputNamingConfig {
                preset: output.naming.preset,
                include_year: output.naming.include_year,
                custom_template: output.naming.custom_template,
            },
        };
        defaults.normalize();
        defaults
    }
}

pub(super) fn readable(config_dir: &Path) -> Result<()> {
    match std::fs::read(settings_path(config_dir)) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(super::runtime::not_read(&error)),
    }
}
