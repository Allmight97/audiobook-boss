use std::path::PathBuf;

use abb_engine::metadata_lookup::{MetadataSource, OnlineMetadataResult};
use abb_engine::session::{
    LookupApplyMode, LookupQueuePosition, LookupSnapshot, LookupSource, LookupStatus,
    SelectionModifiers, SessionIntent,
};
use gpui::{AppContext, Entity, Focusable, TestAppContext, VisualTestContext};

use super::MetadataLookupModal;
use crate::test_support::{click, rig, settle_view, shows, Rig};
use crate::ui::cover_cache::CoverCache;
use crate::ui::text_field::TextField;

fn open_with_title(
    name: &str,
    cx: &mut TestAppContext,
) -> (Rig, Entity<MetadataLookupModal>, VisualTestContext) {
    let rig = rig(cx);
    let book = rig.wav(name);
    rig.import(&[book]);
    rig.drain(cx);
    let title_id = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[0]
            .anchor
            .input_id
            .clone()
    });
    let selected = rig.reply(SessionIntent::SelectFile {
        title_id,
        modifiers: SelectionModifiers::default(),
    });
    cx.update(|cx| rig.link.apply_reply(selected, cx));
    cx.update(|cx| {
        gpui_base::init(cx);
        crate::shell::bind_keys(cx);
    });
    let link = rig.link.clone();
    let window = cx.add_window(move |window, cx| {
        let covers = cx.new(|_| CoverCache::new(link.clone()));
        MetadataLookupModal::new(link, covers, window, cx)
    });
    let modal = window.root(cx).expect("metadata lookup modal");
    let visual = VisualTestContext::from_window(window.into(), cx);
    visual.run_until_parked();
    (rig, modal, visual)
}

fn dispatch_open(rig: &Rig, visual: &mut VisualTestContext) {
    let opened = rig.reply(SessionIntent::LookupOpen);
    visual.update(|_, cx| rig.link.apply_reply(opened, cx));
    settle_view(rig, visual);
}

fn replace_input(
    rig: &Rig,
    visual: &mut VisualTestContext,
    modal: &Entity<MetadataLookupModal>,
    field: impl FnOnce(&MetadataLookupModal) -> &TextField,
    text: &str,
) {
    let state = visual.read(|cx| field(modal.read(cx)).state().clone());
    visual.update(|window, cx| {
        state.update(cx, |state, cx| state.set_value("", window, cx));
        state.read(cx).focus_handle(cx).focus(window, cx);
    });
    visual.simulate_input(text);
    settle_view(rig, visual);
}

fn mock_result(title: &str) -> OnlineMetadataResult {
    OnlineMetadataResult {
        source: MetadataSource::Audnexus,
        source_id: "B0001".into(),
        title: title.into(),
        authors: vec!["Frank Herbert".into()],
        narrators: vec!["Scott Brick".into()],
        series: Some("Dune Chronicles".into()),
        series_part: Some("1".into()),
        subseries: None,
        subseries_part: None,
        description: Some("Desert planet.".into()),
        published_date: Some("1965-08-01".into()),
        duration_seconds: Some(75_600),
        cover_url: None,
        cover: None,
        audible_only: Some(false),
    }
}

fn replace_lookup_snapshot(
    rig: &Rig,
    visual: &mut VisualTestContext,
    results: Vec<OnlineMetadataResult>,
    status: Option<LookupStatus>,
) {
    let snapshot = LookupSnapshot {
        revision: 0,
        open: true,
        title_query: "Dune".into(),
        author_query: "Frank Herbert".into(),
        source: LookupSource::Auto,
        apply_mode: LookupApplyMode::Current,
        replace_cover: false,
        status,
        queue_position: Some(LookupQueuePosition {
            index: 0,
            total: 2,
            path: PathBuf::from("/books/dune.m4b"),
            label: "dune.m4b".into(),
        }),
        results,
        is_queue_mode: true,
        has_searched: true,
    };
    visual.update(|_, cx| {
        rig.link.parts.lookup.update(cx, |part, cx| {
            part.value = snapshot;
            cx.notify();
        });
    });
    visual.run_until_parked();
}

#[gpui::test]
fn modal_visibility_escape_and_close_button_work(cx: &mut TestAppContext) {
    let (rig, _modal, mut visual) = open_with_title("dune", cx);
    assert!(!shows(&mut visual, "metadata-lookup-modal"));

    dispatch_open(&rig, &mut visual);
    assert!(shows(&mut visual, "metadata-lookup-modal"));
    assert!(shows(&mut visual, "metadata-lookup-search"));
    assert!(shows(&mut visual, "metadata-lookup-skip"));
    assert!(shows(&mut visual, "metadata-lookup-close"));

    visual.simulate_keystrokes("escape");
    settle_view(&rig, &mut visual);
    assert!(!cx.read(|cx| rig.link.parts.lookup.read(cx).value.open));
    assert!(!shows(&mut visual, "metadata-lookup-modal"));

    dispatch_open(&rig, &mut visual);
    assert!(shows(&mut visual, "metadata-lookup-modal"));
    click(&rig, &mut visual, "metadata-lookup-close");
    assert!(!cx.read(|cx| rig.link.parts.lookup.read(cx).value.open));
    assert!(!shows(&mut visual, "metadata-lookup-modal"));
}

#[gpui::test]
fn editing_queries_and_toggling_controls_updates_lookup_snapshot(cx: &mut TestAppContext) {
    let (rig, modal, mut visual) = open_with_title("initial", cx);
    dispatch_open(&rig, &mut visual);

    replace_input(
        &rig,
        &mut visual,
        &modal,
        MetadataLookupModal::title_query,
        "Project Hail Mary",
    );
    assert_eq!(
        cx.read(|cx| rig.link.parts.lookup.read(cx).value.title_query.clone()),
        "Project Hail Mary"
    );
    replace_input(
        &rig,
        &mut visual,
        &modal,
        MetadataLookupModal::author_query,
        "Andy Weir",
    );
    assert_eq!(
        cx.read(|cx| rig.link.parts.lookup.read(cx).value.author_query.clone()),
        "Andy Weir"
    );

    assert!(!cx.read(|cx| rig.link.parts.lookup.read(cx).value.replace_cover));
    click(&rig, &mut visual, "metadata-lookup-replace-cover");
    assert!(cx.read(|cx| rig.link.parts.lookup.read(cx).value.replace_cover));

    click(&rig, &mut visual, "dropdown-metadata-lookup-source");
    assert!(shows(
        &mut visual,
        "dropdown-metadata-lookup-source-option-1"
    ));
    click(
        &rig,
        &mut visual,
        "dropdown-metadata-lookup-source-option-1",
    );
    assert_eq!(
        cx.read(|cx| rig.link.parts.lookup.read(cx).value.source),
        LookupSource::Audnexus
    );
}

#[gpui::test]
fn results_and_empty_searched_state_render_expected_controls(cx: &mut TestAppContext) {
    let (rig, _modal, mut visual) = open_with_title("dune", cx);
    dispatch_open(&rig, &mut visual);

    replace_lookup_snapshot(
        &rig,
        &mut visual,
        vec![mock_result("Dune")],
        Some(LookupStatus::Found {
            count: 1,
            partial: false,
            after: None,
        }),
    );
    assert!(shows(&mut visual, "metadata-lookup-modal"));
    assert!(shows(&mut visual, "metadata-lookup-result-0"));
    assert!(shows(&mut visual, "metadata-lookup-apply-0"));
    assert!(!shows(&mut visual, "metadata-lookup-manual-entry"));

    replace_lookup_snapshot(
        &rig,
        &mut visual,
        Vec::new(),
        Some(LookupStatus::Found {
            count: 0,
            partial: false,
            after: None,
        }),
    );
    assert!(!shows(&mut visual, "metadata-lookup-result-0"));
    assert!(shows(&mut visual, "metadata-lookup-manual-entry"));
    click(&rig, &mut visual, "metadata-lookup-manual-entry");
    assert!(!cx.read(|cx| rig.link.parts.lookup.read(cx).value.open));
}
