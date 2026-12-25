use crate::test_cases::support::work_status::kind;
use crate::work_runtime::FinishedStatus;
use abb_test_fixtures::wav::write_wav;
use std::fs;
use std::path::{Path, PathBuf};

use crate::session::{InputNotice, MetadataField, SessionIntent, SubmissionStatus};
use crate::work_runtime::OperationId;
use crate::ShutdownOutcome;
use abb_media_pipeline::output_artifact::CollisionPolicy;

use super::integration_session_desk::{collision_review, submission, Desk};
use super::media_fixtures::{chapters_of, duration_ms};
use super::support::session::{companions_of, has_companions};
use abb_test_fixtures::fs_listing::files_under;
use abb_test_fixtures::media::{mux_chapters, write_sine_mp3};

fn imported(desk: &Desk) -> Vec<abb_media_pipeline::audio::AudioFile> {
    desk.engine
        .session_snapshot()
        .titles
        .expect("titles part")
        .titles
        .into_iter()
        .map(|title| title.anchor)
        .collect()
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .expect("a file name")
        .to_string_lossy()
        .into_owned()
}

async fn export_renaming_any_collision(desk: &Desk) -> OperationId {
    desk.prepare_export().await;
    desk.send(SessionIntent::Submit).await;
    if submission(desk) == Some(SubmissionStatus::ReviewRequired) {
        let review_id = collision_review(desk).review_id;
        desk.send(SessionIntent::ChooseCollisionPolicy {
            review_id,
            policy: CollisionPolicy::RenameNew,
        })
        .await;
    }
    desk.finish_submitted_export().await
}

fn output_seconds(outputs: &[PathBuf]) -> Vec<u32> {
    let mut seconds: Vec<_> = outputs
        .iter()
        .map(|path| {
            abb_media_pipeline::audio::get_file_list_info(
                &[path],
                abb_media_pipeline::audio::AacDecoder::Auto,
            )
            .expect("read an output")
            .files[0]
                .probed()
                .expect("a ready output")
                .duration
                .round() as u32
        })
        .collect();
    seconds.sort();
    seconds
}

#[cfg(unix)]
#[tokio::test]
async fn a_nested_folder_imports_in_natural_order_and_says_what_it_skipped() {
    let desk = Desk::new();
    let books = desk.root.path().join("books");
    write_wav(&books.join("Part 10/b.wav"), 1, None, None);
    write_wav(&books.join("Part 2/a.wav"), 1, None, None);
    fs::write(books.join("Part 2/notes.txt"), b"not audio").expect("notes");
    let link = desk.root.path().join("link.wav");
    std::os::unix::fs::symlink(books.join("Part 2/a.wav"), &link).expect("symlink");

    desk.send(SessionIntent::Import {
        paths: vec![
            books.to_string_lossy().into_owned(),
            link.to_string_lossy().into_owned(),
        ],
    })
    .await;

    let titles = desk.engine.session_snapshot().titles.expect("titles part");
    let order: Vec<_> = titles
        .titles
        .iter()
        .map(|title| &title.anchor)
        .map(|file| {
            let folder = file.path.parent().expect("folder");
            format!("{}/{}", name_of(folder), name_of(&file.path))
        })
        .collect();
    assert_eq!(order, ["Part 2/a.wav", "Part 10/b.wav"]);
    assert!(titles.titles.iter().all(|title| title.anchor.is_ready()));
    let Some(InputNotice::SkippedPaths { skipped }) = titles.notice else {
        panic!("the import says what it skipped: {:?}", titles.notice);
    };
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert!(skipped[0].path.ends_with("link.wav"), "{skipped:?}");
    assert!(skipped[0].reason.contains("Symlinks"), "{skipped:?}");
}

#[tokio::test]
async fn a_name_in_either_unicode_form_survives_import_export_and_reimport() {
    let nfc = "Caf\u{e9}";
    let nfd = "Cafe\u{301}";
    assert_ne!(nfc.as_bytes(), nfd.as_bytes());
    let desk = Desk::new();
    let books = desk.root.path().join("books");
    let sources = [
        (books.join(format!("one/{nfc}.wav")), nfc, "Author One"),
        (books.join(format!("two/{nfd}.wav")), nfd, "Author Two"),
    ];
    for (path, title, author) in &sources {
        write_wav(path, 1, Some(title), Some(author));
    }
    desk.send(SessionIntent::Import {
        paths: vec![books.to_string_lossy().into_owned()],
    })
    .await;

    let files = imported(&desk);
    assert!(
        files.iter().all(|file| file.artist.is_some()),
        "the tags were read"
    );
    let mut read_titles: Vec<_> = files.into_iter().map(|file| file.label).collect();
    read_titles.sort();
    assert_eq!(
        read_titles,
        [nfd, nfc],
        "each form is kept as its own bytes"
    );

    let operation = desk.export_and_finish().await;
    assert_eq!(
        desk.export_status(&operation),
        Some(FinishedStatus::Completed)
    );
    let outputs = files_under(&desk.root.path().join("exports"));
    assert_eq!(outputs.len(), 2, "{outputs:?}");
    let mut output_titles: Vec<_> = outputs
        .iter()
        .map(|path| {
            abb_media_pipeline::metadata::read_metadata(path)
                .expect("read output tags")
                .title
                .expect("output title")
        })
        .collect();
    output_titles.sort();
    assert_eq!(output_titles, [nfd, nfc], "tag bytes are unchanged");

    let again = Desk::new();
    again
        .send(SessionIntent::Import {
            paths: outputs
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
        })
        .await;
    assert_eq!(imported(&again).len(), 2);
    assert!(imported(&again).iter().all(|file| file.is_ready()));
}

#[tokio::test]
async fn odd_names_and_a_wrong_extension_still_import_and_export() {
    let desk = Desk::new();
    let books = desk.root.path().join("books");
    let names = [
        ("UPPER.WAV", "Upper"),
        ("a.final.v2.wav", "Dotted"),
        ("'#%&.wav", "Punctuated"),
        ("really-a-wav.mp3", "Wrong extension"),
    ];
    for (name, title) in names {
        write_wav(&books.join(name), 1, Some(title), Some("Odd Author"));
    }
    desk.send(SessionIntent::Import {
        paths: vec![books.to_string_lossy().into_owned()],
    })
    .await;

    let files = imported(&desk);
    assert_eq!(files.len(), 4, "{files:?}");
    assert!(files.iter().all(|file| file.is_ready()), "{files:?}");

    let operation = desk.export_and_finish().await;
    assert_eq!(
        desk.export_status(&operation),
        Some(FinishedStatus::Completed)
    );
    let exports = desk.root.path().join("exports");
    let outputs = files_under(&exports);
    assert_eq!(outputs.len(), 4, "{outputs:?}");
    let mut published: Vec<_> = outputs
        .iter()
        .map(|path| {
            assert!(path.starts_with(&exports), "{path:?}");
            abb_media_pipeline::metadata::read_metadata(path)
                .expect("read output tags")
                .title
                .expect("output title")
        })
        .collect();
    published.sort();
    assert_eq!(
        published,
        ["Dotted", "Punctuated", "Upper", "Wrong extension"]
    );
    let mut left_in_place: Vec<_> = files_under(&books)
        .iter()
        .map(|path| name_of(path))
        .collect();
    left_in_place.sort();
    let mut expected: Vec<_> = names.iter().map(|(name, _)| name.to_string()).collect();
    expected.sort();
    assert_eq!(left_in_place, expected, "the source folder gains nothing");
}

#[tokio::test]
async fn a_hundred_file_group_exports_in_order_with_a_chapter_each() {
    let desk = Desk::new();
    let parts = desk.root.path().join("parts");
    for number in 1..=100 {
        write_wav(&parts.join(format!("Part {number}.wav")), 1, None, None);
    }
    desk.send(SessionIntent::Import {
        paths: vec![parts.to_string_lossy().into_owned()],
    })
    .await;
    desk.send(SessionIntent::SelectAll).await;
    desk.send(SessionIntent::GroupSelected).await;
    desk.send(SessionIntent::SetField {
        binding: desk.metadata().binding,
        field: MetadataField::Title,
        value: "Hundred Parts".to_string(),
    })
    .await;

    let export = desk.export_and_finish().await;
    let output = desk.output_of(&export);

    let chapters = chapters_of(&output);
    assert_eq!(chapters.len(), 100);
    let titles: Vec<_> = chapters
        .iter()
        .map(|chapter| chapter.0.clone().unwrap_or_default())
        .collect();
    let expected: Vec<_> = (1..=100).map(|number| format!("Part {number}")).collect();
    assert_eq!(titles, expected);
    let starts: Vec<_> = chapters.iter().map(|chapter| chapter.1).collect();
    assert!(
        starts.windows(2).all(|pair| pair[0] < pair[1]),
        "{starts:?}"
    );
    let last_end = chapters[99].2;
    assert!(
        (last_end - 100_000).abs() < 100,
        "the chapters span 100 s: {last_end}"
    );
}

#[tokio::test]
async fn two_titles_differing_only_by_case_never_overwrite_each_other() {
    let desk = Desk::new();
    let books = desk.root.path().join("books");
    write_wav(&books.join("one.wav"), 1, Some("Dune"), Some("Same Author"));
    write_wav(&books.join("two.wav"), 2, Some("dune"), Some("Same Author"));
    desk.send(SessionIntent::Import {
        paths: vec![books.to_string_lossy().into_owned()],
    })
    .await;

    let operation = export_renaming_any_collision(&desk).await;

    assert_eq!(
        desk.export_status(&operation),
        Some(FinishedStatus::Completed)
    );
    let outputs = files_under(&desk.root.path().join("exports"));
    assert_eq!(output_seconds(&outputs), [1, 2], "{outputs:?}");
}

#[tokio::test]
async fn replacing_one_file_with_two_titles_whose_names_it_matches_keeps_both() {
    for (existing, first, second) in [
        ("Caf\u{e9}", "Caf\u{e9}", "Cafe\u{301}"),
        ("Cafe\u{301}", "Caf\u{e9}", "Cafe\u{301}"),
        ("Stra\u{df}e", "Stra\u{df}e", "STRASSE"),
    ] {
        let desk = Desk::new();
        let books = desk.root.path().join("books");
        write_wav(&books.join("one.wav"), 1, Some(first), Some("Same Author"));
        write_wav(&books.join("two.wav"), 2, Some(second), Some("Same Author"));
        let exports = desk.root.path().join("exports");
        let old = exports.join(format!("Same Author/{existing}/{existing}.m4b"));
        desk.audiobook(&old, 5.0).await;
        let first_names_the_old_file = exports
            .join(format!("Same Author/{first}/{first}.m4b"))
            .exists();
        desk.send(SessionIntent::Import {
            paths: vec![books.to_string_lossy().into_owned()],
        })
        .await;
        desk.prepare_export().await;
        desk.send(SessionIntent::Submit).await;
        while submission(&desk) == Some(SubmissionStatus::ReviewRequired) {
            desk.send(SessionIntent::ChooseCollisionPolicy {
                review_id: collision_review(&desk).review_id,
                policy: CollisionPolicy::ReplaceExisting,
            })
            .await;
        }

        let operation = desk.finish_submitted_export().await;

        assert_eq!(
            desk.export_status(&operation),
            Some(FinishedStatus::Completed)
        );
        let outputs = files_under(&exports);
        let expected: &[_] = if first_names_the_old_file {
            &[1, 2]
        } else {
            &[1, 2, 5]
        };
        assert_eq!(output_seconds(&outputs), expected, "{outputs:?}");
    }
}

#[tokio::test]
async fn two_titles_differing_only_by_unicode_form_never_overwrite_each_other() {
    let nfc = "Caf\u{e9}";
    let nfd = "Cafe\u{301}";
    let desk = Desk::new();
    let books = desk.root.path().join("books");
    write_wav(&books.join("one.wav"), 1, Some(nfc), Some("Same Author"));
    write_wav(&books.join("two.wav"), 2, Some(nfd), Some("Same Author"));
    desk.send(SessionIntent::Import {
        paths: vec![books.to_string_lossy().into_owned()],
    })
    .await;

    let operation = export_renaming_any_collision(&desk).await;

    let children = desk
        .engine
        .list_work_operations()
        .operations
        .into_iter()
        .find(|snapshot| snapshot.operation_id == operation)
        .expect("listed")
        .children;
    let written = children
        .iter()
        .filter(|child| kind(child) == "completed")
        .count();
    let refused: Vec<_> = children
        .iter()
        .filter(|child| kind(child) == "failed")
        .collect();
    assert_eq!(written + refused.len(), 2, "{children:?}");
    for child in &refused {
        assert!(
            child.progress.message.contains("collision"),
            "a refused title says why: {:?}",
            child.progress.message
        );
    }
    let outputs = files_under(&desk.root.path().join("exports"));
    assert_eq!(outputs.len(), written, "{outputs:?}");
    let seconds = output_seconds(&outputs);
    assert!(
        seconds.windows(2).all(|pair| pair[0] != pair[1]),
        "no output holds another title's audio: {seconds:?}"
    );
}

#[tokio::test]
async fn import_marks_a_file_with_unrepairable_chapters_and_keeps_the_rest() {
    let desk = Desk::new();
    let tmp = desk.root.path();
    let audio = tmp.join("plain.mp3");
    write_sine_mp3(&audio, 0.9, 440.0);
    let end = duration_ms(&audio);
    let good = tmp.join("good.mp3");
    let bad = tmp.join("bad.mp3");
    mux_chapters(&audio, &[("One", 0, 400), ("Two", 400, end + 30)], &good);
    mux_chapters(
        &audio,
        &[("One", 0, 400), ("Epilogue", end + 500, end + 900)],
        &bad,
    );
    desk.send(SessionIntent::Import {
        paths: [&good, &bad]
            .map(|path| path.to_string_lossy().into_owned())
            .to_vec(),
    })
    .await;
    let files = desk
        .engine
        .session_snapshot()
        .titles
        .expect("titles")
        .titles
        .into_iter()
        .map(|title| title.anchor)
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 2, "{files:?}");
    let good = files
        .iter()
        .find(|file| file.path.ends_with("good.mp3"))
        .expect("good file listed");
    assert!(good.is_ready(), "{:?}", good.error());
    let bad = files
        .iter()
        .find(|file| file.path.ends_with("bad.mp3"))
        .expect("bad file listed");
    assert!(!bad.is_ready());
    let reason = bad.error().expect("refusal reason");
    assert!(
        reason.contains("Chapter 2") && reason.contains("Epilogue") && !reason.contains("CUE"),
        "{reason}"
    );
    assert_eq!(desk.engine.shutdown().await, ShutdownOutcome::Settled);
}

#[tokio::test]
async fn folder_import_passes_companion_pdf_through_to_destination_and_keeps_source_intact() {
    let desk = Desk::new();
    let source_dir = desk.root.path().join("I Am a Strange Loop");
    let source_audio = desk
        .audiobook(&source_dir.join("IAmaStrangeLoop_ep6.m4a"), 1.0)
        .await;
    let pdf_bytes = b"%PDF-1.7\ncompanion booklet bytes";
    let source_pdf = source_dir.join("BK_HACH_004771.pdf");
    fs::write(&source_pdf, pdf_bytes).expect("write companion pdf");

    desk.import(&source_dir).await;

    let titles = desk.engine.session_snapshot().titles.expect("titles");
    assert_eq!(titles.titles.len(), 1);
    let input_id = titles.titles[0].anchor.input_id.clone();
    assert_eq!(companions_of(&titles, &input_id), ["BK_HACH_004771.pdf"]);

    desk.send(SessionIntent::SetTitleAudio {
        title_ids: vec![input_id],
        edit: crate::session::AudioEdit::Intent(abb_media_pipeline::audio::AudioIntent::Preserve),
    })
    .await;

    let export = desk.export_and_finish().await;
    let output_audio = desk.output_of(&export);
    let expected_pdf = abb_output_artifact_core::supplemental_pdf_path(&output_audio);
    assert_eq!(
        fs::read(&expected_pdf).expect("companion pdf copied to destination"),
        pdf_bytes
    );

    desk.send(SessionIntent::ClearAll).await;
    assert!(!has_companions(
        &desk.engine.session_snapshot().titles.expect("titles")
    ));
    assert!(source_audio.exists(), "local source audio must remain");
    assert_eq!(
        fs::read(&source_pdf).expect("local source pdf must remain"),
        pdf_bytes
    );
    assert_eq!(desk.engine.shutdown().await, ShutdownOutcome::Settled);
}

#[tokio::test]
async fn grouped_folder_import_publishes_shared_companion_pdf_once() {
    let desk = Desk::new();
    let source_dir = desk.root.path().join("Multi Part Book");
    write_wav(
        &source_dir.join("Part 1.wav"),
        1,
        Some("Grouped Book"),
        Some("Author"),
    );
    write_wav(
        &source_dir.join("Part 2.wav"),
        1,
        Some("Grouped Book"),
        Some("Author"),
    );
    let pdf_bytes = b"%PDF-1.7\nshared booklet";
    fs::write(source_dir.join("Booklet.pdf"), pdf_bytes).expect("write shared pdf");

    desk.import(&source_dir).await;
    desk.send(SessionIntent::SelectAll).await;
    desk.send(SessionIntent::GroupSelected).await;

    let titles = desk.engine.session_snapshot().titles.expect("titles");
    let group_id = titles.titles[0].anchor.input_id.clone();
    assert_eq!(companions_of(&titles, &group_id), ["Booklet.pdf"]);

    let export = desk.export_and_finish().await;
    let output_audio = desk.output_of(&export);
    let output_dir = output_audio.parent().expect("output parent");
    let pdfs: Vec<PathBuf> = files_under(output_dir)
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "pdf"))
        .collect();
    assert_eq!(
        pdfs,
        vec![abb_output_artifact_core::supplemental_pdf_path(
            &output_audio
        )]
    );
    assert_eq!(fs::read(&pdfs[0]).expect("read pdf"), pdf_bytes);
    assert_eq!(desk.engine.shutdown().await, ShutdownOutcome::Settled);
}
