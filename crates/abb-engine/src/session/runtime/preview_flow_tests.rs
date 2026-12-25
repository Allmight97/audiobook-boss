use super::*;
use crate::session::export_cover;
use crate::session::CoverEdit;
use crate::test_cases::support::blocked_export::BlockedExport;
use crate::test_cases::support::work_status::{active, finished};
use crate::work_runtime::{ActiveStatus, FinishedStatus};

async fn wait_preview(
    rig: &Rig,
    reached: &str,
    state: impl Fn(&crate::work_runtime::OperationSnapshot) -> bool,
) -> crate::session::preview::PreviewSnapshot {
    abb_test_fixtures::poll::until(&format!("the preview is {reached}"), || {
        output(rig)
            .preview_run
            .filter(|preview| state(&preview.operation))
    })
    .await
}

async fn wait_running(rig: &Rig) -> crate::session::preview::PreviewSnapshot {
    wait_preview(rig, "running", |operation| {
        active(operation) == Some(ActiveStatus::Running)
    })
    .await
}

async fn wait_cancelled(rig: &Rig) -> crate::session::preview::PreviewSnapshot {
    wait_preview(rig, "cancelled", |operation| {
        finished(operation) == Some(FinishedStatus::Cancelled)
    })
    .await
}

#[tokio::test]
async fn preview_cancel_stops_a_scheduler_wait_and_survives_a_dropped_host_reply() {
    let (rig, _lane) = imported_preview_rig(&[0.2]).await;
    let custom = rig._config.path().join("custom.png");
    image::RgbImage::from_pixel(1, 1, image::Rgb([180, 20, 90]))
        .save(&custom)
        .expect("custom cover");
    rig.send(SessionIntent::EditCover {
        binding: rig.metadata().binding,
        edit: CoverEdit::File(custom.to_string_lossy().into_owned()),
    })
    .await;
    let cover = rig.cover_shown().await.expect("accepted normalized cover");
    let jobs = &rig.session.inner.deps.jobs;
    let export = BlockedExport::start(jobs, jobs.max_concurrent()).await;
    let run = rig.session.begin(SessionIntent::Preview);
    drop(run);
    let id = output(&rig)
        .preview_run
        .expect("accepted preview")
        .operation
        .operation_id;
    wait_running(&rig).await;
    let offered = output(&rig)
        .preview_run
        .and_then(|run| run.cover)
        .expect("the running preview offers its artwork");
    let shown = rig
        .session
        .cover(&offered)
        .await
        .expect("the running preview's artwork")
        .expect("a custom cover");
    assert_eq!(
        shown.to_vec(),
        abb_media_pipeline::metadata::render_display_thumbnail(&cover).expect("thumbnail")
    );
    abb_test_fixtures::poll::until("every preview child waits for a scheduler slot", || {
        output(&rig).preview_run.filter(|run| {
            !run.operation.children.is_empty()
                && run.operation.children.iter().all(|child| {
                    matches!(
                        child.status,
                        crate::work_runtime::ChildJobStatus::Queued { .. }
                    )
                })
        })
    })
    .await;
    assert_eq!(
        rig.send(SessionIntent::CancelPreview {
            run_id: id.to_string(),
            child_job_id: None
        })
        .await,
        SessionOutcome::Applied
    );
    let preview = wait_cancelled(&rig).await;
    assert!(preview.operation.state.cancel_requested());
    assert!(!preview.open_ready);
    assert!(preview
        .operation
        .children
        .iter()
        .all(|child| child.status.output_path().is_none()
            && child.progress.stage == crate::work_runtime::WorkProgressStage::Cancelled));
    assert_eq!(
        rig.send(SessionIntent::TakePreviewOutput {
            run_id: id.to_string()
        })
        .await,
        SessionOutcome::PreviewOutput { path: None }
    );
    assert!(!rig.session.snapshot().titles.expect("titles").order_locked);
    export.finish().await;
}

async fn imported_preview_rig(
    lengths: &[f64],
) -> (Rig, crate::test_cases::media_fixtures::MediaLane) {
    let rig = rig();
    let lane = crate::test_cases::media_fixtures::MediaLane::with_fixtures(lengths);
    let source = lane
        .export(abb_media_pipeline::metadata::MetadataIntentPatch {
            title: Some(abb_media_pipeline::metadata::PatchOp::Set(
                "Preview".to_string(),
            )),
            ..Default::default()
        })
        .await;
    let previews = rig._config.path().join("previews");
    std::fs::create_dir_all(&previews).expect("preview folder");
    rig.send(SessionIntent::Import {
        paths: vec![source.to_string_lossy().into_owned()],
    })
    .await;
    rig.send(SessionIntent::SetOutputDirectory {
        directory: previews.to_string_lossy().into_owned(),
    })
    .await;
    (rig, lane)
}

fn accepted_preview(rig: &Rig) -> (String, String) {
    drop(rig.session.begin(SessionIntent::Preview));
    let preview = output(rig).preview_run.expect("accepted preview");
    let child = preview.operation.children[0].child_job_id.clone();
    (preview.operation.operation_id.to_string(), child)
}

#[tokio::test]
async fn a_preview_cancelled_before_it_starts_ends_cancelled() {
    let (rig, _lane) = imported_preview_rig(&[0.2]).await;
    let (id, _) = accepted_preview(&rig);

    assert_eq!(
        rig.send(SessionIntent::CancelPreview {
            run_id: id,
            child_job_id: None
        })
        .await,
        SessionOutcome::Applied
    );

    let preview = wait_cancelled(&rig).await;
    assert!(preview.operation.state.cancel_requested());
    assert!(!preview.open_ready);
    assert!(!rig.session.snapshot().titles.expect("titles").order_locked);
}

#[tokio::test]
async fn one_title_of_a_preview_cancelled_before_it_starts_ends_cancelled() {
    let (rig, _lane) = imported_preview_rig(&[0.2]).await;
    let (id, child) = accepted_preview(&rig);

    assert_eq!(
        rig.send(SessionIntent::CancelPreview {
            run_id: id,
            child_job_id: Some(child)
        })
        .await,
        SessionOutcome::Applied
    );

    let preview = wait_cancelled(&rig).await;
    assert!(!preview.open_ready);
    assert!(preview
        .operation
        .children
        .iter()
        .all(|child| child.status.output_path().is_none()));
}

#[tokio::test]
async fn one_title_of_a_running_preview_stops_on_its_own_cancel() {
    let (rig, _lane) = imported_preview_rig(&[0.2]).await;
    let jobs = &rig.session.inner.deps.jobs;
    let export = BlockedExport::start(jobs, jobs.max_concurrent()).await;
    let (id, child) = accepted_preview(&rig);
    wait_running(&rig).await;

    assert_eq!(
        rig.send(SessionIntent::CancelPreview {
            run_id: id,
            child_job_id: Some(child)
        })
        .await,
        SessionOutcome::Applied
    );

    let preview = wait_cancelled(&rig).await;
    assert!(!preview.open_ready);
    export.finish().await;
}

#[tokio::test]
async fn an_export_keeps_showing_its_own_cover_after_the_list_moves_on_to_other_books() {
    let (rig, _lane) = imported_preview_rig(&[0.2]).await;
    let custom = rig._config.path().join("custom.png");
    image::RgbImage::from_pixel(1, 1, image::Rgb([180, 20, 90]))
        .save(&custom)
        .expect("custom cover");
    rig.send(SessionIntent::EditCover {
        binding: rig.metadata().binding,
        edit: CoverEdit::File(custom.to_string_lossy().into_owned()),
    })
    .await;
    let cover = rig.cover_shown().await.expect("accepted normalized cover");
    let deps = &rig.session.inner.deps;
    let blocking = BlockedExport::start(&deps.jobs, deps.jobs.max_concurrent()).await;
    rig.send(SessionIntent::Submit).await;
    let exporting = deps.work.list_operations().operations.remove(0);
    let address = export_cover(&exporting)
        .expect("a waiting export offers its cover")
        .address;

    let SessionOutcome::ReviewRemoval(review) = rig.send(SessionIntent::ClearAll).await else {
        panic!("clearing an unsaved cover asks first");
    };
    rig.send(SessionIntent::ConfirmRemoval(review)).await;
    assert!(rig
        .session
        .snapshot()
        .titles
        .expect("titles")
        .titles
        .is_empty());
    rig.load(&["another"]);
    rig.select(&[0]).await;

    let shown = rig.session.cover(&address).await.expect("still served");
    assert_eq!(
        shown.expect("a custom cover").to_vec(),
        abb_media_pipeline::metadata::render_display_thumbnail(&cover).expect("thumbnail")
    );
    blocking.finish().await;
    abb_test_fixtures::poll::until_true("a finished export lets its cover go", || {
        rig.session
            .lock()
            .export_artwork
            .title(&exporting.operation_id, 0)
            .is_none()
    })
    .await;
}
