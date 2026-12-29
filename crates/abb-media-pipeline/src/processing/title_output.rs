use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::errors::{MediaError, Result};
use crate::execution::{PublishGate, PublishedOutput};
use crate::metadata::{
    plan_metadata_outcome_from, AudiobookMetadata, MetadataIntentPatch, PassthroughSource, PatchOp,
};
use crate::output_artifact::{lock_output_file, FileIdentity, OutputNamingConfig};
use crate::processing::plan::{output_path_for, NamingInputs};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputUpdateStatus {
    Waiting,
    Applied,
    Failed { message: String },
    NotApplied,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputUpdate {
    pub revision: u64,
    pub status: OutputUpdateStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagWrite {
    Queued,
    Written,
    Superseded,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateReply {
    Unchanged,
    Accepted { write: TagWrite, elsewhere: bool },
    MovesOutput { from: PathBuf, to: PathBuf },
    NoOutput,
}

#[derive(Debug, Clone)]
pub struct TitleOutputPlan {
    pub anchor: PathBuf,
    pub sources: Vec<PassthroughSource>,
    pub base: AudiobookMetadata,
    pub accepted: Option<MetadataIntentPatch>,
    pub output_dir: PathBuf,
    pub naming: OutputNamingConfig,
    pub extension: String,
    pub requested: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
struct Tags {
    text: AudiobookMetadata,
    cover: Option<PatchOp<Vec<u8>>>,
}

#[derive(Debug)]
enum Phase {
    Pending,
    Published {
        path: PathBuf,
        identity: Option<FileIdentity>,
    },
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Settled {
    Pending,
    Published,
    Ended,
}

struct MoveOffer {
    revision: u64,
    tags: Tags,
    location: PathBuf,
}

struct State {
    carried: Tags,
    wanted: Option<(u64, Tags)>,
    phase: Phase,
    update: Option<OutputUpdate>,
    newest: u64,
    moving: Option<MoveOffer>,
    kept_location: Option<PathBuf>,
}

type Writer = dyn Fn(&Path, &MetadataIntentPatch) -> Result<()> + Send + Sync;
type Listener = dyn Fn(Option<OutputUpdate>) + Send + Sync;

pub struct TitleOutput {
    plan: TitleOutputPlan,
    state: Mutex<State>,
    writing: Mutex<()>,
    settled: tokio::sync::watch::Sender<Settled>,
    on_change: OnceLock<Box<Listener>>,
    write: Box<Writer>,
}

impl std::fmt::Debug for TitleOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TitleOutput")
            .field("requested", &self.plan.requested)
            .finish_non_exhaustive()
    }
}

impl TitleOutput {
    pub fn new(plan: TitleOutputPlan) -> Result<Arc<Self>> {
        Self::with_writer(plan, Box::new(crate::metadata::save_metadata_intent))
    }

    fn with_writer(plan: TitleOutputPlan, write: Box<Writer>) -> Result<Arc<Self>> {
        let carried = plan.tags(plan.accepted.as_ref())?.0;
        Ok(Arc::new(Self {
            plan,
            state: Mutex::new(State {
                carried,
                wanted: None,
                phase: Phase::Pending,
                update: None,
                newest: 0,
                moving: None,
                kept_location: None,
            }),
            writing: Mutex::new(()),
            settled: tokio::sync::watch::channel(Settled::Pending).0,
            on_change: OnceLock::new(),
            write,
        }))
    }

    pub fn on_change(&self, listener: Box<Listener>) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "set once when the work runtime creates the title output"
        )]
        let _ = self.on_change.set(listener);
    }

    fn update_state(&self) -> Option<OutputUpdate> {
        self.lock().update.clone()
    }

    pub fn is_published_with(&self, intent: &MetadataIntentPatch) -> bool {
        let Ok((tags, _)) = self.plan.tags(Some(intent)) else {
            return false;
        };
        let state = self.lock();
        matches!(state.phase, Phase::Published { .. })
            && state.wanted.is_none()
            && state.carried == tags
    }

    pub fn update(&self, revision: u64, intent: &MetadataIntentPatch) -> Result<UpdateReply> {
        let (tags, location) = self.plan.tags(Some(intent))?;
        let mut state = self.lock();
        if revision < state.newest {
            return Ok(UpdateReply::Unchanged);
        }
        state.newest = revision;
        let target = state
            .wanted
            .as_ref()
            .map_or(&state.carried, |(_, tags)| tags);
        match &state.phase {
            Phase::Ended => Ok(UpdateReply::NoOutput),
            _ if *target == tags => Ok(UpdateReply::Unchanged),
            Phase::Pending
                if location != self.plan.requested
                    && state.kept_location.as_ref() != Some(&location) =>
            {
                state.moving = Some(MoveOffer {
                    revision,
                    tags,
                    location: location.clone(),
                });
                Ok(UpdateReply::MovesOutput {
                    from: self.plan.requested.clone(),
                    to: location,
                })
            }
            Phase::Pending | Phase::Published { .. } => {
                state.moving = None;
                Ok(UpdateReply::Accepted {
                    write: self.accept(state, revision, tags),
                    elsewhere: location != self.plan.requested,
                })
            }
        }
    }

    pub fn keep_location(&self, revision: u64) -> Result<TagWrite> {
        let mut state = self.lock();
        if matches!(state.phase, Phase::Ended) {
            return Err(MediaError::InvalidInput(
                "This export ended without an output.".into(),
            ));
        }
        let Some(offer) = state.moving.take() else {
            return Err(MediaError::InvalidInput(
                "That location offer is no longer pending.".into(),
            ));
        };
        if offer.revision != revision || state.newest != revision {
            state.moving = Some(offer);
            return Err(MediaError::InvalidInput(
                "That location offer was replaced by a newer Save.".into(),
            ));
        }
        state.kept_location = Some(offer.location);
        Ok(self.accept(state, revision, offer.tags))
    }

    fn accept(
        &self,
        mut state: std::sync::MutexGuard<'_, State>,
        revision: u64,
        tags: Tags,
    ) -> TagWrite {
        let published = matches!(state.phase, Phase::Published { .. });
        state.wanted = Some((revision, tags));
        state.update = Some(OutputUpdate {
            revision,
            status: OutputUpdateStatus::Waiting,
        });
        drop(state);
        self.notify();
        if !published {
            return TagWrite::Queued;
        }
        let _title = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        self.write_published();
        let state = self.lock();
        match state
            .update
            .as_ref()
            .filter(|update| update.revision == revision)
            .map(|update| &update.status)
        {
            Some(OutputUpdateStatus::Applied) => TagWrite::Written,
            Some(OutputUpdateStatus::Failed { message }) => TagWrite::Failed(message.clone()),
            None => TagWrite::Superseded,
            Some(OutputUpdateStatus::Waiting | OutputUpdateStatus::NotApplied) => {
                TagWrite::Failed("ABB could not confirm the tag update.".into())
            }
        }
    }

    fn write_published(&self) {
        let (path, identity) = match &self.lock().phase {
            Phase::Published { path, identity } => (path.clone(), *identity),
            Phase::Pending | Phase::Ended => return,
        };
        let _file = lock_output_file(&path);
        let Some(identity) = identity else {
            self.fail_wanted("ABB could not capture this published output's identity; its tags cannot be safely updated.".into());
            return;
        };
        if FileIdentity::of(&path).ok() != Some(identity) {
            self.fail_wanted("The output changed since ABB wrote it.".to_string());
            return;
        }
        self.write_wanted(&path);
        self.record_identity(&path);
    }

    pub fn end(&self) {
        let mut state = self.lock();
        let unpublished = matches!(state.phase, Phase::Pending);
        if unpublished {
            state.phase = Phase::Ended;
            if state.wanted.take().is_some() {
                if let Some(update) = &mut state.update {
                    update.status = OutputUpdateStatus::NotApplied;
                }
            }
        }
        drop(state);
        if unpublished {
            self.settled.send_replace(Settled::Ended);
            self.notify();
        }
    }

    pub async fn settled(&self) -> bool {
        let mut settled = self.settled.subscribe();
        let published = matches!(
            settled.wait_for(|state| *state != Settled::Pending).await,
            Ok(state) if *state == Settled::Published
        );
        published
    }

    fn write_wanted(&self, path: &Path) {
        loop {
            let (revision, tags, carried) = {
                let state = self.lock();
                let Some((revision, tags)) = state.wanted.clone() else {
                    return;
                };
                (revision, tags, state.carried.clone())
            };
            let written = self.plan.patch_between(&carried, &tags).and_then(|patch| {
                match patch.is_actionable() {
                    true => (self.write)(path, &patch),
                    false => Ok(()),
                }
            });
            let mut state = self.lock();
            let current = state.wanted.as_ref().map(|(newest, _)| *newest) == Some(revision);
            match written {
                Ok(()) => {
                    state.carried = tags;
                    if current {
                        state.wanted = None;
                        state.update = Some(OutputUpdate {
                            revision,
                            status: OutputUpdateStatus::Applied,
                        });
                    }
                }
                Err(error) => {
                    log::warn!("title_output status=write_failed err={error}");
                    if current {
                        state.wanted = None;
                        state.update = Some(OutputUpdate {
                            revision,
                            status: OutputUpdateStatus::Failed {
                                message: error.to_string(),
                            },
                        });
                    }
                }
            }
            drop(state);
            self.notify();
        }
    }

    fn fail_wanted(&self, message: String) {
        let mut state = self.lock();
        if let Some((revision, _)) = state.wanted.take() {
            state.update = Some(OutputUpdate {
                revision,
                status: OutputUpdateStatus::Failed { message },
            });
        }
        drop(state);
        self.notify();
    }

    fn record_identity(&self, path: &Path) {
        if let Ok(identity) = FileIdentity::of(path) {
            if let Phase::Published {
                identity: recorded, ..
            } = &mut self.lock().phase
            {
                *recorded = Some(identity);
            }
        }
    }

    fn notify(&self) {
        if let Some(listener) = self.on_change.get() {
            listener(self.update_state());
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl PublishGate for TitleOutput {
    fn publish(
        &self,
        staged: &Path,
        final_path: &Path,
        commit: &mut dyn FnMut() -> Result<PublishedOutput>,
    ) -> Result<PublishedOutput> {
        let _title = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let _file = lock_output_file(final_path);
        self.write_wanted(staged);
        let value = commit()?;
        let published = value.path.clone();
        let identity = FileIdentity::of(&published)
            .map_err(|error| {
                log::warn!("title_output status=identity_unreadable err={error}");
            })
            .ok();
        self.lock().phase = Phase::Published {
            path: published.clone(),
            identity,
        };
        if identity.is_some() {
            self.write_wanted(&published);
            self.record_identity(&published);
        } else {
            self.fail_wanted("The output was published, but ABB could not capture its identity. Its tags were not updated after publication.".into());
        }
        self.settled.send_replace(Settled::Published);
        Ok(value)
    }
}

impl TitleOutputPlan {
    fn tags(&self, intent: Option<&MetadataIntentPatch>) -> Result<(Tags, PathBuf)> {
        let outcome = plan_metadata_outcome_from(self.base.clone(), intent)?;
        let mut text = outcome.effective_metadata;
        text.cover_art = None;
        let location = output_path_for(
            NamingInputs {
                base_dir: &self.output_dir,
                naming: &self.naming,
                anchor: &self.anchor,
            },
            &outcome.naming_metadata,
            &self.extension,
        )?;
        let tags = Tags {
            text,
            cover: intent.and_then(|intent| intent.cover_art.clone()),
        };
        Ok((tags, location))
    }

    fn patch_between(&self, from: &Tags, to: &Tags) -> Result<MetadataIntentPatch> {
        let mut patch = MetadataIntentPatch::between(&from.text, &to.text);
        if from.cover != to.cover {
            patch.cover_art = Some(match &to.cover {
                Some(PatchOp::Set(bytes)) => {
                    PatchOp::Set(crate::metadata::prepare_cover_art_for_write(bytes)?)
                }
                Some(PatchOp::Clear) => PatchOp::Clear,
                None => match self.source_cover()? {
                    Some(bytes) => PatchOp::Set(bytes),
                    None => PatchOp::Clear,
                },
            });
        }
        Ok(patch)
    }

    fn source_cover(&self) -> Result<Option<Vec<u8>>> {
        let own = self.base.cover_art.clone();
        let cover =
            own.or_else(|| crate::metadata::extract_passthrough_metadata(&self.sources).cover_art);
        cover
            .map(|bytes| crate::metadata::prepare_cover_art_for_write(&bytes))
            .transpose()
            .map_err(|error| {
                MediaError::General(format!("Cannot prepare the source cover: {error}"))
            })
    }
}

#[cfg(test)]
#[path = "title_output_tests.rs"]
mod tests;
