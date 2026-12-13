use abb_engine::output_artifact::CollisionPolicy;
use abb_engine::session::CollisionReview;
use gpui::{
    div, prelude::*, px, relative, AnyElement, Context, Div, ElementId, IntoElement, SharedString,
    Stateful,
};

use super::{TitleRow, TracerView, WorkRow};
use crate::theme::{color, Theme};

pub const EMPTY_LIST: &str = "Drop audio files or folders here, or choose Import.";
pub const QUIT_AGAIN: &str = "Press Quit again to quit AudioBook Boss.";

fn panel(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(12.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_panel))
}

fn button(id: impl Into<ElementId>, label: &'static str, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id.into())
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(color(theme.button_fill))
        .text_color(color(theme.text_inverse))
        .cursor_pointer()
        .child(label)
}

fn heading(text: &'static str) -> Div {
    div().font_weight(gpui::FontWeight::SEMIBOLD).child(text)
}

pub fn quit_reminder(theme: &Theme, reminder: Option<u32>) -> Option<AnyElement> {
    reminder.map(|_| {
        panel(theme)
            .debug_selector(|| "quit-reminder".into())
            .border_color(color(theme.border_focus))
            .child(QUIT_AGAIN)
            .into_any_element()
    })
}

pub fn refusal(
    theme: &Theme,
    refusal: Option<String>,
    cx: &Context<TracerView>,
) -> Option<AnyElement> {
    refusal.map(|message| {
        panel(theme)
            .debug_selector(|| "refusal-banner".into())
            .flex_row()
            .justify_between()
            .items_center()
            .border_color(color(theme.text_error))
            .child(div().child(message))
            .child(
                button("dismiss-refusal", "Dismiss", theme)
                    .debug_selector(|| "dismiss-refusal".into())
                    .on_click(cx.listener(|view, _, _, cx| view.link.dismiss_refusal(cx))),
            )
            .into_any_element()
    })
}

pub fn toolbar(
    theme: &Theme,
    can_encode: bool,
    output_dir: Option<&str>,
    cx: &Context<TracerView>,
) -> impl IntoElement {
    let encode = button("encode", "Encode", theme);
    let encode = if can_encode {
        encode
            .debug_selector(|| "encode-enabled".into())
            .on_click(cx.listener(|view, _, _, cx| view.encode(cx)))
    } else {
        encode
            .debug_selector(|| "encode-disabled".into())
            .opacity(0.5)
            .cursor_default()
    };
    let folder = output_dir.unwrap_or("No output folder chosen").to_string();
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            button("import", "Import", theme)
                .on_click(cx.listener(|view, _, _, cx| view.pick_imports(cx))),
        )
        .child(
            button("choose-output", "Output Folder", theme)
                .debug_selector(|| "choose-output".into())
                .on_click(cx.listener(|view, _, _, cx| view.pick_output_directory(cx))),
        )
        .child(encode)
        .child(
            div()
                .flex_1()
                .text_color(color(theme.text_secondary))
                .child(folder),
        )
}

pub fn submission_status(theme: &Theme, text: String) -> impl IntoElement {
    panel(theme)
        .debug_selector(|| "submission-status".into())
        .border_color(color(theme.border_secondary))
        .child(text)
}

pub fn collision_review(
    theme: &Theme,
    review: Option<CollisionReview>,
    cx: &Context<TracerView>,
) -> Option<AnyElement> {
    review.map(|review| {
        let review_id = review.review_id;
        let count = review.outputs.len();
        let prompt = format!(
            "{count} existing output {} found. Choose how to continue:",
            if count == 1 { "file" } else { "files" }
        );
        panel(theme)
            .debug_selector(|| "collision-review".into())
            .border_color(color(theme.border_focus))
            .child(div().child(prompt))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .child(
                        button("collision-overwrite", "Overwrite", theme).on_click(cx.listener(
                            move |view, _, _, cx| {
                                view.resolve_collision(
                                    review_id,
                                    CollisionPolicy::ReplaceExisting,
                                    cx,
                                );
                            },
                        )),
                    )
                    .child(
                        button("collision-skip", "Skip", theme).on_click(cx.listener(
                            move |view, _, _, cx| {
                                view.resolve_collision(
                                    review_id,
                                    CollisionPolicy::SkipExisting,
                                    cx,
                                );
                            },
                        )),
                    )
                    .child(button("collision-cancel", "Cancel", theme).on_click(
                        cx.listener(move |view, _, _, cx| view.cancel_collision(review_id, cx)),
                    )),
            )
            .into_any_element()
    })
}

pub fn input_notice(theme: &Theme, text: String) -> impl IntoElement {
    panel(theme)
        .debug_selector(|| "input-notice".into())
        .border_color(color(theme.border_secondary))
        .children(
            text.lines()
                .map(|line| div().child(SharedString::from(line.to_string())))
                .collect::<Vec<_>>(),
        )
}

pub fn title_list(theme: &Theme, rows: Vec<TitleRow>) -> impl IntoElement {
    let list = panel(theme).child(heading("Titles"));
    if rows.is_empty() {
        return list.child(
            div()
                .debug_selector(|| "empty-list".into())
                .text_color(color(theme.text_secondary))
                .child(EMPTY_LIST),
        );
    }
    list.children(rows.into_iter().map(|row| {
        let files = if row.files == 1 {
            "1 file".to_string()
        } else {
            format!("{} files", row.files)
        };
        div()
            .debug_selector(|| "title-row".into())
            .flex()
            .flex_row()
            .gap(px(12.0))
            .child(div().flex_1().child(row.name))
            .child(div().text_color(color(theme.text_secondary)).child(files))
            .child(
                div()
                    .text_color(color(theme.text_secondary))
                    .child(row.status),
            )
            .child(
                div()
                    .text_color(color(theme.text_secondary))
                    .child(row.duration),
            )
    }))
}

fn progress(theme: &Theme, fraction: f32) -> impl IntoElement {
    div()
        .debug_selector(|| "work-progress-track".into())
        .h(px(6.0))
        .w_full()
        .rounded(px(3.0))
        .bg(color(theme.progress_track))
        .child(
            div()
                .debug_selector(|| "work-progress-fill".into())
                .h_full()
                .w(relative(fraction))
                .rounded(px(3.0))
                .bg(color(theme.progress_fill)),
        )
}

fn work_row(
    theme: &Theme,
    index: usize,
    row: WorkRow,
    cx: &Context<TracerView>,
) -> impl IntoElement {
    let header = div()
        .flex()
        .flex_row()
        .gap(px(12.0))
        .items_center()
        .child(div().flex_1().child(row.title))
        .child(
            div()
                .text_color(color(theme.text_secondary))
                .child(row.message),
        );
    let operation_id = row.operation_id;
    let header = if row.cancellable {
        header.child(
            button(("cancel-work", index), "Cancel", theme)
                .debug_selector(|| "cancel-work".into())
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.link.cancel_work_operation(operation_id.clone(), cx)
                })),
        )
    } else {
        header
    };
    div()
        .debug_selector(|| "work-row".into())
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(header)
        .child(progress(theme, row.fraction))
}

pub fn work_center(
    theme: &Theme,
    rows: Vec<WorkRow>,
    cx: &Context<TracerView>,
) -> impl IntoElement {
    let center = panel(theme).child(heading("Work Center"));
    if rows.is_empty() {
        return center.child(
            div()
                .text_color(color(theme.text_secondary))
                .child("No work running."),
        );
    }
    center.children(
        rows.into_iter()
            .enumerate()
            .map(|(index, row)| work_row(theme, index, row, cx).into_any_element())
            .collect::<Vec<_>>(),
    )
}
