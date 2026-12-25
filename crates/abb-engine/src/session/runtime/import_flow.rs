use std::ops::ControlFlow;
use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use super::{blocking, Bound, Rest, Session};
use crate::session::intent::SessionOutcome;
use crate::session::state::{ImportRun, Landing, SessionState};
use crate::session::working_set::InputNotice;
use crate::{AppErrorEnvelope, Result};
use abb_media_pipeline::audio;
use abb_media_pipeline::audio::{AudioFile, InspectedFile};
use abb_media_pipeline::metadata::AudiobookMetadata;

const LIST_REFRESH: Duration = Duration::from_millis(50);

impl Session {
    fn import_failed(&self, notice: InputNotice) -> SessionOutcome {
        self.transition(|state| state.working_set.set_notice(notice));
        SessionOutcome::Applied
    }

    pub(super) fn begin_import(&self, paths: Vec<String>) -> Rest {
        if self.lock().list_locked() {
            return Rest::Done(self.import_failed(InputNotice::OrderLocked));
        }
        self.accept_import(paths)
    }

    fn accept_import(&self, paths: Vec<String>) -> Rest {
        Rest::Import {
            paths,
            accepted_after: self.lock().working_set.clears(),
            turn: self.inner.imports.take(),
        }
    }

    pub(crate) fn import_opened(&self, paths: Vec<PathBuf>) -> Result<()> {
        let paths = paths
            .into_iter()
            .map(|path| path.into_os_string().into_string().map_err(|_| crate::AppError::InvalidInput("An opened path is not valid UTF-8. Rename the file or folder and try again.".into())))
            .collect::<Result<Vec<_>>>()?;
        self.inner.deps.tasks.admit(|| {
            let rest = self.accept_import(paths);
            let session = self.clone();
            self.inner.deps.tasks.spawn(async move {
                session.complete(rest).await;
            });
        })
    }

    pub(super) async fn import(
        &self,
        paths: Vec<String>,
        accepted_after: u64,
        turn: crate::session::import_order::Turn,
    ) -> SessionOutcome {
        let _in_order = self.inner.imports.wait(turn).await;

        let inputs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let discovery =
            match blocking(move || Ok(audio::discover_audio_import_paths(&inputs))).await {
                Ok(discovery) => discovery,
                Err(error) => {
                    return self.import_failed(InputNotice::AnalysisFailed {
                        error: AppErrorEnvelope::from(&error),
                    })
                }
            };
        let discovered = discovery.paths;
        let companions = discovery.companions;
        let skipped: Vec<_> = discovery
            .skipped
            .iter()
            .map(|(path, error)| audio::SkippedImportPath::new(path, error))
            .collect();
        if discovered.is_empty() {
            return self.import_failed(if skipped.is_empty() {
                InputNotice::NoSupportedFiles {
                    formats_text: audio::supported_audio_import_formats_text(),
                }
            } else {
                InputNotice::SkippedPaths { skipped }
            });
        }
        let run = ImportRun::new(accepted_after, discovered.len(), companions, skipped);
        let aac_decoder = self.inner.deps.settings.aac_decoder();
        let (sender, arrivals) = tokio::sync::mpsc::unbounded_channel();
        let (bound_sender, bound) = tokio::sync::mpsc::unbounded_channel();
        let inspect = blocking(move || {
            audio::inspect_files(&discovered, aac_decoder, |inspected| {
                match sender.send(inspected) {
                    Ok(()) => ControlFlow::Continue(()),
                    Err(_) => ControlFlow::Break(()),
                }
            });
            Ok(())
        });
        let (inspected, (), ()) = tokio::join!(
            inspect,
            self.land_arrivals(run, arrivals, bound_sender),
            self.complete_reads_as_bound(bound),
        );
        match inspected {
            Ok(()) => SessionOutcome::Applied,
            Err(error) => self.import_failed(InputNotice::AnalysisFailed {
                error: AppErrorEnvelope::from(&error),
            }),
        }
    }

    async fn land_arrivals(
        &self,
        mut run: ImportRun,
        mut arrivals: UnboundedReceiver<InspectedFile>,
        reads: UnboundedSender<Bound>,
    ) {
        while let Some(first) = arrivals.recv().await {
            let mut batch = vec![first];
            while let Ok(next) = arrivals.try_recv() {
                batch.push(next);
            }
            let (mut files, mut tags) = self.keep_import_reads(batch);
            let (landing, bound) = self
                .when_list_unlocked(|state| {
                    let landing = state.land_import(&mut run, std::mem::take(&mut files));
                    state.note_imported_tags(std::mem::take(&mut tags));
                    (landing, Bound::rebind(state))
                })
                .await;
            self.publish();
            if !bound.reads.is_empty() && reads.send(bound).is_err() {
                return;
            }
            if landing == Landing::Finished {
                return;
            }
            tokio::time::sleep(LIST_REFRESH).await;
        }
    }

    async fn complete_reads_as_bound(&self, mut bound: UnboundedReceiver<Bound>) {
        while let Some(bound) = bound.recv().await {
            self.complete_reads(bound).await;
            self.publish();
        }
    }

    pub(super) fn keep_import_reads(
        &self,
        inspected: Vec<InspectedFile>,
    ) -> (Vec<AudioFile>, Vec<(PathBuf, AudiobookMetadata)>) {
        let mut files = Vec::with_capacity(inspected.len());
        let mut tags = Vec::with_capacity(inspected.len());
        for read in inspected {
            if let (Some(stat), Some(thumbnail)) = (&read.stat, read.thumbnail) {
                self.inner
                    .network
                    .covers
                    .remember_embedded(&read.file.path, stat, thumbnail);
            }
            if let Some(text) = read.tags {
                tags.push((read.file.path.clone(), text));
            }
            files.push(read.file);
        }
        (files, tags)
    }

    pub(super) async fn when_list_unlocked<T>(
        &self,
        mut apply: impl FnMut(&mut SessionState) -> T,
    ) -> T {
        loop {
            let unlocked = self.inner.list_unlocked.notified();
            tokio::pin!(unlocked);
            unlocked.as_mut().enable();
            let attempt = self.transition(|state| {
                if state.list_locked() {
                    return None;
                }
                Some(apply(state))
            });
            if let Some(result) = attempt {
                return result;
            }
            unlocked.await;
        }
    }
}
