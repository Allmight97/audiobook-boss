use super::*;
use crate::test_cases::support::audio::{failed as failure, probed_audio, ready};

fn source(name: &str) -> AudioFile {
    let mut file = ready(format!("/books/{name}"), probed_audio());
    file.input_id = name.to_string();
    file
}

fn failed(name: &str) -> AudioFile {
    let mut file = source(name);
    file.status = failure("Cannot read");
    file
}

fn removed(name: &str) -> AudioFile {
    let mut file = source(name);
    file.status = AudioStatus::RemovedFinished;
    file
}

fn listed(sources: Vec<AudioFile>) -> AudioFile {
    displayed(&sources[0], sources.iter())
}

#[test]
fn a_group_is_ready_only_when_every_source_is() {
    let group = listed(vec![source("a"), source("b")]);
    assert!(group.is_ready());
    assert_eq!(group.error(), None);

    let group = listed(vec![source("a"), failed("b")]);
    assert_eq!(group.error(), Some("Cannot read"));

    let group = listed(vec![removed("a"), source("b")]);
    assert!(matches!(group.status, AudioStatus::RemovedFinished));
}

#[test]
fn a_failed_source_outranks_a_removed_one() {
    let group = listed(vec![removed("a"), failed("b")]);
    assert_eq!(group.error(), Some("Cannot read"));
}
