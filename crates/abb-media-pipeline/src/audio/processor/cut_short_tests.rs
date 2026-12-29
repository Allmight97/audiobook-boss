use super::*;

fn warning(read: f64, stated: f64, length_estimated: bool) -> Option<String> {
    SourceRead {
        seconds: read,
        length_estimated,
    }
    .cut_short_warning(Path::new("/books/Part 1.mp3"), stated, false)
}

#[test]
fn a_missing_hour_is_said_as_a_clock_shows_it() {
    assert_eq!(
        warning(3_599.6, 37_230.0, false).as_deref(),
        Some("Part 1.mp3 ended at 1:00:00, but its length is given as 10:20:30. The file may be incomplete.")
    );
}

#[test]
fn padding_longer_sources_and_estimated_lengths_are_not_called_incomplete() {
    assert_eq!(warning(59.0, 60.0, false), None);
    assert_eq!(warning(61.0, 60.0, false), None);
    assert_eq!(warning(10.0, 60.0, true), None);
}
