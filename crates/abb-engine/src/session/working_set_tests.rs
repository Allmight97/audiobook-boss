use super::*;
use abb_media_pipeline::audio::{AudioIntent, SampleRateConfig};
use proptest::prelude::*;

fn file(name: &str) -> AudioFile {
    let mut file = crate::test_cases::support::audio::ready(
        PathBuf::from(format!("/books/{name}")),
        crate::test_cases::support::audio::probed_audio(),
    );
    file.input_id = name.to_string();
    file
}

fn request(intent: AudioIntent) -> TitleAudioRequest {
    TitleAudioRequest {
        output: abb_media_pipeline::audio::OutputAudio::M4b {
            settings: abb_media_pipeline::audio::EncoderSettings::default(),
        },
        intent,
        sample_rate: SampleRateConfig::Auto,
    }
}

fn set_with(names: &[&str]) -> WorkingSet {
    let mut set = WorkingSet::default();
    set.append_analyzed(
        names.iter().map(|name| file(name)).collect(),
        &request(AudioIntent::Auto),
    );
    set
}

fn names(set: &WorkingSet) -> Vec<&str> {
    set.titles().iter().map(Title::id).collect()
}

fn anchors(set: &WorkingSet) -> Vec<&AudioFile> {
    set.titles().iter().map(Title::anchor).collect()
}

fn audio_request<'a>(set: &'a WorkingSet, title_id: &str) -> Option<&'a TitleAudioRequest> {
    set.title(title_id).map(Title::request)
}

fn choice_required(set: &WorkingSet) -> Vec<&str> {
    set.titles()
        .iter()
        .filter(|title| title.choice_required())
        .map(Title::id)
        .collect()
}

fn source_names(set: &WorkingSet, index: usize) -> Vec<&str> {
    set.titles()[index]
        .sources()
        .iter()
        .map(|source| source.file.input_id.as_str())
        .collect()
}

fn has_grouped_titles(set: &WorkingSet) -> bool {
    set.titles().iter().any(Title::is_grouped)
}

fn selected_names(set: &WorkingSet) -> Vec<&str> {
    set.selected_files()
        .into_iter()
        .map(|file| file.input_id.as_str())
        .collect()
}

const NO_MODIFIERS: SelectionModifiers = SelectionModifiers {
    multi: false,
    range: false,
};
const MULTI: SelectionModifiers = SelectionModifiers {
    multi: true,
    range: false,
};
const RANGE: SelectionModifiers = SelectionModifiers {
    multi: false,
    range: true,
};

#[test]
fn first_import_replaces_and_selects_a_single_valid_file() {
    let set = set_with(&["only.m4b"]);
    assert_eq!(names(&set), ["only.m4b"]);
    assert_eq!(set.selection(0).selected_indices, [0]);

    let many = set_with(&["a.m4b", "b.m4b", "a.m4b"]);
    assert_eq!(names(&many), ["a.m4b", "b.m4b"], "duplicate paths collapse");
    assert!(many.selection(0).selected_indices.is_empty());
}

#[test]
fn later_imports_append_only_unseen_files_and_report_duplicates() {
    let mut set = set_with(&["a.m4b", "b.m4b"]);
    set.select_file(1, NO_MODIFIERS);

    set.append_analyzed(
        vec![file("b.m4b"), file("c.m4b")],
        &request(AudioIntent::Encode),
    );
    assert_eq!(names(&set), ["a.m4b", "b.m4b", "c.m4b"]);
    assert_eq!(
        selected_names(&set),
        ["b.m4b"],
        "append keeps the selection"
    );
    assert_eq!(
        audio_request(&set, "c.m4b").expect("request").intent,
        AudioIntent::Encode,
        "a new title takes the defaults current at its import"
    );
    assert_eq!(
        audio_request(&set, "a.m4b").expect("request").intent,
        AudioIntent::Auto,
        "loaded titles keep their own request"
    );

    set.append_analyzed(vec![file("a.m4b")], &request(AudioIntent::Auto));
    assert_eq!(set.snapshot(0).notice, Some(InputNotice::DuplicatesOnly));
    assert_eq!(names(&set), ["a.m4b", "b.m4b", "c.m4b"]);
}

#[test]
fn selection_supports_single_toggle_and_range() {
    let mut set = set_with(&["a", "b", "c", "d"]);
    set.select_file(1, NO_MODIFIERS);
    set.select_file(3, RANGE);
    assert_eq!(set.selection(0).selected_indices, [1, 2, 3]);
    assert_eq!(set.selection(0).selected_anchor, Some(1));
    assert_eq!(set.selection(0).selected_lead, Some(3));

    set.select_file(2, MULTI);
    assert_eq!(set.selection(0).selected_indices, [1, 3]);
    set.select_file(0, MULTI);
    assert_eq!(set.selection(0).selected_indices, [0, 1, 3]);
    assert_eq!(set.selection(0).selected_anchor, Some(0));

    set.clear_selection();
    assert!(set.selection(0).selected_indices.is_empty());
    assert_eq!(set.selection(0).selected_anchor, None);
    assert_eq!(
        names(&set),
        ["a", "b", "c", "d"],
        "selection never changes files"
    );
}

#[test]
fn an_unknown_select_title_id_changes_nothing() {
    let mut set = set_with(&["a", "b"]);
    set.select_title("a", NO_MODIFIERS);
    set.select_title("nobody", NO_MODIFIERS);
    assert_eq!(selected_names(&set), ["a"]);
    assert_eq!(set.selection(0).selected_anchor, Some(0));
}

#[test]
fn range_selection_resolves_anchor_and_target_by_id_after_reorder() {
    let mut set = set_with(&["a", "b", "c", "d"]);
    set.select_title("b", NO_MODIFIERS);
    set.reorder_files(0, 3);
    assert_eq!(names(&set), ["b", "c", "d", "a"]);
    set.select_title("d", RANGE);
    assert_eq!(selected_names(&set), ["b", "c", "d"]);
    assert_eq!(set.selection(0).selected_anchor, Some(0));
    assert_eq!(set.selection(0).selected_lead, Some(2));
}

#[test]
fn removing_a_title_above_the_anchor_keeps_shift_click_extending_from_the_same_title() {
    let mut set = set_with(&["a", "b", "c", "d", "e"]);
    set.select_title("d", NO_MODIFIERS);
    set.select_title("b", RANGE);
    assert_eq!(selected_names(&set), ["b", "c", "d"]);

    set.remove_file(0);
    set.select_title("e", RANGE);

    assert_eq!(selected_names(&set), ["d", "e"]);
}

#[test]
fn reordering_and_sorting_keep_the_selected_titles_selected() {
    let mut set = set_with(&["Part 10.m4b", "Part 2.m4b", "part 1.m4b"]);
    set.select_file(1, NO_MODIFIERS);

    set.toggle_sort();
    assert_eq!(names(&set), ["part 1.m4b", "Part 2.m4b", "Part 10.m4b"]);
    assert_eq!(selected_names(&set), ["Part 2.m4b"]);
    assert_eq!(set.snapshot(0).sort_direction, SortDirection::Ascending);
    assert!(set.snapshot(0).order_differs_from_import);

    set.toggle_sort();
    assert_eq!(names(&set), ["Part 10.m4b", "Part 2.m4b", "part 1.m4b"]);
    assert_eq!(selected_names(&set), ["Part 2.m4b"]);

    set.move_file(1, MoveDirection::Up);
    assert_eq!(names(&set), ["Part 2.m4b", "Part 10.m4b", "part 1.m4b"]);
    assert_eq!(selected_names(&set), ["Part 2.m4b"]);
    assert_eq!(
        set.snapshot(0).sort_direction,
        SortDirection::None,
        "a manual reorder clears the sort claim"
    );

    set.reorder_files(0, 2);
    assert_eq!(names(&set), ["Part 10.m4b", "part 1.m4b", "Part 2.m4b"]);
    assert_eq!(selected_names(&set), ["Part 2.m4b"]);

    set.restore_import_order();
    assert_eq!(names(&set), ["Part 10.m4b", "Part 2.m4b", "part 1.m4b"]);
    assert_eq!(selected_names(&set), ["Part 2.m4b"]);
    assert!(!set.snapshot(0).order_differs_from_import);
}

#[test]
fn a_locked_order_blocks_every_mutation() {
    let mut set = set_with(&["a", "b", "c"]);
    set.select_file(0, NO_MODIFIERS);
    set.select_file(1, MULTI);
    set.set_order_locked(true);

    set.move_file(0, MoveDirection::Down);
    set.reorder_files(0, 2);
    set.toggle_sort();
    set.restore_import_order();
    assert!(set.remove_file(0).is_empty());
    assert!(!set.clear_all());
    assert!(!set.group_selected());
    set.set_audio_request("a", request(AudioIntent::Encode));

    assert_eq!(names(&set), ["a", "b", "c"]);
    assert_eq!(
        audio_request(&set, "a").expect("request").intent,
        AudioIntent::Auto
    );
}

#[test]
fn audio_choices_follow_title_identity_through_reorder_and_end_with_removal() {
    let mut set = set_with(&["a", "b", "c"]);
    set.set_audio_request("b", request(AudioIntent::Preserve));
    set.reorder_files(1, 0);
    set.toggle_sort();
    assert_eq!(
        audio_request(&set, "b").expect("request").intent,
        AudioIntent::Preserve
    );

    let index = set.index_of("b").expect("b is loaded");
    let removed = set.remove_file(index);
    assert_eq!(removed.len(), 1);
    assert!(audio_request(&set, "b").is_none());

    set.set_audio_request("b", request(AudioIntent::Encode));
    assert!(
        audio_request(&set, "b").is_none(),
        "a removed title cannot receive a choice"
    );
}

#[test]
fn grouping_keeps_the_first_title_as_anchor_and_splitting_restores_the_sources() {
    let mut set = set_with(&["a", "b", "c"]);
    set.select_file(0, NO_MODIFIERS);
    set.select_file(2, MULTI);
    assert!(set.group_selected());

    assert_eq!(names(&set), ["a", "b"]);
    assert_eq!(selected_names(&set), ["a"]);
    assert_eq!(source_names(&set, 0), ["a", "c"]);

    set.reorder_sources("a", 0, 1);
    assert_eq!(names(&set), ["a", "b"], "a source reorder keeps the anchor");
    assert_eq!(source_names(&set, 0)[0], "c");

    set.append_analyzed(vec![file("c")], &request(AudioIntent::Auto));
    assert_eq!(
        set.snapshot(0).notice,
        Some(InputNotice::DuplicatesOnly),
        "a source hidden inside a group is not imported again"
    );

    assert!(set.ungroup("a"));
    assert_eq!(names(&set), ["c", "a", "b"]);
    assert_eq!(selected_names(&set), ["c", "a"]);
    assert!(!has_grouped_titles(&set));
}

#[test]
fn grouping_titles_with_different_audio_choices_requires_an_explicit_choice() {
    let mut set = set_with(&["a", "b"]);
    set.set_audio_request("b", request(AudioIntent::Preserve));
    set.select_all();
    assert!(set.group_selected());
    assert_eq!(choice_required(&set), ["a"]);

    set.set_audio_request("a", request(AudioIntent::Encode));
    assert!(choice_required(&set).is_empty());

    let mut same = set_with(&["a", "b"]);
    same.select_all();
    assert!(same.group_selected());
    assert!(choice_required(&same).is_empty());
}

#[test]
fn ungrouping_returns_each_source_its_own_audio_choice_and_the_anchor_the_group_choice() {
    let mut set = set_with(&["a", "b"]);
    set.set_audio_request("b", request(AudioIntent::Preserve));
    set.select_all();
    assert!(set.group_selected());
    set.set_audio_request("a", request(AudioIntent::Encode));

    assert!(set.ungroup("a"));

    let intent = |set: &WorkingSet, id: &str| audio_request(set, id).expect("listed").intent;
    assert_eq!(intent(&set, "a"), AudioIntent::Encode);
    assert_eq!(intent(&set, "b"), AudioIntent::Preserve);
    assert!(choice_required(&set).is_empty());
}

#[test]
fn removing_a_grouped_title_removes_every_source() {
    let mut set = set_with(&["a", "b", "c"]);
    set.select_file(0, NO_MODIFIERS);
    set.select_file(1, MULTI);
    assert!(set.group_selected());

    let removed = set.remove_file(0);
    assert_eq!(removed.len(), 2);
    assert_eq!(names(&set), ["c"]);
    assert!(!has_grouped_titles(&set));
    assert_eq!(set.source_paths().len(), 1);
}

#[test]
fn a_cue_choice_confirms_or_ignores_without_touching_other_sources() {
    use abb_media_pipeline::metadata::{ChapterPlan, ChapterSpec, CueSource};

    let embedded = vec![ChapterSpec {
        title: Some("Embedded".into()),
        start_ms: 0,
        end_ms: 1000,
    }];
    let mut with_cue = file("cue.mp3");
    crate::test_cases::support::audio::probed_mut(&mut with_cue).chapters = embedded.clone();
    crate::test_cases::support::audio::probed_mut(&mut with_cue).chapter_plan = ChapterPlan {
        chapters: vec![ChapterSpec {
            title: Some("From CUE".into()),
            start_ms: 0,
            end_ms: 500,
        }],
        from_cue: true,
        source_fingerprint: "1:1".into(),
    };
    crate::test_cases::support::audio::probed_mut(&mut with_cue).cue_source = Some(CueSource::new(
        "cue.cue".into(),
        CueStatus::NeedsConfirmation,
        String::new(),
    ));
    let mut set = WorkingSet::default();
    set.append_analyzed(
        vec![with_cue, file("plain.mp3")],
        &request(AudioIntent::Auto),
    );

    let cue = |set: &WorkingSet| {
        crate::test_cases::support::audio::probed(anchors(set)[0])
            .cue_source
            .clone()
            .expect("cue source")
    };
    assert_eq!(
        cue(&set).actions,
        [CueChoice::ConfirmHundredths, CueChoice::Ignore]
    );

    set.choose_cue("cue.mp3", CueChoice::ConfirmHundredths);
    assert_eq!(cue(&set).status, CueStatus::Ready);
    assert_eq!(cue(&set).actions, [CueChoice::Ignore]);

    set.choose_cue("cue.mp3", CueChoice::ConfirmHundredths);
    assert_eq!(cue(&set).status, CueStatus::Ready);

    set.choose_cue("cue.mp3", CueChoice::Ignore);
    assert_eq!(cue(&set).status, CueStatus::Ignored);
    assert!(cue(&set).actions.is_empty());
    let plan = crate::test_cases::support::audio::probed(anchors(&set)[0])
        .chapter_plan
        .clone();
    assert!(!plan.from_cue);
    assert_eq!(plan.chapters, embedded);
    assert!(crate::test_cases::support::audio::probed(anchors(&set)[1])
        .cue_source
        .is_none());
}

#[derive(Debug, Clone)]
enum Step {
    Import(Vec<u8>),
    Select(usize, bool, bool),
    SelectAll,
    ClearSelection,
    Remove(usize),
    Move(usize, bool),
    Reorder(usize, usize),
    Sort,
    RestoreOrder,
    Group,
    Ungroup(usize),
    ReorderSources(usize, usize, usize),
    Lock(bool),
    ClearAll,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        prop::collection::vec(0u8..12, 1..4).prop_map(Step::Import),
        (0usize..8, any::<bool>(), any::<bool>()).prop_map(|(i, m, r)| Step::Select(i, m, r)),
        Just(Step::SelectAll),
        Just(Step::ClearSelection),
        (0usize..8).prop_map(Step::Remove),
        (0usize..8, any::<bool>()).prop_map(|(i, up)| Step::Move(i, up)),
        (0usize..8, 0usize..8).prop_map(|(a, b)| Step::Reorder(a, b)),
        Just(Step::Sort),
        Just(Step::RestoreOrder),
        Just(Step::Group),
        (0usize..8).prop_map(Step::Ungroup),
        (0usize..8, 0usize..4, 0usize..4).prop_map(|(i, a, b)| Step::ReorderSources(i, a, b)),
        any::<bool>().prop_map(Step::Lock),
        Just(Step::ClearAll),
    ]
}

fn id_at(set: &WorkingSet, index: usize) -> Option<String> {
    set.titles().get(index).map(|title| title.id().to_string())
}

fn anchor_id(set: &WorkingSet) -> Option<String> {
    set.selection(0)
        .selected_anchor
        .and_then(|index| id_at(set, index))
}

fn apply(set: &mut WorkingSet, step: Step) {
    match step {
        Step::Import(ids) => set.append_analyzed(
            ids.iter().map(|id| file(&format!("book-{id}"))).collect(),
            &request(AudioIntent::Auto),
        ),
        Step::Select(index, multi, range) => {
            if let Some(id) = id_at(set, index) {
                set.select_title(&id, SelectionModifiers { multi, range });
            }
        }
        Step::SelectAll => set.select_all(),
        Step::ClearSelection => set.clear_selection(),
        Step::Remove(index) => {
            set.remove_file(index);
        }
        Step::Move(index, up) => set.move_file(
            index,
            if up {
                MoveDirection::Up
            } else {
                MoveDirection::Down
            },
        ),
        Step::Reorder(from, to) => set.reorder_files(from, to),
        Step::Sort => set.toggle_sort(),
        Step::RestoreOrder => set.restore_import_order(),
        Step::Group => {
            set.group_selected();
        }
        Step::Ungroup(index) => {
            if let Some(id) = id_at(set, index) {
                set.ungroup(&id);
            }
        }
        Step::ReorderSources(index, from, to) => {
            if let Some(id) = id_at(set, index) {
                set.reorder_sources(&id, from, to);
            }
        }
        Step::Lock(locked) => set.set_order_locked(locked),
        Step::ClearAll => {
            set.clear_all();
        }
    }
}

proptest! {
    #[test]
    fn any_intent_sequence_keeps_the_working_set_consistent(
        steps in prop::collection::vec(step(), 0..60)
    ) {
        let mut set = WorkingSet::default();
        for step in steps {
            let anchor_before = anchor_id(&set);
            let keeps_anchor = match &step {
                Step::Remove(index) => id_at(&set, *index) != anchor_before,
                Step::Move(..) | Step::Reorder(..) | Step::Sort | Step::RestoreOrder => true,
                Step::Import(_) | Step::Select(..) | Step::SelectAll | Step::ClearSelection | Step::Group | Step::Ungroup(_) | Step::ReorderSources(..) | Step::Lock(_) | Step::ClearAll => false,
            };
            apply(&mut set, step);
            let snapshot = set.snapshot(0);
            let selection = set.selection(0);
            let count = snapshot.titles.len();

            let mut sorted = selection.selected_indices.clone();
            sorted.sort_unstable();
            sorted.dedup();
            prop_assert_eq!(&sorted, &selection.selected_indices);
            prop_assert!(selection.selected_indices.iter().all(|index| *index < count));
            if let Some(anchor) = selection.selected_anchor {
                prop_assert!(anchor < count);
            }
            if let Some(anchor) = selection.selected_anchor {
                prop_assert!(selection.selected_indices.contains(&anchor));
            }
            if keeps_anchor {
                let still_selected = |id: &String| {
                    selection
                        .selected_indices
                        .iter()
                        .any(|index| id_at(&set, *index).as_ref() == Some(id))
                };
                if let Some(id) = anchor_before.filter(still_selected) {
                    prop_assert_eq!(anchor_id(&set), Some(id));
                }
            }

            let mut paths = Vec::new();
            for title in &snapshot.titles {
                for source in &title.sources {
                    paths.push(source.file.path.clone());
                }
            }
            let unique: HashSet<_> = paths.iter().cloned().collect();
            prop_assert_eq!(unique.len(), paths.len());

            for title in &snapshot.titles {
                prop_assert!(title.sources.iter().any(|source| source.file.input_id == title.anchor.input_id));
            }
            for title in set.titles() {
                prop_assert!(title.is_grouped() || !title.choice_required());
            }
        }
    }
}

#[test]
fn a_tag_write_moves_a_chapter_plan_only_when_the_file_was_as_inspected() {
    let planned = |name: &str, fingerprint: &str| {
        let mut file = file(name);
        crate::test_cases::support::audio::probed_mut(&mut file).chapter_plan =
            abb_media_pipeline::metadata::ChapterPlan {
                chapters: Vec::new(),
                from_cue: false,
                source_fingerprint: fingerprint.to_string(),
            };
        file
    };
    let mut set = WorkingSet::default();
    set.append_analyzed(
        vec![planned("saved", "10:1"), planned("changed", "10:1")],
        &request(AudioIntent::Auto),
    );
    let fingerprint = |set: &WorkingSet, name: &str| {
        anchors(set)
            .iter()
            .find(|file| file.input_id == name)
            .and_then(|file| file.probed())
            .map(|probed| probed.chapter_plan.source_fingerprint.clone())
    };

    set.note_tag_write(
        Path::new("/books/saved"),
        &Rewrite {
            before: "10:1".into(),
            after: "20:2".into(),
            after_bytes: 20,
        },
    );
    set.note_tag_write(
        Path::new("/books/changed"),
        &Rewrite {
            before: "15:5".into(),
            after: "25:6".into(),
            after_bytes: 25,
        },
    );

    assert_eq!(fingerprint(&set, "saved").as_deref(), Some("20:2"));
    assert_eq!(
        fingerprint(&set, "changed").as_deref(),
        Some("10:1"),
        "a file changed outside ABB before the write stays caught"
    );
}

#[test]
fn a_removed_download_stays_as_finished_history_and_leaves_other_rows_alone() {
    let mut set = set_with(&["a", "b", "c"]);
    set.select_file(0, NO_MODIFIERS);
    set.select_file(2, MULTI);
    assert!(set.group_selected());
    set.attach_companions(
        "c",
        vec![
            abb_media_pipeline::output_artifact::SupplementalProcessingAsset {
                path: PathBuf::from("/books/c.pdf"),
                file_name: "c.pdf".to_string(),
                size_bytes: 128,
                sha256: "abc".to_string(),
            },
        ],
    );

    set.sources_removed(&[
        PathBuf::from("/books/c"),
        PathBuf::from("/books/c.pdf"),
        PathBuf::from("/books/b"),
    ]);

    let snapshot = set.snapshot(0);
    let removed = |file: &AudioFile| {
        matches!(
            file.status,
            abb_media_pipeline::audio::AudioStatus::RemovedFinished
        )
    };
    assert!(removed(&snapshot.titles[1].anchor));
    let sources = &snapshot.titles[0].sources;
    assert!(sources[0].file.is_ready());
    assert!(removed(&sources[1].file));
    assert!(sources[1].companions.is_empty());
}

#[test]
fn a_saved_title_and_author_rename_the_listed_source_and_clearing_returns_the_file_name() {
    let mut set = set_with(&["dune.m4b", "other.m4b"]);
    let before = set.titles_changes();
    let saved = |title, artist| MetadataIntentPatch {
        title,
        artist,
        ..Default::default()
    };

    set.note_saved_names(
        Path::new("/books/dune.m4b"),
        &saved(
            Some(PatchOp::Set("  Dune  ".into())),
            Some(PatchOp::Set(" Herbert ".into())),
        ),
    );

    let listed = |set: &WorkingSet, name: &str| {
        let file = set.title(name).expect("listed").anchor();
        (file.label.clone(), file.artist.clone())
    };
    assert_eq!(
        listed(&set, "dune.m4b"),
        ("Dune".to_string(), Some("Herbert".to_string()))
    );
    assert_eq!(listed(&set, "other.m4b"), ("other.m4b".to_string(), None));
    assert!(set.titles_changes() > before);

    set.note_saved_names(
        Path::new("/books/dune.m4b"),
        &saved(Some(PatchOp::Clear), Some(PatchOp::Clear)),
    );
    assert_eq!(listed(&set, "dune.m4b"), ("dune.m4b".to_string(), None));
}

#[test]
fn grouping_is_offered_for_two_selected_titles_while_the_order_is_open() {
    let mut set = set_with(&["a", "b", "c"]);
    set.select_file(0, NO_MODIFIERS);
    assert!(!set.selection(0).can_group);

    set.select_file(1, MULTI);
    assert!(set.selection(0).can_group);

    set.set_order_locked(true);
    assert!(!set.selection(0).can_group);
}

#[test]
fn sorting_and_restoring_keep_both_ends_of_a_range() {
    let mut set = set_with(&["c.m4b", "a.m4b", "b.m4b"]);
    set.select_file(0, NO_MODIFIERS);
    set.select_file(
        1,
        SelectionModifiers {
            range: true,
            multi: false,
        },
    );
    set.toggle_sort();
    assert_eq!(set.selection(0).selected_lead, Some(0));
    set.restore_import_order();
    assert_eq!(set.selection(0).selected_lead, Some(1));
}
