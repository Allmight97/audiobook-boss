use abb_engine::metadata_lookup::{MetadataSource, OnlineMetadataResult};
use abb_engine::session::{LookupSnapshot, SessionIntent};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};

use super::formatting::{
    format_duration_hours, format_publication_date, format_series_summary, joined_or_dash,
    source_label,
};
use super::MetadataLookupModal;
use crate::theme::{color, Theme};
use crate::ui::cover_cache::{cover_thumb, CoverEntry};
use crate::ui::scroll::scroll_y;
use crate::ui::{action_button, button, compact, muted, said, Tone, LABEL_TEXT};

const COVER_THUMB_SIZE: f32 = 56.0;

pub(super) fn render_results(
    modal: &MetadataLookupModal,
    lookup: &LookupSnapshot,
    theme: &Theme,
    cx: &mut Context<MetadataLookupModal>,
) -> AnyElement {
    let empty =
        (lookup.has_searched && lookup.results.is_empty()).then(|| empty_results(theme, cx));
    let revision = lookup.revision;
    let cards: Vec<AnyElement> = lookup
        .results
        .iter()
        .enumerate()
        .map(|(index, result)| result_card(modal, index, result, revision, theme, cx))
        .collect();
    scroll_y(
        "metadata-lookup-results",
        div()
            .max_h(px(420.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(empty)
            .children(cards),
        theme,
    )
    .into_any_element()
}

fn empty_results(theme: &Theme, cx: &Context<MetadataLookupModal>) -> AnyElement {
    div()
        .debug_selector(|| "metadata-lookup-empty".into())
        .flex()
        .flex_col()
        .items_start()
        .gap(px(6.0))
        .p(px(12.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .child(muted("No online matches found.", theme))
        .child(
            div()
                .text_xs()
                .text_color(color(theme.text_secondary))
                .child(said(
                    "Older CD-era or rare audiobook editions may not be indexed. Use manual \
                     entry to finish metadata for this file.",
                )),
        )
        .child(action_button(
            button(
                "metadata-lookup-manual-entry",
                "Use Manual Entry",
                Tone::Secondary,
                theme,
            )
            .debug_selector(|| "metadata-lookup-manual-entry".into()),
            true,
            cx.listener(|view, _, _, cx| view.dispatch(SessionIntent::LookupClose, cx)),
        ))
        .into_any_element()
}

fn meta_line(text: String, theme: &Theme) -> AnyElement {
    div()
        .text_size(px(LABEL_TEXT))
        .text_color(color(theme.text_secondary))
        .child(said(text))
        .into_any_element()
}

fn source_badge(result: &OnlineMetadataResult, theme: &Theme) -> AnyElement {
    let text_color = if result.source == MetadataSource::Openlibrary {
        theme.text_muted
    } else {
        theme.text_secondary
    };
    div()
        .flex_none()
        .px(px(7.0))
        .py(px(1.0))
        .rounded_full()
        .border_1()
        .border_color(color(theme.border_secondary))
        .text_size(px(11.0))
        .text_color(color(text_color))
        .child(said(source_label(result)))
        .into_any_element()
}

fn failed_cover(
    address: String,
    index: usize,
    title: &str,
    theme: &Theme,
    cx: &mut Context<MetadataLookupModal>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.))
        .child(muted("No cover", theme))
        .child(action_button(
            compact(button(
                ("retry-cover", index),
                "Retry",
                Tone::Secondary,
                theme,
            ))
            .accessibility_label(format!("Retry cover for result {}: {}", index + 1, title))
            .debug_selector(|| "lookup-retry-cover".into())
            .w(px(COVER_THUMB_SIZE)),
            true,
            cx.listener(move |modal, _, _, cx| {
                modal
                    .covers
                    .update(cx, |cache, cx| cache.retry(&address, cx));
            }),
        ))
        .into_any_element()
}

fn result_card(
    modal: &MetadataLookupModal,
    index: usize,
    result: &OnlineMetadataResult,
    revision: u64,
    theme: &Theme,
    cx: &mut Context<MetadataLookupModal>,
) -> AnyElement {
    let thumb = if let Some(address) = result
        .cover
        .as_ref()
        .filter(|address| modal.covers.read(cx).entry(address) == Some(&CoverEntry::Failed))
    {
        failed_cover(address.clone(), index, &result.title, theme, cx)
    } else {
        cover_thumb(
            &modal.covers,
            result.cover.as_deref(),
            &result.title,
            COVER_THUMB_SIZE,
            theme,
            cx,
        )
    };
    let published = format!(
        "Publication {} • Length: {}",
        format_publication_date(result.published_date.as_deref()),
        format_duration_hours(result.duration_seconds)
    );
    let details = div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .child(
            div()
                .pb(px(2.0))
                .text_size(px(13.5))
                .font_weight(FontWeight::SEMIBOLD)
                .child(said(result.title.clone())),
        )
        .child(meta_line(joined_or_dash("Author", &result.authors), theme))
        .child(meta_line(
            joined_or_dash("Narrator", &result.narrators),
            theme,
        ))
        .child(meta_line(format_series_summary(result), theme))
        .child(meta_line(published, theme))
        .child(div().pt(px(3.0)).flex().child(source_badge(result, theme)));
    let apply_button = action_button(
        compact(button(
            ("metadata-lookup-apply", index),
            "Use Metadata",
            Tone::Secondary,
            theme,
        ))
        .accessibility_label(format!(
            "Use Metadata from result {}: {}",
            index + 1,
            result.title
        ))
        .debug_selector(move || format!("metadata-lookup-apply-{index}")),
        true,
        cx.listener(move |view, _, _, cx| {
            view.dispatch(SessionIntent::LookupApply { index, revision }, cx);
        }),
    );
    div()
        .id(("metadata-lookup-result", index))
        .debug_selector(move || format!("metadata-lookup-result-{index}"))
        .flex()
        .flex_row()
        .items_start()
        .gap(px(10.0))
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .child(thumb)
        .child(details)
        .child(div().flex_none().child(apply_button))
        .into_any_element()
}
