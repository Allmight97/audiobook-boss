use std::rc::Rc;

use abb_engine::app_settings::{ConcurrencyPreference, SettingsIntent};
use abb_engine::session::{SessionIntent, SortDirection};
use gpui::{
    div, prelude::*, px, relative, Context, ExternalPaths, IntoElement, Role, SharedString,
};

use super::inspector::{inspector_view, render as inspector};
use super::list_nav::NavTarget;
use super::text::{list_counts, sort_label};
use super::FILE_LIST_CONTEXT;
use super::{file_list, import, select_all_listener, selection_audio, Scene, WorkspaceView};
use crate::shell::{
    ClearTitleSelection, ExtendSelectNextTitle, ExtendSelectPrevTitle, PageDownTitles,
    PageUpTitles, RemoveSelectedTitle, SelectFirstTitle, SelectLastTitle, SelectNextTitle,
    SelectPrevTitle,
};
use crate::theme::{color, Theme};
use crate::ui::dropdown::Dropdown;
use crate::ui::scroll;
use crate::ui::{
    action_button, button, field_label, focus_ring, muted, styled_button, title_header, Ring, Tone,
};

pub const CONCURRENCY_MENU: &str = "concurrency";

pub fn concurrency_options(scene: &Scene) -> (Vec<SharedString>, Vec<ConcurrencyPreference>) {
    let concurrency = &scene.settings.concurrency;
    let auto = concurrency.capabilities.auto_effective;
    let mut labels = vec![SharedString::from(format!("Auto · {auto} jobs"))];
    let mut values = vec![ConcurrencyPreference::Auto];
    for fixed in &concurrency.capabilities.fixed_options {
        labels.push(SharedString::from(fixed.to_string()));
        values.push(ConcurrencyPreference::Fixed(*fixed));
    }
    (labels, values)
}

fn concurrency(
    view: &WorkspaceView,
    scene: &Scene,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> impl IntoElement {
    let (labels, values) = concurrency_options(scene);
    let current = scene.settings.concurrency.preference;
    let selected = values.iter().position(|value| *value == current);
    let choose = cx.listener(move |view, index: &usize, _, cx| {
        if let Some(preference) = values.get(*index).copied() {
            view.dispatch_settings(SettingsIntent::SetConcurrency { preference }, cx);
        }
    });
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(field_label("Number of Jobs:", theme))
        .child(
            Dropdown::new(CONCURRENCY_MENU, "Number of Jobs", labels, theme)
                .selected(selected)
                .open(view.is_menu_open(CONCURRENCY_MENU))
                .disabled(scene.work.concurrency_locked)
                .on_toggle(view.menu_toggle(CONCURRENCY_MENU, cx))
                .on_choose(move |index, window, cx| choose(&index, window, cx)),
        )
}

fn heading(
    view: &WorkspaceView,
    scene: &Scene,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> impl IntoElement {
    let can_group = scene.selection.can_group;
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(title_header("Input and File Order"))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    styled_button(
                        "group-titles",
                        "Group as one title",
                        Tone::Secondary,
                        can_group,
                        theme,
                    )
                    .debug_selector(move || {
                        if can_group {
                            "group-enabled".into()
                        } else {
                            "group-disabled".into()
                        }
                    })
                    .on_click(
                        cx.listener(|view, _, _, cx| {
                            view.dispatch(SessionIntent::GroupSelected, cx)
                        }),
                    ),
                )
                .children(selection_audio::selection_trigger(view, scene, theme, cx))
                .child(concurrency(view, scene, theme, cx)),
        )
}

fn list_toolbar(scene: &Scene, theme: &Theme, cx: &Context<WorkspaceView>) -> impl IntoElement {
    let titles = &scene.titles;
    let locked = titles.order_locked;
    let count = titles.titles.len();
    let sort = (count > 1).then(|| {
        let label = sort_label(titles.sort_direction);
        let next = match titles.sort_direction {
            SortDirection::Ascending => "sort-descending",
            SortDirection::None | SortDirection::Descending => "sort-ascending",
        };
        action_button(
            button("sort-toggle", label, Tone::Secondary, theme)
                .debug_selector(move || next.into()),
            !locked,
            cx.listener(|view, _, _, cx| view.dispatch(SessionIntent::ToggleSort, cx)),
        )
    });
    let restore = (titles.order_differs_from_import && !locked).then(|| {
        action_button(
            button(
                "restore-order",
                "Restore import order",
                Tone::Secondary,
                theme,
            )
            .debug_selector(|| "restore-order".into()),
            true,
            cx.listener(|view, _, _, cx| view.dispatch(SessionIntent::RestoreImportOrder, cx)),
        )
    });
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_row()
                .gap(px(8.0))
                .child(muted(list_counts(&titles.titles), theme).italic())
                .children(locked.then(|| muted("Order locked while processing", theme))),
        )
        .children(sort)
        .children(restore)
}

pub fn render(
    view: &WorkspaceView,
    scene: &Rc<Scene>,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> impl IntoElement {
    let has_rows = !scene.titles.titles.is_empty();
    let list_theme = *theme;
    let row_scene = Rc::clone(scene);
    let inspector_view = inspector_view(&scene.titles, &scene.selection);
    div()
        .id("left-column")
        .debug_selector(|| "left-column".into())
        .w(relative(0.4))
        .min_w(px(380.0))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .rounded(px(10.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_panel))
        .shadow_sm()
        .overflow_hidden()
        .on_drop(cx.listener(|view, paths: &ExternalPaths, _, cx| {
            view.import_paths(paths.paths(), cx);
        }))
        .child(
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(14.0))
                .child(heading(view, scene, theme, cx))
                .child(import::actions(view, scene, theme, cx))
                .children(import::notice(scene, theme))
                .child(list_toolbar(scene, theme, cx))
                .child(import::drop_zone(scene, theme, cx))
                .child(
                    focus_ring(div().id("file-list"), Ring::Inside, theme)
                        .role(Role::ListBox)
                        .accessibility_id("file-list")
                        .aria_label("Titles")
                        .aria_value(list_counts(&scene.titles.titles))
                        .key_context(FILE_LIST_CONTEXT)
                        .track_focus(&view.list_focus)
                        .on_action(select_all_listener(cx))
                        .on_action(cx.listener(|view, _: &SelectNextTitle, window, cx| {
                            view.navigate_list(NavTarget::Next, false, window, cx);
                        }))
                        .on_action(cx.listener(|view, _: &SelectPrevTitle, window, cx| {
                            view.navigate_list(NavTarget::Prev, false, window, cx);
                        }))
                        .on_action(cx.listener(|view, _: &ExtendSelectNextTitle, window, cx| {
                            view.navigate_list(NavTarget::Next, true, window, cx);
                        }))
                        .on_action(cx.listener(|view, _: &ExtendSelectPrevTitle, window, cx| {
                            view.navigate_list(NavTarget::Prev, true, window, cx);
                        }))
                        .on_action(cx.listener(|view, _: &PageUpTitles, window, cx| {
                            view.navigate_list(NavTarget::PageUp, false, window, cx)
                        }))
                        .on_action(cx.listener(|view, _: &PageDownTitles, window, cx| {
                            view.navigate_list(NavTarget::PageDown, false, window, cx)
                        }))
                        .on_action(cx.listener(|view, _: &SelectFirstTitle, window, cx| {
                            view.navigate_list(NavTarget::First, false, window, cx);
                        }))
                        .on_action(cx.listener(|view, _: &SelectLastTitle, window, cx| {
                            view.navigate_list(NavTarget::Last, false, window, cx);
                        }))
                        .on_action(cx.listener(|view, _: &RemoveSelectedTitle, _, cx| {
                            view.remove_selected_titles(cx);
                        }))
                        .on_action(cx.listener(|view, _: &ClearTitleSelection, window, cx| {
                            if !view.dismiss_audio(window, cx) {
                                view.clear_title_selection(cx);
                            }
                        }))
                        .when(has_rows, |list| list.flex_1())
                        .min_h(px(0.0))
                        .children(has_rows.then(|| {
                            scroll::list(
                                &view.file_list_state,
                                cx.processor(move |view, index, _, cx| {
                                    file_list::render_row(view, &row_scene, index, &list_theme, cx)
                                }),
                                theme,
                                cx,
                            )
                            .size_full()
                        })),
                ),
        )
        .child(inspector(&inspector_view, theme))
}
