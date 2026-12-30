use super::*;
use crate::remote_source::progress::acquisition_progress_for_current_title;
use crate::remote_source::HandoffRefusal;

fn done(ending: JobEnding) -> AcquisitionJobState {
    AcquisitionJobState::Done { ending }
}

fn show_title_download_tick(job: &mut Registered) {
    job.show_progress(acquisition_progress_for_current_title(
        acquisition_progress(AcquisitionStage::Download, Some(0.5), Some(1), Some(2)),
        "B000000001",
        1,
        2,
    ));
}

fn assert_shows_ending(progress: &AcquisitionProgress, message: &str) {
    assert_eq!(progress.percentage, 100.0);
    assert_eq!(progress.message, message);
    assert_eq!(progress.bytes_downloaded, None);
    assert_eq!(progress.bytes_total, None);
    assert_eq!(progress.current_title_id, None);
    assert_eq!(progress.position, None);
}

pub(crate) fn titles_job(job_id: &str) -> Registered {
    Registered::new(
        job_id,
        &AcquisitionWork::Titles(crate::remote_source::AcquisitionPlan {
            selections: Vec::new(),
        }),
    )
}

fn one_file(diagnostics: Vec<RemoteSourceDiagnostic>) -> AcquisitionOutcome {
    TitlesOutcome {
        files: vec![MaterializedSourceFile {
            input_id: "input-1".into(),
            title_id: "B000000001".into(),
            path: "book.m4b".into(),
            size_bytes: 1,
        }],
        diagnostics,
        ..TitlesOutcome::default()
    }
    .into()
}

pub(crate) fn validated(job_id: &str, diagnostics: Vec<RemoteSourceDiagnostic>) -> Registered {
    let mut job = titles_job(job_id);
    assert!(job.finish(one_file(diagnostics)));
    job
}

pub(crate) fn imported(
    job_id: &str,
    count: usize,
    diagnostics: Vec<RemoteSourceDiagnostic>,
) -> Registered {
    let mut job = validated(job_id, diagnostics);
    assert!(
        job.handoff_done(AcquisitionHandoff::Titles(TitlesHandoff::Imported {
            count
        }))
    );
    job
}

pub(crate) fn removed(
    job_id: &str,
    reason: HandoffRefusal,
    diagnostics: Vec<RemoteSourceDiagnostic>,
) -> Registered {
    let mut job = validated(job_id, diagnostics);
    assert!(
        job.handoff_done(AcquisitionHandoff::Titles(TitlesHandoff::Removed {
            reason
        }))
    );
    job
}

pub(crate) fn failed(job_id: &str, diagnostics: Vec<RemoteSourceDiagnostic>) -> Registered {
    let mut job = titles_job(job_id);
    assert!(job.finish(
        TitlesOutcome {
            diagnostics,
            ..TitlesOutcome::default()
        }
        .into()
    ));
    job
}

pub(crate) fn running(job_id: &str, stage: AcquisitionStage) -> Registered {
    let mut job = titles_job(job_id);
    job.show_progress(acquisition_progress(stage, Some(1.0), None, None));
    job
}

#[test]
fn progress_is_shown_while_running_and_never_moves_the_state() {
    let mut job = titles_job("job-1");
    assert_eq!(job.snapshot().state, AcquisitionJobState::Running);

    let full_tick = acquisition_progress(AcquisitionStage::ImportHandoff, Some(1.0), None, None);
    assert_eq!(job.show_progress(full_tick.clone()), Some(true));

    let snapshot = job.snapshot();
    assert_eq!(snapshot.job.progress, full_tick);
    assert_eq!(snapshot.state, AcquisitionJobState::Running);
}

#[test]
fn progress_after_the_job_ended_is_ignored() {
    let mut job = validated("job-1", Vec::new());
    let before = job.snapshot();

    let tick = acquisition_progress(AcquisitionStage::Download, Some(0.5), None, None);
    assert_eq!(job.show_progress(tick), None);

    assert_eq!(job.snapshot(), before);
}

#[test]
fn files_validate_the_job_but_leave_it_unsettled_until_the_handoff() {
    let job = validated("job-1", Vec::new());

    assert!(!job.is_running());
    assert!(!job.is_done());
    assert!(job.holds_staged_files());
    assert_eq!(job.snapshot().state, AcquisitionJobState::HandingOver);
    let waiting = job.job_for_handoff().expect("files wait");
    assert!(matches!(
        waiting.content,
        AcquiredContent::Titles { ref files, .. } if files.len() == 1
    ));
}

#[test]
fn a_finish_after_a_cancel_changes_nothing() {
    let mut job = titles_job("job-1");
    show_title_download_tick(&mut job);
    assert!(job.cancel());
    let cancelled = job.snapshot();

    assert!(!job.finish(one_file(Vec::new())));

    assert_eq!(job.snapshot(), cancelled);
    assert!(job.is_cancelled());
    assert!(job.is_done());
    assert_eq!(cancelled.state, done(JobEnding::Cancelled));
    assert_shows_ending(&cancelled.job.progress, "Acquisition cancelled.");
}

#[test]
fn a_running_or_settled_job_refuses_a_handoff() {
    let late = || AcquisitionHandoff::Titles(TitlesHandoff::Imported { count: 1 });

    let mut running = titles_job("job-1");
    assert!(!running.handoff_done(late()));
    assert!(running.is_running());

    let mut settled = removed("job-2", HandoffRefusal::NothingAdded, Vec::new());
    assert!(!settled.handoff_done(late()));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum AbstractJobPhase {
    Running,
    Validated,
    Imported,
    Removed,
    Failed,
    Cancelled,
}

fn abstract_phase(job: &Registered) -> AbstractJobPhase {
    let snap = job.snapshot();
    match snap.state {
        AcquisitionJobState::Running => AbstractJobPhase::Running,
        AcquisitionJobState::HandingOver => AbstractJobPhase::Validated,
        AcquisitionJobState::Done {
            ending:
                JobEnding::Handoff {
                    handoff: AcquisitionHandoff::Titles(TitlesHandoff::Imported { .. }),
                },
        } => AbstractJobPhase::Imported,
        AcquisitionJobState::Done {
            ending: JobEnding::Handoff { .. },
        } => AbstractJobPhase::Removed,
        AcquisitionJobState::Done {
            ending: JobEnding::Failed,
        } => AbstractJobPhase::Failed,
        AcquisitionJobState::Done {
            ending: JobEnding::Cancelled,
        } => AbstractJobPhase::Cancelled,
    }
}

fn registered_transitions(job: &Registered, phase: AbstractJobPhase) -> Vec<Registered> {
    let mut after_cancel = job.clone();
    let cancel_ok = after_cancel.cancel();
    assert_eq!(cancel_ok, phase == AbstractJobPhase::Running);
    if matches!(
        phase,
        AbstractJobPhase::Validated | AbstractJobPhase::Imported
    ) {
        assert!(!cancel_ok, "validated or imported job must refuse cancel");
        assert_eq!(abstract_phase(&after_cancel), phase);
    }

    let mut after_finish_ok = job.clone();
    assert_eq!(
        after_finish_ok.finish(one_file(Vec::new())),
        phase == AbstractJobPhase::Running
    );

    let mut after_finish_fail = job.clone();
    assert_eq!(
        after_finish_fail.finish(AcquisitionOutcome::failed(
            RemoteAcquisitionFailureKind::ProviderPrivateProtocolFailed,
            "boom".to_string(),
        )),
        phase == AbstractJobPhase::Running
    );

    let mut after_import = job.clone();
    assert_eq!(
        after_import.handoff_done(AcquisitionHandoff::Titles(TitlesHandoff::Imported {
            count: 1,
        })),
        phase == AbstractJobPhase::Validated
    );

    let mut after_refused = job.clone();
    assert_eq!(
        after_refused.handoff_done(AcquisitionHandoff::Titles(TitlesHandoff::Removed {
            reason: HandoffRefusal::NothingAdded,
        },)),
        phase == AbstractJobPhase::Validated
    );

    let mut after_purge = job.clone();
    after_purge.request_purge();

    vec![
        after_cancel,
        after_finish_ok,
        after_finish_fail,
        after_import,
        after_refused,
        after_purge,
    ]
}

#[test]
fn bfs_model_proves_registered_job_handoff_and_cancel_invariants() {
    use std::collections::{HashSet, VecDeque};

    let init = titles_job("job-bfs");
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert((abstract_phase(&init), init.purge_pending()));
    queue.push_back(init);

    let mut transitions = 0usize;
    while let Some(job) = queue.pop_front() {
        let phase = abstract_phase(&job);
        let expected_holds = matches!(
            phase,
            AbstractJobPhase::Validated | AbstractJobPhase::Imported
        );
        assert_eq!(job.holds_staged_files(), expected_holds, "{phase:?}");
        assert_eq!(job.is_running(), phase == AbstractJobPhase::Running);
        assert_eq!(job.awaits_handoff(), phase == AbstractJobPhase::Validated);
        assert_eq!(
            job.is_done(),
            matches!(
                phase,
                AbstractJobPhase::Imported
                    | AbstractJobPhase::Removed
                    | AbstractJobPhase::Failed
                    | AbstractJobPhase::Cancelled
            )
        );

        for next in registered_transitions(&job, phase) {
            transitions += 1;
            let key = (abstract_phase(&next), next.purge_pending());
            if visited.insert(key) {
                queue.push_back(next);
            }
        }
    }

    assert_eq!(visited.len(), 12);
    assert_eq!(transitions, 72);
}
