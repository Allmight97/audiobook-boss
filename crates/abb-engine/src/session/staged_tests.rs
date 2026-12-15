use super::*;
use crate::session::metadata_form::MetadataField;
use crate::session::state::SessionState;
use crate::session::working_set::SelectionModifiers;
use crate::test_cases::support::form::field_of;
use crate::work_runtime::{OperationId, ProgressSnapshot, WorkProgressStage};
use abb_media_pipeline::audio::{AudioFile, AudioIntent};

fn path(name: &str) -> PathBuf {
    PathBuf::from(format!("/staged/{name}.m4b"))
}

fn pdf_path(input_id: &str) -> PathBuf {
    PathBuf::from(format!("/staged/{input_id}.pdf"))
}

const ENDED: crate::work_runtime::ChildEnd = crate::work_runtime::ChildEnd {
    started_at_ms: None,
    finished_at_ms: None,
    cancel_requested: false,
};

pub(crate) fn completed() -> ChildJobStatus {
    ChildJobStatus::Completed {
        end: ENDED,
        output_path: None,
    }
}

pub(crate) fn exported(titles: &[(&str, ChildJobStatus, bool)]) -> Vec<ChildJobSnapshot> {
    titles
        .iter()
        .map(|(input_id, status, warning)| ChildJobSnapshot {
            child_job_id: format!("child-{input_id}"),
            operation_id: OperationId("operation-1".into()),
            label: (*input_id).to_string(),
            status: status.clone(),
            progress: ProgressSnapshot {
                stage: WorkProgressStage::Complete,
                percentage: 100.0,
                message: String::new(),
                eta_seconds: None,
            },
            source_path: None,
            input_index: None,
            input_id: None,
            source_input_ids: input_id.split('+').map(str::to_string).collect(),
            job_id: None,
            message: None,
            supplemental_warning: warning.then(|| "PDF failed".to_string()),
            warnings: Vec::new(),
            output_update: None,
        })
        .collect()
}

fn staged() -> StagedSources {
    let mut staged = StagedSources::default();
    staged.register("job-1", "alpha", path("alpha"), vec![pdf_path("alpha")]);
    staged.register("job-1", "beta", path("beta"), Vec::new());
    staged.register("job-2", "gamma", path("gamma"), Vec::new());
    staged
}

#[test]
fn a_download_goes_only_when_every_title_from_it_is_finished_with() {
    let mut staged = staged();
    let free = HashSet::new();

    assert!(staged.finish(["alpha"]));
    assert!(
        staged.removable(&free, Instant::now()).is_empty(),
        "beta still needs job-1"
    );

    assert!(staged.finish_unlisted(&HashSet::from(["alpha", "gamma"])));
    assert_eq!(staged.removable(&free, Instant::now()), ["job-1"]);

    staged.removed("job-1");
    assert!(!staged.finish(["alpha"]), "a removed job is forgotten");
}

#[test]
fn only_titles_published_with_their_companions_finish_with_their_download() {
    let mut staged = staged();
    staged.register("job-3", "delta", path("delta"), Vec::new());
    staged.register("job-4", "omega", path("omega"), Vec::new());

    staged.finish_export(&exported(&[
        ("alpha+beta", completed(), false),
        ("gamma", completed(), false),
        ("delta", completed(), true),
        ("omega", ChildJobStatus::Skipped(ENDED), false),
    ]));

    assert_eq!(
        staged.removable(&HashSet::new(), Instant::now()),
        ["job-1", "job-2"]
    );
}

#[test]
fn a_finished_download_waits_while_anything_reads_its_files() {
    let mut staged = staged();
    staged.finish(["alpha", "beta"]);

    let reading_audio = HashSet::from([path("beta")]);
    assert!(staged.removable(&reading_audio, Instant::now()).is_empty());
    let reading_pdf = HashSet::from([PathBuf::from("/staged/alpha.pdf")]);
    assert!(staged.removable(&reading_pdf, Instant::now()).is_empty());
    assert_eq!(staged.removable(&HashSet::new(), Instant::now()), ["job-1"]);
}

#[test]
fn a_failed_removal_is_tried_again_only_after_the_retry_delay() {
    let mut staged = staged();
    staged.finish(["alpha", "beta"]);
    let failed = Instant::now();
    assert_eq!(staged.next_retry(), None);
    staged.removal_failed("job-1", failed);
    assert_eq!(staged.next_retry(), Some(failed + RETRY_DELAY));

    let free = HashSet::new();
    assert!(staged.removable(&free, failed).is_empty());
    assert!(staged.removable(&free, failed + RETRY_DELAY / 2).is_empty());
    assert_eq!(staged.removable(&free, failed + RETRY_DELAY), ["job-1"]);
}

#[test]
fn each_failed_removal_doubles_the_retry_delay_up_to_the_cap_and_reports_only_a_change() {
    let mut staged = staged();
    staged.finish(["alpha", "beta"]);
    let now = Instant::now();
    let mut delays = Vec::new();
    for _ in 0..8 {
        let reported = staged.removal_failed("job-1", now);
        delays.push((staged.next_retry().expect("retry") - now, reported));
    }

    let seconds = |secs| Duration::from_secs(secs);
    assert_eq!(
        delays,
        [
            (seconds(30), Some(seconds(30))),
            (seconds(60), Some(seconds(60))),
            (seconds(120), Some(seconds(120))),
            (seconds(240), Some(seconds(240))),
            (seconds(480), Some(seconds(480))),
            (MAX_RETRY_DELAY, Some(MAX_RETRY_DELAY)),
            (MAX_RETRY_DELAY, None),
            (MAX_RETRY_DELAY, None),
        ]
    );
}

fn listed(names: &[&str]) -> SessionState {
    let mut state = SessionState::default();
    let files = names
        .iter()
        .map(|name| AudioFile {
            input_id: name.to_string(),
            ..crate::test_cases::support::audio::ready(
                path(name),
                crate::test_cases::support::audio::probed_audio(),
            )
        })
        .collect();
    state.working_set.append_analyzed(
        files,
        &crate::test_cases::support::audio::default_m4b(AudioIntent::Auto),
    );
    for index in 0..names.len() {
        let modifiers = SelectionModifiers {
            multi: index > 0,
            range: false,
        };
        state.working_set.select_file(index, modifiers);
    }
    state.rebind();
    state
}

fn remove_download(state: &mut SessionState, name: &str) {
    state.staged.register("job", name, path(name), Vec::new());
    state
        .staged
        .finish_export(&exported(&[(name, completed(), false)]));
    let held = HashSet::new();
    assert_eq!(state.begin_staged_removal(&held, Instant::now()), ["job"]);
    state.finish_staged_removal("job", true, Instant::now());
}

fn typed(state: &mut SessionState, value: &str) {
    state.set_field(state.binding, MetadataField::Genre, value.to_string());
    state.settle();
}

fn shown_genre(state: &mut SessionState) -> String {
    state.settle();
    let metadata = state.update_since(None).metadata.expect("metadata part");
    field_of(&metadata.form, MetadataField::Genre).value
}

fn pending_genre(state: &SessionState, name: &str) -> bool {
    state
        .tags
        .pending(&path(name))
        .is_some_and(|pending| pending.patch.genre.is_some())
}

#[test]
fn typing_on_a_title_survives_its_download_leaving_even_when_invalid() {
    let mut state = listed(&["alpha"]);
    state.set_field(state.binding, MetadataField::Date, "soon".to_string());
    typed(&mut state, "Mystery");

    remove_download(&mut state, "alpha");

    assert_eq!(shown_genre(&mut state), "Mystery");
    let metadata = state.update_since(None).metadata.expect("metadata part");
    let date = field_of(&metadata.form, MetadataField::Date);
    assert_eq!(date.value, "soon");
    assert!(date.dirty);
}

#[test]
fn typing_on_a_multi_selection_survives_and_saves_to_the_local_title_too() {
    let mut state = listed(&["alpha", "local"]);
    typed(&mut state, "Mystery");

    remove_download(&mut state, "alpha");
    assert_eq!(shown_genre(&mut state), "Mystery");

    let plan = state
        .begin_save(&HashSet::new(), |_| false)
        .expect("a save");
    assert_eq!(plan.immediate.len(), 1);
    assert_eq!(plan.immediate[0].path, path("local"));
    assert!(pending_genre(&state, "alpha"), "kept for alpha's output");
}

#[test]
fn typing_on_a_grouped_title_survives_its_first_source_leaving() {
    let mut state = listed(&["alpha", "local"]);
    assert!(state.working_set.group_selected());
    state.rebind();
    typed(&mut state, "Mystery");

    remove_download(&mut state, "alpha");
    assert_eq!(shown_genre(&mut state), "Mystery");

    state.begin_save(&HashSet::new(), |_| false);
    assert!(pending_genre(&state, "alpha"), "kept for the output");
}
