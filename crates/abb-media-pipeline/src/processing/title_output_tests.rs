use std::sync::{Arc, Mutex};

use super::*;

type Writes = Arc<Mutex<Vec<(PathBuf, MetadataIntentPatch)>>>;

fn base() -> AudiobookMetadata {
    AudiobookMetadata {
        title: Some("Alpha".to_string()),
        artist: Some("Author".to_string()),
        album: Some("Alpha".to_string()),
        genre: Some("Fantasy".to_string()),
        cover_art: Some(jpeg()),
        ..AudiobookMetadata::default()
    }
}

fn jpeg() -> Vec<u8> {
    let mut bytes = Vec::new();
    image::DynamicImage::new_rgb8(16, 16)
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Jpeg,
        )
        .expect("encode JPEG");
    bytes
}

fn set(value: &str) -> Option<PatchOp<String>> {
    Some(PatchOp::Set(value.to_string()))
}

fn title(folder: &Path) -> (Arc<TitleOutput>, Writes) {
    let mut plan = TitleOutputPlan {
        anchor: PathBuf::from("/books/alpha.m4b"),
        sources: Vec::new(),
        base: base(),
        accepted: None,
        output_dir: folder.to_path_buf(),
        naming: OutputNamingConfig::default(),
        extension: "m4b".to_string(),
        requested: PathBuf::new(),
    };
    plan.requested = plan.tags(None).expect("plan").1;
    let writes: Writes = Arc::default();
    let recorder = Arc::clone(&writes);
    let title = TitleOutput::with_writer(
        plan,
        Box::new(move |path, patch| {
            recorder
                .lock()
                .expect("writes")
                .push((path.to_path_buf(), patch.clone()));
            Ok(())
        }),
    )
    .expect("title output");
    (title, writes)
}

fn published_at(path: &Path) -> PublishedOutput {
    PublishedOutput {
        path: path.to_path_buf(),
        cancelled: false,
        cleanup_warning: None,
    }
}

fn publish(title: &TitleOutput, staged: &Path) -> PathBuf {
    let path = title.plan.requested.clone();
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    title
        .publish(staged, &path, &mut || {
            std::fs::write(&path, b"audiobook").expect("publish");
            Ok(published_at(&path))
        })
        .expect("published");
    path
}

fn genre(genre: &str) -> MetadataIntentPatch {
    MetadataIntentPatch {
        genre: set(genre),
        ..MetadataIntentPatch::default()
    }
}

#[test]
fn an_edit_accepted_before_publication_is_written_to_the_staged_file() {
    let folder = tempfile::TempDir::new().expect("folder");
    let (title, writes) = title(folder.path());

    assert_eq!(
        title.update(1, &genre("Mystery")).expect("update"),
        UpdateReply::Accepted {
            write: TagWrite::Queued,
            elsewhere: false
        }
    );
    assert_eq!(
        title.update(2, &genre("Mystery")).expect("update"),
        UpdateReply::Unchanged
    );
    let staged = folder.path().join("staged.m4b");
    publish(&title, &staged);

    let writes = writes.lock().expect("writes");
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, staged);
    assert_eq!(writes[0].1, genre("Mystery"));
    assert_eq!(
        title.update_state().map(|update| update.status),
        Some(OutputUpdateStatus::Applied)
    );
}

#[test]
fn an_older_edit_arriving_after_a_newer_one_is_ignored() {
    let folder = tempfile::TempDir::new().expect("folder");
    let (title, writes) = title(folder.path());
    title.update(2, &genre("Horror")).expect("newer");
    assert_eq!(
        title.update(1, &genre("Mystery")).expect("older"),
        UpdateReply::Unchanged
    );
    publish(&title, &folder.path().join("staged.m4b"));
    assert_eq!(writes.lock().expect("writes")[0].1, genre("Horror"));
}

#[test]
fn an_edit_accepted_during_publication_reaches_the_published_file() {
    let folder = tempfile::TempDir::new().expect("folder");
    let (title, writes) = title(folder.path());
    let path = title.plan.requested.clone();
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");

    title
        .publish(&folder.path().join("staged.m4b"), &path, &mut || {
            std::fs::write(&path, b"audiobook").expect("publish");
            title.update(1, &genre("Mystery")).expect("update");
            Ok(published_at(&path))
        })
        .expect("published");

    let writes = writes.lock().expect("writes");
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, path);
}

#[test]
fn a_naming_edit_moves_an_unpublished_output_and_only_retags_a_published_one() {
    let folder = tempfile::TempDir::new().expect("folder");
    let (title, writes) = title(folder.path());
    let renamed = MetadataIntentPatch {
        title: set("Beta"),
        ..MetadataIntentPatch::default()
    };

    let UpdateReply::MovesOutput { from, to } = title.update(1, &renamed).expect("update") else {
        panic!("an unpublished output moves");
    };
    assert_eq!(from, title.plan.requested);
    assert_ne!(to, from);
    assert!(title.update_state().is_none(), "nothing from it is applied");

    let published = publish(&title, &folder.path().join("staged.m4b"));
    assert!(writes.lock().expect("writes").is_empty());
    assert_eq!(
        title.update(2, &renamed).expect("update"),
        UpdateReply::Accepted {
            write: TagWrite::Written,
            elsewhere: true
        }
    );
    assert_eq!(writes.lock().expect("writes")[0].0, published);
}

#[test]
fn a_published_file_changed_by_someone_else_is_not_written_and_the_next_save_retries() {
    let folder = tempfile::TempDir::new().expect("folder");
    let (title, writes) = title(folder.path());
    let published = publish(&title, &folder.path().join("staged.m4b"));
    std::fs::write(&published, b"replaced by another program").expect("replace");

    title.update(1, &genre("Mystery")).expect("update");
    assert!(writes.lock().expect("writes").is_empty());
    assert!(matches!(
        title.update_state().map(|update| update.status),
        Some(OutputUpdateStatus::Failed { .. })
    ));

    assert!(matches!(
        title.update(2, &genre("Mystery")).expect("update"),
        UpdateReply::Accepted {
            write: TagWrite::Failed(_),
            ..
        }
    ));
}

#[test]
fn a_cover_clear_is_written_even_when_the_planned_tags_already_lack_a_cover() {
    let folder = tempfile::TempDir::new().expect("folder");
    let (title, writes) = title(folder.path());
    let clear = MetadataIntentPatch {
        cover_art: Some(PatchOp::Clear),
        ..MetadataIntentPatch::default()
    };
    title.update(1, &clear).expect("update");
    publish(&title, &folder.path().join("staged.m4b"));
    assert_eq!(
        writes.lock().expect("writes")[0].1.cover_art,
        Some(PatchOp::Clear)
    );

    title
        .update(2, &MetadataIntentPatch::default())
        .expect("update");
    assert!(matches!(
        &writes.lock().expect("writes")[1].1.cover_art,
        Some(PatchOp::Set(bytes)) if !bytes.is_empty()
    ));
}

#[tokio::test]
async fn a_title_ending_without_an_output_drops_its_waiting_edit() {
    let folder = tempfile::TempDir::new().expect("folder");
    let (title, writes) = title(folder.path());
    title.update(1, &genre("Mystery")).expect("update");

    title.end();

    assert!(!title.settled().await);
    assert_eq!(
        title.update_state().map(|update| update.status),
        Some(OutputUpdateStatus::NotApplied)
    );
    assert_eq!(
        title.update(2, &genre("Horror")).expect("update"),
        UpdateReply::NoOutput
    );
    assert!(writes.lock().expect("writes").is_empty());
}

#[test]
fn keeping_the_location_publishes_the_latest_tags_at_the_original_path() {
    let folder = tempfile::TempDir::new().expect("folder");
    let (title, writes) = title(folder.path());
    let old = MetadataIntentPatch {
        title: set("Beta"),
        genre: set("Mystery"),
        ..Default::default()
    };
    let latest = MetadataIntentPatch {
        title: set("Gamma"),
        genre: set("Horror"),
        ..Default::default()
    };
    title.update(1, &old).expect("first offer");
    title.update(2, &latest).expect("latest offer");
    assert!(
        title.keep_location(1).is_err(),
        "an old offer cannot select old tags"
    );
    assert_eq!(
        title.keep_location(2).expect("keep pending path"),
        TagWrite::Queued
    );
    let staged = folder.path().join("staged.m4b");
    let published = publish(&title, &staged);
    assert_eq!(published, title.plan.requested);
    let written = writes.lock().expect("writes");
    assert_eq!(written[0].0, staged);
    assert_eq!(written[0].1.title, set("Gamma"));
    assert_eq!(written[0].1.genre, set("Horror"));
}

#[test]
fn keeping_the_location_after_publication_writes_tags_to_the_published_file() {
    let folder = tempfile::TempDir::new().expect("folder");
    let (title, writes) = title(folder.path());
    let moved = MetadataIntentPatch {
        title: set("Gamma"),
        genre: set("Horror"),
        ..Default::default()
    };
    assert!(matches!(
        title.update(1, &moved).expect("offer"),
        UpdateReply::MovesOutput { .. }
    ));
    let staged = folder.path().join("staged.m4b");
    let published = publish(&title, &staged);
    assert_eq!(
        title.keep_location(1).expect("keep after publish"),
        TagWrite::Written
    );
    let written = writes.lock().expect("writes");
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].0, published);
    assert_eq!(written[0].1.title, set("Gamma"));
    assert_eq!(written[0].1.genre, set("Horror"));
}

#[tokio::test]
async fn unreadable_publication_identity_still_settles_as_published_and_refuses_unsafe_tags() {
    let folder = tempfile::TempDir::new().expect("folder");
    let (title, writes) = title(folder.path());
    let missing = folder.path().join("published-but-no-longer-readable.m4b");
    title
        .publish(&folder.path().join("staged.m4b"), &missing, &mut || {
            Ok(published_at(&missing))
        })
        .expect("publication succeeded");
    assert!(title.settled().await, "publication cannot remain pending");
    assert!(matches!(
        title.update(1, &genre("Mystery")).expect("accept"),
        UpdateReply::Accepted {
            write: TagWrite::Failed(_),
            ..
        }
    ));
    assert!(writes.lock().expect("writes").is_empty());
    assert!(matches!(
        title.update_state().map(|update| update.status),
        Some(OutputUpdateStatus::Failed { .. })
    ));
}

#[test]
fn overlapping_saves_report_only_their_own_tag_result() {
    use std::sync::mpsc::channel;
    use std::time::Duration;
    let timeout = Duration::from_secs(5);
    for (keep, fail_newer) in [(false, true), (false, false), (true, true)] {
        let folder = tempfile::TempDir::new().expect("folder");
        let plan = title(folder.path()).0.plan.clone();
        let (started, writing) = channel();
        let (release, wait) = channel();
        let wait = Mutex::new(wait);
        let title = TitleOutput::with_writer(
            plan,
            Box::new(move |_, patch| {
                let first = patch.genre == set("Mystery");
                if first {
                    started.send(()).expect("signal first write");
                    wait.lock()
                        .expect("writer lock")
                        .recv_timeout(timeout)
                        .expect("release first write");
                }
                if first != fail_newer {
                    return Err(MediaError::InvalidInput("write refused".into()));
                }
                Ok(())
            }),
        )
        .expect("title output");
        let mut old = genre("Mystery");
        if keep {
            old.title = set("Beta");
            assert!(matches!(
                title.update(1, &old).expect("move offer"),
                UpdateReply::MovesOutput { .. }
            ));
        }
        publish(&title, &folder.path().join("staged.m4b"));
        let (queued, accepted) = channel();
        title.on_change(Box::new(move |update| {
            if matches!(
                update,
                Some(OutputUpdate {
                    revision: 2,
                    status: OutputUpdateStatus::Waiting
                })
            ) {
                queued.send(()).expect("signal second edit");
            }
        }));
        std::thread::scope(|scope| {
            let first = scope.spawn(|| {
                if keep {
                    return title.keep_location(1).expect("keep location");
                }
                let UpdateReply::Accepted { write, .. } =
                    title.update(1, &old).expect("first update")
                else {
                    panic!("first edit refused")
                };
                write
            });
            writing.recv_timeout(timeout).expect("first write started");
            let second = scope.spawn(|| title.update(2, &genre("Horror")).expect("second update"));
            accepted
                .recv_timeout(timeout)
                .expect("second edit accepted");
            release.send(()).expect("release first write");
            assert_eq!(first.join().expect("first reply"), TagWrite::Superseded);
            let UpdateReply::Accepted { write, .. } = second.join().expect("second reply") else {
                panic!("second edit refused")
            };
            if fail_newer {
                assert!(
                    matches!(write, TagWrite::Failed(reason) if reason.contains("write refused"))
                );
            } else {
                assert_eq!(write, TagWrite::Written);
            }
        });
    }
}
