use abb_engine::audio::{AudioHandling, AudioIntent, AudiobookFormat, CodecFamily};
use abb_engine::session::{
    AudioChoice, AudioChoiceFacts, FormatOption, SessionIntent, SizeEstimate, TitleAudio, TitlePlan,
};
use gpui::{anchored, div, point, prelude::*, px, AnyElement, Context, Edges, SharedString};

use super::default_audio::{AudioTarget, Disclosure, Editor};
use super::text::{channel_label, format_file_size};
use super::WorkspaceView;
use crate::theme::{color, Theme};
use crate::ui::{
    action_button, button, compact, focusable, muted, overlay, panel, Layer, Tone, LABEL_TEXT,
};

const BITRATES: [u16; 10] = [32, 48, 64, 80, 96, 128, 160, 192, 256, 320];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioCopy {
    pub needs_choice: bool,
    pub kept: bool,
    pub glyph: &'static str,
    pub summary: String,
    pub heading: String,
    pub body: String,
}

pub fn format_label(format: AudiobookFormat) -> &'static str {
    match format {
        AudiobookFormat::M4b => "M4B",
        AudiobookFormat::M4aOpus => "M4A",
        AudiobookFormat::MkaOpus => "MKA",
    }
}

pub fn codec_label(family: CodecFamily) -> &'static str {
    match family {
        CodecFamily::Aac => "AAC",
        CodecFamily::Opus => "Opus",
    }
}

pub(super) fn format_with_codec(options: &[FormatOption], format: AudiobookFormat) -> String {
    let codec = options
        .iter()
        .find(|option| option.format == format)
        .map_or("", |option| codec_label(option.codec_family));
    format!("{} · {codec}", format_label(format))
}

pub fn intent_label(intent: AudioIntent) -> &'static str {
    match intent {
        AudioIntent::Auto => "Default",
        AudioIntent::Preserve => "Keep original audio",
        AudioIntent::Encode => "User Preference",
    }
}

fn choose_copy(heading: &str, body: String) -> AudioCopy {
    AudioCopy {
        needs_choice: true,
        kept: false,
        glyph: "i",
        summary: "Choose audio".into(),
        heading: heading.into(),
        body,
    }
}

pub fn audio_copy(title: &TitleAudio) -> AudioCopy {
    let codec = codec_label(title.facts.codec_family);
    let format = format_label(title.request.format());
    let target = match title.request.intent {
        AudioIntent::Encode => format!("{codec} · {format}"),
        AudioIntent::Auto | AudioIntent::Preserve => {
            format!("{} · {format}", intent_label(title.request.intent))
        }
    };
    let info = |heading: String, body: String| AudioCopy {
        needs_choice: false,
        kept: false,
        glyph: "i",
        summary: target.clone(),
        heading,
        body,
    };
    match &title.plan {
        TitlePlan::ChoiceRequired => choose_copy(
            "Choose this title’s audio",
            "These sources had different audio settings. Choose settings for this title or \
             apply App Settings."
                .into(),
        ),
        TitlePlan::Failed { message, .. } => choose_copy("Choose audio settings", message.clone()),
        TitlePlan::Pending => info("Audio plan".into(), "Checking source audio…".into()),
        TitlePlan::Resolved { plan } => match plan.handling {
            AudioHandling::Preserve => AudioCopy {
                needs_choice: false,
                kept: true,
                glyph: "✓",
                summary: format!("Pass-through · {format}"),
                heading: "Keeping original audio".into(),
                body: "Audio stays unchanged. Tags, artwork and chapters will be updated.".into(),
            },
            AudioHandling::Encode { .. } => info(
                format!("Using {codec} with {format}"),
                format!(
                    "Convert {} to {codec} and save as {format}.",
                    plan.source_codec
                ),
            ),
        },
    }
}

pub fn estimate_text(estimate: Option<&SizeEstimate>) -> Option<String> {
    match estimate? {
        SizeEstimate::Bytes { bytes } => {
            Some(format!("Est. ~ {}", format_file_size(*bytes as f64)))
        }
        SizeEstimate::VariesWithAudio => Some("Size varies with audio".into()),
    }
}

pub fn bitrate_options(facts: &AudioChoiceFacts) -> Vec<u16> {
    let mut options: Vec<u16> = BITRATES
        .into_iter()
        .filter(|rate| (facts.bitrate_kbps_min..=facts.bitrate_kbps_max).contains(rate))
        .collect();
    if !options.contains(&facts.bitrate_kbps) {
        options.push(facts.bitrate_kbps);
        options.sort_unstable();
    }
    options
}

pub fn editor_rows(
    view: &WorkspaceView,
    prefix: &str,
    title_ids: Vec<String>,
    choice: &AudioChoice,
    facts: &AudioChoiceFacts,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Vec<AnyElement> {
    let editor = Editor {
        prefix,
        link: &view.link,
        open: view.open_menu.as_deref(),
        toggle: &|id| view.menu_toggle(id, cx),
        label: muted,
        theme,
    };
    let disclosure = Disclosure {
        open: view.audio_advanced_open,
        on_toggle: Box::new(cx.listener(|view, _, _, cx| view.toggle_audio_advanced(cx))),
    };
    editor.rows_for(
        choice,
        facts,
        AudioTarget::Titles(title_ids),
        Some(disclosure),
    )
}

fn kv_row(label: &'static str, value: String, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .text_size(px(LABEL_TEXT))
        .child(muted(label, theme))
        .child(
            div()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(color(theme.text_primary))
                .child(SharedString::from(value)),
        )
        .into_any_element()
}

fn plan_facts(title: &TitleAudio, kept: bool, theme: &Theme) -> Option<AnyElement> {
    let TitlePlan::Resolved { plan } = &title.plan else {
        return None;
    };
    let handling = match plan.handling {
        AudioHandling::Preserve => "Pass-through",
        AudioHandling::Encode { .. } => "Re-encoded",
    };
    let opus = title.facts.codec_family == CodecFamily::Opus;
    let rate_label = if opus && !kept {
        "Opus input rate"
    } else {
        "Sample rate"
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .pt(px(8.0))
            .border_t_1()
            .border_color(color(theme.border_primary))
            .child(kv_row("Source audio", handling.into(), theme))
            .child(kv_row(
                rate_label,
                format!("{} kHz", f64::from(plan.sample_rate) / 1000.0),
                theme,
            ))
            .child(kv_row(
                "Channels",
                channel_label(u32::from(plan.channels)),
                theme,
            ))
            .children(plan.reason.clone().map(|reason| muted(reason, theme)))
            .children((opus && !kept).then(|| muted("Opus playback uses a 48 kHz clock.", theme)))
            .into_any_element(),
    )
}

fn opus_compatibility(
    title: &TitleAudio,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<AnyElement> {
    if title.facts.codec_family != CodecFamily::Opus {
        return None;
    }
    let (note, url) = match title.request.format() {
        AudiobookFormat::MkaOpus => (
            "Use with VLC or another Matroska-capable player. Apple and browser clients may need \
             transcoding.",
            "https://www.videolan.org/vlc/features.html",
        ),
        AudiobookFormat::M4aOpus | AudiobookFormat::M4b => (
            "For Opus in Audiobookshelf, try M4A first. Confirm direct playback and chapters on \
             your device.",
            "https://www.audiobookshelf.org/docs/faq/server/",
        ),
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(muted(note, theme))
            .child(focusable(
                div()
                    .id("audio-compat-link")
                    .text_size(px(LABEL_TEXT))
                    .text_color(color(theme.text_link))
                    .underline()
                    .cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if let Err(error) = crate::platform::open_url(url) {
                            view.link
                                .refuse(format!("Could not open compatibility page: {error}"), cx);
                        }
                    }))
                    .child("Player compatibility"),
                theme,
            ))
            .into_any_element(),
    )
}

pub fn apply_defaults_link(
    id: impl Into<gpui::ElementId>,
    selector: &'static str,
    title_ids: Vec<String>,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let link = div()
        .id(id)
        .debug_selector(move || selector.into())
        .self_start()
        .text_size(px(LABEL_TEXT))
        .text_color(color(theme.text_link))
        .underline()
        .cursor_pointer()
        .on_click(cx.listener(move |view, _, _, cx| {
            view.dispatch(
                SessionIntent::ApplyDefaultAudio {
                    title_ids: title_ids.clone(),
                },
                cx,
            );
        }))
        .child("Apply App Settings");
    focusable(link, theme)
}

pub fn title_panel(
    view: &WorkspaceView,
    index: usize,
    title_id: &str,
    title: &TitleAudio,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let copy = audio_copy(title);
    let ids = vec![title_id.to_string()];
    let card = panel(theme)
        .id(("audio-panel", index))
        .debug_selector(|| "audio-panel".into())
        .occlude()
        .w(px(380.0))
        .shadow_md()
        .border_color(color(if copy.needs_choice {
            theme.text_error
        } else {
            theme.border_secondary
        }))
        .on_mouse_down_out(cx.listener(|view, _, _, cx| {
            if view.open_menu.is_none() {
                view.close_audio_panel(cx);
            }
        }))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(SharedString::from(copy.heading)),
                )
                .child(action_button(
                    compact(button(
                        ("audio-panel-close", index),
                        "×",
                        Tone::Ghost,
                        theme,
                    ))
                    .debug_selector(|| "audio-panel-close".into()),
                    true,
                    cx.listener(|view, _, _, cx| view.close_audio_panel(cx)),
                )),
        )
        .child(muted(copy.body, theme))
        .child(apply_defaults_link(
            ("audio-apply-defaults", index),
            "audio-apply-defaults",
            ids,
            theme,
            cx,
        ))
        .children(editor_rows(
            view,
            &format!("audio-{index}"),
            vec![title_id.to_string()],
            &title.choice,
            &title.facts,
            theme,
            cx,
        ))
        .children(plan_facts(title, copy.kept, theme))
        .children(opus_compatibility(title, theme, cx));
    overlay(
        card,
        Layer::Popup(
            anchored()
                .offset(point(px(0.0), px(26.0)))
                .snap_to_window_with_margin(Edges::all(px(12.0))),
        ),
        theme,
    )
    .into_any_element()
}

#[cfg(test)]
#[path = "audio_tests.rs"]
mod tests;
