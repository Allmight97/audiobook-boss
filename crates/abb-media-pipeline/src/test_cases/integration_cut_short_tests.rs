use super::media_fixtures::MediaLane;
use crate::audio::execute_audio_engine;
use crate::test_cases::support::session::idle_session;
use abb_test_fixtures::media::write_sine_mp3;
use std::fs;
use tempfile::TempDir;

#[tokio::test]
async fn a_source_cut_short_exports_with_a_warning_and_whole_sources_without_one() {
    let tmp = TempDir::new().expect("cut short workspace");
    let [cut, whole] = ["Part 1.mp3", "Part 2.mp3"].map(|name| {
        let path = tmp.path().join(name);
        write_sine_mp3(&path, 12.0, 440.0);
        path
    });
    let bytes = fs::read(&cut).expect("read source");
    fs::write(&cut, &bytes[..bytes.len() / 2]).expect("cut source");

    let said =
        "Part 1.mp3 ended at 0:06, but its length is given as 0:12. The file may be incomplete.";
    let mid_merge = format!("{said} Chapters after it start too late.");
    for (inputs, warnings) in [
        (vec![cut.clone()], vec![said.to_string()]),
        (vec![cut.clone(), whole.clone()], vec![mid_merge]),
        (vec![whole.clone(), cut], vec![said.to_string()]),
        (vec![whole], Vec::new()),
    ] {
        let lane = MediaLane::for_inputs(inputs.clone());
        let outcome = execute_audio_engine(lane.execution_request(idle_session(), None))
            .await
            .expect("export");
        assert_eq!(outcome.warnings, warnings, "{inputs:?}");
        assert!(lane.output_path().exists());
    }
}
