use super::*;
use crate::metadata::{CueSource, CueStatus};
use crate::test_cases::support::audio::{probed_audio, ready};

fn source(name: &str) -> AudioFile {
    ready(format!("/books/{name}.mp3"), probed_audio())
}

fn with_cue_chapters(mut file: AudioFile) -> AudioFile {
    if let Some(probed) = file.probed_mut() {
        probed.chapter_plan.from_cue = true;
    }
    file
}

fn with_cue_status(mut file: AudioFile, status: CueStatus) -> AudioFile {
    if let Some(probed) = file.probed_mut() {
        probed.cue_source = Some(CueSource::new(
            "alpha.cue".to_string(),
            status,
            String::new(),
        ));
    }
    file
}

fn refusal(files: &[AudioFile]) -> String {
    match FileListInfo::check_cue_chapters(files).expect_err("refused") {
        MediaError::InvalidInput(message) => message,
        other @ (MediaError::FileValidation(_)
        | MediaError::Io(_)
        | MediaError::Ffmpeg(_)
        | MediaError::TempDirectoryCreation(_)
        | MediaError::ResourceCleanup(_)
        | MediaError::General(_)
        | MediaError::ImageProcessing(_)
        | MediaError::Cancellation(_)) => panic!("{other:?}"),
    }
}

#[test]
fn a_merged_title_cannot_carry_cue_chapters() {
    let files = [with_cue_chapters(source("one")), source("two")];
    assert_eq!(
        refusal(&files),
        "Merging CUE-bearing inputs is not supported. Separate the titles or ignore CUE chapters."
    );
}

#[test]
fn a_cue_waiting_for_review_names_its_file_in_every_unreviewed_state() {
    for status in [CueStatus::NeedsConfirmation, CueStatus::Invalid] {
        let files = [with_cue_status(source("one"), status)];
        assert_eq!(
            refusal(&files),
            "Review alpha.cue: confirm its timestamp interpretation or ignore the CUE before converting."
        );
    }
}

#[test]
fn a_payload_with_a_cue_but_no_accepted_plan_is_refused() {
    let mut info = FileListInfo::from_files(vec![with_cue_status(source("one"), CueStatus::Ready)]);
    let error = apply_chapter_plans(&mut info, None).expect_err("an unreviewed sidecar");
    assert!(matches!(error, MediaError::InvalidInput(_)), "{error:?}");
}
