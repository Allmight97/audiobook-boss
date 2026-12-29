use super::runtime::{not_kept, not_read};
use super::storage::{self, LoadIssue};
use super::{AppSettings, SettingsRecovery, SettingsUnit};

#[derive(Debug, Clone, Default)]
pub(super) enum SaveSource {
    #[default]
    Session,
    Recover(Edits),
    Reset,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Edits {
    units: Vec<SettingsUnit>,
    defaults: DefaultEdits,
}

macro_rules! default_edits {
    ($($name:ident => $($field:ident).+),+ $(,)?) => {
        #[derive(Debug, Clone, Default)]
        struct DefaultEdits { $($name: bool),+ }

        impl DefaultEdits {
            fn record(&mut self, old: &AppSettings, new: &AppSettings) {
                $(self.$name |= old.$($field).+ != new.$($field).+;)+
            }

            fn apply(&self, saved: &mut AppSettings, live: &AppSettings) {
                $(if self.$name {saved.$($field).+.clone_from(&live.$($field).+);})+
            }
        }
    };
}

default_edits! {
    folder => output_defaults.output_directory,
    preset => output_defaults.output_naming.preset,
    year => output_defaults.output_naming.include_year,
    template => output_defaults.output_naming.custom_template,
    intent => encoder_defaults.intent,
    rate => encoder_defaults.sample_rate,
    format => encoder_defaults.format,
    encoder => encoder_defaults.settings.encoder_type,
    bitrate => encoder_defaults.settings.bitrate_kbps,
    mode => encoder_defaults.settings.bitrate_mode,
    profile => encoder_defaults.settings.faac_profile,
    channels => encoder_defaults.settings.channels,
    speed => encoder_defaults.settings.native_aac_speed,
}

impl SaveSource {
    pub(super) fn record(
        &mut self,
        unit: Option<SettingsUnit>,
        old: &AppSettings,
        new: &AppSettings,
    ) {
        let Self::Recover(edits) = self else { return };
        match unit {
            Some(unit) if !edits.units.contains(&unit) => edits.units.push(unit),
            Some(_) => {}
            None => edits.defaults.record(old, new),
        }
    }

    pub(super) fn target(
        &self,
        dir: &std::path::Path,
        live: AppSettings,
    ) -> crate::Result<(AppSettings, Option<SettingsRecovery>)> {
        match self {
            Self::Session => Ok((live, None)),
            Self::Reset => {
                let (_, found) = reload(dir)?;
                let kept =
                    found
                        .and_then(|found| found.set_aside_as)
                        .map(|name| SettingsRecovery {
                            reset: Vec::new(),
                            set_aside_as: Some(name),
                        });
                Ok((live, kept))
            }
            Self::Recover(edits) => {
                let (saved, found) = reload(dir)?;
                Ok((edits.merged(&saved, &live)?, found))
            }
        }
    }
}

fn reload(dir: &std::path::Path) -> crate::Result<(AppSettings, Option<SettingsRecovery>)> {
    let loaded = storage::load(dir);
    let set_aside_as = match loaded.issue {
        None => None,
        Some(LoadIssue::CorruptSetAside(Ok(kept))) => kept,
        Some(LoadIssue::CorruptSetAside(Err(error))) => return Err(not_kept(&error)),
        Some(LoadIssue::ReadFailed(error)) => return Err(not_read(&error)),
    };
    let found = SettingsRecovery::found(&loaded.settings, loaded.reset, set_aside_as);
    Ok((loaded.settings, found))
}

impl Edits {
    pub(super) fn merged(
        &self,
        saved: &AppSettings,
        live: &AppSettings,
    ) -> crate::Result<AppSettings> {
        saved.changed(|s| {
            self.apply(s, live);
            if s.encoder_defaults.clone().validate().is_err() {
                s.encoder_defaults.clone_from(&live.encoder_defaults);
            }
        })
    }

    fn apply(&self, saved: &mut AppSettings, live: &AppSettings) {
        for unit in &self.units {
            match unit {
                SettingsUnit::KeepAwake => {
                    saved.keep_awake_while_working = live.keep_awake_while_working
                }
                SettingsUnit::PressQuitTwice => saved.press_quit_twice = live.press_quit_twice,
                SettingsUnit::JobLimit => saved.max_concurrent_jobs = live.max_concurrent_jobs,
                SettingsUnit::AcquisitionLane => {
                    saved.default_acquisition_lane = live.default_acquisition_lane
                }
                SettingsUnit::AacDecoder => saved.aac_decoder = live.aac_decoder,
                SettingsUnit::IndexerConnection => saved
                    .indexer_connection
                    .clone_from(&live.indexer_connection),
                SettingsUnit::EncoderDefaults | SettingsUnit::OutputDefaults => {}
                SettingsUnit::StartupBehavior => saved.startup_behavior = live.startup_behavior,
                SettingsUnit::PinnedDefaults => {
                    saved.pinned_defaults.clone_from(&live.pinned_defaults)
                }
            }
        }
        self.defaults.apply(saved, live);
    }
}
