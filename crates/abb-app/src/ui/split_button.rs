use std::rc::Rc;

use gpui::{
    div, prelude::*, px, App, Background, ClickEvent, Div, FontWeight, Rgba, Role, SharedString,
    Stateful, Window,
};

use crate::theme::{alpha_color, color, Theme};
use crate::ui::dropdown::MenuToggle;
use crate::ui::menu::{Menu, MenuAnchor, MenuItem};
use crate::ui::{focusable, inert, primary_gradient, primary_hover_gradient, BUTTON_TEXT};

pub type ClickAction = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub type OptionPick = Box<dyn Fn(&mut Window, &mut App)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitTone {
    Primary,
    Secondary,
}

pub struct SplitOption {
    pub label: &'static str,
    pub selector: &'static str,
    pub on_pick: OptionPick,
}

#[derive(IntoElement)]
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
    pub theme: Theme,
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

fn halves(spec: &SplitButton, palette: &SplitPalette) -> (Stateful<Div>, Stateful<Div>) {
    let main_id = spec.main_id;
    let caret_id = spec.caret_id;
    let main = div()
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
    let caret = div()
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
    let caret = if spec.enabled {
        let (hover_bg, hover_text) = (palette.hover_bg, palette.hover_text);
        caret.hover(move |style| style.bg(hover_bg).text_color(hover_text))
    } else {
        caret.cursor_default()
    };
    (main, caret)
}

impl RenderOnce for SplitButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let spec = self;
        let theme = &spec.theme;
        let anchor = MenuAnchor::keyed(
            SharedString::from(format!("{}-anchor", spec.dropdown_id)),
            window,
            cx,
        );
        let palette = split_palette(spec.tone, spec.enabled, theme);
        let (main, caret) = halves(&spec, &palette);
        let main = if spec.enabled {
            let (hover_bg, hover_text) = (palette.hover_bg, palette.hover_text);
            focusable(
                main.cursor_pointer()
                    .hover(move |style| style.bg(hover_bg).text_color(hover_text))
                    .on_click(spec.on_main),
                Role::Button,
                spec.label,
                theme,
            )
        } else {
            inert(main.cursor_default(), Role::Button, spec.label)
        };
        let (items, picks): (Vec<MenuItem>, Vec<OptionPick>) = spec
            .options
            .into_iter()
            .map(|option| {
                (
                    MenuItem {
                        label: option.label.into(),
                        selector: option.selector.into(),
                        chosen: false,
                    },
                    option.on_pick,
                )
            })
            .unzip();
        let toggle = spec.on_toggle;
        let caret_menu = Menu {
            id: spec.dropdown_id.into(),
            label: SharedString::from(format!("{} options", spec.label)),
            value: None,
            trigger: caret,
            items,
            open: spec.open,
            disabled: !spec.enabled,
            theme: *theme,
            on_toggle: Rc::new(move |open, window, cx| toggle(open, window, cx)),
            on_pick: Rc::new(move |index, window, cx| {
                if let Some(pick) = picks.get(index) {
                    pick(window, cx);
                }
            }),
            anchor: Some(anchor.clone()),
            style: Default::default(),
        }
        .h_full();
        let pill = anchor.measure(
            div()
                .relative()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .h(px(28.0))
                .rounded_full()
                .border_1()
                .border_color(palette.border)
                .bg(palette.fill)
                .when(palette.shadow, |pill| pill.shadow_sm())
                .child(main)
                .child(div().w(px(1.0)).h_full().bg(palette.divider))
                .child(caret_menu),
        );
        div().flex_none().child(pill)
    }
}
