use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::identity::{launch_identity, refuses_production_identity, PRODUCTION_IDENTIFIER};
use super::log_file::{
    open_log, Rotation, StderrAndFile, CURRENT_LOG, DEFAULT_LOG_FILTER, MAX_LOG_BYTES, PREVIOUS_LOG,
};
use super::open::open_url;
use super::opened_files::{collect_launch_paths, paths_from_urls, HeldFiles};
use super::paths::{app_paths_for, debug_log_dir, AppPaths, PathOs};
use super::window_size::monitor_fit_window_size;

#[test]
fn monitor_fit_window_size_fits_each_monitor() {
    let none = None;
    let full = Some((1600.0, 1000.0));
    let rows = [
        (0.0, 1080.0, none),
        (1920.0, 0.0, none),
        (2560.0, 1600.0, full),
        (1728.0, 1117.0, full),
        (1024.0, 640.0, Some((962.0, 601.0))),
    ];
    for (width, height, expected) in rows {
        assert_eq!(
            monitor_fit_window_size(width, height),
            expected,
            "{width}x{height}"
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

    let mut second =
        StderrAndFile::new(open_log(dir.path(), Rotation::EveryPrimaryLaunch).expect("open log"));
    second.write_all(b"run two\n").expect("write log");
    second.flush().expect("write log");
    assert_eq!(read(dir.path(), PREVIOUS_LOG), "run one\n");
    assert_eq!(read(dir.path(), CURRENT_LOG), "run two\n");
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

#[test]
fn only_web_links_open_as_urls() {
    for url in ["file:///etc/passwd", "not a url", "javascript:alert(1)"] {
        assert!(open_url(url).is_err(), "{url} opened");
    }
}

#[test]
fn the_encoding_log_stays_off_until_someone_asks_for_it() {
    let logs = |filter: &str, target: &str| {
        let logger = env_logger::Builder::new().parse_filters(filter).build();
        let metadata = log::Metadata::builder()
            .level(log::Level::Info)
            .target(target)
            .build();
        log::Log::enabled(&logger, &metadata)
    };
    assert!(logs(DEFAULT_LOG_FILTER, "abb_engine"));
    assert!(!logs(DEFAULT_LOG_FILTER, "encoding_run"));
    assert!(logs("info", "encoding_run"));
}
