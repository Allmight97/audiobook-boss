use super::*;
use std::sync::Mutex;

fn config(root: &Path) -> EngineConfig {
    EngineConfig {
        cache_dir: root.join("cache"),
        config_dir: root.join("config"),
        app_identifier: "com.audiobook-boss.test".to_string(),
        events: Arc::new(crate::DiscardEvents),
    }
}

#[tokio::test]
async fn a_reset_is_refused_while_the_indexer_holds_its_connection_and_applies_after() {
    let root = tempfile::TempDir::new().expect("engine root");
    let engine = Engine::start(config(root.path())).expect("start headless engine");
    let revision = engine.settings_snapshot().await.revision;

    let held = engine
        .inner
        .remote_source
        .reset_lease()
        .expect("an idle Indexer");
    let refused = engine.settings_dispatch(SettingsIntent::Reset).await;
    drop(held);

    assert!(matches!(
        &refused.outcome,
        SettingsOutcome::Rejected { error } if error.message.contains("before resetting settings")
    ));
    assert_eq!(refused.snapshot.revision, revision);

    let applied = engine.settings_dispatch(SettingsIntent::Reset).await;
    assert_eq!(applied.outcome, SettingsOutcome::Applied);
    assert!(
        engine.inner.remote_source.reset_lease().is_ok(),
        "the Reset released its hold"
    );
}

#[derive(Default)]
struct QuitHints(Mutex<Vec<u32>>);

impl EventSink for QuitHints {
    fn emit(&self, event: crate::EngineEvent) {
        if let crate::EngineEvent::QuitPressAgain { window_ms } = event {
            self.0.lock().expect("hints").push(window_ms);
        }
    }
}

#[tokio::test]
async fn the_quit_shortcut_quits_on_the_second_press_and_tells_the_host_after_the_first() {
    let root = tempfile::TempDir::new().expect("engine root");
    let hints = Arc::new(QuitHints::default());
    let engine = Engine::start(EngineConfig {
        events: hints.clone(),
        ..config(root.path())
    })
    .expect("start headless engine");

    assert_eq!(engine.quit_pressed(), QuitPress::PressAgain);
    assert_eq!(engine.quit_pressed(), QuitPress::Proceed);

    assert_eq!(
        *hints.0.lock().expect("hints"),
        vec![crate::quit_press::QUIT_PRESS_WINDOW.as_millis() as u32]
    );
}

#[tokio::test]
async fn the_quit_shortcut_quits_on_one_press_once_the_user_chooses_that() {
    let root = tempfile::TempDir::new().expect("engine root");
    let engine = Engine::start(config(root.path())).expect("start headless engine");

    engine
        .settings_dispatch(SettingsIntent::SetPressQuitTwice { enabled: false })
        .await;

    assert_eq!(engine.quit_pressed(), QuitPress::Proceed);
}

#[tokio::test]
async fn opening_an_unsupported_file_says_no_supported_files() {
    let root = tempfile::TempDir::new().expect("engine root");
    let engine = Engine::start(config(root.path())).expect("start headless engine");
    let unsupported = root.path().join("cover.jpg");
    std::fs::write(&unsupported, b"image").expect("unsupported file");

    engine
        .open_audio_files(vec![unsupported])
        .await
        .expect("opened files admitted");

    let notice = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let titles = engine.session_snapshot().titles.expect("titles part");
            if let Some(notice) = titles.notice {
                break notice;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the open leaves a notice");
    assert!(matches!(
        notice,
        crate::session::InputNotice::NoSupportedFiles { .. }
    ));
}

#[tokio::test]
async fn starting_the_engine_keeps_ffmpeg_from_logging_at_info() {
    abb_ffmpeg::set_log_level(abb_ffmpeg::LogLevel::Info);
    let root = tempfile::TempDir::new().expect("engine root");

    let _engine = Engine::start(config(root.path())).expect("start headless engine");

    assert_eq!(abb_ffmpeg::log_level(), Some(abb_ffmpeg::LogLevel::Warning));
}

#[tokio::test]
async fn engine_refuses_to_start_when_cache_lock_cannot_be_taken() {
    let root = tempfile::TempDir::new().expect("engine root");
    let blocked_cache = root.path().join("cache");
    std::fs::write(&blocked_cache, b"not a directory").expect("block cache dir with file");

    let error = match Engine::start(EngineConfig {
        cache_dir: blocked_cache.clone(),
        ..config(root.path())
    }) {
        Ok(_) => panic!("engine must refuse when cache lock cannot be taken"),
        Err(error) => error,
    };

    assert!(
        error.to_string().contains("Cannot lock the working folder"),
        "{error}"
    );
    assert_eq!(
        std::fs::read(&blocked_cache).expect("blocked path untouched"),
        b"not a directory"
    );
}

#[derive(Default)]
struct SettingsWarnings(Mutex<Vec<Option<String>>>);

impl EventSink for SettingsWarnings {
    fn emit(&self, event: crate::EngineEvent) {
        if let crate::EngineEvent::Settings(snapshot) = event {
            self.0
                .lock()
                .expect("warnings")
                .push(snapshot.keep_awake_warning.clone());
        }
    }
}

#[tokio::test]
async fn a_failing_keep_awake_hold_reaches_the_settings_snapshot_and_clears_on_release() {
    let root = tempfile::TempDir::new().expect("engine root");
    let warnings = Arc::new(SettingsWarnings::default());
    let power = PowerManager::with_acquirer(|| Err("D-Bus unavailable".to_string()));
    let engine = Engine::start_with_power(
        EngineConfig {
            events: warnings.clone(),
            ..config(root.path())
        },
        power.clone(),
    )
    .expect("start headless engine");

    let hold = power.begin();
    let seen = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            if let Some(warning) = engine.settings_snapshot().await.keep_awake_warning {
                break warning;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("keep-awake warning surfaced");
    assert!(seen.contains("D-Bus unavailable"), "{seen}");

    drop(hold);
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            if warnings.0.lock().expect("warnings").last() == Some(&None) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("keep-awake warning cleared");
    assert_eq!(engine.settings_snapshot().await.keep_awake_warning, None);
}

#[tokio::test]
async fn settings_begin_preserves_call_order_and_wait_until_settled_completes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let engine = Engine::start(EngineConfig {
        cache_dir: dir.path().join("cache"),
        config_dir: dir.path().join("config"),
        app_identifier: "com.audiobook-boss.test.settings-begin".to_string(),
        events: Arc::new(crate::DiscardEvents),
    })
    .expect("engine starts");

    let first = engine
        .settings_begin(crate::app_settings::SettingsIntent::SetPressQuitTwice { enabled: true });
    let second = engine
        .settings_begin(crate::app_settings::SettingsIntent::SetPressQuitTwice { enabled: false });

    let second_reply = second.finish().await;
    let first_reply = first.finish().await;
    assert_eq!(first_reply.outcome, SettingsOutcome::Applied);
    assert_eq!(second_reply.outcome, SettingsOutcome::Applied);
    assert!(first_reply.snapshot.settings.press_quit_twice);
    assert!(!second_reply.snapshot.settings.press_quit_twice);

    engine.wait_until_settled().await;
    assert!(!engine.settings_snapshot().await.settings.press_quit_twice);
}

#[cfg(unix)]
#[tokio::test]
async fn opening_an_invalid_path_rejects_it_before_it_can_alias_another_file() {
    use std::os::unix::ffi::OsStrExt;
    let root = tempfile::TempDir::new().expect("engine root");
    let engine = Engine::start(config(root.path())).expect("start headless engine");
    let invalid = root
        .path()
        .join(std::ffi::OsStr::from_bytes(b"book-\xff.wav"));
    assert!(engine.open_audio_files(vec![invalid]).await.is_err());
}
