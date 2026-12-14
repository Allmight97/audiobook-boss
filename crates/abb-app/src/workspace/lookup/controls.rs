use abb_engine::session::{LookupApplyMode, LookupSnapshot, LookupSource, SessionIntent};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::MetadataLookupModal;
use crate::theme::Theme;
use crate::ui::dropdown::Dropdown;
use crate::ui::{action_button, bind_click, button, checkbox_row, muted, styled_button, Tone};

const SOURCE_MENU: &str = "metadata-lookup-source";
const APPLY_MODE_MENU: &str = "metadata-lookup-apply-mode";

const SOURCES: [(LookupSource, &str); 3] = [
    (LookupSource::Auto, "Auto (All Sources)"),
    (LookupSource::Audnexus, "Audnexus"),
    (LookupSource::Openlibrary, "OpenLibrary"),
];

pub(super) fn render_controls(
    modal: &MetadataLookupModal,
    lookup: &LookupSnapshot,
    theme: &Theme,
    cx: &Context<MetadataLookupModal>,
) -> AnyElement {
    let replace_toggle = cx.listener(|view, replace: &bool, _, cx| {
        view.dispatch(
            SessionIntent::LookupSetReplaceCover { replace: *replace },
            cx,
        );
    });
    let skip = bind_click(
        styled_button(
            "metadata-lookup-skip",
            "Skip",
            Tone::Secondary,
            lookup.is_queue_mode,
            theme,
        )
        .debug_selector(|| "metadata-lookup-skip".into()),
        lookup.is_queue_mode,
        cx.listener(|view, _, _, cx| {
            view.dispatch(SessionIntent::LookupSkip, cx);
        }),
    );
    let search = action_button(
        button("metadata-lookup-search", "Search", Tone::Primary, theme)
            .debug_selector(|| "metadata-lookup-search".into()),
        true,
        cx.listener(|view, _, _, cx| {
            view.dispatch(SessionIntent::LookupSearch, cx);
        }),
    );
    let options = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(source_dropdown(modal, lookup.source, theme, cx))
        .child(apply_mode_dropdown(modal, lookup, theme, cx))
        .child(
            div()
                .debug_selector(|| "metadata-lookup-replace-cover".into())
                .child(checkbox_row(
                    "metadata-lookup-cover-toggle",
                    "Replace cover art",
                    lookup.replace_cover,
                    theme,
                    move |replace, window, cx| replace_toggle(&replace, window, cx),
                )),
        );
    let actions = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(skip)
        .child(search);
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(query_fields(modal, theme))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(options)
                .child(actions),
        )
        .into_any_element()
}

fn query_fields(modal: &MetadataLookupModal, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .gap(px(8.0))
        .child(labeled_field(
            "Title",
            modal.title_query.render(theme),
            theme,
        ))
        .child(labeled_field(
            "Author",
            modal.author_query.render(theme),
            theme,
        ))
        .into_any_element()
}

fn labeled_field(label: &'static str, input: AnyElement, theme: &Theme) -> AnyElement {
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(muted(label, theme))
        .child(input)
        .into_any_element()
}

fn source_dropdown(
    modal: &MetadataLookupModal,
    current: LookupSource,
    theme: &Theme,
    cx: &Context<MetadataLookupModal>,
) -> AnyElement {
    let labels = SOURCES
        .iter()
        .map(|(_, label)| SharedString::from(*label))
        .collect();
    let selected = SOURCES.iter().position(|(source, _)| *source == current);
    let choose = cx.listener(|view, index: &usize, _, cx| {
        if let Some((source, _)) = SOURCES.get(*index).copied() {
            view.dispatch(SessionIntent::LookupSetSource { source }, cx);
        }
    });
    Dropdown::new(SOURCE_MENU, "Source", labels, theme)
        .selected(selected)
        .open(modal.is_menu_open(SOURCE_MENU))
        .on_toggle(modal.menu_toggle(SOURCE_MENU, cx))
        .on_choose(move |index, window, cx| choose(&index, window, cx))
        .into_any_element()
}

fn apply_mode_dropdown(
    modal: &MetadataLookupModal,
    lookup: &LookupSnapshot,
    theme: &Theme,
    cx: &Context<MetadataLookupModal>,
) -> AnyElement {
    let mut options = vec![(
        LookupApplyMode::Current,
        if lookup.is_queue_mode {
            "Apply to current file"
        } else {
            "Apply to file"
        },
    )];
    if lookup.is_queue_mode {
        options.push((LookupApplyMode::Queue, "Apply & next in queue"));
    }
    let labels = options
        .iter()
        .map(|(_, label)| SharedString::from(*label))
        .collect();
    let selected = options
        .iter()
        .position(|(mode, _)| *mode == lookup.apply_mode)
        .or(Some(0));
    let modes: Vec<LookupApplyMode> = options.into_iter().map(|(mode, _)| mode).collect();
    let choose = cx.listener(move |view, index: &usize, _, cx| {
        if let Some(mode) = modes.get(*index).copied() {
            view.dispatch(SessionIntent::LookupSetApplyMode { mode }, cx);
        }
    });
    Dropdown::new(APPLY_MODE_MENU, "Apply", labels, theme)
        .selected(selected)
        .open(modal.is_menu_open(APPLY_MODE_MENU))
        .on_toggle(modal.menu_toggle(APPLY_MODE_MENU, cx))
        .on_choose(move |index, window, cx| choose(&index, window, cx))
        .into_any_element()
}
