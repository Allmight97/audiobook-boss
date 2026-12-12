use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::session::{
    AudioEdit, MetadataField, MetadataSnapshot, SessionIntent, SessionOutcome, SubmissionStatus,
    TitlePlan,
};
use crate::test_cases::support::work_status::finished;
use crate::work_runtime::FinishedStatus;
use crate::{Engine, EngineConfig};
use abb_media_pipeline::audio::{AudioIntent, EncoderType};
use abb_media_pipeline::metadata::{read_metadata, MetadataIntentPatch, PatchOp};
use tempfile::TempDir;

use super::media_fixtures::MediaLane;
use super::support::form::field_of;
use abb_test_fixtures::poll::until_true;

pub(super) struct Desk {
    pub(super) root: TempDir,
    pub(super) engine: Engine,
}

pub(super) fn engine_config(root: &Path) -> EngineConfig {
    EngineConfig {
        cache_dir: root.join("cache"),
        config_dir: root.join("config"),
        app_identifier: "com.audiobook-boss.test".to_string(),
        events: Arc::new(crate::DiscardEvents),
    }
}

pub(super) fn processing_sessions_dir(root: &Path) -> PathBuf {
    engine_config(root).cache_dir.join("processing/sessions")
}

pub(super) fn remote_staging_sessions_dir(root: &Path) -> PathBuf {
    crate::remote_source::staging_session_root(&engine_config(root).cache_dir)
}

impl Desk {
    pub(super) fn new() -> Self {
        let root = TempDir::new().expect("engine root");
        let engine = Engine::start(engine_config(root.path())).expect("start headless engine");
        Self { root, engine }
    }

    pub(super) fn block_config_folder(&self) {
        let config = self.root.path().join("config");
        if config.is_dir() {
            fs::remove_dir_all(&config).expect("remove the config folder");
        }
        fs::write(&config, b"").expect("a regular file where the config folder was");
    }

    pub(super) fn restore_config_folder(&self) {
        let config = self.root.path().join("config");
        fs::remove_file(&config).expect("remove the blocking file");
        fs::create_dir_all(&config).expect("restore the config folder");
    }

    pub(super) fn relaunch(self) -> Self {
        let Self { root, engine } = self;
        drop(engine);
        let engine = start_once_the_lock_frees(|| engine_config(root.path()));
        Self { root, engine }
    }

    pub(super) fn residual_workspace_dirs(&self) -> Vec<PathBuf> {
        let workspace = processing_sessions_dir(self.root.path());
        if !workspace.exists() {
            return Vec::new();
        }
        fs::read_dir(workspace)
            .expect("read workspace root")
            .map(|entry| entry.expect("workspace entry").path())
            .collect()
    }

    pub(super) async fn audiobook(&self, destination: &Path, seconds: f64) -> PathBuf {
        let lane = MediaLane::with_fixtures(&[seconds]);
        let built = lane
            .export(MetadataIntentPatch {
                title: Some(PatchOp::Set("Alpha".to_string())),
                album: Some(PatchOp::Set("Alpha".to_string())),
                artist: Some(PatchOp::Set("Source Author".to_string())),
                genre: Some(PatchOp::Set("Fantasy".to_string())),
                ..Default::default()
            })
            .await;
        fs::create_dir_all(destination.parent().expect("parent")).expect("create folder");
        fs::copy(built, destination).expect("place audiobook");
        destination.to_path_buf()
    }

    pub(super) async fn send(&self, intent: SessionIntent) -> SessionOutcome {
        self.engine.session_dispatch(intent).await.outcome
    }

    pub(super) async fn import(&self, path: &Path) {
        let outcome = self
            .send(SessionIntent::Import {
                paths: vec![path.to_string_lossy().into_owned()],
            })
            .await;
        assert_eq!(outcome, SessionOutcome::Applied);
    }

    pub(super) async fn edit_genre_and_save(&self) -> MetadataSnapshot {
        self.send(SessionIntent::SetField {
            binding: self.metadata().binding,
            field: MetadataField::Genre,
            value: "Mystery".to_string(),
        })
        .await;
        assert_eq!(
            self.send(SessionIntent::Save).await,
            SessionOutcome::Applied
        );
        self.metadata()
    }

    pub(super) fn metadata(&self) -> MetadataSnapshot {
        self.engine
            .session_snapshot()
            .metadata
            .expect("metadata part")
    }

    pub(super) fn shown(&self, field: MetadataField) -> String {
        field_of(&self.metadata().form, field).value
    }

    pub(super) fn title_ids(&self) -> Vec<String> {
        self.engine
            .session_snapshot()
            .titles
            .expect("titles")
            .titles
            .into_iter()
            .map(|title| title.anchor)
            .map(|file| file.input_id)
            .collect()
    }

    pub(super) async fn prepare_export(&self) {
        let output = self.root.path().join("exports");
        fs::create_dir_all(&output).expect("create export folder");
        self.send(SessionIntent::SetOutputDirectory {
            directory: output.to_string_lossy().into_owned(),
        })
        .await;
        let title_ids = self.title_ids();
        for edit in [
            AudioEdit::Intent(AudioIntent::Encode),
            AudioEdit::Encoder(EncoderType::NativeAac),
        ] {
            self.send(SessionIntent::SetTitleAudio {
                title_ids: title_ids.clone(),
                edit,
            })
            .await;
        }
    }

    pub(super) async fn export(&self) -> crate::work_runtime::OperationId {
        self.prepare_export().await;
        self.send(SessionIntent::Submit).await;
        self.submitted_operation()
    }

    pub(super) async fn export_and_finish(&self) -> crate::work_runtime::OperationId {
        self.prepare_export().await;
        self.send(SessionIntent::Submit).await;
        self.finish_submitted_export().await
    }

    pub(super) fn submitted_operation(&self) -> crate::work_runtime::OperationId {
        match submission(self) {
            Some(SubmissionStatus::Submitted { operation_id, .. }) => operation_id,
            other => panic!("export not accepted: {other:?}"),
        }
    }

    pub(super) async fn finish_submitted_export(&self) -> crate::work_runtime::OperationId {
        let operation = self.submitted_operation();
        self.wait_until("the export finishes", |desk| {
            desk.export_finished(&operation)
        })
        .await;
        operation
    }

    pub(super) fn export_status(
        &self,
        operation: &crate::work_runtime::OperationId,
    ) -> Option<FinishedStatus> {
        finished(
            &self
                .engine
                .list_work_operations()
                .operations
                .into_iter()
                .find(|snapshot| &snapshot.operation_id == operation)
                .expect("export is listed"),
        )
    }

    pub(super) fn export_finished(&self, operation: &crate::work_runtime::OperationId) -> bool {
        self.engine
            .list_work_operations()
            .operations
            .into_iter()
            .find(|snapshot| &snapshot.operation_id == operation)
            .expect("export is listed")
            .state
            .is_finished()
    }

    pub(super) fn output_of(&self, operation: &crate::work_runtime::OperationId) -> PathBuf {
        let operations = self.engine.list_work_operations();
        let export = operations
            .operations
            .into_iter()
            .find(|snapshot| &snapshot.operation_id == operation)
            .expect("export is listed");
        PathBuf::from(
            export.children[0]
                .status
                .output_path()
                .expect("the title published"),
        )
    }

    pub(super) fn plan(&self) -> TitlePlan {
        let audio = self.engine.session_snapshot().audio.expect("audio part");
        audio.titles.values().next().expect("a title").plan.clone()
    }

    pub(super) async fn wait_until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        until_true(what, || done(self)).await;
    }
}

pub(super) fn start_once_the_lock_frees(config: impl Fn() -> EngineConfig) -> Engine {
    let deadline = std::time::Instant::now() + Duration::from_secs(1);
    loop {
        match Engine::start(config()) {
            Ok(engine) => return engine,
            Err(crate::AppError::AlreadyRunning(_)) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(error) => panic!("ABB starts after the first one quit: {error}"),
        }
    }
}

pub(super) fn genre_on_disk(path: &Path) -> Option<String> {
    read_metadata(path.to_string_lossy().as_ref())
        .expect("read tags back")
        .genre
}

pub(super) fn submission(desk: &Desk) -> Option<crate::session::SubmissionStatus> {
    desk.engine
        .session_snapshot()
        .output
        .expect("output part")
        .submission
}

pub(super) fn collision_review(desk: &Desk) -> crate::session::CollisionReview {
    desk.engine
        .session_snapshot()
        .output
        .expect("output part")
        .collision_review
        .expect("held collision review")
}
