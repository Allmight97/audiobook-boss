use tempfile::TempDir;

use super::*;
use crate::app_settings::SettingsUnit;
use crate::test_cases::support::blocked_export::BlockedExport;
use abb_media_pipeline::audio::{AudioIntent, AudiobookFormat};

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

fn connection(url: &str, categories: &[u32]) -> IndexerConnection {
    IndexerConnection {
        base_url: Some(url.to_string()),
        category_ids: categories.to_vec(),
    }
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

    async fn send_connection(&self, connection: IndexerConnection) -> SettingsReply {
        self.settings
            .set_indexer_connection(connection, &crate::engine_tasks::EngineTasks::default())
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
        |settings: &AppSettings| startup_defaults(settings).output_defaults.output_directory;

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
        AcquisitionLane::Audible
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

#[tokio::test]
async fn choosing_one_press_to_quit_reaches_the_file_and_the_running_value() {
    let rig = start();
    assert!(rig.settings.press_quit_twice());

    let reply = rig
        .send(SettingsIntent::SetPressQuitTwice { enabled: false })
        .await;

    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert!(!rig.settings.press_quit_twice());
    assert!(!rig.on_disk().press_quit_twice);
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

    assert!(reply.snapshot.save_error.is_none());
    assert_eq!(rig.on_disk().output_defaults, output_in("/chosen"));
    let kept = kept_aside(&rig);
    assert_eq!(kept, vec![config_dir(&rig.root).join(kept_as)]);
    assert_eq!(
        std::fs::read_to_string(&kept[0]).expect("kept file"),
        "[general\nnope"
    );
}

#[tokio::test]
async fn a_file_that_cannot_be_kept_aside_is_never_saved_over_and_the_block_is_reported() {
    let root = TempDir::new().expect("temp dir");
    let unreadable = config_dir(&root).join("settings.toml");
    std::fs::create_dir_all(&unreadable).expect("a folder where the file belongs");
    let rig = start_in(root);

    assert!(rig.settings.snapshot().await.save_error.is_some());
    let reply = rig.remember_output("/chosen").await;
    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert!(reply.snapshot.save_error.is_some());
    assert!(unreadable.is_dir());

    std::fs::remove_dir(&unreadable).expect("the user removes it");
    let reply = rig.send(SettingsIntent::Retry).await;
    assert!(reply.snapshot.save_error.is_none());
    assert_eq!(rig.on_disk().output_defaults, output_in("/chosen"));
}

#[tokio::test]
async fn a_reset_while_the_file_cannot_be_kept_aside_waits_for_it_and_a_failed_retry_stays_pending()
{
    let root = TempDir::new().expect("temp dir");
    let unreadable = config_dir(&root).join("settings.toml");
    std::fs::create_dir_all(&unreadable).expect("a folder where the file belongs");
    let rig = start_in(root);

    let reply = rig.send(SettingsIntent::Reset).await;
    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert!(reply.snapshot.save_error.is_some());
    assert!(unreadable.is_dir());

    let reply = rig.send(SettingsIntent::Retry).await;
    assert!(reply.snapshot.save_error.is_some());
    assert!(unreadable.is_dir());
    assert_eq!(rig.settings.flush().await.map(|error| error.code), {
        reply.snapshot.save_error.map(|error| error.code)
    });

    std::fs::remove_dir(&unreadable).expect("the user removes it");
    let reply = rig.send(SettingsIntent::Retry).await;
    assert!(reply.snapshot.save_error.is_none());
    assert_eq!(rig.on_disk(), AppSettings::default());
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
async fn closing_reports_settings_it_could_not_save_and_a_retry_saves_them() {
    let rig = start();
    rig.set_writable(false);
    rig.remember_output("/custom").await;

    assert!(
        rig.settings.flush().await.is_some(),
        "the failure is reported"
    );

    rig.set_writable(true);
    assert_eq!(rig.settings.flush().await, None);
    assert_eq!(rig.on_disk().output_defaults, output_in("/custom"));
}

#[tokio::test]
async fn an_accepted_concurrency_survives_a_failed_write_and_retry_only_saves() {
    let rig = start();
    rig.set_writable(false);

    let reply = rig
        .send(SettingsIntent::SetConcurrency {
            preference: ConcurrencyPreference::Fixed(2),
        })
        .await;

    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert_eq!(reply.snapshot.concurrency.effective, 2);
    assert_eq!(
        reply.snapshot.concurrency.preference,
        ConcurrencyPreference::Fixed(2)
    );
    assert!(reply.snapshot.save_error.is_some());

    let export = BlockedExport::start(&rig.jobs, 1).await;
    rig.set_writable(true);
    let reply = rig.send(SettingsIntent::Retry).await;

    assert!(reply.snapshot.save_error.is_none());
    assert_eq!(
        rig.on_disk().max_concurrent_jobs,
        ConcurrencyPreference::Fixed(2)
    );
    export.finish().await;
}

#[tokio::test]
async fn retry_writes_the_newest_accepted_defaults() {
    let rig = start();
    rig.set_writable(false);
    rig.remember_output("/first").await;
    rig.remember(Some(kept_audio_defaults()), Some(output_in("/second")))
        .await;
    let reply = rig
        .send(SettingsIntent::SetDefaultAcquisitionLane {
            lane: AcquisitionLane::Indexer,
        })
        .await;

    let accepted = reply.snapshot.settings;
    assert_eq!(accepted.output_defaults, output_in("/second"));
    assert_eq!(accepted.default_acquisition_lane, AcquisitionLane::Indexer);
    assert!(reply.snapshot.save_error.is_some());

    rig.set_writable(true);
    let reply = rig.send(SettingsIntent::Retry).await;

    assert!(reply.snapshot.save_error.is_none());
    let saved = rig.on_disk();
    assert_eq!(saved.output_defaults, output_in("/second"));
    assert_eq!(saved.encoder_defaults, kept_audio_defaults());
    assert_eq!(saved.default_acquisition_lane, AcquisitionLane::Indexer);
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
    assert!(reply.snapshot.save_error.is_none());
}

#[tokio::test]
async fn a_choice_that_cannot_be_saved_stays_in_effect_and_saves_on_retry() {
    let rig = start();
    rig.set_writable(false);

    let keep_awake = rig
        .send(SettingsIntent::SetKeepAwake { enabled: false })
        .await;
    let pinned = rig.send(SettingsIntent::PinCurrentDefaults).await;

    assert_eq!(keep_awake.outcome, SettingsOutcome::Applied);
    assert_eq!(pinned.outcome, SettingsOutcome::Applied);
    assert!(!pinned.snapshot.settings.keep_awake_while_working);
    assert!(pinned.snapshot.settings.pinned_defaults.is_some());
    assert!(pinned.snapshot.save_error.is_some());

    rig.set_writable(true);
    let retried = rig.send(SettingsIntent::Retry).await;
    assert!(retried.snapshot.save_error.is_none());
    assert!(!rig.on_disk().keep_awake_while_working);
    assert!(rig.on_disk().pinned_defaults.is_some());
}

#[tokio::test]
async fn the_aac_decoder_choice_takes_effect_saves_and_resets_to_auto() {
    let rig = start();

    let chosen = rig
        .send(SettingsIntent::SetAacDecoder {
            decoder: abb_media_pipeline::audio::AacDecoder::Faad,
        })
        .await;

    assert_eq!(chosen.outcome, SettingsOutcome::Applied);
    assert_eq!(
        rig.settings.aac_decoder(),
        abb_media_pipeline::audio::AacDecoder::Faad
    );
    assert_eq!(
        rig.on_disk().aac_decoder,
        abb_media_pipeline::audio::AacDecoder::Faad
    );

    rig.send(SettingsIntent::Reset).await;
    assert_eq!(
        rig.settings.aac_decoder(),
        abb_media_pipeline::audio::AacDecoder::Auto
    );
}

#[tokio::test]
async fn pinning_captures_the_current_defaults() {
    let rig = start();
    rig.remember_output("/current").await;

    let reply = rig.send(SettingsIntent::PinCurrentDefaults).await;

    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    let pinned = rig.on_disk().pinned_defaults.expect("pinned");
    assert_eq!(pinned.output_defaults, output_in("/current"));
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
async fn a_reset_that_cannot_be_saved_still_applies_and_saves_on_retry() {
    let rig = start();
    rig.remember_output("/custom").await;
    rig.set_writable(false);

    let reply = rig.send(SettingsIntent::Reset).await;

    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert_eq!(reply.snapshot.settings, AppSettings::default());
    assert!(reply.snapshot.save_error.is_some());

    rig.set_writable(true);
    rig.send(SettingsIntent::Retry).await;
    assert_eq!(rig.on_disk(), AppSettings::default());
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
    assert!(rig.settings.snapshot().await.save_error.is_some());
    assert!(rig.settings.flush().await.is_none());
    let retry = rig.send(SettingsIntent::Retry).await;
    assert!(retry.snapshot.save_error.is_some());

    assert!(rig.settings.flush().await.is_none());
    assert!(path.is_dir(), "unreadable entry must stay in place");
    assert!(kept_aside(&rig).is_empty());
}

#[tokio::test]
async fn accepted_settings_preserve_independent_patches_without_host_reply_ordering() {
    let rig = start();
    let tasks = crate::engine_tasks::EngineTasks::default();
    let output = rig.settings.remember_defaults(
        None,
        Some(output_in("/chosen")),
        EditStamp::default(),
        &tasks,
    );
    let concurrency = rig.settings.begin(
        SettingsIntent::SetConcurrency {
            preference: ConcurrencyPreference::Fixed(1),
        },
        &tasks,
    );
    concurrency.finish().await;
    output.finish().await;
    assert_eq!(
        rig.on_disk().max_concurrent_jobs,
        ConcurrencyPreference::Fixed(1)
    );
    assert_eq!(rig.on_disk().output_defaults, output_in("/chosen"));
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
async fn an_indexer_change_is_in_effect_at_once_and_saved() {
    let rig = start();
    let chosen = connection("https://indexer.test", &[3030]);

    let reply = rig.send_connection(chosen.clone()).await;

    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert_eq!(reply.snapshot.settings.indexer_connection, chosen);
    assert_eq!(rig.settings.indexer_connection(), chosen);
    assert!(reply.snapshot.save_error.is_none());
    assert_eq!(rig.on_disk().indexer_connection, chosen);
}

#[tokio::test]
async fn an_indexer_change_that_cannot_be_saved_stays_in_effect_and_is_written_by_flush_and_retry()
{
    let rig = start();
    rig.set_writable(false);
    let chosen = connection("https://indexer.test", &[3030]);

    let reply = rig.send_connection(chosen.clone()).await;

    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert!(reply.snapshot.save_error.is_some());
    assert_eq!(rig.settings.indexer_connection(), chosen);
    assert!(rig.settings.flush().await.is_some());

    rig.set_writable(true);
    let reply = rig.send(SettingsIntent::Retry).await;

    assert!(reply.snapshot.save_error.is_none());
    assert_eq!(rig.on_disk().indexer_connection, chosen);
}

#[tokio::test]
async fn an_indexer_change_the_rules_refuse_changes_nothing() {
    let rig = start();
    let before = rig.settings.snapshot().await;

    let reply = rig
        .send_connection(connection("https://user:secret@indexer.test", &[3030]))
        .await;

    assert!(matches!(reply.outcome, SettingsOutcome::Rejected { .. }));
    assert_eq!(reply.snapshot.settings, before.settings);
    assert_eq!(
        rig.settings.indexer_connection(),
        IndexerConnection::default()
    );
}

#[tokio::test]
async fn a_damaged_indexer_unit_is_reported_until_the_next_accepted_change() {
    let rig = start_from_file(
        "[indexer]\nurl = \"https://user:secret@indexer.test\"\ncategories = [3030]\n",
    );
    let recovery = rig.settings.snapshot().await.recovery.expect("reported");
    assert_eq!(recovery.reset, vec![SettingsUnit::IndexerConnection]);
    assert_eq!(
        rig.settings.indexer_connection(),
        IndexerConnection::default()
    );

    let reply = rig
        .send_connection(connection("https://indexer.test", &[3000]))
        .await;

    assert_eq!(reply.snapshot.recovery, None);
}

#[tokio::test]
async fn choosing_a_default_source_changes_only_the_source_and_reaches_the_file() {
    let rig = start();
    rig.remember_output("/kept").await;

    let reply = rig
        .send(SettingsIntent::SetDefaultAcquisitionLane {
            lane: AcquisitionLane::Indexer,
        })
        .await;

    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    let saved = rig.on_disk();
    assert_eq!(saved.default_acquisition_lane, AcquisitionLane::Indexer);
    assert_eq!(saved.output_defaults, output_in("/kept"));
}

#[test]
fn a_file_kept_aside_before_a_failed_save_is_still_named_when_the_retry_saves() {
    let mut state = State {
        persistence: Persistence::Pending {
            error: None,
            aside: Aside::Needed,
        },
        ..State::default()
    };

    state.settle_write(
        Aside::Kept("settings.toml.unusable-1".to_string()),
        Err(AppError::General("disk full".into())),
    );
    assert!(state.persistence.error().is_some());

    state.persistence = state.persistence.unsaved();
    state.settle_write(state.persistence.aside(), Ok(()));

    assert!(state.persistence.error().is_none());
    assert_eq!(
        state.recovery.expect("recovery").set_aside_as.as_deref(),
        Some("settings.toml.unusable-1")
    );
}

async fn interrupted_launch() -> (Rig, PathBuf) {
    let root = TempDir::new().expect("tempdir");
    let path = config_dir(&root).join("settings.toml");
    std::fs::create_dir_all(&path).expect("deny initial read");
    let rig = start_in(root);
    assert!(rig.settings.snapshot().await.save_error.is_some());
    std::fs::remove_dir(&path).expect("restore access");
    std::fs::write(&path, include_str!("saved_settings/press-quit-twice.toml"))
        .expect("restore file");
    (rig, path)
}

#[tokio::test]
async fn retry_reads_the_original_without_rewriting_or_switching_live_choices() {
    let (rig, path) = interrupted_launch().await;
    let before = std::fs::read(&path).expect("read original");
    let retry = rig.send(SettingsIntent::Retry).await;
    assert!(retry.snapshot.save_error.is_none());
    assert_eq!(std::fs::read(path).expect("read after retry"), before);
    assert!(rig.settings.press_quit_twice());
    assert_eq!(
        rig.settings.indexer_connection(),
        IndexerConnection::default()
    );
}

#[tokio::test]
async fn edits_after_a_failed_read_preserve_other_saved_choices() {
    let (rig, _) = interrupted_launch().await;
    let mut expected = rig.on_disk();
    rig.send(SettingsIntent::SetKeepAwake { enabled: false })
        .await;
    assert_eq!(rig.on_disk(), expected);
    rig.remember_output("/new").await;
    expected.output_defaults.output_directory = Some("/new".into());
    assert_eq!(rig.on_disk(), expected);
}

#[tokio::test]
async fn recovering_a_delayed_template_and_an_audio_edit_keeps_the_other_defaults() {
    let (rig, _) = interrupted_launch().await;
    let mut expected = rig.on_disk();
    let tasks = crate::engine_tasks::EngineTasks::default();
    let mut output = OutputDefaults::default();
    output.output_naming.custom_template = Some("{title}".into());
    expected.output_defaults.output_naming.custom_template = Some("{title}".into());
    let pending = rig.settings.remember_output_after_pause(
        output,
        EditStamp {
            audio: 0,
            output: 1,
        },
        LatestEdit(Arc::new(std::sync::atomic::AtomicU64::new(1)), 1),
        &tasks,
    );
    rig.remember(Some(kept_audio_defaults()), None).await;
    assert!(pending.await.expect("template task").is_some());
    expected.encoder_defaults.intent = AudioIntent::Preserve;
    assert_eq!(rig.on_disk(), expected);
}

#[tokio::test]
async fn recovery_keeps_unsaved_edits_until_the_original_can_be_read() {
    let (rig, path) = interrupted_launch().await;
    let original = std::fs::read(&path).expect("fixture");
    std::fs::write(&path, b"[invalid").expect("unusable file");
    rig.send(SettingsIntent::SetPressQuitTwice { enabled: false })
        .await;
    rig.send(SettingsIntent::SetPressQuitTwice { enabled: true })
        .await;
    assert!(rig.settings.flush().await.is_some());
    assert_eq!(std::fs::read(&path).expect("preserved"), b"[invalid");
    std::fs::write(&path, original).expect("restore original");
    let mut expected = rig.on_disk();
    expected.press_quit_twice = true;
    assert!(rig.settings.flush().await.is_none());
    assert_eq!(rig.on_disk(), expected);
}
