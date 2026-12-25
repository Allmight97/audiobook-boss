use std::ops::Range;
use std::rc::Rc;

use gpui::{
    div, prelude::*, px, AnyElement, App, Display, Div, ElementId, FlexDirection, Hsla, ListState,
    Pixels, ScrollHandle, StyleRefinement, UniformListScrollHandle, Window,
};
use gpui_base::{Scrollbar, ScrollbarAxis, ScrollbarHandle, ScrollbarMode};

use crate::theme::{alpha_color, Theme};
use crate::ui::press::ScrollScope;

const TRACK: Pixels = px(12.0);

#[derive(IntoElement)]
pub struct ScrollY {
    id: ElementId,
    area: Div,
    theme: Theme,
}

pub fn scroll_y(id: impl Into<ElementId>, area: Div, theme: &Theme) -> ScrollY {
    ScrollY {
        id: id.into(),
        area,
        theme: *theme,
    }
}

impl Styled for ScrollY {
    fn style(&mut self) -> &mut StyleRefinement {
        self.area.style()
    }
}

impl RenderOnce for ScrollY {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = window
            .use_keyed_state(self.id.clone(), cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let mut area = self.area;
        let style = area.style();
        if matches!(style.display, None | Some(Display::Block)) {
            style.display = Some(Display::Flex);
            style.flex_direction.get_or_insert(FlexDirection::Column);
        }
        let area = with_gutter(area, cx);
        #[expect(
            clippy::disallowed_methods,
            reason = "ui::scroll pairs every scroll region with its scrollbar"
        )]
        let area = area.id(self.id).overflow_y_scroll();
        ScrollScope::new(
            handle.clone(),
            reveals_focus(area.track_scroll(&handle), &handle).child(scrollbar(
                &handle,
                &self.theme,
                cx,
            )),
        )
    }
}

pub fn list(
    state: &ListState,
    render_item: impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static,
    theme: &Theme,
    cx: &App,
) -> Div {
    #[expect(
        clippy::disallowed_methods,
        reason = "ui::scroll pairs every scroll region with its scrollbar"
    )]
    let list = gpui::list(state.clone(), render_item);
    reveals_focus(div(), state)
        .relative()
        .child(ScrollScope::new(
            state.clone(),
            with_gutter(list, cx).size_full(),
        ))
        .child(scrollbar(state, theme, cx))
}

pub fn uniform_list<R: IntoElement>(
    id: impl Into<ElementId>,
    item_count: usize,
    handle: &UniformListScrollHandle,
    render_range: impl 'static + Fn(Range<usize>, &mut Window, &mut App) -> Vec<R>,
    theme: &Theme,
    cx: &App,
) -> Div {
    #[expect(
        clippy::disallowed_methods,
        reason = "ui::scroll pairs every scroll region with its scrollbar"
    )]
    let list = gpui::uniform_list(id, item_count, render_range).track_scroll(handle);
    reveals_focus(div(), handle)
        .relative()
        .child(ScrollScope::new(
            handle.clone(),
            with_gutter(list, cx).size_full(),
        ))
        .child(scrollbar(handle, theme, cx))
}

fn reveals_focus<E: InteractiveElement, H: ScrollbarHandle + Clone + 'static>(
    parent: E,
    handle: &H,
) -> E {
    Scrollbar::bind_scroll_parent(parent, Rc::new(handle.clone()), ScrollbarAxis::Vertical)
}

fn always_shown(cx: &App) -> bool {
    !cx.should_auto_hide_scrollbars()
}

fn with_gutter<E: Styled>(mut element: E, cx: &App) -> E {
    if always_shown(cx) {
        element.style().padding.right.get_or_insert(TRACK.into());
    }
    element
}

fn scrollbar<H: ScrollbarHandle + Clone>(handle: &H, theme: &Theme, cx: &App) -> Scrollbar {
    let mode = if always_shown(cx) {
        ScrollbarMode::Always
    } else {
        ScrollbarMode::Scrolling
    };
    let thumb = Hsla::from(alpha_color(theme.scrollbar_thumb));
    let thumb_hover = Hsla::from(alpha_color(theme.scrollbar_thumb_hover));
    Scrollbar::vertical(handle)
        .id("scrollbar")
        .mode(mode)
        .styles(|styles| {
            styles
                .track(|track| {
                    track
                        .width(TRACK)
                        .bg(gpui::transparent_black())
                        .border_color(gpui::transparent_black())
                })
                .thumb(|t| t.bg(thumb).width(px(6.0)).inset(px(3.0)).radius(px(3.0)))
                .thumb_hover(|t| t.bg(thumb_hover))
                .thumb_active(|t| t.bg(thumb_hover))
        })
}
