use super::*;
use abb_media_pipeline::audio::AudioChapter;
use abb_media_pipeline::metadata::ChapterPlan;
use std::path::PathBuf;

fn source(name: &str, duration: f64, size: f64, chapters: usize) -> AudioFile {
    let mut file = AudioFile::new(PathBuf::from(format!("/books/{name}")));
    file.input_id = name.to_string();
    file.status = abb_media_pipeline::audio::TitleStatus::Ready;
    file.duration = Some(duration);
    file.size = Some(size);
    file.chapters = (0..chapters)
        .map(|index| AudioChapter {
            title: Some(format!("Chapter {index}")),
            start_ms: index as i64,
            end_ms: index as i64 + 1,
        })
        .collect();
    file
}

fn totals(titles: &[Vec<AudioFile>]) -> ListTotals {
    list_totals(titles.iter().map(|sources| sources.iter().collect()))
}

fn singles(files: impl IntoIterator<Item = AudioFile>) -> Vec<Vec<AudioFile>> {
    files.into_iter().map(|file| vec![file]).collect()
}

#[test]
fn a_group_of_chapterless_files_counts_one_chapter_per_file() {
    let totals = totals(&[vec![
        source("a.mp3", 60.0, 10.0, 0),
        source("b.mp3", 90.0, 20.0, 0),
        source("c.mp3", 30.0, 5.0, 0),
    ]]);

    let title = &totals.by_title[0];
    assert_eq!(title.chapter_count, 3);
    assert_eq!(title.duration_seconds, 180.0);
    assert_eq!(title.size_bytes, 35.0);
}

#[test]
fn a_group_with_real_chapters_counts_only_those() {
    let grouped = vec![
        source("a.m4b", 60.0, 10.0, 2),
        source("b.m4b", 90.0, 20.0, 0),
    ];

    assert_eq!(totals(&[grouped]).by_title[0].chapter_count, 2);
}

#[test]
fn a_chapter_plan_replaces_the_embedded_chapters() {
    let mut file = source("a.m4b", 60.0, 10.0, 5);
    file.chapter_plan = Some(ChapterPlan {
        chapters: vec![abb_media_pipeline::metadata::ChapterSpec {
            title: None,
            start_ms: 0,
            end_ms: 1,
        }],
        from_cue: true,
        source_fingerprint: String::new(),
    });

    assert_eq!(totals(&singles([file])).by_title[0].chapter_count, 1);
}

#[test]
fn combined_size_counts_valid_sources_of_every_title() {
    let mut broken = source("broken.mp3", 10.0, 99.0, 0);
    broken.status = abb_media_pipeline::audio::TitleStatus::Failed;
    let mut titles = vec![vec![
        source("a.mp3", 1.0, 10.0, 0),
        source("b.mp3", 1.0, 20.0, 0),
    ]];
    titles.extend(singles([source("solo.mp3", 1.0, 5.0, 0), broken]));

    assert_eq!(totals(&titles).total_size_bytes, 35.0);
}

#[test]
fn the_preview_length_spans_the_titles_in_the_list() {
    let many = (0..30)
        .map(|index| source(&format!("{index}.mp3"), 60.0, 1.0, 0))
        .collect::<Vec<_>>();
    let titles = vec![many, vec![source("single.m4b", 600.0, 1.0, 0)]];

    assert_eq!(
        totals(&titles).preview_length,
        PreviewLength {
            shortest_seconds: 90,
            longest_seconds: 150,
        }
    );
}

#[test]
fn a_source_shorter_than_its_share_shortens_the_preview_length() {
    let titles = vec![
        vec![
            source("a.mp3", 10.0, 1.0, 0),
            source("b.mp3", 600.0, 1.0, 0),
        ],
        vec![source("short.m4b", 12.0, 1.0, 0)],
    ];

    assert_eq!(
        totals(&titles).preview_length,
        PreviewLength {
            shortest_seconds: 12,
            longest_seconds: 55,
        }
    );
}

#[test]
fn an_empty_list_reports_the_standard_preview_length() {
    assert_eq!(
        totals(&[]).preview_length,
        PreviewLength {
            shortest_seconds: 90,
            longest_seconds: 90,
        }
    );
}

#[test]
fn a_title_with_no_valid_source_adds_no_preview_length() {
    let mut broken = source("broken.mp3", 10.0, 1.0, 0);
    broken.status = abb_media_pipeline::audio::TitleStatus::Failed;
    let titles = singles([source("good.m4b", 600.0, 1.0, 0), broken]);

    assert_eq!(
        totals(&titles).preview_length,
        PreviewLength {
            shortest_seconds: 90,
            longest_seconds: 90,
        }
    );
}
