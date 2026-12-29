use super::*;

async fn interrupted_launch() -> (Rig, PathBuf) {
    let root = TempDir::new().expect("tempdir");
    let path = config_dir(&root).join("settings.toml");
    std::fs::create_dir_all(&path).expect("deny initial read");
    let rig = start_in(root);
    assert!(matches!(
        rig.settings.snapshot().await.status,
        SettingsStatus::ReadFailed(_)
    ));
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
    assert!(matches!(retry.snapshot.status, SettingsStatus::Recovered));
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
async fn a_corrupt_original_is_kept_as_a_copy_before_recovered_edits_are_saved() {
    let (rig, path) = interrupted_launch().await;
    std::fs::write(&path, b"[invalid").expect("unusable file");
    let enabled = !AppSettings::default().press_quit_twice;
    let reply = rig
        .send(SettingsIntent::SetPressQuitTwice { enabled })
        .await;
    assert_eq!(reply.snapshot.status, SettingsStatus::Recovered);
    let kept = reply
        .snapshot
        .recovery
        .and_then(|recovery| recovery.set_aside_as)
        .expect("original kept");
    assert_eq!(
        std::fs::read(path.with_file_name(kept)).expect("kept copy"),
        b"[invalid"
    );
    let expected = AppSettings {
        press_quit_twice: enabled,
        ..AppSettings::default()
    };
    assert_eq!(rig.on_disk(), expected);
}

#[tokio::test]
async fn an_unusable_saved_field_falls_back_to_its_default_as_at_launch() {
    let (rig, path) = interrupted_launch().await;
    let sample = include_str!("saved_settings/press-quit-twice.toml");
    assert!(sample.contains("aac_decoder = \"faad\""));
    std::fs::write(
        &path,
        sample.replace("aac_decoder = \"faad\"", "aac_decoder = \"bogus\""),
    )
    .expect("file with an unusable field");
    let reply = rig
        .send(SettingsIntent::SetKeepAwake { enabled: true })
        .await;
    assert_eq!(reply.snapshot.status, SettingsStatus::Recovered);
    assert_eq!(
        reply.snapshot.recovery.map(|recovery| recovery.reset),
        Some(vec![SettingsUnit::AacDecoder])
    );
    let saved = rig.on_disk();
    assert!(!saved.press_quit_twice, "other saved choices survive");
    assert!(saved.keep_awake_while_working);
    assert_eq!(saved.aac_decoder, AppSettings::default().aac_decoder);
}

#[tokio::test]
async fn reset_replaces_a_corrupt_original_after_keeping_a_copy() {
    let (rig, path) = interrupted_launch().await;
    std::fs::write(&path, b"[invalid").expect("unusable file");
    let reply = rig.send(SettingsIntent::Reset).await;
    assert_eq!(reply.outcome, SettingsOutcome::Applied);
    assert_eq!(reply.snapshot.status, SettingsStatus::Current);
    let kept = reply
        .snapshot
        .recovery
        .and_then(|recovery| recovery.set_aside_as)
        .expect("original kept");
    assert_eq!(
        std::fs::read(path.with_file_name(kept)).expect("kept copy"),
        b"[invalid"
    );
    assert_eq!(rig.on_disk(), AppSettings::default());
}

#[cfg(unix)]
#[tokio::test]
async fn a_writable_parent_does_not_allow_replacing_an_unreadable_file() {
    use std::os::unix::net::UnixListener;
    let root = TempDir::new().expect("tempdir");
    let dir = config_dir(&root);
    std::fs::create_dir(&dir).expect("create config");
    let path = dir.join("settings.toml");
    let sample = include_str!("saved_settings/press-quit-twice.toml").replace(
        "keep_awake_while_working = false",
        "keep_awake_while_working = true",
    );
    let original = sample.as_bytes();
    let listener = UnixListener::bind(&path).expect("replaceable but unreadable settings path");
    assert!(std::fs::read(&path).is_err());
    let rig = start_in(root);
    let reply = rig
        .send(SettingsIntent::SetKeepAwake { enabled: false })
        .await;
    assert!(matches!(
        reply.snapshot.status,
        SettingsStatus::SaveFailed(_)
    ));
    assert!(rig.settings.flush().await.is_some());
    drop(listener);
    assert!(std::fs::read(&path).is_err());
    abb_media_pipeline::file_replace::write_atomically(&path, original)
        .expect("restore original file");
    let retry = rig.send(SettingsIntent::Retry).await;
    assert_eq!(retry.snapshot.status, SettingsStatus::Recovered);
    let (relaunched, _, _) = SettingsRuntime::start(dir, PowerManager::default());
    let saved = relaunched.snapshot().await.settings;
    assert!(!saved.press_quit_twice);
    assert!(!saved.keep_awake_while_working);
}

#[tokio::test]
async fn an_encoder_edit_that_conflicts_with_the_recovered_format_saves_the_shown_audio_defaults() {
    let (rig, path) = interrupted_launch().await;
    let mut expected = rig.on_disk();
    expected.encoder_defaults = expected
        .pinned_defaults
        .clone()
        .expect("fixture pins Opus")
        .encoder_defaults;
    storage::save(path.parent().expect("config dir"), &expected).expect("Opus defaults on disk");
    let mut shown = EncoderDefaults::default();
    shown.settings.encoder_type = abb_media_pipeline::audio::EncoderType::Faac;
    shown.settings.bitrate_mode = abb_media_pipeline::audio::BitrateMode::Abr;
    let reply = rig.remember(Some(shown.clone()), None).await;
    assert_eq!(reply.snapshot.status, SettingsStatus::Recovered);
    expected.encoder_defaults = shown;
    assert_eq!(rig.on_disk(), expected);
    assert!(!expected.press_quit_twice, "other saved choices survive");
}

#[tokio::test]
async fn a_corrupt_original_kept_aside_survives_a_failed_replacement_save_and_retry() {
    let (rig, path) = interrupted_launch().await;
    let dir = path.parent().expect("config dir");
    std::fs::write(&path, b"[invalid").expect("unusable file");
    let enabled = !AppSettings::default().press_quit_twice;

    let work = {
        let mut live = rig.settings.live();
        let turn = live.core.call(
            crate::app_settings::core::Change::Intent(SettingsIntent::SetPressQuitTwice {
                enabled,
            }),
            &rig.settings.inner.jobs,
        );
        live.core
            .next_work(turn.call.ticket)
            .expect("pending recovery save")
    };
    let crate::app_settings::core::Task::Save(ref job) = work.task else {
        panic!("expected save job");
    };
    let done = job.run_with(dir, |_, _| Err(AppError::General("disk full".into())));
    let Aside::Kept(kept_name) = done.aside.clone() else {
        panic!("corrupt file should have been set aside before failing save");
    };
    assert!(done.result.is_err());
    rig.settings.live().core.finish(&work, done);
    assert!(matches!(
        rig.settings.snapshot().await.status,
        SettingsStatus::SaveFailed(_)
    ));

    let retry = rig.send(SettingsIntent::Retry).await;
    assert_eq!(retry.snapshot.status, SettingsStatus::Recovered);
    assert_eq!(
        retry
            .snapshot
            .recovery
            .and_then(|recovery| recovery.set_aside_as),
        Some(kept_name.clone())
    );
    assert_eq!(
        std::fs::read(path.with_file_name(kept_name)).expect("kept copy"),
        b"[invalid"
    );
    assert_eq!(rig.on_disk().press_quit_twice, enabled);
}

#[tokio::test]
async fn an_unusable_settings_file_is_logged_without_its_contents() {
    abb_test_fixtures::log_capture::install();
    for text in [
        "schema_version = 1\n[output_defaults]\noutput_directory = \"/Users/quillfeather/Books\n",
        "[output_defaults]\noutput_directory = [\"quillfeather\"]\n",
        "output_defaults = \"quillfeather\"\nindexer = \"quillfeather\"\n",
        "[indexer]\nbase_url = 5\nurl = \"quillfeather\"\nkeep_awake = \"quillfeather\"\n",
    ] {
        let root = TempDir::new().expect("tempdir");
        let path = config_dir(&root).join("settings.toml");
        std::fs::create_dir_all(config_dir(&root)).expect("config folder");
        std::fs::write(&path, text).expect("settings file");
        start_in(root).settings.snapshot().await;
    }

    let records = abb_test_fixtures::log_capture::records();
    assert!(
        records
            .iter()
            .any(|record| record.contains("not valid TOML at line 3")),
        "{records:?}"
    );
    assert!(
        records
            .iter()
            .any(|record| record.contains("is not usable; using its default")),
        "{records:?}"
    );
    assert!(
        !records.iter().any(|record| record.contains("quillfeather")),
        "{records:?}"
    );
}
