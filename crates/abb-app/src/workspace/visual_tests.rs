use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    px, size, AppContext, Bounds, HeadlessAppContext, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, Size, TestAppContext,
    TestDispatcher, VisualTestContext,
};
use image::{imageops, Rgba, RgbaImage};

use crate::link::SessionLink;
use crate::test_support::{bridge, settle_view, Rig};
use crate::theme::{Theme, DARK, LIGHT};
use crate::workspace::WorkspaceView;

const WINDOW_W: f32 = 1280.0;
const WINDOW_H: f32 = 860.0;
const SCALE: f32 = 2.0;

fn window_size() -> Size<Pixels> {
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

fn measure_bounds(theme: &'static Theme, selectors: &[&'static str]) -> Vec<Bounds<Pixels>> {
    Theme::with_override(theme, || {
        let mut cx =
            TestAppContext::build_with_text_system(TestDispatcher::new(0), None, text_system());
        cx.executor().allow_parking();
        let folder = tempfile::TempDir::new().expect("temp dir");
        let link = cx.update(|cx| SessionLink::new(bridge(folder.path()), cx).expect("snapshot"));
        let rig = Rig { link, folder };
        cx.update(|cx| {
            gpui_base::init(cx);
            crate::shell::bind_keys(cx);
        });
        let link = rig.link.clone();
        let window = cx.open_window(window_size(), |window, cx| {
            WorkspaceView::new(link, window, cx)
        });
        let mut cx = VisualTestContext::from_window(window.into(), &cx);
        settle_view(&rig, &mut cx);
        selectors
            .iter()
            .map(|selector| {
                cx.debug_bounds(selector)
                    .unwrap_or_else(|| panic!("missing selector {selector}"))
            })
            .collect()
    })
}

fn ensure_headless_renderer() -> bool {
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

fn for_each_theme(mut check: impl FnMut(&'static str, &'static Theme)) {
    if !ensure_headless_renderer() {
        return;
    }
    for (name, theme) in [("dark", &DARK), ("light", &LIGHT)] {
        check(name, theme);
    }
}

struct VisualHarness {
    cx: HeadlessAppContext,
    window: gpui::AnyWindowHandle,
    rig: Rig,
}

impl VisualHarness {
    fn open(theme: &'static Theme) -> Self {
        let mut cx = HeadlessAppContext::with_platform(
            text_system(),
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        cx.allow_parking();
        let folder = tempfile::TempDir::new().expect("temp dir");
        let link = cx.update(|cx| SessionLink::new(bridge(folder.path()), cx).expect("snapshot"));
        let rig = Rig { link, folder };
        cx.update(|cx| {
            gpui_base::init(cx);
            crate::shell::bind_keys(cx);
        });
        let link = rig.link.clone();
        let window = Theme::with_override(theme, || {
            cx.open_window(window_size(), |window, cx| {
                cx.new(|cx| WorkspaceView::new(link, window, cx))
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

    fn settle(&mut self, theme: &'static Theme) {
        Theme::with_override(theme, || {
            for _ in 0..3 {
                self.cx.run_until_parked();
                self.rig.settle();
                self.cx.update(|cx| self.rig.link.drain_events(cx));
            }
            self.cx.run_until_parked();
        });
    }

    fn hover(&mut self, position: Point<Pixels>, theme: &'static Theme) {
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

    fn click(&mut self, position: Point<Pixels>, theme: &'static Theme) {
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

    fn capture(&mut self, theme: &'static Theme) -> RgbaImage {
        Theme::with_override(theme, || {
            self.cx
                .capture_screenshot(self.window)
                .expect("headless screenshot")
        })
    }
}

fn pixel_at(image: &RgbaImage, x: f32, y: f32) -> Rgba<u8> {
    let px_x = ((x * SCALE).round() as u32).min(image.width().saturating_sub(1));
    let px_y = ((y * SCALE).round() as u32).min(image.height().saturating_sub(1));
    *image.get_pixel(px_x, px_y)
}

fn rgb_hex(hex: u32) -> [u8; 3] {
    [
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    ]
}

fn max_channel_diff(pixel: Rgba<u8>, target: [u8; 3]) -> u8 {
    pixel[0]
        .abs_diff(target[0])
        .max(pixel[1].abs_diff(target[1]))
        .max(pixel[2].abs_diff(target[2]))
}

fn dump_dir() -> Option<PathBuf> {
    std::env::var_os("ABB_VISUAL_DUMP").map(PathBuf::from)
}

fn save_crop(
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
    output
        .save(dir.join(format!("{name}.png")))
        .expect("save crop");
}

fn dump_captures(
    dir: &Path,
    theme_name: &str,
    toolbar_union: Bounds<Pixels>,
    add_origin: Point<Pixels>,
    frames: [(&str, &RgbaImage); 5],
    add_menu: &RgbaImage,
) {
    std::fs::create_dir_all(dir).expect("create dump dir");
    frames[0]
        .1
        .save(dir.join(format!("{theme_name}_full.png")))
        .expect("save full");
    for (suffix, image) in frames {
        save_crop(
            dir,
            &format!("{theme_name}_{suffix}"),
            image,
            toolbar_union,
            16.0,
            2,
        );
    }
    save_crop(
        dir,
        &format!("{theme_name}_add_menu"),
        add_menu,
        Bounds::new(add_origin, size(px(220.0), px(120.0))),
        12.0,
        2,
    );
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
    let toolbar_union = add_main.union(&imp_caret);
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

    if let Some(dir) = dump_dir() {
        harness.click(add_caret.center(), theme);
        let add_menu = harness.capture(theme);
        dump_captures(
            &dir,
            theme_name,
            toolbar_union,
            Point::new(add_main.left(), add_main.top()),
            [
                ("toolbar_rest", &rest),
                ("hover_add_main", &hover_add_main),
                ("hover_add_caret", &hover_add_caret),
                ("hover_import_main", &hover_imp_main),
                ("hover_import_caret", &hover_imp_caret),
            ],
            &add_menu,
        );
    }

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
