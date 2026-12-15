use super::{DARK, LIGHT};

fn channel(hex: u32, shift: u32) -> f64 {
    let value = f64::from((hex >> shift) & 0xff) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(hex: u32) -> f64 {
    0.2126 * channel(hex, 16) + 0.7152 * channel(hex, 8) + 0.0722 * channel(hex, 0)
}

fn contrast_ratio(a: u32, b: u32) -> f64 {
    let (a, b) = (relative_luminance(a), relative_luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

const TEXT_FLOOR: f64 = 4.5;
const GRAPHIC_FLOOR: f64 = 3.0;
const DISABLED_TEXT_FLOOR: f64 = 3.0;
const HOVER_DISTINCT_FLOOR: f64 = 1.1;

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
            (
                "secondary button hover label",
                theme.text_primary,
                theme.button_secondary_hover,
            ),
            ("error text on panel", theme.text_error, theme.bg_panel),
            ("success text on panel", theme.text_success, theme.bg_panel),
            ("link text on panel", theme.text_link, theme.bg_panel),
        ] {
            assert_floor(name, pair, fore, back, TEXT_FLOOR);
        }
        assert_ne!(
            theme.button_disabled_fill, theme.button_secondary,
            "{name} disabled fill must differ from enabled secondary fill"
        );
        assert_ne!(
            theme.button_disabled_fill, theme.button_secondary_hover,
            "{name} disabled fill must differ from enabled secondary hover fill"
        );
        assert_ne!(
            theme.button_disabled_text, theme.text_secondary,
            "{name} disabled text must differ from enabled secondary text"
        );
        assert_floor(
            name,
            "disabled button label",
            theme.button_disabled_text,
            theme.button_disabled_fill,
            DISABLED_TEXT_FLOOR,
        );
        assert_floor(
            name,
            "secondary button rest vs hover",
            theme.button_secondary,
            theme.button_secondary_hover,
            HOVER_DISTINCT_FLOOR,
        );
        assert_floor(
            name,
            "primary button rest vs hover start",
            theme.button_fill,
            theme.accent,
            HOVER_DISTINCT_FLOOR,
        );
        assert_floor(
            name,
            "primary button rest vs hover end",
            theme.accent,
            theme.accent_hover,
            HOVER_DISTINCT_FLOOR,
        );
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
