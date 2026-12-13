use gpui::WindowAppearance;

use super::{contrast_ratio, Theme, DARK, LIGHT};

const TEXT_FLOOR: f64 = 4.5;
const GRAPHIC_FLOOR: f64 = 3.0;

fn assert_floor(theme: &str, pair: &str, fore: u32, back: u32, floor: f64) {
    let ratio = contrast_ratio(fore, back);
    assert!(
        ratio >= floor,
        "{theme} {pair}: {ratio:.2}:1 is under the {floor}:1 floor"
    );
}

#[test]
fn text_and_progress_meet_wcag_floors_in_both_themes() {
    for (name, theme) in [("light", LIGHT), ("dark", DARK)] {
        for (pair, fore, back) in [
            ("primary text on panel", theme.text_primary, theme.bg_panel),
            ("primary text on window", theme.text_primary, theme.bg_main),
            (
                "secondary text on panel",
                theme.text_secondary,
                theme.bg_panel,
            ),
            (
                "secondary text on window",
                theme.text_secondary,
                theme.bg_main,
            ),
            (
                "button label on button",
                theme.text_inverse,
                theme.button_fill,
            ),
            (
                "primary text in an input",
                theme.text_primary,
                theme.bg_input,
            ),
            (
                "secondary button label",
                theme.text_secondary,
                theme.button_secondary,
            ),
            ("error text on panel", theme.text_error, theme.bg_panel),
        ] {
            assert_floor(name, pair, fore, back, TEXT_FLOOR);
        }
        assert_floor(
            name,
            "progress fill on track",
            theme.progress_fill,
            theme.progress_track,
            GRAPHIC_FLOOR,
        );
        assert_floor(
            name,
            "progress fill on panel",
            theme.progress_fill,
            theme.bg_panel,
            GRAPHIC_FLOOR,
        );
    }
}

#[test]
fn contrast_matches_the_wcag_reference_extremes() {
    assert!((contrast_ratio(0x000000, 0xffffff) - 21.0).abs() < 1e-9);
    assert!((contrast_ratio(0x777777, 0x777777) - 1.0).abs() < 1e-9);
}

#[test]
fn the_window_appearance_picks_the_theme() {
    assert_eq!(*Theme::for_appearance(WindowAppearance::Light), LIGHT);
    assert_eq!(
        *Theme::for_appearance(WindowAppearance::VibrantLight),
        LIGHT
    );
    assert_eq!(*Theme::for_appearance(WindowAppearance::Dark), DARK);
    assert_eq!(*Theme::for_appearance(WindowAppearance::VibrantDark), DARK);
}
