use super::*;

#[test]
fn a_packet_reports_how_far_through_the_book_it_is() {
    let milliseconds = abb_ffmpeg::Rational::new(1, 1000);

    for (time, seconds, fraction) in [
        (Some(3_000), 12.0, Some(0.25)),
        (Some(60_000), 12.0, Some(1.0)),
        (None, 12.0, None),
        (Some(3_000), 0.0, None),
    ] {
        assert_eq!(packet_fraction(time, milliseconds, seconds), fraction);
    }
}
