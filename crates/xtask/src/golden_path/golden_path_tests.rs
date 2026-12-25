use std::path::Path;

use serde_json::json;

use super::{
    corpus::{
        changed_tags, chapter_lines, decoded_seconds, lost_tags, same_chapters, same_length,
        tag_lines,
    },
    gui_smoke::{
        app_log_clean, disposable_dirs, main_window, named, screen_locked, smoke_env,
        smoke_identifier,
    },
    tools::{all_titles_ready, run_captured, Capture, Probe},
};

fn lines(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn length_tolerance_catches_truncation_but_not_rounding() {
    assert!(same_length(36_000.0, 35_999.9));
    assert!(!same_length(36_000.0, 35_821.0));
    assert!(same_length(3.0, 3.25));
    assert!(!same_length(3.0, 3.26));
}

#[test]
fn raw_adts_length_comes_from_the_last_decoded_time() {
    let stderr =
        "size=N/A time=00:00:01.00 bitrate=N/A\nsize=N/A time=01:02:03.50 bitrate=N/A speed=900x\n";
    assert_eq!(decoded_seconds(stderr), Some(3_723.5));
    assert_eq!(decoded_seconds("no stats"), None);
    assert_eq!(decoded_seconds("time=N/A bitrate"), None);
}

fn probe(value: serde_json::Value) -> Probe {
    Probe::parse(&value.to_string()).expect("probe")
}

#[test]
fn ffprobe_json_gives_tags_and_chapters() {
    let found = probe(json!({
        "format": { "tags": { "TITLE": "Book", "major_brand": "M4A " } },
        "chapters": [
            { "start_time": "0.000000", "tags": { "title": "One" } },
            { "start_time": "1.500000" }
        ]
    }));
    assert_eq!(found.tag("title"), Some("Book"));
    assert_eq!(
        chapter_lines(&found).expect("chapters"),
        vec![(0.0, "One".to_owned()), (1.5, String::new())]
    );
    assert_eq!(
        tag_lines(&found),
        lines(&["major_brand=M4A ", "title=Book"])
    );
}

#[test]
fn chapters_match_within_a_tenth_of_a_second_with_equal_titles() {
    let a = vec![(0.0, "One".to_owned()), (10.0, "Two".to_owned())];
    assert!(same_chapters(
        &a,
        &[(0.05, "One".into()), (10.1, "Two".into())]
    ));
    assert!(!same_chapters(
        &a,
        &[(0.0, "One".into()), (10.2, "Two".into())]
    ));
    assert!(!same_chapters(
        &a,
        &[(0.0, "One".into()), (10.0, "2".into())]
    ));
    assert!(!same_chapters(&a, &a[..1]));
}

#[test]
fn lost_and_changed_tags_ignore_muxer_stamps() {
    let source = lines(&["artist=A", "encoder=Lavf", "genre=G", "title=T"]);
    let output = lines(&["artist=B", "encoder=other", "title=T"]);
    assert_eq!(lost_tags(&source, &output), lines(&["genre=G"]));
    assert_eq!(
        changed_tags(&source, &output),
        lines(&["artist=A", "genre=G"])
    );
}

#[test]
fn a_reimport_is_ready_only_when_every_listed_title_is_ready() {
    let form = "Form (Single):\n  Title: a  [invalid]\n";
    assert!(all_titles_ready(&format!(
        "Titles: 2\n  /a.m4b\n  /b.m4b\n{form}"
    )));
    assert!(!all_titles_ready(
        "Titles: 2\n  /a.m4b\n  /b.m4b  [invalid]\n"
    ));
    assert!(!all_titles_ready("Titles: 2\n  /a.m4b\n"));
    assert!(!all_titles_ready("Titles: 0\n"));
    assert!(!all_titles_ready(""));
}

#[test]
fn a_failed_command_names_its_arguments_but_no_environment_value() -> crate::Result<()> {
    let log = tempfile::tempfile()?;
    let mut cmd = std::process::Command::new("false");
    cmd.arg("--flag").env("ABB_TEST_SECRET", "hunter2");
    for error in [
        run_captured(&mut cmd, Capture::Log(&log)),
        crate::execute(&mut cmd),
        crate::output(&mut cmd).map(drop),
    ] {
        let error = error.expect_err("false fails").to_string();
        assert!(error.contains(r#""false" "--flag" failed"#), "{error}");
        assert!(!error.contains("hunter2"), "{error}");
    }
    Ok(())
}

#[test]
fn gui_smoke_runs_under_a_disposable_identity() {
    assert!(smoke_env(4242, Path::new("/evidence")).contains(&(
        "ABB_APP_IDENTIFIER",
        "com.audiobook-boss.dev.smoke-4242".to_owned()
    )));
    assert_eq!(
        disposable_dirs(Path::new("/Users/me"), &smoke_identifier(4242)),
        vec![
            Path::new("/Users/me/Library/Application Support/com.audiobook-boss.dev.smoke-4242"),
            Path::new("/Users/me/Library/Caches/com.audiobook-boss.dev.smoke-4242"),
        ]
    );
}

#[test]
fn the_main_window_skips_sharing_indicators_and_small_windows() {
    let windows = json!({ "windows": [
        { "window_id": 1, "kind": "window_sharing_indicator", "bounds": { "width": 800, "height": 600 } },
        { "window_id": 2, "bounds": { "width": 50, "height": 600 } },
        { "window_id": null, "bounds": { "width": 800, "height": 600 } },
        { "window_id": 7, "bounds": { "width": 1200, "height": 800 } }
    ]});
    assert_eq!(main_window(&windows.to_string()), Some(7));
}

#[test]
fn a_control_is_found_by_its_exact_name() {
    let state = json!({ "elements": [
        { "label": "Close audio settings", "element_token": "s:1" },
        { "label": "Close", "element_token": "s:2" }
    ]});
    let close = named(&state, "Close").expect("the close button");
    assert_eq!(close["element_token"], "s:2");
    assert_eq!(named(&state, "Clos"), None);
}

#[test]
fn a_locked_screen_is_told_apart_from_missing_controls() {
    let locked = json!({ "degraded_reason": "screen_locked: no tree", "elements": [] });
    assert!(screen_locked(&locked));
    assert!(!screen_locked(&json!({ "elements": [] })));
}

#[test]
fn a_panic_or_an_error_line_makes_the_app_log_unclean() {
    assert!(app_log_clean("2026 INFO abb_app: ready\n"));
    assert!(!app_log_clean("thread 'main' panicked at src/lib.rs"));
    assert!(!app_log_clean("2026 ERROR abb_engine: boom"));
}
