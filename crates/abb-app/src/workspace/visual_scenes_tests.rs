use std::path::Path;

use abb_engine::audio::AudioIntent;
use abb_engine::metadata_lookup::{MetadataSource, OnlineMetadataResult};
use abb_engine::output_artifact::lock_output_file;
use abb_engine::session::{
    AudioEdit, CoverEdit, LookupStatus, OutputPreview, RestartOffer, SessionIntent, SessionOutcome,
};
use abb_engine::work_runtime::{OperationId, WorkOperationsSnapshot};
use gpui::{px, size, Bounds, Point};
use image::{Rgba, RgbaImage};

use super::{
    capture_loaded_cover, dump_dir, for_each_theme, load_title_with_cover, max_channel_diff,
    measure_bounds, measure_bounds_after, measure_bounds_with, pixel_at, save_crop, scroll_down,
    VisualHarness,
};
use crate::store::offer;
use crate::test_support::{click, settle_view, Rig};
use crate::theme::Theme;
use crate::ui::Ring;

fn dump_empty_and_toolbar(dir: &Path, theme_name: &str, theme: &'static Theme) {
    let measured = measure_bounds(
        theme,
        &[
            "add-local",
            "add-split-caret",
            "open-remote-source",
            "import-split-caret",
            "naming-preset-info",
            "open-settings",
        ],
    );
    let (add_main, add_caret, imp_main, imp_caret, naming_info, settings_btn) = (
        measured[0],
        measured[1],
        measured[2],
        measured[3],
        measured[4],
        measured[5],
    );
    let toolbar_union = add_main.union(&imp_caret);
    let mut harness = VisualHarness::open(theme);

    let rest = harness.capture(theme);
    rest.save(dir.join(format!("{theme_name}_full.png")))
        .expect("save full");
    save_crop(
        dir,
        &format!("{theme_name}_toolbar_rest"),
        &rest,
        toolbar_union,
        16.0,
        2,
    );

    for (suffix, target) in [
        ("hover_add_main", add_main.center()),
        ("hover_add_caret", add_caret.center()),
        ("hover_import_main", imp_main.center()),
        ("hover_import_caret", imp_caret.center()),
    ] {
        harness.hover(target, theme);
        let frame = harness.capture(theme);
        save_crop(
            dir,
            &format!("{theme_name}_{suffix}"),
            &frame,
            toolbar_union,
            16.0,
            2,
        );
    }

    harness.click(add_caret.center(), theme);
    let add_menu = harness.capture(theme);
    save_crop(
        dir,
        &format!("{theme_name}_add_menu"),
        &add_menu,
        Bounds::new(
            Point::new(add_main.left(), add_main.top()),
            size(px(220.0), px(120.0)),
        ),
        12.0,
        2,
    );

    harness.click(imp_caret.center(), theme);
    let import_menu = harness.capture(theme);
    save_crop(
        dir,
        &format!("{theme_name}_import_menu"),
        &import_menu,
        Bounds::new(
            Point::new(imp_main.left(), imp_main.top()),
            size(px(220.0), px(120.0)),
        ),
        12.0,
        2,
    );

    harness.click(naming_info.center(), theme);
    harness
        .capture(theme)
        .save(dir.join(format!("{theme_name}_naming_info.png")))
        .expect("save naming info");

    harness.click(settings_btn.center(), theme);
    harness
        .capture(theme)
        .save(dir.join(format!("{theme_name}_modal_settings.png")))
        .expect("save settings modal");
}

fn dump_indexer_help(dir: &Path, theme_name: &str, theme: &'static Theme) {
    let body = measure_bounds_after(
        theme,
        |_| {},
        |rig, cx| click(rig, cx, "open-settings"),
        &["open-settings", "app-settings-modal-body"],
    );
    let (settings_btn, body) = (body[0], body[1]);
    let toggle = measure_bounds_after(
        theme,
        |_| {},
        |rig, cx| {
            click(rig, cx, "open-settings");
            cx.simulate_event(scroll_down(body.center(), 4000.0));
            settle_view(rig, cx);
        },
        &["app-settings-indexer-help-toggle"],
    )[0];
    let mut harness = VisualHarness::open(theme);
    harness.click(settings_btn.center(), theme);
    harness.settle(theme);
    harness.scroll(body.center(), 4000.0, theme);
    harness.settle(theme);
    harness.hover(toggle.center(), theme);
    harness.settle(theme);
    harness
        .capture(theme)
        .save(dir.join(format!("{theme_name}_indexer_help_hover.png")))
        .expect("save indexer help hover");
    harness.click(toggle.center(), theme);
    harness.settle(theme);
    harness
        .capture(theme)
        .save(dir.join(format!("{theme_name}_indexer_help_pinned.png")))
        .expect("save indexer help pinned");
}

fn dump_audio_popovers(
    dir: &Path,
    theme_name: &str,
    theme: &'static Theme,
    loaded: &mut VisualHarness,
    audio_badge: Bounds<gpui::Pixels>,
) {
    let title_id = Theme::with_override(theme, || {
        loaded.cx.update(|cx| {
            loaded.rig.link.parts.titles.read(cx).value.titles[0]
                .anchor
                .input_id
                .clone()
        })
    });
    let _ = loaded.rig.reply(SessionIntent::SetTitleAudio {
        title_ids: vec![title_id],
        edit: AudioEdit::Intent(AudioIntent::Encode),
    });
    loaded.settle(theme);
    loaded.click(audio_badge.center(), theme);
    loaded.settle(theme);
    loaded
        .capture(theme)
        .save(dir.join(format!("{theme_name}_audio_popover.png")))
        .expect("save audio popover");

    Theme::with_override(theme, || {
        loaded.cx.update(|cx| {
            loaded
                .window
                .update(cx, |root, _, cx| {
                    let root = root.downcast::<gpui_base::Root>().expect("the window root");
                    let view: gpui::Entity<crate::workspace::WorkspaceView> = root
                        .read(cx)
                        .view()
                        .clone()
                        .downcast()
                        .expect("the workspace");
                    view.update(cx, |view, cx| view.toggle_audio_advanced(cx));
                })
                .expect("toggle audio advanced");
        });
    });
    loaded.settle(theme);
    loaded
        .capture(theme)
        .save(dir.join(format!("{theme_name}_audio_popover_expanded.png")))
        .expect("save expanded audio popover");

    Theme::with_override(theme, || {
        loaded.cx.update(|cx| {
            loaded
                .window
                .update(cx, |root, _, cx| {
                    let root = root.downcast::<gpui_base::Root>().expect("the window root");
                    let view: gpui::Entity<crate::workspace::WorkspaceView> = root
                        .read(cx)
                        .view()
                        .clone()
                        .downcast()
                        .expect("the workspace");
                    view.update(cx, |view, cx| view.close_audio_panel(cx));
                })
                .expect("close audio panel");
        });
    });
    loaded.settle(theme);
}

fn dump_loaded_and_modals(dir: &Path, theme_name: &str, theme: &'static Theme) {
    let empty_measured = measure_bounds(theme, &["open-remote-source"]);
    let remote_btn = empty_measured[0];
    let loaded_measured = measure_bounds_with(
        theme,
        load_title_with_cover,
        &["cover-art-area", "metadata-lookup", "audio-badge"],
    );
    let (cover_area, lookup_btn, audio_badge) =
        (loaded_measured[0], loaded_measured[1], loaded_measured[2]);

    let mut loaded = VisualHarness::open_with(theme, load_title_with_cover);
    let cover_shot = capture_loaded_cover(&mut loaded, theme, cover_area);
    cover_shot
        .save(dir.join(format!("{theme_name}_loaded_cover.png")))
        .expect("save loaded cover");

    dump_audio_popovers(dir, theme_name, theme, &mut loaded, audio_badge);

    loaded.click(lookup_btn.center(), theme);
    loaded.settle(theme);
    populate_lookup_results(&mut loaded, theme);
    loaded
        .capture(theme)
        .save(dir.join(format!("{theme_name}_modal_lookup.png")))
        .expect("save lookup modal");

    let mut remote = VisualHarness::open(theme);
    remote.click(remote_btn.center(), theme);
    remote.settle(theme);
    remote
        .capture(theme)
        .save(dir.join(format!("{theme_name}_modal_remote.png")))
        .expect("save remote modal");

    let mut collision = VisualHarness::open_with(theme, |rig| {
        rig.submit_collision();
    });
    collision
        .capture(theme)
        .save(dir.join(format!("{theme_name}_modal_collision.png")))
        .expect("save collision modal");

    let mut restart = VisualHarness::open(theme);
    Theme::with_override(theme, || {
        let mut output = restart
            .cx
            .update(|cx| (*restart.rig.link.parts.output.read(cx).value).clone());
        output.revision += 1;
        output.restart_prompt = Some(RestartOffer {
            title_id: "t1".into(),
            operation_id: OperationId("op-1".into()),
            revision: 3,
            from: "/out/Old.m4b".into(),
            to: "/out/New.m4b".into(),
        });
        restart
            .cx
            .update(|cx| offer(&restart.rig.link.parts.output, output, cx));
    });
    restart.settle(theme);
    restart
        .capture(theme)
        .save(dir.join(format!("{theme_name}_modal_restart.png")))
        .expect("save restart modal");
}

fn populate_lookup_results(loaded: &mut VisualHarness, theme: &'static Theme) {
    Theme::with_override(theme, || {
        let mut lookup = loaded
            .cx
            .update(|cx| (*loaded.rig.link.parts.lookup.read(cx).value).clone());
        lookup.revision += 1;
        lookup.title_query = "Lux: A Texas Reckoners Novel".into();
        lookup.author_query = "Brandon Sanderson, Steven Michael Bohls".into();
        lookup.has_searched = true;
        lookup.status = Some(LookupStatus::Found {
            count: 2,
            partial: false,
            after: None,
        });
        lookup.results = vec![
            OnlineMetadataResult {
                source: MetadataSource::Audnexus,
                source_id: "B091D7344G".into(),
                title: "Lux: A Texas Reckoners Novel".into(),
                authors: vec!["Brandon Sanderson".into(), "Steven Michael Bohls".into()],
                narrators: vec!["MacLeod Andrews".into()],
                series: Some("Reckoners".into()),
                series_part: Some("4".into()),
                subseries: Some("Texas Reckoners series".into()),
                subseries_part: Some("1".into()),
                description: None,
                published_date: Some("2021-07".into()),
                duration_seconds: Some(50_400),
                cover_url: None,
                cover: Some("elsewhere/0/failed".into()),
                audible_only: Some(false),
            },
            OnlineMetadataResult {
                source: MetadataSource::Openlibrary,
                source_id: "OL12345W".into(),
                title: "Conference papers, NZARE 2001".into(),
                authors: vec![
                    "New Zealand Association for Research in Education. Conference".into(),
                ],
                narrators: Vec::new(),
                series: None,
                series_part: None,
                subseries: None,
                subseries_part: None,
                description: None,
                published_date: Some("2002".into()),
                duration_seconds: None,
                cover_url: None,
                cover: None,
                audible_only: None,
            },
        ];
        loaded
            .cx
            .update(|cx| offer(&loaded.rig.link.parts.lookup, lookup, cx));
    });
    loaded.settle(theme);
}

fn mixed_titles(rig: &Rig) {
    let _ = rig.import(&[rig.wav("North"), rig.wav("South")]);
    let titles = rig.link.bridge.session_snapshot().titles.expect("titles");
    for (title, intent) in titles
        .titles
        .into_iter()
        .zip([AudioIntent::Encode, AudioIntent::Preserve])
    {
        let _ = rig.reply(SessionIntent::SetTitleAudio {
            title_ids: vec![title.anchor.input_id],
            edit: AudioEdit::Intent(intent),
        });
    }
    let _ = rig.reply(SessionIntent::SelectAll);
}

fn rate_edits() -> [AudioEdit; 3] {
    use abb_engine::audio::{EncoderType, FaacProfile, SampleRateConfig};
    [
        AudioEdit::Encoder(EncoderType::Faac),
        AudioEdit::SampleRate(SampleRateConfig::Explicit(22050)),
        AudioEdit::FaacProfile(FaacProfile::HeAacV1),
    ]
}

fn retained_rate(rig: &Rig) {
    for edit in rate_edits() {
        let _ = rig.reply(SessionIntent::SetDefaultAudio { edit });
    }
}

fn title_with_rate(rig: &Rig) {
    let _ = rig.import(&[rig.wav("Chapter One")]);
    let id = rig
        .link
        .bridge
        .session_snapshot()
        .titles
        .expect("titles")
        .titles[0]
        .anchor
        .input_id
        .clone();
    for edit in std::iter::once(AudioEdit::Intent(AudioIntent::Encode)).chain(rate_edits()) {
        let _ = rig.reply(SessionIntent::SetTitleAudio {
            title_ids: vec![id.clone()],
            edit,
        });
    }
}

fn dump_title_rate(dir: &Path, theme_name: &str, theme: &'static Theme) {
    let badge = measure_bounds_with(theme, title_with_rate, &["audio-badge"])[0];
    let toggle = measure_bounds_after(
        theme,
        title_with_rate,
        |rig, cx| click(rig, cx, "audio-badge"),
        &["audio-encoding-toggle"],
    )[0];
    let fields = measure_bounds_after(
        theme,
        title_with_rate,
        |rig, cx| {
            click(rig, cx, "audio-badge");
            click(rig, cx, "audio-encoding-toggle");
        },
        &[
            "audio-0-bitrate",
            "sample-rate-warning",
            "dropdown-audio-0-sample-rate",
        ],
    );
    let mut view = VisualHarness::open_with(theme, title_with_rate);
    for b in [badge, toggle, fields[0]] {
        view.click(b.center(), theme);
        view.settle(theme);
    }
    Theme::with_override(theme, || {
        view.cx
            .update_window(view.window, |_, window, cx| {
                for key in [
                    if cfg!(target_os = "macos") {
                        "cmd-a"
                    } else {
                        "ctrl-a"
                    },
                    "9",
                    "9",
                    "9",
                    "9",
                ] {
                    assert!(
                        window.dispatch_keystroke(gpui::Keystroke::parse(key).expect("key"), cx),
                        "{key}"
                    );
                }
            })
            .expect("enter bitrate");
    });
    view.settle(theme);
    view.capture(theme)
        .save(dir.join(format!("{theme_name}_title_bitrate.png")))
        .expect("save typed bitrate");
    view.press("enter", theme);
    assert!(view
        .cx
        .update(|cx| view.rig.link.notices.read(cx).refusal.is_some()));
    view.capture(theme)
        .save(dir.join(format!("{theme_name}_title_refusal.png")))
        .expect("save bitrate refusal");
}

fn dump_audio_choices(dir: &Path, theme_name: &str, theme: &'static Theme) {
    for (setup, trigger, selector, name) in [
        (
            mixed_titles as fn(&Rig),
            "selection-audio",
            "mixed-audio-handling",
            "mixed_audio",
        ),
        (
            retained_rate,
            "open-settings",
            "dropdown-settings-audio-sample-rate",
            "retained_rate",
        ),
    ] {
        let button = measure_bounds_with(theme, setup, &[trigger])[0];
        let panel =
            measure_bounds_after(theme, setup, |rig, cx| click(rig, cx, trigger), &[selector])[0];
        assert!(panel.size.width > px(0.) && panel.size.height > px(0.));
        let mut view = VisualHarness::open_with(theme, setup);
        view.click(button.center(), theme);
        view.settle(theme);
        view.capture(theme)
            .save(dir.join(format!("{theme_name}_{name}.png")))
            .expect("save audio choice");
        if name == "retained_rate" {
            view.click(panel.center(), theme);
            view.settle(theme);
            view.capture(theme)
                .save(dir.join(format!("{theme_name}_sample_rates.png")))
                .expect("save sample rates");
        }
    }
}

fn dump_keyboard_focus(dir: &Path, theme_name: &str, theme: &'static Theme) {
    let measured = measure_bounds(theme, &["open-settings", "dropdown-concurrency"]);
    let (settings, jobs) = (measured[0], measured[1]);
    let mut harness = VisualHarness::open(theme);
    let ringed = harness
        .tab_to(settings, Ring::Outside, theme)
        .expect("Tab reaches the settings button");
    save_crop(
        dir,
        &format!("{theme_name}_focus_button"),
        &ringed,
        settings,
        16.0,
        2,
    );
    let ringed = harness
        .tab_to(jobs, Ring::Inside, theme)
        .expect("Tab reaches the jobs dropdown");
    save_crop(
        dir,
        &format!("{theme_name}_focus_dropdown"),
        &ringed,
        jobs,
        16.0,
        2,
    );
    harness.press("down", theme);
    harness.press("down", theme);
    harness
        .capture(theme)
        .save(dir.join(format!("{theme_name}_focus_dropdown_open.png")))
        .expect("save open dropdown");
    harness.press("escape", theme);

    let measured = measure_bounds(theme, &["open-remote-source", "import-split-caret"]);
    let (import, caret) = (measured[0], measured[1]);
    let mut split = VisualHarness::open(theme);
    let ringed = split
        .tab_to(caret, Ring::Inside, theme)
        .expect("Tab reaches the import caret");
    let pill = import.union(&caret);
    save_crop(
        dir,
        &format!("{theme_name}_focus_split_caret"),
        &ringed,
        pill,
        16.0,
        2,
    );
    split.press("down", theme);
    split.press("down", theme);
    let open = split.capture(theme);
    let menu_area = Bounds::new(pill.origin, size(pill.size.width + px(80.0), px(120.0)));
    save_crop(
        dir,
        &format!("{theme_name}_focus_split_menu"),
        &open,
        menu_area,
        16.0,
        2,
    );

    let mut modal = VisualHarness::open(theme);
    modal
        .tab_to(settings, Ring::Outside, theme)
        .expect("Tab reaches settings");
    modal.press("space", theme);
    for step in 1..=3 {
        modal.press("tab", theme);
        modal
            .capture(theme)
            .save(dir.join(format!("{theme_name}_focus_settings_tab{step}.png")))
            .expect("save settings focus");
    }
}

fn dump_work_card(dir: &Path, theme_name: &str, theme: &'static Theme) {
    use crate::workspace::work_card::tests::{a_batch_under_way, a_finished_history, full_history};

    let mut harness = VisualHarness::open_with(theme, load_title_with_cover);
    let mut revision = 1_000;
    let mut capture = |name: &str, mut work: WorkOperationsSnapshot| {
        revision += 1;
        work.revision = revision;
        Theme::with_override(theme, || {
            harness
                .cx
                .update(|cx| offer(&harness.rig.link.work, work, cx))
        });
        harness.settle(theme);
        harness
            .capture(theme)
            .save(dir.join(format!("{theme_name}_{name}.png")))
            .expect("save work card");
    };
    let mut running = a_finished_history();
    running.operations[0] = a_batch_under_way();
    capture("work_batch", running.clone());
    running.operations.truncate(1);
    running.order.truncate(1);
    running.operations[0].children.truncate(1);
    running.operations[0].children[0] = a_batch_under_way().children[5].clone();
    running.operations[0].title = "Frankenstein".into();
    running.operations[0].progress = running.operations[0].children[0].progress.clone();
    capture("work_single", running);
    capture("work_finished", a_finished_history());
    capture("work_history", full_history());

    use crate::workspace::work_card::download::tests::{
        downloading_two_books, ended, imported, show_download,
    };
    let failed = ended(
        abb_engine::remote_source::JobEnding::Failed,
        Some("Audible refused the download."),
    );
    let mut idle = VisualHarness::open_with(theme, load_title_with_cover);
    for (name, job) in [
        ("work_download", downloading_two_books()),
        ("work_download_done", ended(imported(2), None)),
        ("work_download_failed", failed),
    ] {
        Theme::with_override(theme, || {
            idle.cx.update(|cx| show_download(&idle.rig, job, cx));
        });
        idle.settle(theme);
        idle.capture(theme)
            .save(dir.join(format!("{theme_name}_{name}.png")))
            .expect("save download");
    }
}

#[test]
fn capture_all_scenes() {
    let Some(dir) = dump_dir() else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("create dump dir");
    for_each_theme(|theme_name, theme| {
        dump_empty_and_toolbar(&dir, theme_name, theme);
        dump_indexer_help(&dir, theme_name, theme);
        dump_loaded_and_modals(&dir, theme_name, theme);
        dump_keyboard_focus(&dir, theme_name, theme);
        dump_audio_choices(&dir, theme_name, theme);
        dump_title_rate(&dir, theme_name, theme);
        dump_work_card(&dir, theme_name, theme);
    });
}

const EXPORTING: [u8; 3] = [220, 40, 180];
const SELECTED: [u8; 3] = [30, 90, 220];

fn open_book_with_cover(rig: &Rig, name: &str, [red, green, blue]: [u8; 3]) {
    let paths = vec![rig.wav(name).to_string_lossy().into_owned()];
    let _ = rig.reply(SessionIntent::Import { paths });
    let cover = rig.folder.path().join(format!("{name}.png"));
    RgbaImage::from_pixel(64, 64, Rgba([red, green, blue, 255]))
        .save(&cover)
        .expect("cover file");
    let _ = rig.reply(SessionIntent::EditCover {
        binding: rig.binding(),
        edit: CoverEdit::File(cover.to_string_lossy().into_owned()),
    });
}

fn hold_a_running_export(rig: &Rig) -> impl Sized {
    let folder = rig.folder.path().join("out");
    std::fs::create_dir_all(&folder).expect("output folder");
    let directory = folder.to_string_lossy().into_owned();
    let _ = rig.reply(SessionIntent::SetOutputDirectory { directory });
    rig.settle();
    let output = rig.link.bridge.session_snapshot().output.expect("output");
    let OutputPreview::Path { path } = output.preview else {
        panic!("the export has no output path");
    };
    let output = Path::new(&path);
    std::fs::create_dir_all(output.parent().expect("book folder")).expect("book folder");
    let hold = lock_output_file(output);
    let _ = rig.reply(SessionIntent::Submit);
    hold
}

#[test]
fn a_running_export_keeps_its_cover_beside_the_bar_when_another_book_is_open() {
    for_each_theme(|theme_name, theme| {
        let form = measure_bounds_with(theme, load_title_with_cover, &["cover-art-area"])[0];
        let mut harness = VisualHarness::open(theme);
        open_book_with_cover(&harness.rig, "Exporting Book", EXPORTING);
        let hold = hold_a_running_export(&harness.rig);
        let cleared = harness.rig.reply(SessionIntent::ClearAll);
        let SessionOutcome::ReviewRemoval(review) = cleared.outcome else {
            panic!("clearing an unsaved cover asks first");
        };
        let _ = harness.rig.reply(SessionIntent::ConfirmRemoval(review));
        open_book_with_cover(&harness.rig, "Selected Book", SELECTED);

        let mut shown = None;
        for _ in 0..100 {
            Theme::with_override(theme, || {
                harness.cx.update(|cx| harness.rig.link.drain_events(cx));
                harness.cx.run_until_parked();
            });
            let shot = harness.capture(theme);
            let painted = |x: gpui::Pixels, y: f32, color| {
                max_channel_diff(pixel_at(&shot, f32::from(x), y), color) <= 20
            };
            let bar = form.left() + px(50.0);
            let below = f32::from(form.bottom()) as u32..860;
            if painted(form.center().x, f32::from(form.center().y), SELECTED)
                && below.into_iter().any(|y| painted(bar, y as f32, EXPORTING))
            {
                shown = Some(shot);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        drop(hold);
        let shot = shown.expect("the form shows the open book and the bar the exporting one");
        if let Some(dir) = dump_dir() {
            std::fs::create_dir_all(&dir).expect("create dump dir");
            shot.save(dir.join(format!("{theme_name}_work_running.png")))
                .expect("save running export");
        }
    });
}
