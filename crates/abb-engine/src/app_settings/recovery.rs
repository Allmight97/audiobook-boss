use super::{AppSettings, SettingsUnit};
use abb_media_pipeline::output_artifact::NamingPreset;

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
    directory: Option<Option<String>>,
    template: Option<Option<String>>,
    preset: Option<NamingPreset>,
    year: Option<bool>,
}

impl SaveSource {
    pub(super) fn record(&mut self, unit: SettingsUnit, old: &AppSettings, new: &AppSettings) {
        let Self::Recover(edits) = self else { return };
        if !edits.units.contains(&unit) {
            edits.units.push(unit);
        }
        if unit == SettingsUnit::OutputDefaults {
            let before = &old.output_defaults;
            let after = &new.output_defaults;
            if before.output_directory != after.output_directory {
                edits.directory = Some(after.output_directory.clone());
            }
            let (a, b) = (&before.output_naming, &after.output_naming);
            if a.custom_template != b.custom_template {
                edits.template = Some(b.custom_template.clone());
            }
            if a.preset != b.preset {
                edits.preset = Some(b.preset);
            }
            if a.include_year != b.include_year {
                edits.year = Some(b.include_year);
            }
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
                saved.changed(|s| edits.apply(s, &live))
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
                SettingsUnit::EncoderDefaults => {
                    saved.encoder_defaults.clone_from(&live.encoder_defaults)
                }
                SettingsUnit::StartupBehavior => saved.startup_behavior = live.startup_behavior,
                SettingsUnit::PinnedDefaults => {
                    saved.pinned_defaults.clone_from(&live.pinned_defaults)
                }
                SettingsUnit::OutputDefaults => {
                    let output = &mut saved.output_defaults;
                    if let Some(dir) = &self.directory {
                        output.output_directory.clone_from(dir);
                    }
                    if let Some(template) = &self.template {
                        output.output_naming.custom_template.clone_from(template);
                    }
                    if let Some(preset) = self.preset {
                        output.output_naming.preset = preset;
                    }
                    if let Some(year) = self.year {
                        output.output_naming.include_year = year;
                    }
                }
            }
        }
    }
}
