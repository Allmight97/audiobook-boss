use abb_engine::session::CoverEdit;
#[path = "visual_scenes_tests.rs"]
mod scenes;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use abb_engine::session::SessionIntent;
use gpui::{
    point, px, size, AppContext, Bounds, HeadlessAppContext, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, ScrollDelta,
    ScrollEvent, ScrollSource, Size, TestAppContext, TestDispatcher, TouchPhase, VisualTestContext,
};
use image::{imageops, Rgba, RgbaImage};

use crate::link::SessionLink;
use crate::test_support::{bridge, click, recording, settle_view, Rig};
use crate::theme::{Theme, DARK, LIGHT};
use crate::ui::Ring;
use crate::workspace::WorkspaceView;

pub(super) const WINDOW_W: f32 = 1280.0;
pub(super) const WINDOW_H: f32 = 860.0;
const SCALE: f32 = 2.0;

pub(super) fn window_size() -> Size<Pixels> {
    size(px(WINDOW_W), px(WINDOW_H))
}

fn text_system() -> Arc<dyn gpui::PlatformTextSystem> {
    #[cfg(target_os = "macos")]
    {
        Arc::new(gpui_platform_apple::AppleTextSystem::new())
    }
    #[cfg(not(target_os = "macos"))]
    {
        gpui_platform::current_platform(true).text_system()
    }
}

pub(super) fn measure_bounds_with(
    theme: &'static Theme,
    setup: impl FnOnce(&Rig),
    selectors: &[&'static str],
) -> Vec<Bounds<Pixels>> {
    measure_bounds_after(theme, setup, |_, _| {}, selectors)
}

pub(super) fn measure_bounds_after(
    theme: &'static Theme,
    setup: impl FnOnce(&Rig),
    act: impl FnOnce(&Rig, &mut VisualTestContext),
    selectors: &[&'static str],
) -> Vec<Bounds<Pixels>> {
    Theme::with_override(theme, || {
        let mut cx = TestAppContext::build_with_text_system(
            TestDispatcher::new(0),
            None,
            recording(text_system()),
        );
        cx.executor().allow_parking();
        let folder = tempfile::TempDir::new().expect("temp dir");
        let link = cx.update(|cx| SessionLink::new(bridge(folder.path()), cx).expect("snapshot"));
        let rig = Rig { link, folder };
        setup(&rig);
        cx.update(|cx| {
            gpui_base::init(cx);
            crate::shell::bind_keys(cx);
        });
        let link = rig.link.clone();
        let window = cx.open_window(window_size(), |window, cx| {
            let workspace = cx.new(|cx| WorkspaceView::new(link, window, cx));
            gpui_base::Root::new(workspace, window, cx)
        });
        let mut cx = VisualTestContext::from_window(window.into(), &cx);
        settle_view(&rig, &mut cx);
        act(&rig, &mut cx);
        selectors
            .iter()
            .map(|selector| {
                cx.debug_bounds(selector)
                    .unwrap_or_else(|| panic!("missing selector {selector}"))
            })
            .collect()
    })
}

pub(super) fn measure_bounds(
    theme: &'static Theme,
    selectors: &[&'static str],
) -> Vec<Bounds<Pixels>> {
    measure_bounds_with(theme, |_| {}, selectors)
}

pub(super) fn ensure_headless_renderer() -> bool {
    if cfg!(target_os = "macos") {
        return true;
    }
    if matches!(gpui_platform::current_headless_renderer(), Ok(Some(_))) {
        return true;
    }
    assert!(
        dump_dir().is_none(),
        "ABB_VISUAL_DUMP was set, but no headless GPUI renderer is available on this host"
    );
    eprintln!("visual_tests: skipped because no headless GPUI renderer is available on this host");
    false
}

pub(super) fn for_each_theme(mut check: impl FnMut(&'static str, &'static Theme)) {
    if !ensure_headless_renderer() {
        return;
    }
    for (name, theme) in [("dark", &DARK), ("light", &LIGHT)] {
        check(name, theme);
    }
}

pub(super) struct VisualHarness {
    pub(super) cx: HeadlessAppContext,
    pub(super) window: gpui::AnyWindowHandle,
    pub(super) rig: Rig,
}

impl VisualHarness {
    pub(super) fn open_with(theme: &'static Theme, setup: impl FnOnce(&Rig)) -> Self {
        let mut cx = HeadlessAppContext::with_platform(
            text_system(),
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        cx.allow_parking();
        let folder = tempfile::TempDir::new().expect("temp dir");
        let link = cx.update(|cx| SessionLink::new(bridge(folder.path()), cx).expect("snapshot"));
        let rig = Rig { link, folder };
        setup(&rig);
        cx.update(|cx| {
            gpui_base::init(cx);
            crate::shell::bind_keys(cx);
        });
        let link = rig.link.clone();
        let window = Theme::with_override(theme, || {
            cx.open_window(window_size(), |window, cx| {
                let workspace = cx.new(|cx| WorkspaceView::new(link, window, cx));
                cx.new(|cx| gpui_base::Root::new(workspace, window, cx))
            })
            .expect("headless window")
        });
        let mut harness = Self {
            cx,
            window: window.into(),
            rig,
        };
        harness.settle(theme);
        harness
    }

    pub(super) fn open(theme: &'static Theme) -> Self {
        Self::open_with(theme, |_| {})
    }

    pub(super) fn settle(&mut self, theme: &'static Theme) {
        Theme::with_override(theme, || {
            for _ in 0..4 {
                self.cx.run_until_parked();
                self.rig.settle();
                self.cx.update(|cx| self.rig.link.drain_events(cx));
            }
            self.cx.run_until_parked();
        });
    }

    pub(super) fn hover(&mut self, position: Point<Pixels>, theme: &'static Theme) {
        Theme::with_override(theme, || {
            self.cx
                .update_window(self.window, |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::MouseMove(MouseMoveEvent {
                            position,
                            pressed_button: None,
                            modifiers: Modifiers::none(),
                        }),
                        cx,
                    );
                })
                .expect("dispatch hover");
            self.cx.run_until_parked();
        });
    }

    pub(super) fn click(&mut self, position: Point<Pixels>, theme: &'static Theme) {
        Theme::with_override(theme, || {
            self.cx
                .update_window(self.window, |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::MouseDown(MouseDownEvent {
                            position,
                            modifiers: Modifiers::none(),
                            button: MouseButton::Left,
                            click_count: 1,
                            first_mouse: false,
                        }),
                        cx,
                    );
                    window.dispatch_event(
                        PlatformInput::MouseUp(MouseUpEvent {
                            position,
                            modifiers: Modifiers::none(),
                            button: MouseButton::Left,
                            click_count: 1,
                        }),
                        cx,
                    );
                })
                .expect("dispatch click");
            self.cx.run_until_parked();
        });
    }

    pub(super) fn scroll(&mut self, position: Point<Pixels>, down: f32, theme: &'static Theme) {
        Theme::with_override(theme, || {
            self.cx
                .update_window(self.window, |_, window, cx| {
                    window.dispatch_event(PlatformInput::Scroll(scroll_down(position, down)), cx);
                })
                .expect("dispatch scroll");
            self.cx.run_until_parked();
        });
    }

    pub(super) fn press(&mut self, key: &'static str, theme: &'static Theme) {
        let keystroke = gpui::Keystroke::parse(key).expect("a keystroke");
        Theme::with_override(theme, || {
            self.cx
                .update_window(self.window, |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::KeyDown(gpui::KeyDownEvent {
                            keystroke: keystroke.clone(),
                            is_held: false,
                            prefer_character_input: false,
                        }),
                        cx,
                    );
                    window.dispatch_event(PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }), cx);
                })
                .expect("dispatch key");
        });
        self.settle(theme);
    }

    pub(super) fn tab_to(
        &mut self,
        target: Bounds<Pixels>,
        side: Ring,
        theme: &'static Theme,
    ) -> Option<RgbaImage> {
        let ring = rgb_hex(theme.border_focus);
        let x = f32::from(target.center().x);
        let y = match side {
            Ring::Outside => f32::from(target.top()) - 1.0,
            Ring::Inside => f32::from(target.top()) + 1.0,
        };
        for _ in 0..40 {
            self.press("tab", theme);
            let shot = self.capture(theme);
            if max_channel_diff(pixel_at(&shot, x, y), ring) <= 24 {
                return Some(shot);
            }
        }
        None
    }

    pub(super) fn capture(&mut self, theme: &'static Theme) -> RgbaImage {
        Theme::with_override(theme, || {
            self.cx
                .capture_screenshot(self.window)
                .expect("headless screenshot")
        })
    }
}

pub(super) fn scroll_down(position: Point<Pixels>, down: f32) -> ScrollEvent {
    ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-down))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    }
}

pub(super) fn pixel_at(image: &RgbaImage, x: f32, y: f32) -> Rgba<u8> {
    let px_x = ((x * SCALE).round() as u32).min(image.width().saturating_sub(1));
    let px_y = ((y * SCALE).round() as u32).min(image.height().saturating_sub(1));
    *image.get_pixel(px_x, px_y)
}

pub(super) fn rgb_hex(hex: u32) -> [u8; 3] {
    [
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    ]
}

pub(super) fn max_channel_diff(pixel: Rgba<u8>, target: [u8; 3]) -> u8 {
    pixel[0]
        .abs_diff(target[0])
        .max(pixel[1].abs_diff(target[1]))
        .max(pixel[2].abs_diff(target[2]))
}

pub(super) fn dump_dir() -> Option<PathBuf> {
    std::env::var_os("ABB_VISUAL_DUMP").map(PathBuf::from)
}

pub(super) fn save_crop(
    dir: &Path,
    name: &str,
    image: &RgbaImage,
    bounds: Bounds<Pixels>,
    pad: f32,
    zoom: u32,
) {
    let x0 = ((f32::from(bounds.left()) - pad).max(0.0) * SCALE).floor() as u32;
    let y0 = ((f32::from(bounds.top()) - pad).max(0.0) * SCALE).floor() as u32;
    let x1 = (((f32::from(bounds.right()) + pad) * SCALE).ceil() as u32).min(image.width());
    let y1 = (((f32::from(bounds.bottom()) + pad) * SCALE).ceil() as u32).min(image.height());
    let cropped =
        imageops::crop_imm(image, x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)).to_image();
    let output = if zoom > 1 {
        imageops::resize(
            &cropped,
            cropped.width() * zoom,
            cropped.height() * zoom,
            imageops::FilterType::Nearest,
        )
    } else {
        cropped
    };
    std::fs::create_dir_all(dir).expect("create dump dir");
    let enlarged = if zoom > 1 {
        format!("_{zoom}x")
    } else {
        String::new()
    };
    output
        .save(dir.join(format!("{name}{enlarged}.png")))
        .expect("save crop");
}

pub(super) fn write_magenta_cover(rig: &Rig) -> PathBuf {
    let path = rig.folder.path().join("cover.png");
    let img = RgbaImage::from_pixel(64, 64, Rgba([220, 40, 180, 255]));
    img.save(&path).expect("write cover fixture");
    path
}

pub(super) fn load_title_with_cover(rig: &Rig) {
    let wav = rig.wav("Chapter One");
    let _ = rig.import(&[wav]);
    let cover = write_magenta_cover(rig);
    let _ = rig.reply(SessionIntent::EditCover {
        binding: rig.binding(),
        edit: CoverEdit::File(cover.to_string_lossy().into_owned()),
    });
    rig.settle();
}

pub(super) fn capture_loaded_cover(
    harness: &mut VisualHarness,
    theme: &'static Theme,
    cover_area: Bounds<Pixels>,
) -> RgbaImage {
    let target = [220, 40, 180];
    let center = cover_area.center();
    for _ in 0..40 {
        harness.settle(theme);
        let shot = harness.capture(theme);
        let px = pixel_at(&shot, f32::from(center.x), f32::from(center.y));
        if max_channel_diff(px, target) <= 20 {
            return shot;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("loaded cover image never painted inside cover-art-area");
}

fn assert_pill_corners_stay_panel(
    label: &str,
    image: &RgbaImage,
    main_bounds: Bounds<Pixels>,
    caret_bounds: Bounds<Pixels>,
    panel_rgb: [u8; 3],
) {
    let left = f32::from(main_bounds.left());
    let right = f32::from(caret_bounds.right());
    let top = f32::from(main_bounds.top());
    let bottom = f32::from(main_bounds.bottom());
    let corners = [
        ("top-left", left + 1.0, top + 1.0),
        ("bottom-left", left + 1.0, bottom - 1.0),
        ("top-right", right - 1.0, top + 1.0),
        ("bottom-right", right - 1.0, bottom - 1.0),
    ];
    for (corner, x, y) in corners {
        let actual = pixel_at(image, x, y);
        let diff = max_channel_diff(actual, panel_rgb);
        assert!(
            diff <= 14,
            "{label} {corner} corner bled outside pill radius: pixel={actual:?}, expected panel={panel_rgb:?} (diff={diff})"
        );
    }
}

fn check_split_buttons_for_theme(theme_name: &str, theme: &'static Theme) {
    let measured = measure_bounds(
        theme,
        &[
            "add-local",
            "add-split-caret",
            "open-remote-source",
            "import-split-caret",
        ],
    );
    let (add_main, add_caret, imp_main, imp_caret) =
        (measured[0], measured[1], measured[2], measured[3]);
    let panel_rgb = rgb_hex(theme.bg_panel);

    let mut harness = VisualHarness::open(theme);
    let rest = harness.capture(theme);

    harness.hover(add_main.center(), theme);
    let hover_add_main = harness.capture(theme);

    harness.hover(add_caret.center(), theme);
    let hover_add_caret = harness.capture(theme);

    harness.hover(imp_main.center(), theme);
    let hover_imp_main = harness.capture(theme);

    harness.hover(imp_caret.center(), theme);
    let hover_imp_caret = harness.capture(theme);

    assert_pill_corners_stay_panel(
        &format!("{theme_name} Add rest"),
        &rest,
        add_main,
        add_caret,
        panel_rgb,
    );
    assert_pill_corners_stay_panel(
        &format!("{theme_name} Add hover main"),
        &hover_add_main,
        add_main,
        add_caret,
        panel_rgb,
    );
    assert_pill_corners_stay_panel(
        &format!("{theme_name} Add hover caret"),
        &hover_add_caret,
        add_main,
        add_caret,
        panel_rgb,
    );
    assert_pill_corners_stay_panel(
        &format!("{theme_name} Import hover main"),
        &hover_imp_main,
        imp_main,
        imp_caret,
        panel_rgb,
    );
    assert_pill_corners_stay_panel(
        &format!("{theme_name} Import hover caret"),
        &hover_imp_caret,
        imp_main,
        imp_caret,
        panel_rgb,
    );

    let add_bg_x = f32::from(add_main.left()) + 7.0;
    let add_bg_y = f32::from(add_main.center().y);
    let rest_fill = pixel_at(&rest, add_bg_x, add_bg_y);
    let hover_fill = pixel_at(&hover_add_main, add_bg_x, add_bg_y);
    assert_ne!(
        rest_fill, hover_fill,
        "{theme_name} Add button hover did not change fill color ({rest_fill:?})"
    );
}

#[test]
fn split_buttons_keep_rounded_corners_on_hover() {
    for_each_theme(check_split_buttons_for_theme);
}

#[test]
fn loaded_cover_art_paints_image_inside_rounded_frame() {
    for_each_theme(|theme_name, theme| {
        let measured = measure_bounds_with(theme, load_title_with_cover, &["cover-art-area"]);
        let cover_area = measured[0];
        let mut harness = VisualHarness::open_with(theme, load_title_with_cover);
        let shot = capture_loaded_cover(&mut harness, theme, cover_area);
        let panel_rgb = rgb_hex(theme.bg_panel);
        let left = f32::from(cover_area.left());
        let right = f32::from(cover_area.right());
        let top = f32::from(cover_area.top());
        let bottom = f32::from(cover_area.bottom());
        for (corner, x, y) in [
            ("top-left", left + 0.5, top + 0.5),
            ("bottom-left", left + 0.5, bottom - 0.5),
            ("top-right", right - 0.5, top + 0.5),
            ("bottom-right", right - 0.5, bottom - 0.5),
        ] {
            let actual = pixel_at(&shot, x, y);
            let diff = max_channel_diff(actual, panel_rgb);
            assert!(
                diff <= 14,
                "{theme_name} cover-art {corner} corner bled outside rounded frame: pixel={actual:?}, expected panel={panel_rgb:?} (diff={diff})"
            );
        }
    });
}

#[test]
fn overlay_text_inputs_paint_their_text_centered() {
    for_each_theme(|theme_name, theme| {
        let measured = measure_bounds_after(
            theme,
            |_| {},
            |rig, cx| click(rig, cx, "open-remote-source"),
            &["open-remote-source", "remote-audible-handoff"],
        );
        let (open, field) = (measured[0], measured[1]);
        let mut harness = VisualHarness::open(theme);
        harness.click(open.center(), theme);
        harness.settle(theme);
        let shot = harness.capture(theme);

        let input_rgb = rgb_hex(theme.bg_input);
        let left = f32::from(field.left()) + 12.0;
        let right = left + 240.0;
        let ink_rows: Vec<f32> = (0..)
            .map(|step| f32::from(field.top()) + 2.0 + step as f32 * 0.5)
            .take_while(|y| *y < f32::from(field.bottom()) - 2.0)
            .filter(|&y| {
                (0..)
                    .map(|step| left + step as f32 * 0.5)
                    .take_while(|x| *x < right)
                    .any(|x| max_channel_diff(pixel_at(&shot, x, y), input_rgb) > 40)
            })
            .collect();
        let (Some(&ink_top), Some(&ink_bottom)) = (ink_rows.first(), ink_rows.last()) else {
            panic!("{theme_name} handoff placeholder painted no text inside {field:?}");
        };
        let above = ink_top - f32::from(field.top());
        let below = f32::from(field.bottom()) - ink_bottom;
        assert!(
            (above - below).abs() <= 3.5,
            "{theme_name} handoff placeholder is off-center in its field: {above}px above the text, {below}px below"
        );
    });
}

#[test]
fn overflowing_dialog_bodies_paint_a_scrollbar_thumb() {
    for_each_theme(|theme_name, theme| {
        let measured = measure_bounds_after(
            theme,
            |_| {},
            |rig, cx| click(rig, cx, "open-settings"),
            &["open-settings", "app-settings-modal-body"],
        );
        let (open, body) = (measured[0], measured[1]);
        let mut harness = VisualHarness::open(theme);
        harness.click(open.center(), theme);
        harness.settle(theme);
        let shot = harness.capture(theme);

        let panel = rgb_hex(theme.bg_panel);
        let x = f32::from(body.right()) - 6.0;
        let column: Vec<Rgba<u8>> = (0..56)
            .map(|step| pixel_at(&shot, x, f32::from(body.top()) + 8.0 + step as f32 * 0.5))
            .collect();
        let first = [column[0][0], column[0][1], column[0][2]];
        assert!(
            max_channel_diff(column[0], panel) > 20
                && column.iter().all(|px| max_channel_diff(*px, first) <= 6),
            "{theme_name} settings body shows no scrollbar thumb at its right edge (x={x}, body={body:?}, column starts {first:?})"
        );
    });
}

#[test]
fn popups_opened_inside_a_dialog_paint_above_it() {
    for_each_theme(|theme_name, theme| {
        let body = measure_bounds_after(
            theme,
            |_| {},
            |rig, cx| click(rig, cx, "open-settings"),
            &["open-settings", "app-settings-modal-body"],
        );
        let (open, body) = (body[0], body[1]);
        let measured = measure_bounds_after(
            theme,
            |_| {},
            |rig, cx| {
                click(rig, cx, "open-settings");
                cx.simulate_event(scroll_down(body.center(), 4000.0));
                settle_view(rig, cx);
                click(rig, cx, "app-settings-indexer-help-toggle");
            },
            &[
                "app-settings-indexer-help-toggle",
                "app-settings-indexer-help",
            ],
        );
        let (toggle, card) = (measured[0], measured[1]);
        let mut harness = VisualHarness::open(theme);
        harness.click(open.center(), theme);
        harness.settle(theme);
        harness.scroll(body.center(), 4000.0, theme);
        harness.settle(theme);
        harness.click(toggle.center(), theme);
        harness.settle(theme);
        let shot = harness.capture(theme);

        let border = rgb_hex(theme.border_secondary);
        let x = f32::from(card.left()) + 0.5;
        let top = f32::from(card.top()) + 12.0;
        let bottom = f32::from(card.bottom()) - 12.0;
        let hidden: Vec<f32> = (0..)
            .map(|step| top + step as f32)
            .take_while(|y| *y < bottom)
            .filter(|&y| max_channel_diff(pixel_at(&shot, x, y), border) > 12)
            .collect();
        assert!(
            hidden.is_empty(),
            "{theme_name} indexer help card {card:?} is hidden at its left border on {} rows",
            hidden.len()
        );
    });
}

#[test]
fn tab_paints_the_focus_ring_around_the_focused_button() {
    for_each_theme(|theme_name, theme| {
        let settings = measure_bounds(theme, &["open-settings"])[0];
        let mut harness = VisualHarness::open(theme);
        assert!(
            harness.tab_to(settings, Ring::Outside, theme).is_some(),
            "{theme_name}: Tab never painted a focus ring above the settings button {settings:?}"
        );
    });
}

#[test]
fn a_focused_checkbox_wears_its_ring_inside_without_filling() {
    for_each_theme(|theme_name, theme| {
        let measured = measure_bounds_after(
            theme,
            |_| {},
            |rig, cx| click(rig, cx, "open-settings"),
            &["open-settings", "app-settings-keep-awake"],
        );
        let (open, keep_awake) = (measured[0], measured[1]);
        let mut harness = VisualHarness::open(theme);
        harness.click(open.center(), theme);
        harness.settle(theme);
        let shot = harness
            .tab_to(keep_awake, Ring::Inside, theme)
            .unwrap_or_else(|| panic!("{theme_name}: Tab never ringed {keep_awake:?}"));
        let ring = rgb_hex(theme.border_focus);
        let center = keep_awake.center();
        for (x, y) in [
            (f32::from(center.x), f32::from(center.y)),
            (f32::from(keep_awake.right()) - 5.0, f32::from(center.y)),
        ] {
            assert!(
                max_channel_diff(pixel_at(&shot, x, y), ring) > 24,
                "{theme_name}: the focused checkbox {keep_awake:?} is filled with the ring at ({x}, {y})"
            );
        }
    });
}

#[test]
fn settings_recovery_keeps_retry_inside_the_notice() {
    use abb_engine::app_settings::SettingsStatus;
    use abb_engine::{AppError, AppErrorEnvelope};
    for_each_theme(|name, theme| {
        let error = AppErrorEnvelope::from(AppError::General(
            "ABB couldn't read your settings. Check file access and try again.".into(),
        ));
        for (state, status, action) in [
            (
                "read",
                SettingsStatus::ReadFailed(error),
                Some("retry-settings-read"),
            ),
            (
                "save",
                SettingsStatus::SaveFailed(AppErrorEnvelope::from(AppError::General(
                    "The disk is full.".into(),
                ))),
                Some("retry-settings-save"),
            ),
            ("recovered", SettingsStatus::Recovered, None),
        ] {
            if action.is_none() && dump_dir().is_none() {
                continue;
            }
            let offer = |rig: &Rig, cx: &mut gpui::App| {
                let mut snapshot = (*rig.link.settings.read(cx).value).clone();
                snapshot.revision = u64::MAX;
                snapshot.status = status.clone();
                crate::store::offer(&rig.link.settings, snapshot, cx);
            };
            for (surface, selector) in [
                ("workspace", "settings-notice"),
                ("dialog", "app-settings-persistence-notice"),
            ] {
                let dialog = surface == "dialog";
                let mut selectors = vec![selector, "open-settings"];
                selectors.extend(action);
                let bounds = measure_bounds_after(
                    theme,
                    |_| {},
                    |rig, cx| {
                        cx.update(|_, cx| offer(rig, cx));
                        settle_view(rig, cx);
                        if dialog {
                            click(rig, cx, "open-settings");
                        }
                    },
                    &selectors,
                );
                if let Some(button) = bounds.get(2) {
                    assert!(
                        bounds[0].contains(&button.origin)
                            && bounds[0].contains(&button.bottom_right())
                    );
                }
                if let Some(dir) = dump_dir() {
                    let mut harness = VisualHarness::open(theme);
                    Theme::with_override(theme, || harness.cx.update(|cx| offer(&harness.rig, cx)));
                    harness.settle(theme);
                    if dialog {
                        harness.click(bounds[1].center(), theme);
                        harness.settle(theme);
                    }
                    save_crop(
                        &dir,
                        &format!("{name}_settings_{surface}_{state}"),
                        &harness.capture(theme),
                        bounds[0],
                        4.,
                        1,
                    );
                }
            }
        }
    });
}
