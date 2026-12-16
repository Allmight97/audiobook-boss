use abb_engine::session::{MetadataStatus, SessionIntent, SubmissionStatus, SubmitRefusal};
use abb_engine::work_runtime::{
    ActiveStatus, ChildCounts, OperationId, OperationSnapshot, OperationState, ProgressSnapshot,
    WorkOperationsSnapshot, WorkProgressStage,
};
use abb_engine::{AppError, AppErrorEnvelope};
use gpui::TestAppContext;

use crate::store::offer;
use crate::test_support::{click, open_workspace, press, primary, rig, settle_view, shows};

fn operation(id: &str, percentage: f32) -> OperationSnapshot {
    OperationSnapshot {
        operation_id: OperationId(id.to_string()),
        sequence: 1,
        revision: 1,
        kind: Default::default(),
        state: OperationState::Active {
            status: ActiveStatus::Running,
            started_at_ms: Some(1),
        },
        title: format!("Export {id}"),
        cancellable: true,
        progress: ProgressSnapshot {
            stage: WorkProgressStage::Converting,
            percentage,
            message: String::new(),
            eta_seconds: None,
        },
        children: Vec::new(),
        counts: ChildCounts::default(),
        log_tail: Vec::new(),
    }
}

fn work(operations: Vec<OperationSnapshot>) -> WorkOperationsSnapshot {
    WorkOperationsSnapshot {
        revision: u64::MAX,
        order: operations
            .iter()
            .map(|op| op.operation_id.clone())
            .collect(),
        operations,
        concurrency_locked: false,
    }
}

#[gpui::test]
fn an_empty_session_invites_an_import_and_offers_no_encode(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_workspace(&rig, cx);
    for shown in [
        "left-column",
        "empty-list",
        "encode-disabled",
        "group-disabled",
        "file-inspector",
        "inspector-context",
        "metadata-section",
        "output-section",
        "work-center",
    ] {
        assert!(shows(&mut cx, shown), "{shown} is missing");
    }
    for absent in [
        "title-row",
        "input-notice",
        "work-row",
        "refusal-banner",
        "quit-reminder",
        "settings-notice",
        "collision-dialog",
        "selection-audio",
    ] {
        assert!(
            !shows(&mut cx, absent),
            "{absent} shows in an empty session"
        );
    }
}

#[gpui::test]
fn a_refusal_shows_until_dismissed_and_a_quit_press_reminds(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_workspace(&rig, cx);
    cx.update(|_, cx| {
        rig.link
            .refuse("That change couldn't be applied.".into(), cx)
    });
    assert!(shows(&mut cx, "refusal-banner"));
    click(&rig, &mut cx, "dismiss-refusal");
    assert!(!shows(&mut cx, "refusal-banner"));
    cx.update(|_, cx| crate::store::remind_of_quit(&rig.link.notices, 1500, cx));
    assert!(shows(&mut cx, "quit-reminder"));
}

#[gpui::test]
fn an_active_operation_shows_its_progress_and_cancel(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_workspace(&rig, cx);
    cx.update(|_, cx| offer(&rig.link.work, work(vec![operation("a", 25.0)]), cx));
    assert!(shows(&mut cx, "work-row"));
    assert!(shows(&mut cx, "cancel-work"));
    let track = cx.debug_bounds("progress-track").expect("a progress track");
    let fill = cx.debug_bounds("progress-fill").expect("a progress fill");
    let ratio = f32::from(fill.size.width) / f32::from(track.size.width);
    assert!(
        (ratio - 0.25).abs() < 0.01,
        "the fill covers {ratio} of the track"
    );
}

#[gpui::test]
fn a_failed_settings_save_offers_retry_until_settings_open(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (view, mut cx) = open_workspace(&rig, cx);
    let mut snapshot = cx.read(|cx| rig.link.settings.read(cx).value.clone());
    snapshot.revision = u64::MAX;
    snapshot.status = abb_engine::app_settings::SettingsStatus::SaveFailed(AppErrorEnvelope::from(
        AppError::General("The disk is full.".into()),
    ));
    cx.update(|_, cx| offer(&rig.link.settings, snapshot, cx));
    assert!(shows(&mut cx, "settings-notice"));
    assert!(shows(&mut cx, "retry-settings-save"));

    cx.simulate_keystrokes(&primary(","));
    assert!(cx.read(|cx| view.read(cx).settings_modal.read(cx).is_open()));
    assert!(!shows(&mut cx, "settings-notice"));
    cx.simulate_keystrokes(&primary(","));
    assert!(shows(&mut cx, "settings-notice"));
}

#[gpui::test]
fn save_shortcut_sends_save_to_the_engine(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let (_view, mut cx) = open_workspace(&rig, cx);
    let imported = rig.import(&[book]);
    cx.update(|_, cx| rig.link.apply_reply(imported, cx));
    click(&rig, &mut cx, "title-row-0");

    cx.simulate_keystrokes(&primary("s"));
    settle_view(&rig, &mut cx);
    let status = cx.read(|cx| rig.link.parts.metadata.read(cx).value.status.clone());
    assert_eq!(status, Some(MetadataStatus::NoPendingChanges));
}

#[gpui::test]
fn a_disabled_start_button_submits_nothing(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_workspace(&rig, cx);
    click(&rig, &mut cx, "encode-disabled");
    let status = cx.read(|cx| rig.link.parts.output.read(cx).value.submission.clone());
    assert_eq!(status, None);
    assert!(!shows(&mut cx, "submission-status"));
}

#[gpui::test]
fn encode_without_an_output_folder_shows_the_submission_refusal(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let (_view, mut cx) = open_workspace(&rig, cx);
    let imported = rig.import(&[book]);
    cx.update(|_, cx| rig.link.apply_reply(imported, cx));
    assert!(!shows(&mut cx, "submission-status"));
    click(&rig, &mut cx, "encode-enabled");
    let status = cx.read(|cx| rig.link.parts.output.read(cx).value.submission.clone());
    assert_eq!(
        status,
        Some(SubmissionStatus::Refused {
            reason: SubmitRefusal::NoOutputDirectory,
        })
    );
    assert!(shows(&mut cx, "submission-status"));
}

#[gpui::test]
async fn an_existing_output_opens_the_collision_dialog_and_escape_cancels_it(
    cx: &mut TestAppContext,
) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let out_dir = rig.folder.path().join("out");
    std::fs::create_dir_all(&out_dir).expect("output dir");
    let (view, mut cx) = open_workspace(&rig, cx);
    let imported = rig.import(&[book]);
    cx.update(|_, cx| rig.link.apply_reply(imported, cx));
    let directory = out_dir.to_string_lossy().into_owned();
    cx.update(|_, cx| {
        rig.link
            .dispatch_session(SessionIntent::SetOutputDirectory { directory }, cx)
    })
    .await;
    for _ in 0..2 {
        cx.update(|_, cx| rig.link.dispatch_session(SessionIntent::Submit, cx))
            .await;
        settle_view(&rig, &mut cx);
    }

    assert!(shows(&mut cx, "collision-dialog"));
    assert!(shows(&mut cx, "collision-item"));
    assert!(shows(&mut cx, "collision-overwrite"));
    assert!(shows(&mut cx, "collision-skip"));
    cx.simulate_keystrokes("escape");
    settle_view(&rig, &mut cx);
    assert!(!shows(&mut cx, "collision-dialog"));
    let review = cx.read(|cx| {
        rig.link
            .parts
            .output
            .read(cx)
            .value
            .collision_review
            .clone()
    });
    assert_eq!(review, None);
    cx.simulate_keystrokes(&primary(","));
    assert!(cx.read(|cx| view.read(cx).settings_modal.read(cx).is_open()));
}

#[gpui::test]
fn workspace_opens_and_closes_settings_remote_and_lookup_modals(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let (_view, mut cx) = open_workspace(&rig, cx);
    let imported = rig.import(&[book]);
    cx.update(|_, cx| rig.link.apply_reply(imported, cx));

    click(&rig, &mut cx, "open-settings");
    assert!(shows(&mut cx, "app-settings-modal"));
    click(&rig, &mut cx, "app-settings-close");
    assert!(!shows(&mut cx, "app-settings-modal"));

    click(&rig, &mut cx, "open-remote-source");
    assert!(shows(&mut cx, "remote-source-modal"));
    click(&rig, &mut cx, "remote-source-close");
    assert!(!shows(&mut cx, "remote-source-modal"));

    click(&rig, &mut cx, "add-split-caret");
    assert!(shows(&mut cx, "add-split-dropdown"));
    assert!(shows(&mut cx, "add-folder"));
    assert!(shows(&mut cx, "add-files"));

    click(&rig, &mut cx, "import-split-caret");
    assert!(!shows(&mut cx, "add-split-dropdown"));
    assert!(shows(&mut cx, "import-split-dropdown"));
    click(&rig, &mut cx, "import-lane-indexer");
    assert!(!shows(&mut cx, "import-split-dropdown"));
    assert!(shows(&mut cx, "remote-source-modal"));
    assert_eq!(
        cx.read(|cx| rig.link.parts.remote.read(cx).value.lane),
        abb_engine::remote_source::ProviderId::Indexer
    );
    click(&rig, &mut cx, "remote-source-close");
    assert!(!shows(&mut cx, "remote-source-modal"));

    click(&rig, &mut cx, "title-row-0");
    click(&rig, &mut cx, "metadata-lookup");
    assert!(shows(&mut cx, "metadata-lookup-modal"));
    click(&rig, &mut cx, "metadata-lookup-close");
    assert!(!shows(&mut cx, "metadata-lookup-modal"));
}

#[gpui::test]
fn restart_prompt_opens_modal_with_restart_and_keep_actions(cx: &mut TestAppContext) {
    use crate::store::offer;
    use abb_engine::session::RestartOffer;
    use abb_engine::work_runtime::OperationId;

    let rig = rig(cx);
    let (_view, mut cx) = open_workspace(&rig, cx);
    let mut output = cx.read(|cx| rig.link.parts.output.read(cx).value.clone());
    output.revision += 1;
    output.restart_prompt = Some(RestartOffer {
        title_id: "t1".into(),
        operation_id: OperationId("op-1".into()),
        revision: 3,
        from: "/out/Old.m4b".into(),
        to: "/out/New.m4b".into(),
    });
    cx.update(|_, cx| offer(&rig.link.parts.output, output, cx));
    assert!(shows(&mut cx, "restart-dialog-accept"));
    assert!(shows(&mut cx, "restart-dialog-keep"));
}

#[gpui::test]
fn the_import_menu_opens_and_picks_a_lane_by_keyboard(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_workspace(&rig, cx);
    let mut opened = false;
    for _ in 0..60 {
        press(&mut cx, "tab");
        press(&mut cx, "down");
        settle_view(&rig, &mut cx);
        if shows(&mut cx, "import-split-dropdown") {
            opened = true;
            break;
        }
        press(&mut cx, "escape");
        settle_view(&rig, &mut cx);
    }
    assert!(opened, "the keyboard never opened the import menu");
    press(&mut cx, "down");
    press(&mut cx, "enter");
    settle_view(&rig, &mut cx);
    assert!(!shows(&mut cx, "import-split-dropdown"));
    assert!(shows(&mut cx, "remote-source-modal"));
    assert_eq!(
        cx.read(|cx| rig.link.parts.remote.read(cx).value.lane),
        abb_engine::remote_source::ProviderId::Indexer
    );
}

#[gpui::test]
fn escape_closes_each_modal(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let (_view, mut cx) = open_workspace(&rig, cx);
    let imported = rig.import(&[book]);
    cx.update(|_, cx| rig.link.apply_reply(imported, cx));
    click(&rig, &mut cx, "title-row-0");

    for (opener, modal) in [
        ("open-settings", "app-settings-modal"),
        ("open-remote-source", "remote-source-modal"),
        ("metadata-lookup", "metadata-lookup-modal"),
    ] {
        click(&rig, &mut cx, opener);
        assert!(shows(&mut cx, modal), "{opener} opens {modal}");
        press(&mut cx, "escape");
        settle_view(&rig, &mut cx);
        assert!(!shows(&mut cx, modal), "Escape closes {modal}");
    }
}

#[gpui::test]
fn closing_a_modal_returns_focus_to_the_control_that_opened_it(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_workspace(&rig, cx);
    let mut opened = false;
    for _ in 0..60 {
        press(&mut cx, "tab");
        press(&mut cx, "space");
        settle_view(&rig, &mut cx);
        if shows(&mut cx, "app-settings-modal") {
            opened = true;
            break;
        }
        press(&mut cx, "escape");
        settle_view(&rig, &mut cx);
    }
    assert!(opened, "the keyboard never opened settings");
    press(&mut cx, "escape");
    settle_view(&rig, &mut cx);
    assert!(!shows(&mut cx, "app-settings-modal"));
    press(&mut cx, "space");
    settle_view(&rig, &mut cx);
    assert!(
        shows(&mut cx, "app-settings-modal"),
        "Space on the returned focus reopens settings"
    );
}

#[gpui::test]
fn split_menus_hang_from_the_whole_button(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_workspace(&rig, cx);
    click(&rig, &mut cx, "add-split-caret");
    let main = cx.debug_bounds("add-local").expect("add button");
    let caret = cx.debug_bounds("add-split-caret").expect("add caret");
    let menu = cx.debug_bounds("add-split-dropdown").expect("add menu");
    assert_eq!(
        caret.size.height, main.size.height,
        "the caret fills the pill"
    );
    assert!(
        (menu.left() - main.left()).abs() <= gpui::px(1.0),
        "menu {menu:?} starts at the button's left edge {main:?}"
    );
    assert!(
        menu.top() >= main.bottom(),
        "menu {menu:?} opens below {main:?}"
    );
    let last = cx.debug_bounds("add-files").expect("last option");
    assert!(
        last.bottom() < menu.bottom(),
        "two options fit without scrolling: last {last:?} in menu {menu:?}"
    );
    cx.simulate_event(gpui::ScrollEvent {
        position: menu.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-200.0))),
        ..Default::default()
    });
    settle_view(&rig, &mut cx);
    assert_eq!(
        cx.debug_bounds("add-files"),
        Some(last),
        "a menu whose options fit does not scroll"
    );
}
