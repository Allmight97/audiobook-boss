use gpui::{Rgba, WindowAppearance};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbaHex(pub u32);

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
    pub text_success: u32,
    pub text_warning: u32,
    pub text_link: u32,
    pub border_primary: u32,
    pub border_secondary: u32,
    pub border_focus: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub button_fill: u32,
    pub button_secondary: u32,
    pub button_secondary_hover: u32,
    pub button_disabled_fill: u32,
    pub button_disabled_text: u32,
    pub button_disabled_border: u32,
    pub split_divider_primary: RgbaHex,
    pub split_divider_secondary: RgbaHex,
    pub modal_backdrop: RgbaHex,
    pub scrim_surface: RgbaHex,
    pub scrim_hover: RgbaHex,
    pub scrollbar_thumb: RgbaHex,
    pub scrollbar_thumb_hover: RgbaHex,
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
    text_success: 0x047857,
    text_warning: 0xb45309,
    text_link: 0x2563eb,
    border_primary: 0xe5e7eb,
    border_secondary: 0xd1d5db,
    border_focus: 0x6366f1,
    accent: 0x3b82f6,
    accent_hover: 0x60a5fa,
    button_fill: 0x2563eb,
    button_secondary: 0xf3f4f6,
    button_secondary_hover: 0xe5e7eb,
    button_disabled_fill: 0xf9fafb,
    button_disabled_text: 0x6b7280,
    button_disabled_border: 0xe5e7eb,
    split_divider_primary: RgbaHex(0xffff_ff40),
    split_divider_secondary: RgbaHex(0xd1d5_dbff),
    modal_backdrop: RgbaHex(0x0000_0066),
    scrim_surface: RgbaHex(0x0000_00a0),
    scrim_hover: RgbaHex(0x0000_00d0),
    scrollbar_thumb: RgbaHex(0x0000_0059),
    scrollbar_thumb_hover: RgbaHex(0x0000_0080),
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
    text_success: 0x34d399,
    text_warning: 0xfbbf24,
    text_link: 0x60a5fa,
    border_primary: 0x374151,
    border_secondary: 0x4b5563,
    border_focus: 0x818cf8,
    accent: 0x3b82f6,
    accent_hover: 0x60a5fa,
    button_fill: 0x2563eb,
    button_secondary: 0x4b5563,
    button_secondary_hover: 0x374151,
    button_disabled_fill: 0x263142,
    button_disabled_text: 0x9ca3af,
    button_disabled_border: 0x374151,
    split_divider_primary: RgbaHex(0xffff_ff40),
    split_divider_secondary: RgbaHex(0xffff_ff2c),
    modal_backdrop: RgbaHex(0x0000_0066),
    scrim_surface: RgbaHex(0x0000_00a0),
    scrim_hover: RgbaHex(0x0000_00d0),
    scrollbar_thumb: RgbaHex(0xffff_ff40),
    scrollbar_thumb_hover: RgbaHex(0xffff_ff70),
    progress_track: 0x374151,
    progress_fill: 0x60a5fa,
};

#[cfg(test)]
thread_local! {
    static TEST_THEME: std::cell::Cell<Option<&'static Theme>> = const { std::cell::Cell::new(None) };
}

impl Theme {
    pub fn for_appearance(appearance: WindowAppearance) -> &'static Theme {
        #[cfg(test)]
        if let Some(theme) = TEST_THEME.with(std::cell::Cell::get) {
            return theme;
        }
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => &LIGHT,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => &DARK,
        }
    }

    #[cfg(test)]
    pub fn with_override<R>(theme: &'static Theme, f: impl FnOnce() -> R) -> R {
        struct Reset(Option<&'static Theme>);
        impl Drop for Reset {
            fn drop(&mut self) {
                TEST_THEME.with(|cell| cell.set(self.0));
            }
        }
        let previous = TEST_THEME.with(|cell| cell.replace(Some(theme)));
        let _reset = Reset(previous);
        f()
    }
}

pub fn color(hex: u32) -> Rgba {
    gpui::rgb(hex)
}

pub fn alpha_color(hex: RgbaHex) -> Rgba {
    gpui::rgba(hex.0)
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;
