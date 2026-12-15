use crate::test_cases::support::work_status::finished;
use crate::work_runtime::FinishedStatus;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::session::{
    AudioEdit, CollisionReview, MetadataField, SessionIntent, SessionOutcome, SubmissionStatus,
};
use crate::ShutdownOutcome;

use super::integration_session_desk::{collision_review, genre_on_disk, submission, Desk};
use abb_test_fixtures::fs_listing::files_under;

#[tokio::test]
async fn submit_exports_the_session_reviews_a_collision_and_previews() {
    use abb_media_pipeline::output_artifact::CollisionPolicy;

    let desk = Desk::new();
    let book = desk
        .audiobook(&desk.root.path().join("library/alpha.m4b"), 2.0)
        .await;
    desk.import(&book).await;
    let library = desk.root.path().join("out");
    fs::create_dir_all(&library).expect("create output folder");
    desk.send(SessionIntent::SetOutputDirectory {
        directory: library.to_string_lossy().into_owned(),
    })
    .await;

    desk.send(SessionIntent::Submit).await;
    let Some(SubmissionStatus::Submitted {
        operation_id,
        title,
        ..
    }) = submission(&desk)
    else {
        panic!("submitted: {:?}", submission(&desk));
    };
    assert_eq!(title, "Alpha");
    desk.wait_until("the export finishes", |desk| {
        desk.export_finished(&operation_id)
    })
    .await;
    assert_eq!(
        desk.export_status(&operation_id),
        Some(FinishedStatus::Completed)
    );

    desk.send(SessionIntent::Submit).await;
    assert!(
        matches!(submission(&desk), Some(SubmissionStatus::ReviewRequired)),
        "{:?}",
        submission(&desk)
    );
    let review_id = collision_review(&desk).review_id;
    desk.send(SessionIntent::ChooseCollisionPolicy {
        review_id,
        policy: CollisionPolicy::RenameNew,
    })
    .await;
    let renamed = desk.finish_submitted_export().await;
    assert_eq!(
        desk.export_status(&renamed),
        Some(FinishedStatus::Completed)
    );
    let names: Vec<_> = files_under(&library)
        .iter()
        .filter_map(|path| path.file_name()?.to_str().map(str::to_string))
        .collect();
    assert_eq!(names, ["Alpha-1.m4b", "Alpha.m4b"], "rename keeps both");

    desk.send(SessionIntent::Preview).await;
    let preview = desk
        .engine
        .session_snapshot()
        .output
        .expect("output")
        .preview_run
        .expect("preview snapshot");
    assert_eq!(
        finished(&preview.operation),
        Some(FinishedStatus::Completed)
    );
    assert!(preview.open_ready);
    let id = preview.operation.operation_id.to_string();
    assert!(matches!(
        desk.send(SessionIntent::TakePreviewOutput { run_id: id.clone() })
            .await,
        SessionOutcome::PreviewOutput { path: Some(_) }
    ));
    assert_eq!(
        desk.send(SessionIntent::TakePreviewOutput { run_id: id })
            .await,
        SessionOutcome::PreviewOutput { path: None }
    );
    assert!(
        matches!(
            submission(&desk),
            Some(SubmissionStatus::PreviewFinished { .. })
        ),
        "{:?}",
        submission(&desk)
    );
    assert!(
        !desk
            .engine
            .session_snapshot()
            .titles
            .expect("titles")
            .order_locked
    );
}

#[tokio::test]
async fn shutdown_answers_a_pending_collision_review_so_a_waiting_save_lands() {
    let desk = Desk::new();
    let book = desk
        .audiobook(&desk.root.path().join("library/alpha.m4b"), 1.0)
        .await;
    desk.import(&book).await;
    desk.export_and_finish().await;
    desk.send(SessionIntent::Submit).await;
    assert!(
        matches!(submission(&desk), Some(SubmissionStatus::ReviewRequired)),
        "{:?}",
        submission(&desk)
    );
    desk.edit_genre_and_save().await;
    assert_eq!(desk.engine.running_work().waiting_writes, 1);

    let outcome = tokio::time::timeout(Duration::from_secs(30), desk.engine.shutdown())
        .await
        .expect("shutdown does not wait on an unanswered review");
    assert_eq!(outcome, ShutdownOutcome::Settled);

    assert_eq!(genre_on_disk(&book).as_deref(), Some("Mystery"));
}

#[tokio::test]
async fn a_collision_that_appears_during_review_is_reviewed_before_any_policy_applies() {
    use abb_media_pipeline::output_artifact::CollisionPolicy;

    let desk = Desk::new();
    let library = desk.root.path().join("library");
    let alpha = desk.audiobook(&library.join("alpha.m4b"), 1.0).await;
    let beta = desk.audiobook(&library.join("beta.m4b"), 1.0).await;
    desk.send(SessionIntent::Import {
        paths: vec![
            alpha.to_string_lossy().into_owned(),
            beta.to_string_lossy().into_owned(),
        ],
    })
    .await;
    let beta_id = desk
        .engine
        .session_snapshot()
        .titles
        .expect("titles")
        .titles[1]
        .anchor
        .input_id
        .clone();
    desk.send(SessionIntent::SelectFile {
        title_id: beta_id,
        modifiers: crate::session::SelectionModifiers::default(),
    })
    .await;
    desk.send(SessionIntent::SetField {
        binding: desk.metadata().binding,
        field: MetadataField::Title,
        value: "Beta".to_string(),
    })
    .await;
    let _first = desk.export_and_finish().await;
    let outputs = |desk: &Desk| -> Vec<PathBuf> { files_under(&desk.root.path().join("exports")) };
    let exported = outputs(&desk);
    assert_eq!(exported.len(), 2, "{exported:?}");
    let existing_bytes: Vec<_> = exported
        .iter()
        .map(|path| fs::read(path).expect("read existing audiobook"))
        .collect();

    let moved = desk.root.path().join("set-aside.m4b");
    abb_test_fixtures::move_test_file(&exported[1], &moved);
    desk.send(SessionIntent::Submit).await;
    assert_eq!(submission(&desk), Some(SubmissionStatus::ReviewRequired));
    let CollisionReview {
        review_id,
        outputs: seen,
        ..
    } = collision_review(&desk);
    assert_eq!(seen.len(), 1);

    abb_test_fixtures::move_test_file(&moved, &exported[1]);
    desk.send(SessionIntent::ChooseCollisionPolicy {
        review_id,
        policy: CollisionPolicy::ReplaceExisting,
    })
    .await;
    assert_eq!(submission(&desk), Some(SubmissionStatus::ReviewRequired));
    let CollisionReview {
        review_id: next_review,
        outputs: now,
        ..
    } = collision_review(&desk);
    assert_eq!(now.len(), 2);
    assert_ne!(next_review, review_id);
    for intent in [
        SessionIntent::ChooseCollisionPolicy {
            review_id,
            policy: CollisionPolicy::ReplaceExisting,
        },
        SessionIntent::CancelCollisionReview { review_id },
    ] {
        assert_eq!(desk.send(intent).await, SessionOutcome::Superseded);
        assert_eq!(collision_review(&desk).review_id, next_review);
        assert!(
            !desk
                .engine
                .session_snapshot()
                .output
                .expect("output")
                .can_submit
        );
    }
    assert_eq!(outputs(&desk), exported);
    for (path, original) in exported.iter().zip(existing_bytes) {
        assert!(
            fs::read(path).expect("read preserved audiobook") == original,
            "held collision review changed {path:?}"
        );
    }
}

async fn export_into(desk: &Desk, folder: &Path) -> Vec<PathBuf> {
    fs::create_dir_all(folder).expect("create output folder");
    desk.send(SessionIntent::SetOutputDirectory {
        directory: folder.to_string_lossy().into_owned(),
    })
    .await;
    desk.send(SessionIntent::Submit).await;
    if matches!(submission(desk), Some(SubmissionStatus::ReviewRequired)) {
        return Vec::new();
    }
    let operation = desk.finish_submitted_export().await;
    assert_eq!(
        desk.export_status(&operation),
        Some(FinishedStatus::Completed)
    );
    files_under(folder)
}

#[tokio::test]
async fn a_decoder_change_during_collision_review_does_not_change_the_accepted_export() {
    use crate::app_settings::SettingsIntent;
    use abb_media_pipeline::audio::AacDecoder;
    use abb_media_pipeline::output_artifact::CollisionPolicy;
    use abb_test_fixtures::media::decode_pcm_f32;

    let desk = Desk::new();
    let book = desk
        .audiobook(&desk.root.path().join("library/alpha.m4b"), 1.0)
        .await;
    desk.import(&book).await;
    let title_ids = desk.title_ids();
    desk.send(SessionIntent::SetTitleAudio {
        title_ids,
        edit: AudioEdit::Intent(abb_media_pipeline::audio::AudioIntent::Encode),
    })
    .await;
    let set_decoder = |decoder| {
        desk.engine
            .settings_dispatch(SettingsIntent::SetAacDecoder { decoder })
    };
    let ffmpeg_dir = desk.root.path().join("ffmpeg");
    let faad_dir = desk.root.path().join("faad");
    let ffmpeg = export_into(&desk, &ffmpeg_dir).await;
    set_decoder(AacDecoder::Faad).await;
    let faad = export_into(&desk, &faad_dir).await;
    assert!(
        decode_pcm_f32(&ffmpeg[0]) != decode_pcm_f32(&faad[0]),
        "the decoders must leave distinguishable exports"
    );

    assert!(
        export_into(&desk, &faad_dir).await.is_empty(),
        "review held"
    );
    set_decoder(AacDecoder::Auto).await;
    let review_id = collision_review(&desk).review_id;
    desk.send(SessionIntent::ChooseCollisionPolicy {
        review_id,
        policy: CollisionPolicy::RenameNew,
    })
    .await;
    let operation = desk.finish_submitted_export().await;
    assert_eq!(
        desk.export_status(&operation),
        Some(FinishedStatus::Completed)
    );

    let reviewed = files_under(&faad_dir)
        .into_iter()
        .find(|path| *path != faad[0])
        .expect("renamed export");
    assert!(
        decode_pcm_f32(&reviewed) == decode_pcm_f32(&faad[0]),
        "the reviewed export must decode with FAAD3, the setting it was accepted under"
    );
}

#[tokio::test]
async fn a_decoder_change_after_submit_is_accepted_does_not_change_that_export() {
    use crate::app_settings::SettingsIntent;
    use abb_media_pipeline::audio::AacDecoder;
    use abb_test_fixtures::media::decode_pcm_f32;

    let desk = Desk::new();
    let book = desk
        .audiobook(&desk.root.path().join("library/alpha.m4b"), 1.0)
        .await;
    desk.import(&book).await;
    let title_ids = desk.title_ids();
    desk.send(SessionIntent::SetTitleAudio {
        title_ids,
        edit: AudioEdit::Intent(abb_media_pipeline::audio::AudioIntent::Encode),
    })
    .await;
    let set_decoder = |decoder| {
        desk.engine
            .settings_dispatch(SettingsIntent::SetAacDecoder { decoder })
    };
    let ffmpeg = export_into(&desk, &desk.root.path().join("ffmpeg")).await;
    set_decoder(AacDecoder::Faad).await;
    let faad = export_into(&desk, &desk.root.path().join("faad")).await;
    assert!(
        decode_pcm_f32(&ffmpeg[0]) != decode_pcm_f32(&faad[0]),
        "the decoders must leave distinguishable exports"
    );

    let raced = desk.root.path().join("raced");
    fs::create_dir_all(&raced).expect("create output folder");
    desk.send(SessionIntent::SetOutputDirectory {
        directory: raced.to_string_lossy().into_owned(),
    })
    .await;
    let accepted = desk.engine.session_begin(SessionIntent::Submit);
    set_decoder(AacDecoder::Auto).await;
    accepted.finish().await;
    let operation = desk.finish_submitted_export().await;
    assert_eq!(
        desk.export_status(&operation),
        Some(FinishedStatus::Completed)
    );

    assert!(
        decode_pcm_f32(&files_under(&raced)[0]) == decode_pcm_f32(&faad[0]),
        "the export must decode with FAAD3, the setting it was accepted under"
    );
}

#[tokio::test]
async fn replacing_a_file_that_differs_only_in_case_keeps_its_name() {
    use abb_media_pipeline::output_artifact::CollisionPolicy;
    use abb_test_fixtures::media::decode_pcm_f32;

    let desk = Desk::new();
    let old_book = desk
        .audiobook(&desk.root.path().join("old/book.m4b"), 1.0)
        .await;
    let source = desk
        .audiobook(&desk.root.path().join("library/alpha.m4b"), 3.0)
        .await;
    desk.import(&source).await;
    desk.send(SessionIntent::SetField {
        binding: desk.metadata().binding,
        field: MetadataField::Title,
        value: "book".to_string(),
    })
    .await;
    desk.prepare_export().await;
    let folder = desk.root.path().join("exports/Source Author/book");
    fs::create_dir_all(&folder).expect("title folder");
    fs::copy(&old_book, folder.join("Book.m4b")).expect("existing book");

    desk.send(SessionIntent::Submit).await;
    assert!(
        matches!(submission(&desk), Some(SubmissionStatus::ReviewRequired)),
        "{:?}",
        submission(&desk)
    );
    desk.send(SessionIntent::ChooseCollisionPolicy {
        review_id: collision_review(&desk).review_id,
        policy: CollisionPolicy::ReplaceExisting,
    })
    .await;
    let replaced = desk.finish_submitted_export().await;
    assert_eq!(
        desk.export_status(&replaced),
        Some(FinishedStatus::Completed)
    );

    let names: Vec<_> = fs::read_dir(&folder)
        .expect("title folder")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert_eq!(names, ["Book.m4b"]);
    let old_samples = decode_pcm_f32(&old_book).len();
    let new_samples = decode_pcm_f32(&folder.join("Book.m4b")).len();
    assert!(
        new_samples > old_samples * 2,
        "the new audio replaced the old: {new_samples} vs {old_samples} samples"
    );
}

#[tokio::test]
async fn a_review_with_every_renamed_name_taken_offers_replace_and_refuses_rename() {
    use abb_media_pipeline::output_artifact::CollisionPolicy;
    use abb_output_artifact_core::{ChoiceAvailability, CollisionChoices, RenameRefusal};

    let desk = Desk::new();
    let book = desk
        .audiobook(&desk.root.path().join("library/alpha.m4b"), 1.0)
        .await;
    desk.import(&book).await;
    let first = desk.export_and_finish().await;
    let published = desk.output_of(&first);
    for suffix in 1..=99 {
        fs::copy(
            &published,
            published.with_file_name(format!("Alpha-{suffix}.m4b")),
        )
        .expect("taken renamed name");
    }

    desk.send(SessionIntent::Submit).await;
    let review = collision_review(&desk);
    assert_eq!(
        review.choices,
        CollisionChoices {
            replace: ChoiceAvailability::Available,
            rename: ChoiceAvailability::Refused {
                reason: RenameRefusal::Exhausted
            },
        }
    );
    desk.send(SessionIntent::ChooseCollisionPolicy {
        review_id: review.review_id,
        policy: CollisionPolicy::ReplaceExisting,
    })
    .await;
    let replaced = desk.finish_submitted_export().await;
    assert_eq!(
        desk.export_status(&replaced),
        Some(FinishedStatus::Completed)
    );
    assert_eq!(desk.output_of(&replaced), published);
}
