use gpui::{Rgba, WindowAppearance};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub bg_main: u32,
    pub bg_panel: u32,
    pub bg_inset: u32,
    pub bg_input: u32,
    pub bg_drag_area: u32,
    pub bg_hover: u32,
    pub bg_selected: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub text_inverse: u32,
    pub text_error: u32,
    pub border_primary: u32,
    pub border_secondary: u32,
    pub border_focus: u32,
    pub accent: u32,
    pub button_fill: u32,
    pub button_secondary: u32,
    pub progress_track: u32,
    pub progress_fill: u32,
}

pub const LIGHT: Theme = Theme {
    bg_main: 0xf3f4f6,
    bg_panel: 0xffffff,
    bg_inset: 0xf9fafb,
    bg_input: 0xffffff,
    bg_drag_area: 0xf9fafb,
    bg_hover: 0xf3f4f6,
    bg_selected: 0xeff6ff,
    text_primary: 0x1f2937,
    text_secondary: 0x4b5563,
    text_muted: 0x6b7280,
    text_inverse: 0xffffff,
    text_error: 0xdc2626,
    border_primary: 0xe5e7eb,
    border_secondary: 0xd1d5db,
    border_focus: 0x6366f1,
    accent: 0x3b82f6,
    button_fill: 0x2563eb,
    button_secondary: 0xf3f4f6,
    progress_track: 0xe5e7eb,
    progress_fill: 0x2563eb,
};

pub const DARK: Theme = Theme {
    bg_main: 0x111827,
    bg_panel: 0x1f2937,
    bg_inset: 0x243041,
    bg_input: 0x374151,
    bg_drag_area: 0x2b3546,
    bg_hover: 0x4b5563,
    bg_selected: 0x1e3a5f,
    text_primary: 0xf9fafb,
    text_secondary: 0xe5e7eb,
    text_muted: 0x9ca3af,
    text_inverse: 0xffffff,
    text_error: 0xf87171,
    border_primary: 0x374151,
    border_secondary: 0x4b5563,
    border_focus: 0x818cf8,
    accent: 0x3b82f6,
    button_fill: 0x2563eb,
    button_secondary: 0x4b5563,
    progress_track: 0x374151,
    progress_fill: 0x60a5fa,
};

impl Theme {
    pub fn for_appearance(appearance: WindowAppearance) -> &'static Theme {
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => &LIGHT,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => &DARK,
        }
    }
}

pub fn color(hex: u32) -> Rgba {
    gpui::rgb(hex)
}

fn channel(hex: u32, shift: u32) -> f64 {
    let value = f64::from((hex >> shift) & 0xff) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(hex: u32) -> f64 {
    0.2126 * channel(hex, 16) + 0.7152 * channel(hex, 8) + 0.0722 * channel(hex, 0)
}

pub fn contrast_ratio(a: u32, b: u32) -> f64 {
    let (a, b) = (relative_luminance(a), relative_luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;
