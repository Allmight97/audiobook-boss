use std::{ffi::OsString, fs, os::unix::fs::PermissionsExt, path::Path};

use regex::Regex;
use serde_json::json;

use super::{
    corpus::{
        changed_tags, chapter_lines, corpus_dir, decoded_seconds, lost_tags, same_chapters,
        same_length, tag_lines,
    },
    gui_smoke::{
        app_log_clean, button_token, check_permissions, disposable_dirs, main_window,
        missing_landmarks, named, screen_locked, smoke_env, smoke_identifier,
    },
    selected_features, setup_env,
    tools::{all_titles_ready, run_captured, Capture, Probe},
    utc_stamp, Feature,
};

fn lines(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn default_feature_is_synthetic_or_corpus_when_a_corpus_is_set() {
    assert_eq!(
        selected_features(&[], None).expect("default"),
        vec![Feature::Synthetic]
    );
    assert_eq!(
        selected_features(&[], Some(&OsString::new())).expect("empty"),
        vec![Feature::Synthetic]
    );
    assert_eq!(
        selected_features(&[], Some(&OsString::from("/books"))).expect("corpus"),
        vec![Feature::Corpus]
    );
    assert_eq!(
        selected_features(
            &lines(&["gui-smoke", "synthetic"]),
            Some(&OsString::from("/b"))
        )
        .expect("named"),
        vec![Feature::GuiSmoke, Feature::Synthetic]
    );
}

#[test]
fn corpus_refuses_to_run_without_a_corpus_folder() {
    let unset = corpus_dir(None).expect_err("unset").to_string();
    assert!(unset.contains("set ABB_CORPUS_DIR"));
    assert!(corpus_dir(Some(OsString::new())).is_err());
    let missing = corpus_dir(Some("/nonexistent/abb-corpus".into()))
        .expect_err("missing")
        .to_string();
    assert!(missing.contains("not a folder"));
}

#[test]
fn evidence_folders_are_named_by_utc_time() {
    assert_eq!(utc_stamp(0), "19700101T000000Z");
    assert_eq!(utc_stamp(1_797_163_200), "20261213T120000Z");
    assert_eq!(utc_stamp(951_827_696), "20000229T123456Z");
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
fn ffprobe_json_gives_duration_tags_and_chapters() {
    let found = probe(json!({
        "format": { "duration": "3.016000", "tags": { "TITLE": "Book", "major_brand": "M4A " } },
        "chapters": [
            { "start_time": "0.000000", "tags": { "title": "One" } },
            { "start_time": "1.500000" }
        ]
    }));
    assert!((found.duration().expect("duration") - 3.016).abs() < 1e-9);
    assert_eq!(found.tag("title"), Some("Book"));
    assert_eq!(
        chapter_lines(&found).expect("chapters"),
        vec![(0.0, "One".to_owned()), (1.5, String::new())]
    );
    assert_eq!(
        tag_lines(&found),
        lines(&["major_brand=M4A ", "title=Book"])
    );
    assert!(probe(json!({})).duration().is_err());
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
fn gui_smoke_runs_under_a_disposable_identity_and_log_dir() {
    let evidence = Path::new("/repo/.logs/verify/stamp");
    let env = smoke_env(4242, evidence);
    assert_eq!(
        env,
        vec![
            (
                "RUST_LOG",
                "abb_app=info,abb_engine=info,abb_media_pipeline=info,encoding_run=info".to_owned()
            ),
            (
                "ABB_APP_IDENTIFIER",
                "com.audiobook-boss.dev.smoke-4242".to_owned()
            ),
            (
                "ABB_LOG_DIR",
                "/repo/.logs/verify/stamp/app-logs".to_owned()
            ),
        ]
    );
    assert_eq!(
        disposable_dirs(Path::new("/Users/me"), &smoke_identifier(4242)),
        vec![
            Path::new("/Users/me/Library/Application Support/com.audiobook-boss.dev.smoke-4242"),
            Path::new("/Users/me/Library/Caches/com.audiobook-boss.dev.smoke-4242"),
        ]
    );
}

#[test]
fn cua_permissions_need_the_daemon_and_accessibility() {
    let ok = json!({ "daemon_running": true, "accessibility": true, "screen_recording": false });
    assert!(check_permissions(&ok.to_string()).is_ok());
    let stopped = json!({ "daemon_running": false, "accessibility": true });
    assert!(check_permissions(&stopped.to_string())
        .expect_err("daemon")
        .to_string()
        .contains("daemon is not running"));
    let denied = json!({ "daemon_running": true });
    assert!(check_permissions(&denied.to_string())
        .expect_err("accessibility")
        .to_string()
        .contains("Accessibility"));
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
    assert_eq!(main_window(r#"{"windows": []}"#), None);
    assert_eq!(main_window("not json"), None);
}

#[test]
fn buttons_are_found_by_label_and_role() {
    let state = json!({ "elements": [
        { "title": "Find Metadata", "role": "AXStaticText", "element_token": "s:1" },
        { "label": "Find metadata", "role": "AXButton", "element_token": "s:2" },
        { "description": "Cancel", "role": "AXButton" }
    ]});
    let find = Regex::new("(?i)find metadata").expect("regex");
    assert_eq!(button_token(&state, &find), Some("s:2".to_owned()));
    let close = Regex::new("(?i)close|cancel").expect("regex");
    assert_eq!(button_token(&state, &close), None);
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
fn launch_landmarks_and_app_log_are_checked() {
    assert_eq!(
        missing_landmarks("Import Save All Changes Work Center"),
        vec!["Start Processing"]
    );
    assert!(app_log_clean("2026 INFO abb_app: ready\n"));
    assert!(!app_log_clean("thread 'main' panicked at src/lib.rs"));
    assert!(!app_log_clean("2026 ERROR abb_engine: boom"));
}

#[test]
fn failing_print_env_stops_golden_path() -> crate::Result<()> {
    let dir = tempfile::tempdir()?;
    let setup = dir.path().join("scripts/setup.sh");
    fs::create_dir(dir.path().join("scripts"))?;
    fs::write(&setup, "#!/bin/bash\necho 'setup broke' >&2\nexit 7\n")?;
    fs::set_permissions(&setup, fs::Permissions::from_mode(0o755))?;
    let error = setup_env(dir.path())
        .expect_err("a failed --print-env must fail")
        .to_string();
    assert!(error.contains("setup broke"), "{error}");
    Ok(())
}
