use super::*;

fn listed(set: KeySet) -> &'static [&'static str] {
    match set {
        KeySet::Keys(keys) => keys,
        KeySet::UserComments => panic!("a comment alias rule is not a key list"),
    }
}

type TextRow = (
    TextField,
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
);

#[test]
fn text_rows_list_the_keys_each_backend_reads_writes_and_drops() {
    let rows: [TextRow; 9] = [
        (TextField::Title, &["title"], &["title"], &["title"]),
        (
            TextField::Artist,
            &["artist"],
            &["artist", "album_artist"],
            &["artist", "album_artist"],
        ),
        (TextField::Album, &["album"], &["album"], &["album"]),
        (
            TextField::Composer,
            &["composer"],
            &["composer"],
            &["composer"],
        ),
        (TextField::Genre, &["genre"], &["genre"], &["genre"]),
        (
            TextField::Date,
            &["date", "year"],
            &["date"],
            &["date", "year"],
        ),
        (
            TextField::Description,
            &["description"],
            &["description"],
            &["description"],
        ),
        (
            TextField::Series,
            &["series", "----:com.apple.iTunes:SERIES", "show"],
            &["series"],
            &["series", "----:com.apple.iTunes:SERIES", "show"],
        ),
        (
            TextField::SeriesPart,
            &[
                "series-part",
                "----:com.apple.iTunes:SERIES-PART",
                "episode_sort",
            ],
            &["series-part"],
            &[
                "series-part",
                "----:com.apple.iTunes:SERIES-PART",
                "episode_sort",
            ],
        ),
    ];
    for (field, read, write, clear) in rows {
        let keys = text_keys(field);
        assert_eq!(listed(keys.read), read, "{field:?} read");
        assert_eq!(keys.write, write, "{field:?} write");
        assert!(listed(keys.drop_on_set).is_empty(), "{field:?} drop on set");
        assert_eq!(listed(keys.drop_on_clear), clear, "{field:?} drop on clear");
    }
}
