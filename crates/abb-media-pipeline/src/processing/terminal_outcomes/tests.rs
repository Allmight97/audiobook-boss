mod classification_tests {
    use super::super::classification::{report_skipped, TitleOutcome};
    use crate::errors::MediaError;
    use crate::processing::{
        EventStage, JobIdentity, ProcessResultStatus, ProgressEvent, ProgressEventListener,
    };
    use std::sync::{Arc, Mutex};

    fn recorded() -> (ProgressEventListener, Arc<Mutex<Vec<ProgressEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let listener: ProgressEventListener = Arc::new(move |event: &ProgressEvent| {
            sink.lock().expect("events").push(event.clone());
        });
        (listener, events)
    }

    fn identity(input_index: usize) -> JobIdentity {
        JobIdentity {
            operation_id: "operation".to_string(),
            job_id: None,
            input_index,
        }
    }

    #[test]
    fn each_unpublished_outcome_reports_one_terminal_event_with_its_entry() {
        let (listener, events) = recorded();
        let failed = TitleOutcome::from_error(
            Some("job-7".to_string()),
            MediaError::General("decoder unavailable".to_string()),
        )
        .report(identity(0), &listener);
        let cancelled =
            TitleOutcome::from_error(None, MediaError::cancelled()).report(identity(1), &listener);
        let skipped = report_skipped(
            "Skipped existing output".to_string(),
            identity(2),
            &listener,
        );

        assert_eq!(
            [failed.status, cancelled.status, skipped.status],
            [
                ProcessResultStatus::Failed,
                ProcessResultStatus::Cancelled,
                ProcessResultStatus::Skipped
            ]
        );
        assert_eq!(failed.job_id.as_deref(), Some("job-7"));
        let events = events.lock().expect("events");
        let ends: Vec<_> = events
            .iter()
            .map(|event| {
                (
                    event.stage,
                    event.percentage,
                    event.input_index,
                    event.job_id.clone(),
                )
            })
            .collect();
        assert_eq!(
            ends,
            [
                (EventStage::Failed, 0.0, Some(0), Some("job-7".to_string())),
                (EventStage::Cancelled, 0.0, Some(1), None),
                (EventStage::Skipped, 100.0, Some(2), None),
            ]
        );
    }

    #[test]
    fn a_published_outcome_reports_no_second_event() {
        let (listener, events) = recorded();
        let entry = TitleOutcome::Published {
            job_id: "job-1".to_string(),
            message: "Exported".to_string(),
            output_path: Some("/tmp/out.m4b".to_string()),
            supplemental_warning: None,
            warnings: Vec::new(),
        }
        .report(identity(0), &listener);

        assert_eq!(entry.status, ProcessResultStatus::Success);
        assert!(events.lock().expect("events").is_empty());
    }
}

mod entry_tests {
    use super::super::entries::{build_all_skipped_batch_result, no_write_skip_message};
    use crate::output_artifact::{
        CollisionPolicy, OutputKind, PlannedOutputAction, ResolvedOutputPlan,
    };
    use crate::processing::plan::{PlannedProcessingJob, ResolvedProcessingPlan};
    use crate::processing::ProcessResultStatus;
    use std::path::PathBuf;

    fn output_plan(action: PlannedOutputAction, path: impl Into<PathBuf>) -> ResolvedOutputPlan {
        let path = path.into();
        ResolvedOutputPlan {
            kind: OutputKind::Final,
            requested_path: path.clone(),
            resolved_path: path,
            rename: abb_output_artifact_core::RenameOption::Unneeded,
            choices: Default::default(),
            collision: None,
            action,
        }
    }

    fn planned_batch_job(index: usize, action: PlannedOutputAction) -> PlannedProcessingJob {
        PlannedProcessingJob {
            source_metadata: crate::metadata::AudiobookMetadata::default(),
            source_paths: vec![],
            input_index: index,
            input_path: PathBuf::from(format!("/tmp/input-{index}.m4b")),
            output: output_plan(action, format!("/tmp/output-{index}.m4b")),
            metadata: None,
            cover_art_passthrough: crate::metadata::CoverArtPassthroughPolicy::Preserve,
            audio_plan: crate::audio::TitleAudioPlan {
                format: crate::audio::AudiobookFormat::M4b,
                handling: crate::processing::AudioHandling::Encode {
                    settings: crate::audio::EncoderSettings::default(),
                },
                sample_rate: 44_100,
                channels: 1,
                source_codec: "AAC".into(),
                reason: None,
            },
            metadata_intent: None,
        }
    }

    fn batch_plan(jobs: Vec<PlannedProcessingJob>) -> ResolvedProcessingPlan {
        ResolvedProcessingPlan {
            collision_policy: CollisionPolicy::SkipExisting,
            plan_signature: "test-plan".to_string(),
            jobs,
        }
    }

    #[test]
    fn only_a_batch_that_skips_every_title_short_circuits_to_skipped_entries() {
        let result = build_all_skipped_batch_result(&batch_plan(vec![
            planned_batch_job(0, PlannedOutputAction::SkipExisting),
            planned_batch_job(1, PlannedOutputAction::SkipExisting),
        ]))
        .expect("all skipped batch should short-circuit");

        assert_eq!(
            result
                .results
                .iter()
                .map(|entry| (entry.input_index, entry.status))
                .collect::<Vec<_>>(),
            [
                (0, ProcessResultStatus::Skipped),
                (1, ProcessResultStatus::Skipped)
            ]
        );
        assert!(
            build_all_skipped_batch_result(&batch_plan(vec![
                planned_batch_job(0, PlannedOutputAction::SkipExisting),
                planned_batch_job(1, PlannedOutputAction::Write),
            ]))
            .is_none(),
            "mixed runnable work must still use normal queue scheduling"
        );
    }

    #[test]
    fn no_write_skip_message_covers_skip_and_review_required_outputs() {
        let skip_existing = output_plan(
            PlannedOutputAction::SkipExisting,
            "/tmp/existing-output.m4b",
        );
        let review_required = output_plan(
            PlannedOutputAction::ReviewRequired,
            "/tmp/review-output.m4b",
        );
        let writable = output_plan(PlannedOutputAction::Write, "/tmp/new-output.m4b");

        assert!(no_write_skip_message(&skip_existing)
            .expect("skip-existing output should be skipped")
            .contains("Skipped existing output"));
        assert!(no_write_skip_message(&review_required)
            .expect("review-required output should be skipped")
            .contains("selected collision policy does not allow overwriting"));
        assert!(
            no_write_skip_message(&writable).is_none(),
            "writable outputs must still enter normal processing"
        );
    }
}

mod batch_tests {
    use super::super::batch::batch_results;
    use super::super::entries::terminal_cancelled_result;
    use crate::errors::MediaError;

    #[test]
    fn a_batch_whose_every_title_was_cancelled_is_a_cancellation() {
        let error = batch_results(vec![
            terminal_cancelled_result(0, "Processing was cancelled"),
            terminal_cancelled_result(1, "Processing was cancelled"),
        ])
        .expect_err("fully cancelled batch should stay a top-level cancellation");

        assert!(matches!(error, MediaError::Cancellation(_)));
    }
}
