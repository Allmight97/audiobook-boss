use std::path::Path;
use std::sync::Arc;

use super::recovery::SaveSource;
use super::runtime::{not_kept, not_read};
use super::{
    storage, AppSettings, ConcurrencyPreference, EditStamp, EncoderDefaults, IndexerConnection,
    LatestEdit, OutputDefaults, SettingsIntent, SettingsOutcome, SettingsRecovery, SettingsStatus,
    SettingsUnit,
};
use crate::{AppError, AppErrorEnvelope};
use abb_media_pipeline::processing::JobRegistry;

pub(super) enum Change {
    Intent(SettingsIntent),
    IndexerConnection(IndexerConnection),
    Defaults {
        encoder_defaults: Option<EncoderDefaults>,
        output_defaults: Option<OutputDefaults>,
        stamp: EditStamp,
    },
}

#[derive(Debug, Clone)]
pub(super) enum Persistence {
    Saved,
    Unreadable {
        error: AppErrorEnvelope,
    },
    Pending {
        error: Option<AppErrorEnvelope>,
        aside: Aside,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) enum Aside {
    #[default]
    NotNeeded,
    Needed,
    Kept(String),
}

impl Persistence {
    fn unsaved(&self) -> Self {
        match self {
            Self::Saved | Self::Unreadable { .. } => Self::Pending {
                error: None,
                aside: Aside::NotNeeded,
            },
            Self::Pending { .. } => self.clone(),
        }
    }

    fn aside(&self) -> Aside {
        match self {
            Self::Saved | Self::Unreadable { .. } => Aside::NotNeeded,
            Self::Pending { aside, .. } => aside.clone(),
        }
    }
}

#[derive(Clone)]
struct Typed {
    output: OutputDefaults,
    stamp: EditStamp,
    latest: LatestEdit,
}

#[derive(Clone)]
pub(super) struct SettingsCore {
    pub(super) accepted: Arc<AppSettings>,
    pub(super) source: SaveSource,
    pub(super) persistence: Persistence,
    pub(super) recovery: Option<SettingsRecovery>,
    applied: EditStamp,
    typing: Option<Typed>,
    revision: u64,
    calls: u64,
    pub(super) generation: u64,
    pub(super) requested: u64,
    pub(super) attempted: u64,
}

#[derive(Debug, Clone)]
pub(super) struct View {
    pub(super) revision: u64,
    pub(super) settings: Arc<AppSettings>,
    pub(super) applied: EditStamp,
    pub(super) effective: usize,
    pub(super) status: SettingsStatus,
    pub(super) recovery: Option<SettingsRecovery>,
}

#[derive(Debug, Clone)]
pub(super) struct Call {
    pub(super) ticket: u64,
    pub(super) changed: bool,
    pub(super) outcome: SettingsOutcome,
    number: u64,
    view: View,
}

pub(super) struct Turn {
    pub(super) typed: Option<Call>,
    pub(super) call: Call,
}

#[derive(Clone)]
pub(super) struct Work {
    pub(super) through: u64,
    pub(super) task: Task,
}

#[derive(Clone)]
pub(super) enum Task {
    CheckReadable,
    Save(SaveJob),
}

#[derive(Clone)]
pub(super) struct SaveJob {
    pub(super) generation: u64,
    pub(super) settings: Arc<AppSettings>,
    pub(super) source: SaveSource,
    pub(super) aside: Aside,
}

pub(super) struct Done {
    pub(super) aside: Aside,
    pub(super) result: crate::Result<Option<SettingsRecovery>>,
}

impl Work {
    pub(super) fn run(&self, config_dir: &Path) -> Done {
        match &self.task {
            Task::CheckReadable => Done {
                aside: Aside::NotNeeded,
                result: storage::readable(config_dir).map(|()| None),
            },
            Task::Save(job) => job.run(config_dir),
        }
    }

    pub(super) fn failed(&self, error: AppError) -> Done {
        Done {
            aside: match &self.task {
                Task::CheckReadable => Aside::NotNeeded,
                Task::Save(job) => job.aside.clone(),
            },
            result: Err(error),
        }
    }
}

impl SaveJob {
    fn run(&self, config_dir: &Path) -> Done {
        self.run_with(config_dir, storage::save)
    }

    pub(super) fn run_with(
        &self,
        config_dir: &Path,
        save: impl FnOnce(&Path, &AppSettings) -> crate::Result<()>,
    ) -> Done {
        let mut aside = match &self.aside {
            Aside::Needed => match storage::set_aside(config_dir) {
                Ok(Some(name)) => Aside::Kept(name),
                Ok(None) => Aside::NotNeeded,
                Err(error) => {
                    return Done {
                        aside: Aside::Needed,
                        result: Err(not_kept(&error)),
                    }
                }
            },
            kept @ (Aside::NotNeeded | Aside::Kept(_)) => kept.clone(),
        };
        let result = match self.source.target(config_dir, (*self.settings).clone()) {
            Ok((target, found)) => {
                if let Some(name) = found
                    .as_ref()
                    .and_then(|recovery| recovery.set_aside_as.clone())
                {
                    aside = Aside::Kept(name);
                }
                save(config_dir, &target).map(|()| found)
            }
            Err(error) => Err(error),
        };
        Done { aside, result }
    }
}

pub(super) fn rejected(error: &AppError) -> SettingsOutcome {
    SettingsOutcome::Rejected {
        error: AppErrorEnvelope::from(error),
    }
}

impl SettingsCore {
    pub(super) fn new(loaded: storage::Loaded) -> Self {
        let mut accepted = loaded.settings;
        accepted.set_launch(accepted.startup_defaults());
        let mut source = SaveSource::Session;
        let mut persistence = Persistence::Saved;
        let mut set_aside_as = None;
        match loaded.issue {
            None => {}
            Some(storage::LoadIssue::CorruptSetAside(Ok(kept))) => set_aside_as = kept,
            Some(storage::LoadIssue::CorruptSetAside(Err(error))) => {
                persistence = Persistence::Pending {
                    error: Some(AppErrorEnvelope::from(&not_kept(&error))),
                    aside: Aside::Needed,
                };
            }
            Some(storage::LoadIssue::ReadFailed(error)) => {
                source = SaveSource::Recover(Default::default());
                persistence = Persistence::Unreadable {
                    error: AppErrorEnvelope::from(&not_read(&error)),
                };
            }
        }
        Self {
            recovery: SettingsRecovery::found(&accepted, loaded.reset, set_aside_as),
            accepted: Arc::new(accepted),
            source,
            persistence,
            applied: EditStamp::default(),
            typing: None,
            revision: 0,
            calls: 0,
            generation: 0,
            requested: 0,
            attempted: 0,
        }
    }

    pub(super) fn status(&self) -> SettingsStatus {
        match &self.persistence {
            Persistence::Unreadable { error } => SettingsStatus::ReadFailed(error.clone()),
            Persistence::Pending {
                error: Some(error), ..
            } => SettingsStatus::SaveFailed(error.clone()),
            Persistence::Saved if matches!(self.source, SaveSource::Recover(_)) => {
                SettingsStatus::Recovered
            }
            Persistence::Saved | Persistence::Pending { error: None, .. } => {
                SettingsStatus::Current
            }
        }
    }

    pub(super) fn unsaved_error(&self) -> Option<AppErrorEnvelope> {
        match &self.persistence {
            Persistence::Saved | Persistence::Unreadable { .. } => None,
            Persistence::Pending { error, .. } => error.clone(),
        }
    }

    pub(super) fn view(&self, jobs: &JobRegistry) -> View {
        View {
            revision: self.revision,
            settings: Arc::clone(&self.accepted),
            applied: self.applied,
            effective: jobs.max_concurrent(),
            status: self.status(),
            recovery: self.recovery.clone(),
        }
    }

    pub(super) fn settled_view(&self, call: &Call, jobs: &JobRegistry) -> View {
        if call.number == self.calls {
            return self.view(jobs);
        }
        View {
            status: self.status(),
            recovery: self.recovery.clone(),
            ..call.view.clone()
        }
    }

    pub(super) fn bump(&mut self) {
        self.revision += 1;
    }

    pub(super) fn type_output(
        &mut self,
        output: OutputDefaults,
        stamp: EditStamp,
        latest: LatestEdit,
    ) {
        self.typing = Some(Typed {
            output,
            stamp,
            latest,
        });
    }

    pub(super) fn is_typing(&self, latest: &LatestEdit) -> bool {
        self.typing
            .as_ref()
            .is_some_and(|typed| typed.latest.same_edit(latest))
    }

    pub(super) fn settle_typing(&mut self, jobs: &JobRegistry) -> Option<Call> {
        let typed = self.typing.take()?;
        typed.latest.is_current().then(|| {
            self.record(
                Change::Defaults {
                    encoder_defaults: None,
                    output_defaults: Some(typed.output),
                    stamp: typed.stamp,
                },
                jobs,
            )
        })
    }

    pub(super) fn call(&mut self, change: Change, jobs: &JobRegistry) -> Turn {
        Turn {
            typed: self.settle_typing(jobs),
            call: self.record(change, jobs),
        }
    }

    pub(super) fn begin_flush(&mut self, jobs: &JobRegistry) -> (Option<Call>, u64) {
        let typed = self.settle_typing(jobs);
        if matches!(self.persistence, Persistence::Pending { .. }) {
            self.requested += 1;
        }
        (typed, self.requested)
    }

    fn record(&mut self, change: Change, jobs: &JobRegistry) -> Call {
        let generation = self.generation;
        let outcome = self.apply(change, jobs);
        self.calls += 1;
        self.bump();
        Call {
            ticket: self.requested,
            changed: self.generation != generation,
            outcome,
            number: self.calls,
            view: self.view(jobs),
        }
    }

    fn apply(&mut self, change: Change, jobs: &JobRegistry) -> SettingsOutcome {
        match change {
            Change::Intent(intent) => self.apply_intent(intent, jobs),
            Change::IndexerConnection(connection) => self
                .accept(Some(SettingsUnit::IndexerConnection), |settings| {
                    settings.indexer_connection = connection
                }),
            Change::Defaults {
                encoder_defaults,
                output_defaults,
                stamp,
            } => {
                if encoder_defaults.is_some() {
                    self.applied.audio = self.applied.audio.max(stamp.audio);
                }
                if output_defaults.is_some() {
                    self.applied.output = self.applied.output.max(stamp.output);
                }
                self.accept(None, |settings| {
                    if let Some(encoder_defaults) = encoder_defaults {
                        settings.encoder_defaults = encoder_defaults;
                    }
                    if let Some(output_defaults) = output_defaults {
                        settings.output_defaults = output_defaults;
                    }
                })
            }
        }
    }

    fn apply_intent(&mut self, intent: SettingsIntent, jobs: &JobRegistry) -> SettingsOutcome {
        match intent {
            SettingsIntent::SetDefaultAcquisitionLane { lane } => self
                .accept(Some(SettingsUnit::AcquisitionLane), |settings| {
                    settings.default_acquisition_lane = lane
                }),
            SettingsIntent::SetConcurrency { preference } => self.set_concurrency(preference, jobs),
            SettingsIntent::SetKeepAwake { enabled } => self
                .accept(Some(SettingsUnit::KeepAwake), |settings| {
                    settings.keep_awake_while_working = enabled
                }),
            SettingsIntent::SetPressQuitTwice { enabled } => self
                .accept(Some(SettingsUnit::PressQuitTwice), |settings| {
                    settings.press_quit_twice = enabled
                }),
            SettingsIntent::SetAacDecoder { decoder } => self
                .accept(Some(SettingsUnit::AacDecoder), |settings| {
                    settings.aac_decoder = decoder
                }),
            SettingsIntent::SetStartupBehavior { behavior } => self
                .accept(Some(SettingsUnit::StartupBehavior), |settings| {
                    settings.startup_behavior = behavior
                }),
            SettingsIntent::PinCurrentDefaults => {
                let pinned = self.accepted.launch();
                self.accept(Some(SettingsUnit::PinnedDefaults), |settings| {
                    settings.pinned_defaults = Some(pinned)
                })
            }
            SettingsIntent::Retry => {
                if !matches!(self.persistence, Persistence::Saved) {
                    self.requested += 1;
                }
                SettingsOutcome::Applied
            }
            SettingsIntent::Reset => self.reset(jobs),
        }
    }

    fn accept(
        &mut self,
        unit: Option<SettingsUnit>,
        change: impl FnOnce(&mut AppSettings),
    ) -> SettingsOutcome {
        let next = match self.accepted.changed(change) {
            Ok(next) => next,
            Err(error) => return rejected(&error),
        };
        self.source.record(unit, &self.accepted, &next);
        self.replace(next, self.persistence.unsaved());
        SettingsOutcome::Applied
    }

    fn replace(&mut self, next: AppSettings, persistence: Persistence) {
        self.accepted = Arc::new(next);
        self.persistence = persistence;
        self.recovery = None;
        self.generation += 1;
        self.requested += 1;
    }

    fn set_concurrency(
        &mut self,
        preference: ConcurrencyPreference,
        jobs: &JobRegistry,
    ) -> SettingsOutcome {
        if let Err(error) = preference.validate() {
            return rejected(&error);
        }
        let requested = preference.requested_value(JobRegistry::default_max());
        let effective = match jobs.update_max_concurrent(requested) {
            Ok(effective) => effective,
            Err(error) => return rejected(&AppError::from(error)),
        };
        let accepted = preference.accepted(effective);
        self.accept(Some(SettingsUnit::JobLimit), |settings| {
            settings.max_concurrent_jobs = accepted
        })
    }

    fn reset(&mut self, jobs: &JobRegistry) -> SettingsOutcome {
        if jobs.reset_to_auto().is_err() {
            return rejected(&AppError::InvalidInput(
                "Settings can't be reset while exports are running. Try again when they finish."
                    .to_string(),
            ));
        }
        if matches!(self.source, SaveSource::Recover(_)) {
            self.source = SaveSource::Reset;
        }
        let aside = self.persistence.aside();
        self.replace(
            AppSettings::default(),
            Persistence::Pending { error: None, aside },
        );
        SettingsOutcome::Applied
    }

    pub(super) fn next_work(&self, ticket: u64) -> Option<Work> {
        if self.attempted >= ticket {
            return None;
        }
        let task = match &self.persistence {
            Persistence::Saved => return None,
            Persistence::Unreadable { .. } => Task::CheckReadable,
            Persistence::Pending { aside, .. } => Task::Save(SaveJob {
                generation: self.generation,
                settings: Arc::clone(&self.accepted),
                source: self.source.clone(),
                aside: aside.clone(),
            }),
        };
        Some(Work {
            through: self.requested,
            task,
        })
    }

    pub(super) fn finish(&mut self, work: &Work, done: Done) {
        if self.attempted >= work.through {
            return;
        }
        match &work.task {
            Task::CheckReadable => self.finish_check(done.result),
            Task::Save(job) => self.finish_save(job, done),
        }
        self.attempted = match self.persistence {
            Persistence::Saved => self.requested,
            Persistence::Unreadable { .. } | Persistence::Pending { .. } => work.through,
        };
        self.bump();
    }

    fn finish_check(&mut self, result: crate::Result<Option<SettingsRecovery>>) {
        if matches!(self.persistence, Persistence::Unreadable { .. }) {
            self.persistence = match result {
                Ok(_) => Persistence::Saved,
                Err(error) => Persistence::Unreadable {
                    error: AppErrorEnvelope::from(&error),
                },
            };
        }
    }

    fn finish_save(&mut self, job: &SaveJob, done: Done) {
        let found = match done.result {
            Ok(found) => found,
            Err(error) => {
                log::warn!("App settings were not saved: {error}");
                self.persistence = Persistence::Pending {
                    error: Some(AppErrorEnvelope::from(&error)),
                    aside: done.aside,
                };
                return;
            }
        };
        let newest = job.generation == self.generation;
        if let Some(found) = found {
            if newest {
                self.recovery = Some(found);
            } else if found.set_aside_as.is_some() {
                self.recovery.get_or_insert_default().set_aside_as = found.set_aside_as;
            }
        }
        if let Aside::Kept(name) = done.aside {
            self.recovery.get_or_insert_default().set_aside_as = Some(name);
        }
        if matches!(job.source, SaveSource::Reset) {
            self.source = SaveSource::Session;
        }
        self.persistence = if newest {
            Persistence::Saved
        } else {
            Persistence::Pending {
                error: None,
                aside: Aside::NotNeeded,
            }
        };
    }
}

#[cfg(test)]
impl SettingsCore {
    pub(super) fn typed_output(&self) -> Option<&OutputDefaults> {
        self.typing.as_ref().map(|typed| &typed.output)
    }
}
