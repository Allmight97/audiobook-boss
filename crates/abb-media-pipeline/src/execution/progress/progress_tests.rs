use super::converting_percentage_from_seconds;

#[test]
fn converting_percentage_maps_into_the_converting_range_and_never_exceeds_its_max() {
    for (seconds, total, percentage) in [
        (0.0, 100.0, 10.0),
        (50.0, 100.0, 44.5),
        (500.0, 100.0, 79.0),
        (5.0, 0.0, 10.0),
    ] {
        assert_eq!(
            converting_percentage_from_seconds(seconds, total),
            percentage,
            "{seconds} of {total}"
        );
    }
}
