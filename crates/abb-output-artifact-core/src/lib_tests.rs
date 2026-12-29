use super::*;
use abb_metadata_core::AudiobookMetadata;

fn sample_naming_metadata() -> NamingMetadata {
    NamingMetadata::from_metadata(&AudiobookMetadata {
        title: Some("Dune".to_string()),
        artist: Some("Frank Herbert".to_string()),
        date: Some("1965".to_string()),
        series: Some("Dune Saga".to_string()),
        series_part: Some("1".to_string()),
        subseries: Some("Discovery".to_string()),
        subseries_part: Some("1".to_string()),
        ..Default::default()
    })
}

#[test]
fn a_name_is_measured_the_way_the_output_disk_counts_it() {
    let cjk = "\u{672c}".repeat(100);
    assert_eq!(
        name_fits(std::ffi::OsStr::new(&cjk)),
        !cfg!(target_os = "linux"),
        "100 CJK characters are 100 UTF-16 units and 300 bytes"
    );
    assert!(name_fits(std::ffi::OsStr::new(&"a".repeat(255))));
    assert!(!name_fits(std::ffi::OsStr::new(&"\u{672c}".repeat(256))));
}

#[test]
fn a_preview_keeps_the_extension_of_the_file_it_previews() {
    for extension in ["m4b", "m4a", "mka"] {
        let title = Path::new("/tmp").join(format!("Vol. 2.{extension}"));
        assert_eq!(
            derive_output_artifact_path(&title, OutputKind::Preview).expect("preview"),
            Path::new("/tmp").join(format!("Vol. 2.preview.{extension}"))
        );
    }
    assert!(derive_output_artifact_path(Path::new("/tmp/Book"), OutputKind::Preview).is_err());
}

#[test]
fn the_requested_extension_ends_every_naming_preset() {
    let naming = |template: Option<&str>| OutputNamingConfig {
        preset: if template.is_some() {
            NamingPreset::CustomTemplate
        } else {
            NamingPreset::AbsDefault
        },
        include_year: false,
        custom_template: template.map(str::to_string),
    };
    let name = |template: Option<&str>, extension: &str| {
        build_output_path_preview(
            Path::new("/out"),
            Some(&sample_naming_metadata()),
            naming(template),
            None,
            extension,
        )
        .expect("path")
        .file_name()
        .and_then(|value| value.to_str().map(str::to_string))
        .expect("file name")
    };
    assert_eq!(name(None, "mka"), "Book 1 - Dune.mka");
    assert_eq!(name(Some("{title}"), "m4a"), "Dune.m4a");
    assert_eq!(name(Some("{title}.m4b"), "m4a"), "Dune.m4a");
    assert_eq!(name(Some("{title}.M4B"), "mka"), "Dune.mka");
    assert_eq!(name(Some("{title}.m4a"), "m4a"), "Dune.m4a.m4a");
    assert_eq!(name(Some("{title}.m4b.m4b"), "m4b"), "Dune.m4b.m4b");
}

#[test]
fn normalize_subseries_folder_keeps_existing_prefix() {
    assert_eq!(
        normalize_subseries_folder("Part 2 - Rogue Castes", Some("2")),
        "Part 2 - Rogue Castes"
    );
}

#[test]
fn abs_default_builds_author_series_book_path() {
    let metadata = AudiobookMetadata {
        title: Some("The Motion Picture".to_string()),
        artist: Some("Gene Roddenberry".to_string()),
        series: Some("Star Trek".to_string()),
        series_part: Some("1".to_string()),
        date: Some("1979-12".to_string()),
        ..Default::default()
    };
    let naming = NamingMetadata::from_metadata(&metadata);
    let path = build_output_path_preview(
        Path::new("/out"),
        Some(&naming),
        OutputNamingConfig {
            include_year: true,
            ..Default::default()
        },
        None,
        "m4b",
    )
    .expect("path");

    assert_eq!(
        path,
        Path::new("/out/Gene Roddenberry/Star Trek/Book 1 - 1979 - The Motion Picture/Book 1 - 1979 - The Motion Picture.m4b")
    );
}

#[test]
fn abs_default_builds_subseries_book_path() {
    let path = build_output_path_preview(
        Path::new("/out"),
        Some(&sample_naming_metadata()),
        OutputNamingConfig::default(),
        None,
        "m4b",
    )
    .expect("path");

    assert_eq!(
        path,
        Path::new(
            "/out/Frank Herbert/Dune Saga/Part 1 - Discovery/Book 1 - Dune/Book 1 - Dune.m4b"
        )
    );
}

#[test]
fn default_naming_never_turns_a_dots_only_tag_into_a_folder_step() {
    let metadata = NamingMetadata::from_metadata(&AudiobookMetadata {
        title: Some(".".to_string()),
        artist: Some("..".to_string()),
        series: Some("..".to_string()),
        ..Default::default()
    });
    let path = build_output_path_preview(
        Path::new("/out"),
        Some(&metadata),
        OutputNamingConfig::default(),
        None,
        "m4b",
    )
    .expect("path");
    assert!(path.starts_with("/out"));
    assert!(
        path.components().all(|part| !matches!(
            part,
            std::path::Component::ParentDir | std::path::Component::CurDir
        )),
        "{path:?}"
    );
}

#[test]
fn custom_template_rejects_path_traversal() {
    let err = build_output_path_preview(
        Path::new("/out"),
        None,
        OutputNamingConfig {
            preset: NamingPreset::CustomTemplate,
            include_year: false,
            custom_template: Some("../escape/{title}".to_string()),
        },
        Some(Path::new("/tmp/source.m4b")),
        "m4b",
    )
    .expect_err("traversal should fail");

    assert!(err.to_string().contains("path traversal"));

    let absolute_err = build_output_path_preview(
        Path::new("/out"),
        Some(&sample_naming_metadata()),
        OutputNamingConfig {
            preset: NamingPreset::CustomTemplate,
            include_year: false,
            custom_template: Some("/{author}/{title}".to_string()),
        },
        None,
        "m4b",
    )
    .expect_err("absolute path should fail");
    assert!(absolute_err.to_string().contains("relative path"));
}

#[test]
fn custom_template_substitutes_whitelisted_tokens() {
    let path = build_output_path_preview(
        Path::new("/out"),
        Some(&sample_naming_metadata()),
        OutputNamingConfig {
            preset: NamingPreset::CustomTemplate,
            include_year: false,
            custom_template: Some("{author}/{series}/{title}-{seriesPart}-{year}".to_string()),
        },
        None,
        "m4b",
    )
    .expect("custom template");

    assert_eq!(
        path,
        Path::new("/out/Frank Herbert/Dune Saga/Dune-1-1965.m4b")
    );
}

#[test]
fn custom_template_skips_empty_series_segment() {
    let metadata = NamingMetadata::from_metadata(&AudiobookMetadata {
        title: Some("Dune".to_string()),
        artist: Some("Frank Herbert".to_string()),
        ..Default::default()
    });
    let path = build_output_path_preview(
        Path::new("/out"),
        Some(&metadata),
        OutputNamingConfig {
            preset: NamingPreset::CustomTemplate,
            include_year: false,
            custom_template: Some("{series}/{title}".to_string()),
        },
        None,
        "m4b",
    )
    .expect("custom template");

    assert_eq!(path, Path::new("/out/Dune.m4b"));
}

fn custom_path(template: &str, metadata: &NamingMetadata) -> Result<PathBuf> {
    build_output_path_preview(
        Path::new("/out"),
        Some(metadata),
        OutputNamingConfig {
            preset: NamingPreset::CustomTemplate,
            include_year: false,
            custom_template: Some(template.to_string()),
        },
        None,
        "m4b",
    )
}

#[test]
fn a_dots_only_template_segment_is_refused_or_becomes_a_plain_name() {
    let metadata = sample_naming_metadata();
    for template in ["./{title}", "../{title}", "{author}/../{title}", ".", ".."] {
        let error = custom_path(template, &metadata).expect_err(template);
        assert!(error.to_string().contains("path traversal"), "{template}");
    }
    for (template, expected) in [
        ("{author}/./{title}", "/out/Frank Herbert/_/Dune.m4b"),
        ("{author}/ . /{title}", "/out/Frank Herbert/_/Dune.m4b"),
        ("{author}/ .. /{title}", "/out/Frank Herbert/_/Dune.m4b"),
        (r"{author}\.\{title}", "/out/Frank Herbert/_/Dune.m4b"),
        (r"{author}\..\{title}", "/out/Frank Herbert/_/Dune.m4b"),
        (r"..\{title}", "/out/_/Dune.m4b"),
        (r"{author}\..", "/out/Frank Herbert/_.m4b"),
    ] {
        assert_eq!(
            custom_path(template, &metadata).expect(template),
            Path::new(expected),
            "{template}"
        );
    }
}

#[test]
fn an_empty_placeholder_drops_only_the_one_separator_right_after_it() {
    let metadata = NamingMetadata::from_metadata(&AudiobookMetadata {
        title: Some("Dune".to_string()),
        ..Default::default()
    });
    let values = collect_naming_values(Some(&metadata), None).expect("values");
    for (template, expected) in [
        ("{series}/{title}", "Dune"),
        (r"{series}\{title}", "Dune"),
        ("{series}//{title}", "/Dune"),
        ("{series}{subseries}/{title}", "Dune"),
        ("{series}{title}/x", "Dune/x"),
        ("{title}{series}/x", "Dunex"),
        ("{series} /{title}", "/Dune"),
        ("{series}-/{title}", "-/Dune"),
        ("é{series}/é}", "éé}"),
    ] {
        assert_eq!(
            render_custom_template(template, &values).expect(template),
            expected,
            "{template}"
        );
    }
}

#[test]
fn a_malformed_template_names_its_first_mistake() {
    let metadata = sample_naming_metadata();
    for (template, expected) in [
        ("{title", "Invalid input: Custom template contains an unclosed token '{...}'"),
        ("{", "Invalid input: Custom template contains an unclosed token '{...}'"),
        ("{}", "Invalid input: Custom template contains an empty token '{}'"),
        ("{ }", "Invalid input: Custom template contains an empty token '{}'"),
        ("{a{title}", "Invalid input: Custom template token 'a{title' is invalid"),
        (
            "{nope}{title",
            "Invalid input: Unknown template token '{nope}'. Allowed tokens: {author},{title},{series},{seriesPart},{subseries},{subseriesPart},{year}",
        ),
        ("  ", "Invalid input: Custom template resolved to an empty output path"),
    ] {
        assert_eq!(
            custom_path(template, &metadata).expect_err(template).to_string(),
            expected,
            "{template}"
        );
    }
}

#[test]
fn a_refused_series_part_says_invalid_input_once() {
    for (series_part, subseries_part) in [("1/2", "1"), ("1", "1/2")] {
        let metadata = NamingMetadata::from_metadata(&AudiobookMetadata {
            title: Some("Dune".to_string()),
            series: Some("Dune Saga".to_string()),
            series_part: Some(series_part.to_string()),
            subseries: Some("Discovery".to_string()),
            subseries_part: Some(subseries_part.to_string()),
            ..Default::default()
        });
        let error = custom_path("{title}", &metadata).expect_err("a slash is refused");
        let refusal = validate_series_part("1/2").expect_err("a slash is refused");
        assert_eq!(error.to_string(), refusal.to_string());
        assert_eq!(error.to_string().matches("Invalid input:").count(), 1);
    }
}

const ALL_KINDS: [OutputCollisionKind; 5] = [
    OutputCollisionKind::ExistingFile,
    OutputCollisionKind::BatchDuplicate,
    OutputCollisionKind::SourceDestinationOverlap,
    OutputCollisionKind::CanonicalPathOverlap,
    OutputCollisionKind::CaseInsensitiveMatch,
];

#[test]
fn every_collision_kind_under_every_policy_resolves_to_its_pinned_action() {
    use CollisionPolicy::{Fail, RenameNew, ReplaceExisting, SkipExisting};
    use PlannedOutputAction::{
        RenameNew as Rename, ReplaceExisting as Replace, ReviewRequired as Review,
        SkipExisting as Skip,
    };
    let policies = [Fail, ReplaceExisting, RenameNew, SkipExisting];
    let table = [
        (
            OutputCollisionKind::ExistingFile,
            false,
            [Review, Replace, Rename, Skip],
        ),
        (
            OutputCollisionKind::ExistingFile,
            true,
            [Review, Rename, Rename, Skip],
        ),
        (
            OutputCollisionKind::BatchDuplicate,
            false,
            [Review, Rename, Rename, Skip],
        ),
        (
            OutputCollisionKind::BatchDuplicate,
            true,
            [Review, Rename, Rename, Skip],
        ),
        (
            OutputCollisionKind::CaseInsensitiveMatch,
            false,
            [Review, Replace, Rename, Skip],
        ),
        (
            OutputCollisionKind::CaseInsensitiveMatch,
            true,
            [Review, Rename, Rename, Skip],
        ),
        (
            OutputCollisionKind::SourceDestinationOverlap,
            false,
            [Review; 4],
        ),
        (
            OutputCollisionKind::SourceDestinationOverlap,
            true,
            [Review; 4],
        ),
        (
            OutputCollisionKind::CanonicalPathOverlap,
            false,
            [Review; 4],
        ),
        (OutputCollisionKind::CanonicalPathOverlap, true, [Review; 4]),
    ];
    assert_eq!(table.len(), ALL_KINDS.len() * 2);
    for (kind, claimed, expected) in table {
        for (policy, action) in policies.into_iter().zip(expected) {
            assert_eq!(
                resolve_action(Some(kind), claimed, policy),
                action,
                "{kind:?} claimed={claimed} under {policy:?}"
            );
        }
    }
    for policy in policies {
        assert_eq!(
            resolve_action(None, false, policy),
            PlannedOutputAction::Write
        );
    }
}

#[test]
fn a_rename_that_cannot_be_made_refuses_every_choice_that_would_rename() {
    use ChoiceAvailability::{Available, Refused};
    let too_long = Refused {
        reason: RenameRefusal::TooLong,
    };
    let exhausted = Refused {
        reason: RenameRefusal::Exhausted,
    };
    let cases = [
        (
            OutputCollisionKind::ExistingFile,
            false,
            RenameOption::TooLong,
            Available,
            too_long,
        ),
        (
            OutputCollisionKind::ExistingFile,
            false,
            RenameOption::Exhausted,
            Available,
            exhausted,
        ),
        (
            OutputCollisionKind::ExistingFile,
            true,
            RenameOption::TooLong,
            too_long,
            too_long,
        ),
        (
            OutputCollisionKind::BatchDuplicate,
            false,
            RenameOption::TooLong,
            too_long,
            too_long,
        ),
        (
            OutputCollisionKind::CaseInsensitiveMatch,
            true,
            RenameOption::Exhausted,
            exhausted,
            exhausted,
        ),
        (
            OutputCollisionKind::CaseInsensitiveMatch,
            false,
            RenameOption::TooLong,
            Available,
            too_long,
        ),
        (
            OutputCollisionKind::BatchDuplicate,
            false,
            RenameOption::Free(PathBuf::from("book-1.m4b")),
            Available,
            Available,
        ),
    ];
    for (kind, claimed, rename, replace, renamed) in cases {
        assert_eq!(
            output_choices(Some(kind), claimed, &rename),
            CollisionChoices {
                replace,
                rename: renamed
            },
            "{kind:?} claimed={claimed} {rename:?}"
        );
    }
}

#[test]
fn merged_choices_keep_the_first_refusal_of_any_title() {
    let too_long = ChoiceAvailability::Refused {
        reason: RenameRefusal::TooLong,
    };
    let exhausted = ChoiceAvailability::Refused {
        reason: RenameRefusal::Exhausted,
    };
    let titles = [
        CollisionChoices::default(),
        CollisionChoices {
            replace: ChoiceAvailability::Available,
            rename: too_long,
        },
        CollisionChoices {
            replace: exhausted,
            rename: exhausted,
        },
    ];
    let merged = titles
        .into_iter()
        .fold(CollisionChoices::default(), CollisionChoices::merge);
    assert_eq!(
        merged,
        CollisionChoices {
            replace: exhausted,
            rename: too_long
        }
    );
}
