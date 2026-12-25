use super::*;

#[test]
fn extract_asin_finds_first_asin() {
    let query = "Project Hail Mary B01234ABCD [uk]";
    assert_eq!(extract_asin(query), Some("B01234ABCD".to_string()));
}

#[test]
fn a_region_tag_is_read_and_left_out_of_the_query() {
    for (query, region, text) in [
        ("The Martian [uk]", "uk", "The Martian"),
        ("[us] The Martian", "us", "The Martian"),
    ] {
        assert_eq!(extract_region_override(query).as_deref(), Some(region));
        assert_eq!(strip_region_overrides(query), text);
    }
}

#[test]
fn split_primary_series_name_parses_part() {
    let input = "Frontiers Saga, Part 3: Fringe Worlds";
    let (series, subseries) =
        split_primary_series_name(input).expect("expected to parse primary series name");
    assert_eq!(series, "Frontiers Saga");
    assert_eq!(subseries, "Part 3 - Fringe Worlds");
}

#[test]
fn clean_series_part_extracts_number() {
    assert_eq!(
        clean_series_part(Some("Book 12".to_string())),
        Some("12".to_string())
    );
    assert_eq!(
        clean_series_part(Some("Part 3.5".to_string())),
        Some("3.5".to_string())
    );
    assert_eq!(clean_series_part(Some("Nope".to_string())), None);
    assert_eq!(clean_series_part(Some("".to_string())), None);
}
