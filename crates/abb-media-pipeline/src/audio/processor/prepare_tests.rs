use super::*;
use crate::test_cases::support::session::session_with;

#[tokio::test]
async fn cancellation_after_workspace_creation_keeps_cleanup_ownership() {
    use crate::audio::{get_file_list_info, AacDecoder};

    use crate::test_cases::media_fixtures::MediaLane;
    let lane = MediaLane::with_fixtures(&[1.0]);
    let files = get_file_list_info(&lane.inputs, AacDecoder::Auto)
        .expect("probe fixture")
        .files;
    let context = lane.context(session_with(
        crate::test_cases::support::session::cancelled_token(),
    ));
    assert!(prepare(&context, &files).is_err());
    assert_eq!(
        std::fs::read_dir(lane.workspace_root())
            .expect("the workspace root was created")
            .count(),
        0
    );
}

#[test]
fn preview_progress_caps_each_file_at_its_excerpt() {
    assert_eq!(progress_total_duration(vec![8.0, 240.0], true), 53.0);
}

#[test]
fn export_progress_sums_the_file_durations() {
    assert_eq!(progress_total_duration(vec![120.0, 240.0], false), 360.0);
}
