use super::*;
use serde_json::json;

#[test]
fn nearest_search_takes_the_first_subtree_with_any_key_and_skips_empty_strings() {
    let value = json!({
        "a": { "url": "", "fallback": { "url": "generic" } },
        "b": { "content_url": "audio" }
    });
    assert_eq!(
        find_nearest_non_empty_string_for_keys(&value, &["content_url", "url"]),
        Some("generic".to_string())
    );
    assert_eq!(
        find_nearest_non_empty_string_for_keys(&value, &["content_url"]),
        Some("audio".to_string())
    );
}

#[test]
fn a_nested_match_reports_its_path_through_an_array() {
    assert_eq!(
        find_nearest_non_empty_string_with_path(&json!({"a": [{"x": 1}, {"url": "u"}]}), &["url"]),
        Some((
            "u".to_string(),
            vec![
                OwnedPathStep::Key("a".into()),
                OwnedPathStep::Index(1),
                OwnedPathStep::Key("url".into())
            ]
        ))
    );
}
