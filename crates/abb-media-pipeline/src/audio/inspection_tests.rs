use super::*;
use crate::audio::get_file_list_info;
use crate::metadata::{ChapterSpec, CueStatus};
use abb_test_fixtures::media::write_complete_frame_aac;

struct Book {
    _folder: tempfile::TempDir,
    path: PathBuf,
    imported: ProbedAudio,
}

fn imported_book() -> Book {
    let folder = tempfile::tempdir().expect("library folder");
    let path = folder
        .path()
        .canonicalize()
        .expect("canonical folder")
        .join("book.m4a");
    write_complete_frame_aac(&path, 440);
    let info = get_file_list_info(&[&path], AacDecoder::Auto).expect("import");
    let imported = crate::test_cases::support::audio::probed(&info.files[0]).clone();
    Book {
        _folder: folder,
        path,
        imported,
    }
}

fn export(book: &Book, aac_decoder: AacDecoder) -> Result<ProbedAudio> {
    let sources = [(book.path.clone(), Some(&book.imported))];
    let files = files_for_export(&sources, aac_decoder)?;
    Ok(crate::test_cases::support::audio::probed(&files[0]).clone())
}

fn replace_file(book: &Book) {
    let mut bytes = fs::read(&book.path).expect("read book");
    bytes.extend_from_slice(&[0, 0, 0, 8, b'f', b'r', b'e', b'e']);
    fs::write(&book.path, bytes).expect("another program rewrites the book");
}

#[test]
fn an_unchanged_file_is_not_read_again() {
    let mut book = imported_book();
    book.imported.duration = 1_234.0;
    let exported = export(&book, AacDecoder::Auto).expect("export");
    assert_eq!(exported.duration, 1_234.0);
}

#[test]
fn a_changed_file_or_a_new_aac_decoder_choice_is_read_again() {
    let mut book = imported_book();
    let real = book.imported.duration;
    book.imported.duration = 1_234.0;
    let faad = export(&book, AacDecoder::Faad).expect("another decoder");
    assert_eq!(faad.duration, real);
    assert_eq!(faad.aac_decoder, AacDecoder::Faad);

    replace_file(&book);
    let exported = export(&book, AacDecoder::Auto).expect("a changed file");
    assert_eq!(exported.duration, real);
    assert_ne!(
        exported.chapter_plan.source_fingerprint,
        book.imported.chapter_plan.source_fingerprint
    );
}

#[test]
fn a_changed_file_keeps_the_cue_choice_made_for_it_while_the_chapters_still_fit() {
    let mut book = imported_book();
    let end_ms = (book.imported.duration * 1000.0).round() as i64;
    let accepted = vec![ChapterSpec {
        title: Some("Accepted".to_string()),
        start_ms: 0,
        end_ms,
    }];
    book.imported.chapter_plan.chapters.clone_from(&accepted);
    book.imported.chapter_plan.from_cue = true;
    book.imported.cue_source = Some(crate::metadata::CueSource::new(
        "book.cue".to_string(),
        CueStatus::Ready,
        String::new(),
    ));
    replace_file(&book);
    let exported = export(&book, AacDecoder::Auto).expect("export");
    assert_eq!(exported.chapter_plan.chapters, accepted);
    assert!(exported.chapter_plan.from_cue);

    book.imported.chapter_plan.chapters[0].end_ms = end_ms * 10;
    assert!(export(&book, AacDecoder::Auto).is_err());
}

#[test]
fn a_book_with_a_cover_gives_its_tags_and_thumbnail_to_the_import() {
    let book = imported_book();
    let mut tags = AudiobookMetadata::new();
    tags.title = Some("Covered".to_string());
    tags.cover_art = Some(abb_test_fixtures::media::minimal_jpg_bytes());
    crate::metadata::mp4::write_metadata(&book.path, &tags).expect("cover the book");

    let mut inspected = Vec::new();
    inspect_files(&[&book.path], AacDecoder::Auto, |file| {
        inspected.push(file);
        ControlFlow::Continue(())
    });
    let [read] = inspected.as_slice() else {
        panic!("one file in, one file out");
    };
    let text = read.tags.as_ref().expect("the import keeps the tags");
    assert_eq!(text.title.as_deref(), Some("Covered"));
    assert!(text.cover_art.is_none(), "the full cover is not kept");
    assert!(matches!(read.thumbnail, Some(CoverThumbnail::Shown(_))));
    assert!(crate::test_cases::support::audio::probed(&read.file).has_cover);
}

#[test]
fn a_file_that_can_no_longer_be_read_says_which_one_and_why() {
    let book = imported_book();
    fs::write(&book.path, b"not audio").expect("another program ruins the book");
    let import_error = match get_file_list_info(&[&book.path], AacDecoder::Auto)
        .expect("listed")
        .files
        .remove(0)
        .status
    {
        AudioStatus::Failed { error } => error,
        AudioStatus::Ready(_) | AudioStatus::RemovedFinished => panic!("unreadable"),
    };
    let error = export(&book, AacDecoder::Auto)
        .expect_err("unreadable")
        .to_string();
    assert!(error.contains("book.m4a"), "{error}");
    assert!(error.contains(&import_error), "{error}");
}

#[test]
fn chapters_past_the_end_of_an_unchanged_file_are_refused() {
    let mut book = imported_book();
    book.imported.chapter_plan.chapters = vec![ChapterSpec {
        title: None,
        start_ms: 0,
        end_ms: (book.imported.duration * 10_000.0) as i64,
    }];
    assert!(export(&book, AacDecoder::Auto).is_err());
}
