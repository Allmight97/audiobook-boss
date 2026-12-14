use gpui::{
    anchored, deferred, div, prelude::*, px, AnyElement, App, Background, ClickEvent, FontWeight,
    IntoElement, Rgba, Window,
};

use crate::theme::{alpha_color, color, Theme};
use crate::ui::{primary_gradient, primary_hover_gradient, BODY_TEXT, BUTTON_TEXT};

pub type ClickAction = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub type MenuToggle = Box<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitTone {
    Primary,
    Secondary,
}

pub struct SplitOption {
    pub label: &'static str,
    pub selector: &'static str,
    pub on_click: ClickAction,
}

pub struct SplitButton {
    pub main_id: &'static str,
    pub caret_id: &'static str,
    pub dropdown_id: &'static str,
    pub label: &'static str,
    pub tone: SplitTone,
    pub enabled: bool,
    pub open: bool,
    pub on_main: ClickAction,
    pub on_toggle: MenuToggle,
    pub options: Vec<SplitOption>,
}

struct SplitPalette {
    text: Rgba,
    hover_text: Rgba,
    border: Rgba,
    divider: Rgba,
    fill: Background,
    hover_bg: Background,
    shadow: bool,
}

fn split_palette(tone: SplitTone, enabled: bool, theme: &Theme) -> SplitPalette {
    if !enabled {
        let fill: Background = color(theme.button_disabled_fill).into();
        let text = color(theme.button_disabled_text);
        let border = color(theme.button_disabled_border);
        return SplitPalette {
            text,
            hover_text: text,
            border,
            divider: border,
            fill,
            hover_bg: fill,
            shadow: false,
        };
    }
    match tone {
        SplitTone::Primary => SplitPalette {
            text: color(theme.text_inverse),
            hover_text: color(theme.text_inverse),
            border: color(theme.button_fill),
            divider: alpha_color(theme.split_divider_primary),
            fill: primary_gradient(theme),
            hover_bg: primary_hover_gradient(theme),
            shadow: true,
        },
        SplitTone::Secondary => SplitPalette {
            text: color(theme.text_secondary),
            hover_text: color(theme.text_primary),
            border: color(theme.border_secondary),
            divider: alpha_color(theme.split_divider_secondary),
            fill: color(theme.button_secondary).into(),
            hover_bg: color(theme.button_secondary_hover).into(),
            shadow: false,
        },
    }
}

fn split_menu(
    dropdown_id: &'static str,
    options: Vec<SplitOption>,
    on_close: MenuToggle,
    theme: &Theme,
) -> AnyElement {
    let hover = color(theme.bg_hover);
    let rows = options.into_iter().map(|option| {
        let selector = option.selector;
        div()
            .id(selector)
            .debug_selector(move || selector.into())
            .px(px(12.0))
            .py(px(6.0))
            .text_size(px(BODY_TEXT))
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(option.on_click)
            .child(option.label)
    });
    deferred(
        anchored().child(
            div()
                .id(dropdown_id)
                .debug_selector(move || dropdown_id.into())
                .occlude()
                .mt(px(4.0))
                .min_w(px(136.0))
                .py(px(4.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(color(theme.border_secondary))
                .bg(color(theme.bg_panel))
                .text_color(color(theme.text_primary))
                .shadow_md()
                .on_mouse_down_out(move |_, window, cx| on_close(false, window, cx))
                .children(rows),
        ),
    )
    .with_priority(1)
    .into_any_element()
}

pub fn render(spec: SplitButton, theme: &Theme) -> AnyElement {
    let palette = split_palette(spec.tone, spec.enabled, theme);
    let main_id = spec.main_id;
    let caret_id = spec.caret_id;
    let mut main = div()
        .id(main_id)
        .debug_selector(move || main_id.into())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h_full()
        .rounded_l_full()
        .pl(px(14.0))
        .pr(px(10.0))
        .text_size(px(BUTTON_TEXT))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .text_color(palette.text)
        .child(spec.label);
    let mut caret = div()
        .id(caret_id)
        .debug_selector(move || caret_id.into())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h_full()
        .rounded_r_full()
        .pl(px(7.0))
        .pr(px(10.0))
        .text_size(px(11.0))
        .text_color(palette.text)
        .child("▾");
    let on_toggle = std::rc::Rc::new(spec.on_toggle);
    if spec.enabled {
        let hover_bg = palette.hover_bg;
        let hover_text = palette.hover_text;
        let toggle_caret = std::rc::Rc::clone(&on_toggle);
        let open = spec.open;
        main = main
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg).text_color(hover_text))
            .on_click(spec.on_main);
        caret = caret
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg).text_color(hover_text))
            .on_click(move |_, window, cx| toggle_caret(!open, window, cx));
    } else {
        main = main.cursor_default();
        caret = caret.cursor_default();
    }
    let mut pill = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .h(px(28.0))
        .rounded_full()
        .border_1()
        .border_color(palette.border)
        .bg(palette.fill)
        .child(main)
        .child(div().w(px(1.0)).h_full().bg(palette.divider))
        .child(caret);
    if palette.shadow {
        pill = pill.shadow_sm();
    }
    let dropdown = (spec.open && spec.enabled).then(|| {
        let close = std::rc::Rc::clone(&on_toggle);
        split_menu(
            spec.dropdown_id,
            spec.options,
            Box::new(move |open, window, cx| close(open, window, cx)),
            theme,
        )
    });
    div()
        .relative()
        .flex_none()
        .child(pill)
        .children(dropdown)
        .into_any_element()
}
