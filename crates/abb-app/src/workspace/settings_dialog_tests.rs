use std::cell::Cell;
use std::rc::Rc;

use abb_engine::app_settings::{AcquisitionLane, StartupBehavior};
use abb_engine::audio::{AacDecoder, AudioIntent};
use abb_engine::{AppError, AppErrorEnvelope};
use gpui::{
    div, point, prelude::*, px, size, AppContext, Context, Entity, Focusable, Modifiers, Render,
    TestAppContext, VisualTestContext, Window,
};

use super::AppSettingsModal;
use crate::link::SessionLink;
use crate::store::offer;
use crate::test_support::{click, rig, settle_view, shows, Rig};

struct Harness {
    modal: Entity<AppSettingsModal>,
}

impl Harness {
    fn new(
        link: SessionLink,
        close_count: Rc<Cell<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let holder = cx.entity().downgrade();
        let modal = cx.new(|cx| {
            AppSettingsModal::new(
                link,
                move |window, cx| {
                    close_count.set(close_count.get() + 1);
                    if let Some(harness) = holder.upgrade() {
                        harness.update(cx, |harness, cx| {
                            harness.modal.update(cx, |modal, cx| {
                                modal.set_open(false, window, cx);
                            });
                        });
                    }
                },
                window,
                cx,
            )
        });
        Self { modal }
    }
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().relative().size_full().child(self.modal.clone())
    }
}

fn open_harness(
    rig: &Rig,
    cx: &mut TestAppContext,
) -> (Entity<AppSettingsModal>, Rc<Cell<usize>>, VisualTestContext) {
    cx.update(|cx| {
        gpui_base::init(cx);
        crate::shell::bind_keys(cx);
    });
    let close_count = Rc::new(Cell::new(0));
    let count = Rc::clone(&close_count);
    let link = rig.link.clone();
    let window = cx.open_window(size(px(900.0), px(2200.0)), move |window, cx| {
        Harness::new(link, count, window, cx)
    });
    let modal = window
        .read_with(cx, |harness, _| harness.modal.clone())
        .expect("settings modal entity");
    let visual = VisualTestContext::from_window(window.into(), cx);
    visual.run_until_parked();
    (modal, close_count, visual)
}

fn open_modal(modal: &Entity<AppSettingsModal>, rig: &Rig, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        modal.update(cx, |modal, cx| modal.set_open(true, window, cx));
    });
    settle_view(rig, cx);
}

#[gpui::test]
fn opens_closes_and_toggles_power_and_quitting(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (modal, close_count, mut cx) = open_harness(&rig, cx);

    assert!(!cx.read(|cx| modal.read(cx).is_open()));
    assert!(!shows(&mut cx, "app-settings-modal"));

    open_modal(&modal, &rig, &mut cx);
    assert!(cx.read(|cx| modal.read(cx).is_open()));
    assert!(shows(&mut cx, "app-settings-modal"));

    assert!(cx.read(|cx| rig
        .link
        .settings
        .read(cx)
        .value
        .settings
        .keep_awake_while_working));
    assert!(cx.read(|cx| rig.link.settings.read(cx).value.settings.press_quit_twice));

    click(&rig, &mut cx, "app-settings-keep-awake");
    assert!(!cx.read(|cx| rig
        .link
        .settings
        .read(cx)
        .value
        .settings
        .keep_awake_while_working));

    click(&rig, &mut cx, "app-settings-press-quit-twice");
    assert!(!cx.read(|cx| rig.link.settings.read(cx).value.settings.press_quit_twice));

    click(&rig, &mut cx, "app-settings-indexer-help-toggle");
    assert!(shows(&mut cx, "app-settings-indexer-help"));
    cx.simulate_keystrokes("escape");
    settle_view(&rig, &mut cx);
    assert!(!shows(&mut cx, "app-settings-indexer-help"));
    assert!(shows(&mut cx, "app-settings-modal"));
    assert_eq!(close_count.get(), 0);

    click(&rig, &mut cx, "app-settings-close");
    assert_eq!(close_count.get(), 1);
    assert!(!cx.read(|cx| modal.read(cx).is_open()));
    assert!(!shows(&mut cx, "app-settings-modal"));
}

#[gpui::test]
fn switching_aac_decoder_and_default_lane_updates_settings(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (modal, _, mut cx) = open_harness(&rig, cx);
    open_modal(&modal, &rig, &mut cx);

    assert_eq!(
        cx.read(|cx| rig.link.settings.read(cx).value.settings.aac_decoder),
        AacDecoder::Auto
    );
    click(&rig, &mut cx, "app-settings-aac-decoder-faad");
    assert_eq!(
        cx.read(|cx| rig.link.settings.read(cx).value.settings.aac_decoder),
        AacDecoder::Faad
    );

    assert_eq!(
        cx.read(|cx| rig
            .link
            .settings
            .read(cx)
            .value
            .settings
            .default_acquisition_lane),
        AcquisitionLane::Audible
    );
    click(&rig, &mut cx, "app-settings-default-lane-indexer");
    assert_eq!(
        cx.read(|cx| rig
            .link
            .settings
            .read(cx)
            .value
            .settings
            .default_acquisition_lane),
        AcquisitionLane::Indexer
    );
}

#[gpui::test]
fn pinning_defaults_enables_pinned_startup_and_reset_restores_defaults(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (modal, _, mut cx) = open_harness(&rig, cx);
    open_modal(&modal, &rig, &mut cx);

    assert!(shows(&mut cx, "app-settings-no-pin"));
    click(&rig, &mut cx, "app-settings-startup-pinned");
    assert_eq!(
        cx.read(|cx| rig.link.settings.read(cx).value.settings.startup_behavior),
        StartupBehavior::RememberLastState
    );

    click(&rig, &mut cx, "app-settings-aac-decoder-faad");
    click(&rig, &mut cx, "app-settings-pin-defaults");
    assert!(!shows(&mut cx, "app-settings-no-pin"));
    assert!(cx.read(|cx| rig
        .link
        .settings
        .read(cx)
        .value
        .settings
        .pinned_defaults
        .is_some()));

    click(&rig, &mut cx, "app-settings-startup-pinned");
    assert_eq!(
        cx.read(|cx| rig.link.settings.read(cx).value.settings.startup_behavior),
        StartupBehavior::PinnedDefaults
    );

    click(&rig, &mut cx, "app-settings-reset");
    assert!(shows(&mut cx, "app-settings-reset-confirm"));
    click(&rig, &mut cx, "app-settings-reset-confirm");

    let settings = cx.read(|cx| rig.link.settings.read(cx).value.settings.clone());
    assert_eq!(settings.aac_decoder, AacDecoder::Auto);
    assert_eq!(
        settings.startup_behavior,
        StartupBehavior::RememberLastState
    );
    assert!(settings.pinned_defaults.is_none());
    assert!(shows(&mut cx, "app-settings-no-pin"));
}

#[gpui::test]
fn indexer_inputs_sync_and_dispatch_remote_intents(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (modal, _, mut cx) = open_harness(&rig, cx);
    open_modal(&modal, &rig, &mut cx);

    let url_state = cx.read(|cx| modal.read(cx).indexer_url_field().state().clone());
    cx.update(|window, cx| url_state.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_input("http://prowlarr.local:9696");
    settle_view(&rig, &mut cx);

    let connection = cx.read(|cx| rig.link.parts.remote.read(cx).value.connection.clone());
    assert_eq!(connection.base_url, "http://prowlarr.local:9696");
    assert!(connection.uses_http);
    assert!(shows(&mut cx, "app-settings-indexer-http-warning"));

    click(&rig, &mut cx, "app-settings-indexer-category-3000");
    let connection = cx.read(|cx| rig.link.parts.remote.read(cx).value.connection.clone());
    assert_eq!(connection.category_ids, vec![3030]);

    click(&rig, &mut cx, "app-settings-indexer-category-3030");
    let connection = cx.read(|cx| rig.link.parts.remote.read(cx).value.connection.clone());
    assert_eq!(connection.category_ids, vec![3030]);
    assert!(connection.empty_categories_refused);
    assert!(shows(&mut cx, "indexer-category-required"));

    let key_state = cx.read(|cx| modal.read(cx).indexer_api_key_field().state().clone());
    cx.update(|window, cx| key_state.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_input("secret-api-key-123");
    settle_view(&rig, &mut cx);

    let connection = cx.read(|cx| rig.link.parts.remote.read(cx).value.connection.clone());
    assert!(connection.api_key_entered);
}

#[gpui::test]
fn persistence_notice_shows_retry_and_audio_dropdown_updates_defaults(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (modal, _, mut cx) = open_harness(&rig, cx);
    open_modal(&modal, &rig, &mut cx);

    let mut snapshot = cx.read(|cx| rig.link.settings.read(cx).value.clone());
    snapshot.revision = u64::MAX - 1;
    snapshot.save_error = Some(AppErrorEnvelope::from(AppError::General(
        "The disk is full.".into(),
    )));
    cx.update(|_, cx| offer(&rig.link.settings, snapshot, cx));
    assert!(shows(&mut cx, "app-settings-persistence-notice"));
    assert!(shows(&mut cx, "app-settings-retry-save"));

    click(&rig, &mut cx, "dropdown-settings-audio-intent");
    assert!(shows(&mut cx, "dropdown-settings-audio-intent-option-1"));
    click(&rig, &mut cx, "dropdown-settings-audio-intent-option-1");
    let intent = cx.read(|cx| rig.link.parts.audio.read(cx).value.defaults.choice.intent);
    assert_eq!(intent, AudioIntent::Preserve);
}

#[gpui::test]
fn indexer_help_floats_over_the_form_on_hover_and_pins_on_click(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (modal, close_count, mut cx) = open_harness(&rig, cx);
    open_modal(&modal, &rig, &mut cx);
    let toggle = cx
        .debug_bounds("app-settings-indexer-help-toggle")
        .expect("indexer help toggle");
    let url = cx.debug_bounds("app-settings-indexer-url");
    let away = point(px(4.0), px(4.0));

    cx.simulate_mouse_move(toggle.center(), None, Modifiers::none());
    settle_view(&rig, &mut cx);
    assert!(shows(&mut cx, "app-settings-indexer-help"));
    assert_eq!(cx.debug_bounds("app-settings-indexer-url"), url);

    cx.simulate_mouse_move(away, None, Modifiers::none());
    settle_view(&rig, &mut cx);
    assert!(!shows(&mut cx, "app-settings-indexer-help"));

    click(&rig, &mut cx, "app-settings-indexer-help-toggle");
    cx.simulate_mouse_move(away, None, Modifiers::none());
    settle_view(&rig, &mut cx);
    assert!(shows(&mut cx, "app-settings-indexer-help"));
    assert_eq!(cx.debug_bounds("app-settings-indexer-url"), url);
    let card = cx
        .debug_bounds("app-settings-indexer-help")
        .expect("indexer help card");
    cx.simulate_click(card.center(), Modifiers::none());
    settle_view(&rig, &mut cx);
    assert!(
        shows(&mut cx, "app-settings-indexer-help"),
        "a click inside the pinned help card reached whatever is drawn above it"
    );

    cx.simulate_keystrokes("escape");
    settle_view(&rig, &mut cx);
    assert!(!shows(&mut cx, "app-settings-indexer-help"));
    assert!(shows(&mut cx, "app-settings-modal"));
    assert_eq!(close_count.get(), 0);
}
