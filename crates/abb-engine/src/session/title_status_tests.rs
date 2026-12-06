use super::*;
use std::path::PathBuf;

fn source(name: &str) -> AudioFile {
    let mut file = AudioFile::new(PathBuf::from(format!("/books/{name}")));
    file.input_id = name.to_string();
    file.status = TitleStatus::Ready;
    file
}

fn failed(name: &str) -> AudioFile {
    let mut file = source(name);
    file.status = TitleStatus::Failed;
    file.error = Some("Cannot read".into());
    file
}

fn removed(name: &str) -> AudioFile {
    let mut file = source(name);
    file.status = TitleStatus::RemovedFinished;
    file.error = Some("Exported. Its download was removed.".into());
    file
}

fn listed(sources: Vec<AudioFile>) -> AudioFile {
    let mut files = vec![sources[0].clone()];
    let by_title = BTreeMap::from([(sources[0].input_id.clone(), sources)]);
    publish(&mut files, &by_title);
    files.remove(0)
}

#[test]
fn a_group_is_ready_only_when_every_source_is() {
    let group = listed(vec![source("a"), source("b")]);
    assert_eq!(group.status, TitleStatus::Ready);
    assert_eq!(group.error, None);

    let group = listed(vec![source("a"), failed("b")]);
    assert_eq!(group.status, TitleStatus::Failed);
    assert_eq!(group.error.as_deref(), Some("Cannot read"));

    let group = listed(vec![removed("a"), source("b")]);
    assert_eq!(group.status, TitleStatus::RemovedFinished);
    assert_eq!(
        group.error.as_deref(),
        Some("Exported. Its download was removed.")
    );
}

#[test]
fn a_failed_source_outranks_a_removed_one() {
    let group = listed(vec![removed("a"), failed("b")]);
    assert_eq!(group.status, TitleStatus::Failed);
    assert_eq!(group.error.as_deref(), Some("Cannot read"));
}
