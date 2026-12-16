use super::{AppSettings, SettingsUnit};

#[derive(Clone, Default)]
pub(super) enum SaveSource {
    #[default]
    Session,
    Recover(Edits),
    Reset,
}

#[derive(Clone, Default)]
pub(super) struct Edits {
    units: Vec<SettingsUnit>,
    defaults: DefaultEdits,
}

macro_rules! default_edits {
    ($($name:ident => $($field:ident).+),+ $(,)?) => {
        #[derive(Clone, Default)]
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
    ) -> crate::Result<AppSettings> {
        match self {
            Self::Session => Ok(live),
            Self::Reset => {
                super::storage::reread(dir)?;
                Ok(live)
            }
            Self::Recover(edits) => {
                let saved = super::storage::reread(dir)?;
                saved.changed(|s| {
                    edits.apply(s, &live);
                    if s.encoder_defaults.clone().validate().is_err() {
                        s.encoder_defaults.clone_from(&live.encoder_defaults);
                    }
                })
            }
        }
    }
}

impl Edits {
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
