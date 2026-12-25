use super::*;
use crate::session::title::Title;
use crate::test_cases::support::session::{companions_of, has_companions};
use abb_media_pipeline::output_artifact::SupplementalProcessingAsset;

fn companion(name: &str) -> SupplementalProcessingAsset {
    SupplementalProcessingAsset {
        path: PathBuf::from(format!("/books/{name}")),
        file_name: name.to_string(),
        size_bytes: 16,
        sha256: "abc".to_string(),
    }
}

fn import(
    desk: &mut Desk,
    files: Vec<AudioFile>,
    companions: HashMap<PathBuf, Vec<SupplementalProcessingAsset>>,
) {
    let mut run = ImportRun::new(
        desk.state.working_set.clears(),
        files.len(),
        companions,
        Vec::new(),
    );
    assert_eq!(desk.state.land_import(&mut run, files), Landing::Finished);
}

#[test]
fn local_import_attaches_companions_only_to_valid_files_and_backfills_when_folder_reimported() {
    let mut desk = Desk::open(&[], &[]);
    let valid = audio_file("alpha", true);
    let invalid = audio_file("broken", false);
    let initial = HashMap::from([(path("broken"), vec![companion("ignored.pdf")])]);

    import(&mut desk, vec![valid, invalid], initial);
    desk.state.settle();

    let titles = desk.state.update_since(None).titles.expect("titles");
    assert!(!has_companions(&titles));

    let reimport = audio_file("alpha", true);
    let with_pdf = HashMap::from([(path("alpha"), vec![companion("guide.pdf")])]);
    import(&mut desk, vec![reimport], with_pdf);
    desk.state.settle();

    let titles = desk.state.update_since(None).titles.expect("titles");
    assert_eq!(companions_of(&titles, "alpha"), ["guide.pdf"]);

    let replacement = audio_file("alpha", true);
    let other_pdf = HashMap::from([(path("alpha"), vec![companion("other.pdf")])]);
    import(&mut desk, vec![replacement], other_pdf);
    desk.state.settle();

    let titles = desk.state.update_since(None).titles.expect("titles");
    assert_eq!(
        companions_of(&titles, "alpha"),
        ["guide.pdf"],
        "existing companions stay untouched on duplicate reimport"
    );
}

#[test]
fn a_long_import_fills_the_list_as_files_arrive_and_keeps_what_the_user_does_meanwhile() {
    let mut desk = Desk::open(&[], &[]);
    let mut run = ImportRun::new(0, 3, HashMap::new(), Vec::new());
    let mut land = |desk: &mut Desk, name| {
        desk.state
            .land_import(&mut run, vec![audio_file(name, true)])
    };

    assert_eq!(land(&mut desk, "gamma"), Landing::More);
    assert!(
        desk.state.working_set.selected_indices().is_empty(),
        "one title so far is not a lone title"
    );
    desk.state
        .working_set
        .select_file(0, SelectionModifiers::default());
    let selected = |desk: &Desk| {
        desk.state
            .working_set
            .selected_files()
            .iter()
            .map(|file| file.path.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(land(&mut desk, "beta"), Landing::More);
    desk.state.working_set.toggle_sort();
    assert_eq!(land(&mut desk, "alpha"), Landing::Finished);
    let order: Vec<_> = desk
        .state
        .working_set
        .titles()
        .iter()
        .map(Title::id)
        .collect();
    assert_eq!(order, ["alpha", "beta", "gamma"]);
    assert_eq!(selected(&desk), [path("gamma")]);
}

#[test]
fn clearing_the_list_stops_the_import_that_was_filling_it() {
    let mut desk = Desk::open(&[], &[]);
    let mut run = ImportRun::new(0, 2, HashMap::new(), Vec::new());
    let first = vec![audio_file("alpha", true)];
    assert_eq!(desk.state.land_import(&mut run, first), Landing::More);
    desk.state.working_set.clear_all();
    let second = vec![audio_file("beta", true)];
    assert_eq!(desk.state.land_import(&mut run, second), Landing::Finished);
    assert!(desk.state.working_set.titles().is_empty());
}
