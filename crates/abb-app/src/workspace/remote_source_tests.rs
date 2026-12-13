use std::cell::Cell;
use std::rc::Rc;

use abb_engine::app_settings::AcquisitionLane;
use abb_engine::remote_source::{
    ProviderId, ReleaseGrabSnapshot, ReleaseGrabStatus, RemoteAccountStatus, RemoteLibrarySnapshot,
    RemoteRelease, RemoteReleaseCategory, RemoteReleaseProtocol, RemoteSourceAccountState,
    RemoteTitle, RemoteTitleAvailability, RemoteTitleAvailabilityStatus,
};
use gpui::{AppContext, Entity, TestAppContext, VisualTestContext};

use super::format::{
    format_progress_bytes, format_progress_title, format_release_size_bytes, grab_button_label,
};
use super::model::{
    hidden_release_selection_count, selected_title_summary, visible_releases, visible_titles,
    ReleaseSort, TitleFilter,
};
use super::RemoteSourceModal;
use crate::store::offer;
use crate::test_support::{click, rig, settle_view, shows, Rig};
use crate::ui::cover_cache::CoverCache;
use crate::ui::cover_cache::CoverEntry;

fn open_modal_window(
    rig: &Rig,
    cx: &mut TestAppContext,
) -> (
    Entity<RemoteSourceModal>,
    Rc<Cell<usize>>,
    VisualTestContext,
) {
    cx.update(|cx| {
        gpui_base::init(cx);
        crate::shell::bind_keys(cx);
    });
    let link = rig.link.clone();
    let settings_opened = Rc::new(Cell::new(0));
    let opened = Rc::clone(&settings_opened);
    let window = cx.add_window(move |window, cx| {
        let covers = cx.new(|_| CoverCache::new(link.clone()));
        RemoteSourceModal::new(
            link,
            covers,
            move |_, _| opened.set(opened.get() + 1),
            window,
            cx,
        )
    });
    let view = window.root(cx).expect("remote source modal");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (view, settings_opened, cx)
}

fn open_lane(
    view: &Entity<RemoteSourceModal>,
    lane: Option<AcquisitionLane>,
    rig: &Rig,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        view.update(cx, |modal, cx| modal.open(lane, window, cx));
    });
    settle_view(rig, cx);
}

#[gpui::test]
async fn modal_opens_on_audible_and_closes_via_escape_and_close_button(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (view, _, mut cx) = open_modal_window(&rig, cx);

    assert!(!cx.read(|cx| view.read(cx).is_open()));
    assert!(!shows(&mut cx, "remote-source-modal"));

    open_lane(&view, Some(AcquisitionLane::Audible), &rig, &mut cx);
    assert!(cx.read(|cx| view.read(cx).is_open()));
    assert!(shows(&mut cx, "remote-source-modal"));
    assert!(shows(&mut cx, "remote-audible-connect"));

    cx.simulate_keystrokes("escape");
    settle_view(&rig, &mut cx);
    assert!(!cx.read(|cx| view.read(cx).is_open()));
    assert!(!shows(&mut cx, "remote-source-modal"));

    open_lane(&view, Some(AcquisitionLane::Audible), &rig, &mut cx);
    assert!(shows(&mut cx, "remote-source-close"));

    click(&rig, &mut cx, "remote-source-close");
    assert!(!cx.read(|cx| view.read(cx).is_open()));
    assert!(!shows(&mut cx, "remote-source-modal"));
}

#[gpui::test]
async fn unconfigured_indexer_lane_shows_open_settings_and_fires_callback(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (view, settings_opened, mut cx) = open_modal_window(&rig, cx);

    open_lane(&view, Some(AcquisitionLane::Audible), &rig, &mut cx);
    assert!(shows(&mut cx, "dropdown-remote-source-provider"));

    click(&rig, &mut cx, "dropdown-remote-source-provider");
    assert!(shows(&mut cx, "dropdown-remote-source-provider-option-1"));
    click(&rig, &mut cx, "dropdown-remote-source-provider-option-1");

    assert!(shows(&mut cx, "remote-open-settings"));
    click(&rig, &mut cx, "remote-open-settings");

    assert!(!cx.read(|cx| view.read(cx).is_open()));
    assert!(!shows(&mut cx, "remote-source-modal"));
    assert_eq!(settings_opened.get(), 1);
}

fn sample_title(
    id: &str,
    title: &str,
    author: &str,
    narrator: &str,
    pdf: bool,
    ok: bool,
) -> RemoteTitle {
    RemoteTitle {
        title_id: id.into(),
        title: title.into(),
        authors: vec![author.into()],
        narrators: vec![narrator.into()],
        cover: None,
        supplemental_pdf_available: pdf,
        availability: RemoteTitleAvailability {
            status: if ok {
                RemoteTitleAvailabilityStatus::Available
            } else {
                RemoteTitleAvailabilityStatus::Revoked
            },
            acquirable: ok,
            label: if ok { "Available" } else { "Unavailable" }.into(),
            detail: None,
        },
    }
}

fn sample_release(
    key: &str,
    title: &str,
    indexer: &str,
    protocol: RemoteReleaseProtocol,
    size_mb: u64,
    seeders: Option<u32>,
) -> RemoteRelease {
    RemoteRelease {
        key: key.into(),
        guid: format!("guid-{key}"),
        indexer_id: 1_i64.try_into().expect("js safe"),
        title: title.into(),
        indexer: indexer.into(),
        detail_url: None,
        size_bytes: (size_mb * 1024 * 1024).try_into().expect("js safe"),
        protocol,
        seeders,
        categories: vec![RemoteReleaseCategory {
            id: 3030,
            name: "Audio".into(),
        }],
    }
}

#[test]
fn title_filtering_and_summary_cover_query_pdf_and_availability() {
    let titles = vec![
        sample_title("1", "Dune", "Frank Herbert", "Scott Brick", true, true),
        sample_title(
            "2",
            "Project Hail Mary",
            "Andy Weir",
            "Ray Porter",
            false,
            true,
        ),
        sample_title("3", "Old Catalog", "Frank Herbert", "Reader", true, false),
    ];

    let by_narrator = visible_titles(
        &titles,
        TitleFilter {
            query: "porter",
            supplemental_pdf_only: false,
            hide_unavailable: false,
        },
    );
    assert_eq!(by_narrator.len(), 1);
    assert_eq!(by_narrator[0].title_id, "2");

    let pdf_and_available = visible_titles(
        &titles,
        TitleFilter {
            query: "herbert",
            supplemental_pdf_only: true,
            hide_unavailable: true,
        },
    );
    assert_eq!(pdf_and_available.len(), 1);
    assert_eq!(pdf_and_available[0].title_id, "1");

    assert_eq!(
        selected_title_summary(&[], &pdf_and_available),
        "0 selected"
    );
    assert_eq!(
        selected_title_summary(&["1".into()], &pdf_and_available),
        "1 title selected"
    );
    assert_eq!(
        selected_title_summary(&["1".into(), "2".into()], &pdf_and_available),
        "2 titles selected (1 title hidden by filter)"
    );
}

#[test]
fn release_filtering_and_sorting_by_seeders_and_size() {
    let torrent = RemoteReleaseProtocol::Torrent;
    let usenet = RemoteReleaseProtocol::Usenet;
    let releases = vec![
        sample_release("a", "Dune M4B", "AudioBay", torrent.clone(), 400, Some(12)),
        sample_release("b", "Dune MP3", "UsenetHub", usenet, 1500, None),
        sample_release("c", "Foundation", "TrackerOne", torrent, 200, Some(40)),
    ];
    let keys = |sort| -> Vec<&str> {
        visible_releases(&releases, "", sort)
            .into_iter()
            .map(|r| r.key.as_str())
            .collect()
    };
    assert_eq!(keys(ReleaseSort::Seeders), vec!["c", "a", "b"]);
    assert_eq!(keys(ReleaseSort::Size), vec!["b", "a", "c"]);

    let nzb = visible_releases(&releases, "nzb", ReleaseSort::Seeders);
    assert_eq!(nzb.len(), 1);
    assert_eq!(nzb[0].key, "b");
    assert_eq!(
        hidden_release_selection_count(&["a".into(), "b".into()], &nzb),
        1
    );
}

#[test]
fn byte_size_progress_and_grab_labels_match_expected_format() {
    let mb = 1024 * 1024;
    assert_eq!(format_release_size_bytes(0), "Unknown size");
    assert_eq!(format_release_size_bytes(512 * mb), "512.0 MB");
    assert_eq!(format_release_size_bytes(1536 * mb), "1.5 GB");
    assert_eq!(
        format_progress_bytes(Some(10 * mb), Some(20 * mb)).as_deref(),
        Some("10.0 / 20.0 MB")
    );
    assert_eq!(
        format_progress_bytes(Some(10 * mb), None).as_deref(),
        Some("10.0 MB downloaded")
    );
    assert_eq!(format_progress_bytes(None, Some(20 * mb)), None);
    assert_eq!(
        format_progress_title("Downloading audiobook.", Some((1, 2)), Some("Dune"), true),
        "Downloading audiobook: 1/2 - Dune"
    );
    assert_eq!(
        format_progress_title("Downloading audiobook.", None, None, false),
        "Downloading audiobook."
    );
    let snap = |status| ReleaseGrabSnapshot {
        status,
        message: String::new(),
    };
    assert_eq!(grab_button_label(None), "Grab");
    assert_eq!(
        grab_button_label(Some(&snap(ReleaseGrabStatus::Queued))),
        "Queued"
    );
    assert_eq!(
        grab_button_label(Some(&snap(ReleaseGrabStatus::Sending))),
        "Sending…"
    );
    assert_eq!(
        grab_button_label(Some(&snap(ReleaseGrabStatus::Sent))),
        "✓ Sent"
    );
    assert_eq!(
        grab_button_label(Some(&snap(ReleaseGrabStatus::Error))),
        "Retry"
    );
}

#[gpui::test]
async fn a_large_audible_library_renders_and_fetches_covers_only_for_visible_rows(
    cx: &mut TestAppContext,
) {
    let rig = rig(cx);
    let (view, _, mut cx) = open_modal_window(&rig, cx);
    open_lane(&view, Some(AcquisitionLane::Audible), &rig, &mut cx);
    cx.update(|_, cx| {
        let parts = &rig.link.parts;
        let mut remote = parts.remote.read(cx).value.clone();
        remote.revision += 1_000;
        remote.lane = ProviderId::Audible;
        remote.account = Some(RemoteSourceAccountState {
            provider_id: ProviderId::Audible,
            status: RemoteAccountStatus::Connected,
            message: None,
        });
        offer(&parts.remote, remote, cx);
        let titles = (0..270)
            .map(|index| {
                let mut title = sample_title(
                    &format!("t{index}"),
                    &format!("Title {index}"),
                    "Author",
                    "Narrator",
                    false,
                    true,
                );
                title.cover = Some(format!("elsewhere/{index}/cover"));
                title
            })
            .collect();
        let revision = parts.remote_library.read(cx).value.revision + 1_000;
        offer(
            &parts.remote_library,
            RemoteLibrarySnapshot {
                revision,
                titles,
                diagnostics: Vec::new(),
            },
            cx,
        );
    });
    settle_view(&rig, &mut cx);
    assert!(shows(&mut cx, "remote-title-list"));
    assert!(shows(&mut cx, "remote-title-row"));

    let covers = cx.read(|cx| view.read(cx).covers.clone());
    let requested = cx.read(|cx| covers.read(cx).len());
    assert!(
        (1..=24).contains(&requested),
        "only visible rows fetch covers, but {requested} did"
    );
    for _ in 0..50 {
        settle_view(&rig, &mut cx);
        if cx.read(|cx| covers.read(cx).loading_count()) == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    settle_view(&rig, &mut cx);
    cx.read(|cx| {
        let covers = covers.read(cx);
        assert_eq!(covers.loading_count(), 0);
        assert_eq!(covers.len(), requested);
        assert_eq!(covers.entry("elsewhere/0/cover"), Some(&CoverEntry::Absent));
    });
}
