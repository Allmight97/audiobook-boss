use std::rc::Rc;

use abb_engine::audio::{AudioHandling, AudioIntent, AudiobookFormat, CodecFamily};
use abb_engine::session::{
    AudioChoice, AudioChoiceFacts, AudioEdit, SessionIntent, SizeEstimate, TitleAudio, TitlePlan,
};
use gpui::{div, prelude::*, px, AnyElement, App, Context, SharedString, Window};

use super::text::{channel_label, format_file_size};
use super::WorkspaceView;
use crate::theme::{color, Theme};
use crate::ui::dropdown::Dropdown;
use crate::ui::{action_button, button, muted, panel, Tone};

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

pub(super) type Apply = Rc<dyn Fn(&AudioEdit, &mut Window, &mut App)>;

struct Picker<T> {
    id: String,
    label: &'static str,
    values: Vec<T>,
    current: T,
    name: Box<dyn Fn(T) -> String>,
    edit: fn(T) -> AudioEdit,
}

fn field<T: Copy + PartialEq + 'static>(
    view: &WorkspaceView,
    picker: Picker<T>,
    apply: &Apply,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let Picker {
        id,
        label,
        values,
        current,
        name,
        edit,
    } = picker;
    let labels = values
        .iter()
        .map(|value| SharedString::from(name(*value)))
        .collect();
    let selected = values.iter().position(|value| *value == current);
    let apply = Rc::clone(apply);
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(div().w(px(110.0)).child(muted(label, theme)))
        .child(
            Dropdown::new(id.clone(), label, labels, theme)
                .selected(selected)
                .open(view.is_menu_open(&id))
                .on_toggle(view.menu_toggle(id, cx))
                .on_choose(move |index, window, cx| {
                    if let Some(value) = values.get(index).copied() {
                        apply(&edit(value), window, cx);
                    }
                }),
        )
        .into_any_element()
}

pub fn editor(
    view: &WorkspaceView,
    prefix: &str,
    choice: &AudioChoice,
    facts: &AudioChoiceFacts,
    apply: Apply,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let options = facts.format_options.clone();
    let format = field(
        view,
        Picker {
            id: format!("{prefix}-format"),
            label: "Format",
            values: options.iter().map(|option| option.format).collect(),
            current: choice.format,
            name: Box::new(move |format| {
                let codec = options
                    .iter()
                    .find(|option| option.format == format)
                    .map_or("", |option| codec_label(option.codec_family));
                format!("{} · {codec}", format_label(format))
            }),
            edit: AudioEdit::Format,
        },
        &apply,
        theme,
        cx,
    );
    let intent = field(
        view,
        Picker {
            id: format!("{prefix}-intent"),
            label: "Audio",
            values: facts.intent_options.clone(),
            current: choice.intent,
            name: Box::new(|intent| intent_label(intent).to_string()),
            edit: AudioEdit::Intent,
        },
        &apply,
        theme,
        cx,
    );
    let bitrate = (choice.intent != AudioIntent::Preserve).then(|| {
        field(
            view,
            Picker {
                id: format!("{prefix}-bitrate"),
                label: "Bitrate",
                values: bitrate_options(facts),
                current: facts.bitrate_kbps,
                name: Box::new(|rate| format!("{rate} kbps")),
                edit: AudioEdit::Bitrate,
            },
            &apply,
            theme,
            cx,
        )
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(format)
        .child(intent)
        .children(bitrate)
        .into_any_element()
}

fn plan_facts(title: &TitleAudio, theme: &Theme) -> Option<AnyElement> {
    let TitlePlan::Resolved { plan } = &title.plan else {
        return None;
    };
    let handling = match plan.handling {
        AudioHandling::Preserve => "Pass-through",
        AudioHandling::Encode { .. } => "Re-encoded",
    };
    let line = |label: &str, value: String| muted(format!("{label}: {value}"), theme);
    Some(
        div()
            .flex()
            .flex_col()
            .child(line("Source audio", handling.into()))
            .child(line(
                "Sample rate",
                format!("{} kHz", f64::from(plan.sample_rate) / 1000.0),
            ))
            .child(line("Channels", channel_label(u32::from(plan.channels))))
            .children(plan.reason.clone().map(|reason| muted(reason, theme)))
            .into_any_element(),
    )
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
    let apply_ids = ids.clone();
    let apply: Apply = Rc::new(cx.listener(move |view, edit: &AudioEdit, _, cx| {
        let title_ids = apply_ids.clone();
        view.dispatch(
            SessionIntent::SetTitleAudio {
                title_ids,
                edit: *edit,
            },
            cx,
        );
    }));
    panel(theme)
        .debug_selector(|| "audio-panel".into())
        .border_color(color(if copy.needs_choice {
            theme.text_error
        } else {
            theme.border_focus
        }))
        .child(
            div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(SharedString::from(copy.heading)),
        )
        .child(muted(copy.body, theme))
        .child(action_button(
            button(
                ("audio-apply-defaults", index),
                "Apply App Settings",
                Tone::Secondary,
                theme,
            )
            .debug_selector(|| "audio-apply-defaults".into()),
            true,
            cx.listener(move |view, _, _, cx| {
                view.dispatch(
                    SessionIntent::ApplyDefaultAudio {
                        title_ids: ids.clone(),
                    },
                    cx,
                );
            }),
        ))
        .child(editor(
            view,
            &format!("audio-{index}"),
            &title.choice,
            &title.facts,
            apply,
            theme,
            cx,
        ))
        .children(plan_facts(title, theme))
        .into_any_element()
}

#[cfg(test)]
#[path = "audio_tests.rs"]
mod tests;
