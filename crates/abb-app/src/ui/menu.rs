use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    anchored, div, point, prelude::*, px, Anchor, App, Bounds, Div, ElementId, FocusHandle,
    IntoElement, Pixels, RenderOnce, Role, SharedString, Stateful, StyleRefinement, Window,
};
use gpui_base::actions::{SelectDown, SelectUp};
use gpui_base::{A11yDisabledExt as _, ElementExt as _, Select};

use crate::theme::{color, Theme};
use crate::ui::press::pressable;
use crate::ui::scroll::scroll_y;
use crate::ui::{overlay, ring, Layer, Ring, BODY_TEXT};

pub type Toggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;
pub type Pick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub struct MenuItem {
    pub label: SharedString,
    pub selector: SharedString,
    pub chosen: bool,
}

#[derive(Clone, Default)]
pub struct MenuAnchor(Rc<Cell<Option<Bounds<Pixels>>>>);

impl MenuAnchor {
    pub fn keyed(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Self {
        window
            .use_keyed_state(id, cx, |_, _| Self::default())
            .read(cx)
            .clone()
    }

    pub fn measure<E: ParentElement>(&self, element: E) -> E {
        let bounds = Rc::clone(&self.0);
        element.on_prepaint(move |painted, _, _| bounds.set(Some(painted)))
    }
}

#[derive(IntoElement)]
pub struct Menu {
    pub id: SharedString,
    pub label: SharedString,
    pub value: Option<SharedString>,
    pub trigger: Stateful<Div>,
    pub items: Vec<MenuItem>,
    pub open: bool,
    pub disabled: bool,
    pub theme: Theme,
    pub on_toggle: Toggle,
    pub on_pick: Pick,
    pub anchor: Option<MenuAnchor>,
    pub style: StyleRefinement,
}

impl Styled for Menu {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct MenuState {
    trigger: FocusHandle,
    rows: Vec<FocusHandle>,
    anchor: MenuAnchor,
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.items.len();
        let focus = window.use_keyed_state(
            SharedString::from(format!("{}-focus", self.id)),
            cx,
            |_, cx| MenuState {
                trigger: cx.focus_handle(),
                rows: Vec::new(),
                anchor: MenuAnchor::default(),
            },
        );
        focus.update(cx, |focus, cx| {
            while focus.rows.len() < count {
                focus.rows.push(cx.focus_handle());
            }
        });
        let (trigger_focus, rows, own_anchor) = {
            let focus = focus.read(cx);
            (
                focus.trigger.clone(),
                focus.rows[..count].to_vec(),
                focus.anchor.clone(),
            )
        };
        let (anchor, trigger) = match self.anchor {
            Some(anchor) => (anchor, self.trigger),
            None => {
                let trigger = own_anchor.measure(self.trigger.relative());
                (own_anchor, trigger)
            }
        };
        let start = self.items.iter().position(|item| item.chosen).unwrap_or(0);
        let ring_shown =
            !self.disabled && trigger_focus.is_focused(window) && window.last_input_was_keyboard();
        let theme = self.theme;
        let toggle = self.on_toggle;
        let pick = self.on_pick;
        let open = self.open;
        let trigger = if self.disabled {
            trigger.opacity(0.5).cursor_default()
        } else {
            let toggle = Rc::clone(&toggle);
            trigger
                .cursor_pointer()
                .on_click(move |_, window, cx| toggle(!open, window, cx))
        };
        let trigger = trigger.when(ring_shown, |trigger| {
            trigger.shadow(ring(&theme, Ring::Inside))
        });
        let list = (open && !self.disabled).then(|| {
            list(
                &self.id,
                self.label.clone(),
                self.items,
                &rows,
                &anchor,
                &Choice {
                    toggle: Rc::clone(&toggle),
                    pick: Rc::clone(&pick),
                },
                &theme,
            )
        });
        let confirm_rows = rows.clone();
        let confirm_toggle = Rc::clone(&toggle);
        let back = trigger_focus.clone();
        let mut select = Select::new(SharedString::from(format!("{}-select", self.id)))
            .open(open)
            .disabled(self.disabled)
            .focus_handle(&trigger_focus)
            .when_some(rows.get(start), |select, row| {
                select.content_focus_handle(row)
            })
            .accessibility_id(self.id)
            .accessibility_label(self.label)
            .when_some(self.value, |select, value| {
                select.accessibility_value(value)
            })
            .on_open_change(move |open, window, cx| toggle(open, window, cx))
            .on_confirm(move |window, cx| {
                let Some(index) = confirm_rows.iter().position(|row| row.is_focused(window)) else {
                    return;
                };
                let (toggle, pick, back) =
                    (Rc::clone(&confirm_toggle), Rc::clone(&pick), back.clone());
                window.defer(cx, move |window, cx| {
                    toggle(false, window, cx);
                    back.focus(window, cx);
                    pick(index, window, cx);
                });
            })
            .flex_none();
        select.style().refine(&self.style);
        select.child(trigger).children(list)
    }
}

struct Choice {
    toggle: Toggle,
    pick: Pick,
}

fn list(
    id: &SharedString,
    label: SharedString,
    items: Vec<MenuItem>,
    rows: &[FocusHandle],
    anchor: &MenuAnchor,
    choice: &Choice,
    theme: &Theme,
) -> impl IntoElement {
    let count = items.len();
    let hover = color(theme.bg_hover);
    let focused_row = ring(theme, Ring::Inside);
    let entries = items
        .into_iter()
        .zip(rows)
        .enumerate()
        .map(|(index, (item, row))| {
            let toggle = Rc::clone(&choice.toggle);
            let pick = Rc::clone(&choice.pick);
            let selector = item.selector;
            let focused_row = focused_row.clone();
            pressable(div().id(selector.clone()))
                .accessibility_id(selector.clone())
                .debug_selector(move || selector.to_string())
                .px(px(12.0))
                .py(px(5.0))
                .text_size(px(BODY_TEXT))
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .focus(move |style| style.bg(hover).shadow(focused_row.clone()))
                .when(item.chosen, |row| {
                    row.font_weight(gpui::FontWeight::SEMIBOLD)
                })
                .on_click(move |_, window, cx| {
                    toggle(false, window, cx);
                    pick(index, window, cx);
                })
                .role(Role::ListBoxOption)
                .aria_label(item.label.clone())
                .aria_selected(item.chosen)
                .aria_position_in_set(index + 1)
                .aria_size_of_set(count)
                .child(item.label)
                .track_control_focus(row)
        });
    let down = rows.to_vec();
    let up = rows.to_vec();
    let close = Rc::clone(&choice.toggle);
    let menu_id = id.clone();
    let rows = scroll_y(id.clone(), div().max_h(px(272.0)).children(entries), theme);
    let menu = div()
        .id("options")
        .role(Role::ListBox)
        .aria_label(label)
        .debug_selector(move || menu_id.to_string())
        .occlude()
        .min_w(px(140.0))
        .py(px(4.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(color(theme.border_secondary))
        .bg(color(theme.bg_panel))
        .text_color(color(theme.text_primary))
        .shadow_md()
        .on_mouse_down_out(move |_, window, cx| close(false, window, cx))
        .on_action(move |_: &SelectDown, window, cx| step(&down, 1, window, cx))
        .on_action(move |_: &SelectUp, window, cx| step(&up, -1, window, cx))
        .child(rows);
    let placement = match anchor.0.get() {
        Some(bounds) => anchored()
            .attach(bounds, Anchor::BottomLeft)
            .offset(point(px(0.0), px(4.0))),
        None => anchored(),
    };
    overlay(menu, Layer::Popup(placement), theme)
}

fn step(rows: &[FocusHandle], by: isize, window: &mut Window, cx: &mut App) {
    let Some(last) = rows.len().checked_sub(1) else {
        return;
    };
    let next = match rows.iter().position(|row| row.is_focused(window)) {
        Some(index) => index.saturating_add_signed(by).min(last),
        None => 0,
    };
    rows[next].focus(window, cx);
}
