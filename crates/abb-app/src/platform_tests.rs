use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::{
    app_paths_for, collect_launch_paths, debug_log_dir, dev_identifier_for_root, launch_identity,
    launch_run_id, monitor_fit_window_size, open_command, open_log, open_url, paths_from_urls,
    refuses_production_identity, window_title, AppPaths, HeldFiles, OpenAction, PathOs, Rotation,
    StderrAndFile, CURRENT_LOG, MAX_LOG_BYTES, PREVIOUS_LOG, PRODUCTION_IDENTIFIER,
};

#[test]
fn monitor_fit_window_size_fits_each_monitor() {
    let none = None;
    let full = Some((1600.0, 1000.0));
    let rows = [
        (0, 1080, 1.0, none),
        (1920, 0, 1.0, none),
        (1920, 1080, 0.0, none),
        (2560, 1600, 1.0, full),
        (3456, 2234, 2.0, full),
        (1024, 640, 1.0, Some((962.0, 601.0))),
    ];
    for (width, height, scale, expected) in rows {
        assert_eq!(
            monitor_fit_window_size(width, height, scale),
            expected,
            "{width}x{height}@{scale}"
        );
    }
}

#[test]
fn debug_builds_refuse_the_production_identity() {
    let dev_id = "com.audiobook-boss.dev.0123456789ab";
    let rows = [
        (true, PRODUCTION_IDENTIFIER, true),
        (true, dev_id, false),
        (false, PRODUCTION_IDENTIFIER, false),
        (false, dev_id, false),
    ];
    for (debug_build, identifier, refused) in rows {
        assert_eq!(
            refuses_production_identity(debug_build, identifier),
            refused,
            "debug_build={debug_build} identifier={identifier}"
        );
    }
}

#[test]
fn the_dev_identity_matches_the_packaging_script_checkout_hash() {
    assert_eq!(
        dev_identifier_for_root("/tmp/abb-checkout"),
        "com.audiobook-boss.dev.176ad3dd2cbb"
    );
    assert_ne!(
        dev_identifier_for_root("/tmp/abb-checkout"),
        dev_identifier_for_root("/tmp/abb-other-checkout")
    );
}

#[test]
fn launch_identity_isolates_debug_builds_and_honors_the_override() {
    let root = Path::new("/tmp/abb-checkout");
    let debug = launch_identity(true, root, None);
    assert_eq!(debug.identifier, "com.audiobook-boss.dev.176ad3dd2cbb");
    assert_eq!(debug.product_name, "AudioBook Boss Dev 176ad3");

    let release = launch_identity(false, root, None);
    assert_eq!(release.identifier, PRODUCTION_IDENTIFIER);
    assert_eq!(release.product_name, "AudioBook Boss");

    let chosen = launch_identity(true, root, Some("com.audiobook-boss.dev.mine".into()));
    assert_eq!(chosen.identifier, "com.audiobook-boss.dev.mine");
    assert_eq!(launch_identity(true, root, Some(" ".into())), debug);

    let forced = launch_identity(true, root, Some(PRODUCTION_IDENTIFIER.into()));
    assert!(refuses_production_identity(true, &forced.identifier));
}

#[test]
fn window_title_names_non_release_identity_and_revision() {
    let dev_id = "com.audiobook-boss.dev.0123456789ab";
    assert_eq!(
        window_title(PRODUCTION_IDENTIFIER, "AudioBook Boss", "abc"),
        None
    );
    assert_eq!(
        window_title(dev_id, "AudioBook Boss Dev 012345", "0123456789ab-dirty").as_deref(),
        Some(
            "AudioBook Boss Dev 012345 [com.audiobook-boss.dev.0123456789ab · 0123456789ab-dirty]"
        )
    );
}

fn paths(config: &str, cache: &str, log: &str) -> Option<AppPaths> {
    Some(AppPaths {
        config_dir: PathBuf::from(config),
        cache_dir: PathBuf::from(cache),
        log_dir: PathBuf::from(log),
    })
}

#[test]
fn macos_paths_match_the_released_app_folders() {
    let home = Some(PathBuf::from("/Users/me"));
    let xdg = Some(PathBuf::from("/xdg"));
    assert_eq!(
        app_paths_for(
            PathOs::MacOs,
            PRODUCTION_IDENTIFIER,
            home,
            xdg.clone(),
            xdg.clone(),
            xdg
        ),
        paths(
            "/Users/me/Library/Application Support/com.audiobook-boss",
            "/Users/me/Library/Caches/com.audiobook-boss",
            "/Users/me/Library/Logs/com.audiobook-boss",
        )
    );
}

#[test]
fn linux_paths_follow_xdg_with_home_fallbacks() {
    let home = || Some(PathBuf::from("/home/me"));
    assert_eq!(
        app_paths_for(
            PathOs::Linux,
            PRODUCTION_IDENTIFIER,
            home(),
            None,
            None,
            None
        ),
        paths(
            "/home/me/.config/com.audiobook-boss",
            "/home/me/.cache/com.audiobook-boss",
            "/home/me/.local/share/com.audiobook-boss/logs",
        )
    );
    let xdg = |path: &str| Some(PathBuf::from(path));
    assert_eq!(
        app_paths_for(
            PathOs::Linux,
            PRODUCTION_IDENTIFIER,
            home(),
            xdg("/cfg"),
            xdg("/cache"),
            xdg("/data")
        ),
        paths(
            "/cfg/com.audiobook-boss",
            "/cache/com.audiobook-boss",
            "/data/com.audiobook-boss/logs",
        )
    );
    assert_eq!(
        app_paths_for(
            PathOs::Linux,
            PRODUCTION_IDENTIFIER,
            home(),
            xdg("relative"),
            None,
            None
        )
        .map(|paths| paths.config_dir),
        Some(PathBuf::from("/home/me/.config/com.audiobook-boss"))
    );
}

#[test]
fn no_home_folder_means_no_app_folders() {
    for os in [PathOs::MacOs, PathOs::Linux] {
        assert_eq!(
            app_paths_for(os, PRODUCTION_IDENTIFIER, None, None, None, None),
            None
        );
    }
}

fn scratch_dir() -> tempfile::TempDir {
    tempfile::TempDir::new().expect("temp dir")
}

fn read(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).expect("test io")
}

#[test]
fn a_second_copy_adds_to_the_log_the_first_copy_is_writing() {
    for rotation in [Rotation::EveryPrimaryLaunch, Rotation::OverLimit] {
        let dir = scratch_dir();
        let mut first = open_log(dir.path(), rotation).expect("open first log");
        first.write_all(b"first copy\n").expect("write log");
        let mut second = open_log(dir.path(), rotation).expect("open second log");
        second.write_all(b"second copy\n").expect("write log");
        first.write_all(b"first again\n").expect("write log");
        assert_eq!(
            read(dir.path(), CURRENT_LOG),
            "first copy\nsecond copy\nfirst again\n",
            "{rotation:?}"
        );
        assert!(!dir.path().join(PREVIOUS_LOG).exists(), "{rotation:?}");
    }
}

#[test]
fn every_primary_debug_launch_starts_a_fresh_log() {
    let dir = scratch_dir();
    fs::write(dir.path().join(CURRENT_LOG), "older run\n").expect("test io");
    let mut first = open_log(dir.path(), Rotation::EveryPrimaryLaunch).expect("open log");
    first.write_all(b"run one\n").expect("write log");
    assert_eq!(read(dir.path(), PREVIOUS_LOG), "older run\n");
    drop(first);

    let mut second = open_log(dir.path(), Rotation::EveryPrimaryLaunch).expect("open log");
    second.write_all(b"run two\n").expect("write log");
    assert_eq!(read(dir.path(), PREVIOUS_LOG), "run one\n");
    assert_eq!(read(dir.path(), CURRENT_LOG), "run two\n");
}

#[test]
fn a_second_debug_launch_never_moves_the_running_copy_log() {
    let dir = scratch_dir();
    fs::write(dir.path().join(CURRENT_LOG), "older run\n").expect("test io");
    let mut primary = open_log(dir.path(), Rotation::EveryPrimaryLaunch).expect("open log");
    primary.write_all(b"primary\n").expect("write log");
    let mut second = open_log(dir.path(), Rotation::EveryPrimaryLaunch).expect("open log");
    second.write_all(b"second\n").expect("write log");
    primary.write_all(b"primary again\n").expect("write log");
    assert_eq!(read(dir.path(), PREVIOUS_LOG), "older run\n");
    assert_eq!(
        read(dir.path(), CURRENT_LOG),
        "primary\nsecond\nprimary again\n"
    );
}

#[test]
fn a_release_log_moves_aside_only_over_the_limit() {
    let dir = scratch_dir();
    fs::write(dir.path().join(CURRENT_LOG), "small\n").expect("test io");
    drop(open_log(dir.path(), Rotation::OverLimit).expect("open log"));
    assert_eq!(read(dir.path(), CURRENT_LOG), "small\n");
    assert!(!dir.path().join(PREVIOUS_LOG).exists());

    let big = fs::File::create(dir.path().join(CURRENT_LOG)).expect("test io");
    big.set_len(MAX_LOG_BYTES + 1).expect("test io");
    drop(big);
    let mut file = open_log(dir.path(), Rotation::OverLimit).expect("open log");
    file.write_all(b"new launch\n").expect("write log");
    assert_eq!(read(dir.path(), CURRENT_LOG), "new launch\n");
    assert_eq!(
        fs::metadata(dir.path().join(PREVIOUS_LOG))
            .expect("test io")
            .len(),
        MAX_LOG_BYTES + 1
    );
}

#[test]
fn debug_logs_live_in_the_checkout_unless_overridden() {
    let root = Path::new("/tmp/abb-checkout");
    assert_eq!(
        debug_log_dir(root, None),
        PathBuf::from("/tmp/abb-checkout/.logs/app")
    );
    assert_eq!(
        debug_log_dir(root, Some(PathBuf::new())),
        PathBuf::from("/tmp/abb-checkout/.logs/app")
    );
    assert_eq!(
        debug_log_dir(root, Some(PathBuf::from("/tmp/smoke-logs"))),
        PathBuf::from("/tmp/smoke-logs")
    );
}

#[test]
fn the_launch_run_id_names_the_start_time_and_process() {
    assert_eq!(launch_run_id(1_765_000_000, 4242), "1765000000-4242");
}

#[test]
fn a_log_folder_that_cannot_be_made_is_an_error() {
    let dir = scratch_dir();
    let blocker = dir.path().join("file");
    fs::write(&blocker, "x").expect("test io");
    assert!(open_log(&blocker.join("logs"), Rotation::CURRENT).is_err());
}

#[test]
fn the_tee_writer_puts_every_byte_in_the_file() {
    let dir = scratch_dir();
    let mut writer = StderrAndFile::new(open_log(dir.path(), Rotation::CURRENT).expect("open log"));
    writer.write_all(b"one line\n").expect("test io");
    writer.flush().expect("test io");
    assert_eq!(
        fs::read_to_string(dir.path().join(CURRENT_LOG)).expect("test io"),
        "one line\n"
    );
}

#[test]
fn launch_args_extract_plain_paths_and_file_urls_while_skipping_flags() {
    let dir = scratch_dir();
    let plain = dir.path().join("chapter1.m4b");
    let cover = dir.path().join("cover.png");
    let url = url::Url::from_file_path(&cover).expect("a file URL");
    let dash_named = dir.path().join("-odd.m4b");
    let paths = collect_launch_paths([
        OsString::from("--flag"),
        plain.clone().into_os_string(),
        OsString::from(url.as_str()),
        OsString::from("https://example.com/book.m4b"),
        OsString::from("--"),
        dash_named.clone().into_os_string(),
    ]);
    assert_eq!(
        paths,
        vec![
            plain,
            cover,
            PathBuf::from("https://example.com/book.m4b"),
            dash_named
        ]
    );
}

#[test]
fn opened_urls_keep_only_file_urls_and_wait_until_taken() {
    let dir = scratch_dir();
    let book = dir.path().join("book one.m4b");
    let urls = vec![
        url::Url::from_file_path(&book)
            .expect("a file URL")
            .to_string(),
        "https://example.com/book.m4b".to_string(),
        "not a url".to_string(),
    ];
    let held = HeldFiles::default();
    held.hold(paths_from_urls(urls));
    held.hold(Vec::new());
    assert_eq!(held.take(), vec![book]);
    assert!(held.take().is_empty());
}

fn command_line(action: OpenAction) -> (String, Vec<String>) {
    let command = open_command(std::ffi::OsStr::new("/books/a b/book.m4b"), action);
    let program = command.get_program().to_string_lossy().into_owned();
    let args = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    (program, args)
}

#[cfg(target_os = "macos")]
#[test]
fn open_and_reveal_use_the_finder() {
    assert_eq!(
        command_line(OpenAction::Open),
        ("open".to_string(), vec!["/books/a b/book.m4b".to_string()])
    );
    assert_eq!(
        command_line(OpenAction::Reveal),
        (
            "open".to_string(),
            vec!["-R".to_string(), "/books/a b/book.m4b".to_string()]
        )
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn open_and_reveal_use_the_desktop_opener() {
    assert_eq!(
        command_line(OpenAction::Open),
        (
            "xdg-open".to_string(),
            vec!["/books/a b/book.m4b".to_string()]
        )
    );
    assert_eq!(
        command_line(OpenAction::Reveal),
        ("xdg-open".to_string(), vec!["/books/a b".to_string()])
    );
}

#[test]
fn only_web_links_open_as_urls() {
    for url in ["file:///etc/passwd", "not a url", "javascript:alert(1)"] {
        assert!(open_url(url).is_err(), "{url} opened");
    }
}
