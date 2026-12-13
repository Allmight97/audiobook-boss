use std::collections::BTreeSet;

use abb_engine::audio::AudioFile;
use abb_engine::session::{SelectionSnapshot, SourceSnapshot, TitlesSnapshot};
use gpui::{div, prelude::*, px, IntoElement, SharedString};

use super::text::{basename, format_bitrate, format_file_size};
use crate::theme::{color, Theme};

const UNKNOWN: &str = "---";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspectorContext {
    Empty,
    Single { name: String, position: String },
    Multi { count: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectorView {
    pub context: InspectorContext,
    pub bitrate: String,
    pub sample_rate: String,
    pub channels: String,
    pub codec: String,
    pub decoder: String,
    pub file_size: String,
    pub companions: String,
    pub companions_title: String,
    pub combined_size: String,
}

impl InspectorView {
    fn blank(context: InspectorContext, combined_size: String) -> Self {
        Self {
            context,
            bitrate: UNKNOWN.into(),
            sample_rate: UNKNOWN.into(),
            channels: UNKNOWN.into(),
            codec: UNKNOWN.into(),
            decoder: UNKNOWN.into(),
            file_size: UNKNOWN.into(),
            companions: UNKNOWN.into(),
            companions_title: String::new(),
            combined_size,
        }
    }

    pub fn properties(&self) -> [(&'static str, &str); 8] {
        [
            ("Bitrate:", &self.bitrate),
            ("Sample Rate:", &self.sample_rate),
            ("Channels:", &self.channels),
            ("Codec:", &self.codec),
            ("Decoder:", &self.decoder),
            ("File Size:", &self.file_size),
            ("Supplemental:", &self.companions),
            ("Combined Size:", &self.combined_size),
        ]
    }
}

fn companion_summary(sources: &[&SourceSnapshot]) -> (String, String) {
    let pdfs: usize = sources.iter().map(|source| source.companions.len()).sum();
    let names: BTreeSet<&str> = sources
        .iter()
        .flat_map(|source| source.companions.iter().map(String::as_str))
        .collect();
    let title = names.into_iter().collect::<Vec<_>>().join(", ");
    let text = match (sources.len(), pdfs) {
        (0, _) => UNKNOWN.to_string(),
        (_, 0) => "None".to_string(),
        (1, 1) if title.is_empty() => "PDF attached".to_string(),
        (1, 1) => title.clone(),
        (1, many) => format!("{many} PDFs attached"),
        (files, count) => {
            let text = format!(
                "{count} {} across {files} selected files",
                if count == 1 { "PDF" } else { "PDFs" }
            );
            return (text.clone(), text);
        }
    };
    (text, title)
}

fn optional_text(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or_else(|| "N/A".to_string(), str::to_string)
}

fn shared_text(files: &[&AudioFile], pick: impl Fn(&AudioFile) -> Option<&str>) -> String {
    let values: Option<BTreeSet<&str>> = files
        .iter()
        .map(|file| pick(file).map(str::trim).filter(|value| !value.is_empty()))
        .collect();
    match values {
        Some(values) if values.len() == 1 => values.into_iter().collect(),
        Some(_) | None => "Mixed".to_string(),
    }
}

fn single(file: &AudioFile, position: String, combined: String) -> InspectorView {
    let context = InspectorContext::Single {
        name: basename(file),
        position,
    };
    let Some(probed) = file.probed() else {
        return InspectorView::blank(context, combined);
    };
    InspectorView {
        bitrate: format_bitrate(probed.bitrate),
        sample_rate: probed
            .sample_rate
            .filter(|rate| *rate > 0)
            .map_or("N/A".to_string(), |rate| format!("{rate} Hz")),
        channels: probed
            .channels
            .filter(|channels| *channels > 0)
            .map_or("N/A".to_string(), |channels| format!("{channels} ch")),
        codec: optional_text(probed.codec_label.as_deref()),
        decoder: optional_text(Some(&probed.selected_decoder)),
        file_size: if probed.size > 0.0 {
            format_file_size(probed.size)
        } else {
            "N/A".to_string()
        },
        ..InspectorView::blank(context, combined)
    }
}

pub fn inspector_view(titles: &TitlesSnapshot, selection: &SelectionSnapshot) -> InspectorView {
    let combined = if titles.titles.is_empty() {
        "--- MB".to_string()
    } else {
        format_file_size(titles.total_size_bytes)
    };
    let rows: Vec<(usize, &SourceSnapshot)> = titles
        .titles
        .iter()
        .enumerate()
        .flat_map(|(index, title)| title.sources.iter().map(move |source| (index, source)))
        .collect();
    let chosen: Vec<(usize, &SourceSnapshot)> = rows
        .iter()
        .enumerate()
        .filter(|(_, (title, _))| selection.selected_indices.contains(title))
        .map(|(position, (_, source))| (position, *source))
        .collect();
    let sources: Vec<&SourceSnapshot> = chosen.iter().map(|(_, source)| *source).collect();
    let (companions, companions_title) = companion_summary(&sources);
    let mut view = match chosen.as_slice() {
        [] => return InspectorView::blank(InspectorContext::Empty, combined),
        [(position, source)] => single(
            &source.file,
            format!("{} of {}", position + 1, rows.len()),
            combined,
        ),
        many => {
            let files: Vec<&AudioFile> = sources.iter().map(|source| &source.file).collect();
            InspectorView {
                codec: shared_text(&files, |file| {
                    file.probed()
                        .and_then(|probed| probed.codec_label.as_deref())
                }),
                decoder: shared_text(&files, |file| {
                    file.probed().map(|probed| probed.selected_decoder.as_str())
                }),
                ..InspectorView::blank(InspectorContext::Multi { count: many.len() }, combined)
            }
        }
    };
    view.companions = companions;
    view.companions_title = companions_title;
    view
}

fn context_line(view: &InspectorView, theme: &Theme) -> gpui::Div {
    let line = div()
        .debug_selector(|| "inspector-context".into())
        .flex()
        .flex_row()
        .gap(px(8.0))
        .text_sm();
    match &view.context {
        InspectorContext::Empty => line
            .text_color(color(theme.text_muted))
            .child("No file selected"),
        InspectorContext::Single { name, position } => line
            .child(
                div()
                    .flex_1()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(SharedString::from(name.clone())),
            )
            .child(
                div()
                    .text_color(color(theme.text_muted))
                    .child(SharedString::from(position.clone())),
            ),
        InspectorContext::Multi { count } => line
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(SharedString::from(format!("{count} files selected"))),
    }
}

pub fn render(view: &InspectorView, theme: &Theme) -> impl IntoElement {
    let rows = view.properties().map(|(label, value)| {
        div()
            .flex()
            .flex_row()
            .gap(px(8.0))
            .text_xs()
            .child(
                div()
                    .w(px(96.0))
                    .flex_none()
                    .text_color(color(theme.text_muted))
                    .child(label),
            )
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(SharedString::from(value.to_string())),
            )
    });
    div()
        .debug_selector(|| "file-inspector".into())
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(12.0))
        .border_t_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_panel))
        .child(context_line(view, theme))
        .child(div().flex().flex_col().gap(px(2.0)).children(rows))
}

#[cfg(test)]
#[path = "inspector_tests.rs"]
mod tests;
