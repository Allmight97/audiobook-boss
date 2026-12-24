use super::{plan_metadata_outcome, plan_metadata_outcome_from, plan_metadata_write_for_path};
use crate::metadata::{AudiobookMetadata, CoverArtPassthroughPolicy, MetadataIntentPatch, PatchOp};
use crate::output_artifact::OutputNamingConfig;
use abb_output_artifact_core::build_output_path_preview;
use std::path::Path;

#[test]
fn effective_processing_metadata_no_patch_reads_source_or_errors() {
    let missing_source = Path::new("/path/that/does/not/exist/input.m4b");
    let outcome = plan_metadata_outcome(missing_source, None);
    assert!(
        outcome.is_err(),
        "missing input should fail read, not return empty metadata"
    );
}

#[test]
fn processing_outputs_carry_series_album_sort_unless_intent_states_one() {
    let album_sort = |album_sort| {
        let patch = MetadataIntentPatch {
            title: Some(PatchOp::Set("Sunreach".to_string())),
            series: Some(PatchOp::Set("Skyward".to_string())),
            series_part: Some(PatchOp::Set("2.5".to_string())),
            album_sort,
            ..Default::default()
        };
        plan_metadata_outcome_from(AudiobookMetadata::default(), Some(&patch))
            .expect("metadata resolves")
            .effective_metadata
            .album_sort
    };

    assert_eq!(album_sort(None).as_deref(), Some("Skyward 02.5 - Sunreach"));
    assert_eq!(album_sort(Some(PatchOp::Clear)), None);
    assert_eq!(
        album_sort(Some(PatchOp::Set("Custom".to_string()))).as_deref(),
        Some("Custom")
    );
}

#[test]
fn write_intent_carries_the_processing_album_sort_for_source_tag_routes() {
    let plan = |patch: Option<&MetadataIntentPatch>| {
        plan_metadata_outcome_from(AudiobookMetadata::default(), patch)
            .expect("metadata resolves")
            .write_intent
    };
    let series = MetadataIntentPatch {
        title: Some(PatchOp::Set("Sunreach".to_string())),
        series: Some(PatchOp::Set("Skyward".to_string())),
        series_part: Some(PatchOp::Set("2.5".to_string())),
        ..Default::default()
    };
    assert_eq!(
        plan(Some(&series)).and_then(|intent| intent.album_sort),
        Some(PatchOp::Set("Skyward 02.5 - Sunreach".to_string()))
    );

    let cleared = MetadataIntentPatch {
        album_sort: Some(PatchOp::Clear),
        ..series
    };
    assert_eq!(
        plan(Some(&cleared)).and_then(|intent| intent.album_sort),
        Some(PatchOp::Clear)
    );
    assert_eq!(plan(None), None, "nothing to write without intent or a key");

    let no_series = MetadataIntentPatch {
        title: Some(PatchOp::Set("Standalone".to_string())),
        ..Default::default()
    };
    assert_eq!(
        plan(Some(&no_series)).and_then(|intent| intent.album_sort),
        None,
        "an underivable key leaves the source's album sort untouched"
    );
}

#[test]
fn a_source_with_legacy_series_parts_names_its_output_without_them() {
    let source = AudiobookMetadata {
        title: Some("Legacy Source".to_string()),
        series: Some("Series".to_string()),
        series_part: Some("7/8".to_string()),
        subseries: Some("Subseries".to_string()),
        subseries_part: Some("2/3".to_string()),
        ..Default::default()
    };
    let title_edit = MetadataIntentPatch {
        title: Some(PatchOp::Set("Renamed".to_string())),
        ..Default::default()
    };

    for (patch, title) in [(None, "Legacy Source"), (Some(&title_edit), "Renamed")] {
        let outcome =
            plan_metadata_outcome_from(source.clone(), patch).expect("legacy source resolves");
        let naming = outcome.naming_metadata;

        assert_eq!(outcome.effective_metadata.title.as_deref(), Some(title));
        assert_eq!(naming.title(), Some(title));
        assert_eq!(naming.series(), Some("Series"));
        assert_eq!(naming.series_part(), None);
        assert_eq!(naming.subseries(), Some("Subseries"));
        assert_eq!(naming.subseries_part(), None);
        let output_path = build_output_path_preview(
            Path::new("/tmp"),
            Some(&naming),
            OutputNamingConfig::default(),
            Some(Path::new("/tmp/source.m4b")),
            "m4b",
        )
        .expect("an inherited legacy part does not stop naming");
        assert!(output_path.to_string_lossy().contains(title));
    }
}

#[test]
fn a_series_edit_keeps_an_inherited_invalid_series_part_visible() {
    let metadata = AudiobookMetadata {
        title: Some("Patched Source".to_string()),
        series: Some("Series".to_string()),
        series_part: Some("7/8".to_string()),
        ..Default::default()
    };
    let patch = MetadataIntentPatch {
        series: Some(PatchOp::Set("Renamed Series".to_string())),
        ..Default::default()
    };

    let err = plan_metadata_outcome_from(metadata, Some(&patch))
        .expect_err("series patch should keep inherited invalid part visible");

    assert!(
        err.to_string().contains("Series sequence"),
        "unexpected error: {err}"
    );
}

#[test]
fn outcome_plan_reports_cover_art_clear_policy() {
    let patch = MetadataIntentPatch {
        cover_art: Some(PatchOp::Clear),
        ..Default::default()
    };

    let outcome = plan_metadata_outcome_from(AudiobookMetadata::default(), Some(&patch))
        .expect("metadata outcome resolves");

    assert!(
        matches!(
            outcome.cover_art_passthrough,
            CoverArtPassthroughPolicy::SuppressAfterExplicitClear
        ),
        "explicit cover clear must suppress source cover art passthrough"
    );
}

#[test]
fn non_series_save_plan_skips_reading_source_file() {
    let missing = Path::new("/nonexistent/abb-no-read-required.m4b");
    let non_series = MetadataIntentPatch {
        title: Some(PatchOp::Set("No Pre-Read".to_string())),
        ..Default::default()
    };

    let plan = plan_metadata_write_for_path(missing, &non_series)
        .expect("non-series save plan should not read disk");
    assert!(!plan.series_touched);

    let series_patch = MetadataIntentPatch {
        series: Some(PatchOp::Set("Needs Baseline".to_string())),
        ..Default::default()
    };
    plan_metadata_write_for_path(missing, &series_patch)
        .expect_err("series save plan must read source tags from disk");
}
