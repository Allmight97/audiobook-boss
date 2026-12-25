use super::*;

#[test]
fn preview_progress_caps_each_file_at_its_excerpt_and_export_progress_does_not() {
    assert_eq!(progress_total_duration(vec![8.0, 240.0], true), 53.0);
    assert_eq!(progress_total_duration(vec![8.0, 240.0], false), 248.0);
}
