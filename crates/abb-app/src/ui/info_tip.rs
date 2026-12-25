use std::rc::Rc;

use gpui::{anchored, div, prelude::*, px, AnyElement, App, Edges, Role, Window};

use crate::theme::{color, Theme};
use crate::ui::{focusable, overlay, Layer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InfoTip {
    #[default]
    Closed,
    Hovered,
    Pinned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipEvent {
    Hover(bool),
    Click { shown: InfoTip },
    Dismiss,
}

impl InfoTip {
    pub fn is_open(self) -> bool {
        self != Self::Closed
    }

    pub fn apply(self, event: TipEvent) -> Self {
        match (self, event) {
            (Self::Closed, TipEvent::Hover(true)) => Self::Hovered,
            (Self::Hovered, TipEvent::Hover(false)) => Self::Closed,
            (state, TipEvent::Hover(_)) => state,
            (
                _,
                TipEvent::Click {
                    shown: Self::Pinned,
                },
            )
            | (_, TipEvent::Dismiss) => Self::Closed,
            (_, TipEvent::Click { .. }) => Self::Pinned,
        }
    }
}

pub struct InfoTipSlots {
    pub name: &'static str,
    pub trigger: &'static str,
    pub card: &'static str,
    pub width: f32,
    pub content: AnyElement,
}

pub fn info_tip(
    slots: InfoTipSlots,
    state: InfoTip,
    on_event: impl Fn(&TipEvent, &mut Window, &mut App) + 'static,
    theme: &Theme,
) -> AnyElement {
    let on_event = Rc::new(on_event);
    let card = state.is_open().then(|| {
        let close = Rc::clone(&on_event);
        overlay(
            div()
                .id(slots.card)
                .role(Role::Group)
                .aria_label(slots.name)
                .debug_selector(move || slots.card.into())
                .occlude()
                .mt(px(4.0))
                .w(px(slots.width))
                .p(px(10.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(color(theme.border_secondary))
                .bg(color(theme.bg_panel))
                .text_color(color(theme.text_secondary))
                .text_xs()
                .shadow_md()
                .on_mouse_down_out(move |_, window, cx| close(&TipEvent::Dismiss, window, cx))
                .child(slots.content),
            Layer::Popup(anchored().snap_to_window_with_margin(Edges::all(px(12.0)))),
            theme,
        )
    });
    let hover = Rc::clone(&on_event);
    let click = on_event;
    div()
        .relative()
        .flex_none()
        .child(focusable(
            div()
                .id(slots.trigger)
                .debug_selector(move || slots.trigger.into())
                .size(px(20.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(color(theme.border_secondary))
                .text_xs()
                .text_color(color(theme.text_muted))
                .cursor_pointer()
                .hover(|style| {
                    style
                        .border_color(color(theme.accent))
                        .text_color(color(theme.text_primary))
                })
                .on_hover(move |hovered, window, cx| hover(&TipEvent::Hover(*hovered), window, cx))
                .on_click(move |_, window, cx| click(&TipEvent::Click { shown: state }, window, cx))
                .aria_expanded(state.is_open())
                .child("i"),
            Role::Button,
            slots.name,
            theme,
        ))
        .children(card)
        .into_any_element()
}

#[cfg(test)]
#[path = "info_tip_tests.rs"]
mod tests;
