use gpui::{
    actions, div, prelude::*, px, AnyElement, App, FocusHandle, IntoElement, KeyBinding, Role,
    SharedString, Window,
};
use gpui_base::FocusTrapElement;

use crate::theme::{alpha_color, color, Theme};
use crate::ui::scroll::scroll_y;
use crate::ui::{overlay, section_header, Layer};

actions!(abb_dialog, [DismissDialog]);

pub const DIALOG_CONTEXT: &str = "AbbDialog";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new(
        "escape",
        DismissDialog,
        Some(DIALOG_CONTEXT),
    )]);
}

#[derive(Default)]
pub enum ModalFocus {
    #[default]
    Closed,
    Open {
        opener: Option<FocusHandle>,
    },
}

impl ModalFocus {
    pub fn is_open(&self) -> bool {
        matches!(self, Self::Open { .. })
    }

    pub fn open(&mut self, modal: &FocusHandle, window: &mut Window, cx: &mut App) -> bool {
        if self.is_open() {
            return false;
        }
        *self = Self::Open {
            opener: window.focused(cx),
        };
        modal.focus(window, cx);
        true
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut App) -> bool {
        match std::mem::take(self) {
            Self::Closed => false,
            Self::Open { opener } => {
                if let Some(opener) = opener {
                    opener.focus(window, cx);
                }
                true
            }
        }
    }
}

pub struct DialogSlots {
    pub title: SharedString,
    pub header_action: Option<AnyElement>,
    pub body: AnyElement,
    pub footer: Option<AnyElement>,
    pub width: Option<f32>,
}

pub fn dialog(
    id: &'static str,
    focus: &FocusHandle,
    slots: DialogSlots,
    theme: &Theme,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let name = slots.title.clone();
    let header = match slots.header_action {
        Some(action) => div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .pb(px(10.0))
            .border_b_1()
            .border_color(color(theme.border_primary))
            .child(section_header(slots.title))
            .child(action)
            .into_any_element(),
        None => section_header(slots.title).into_any_element(),
    };
    let footer = slots.footer.map(|footer| {
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .gap(px(8.0))
            .child(footer)
    });
    let card = div()
        .id((id, 0usize))
        .role(Role::Dialog)
        .accessibility_id(id)
        .aria_label(name)
        .key_context(DIALOG_CONTEXT)
        .on_action(move |_: &DismissDialog, window, cx| on_dismiss(window, cx))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .w(px(slots.width.unwrap_or(560.0)))
        .max_w_full()
        .max_h(gpui::relative(0.85))
        .p(px(16.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_panel))
        .text_color(color(theme.text_primary))
        .shadow_lg()
        .child(header)
        .child(scroll_y(
            (id, 1usize),
            div()
                .debug_selector(move || format!("{id}-body"))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(slots.body),
            theme,
        ))
        .children(footer)
        .focus_trap((id, 2usize), focus);
    overlay(
        div()
            .id((id, 3usize))
            .debug_selector(move || id.to_string())
            .absolute()
            .inset_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.0))
            .bg(alpha_color(theme.modal_backdrop))
            .occlude()
            .child(card),
        Layer::Dialog,
        theme,
    )
}
