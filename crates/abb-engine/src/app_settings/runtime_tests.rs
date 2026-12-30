use crate::app_settings::SettingsStatus;
use crate::remote_source::ProviderId;
use tempfile::TempDir;

use super::*;
use crate::app_settings::core::Aside;
use crate::app_settings::SettingsUnit;
use crate::test_cases::support::blocked_export::BlockedExport;
use abb_media_pipeline::audio::{AudioIntent, AudiobookFormat};
use std::future::Future;

struct Rig {
    root: TempDir,
    settings: SettingsRuntime,
    jobs: ManagedJobRegistry,
}

fn config_dir(root: &TempDir) -> PathBuf {
    root.path().join("config")
}

fn start_in(root: TempDir) -> Rig {
    std::fs::create_dir_all(config_dir(&root)).expect("config dir");
    let (settings, jobs, _) = SettingsRuntime::start(config_dir(&root), PowerManager::default());
    Rig {
        root,
        settings,
        jobs,
    }
}

fn start() -> Rig {
    start_in(TempDir::new().expect("temp dir"))
}

fn start_with(saved: impl FnOnce(&mut AppSettings)) -> Rig {
    let root = TempDir::new().expect("temp dir");
    let settings = AppSettings::default().changed(saved).expect("valid seed");
    storage::save(&config_dir(&root), &settings).expect("seed settings");
    start_in(root)
}

fn kept_audio_defaults() -> EncoderDefaults {
    EncoderDefaults {
        intent: AudioIntent::Preserve,
        ..EncoderDefaults::default()
    }
}

fn output_in(directory: &str) -> OutputDefaults {
    OutputDefaults {
        output_directory: Some(directory.to_string()),
        ..OutputDefaults::default()
    }
}

impl Rig {
    async fn remember_output(&self, directory: &str) -> SettingsReply {
        self.remember(None, Some(output_in(directory))).await
    }

    async fn remember(
        &self,
        encoder_defaults: Option<EncoderDefaults>,
        output_defaults: Option<OutputDefaults>,
    ) -> SettingsReply {
        self.settings
            .remember_defaults(
                encoder_defaults,
                output_defaults,
                EditStamp::default(),
                &crate::engine_tasks::EngineTasks::default(),
            )
            .finish()
            .await
    }

    async fn send(&self, intent: SettingsIntent) -> SettingsReply {
        self.settings
            .begin(intent, &crate::engine_tasks::EngineTasks::default())
            .finish()
            .await
    }

    fn set_writable(&self, writable: bool) {
        let dir = config_dir(&self.root);
        if writable {
            if dir.is_file() {
                std::fs::remove_file(&dir).expect("remove blocker file");
            }
            if !dir.is_dir() {
                std::fs::create_dir_all(&dir).expect("restore config dir");
            }
        } else {
            if dir.is_dir() {
                std::fs::remove_dir_all(&dir).expect("remove config dir");
            }
            std::fs::write(&dir, b"").expect("block config path with a regular file");
        }
    }

    fn on_disk(&self) -> AppSettings {
        storage::load(&config_dir(&self.root)).settings
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let dir = config_dir(&self.root);
        if dir.is_file() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the directory is usually absent before the test"
            )]
            let _ = std::fs::remove_file(&dir);
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the test fails later if the directory is unusable"
            )]
            let _ = std::fs::create_dir_all(&dir);
        }
    }
}

#[test]
fn a_launch_starts_from_pinned_defaults_only_when_chosen_and_pinned() {
    let pinned = PinnedDefaults {
        max_concurrent_jobs: ConcurrencyPreference::Fixed(2),
        encoder_defaults: kept_audio_defaults(),
        output_defaults: output_in("/pinned"),
    };
    let last_used = AppSettings {
        output_defaults: output_in("/last-used"),
        ..AppSettings::default()
    };
    let with = |behavior, pinned_defaults| AppSettings {
        startup_behavior: behavior,
        pinned_defaults,
        ..last_used.clone()
    };
    let directory =
        |settings: &AppSettings| settings.startup_defaults().output_defaults.output_directory;

    let remember = StartupBehavior::RememberLastState;
    let use_pinned = StartupBehavior::PinnedDefaults;
    assert_eq!(
        directory(&with(remember, None)).as_deref(),
        Some("/last-used")
    );
    assert_eq!(
        directory(&with(use_pinned, Some(pinned.clone()))).as_deref(),
        Some("/pinned")
    );
    assert_eq!(
        directory(&with(use_pinned, None)).as_deref(),
        Some("/last-used")
    );
    assert_eq!(
        directory(&with(remember, Some(pinned))).as_deref(),
        Some("/last-used")
    );
}

#[tokio::test]
async fn a_launch_applies_the_saved_concurrency_without_rewriting_it() {
    let rig = start_with(|settings: &mut AppSettings| {
        settings.max_concurrent_jobs = ConcurrencyPreference::Fixed(1);
        settings.startup_behavior = StartupBehavior::PinnedDefaults;
        settings.pinned_defaults = Some(PinnedDefaults {
            max_concurrent_jobs: ConcurrencyPreference::Fixed(2),
            encoder_defaults: EncoderDefaults::default(),
            output_defaults: OutputDefaults::default(),
        });
    });

    let snapshot = rig.settings.snapshot().await;

    assert_eq!(rig.jobs.max_concurrent(), 2);
    assert_eq!(
        snapshot.concurrency.preference,
        ConcurrencyPreference::Fixed(2)
    );
    assert_eq!(snapshot.concurrency.effective, 2);
    assert_eq!(
        rig.on_disk().max_concurrent_jobs,
        ConcurrencyPreference::Fixed(1)
    );
}

fn start_from_file(content: &str) -> Rig {
    let root = TempDir::new().expect("temp dir");
    std::fs::create_dir_all(config_dir(&root)).expect("config dir");
    std::fs::write(config_dir(&root).join("settings.toml"), content).expect("write settings");
    start_in(root)
}

fn kept_aside(rig: &Rig) -> Vec<PathBuf> {
    std::fs::read_dir(config_dir(&rig.root))
        .expect("read config dir")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| {
            path.file_name().is_some_and(|name| {
                name.to_string_lossy()
                    .starts_with("settings.toml.unusable-")
            })
        })
        .collect()
}

#[tokio::test]
async fn a_value_this_release_refuses_resets_only_its_setting_until_the_next_change() {
    let rig = start_from_file(&retired_encoder_in_last_state());

    let snapshot = rig.settings.snapshot().await;
    assert!(snapshot.settings.keep_awake_while_working);
    assert_eq!(
        snapshot.settings.default_acquisition_lane,
        ProviderId::Audible
    );
    assert_eq!(
        snapshot.settings.encoder_defaults,
        EncoderDefaults::default()
    );
    assert_eq!(
        snapshot.recovery,
        Some(SettingsRecovery {
            reset: vec![SettingsUnit::EncoderDefaults],
            set_aside_as: None,
        })
    );

    let reply = rig
        .send(SettingsIntent::SetKeepAwake { enabled: false })
        .await;
    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert_eq!(reply.snapshot.recovery, None);
    assert!(!rig.on_disk().keep_awake_while_working);
}

fn retired_encoder_in_last_state() -> String {
    include_str!("saved_settings/remember-last-state.toml")
        .replace("type = \"faac\"", "type = \"retired\"")
}

#[tokio::test]
async fn closing_leaves_a_reset_value_in_the_file_until_the_users_next_change() {
    let content = retired_encoder_in_last_state();
    let rig = start_from_file(&content);
    assert!(rig.settings.snapshot().await.recovery.is_some());

    assert_eq!(rig.settings.flush().await, None);
    assert_eq!(
        std::fs::read_to_string(config_dir(&rig.root).join("settings.toml"))
            .expect("read settings"),
        content
    );
    let (relaunched, _, _) = SettingsRuntime::start(config_dir(&rig.root), PowerManager::default());

    assert!(relaunched.snapshot().await.recovery.is_some());
}

#[tokio::test]
async fn a_pinned_launch_does_not_report_last_used_values_it_did_not_start_from() {
    let rig = start_from_file(
        &include_str!("saved_settings/apple-aac-and-opus.toml").replacen(
            "type = \"aac_at\"",
            "type = \"retired\"",
            1,
        ),
    );

    assert_eq!(
        storage::load(&config_dir(&rig.root)).reset,
        vec![SettingsUnit::EncoderDefaults],
        "fixture premise: the last-used encoder is refused"
    );
    let snapshot = rig.settings.snapshot().await;
    assert_eq!(
        snapshot.settings.encoder_defaults.format,
        AudiobookFormat::M4aOpus
    );
    assert_eq!(snapshot.recovery, None);
}

#[tokio::test]
async fn a_file_that_is_not_toml_is_kept_aside_and_saves_never_touch_it() {
    let rig = start_from_file("[general\nnope");
    let recovery = rig.settings.snapshot().await.recovery.expect("reported");
    assert!(recovery.reset.is_empty());
    let kept_as = recovery.set_aside_as.expect("kept aside");

    let reply = rig.remember_output("/chosen").await;

    assert!(matches!(reply.snapshot.status, SettingsStatus::Current));
    assert_eq!(rig.on_disk().output_defaults, output_in("/chosen"));
    let kept = kept_aside(&rig);
    assert_eq!(kept, vec![config_dir(&rig.root).join(kept_as)]);
    assert_eq!(
        std::fs::read_to_string(&kept[0]).expect("kept file"),
        "[general\nnope"
    );
}

#[tokio::test]
async fn a_failed_read_blocks_writes_until_retry_can_confirm_the_file_is_gone() {
    let root = TempDir::new().expect("temp dir");
    let unreadable = config_dir(&root).join("settings.toml");
    std::fs::create_dir_all(&unreadable).expect("a folder where the file belongs");
    let rig = start_in(root);

    assert!(matches!(
        rig.settings.snapshot().await.status,
        SettingsStatus::ReadFailed(_)
    ));
    let reply = rig.remember_output("/chosen").await;
    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert!(matches!(
        reply.snapshot.status,
        SettingsStatus::SaveFailed(_)
    ));
    assert!(unreadable.is_dir());

    std::fs::remove_dir(&unreadable).expect("the user removes it");
    let reply = rig.send(SettingsIntent::Retry).await;
    assert!(matches!(reply.snapshot.status, SettingsStatus::Recovered));
    assert_eq!(rig.on_disk().output_defaults, output_in("/chosen"));
}

#[tokio::test]
async fn reset_after_a_failed_read_keeps_later_edits_and_retries_in_order() {
    let root = TempDir::new().expect("temp dir");
    let unreadable = config_dir(&root).join("settings.toml");
    std::fs::create_dir_all(&unreadable).expect("a folder where the file belongs");
    let rig = start_in(root);

    let reply = rig.send(SettingsIntent::Reset).await;
    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert!(matches!(
        reply.snapshot.status,
        SettingsStatus::SaveFailed(_)
    ));
    assert!(unreadable.is_dir());

    rig.remember_output("/later").await;
    let reply = rig.send(SettingsIntent::Retry).await;
    let SettingsStatus::SaveFailed(error) = reply.snapshot.status else {
        panic!("expected failed save")
    };
    assert!(unreadable.is_dir());
    assert_eq!(
        rig.settings.flush().await.map(|error| error.code),
        Some(error.code)
    );

    std::fs::remove_dir(&unreadable).expect("restore access");
    std::fs::write(
        &unreadable,
        include_str!("saved_settings/press-quit-twice.toml"),
    )
    .expect("restore original settings");
    let reply = rig.send(SettingsIntent::Retry).await;
    assert_eq!(reply.snapshot.status, SettingsStatus::Current);
    assert_eq!(
        rig.on_disk(),
        AppSettings {
            output_defaults: output_in("/later"),
            ..Default::default()
        }
    );
    assert_eq!(rig.settings.flush().await, None);
}

#[tokio::test]
async fn a_change_the_scheduler_refuses_keeps_the_previous_concurrency() {
    let rig = start();
    let before = rig.settings.snapshot().await.concurrency;
    let export = BlockedExport::start(&rig.jobs, 1).await;

    let reply = rig
        .send(SettingsIntent::SetConcurrency {
            preference: ConcurrencyPreference::Fixed(1),
        })
        .await;

    assert!(matches!(reply.outcome, SettingsOutcome::Rejected { .. }));
    assert_eq!(reply.snapshot.concurrency, before);
    assert_eq!(
        rig.on_disk().max_concurrent_jobs,
        ConcurrencyPreference::Auto
    );
    export.finish().await;
}

#[tokio::test]
async fn a_retry_during_a_running_export_saves_the_concurrency_an_earlier_write_missed() {
    let rig = start();
    rig.set_writable(false);

    rig.send(SettingsIntent::SetConcurrency {
        preference: ConcurrencyPreference::Fixed(2),
    })
    .await;

    let export = BlockedExport::start(&rig.jobs, 1).await;
    rig.set_writable(true);
    let reply = rig.send(SettingsIntent::Retry).await;

    assert!(matches!(reply.snapshot.status, SettingsStatus::Current));
    assert_eq!(
        rig.on_disk().max_concurrent_jobs,
        ConcurrencyPreference::Fixed(2)
    );
    export.finish().await;
}

#[tokio::test]
async fn defaults_that_do_not_validate_are_refused_and_change_nothing() {
    let rig = start();
    let mismatched = EncoderDefaults {
        format: AudiobookFormat::M4aOpus,
        ..EncoderDefaults::default()
    };

    let reply = rig.remember(Some(mismatched), None).await;

    assert!(matches!(reply.outcome, SettingsOutcome::Rejected { .. }));
    assert_eq!(reply.snapshot.settings, AppSettings::default());
    assert!(matches!(reply.snapshot.status, SettingsStatus::Current));
}

#[tokio::test]
async fn pinning_after_a_pinned_launch_keeps_the_defaults_on_screen() {
    let rig = start_with(|settings: &mut AppSettings| {
        settings.encoder_defaults = kept_audio_defaults();
        settings.output_defaults = output_in("/last-used");
        settings.startup_behavior = StartupBehavior::PinnedDefaults;
        settings.pinned_defaults = Some(PinnedDefaults {
            max_concurrent_jobs: ConcurrencyPreference::Fixed(2),
            encoder_defaults: EncoderDefaults::default(),
            output_defaults: output_in("/pinned"),
        });
    });

    rig.remember_output("/edited").await;
    rig.send(SettingsIntent::PinCurrentDefaults).await;

    let pinned = rig.on_disk().pinned_defaults.expect("pinned");
    assert_eq!(pinned.encoder_defaults, EncoderDefaults::default());
    assert_eq!(pinned.output_defaults, output_in("/edited"));
    assert_eq!(pinned.max_concurrent_jobs, ConcurrencyPreference::Fixed(2));
}

#[tokio::test]
async fn reset_restores_defaults_and_automatic_concurrency() {
    let rig = start();
    rig.send(SettingsIntent::SetConcurrency {
        preference: ConcurrencyPreference::Fixed(1),
    })
    .await;
    rig.remember_output("/custom").await;

    let reply = rig.send(SettingsIntent::Reset).await;

    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert_eq!(reply.snapshot.settings, AppSettings::default());
    assert_eq!(
        reply.snapshot.concurrency.preference,
        ConcurrencyPreference::Auto
    );
    assert_eq!(rig.jobs.max_concurrent(), JobRegistry::default_max());
    assert_eq!(rig.on_disk(), AppSettings::default());

    rig.remember_output("/after").await;
    assert_eq!(rig.on_disk().output_defaults, output_in("/after"));
}

#[tokio::test]
async fn reset_during_an_export_explains_why_and_changes_nothing() {
    let rig = start();
    rig.remember_output("/custom").await;
    let export = BlockedExport::start(&rig.jobs, 1).await;

    let reply = rig.send(SettingsIntent::Reset).await;

    let SettingsOutcome::Rejected { error } = reply.outcome else {
        panic!("reset waits for running exports");
    };
    assert!(
        error
            .message
            .contains("can't be reset while exports are running"),
        "{}",
        error.message
    );
    assert_eq!(rig.on_disk().output_defaults, output_in("/custom"));
    export.finish().await;
}

#[tokio::test]
async fn reset_follows_earlier_template_typing_and_preserves_a_later_choice() {
    let rig = start();
    let tasks = crate::engine_tasks::EngineTasks::default();
    let before = rig.settings.remember_output_after_pause(
        output_in("/before-reset"),
        EditStamp {
            audio: 0,
            output: 1,
        },
        LatestEdit(Arc::new(std::sync::atomic::AtomicU64::new(1)), 1),
        &tasks,
    );
    let reset = rig.settings.begin(SettingsIntent::Reset, &tasks);
    let after = rig.settings.remember_defaults(
        None,
        Some(output_in("/after-reset")),
        EditStamp {
            audio: 0,
            output: 2,
        },
        &tasks,
    );
    let after_reply = after.finish().await;
    let reset_reply = reset.finish().await;
    assert!(before
        .await
        .expect("delayed output task completed")
        .is_some());
    assert_eq!(reset_reply.snapshot.applied_edits.output, 1);
    assert_eq!(after_reply.snapshot.applied_edits.output, 2);
    assert_eq!(rig.on_disk().output_defaults, output_in("/after-reset"));
}

#[tokio::test]
async fn a_template_typed_just_before_closing_is_saved_on_shutdown() {
    let rig = start();
    let tasks = crate::engine_tasks::EngineTasks::default();
    let pending = rig.settings.remember_output_after_pause(
        output_in("/before-quit"),
        EditStamp {
            audio: 0,
            output: 1,
        },
        LatestEdit(Arc::new(std::sync::atomic::AtomicU64::new(1)), 1),
        &tasks,
    );
    tasks.close();
    assert!(pending.await.expect("paused task completed").is_some());
    assert!(rig.settings.flush().await.is_none());
    assert_eq!(rig.on_disk().output_defaults, output_in("/before-quit"));
}

#[tokio::test]
async fn an_unreadable_settings_file_stays_untouched_across_flush_and_retry() {
    let root = TempDir::new().expect("temp dir");
    let dir = config_dir(&root);
    let path = dir.join("settings.toml");
    std::fs::create_dir_all(&path).expect("blocker directory at settings.toml");

    let rig = start_in(root);
    assert!(matches!(
        rig.settings.snapshot().await.status,
        SettingsStatus::ReadFailed(_)
    ));
    assert!(rig.settings.flush().await.is_none());
    let retry = rig.send(SettingsIntent::Retry).await;
    assert!(matches!(
        retry.snapshot.status,
        SettingsStatus::ReadFailed(_)
    ));

    assert!(rig.settings.flush().await.is_none());
    assert!(path.is_dir(), "unreadable entry must stay in place");
    assert!(kept_aside(&rig).is_empty());
}

#[tokio::test]
async fn an_accepted_change_is_saved_when_the_host_drops_its_wait() {
    let rig = start();
    let tasks = crate::engine_tasks::EngineTasks::default();
    drop(rig.settings.begin(
        SettingsIntent::SetConcurrency {
            preference: ConcurrencyPreference::Fixed(1),
        },
        &tasks,
    ));
    rig.settings
        .remember_defaults(
            None,
            Some(output_in("/later")),
            EditStamp::default(),
            &tasks,
        )
        .finish()
        .await;
    assert_eq!(
        rig.on_disk().max_concurrent_jobs,
        ConcurrencyPreference::Fixed(1)
    );
}

#[tokio::test]
async fn choosing_a_default_source_changes_only_the_source_and_reaches_the_file() {
    let rig = start();
    rig.remember_output("/kept").await;

    let reply = rig
        .send(SettingsIntent::SetDefaultAcquisitionLane {
            lane: ProviderId::Indexer,
        })
        .await;

    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    let saved = rig.on_disk();
    assert_eq!(saved.default_acquisition_lane, ProviderId::Indexer);
    assert_eq!(saved.output_defaults, output_in("/kept"));
}

#[test]
fn a_file_kept_aside_before_a_failed_save_is_still_named_when_the_retry_saves() {
    let jobs = JobRegistry::auto();
    let mut core = SettingsCore::new(storage::Loaded {
        settings: AppSettings::default(),
        reset: Vec::new(),
        issue: Some(storage::LoadIssue::CorruptSetAside(Err(
            std::io::Error::other("no copy"),
        ))),
    });
    let mut retry = |aside: Option<&str>, result| {
        let ticket = core
            .call(Change::Intent(SettingsIntent::Retry), &jobs)
            .call
            .ticket;
        let work = core.next_work(ticket).expect("a save is due");
        let mut done = work.failed(AppError::General("disk full".into()));
        if let Some(name) = aside {
            done.aside = Aside::Kept(name.to_string());
        }
        if let Some(result) = result {
            done.result = result;
        }
        core.finish(&work, done);
        core.view(&jobs)
    };

    let failed = retry(Some("settings.toml.unusable-1"), None);
    assert!(matches!(failed.status, SettingsStatus::SaveFailed(_)));

    let saved = retry(None, Some(Ok(None)));
    assert!(matches!(saved.status, SettingsStatus::Current));
    assert_eq!(
        saved.recovery.expect("recovery").set_aside_as.as_deref(),
        Some("settings.toml.unusable-1")
    );
}

#[tokio::test(start_paused = true)]
async fn a_later_call_settles_typing_without_waiting_for_the_pause() {
    let rig = start();
    let tasks = EngineTasks::default();
    let began = tokio::time::Instant::now();
    let typed = rig.settings.remember_output_after_pause(
        output_in("/typed"),
        EditStamp::default(),
        LatestEdit(Arc::new(std::sync::atomic::AtomicU64::new(1)), 1),
        &tasks,
    );
    let pinned = rig
        .settings
        .begin(SettingsIntent::PinCurrentDefaults, &tasks);
    assert_eq!(rig.settings.output_defaults(), output_in("/typed"));
    pinned.finish().await;
    assert!(typed.await.expect("typing task").is_some());
    assert!(began.elapsed() < TEMPLATE_PAUSE);
    let saved = rig.on_disk().pinned_defaults.expect("pinned");
    assert_eq!(saved.output_defaults, output_in("/typed"));
}

#[tokio::test]
async fn a_flush_saves_typing_and_idle_settings_leave_no_tracked_task() {
    let rig = start();
    let tasks = EngineTasks::default();
    let typed = rig.settings.remember_output_after_pause(
        output_in("/typed"),
        EditStamp::default(),
        LatestEdit(Arc::new(std::sync::atomic::AtomicU64::new(1)), 1),
        &tasks,
    );
    assert_eq!(rig.settings.flush().await, None);
    assert_eq!(rig.on_disk().output_defaults, output_in("/typed"));
    assert!(typed.await.expect("typing task").is_some());
    tasks.close();
    tokio::time::timeout(std::time::Duration::from_secs(5), tasks.wait())
        .await
        .expect("idle settings hold no task open");
}

#[test]
fn a_dropped_flush_still_finishes_its_write_before_the_next_one() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .expect("single-blocking-thread runtime");

    rt.block_on(async {
        let rig = start();
        rig.set_writable(false);
        rig.remember_output("/kept").await;
        rig.set_writable(true);

        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        #[expect(
            clippy::disallowed_methods,
            reason = "test barrier on a single-blocking-thread runtime"
        )]
        let blocker = tokio::task::spawn_blocking(move || {
            entered_tx.send(()).expect("signal blocking thread entered");
            release_rx.recv().expect("wait for release signal");
        });
        entered_rx.await.expect("blocking thread occupied");

        {
            let mut flush = std::pin::pin!(rig.settings.flush());
            let waker = std::task::Waker::noop();
            assert!(flush
                .as_mut()
                .poll(&mut std::task::Context::from_waker(waker))
                .is_pending());
        }

        release_tx.send(()).expect("release blocking thread");
        blocker.await.expect("blocker finishes");
        drop(rig.settings.inner.writer.lock().await);
        assert_eq!(rig.on_disk().output_defaults, output_in("/kept"));
        assert_eq!(
            rig.settings.snapshot().await.status,
            SettingsStatus::Current
        );
    });
}

#[path = "recovery_tests.rs"]
mod recovery_tests;
