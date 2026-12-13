use std::path::PathBuf;

use abb_engine::metadata_lookup::{MetadataSource, OnlineMetadataResult};
use abb_engine::session::{LookupQueuePosition, LookupStatus, QueueStep};

use super::{
    format_duration_hours, format_publication_date, format_series_summary, joined_or_dash,
    queue_context, source_label, status_message, StatusTone,
};

fn sample_result() -> OnlineMetadataResult {
    OnlineMetadataResult {
        source: MetadataSource::Audnexus,
        source_id: "B0001".into(),
        title: "Dune".into(),
        authors: vec!["Frank Herbert".into()],
        narrators: vec!["Scott Brick".into()],
        series: Some("Dune Chronicles".into()),
        series_part: Some("1".into()),
        subseries: None,
        subseries_part: None,
        description: None,
        published_date: Some("1965-08-01".into()),
        duration_seconds: Some(75_600),
        cover_url: None,
        cover: None,
        audible_only: Some(false),
    }
}

#[test]
fn status_text_matches_lookup_variants() {
    use LookupStatus as S;
    use StatusTone as T;
    let cases = [
        (None, "", T::Info),
        (
            Some(S::NoValidTitle),
            "Select a valid file to search metadata.",
            T::Error,
        ),
        (Some(S::Searching), "Searching metadata sources…", T::Info),
        (
            Some(S::Found {
                count: 3,
                partial: false,
                after: None,
            }),
            "Found 3 results.",
            T::Success,
        ),
        (
            Some(S::Found {
                count: 1,
                partial: true,
                after: None,
            }),
            "Found 1 results. Some lookup data was unavailable; showing available results.",
            T::Info,
        ),
        (
            Some(S::Found {
                count: 2,
                partial: false,
                after: Some(QueueStep::Applied),
            }),
            "Metadata applied. Found 2 results.",
            T::Success,
        ),
        (
            Some(S::Found {
                count: 2,
                partial: false,
                after: Some(QueueStep::AppliedWithoutCover),
            }),
            "Metadata applied, but cover art failed to load. Found 2 results.",
            T::Error,
        ),
        (
            Some(S::SearchFailed {
                after: Some(QueueStep::Skipped),
            }),
            "Skipped. Search failed. Check your query and try again.",
            T::Error,
        ),
        (
            Some(S::QueryRequired { after: None }),
            "Enter a title, author, or ASIN to search.",
            T::Error,
        ),
        (
            Some(S::Applied {
                cover_failed: false,
            }),
            "Metadata applied to form.",
            T::Success,
        ),
        (
            Some(S::Applied { cover_failed: true }),
            "Metadata applied to form, but cover art failed to load.",
            T::Error,
        ),
        (
            Some(S::QueueComplete {
                cover_failed: false,
            }),
            "Queue complete.",
            T::Success,
        ),
        (
            Some(S::NextTitleRejected { cover_failed: true }),
            "Cover art failed to load. Could not select the next file. Review pending metadata edits and try again.",
            T::Error,
        ),
    ];
    for (status, expected_text, expected_tone) in cases {
        let formatted = status_message(status.as_ref());
        assert_eq!(formatted.text, expected_text);
        assert_eq!(formatted.tone, expected_tone);
    }
}

#[test]
fn duration_date_queue_and_series_formatting() {
    assert_eq!(format_duration_hours(None), "—");
    assert_eq!(format_duration_hours(Some(0)), "—");
    assert_eq!(format_duration_hours(Some(3600)), "1h");
    assert_eq!(format_duration_hours(Some(5400)), "2h");
    assert_eq!(format_duration_hours(Some(75_600)), "21h");
    assert_eq!(format_publication_date(None), "—");
    assert_eq!(format_publication_date(Some("")), "—");
    assert_eq!(format_publication_date(Some("2024-03-01")), "2024-03-01");
    assert_eq!(queue_context(None), "No files selected.");
    let pos = LookupQueuePosition {
        index: 1,
        total: 3,
        path: PathBuf::from("/books/second.m4b"),
        label: "Second Book".into(),
    };
    assert_eq!(queue_context(Some(&pos)), "File 2 of 3: Second Book");
    assert_eq!(joined_or_dash("Author", &[]), "Author: —");
    assert_eq!(
        joined_or_dash("Author", &["A".into(), "B".into()]),
        "Author: A, B"
    );

    let mut result = sample_result();
    assert_eq!(format_series_summary(&result), "Series: Dune Chronicles #1");
    assert_eq!(source_label(&result), "Audnexus");
    result.subseries = Some("Arrakis".into());
    result.subseries_part = Some("2".into());
    assert_eq!(
        format_series_summary(&result),
        "Series: Dune Chronicles #1 • Sub-series: Arrakis #2"
    );
    result.audible_only = Some(true);
    assert_eq!(source_label(&result), "Audible-only");
    result.source = MetadataSource::Openlibrary;
    assert_eq!(source_label(&result), "OpenLibrary");
    result.series = None;
    result.subseries = None;
    assert_eq!(format_series_summary(&result), "Series: —");
}
