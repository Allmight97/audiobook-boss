mod bitrate;
use std::rc::Rc;

use abb_engine::audio::{
    AudioIntent, BitrateModeKind, ChannelConfig, CodecFamily, EncoderType, FaacProfile,
    SampleRateConfig, FAAC_QUALITY_PRESETS,
};
use abb_engine::session::{
    AudioChoice, AudioChoiceFacts, AudioEdit, AudioField, AudioRefusal, AudioSnapshot,
    FaacRateControl, SessionIntent,
};
use gpui::{div, prelude::*, px, AnyElement, Div, Role, SharedString};

use super::audio::{format_with_codec, intent_label};
use crate::link::SessionLink;
use crate::theme::{color, Theme};
use crate::ui::dropdown::{Dropdown, MenuToggle};
use crate::ui::split_button::ClickAction;
use crate::ui::{chip, focusable, muted, said, BODY_TEXT};

#[derive(Debug)]
pub(super) enum AudioTarget {
    Defaults,
    Titles(Vec<String>),
}

pub(super) struct Disclosure {
    pub open: bool,
    pub on_toggle: ClickAction,
}

pub(super) fn encoder_label(encoder: EncoderType) -> &'static str {
    match encoder {
        EncoderType::Auto => "Auto",
        EncoderType::AacAt => "Apple AAC",
        EncoderType::NativeAac => "Native AAC (NMR)",
        EncoderType::Faac => "FAAC",
        EncoderType::Opus => "Opus (libopus)",
    }
}

fn faac_profile_label(profile: FaacProfile) -> &'static str {
    match profile {
        FaacProfile::Auto => "Automatic",
        FaacProfile::AacLc => "AAC-LC",
        FaacProfile::HeAacV1 => "HE-AAC v1",
    }
}

fn native_speed_label(speed: u8, fastest: Option<u8>) -> String {
    if speed == 0 {
        "0 · Full search (default)".into()
    } else if fastest == Some(speed) {
        format!("{speed} · Fastest search")
    } else {
        speed.to_string()
    }
}

fn faac_rate_modes(allowed: &[BitrateModeKind]) -> Vec<FaacRateControl> {
    allowed
        .iter()
        .filter_map(|mode| match mode {
            BitrateModeKind::Abr => Some(FaacRateControl::Abr),
            BitrateModeKind::Vbr => Some(FaacRateControl::Vbr),
            BitrateModeKind::Cbr | BitrateModeKind::Cvbr => None,
        })
        .collect()
}

fn rate_control_label(control: FaacRateControl) -> &'static str {
    match control {
        FaacRateControl::Abr => "Average bitrate (ABR)",
        FaacRateControl::Vbr => "Variable quality (VBR)",
    }
}

pub(super) fn sample_rate_label(rate: SampleRateConfig) -> String {
    match rate {
        SampleRateConfig::Auto => "Auto (keep source)".into(),
        SampleRateConfig::Explicit(hz) => format!("{} kHz", f64::from(hz) / 1000.0),
    }
}

fn channels_label(channels: ChannelConfig) -> &'static str {
    match channels {
        ChannelConfig::Auto => "Auto (keep source)",
        ChannelConfig::Mono => "Mono (1 ch)",
        ChannelConfig::Stereo => "Stereo (2 ch)",
    }
}

fn encoding_summary(choice: &AudioChoice, facts: &AudioChoiceFacts) -> String {
    let encoder = encoder_label(facts.effective_encoder);
    let rate = if facts.effective_encoder == EncoderType::Faac
        && choice.faac_rate_control == FaacRateControl::Vbr
    {
        format!("Q{}", choice.faac_quality)
    } else {
        format!("{} kbps", facts.bitrate_kbps)
    };
    format!("{encoder} · {rate}")
}

fn readonly_profile_label(facts: &AudioChoiceFacts) -> &'static str {
    match facts.codec_family {
        CodecFamily::Opus => "Opus",
        CodecFamily::Aac => "AAC-LC",
    }
}

pub(super) fn refusal_text(refusal: &AudioRefusal) -> String {
    match refusal {
        AudioRefusal::Locked => "Audio settings are locked while work is running.".into(),
        AudioRefusal::NotAccepted { labels, .. } => format!(
            "Audio settings were not accepted for: {}",
            labels.join(", ")
        ),
    }
}

pub(super) struct Editor<'a> {
    pub mixed: &'a [AudioField],
    pub prefix: &'a str,
    pub link: &'a SessionLink,
    pub open: Option<&'a str>,
    pub toggle: &'a dyn Fn(SharedString) -> MenuToggle,
    pub label: fn(&'static str, &Theme) -> Div,
    pub theme: &'a Theme,
}

struct RowBuilder<'a> {
    editor: &'a Editor<'a>,
    target: Rc<AudioTarget>,
}

impl Editor<'_> {
    pub fn rows(&self, audio: &AudioSnapshot) -> Vec<AnyElement> {
        self.rows_for(
            &audio.defaults.choice,
            &audio.defaults.facts,
            AudioTarget::Defaults,
            None,
        )
    }

    pub fn rows_for(
        &self,
        choice: &AudioChoice,
        facts: &AudioChoiceFacts,
        target: AudioTarget,
        disclosure: Option<Disclosure>,
    ) -> Vec<AnyElement> {
        let builder = RowBuilder {
            editor: self,
            target: Rc::new(target),
        };
        let mut rows = vec![
            builder.row(
                ("format", "Output"),
                facts.format_options.iter().map(|opt| opt.format),
                choice.format,
                AudioEdit::Format,
                |format| format_with_codec(&facts.format_options, format),
                false,
            ),
            builder.row(
                ("intent", "Audio handling"),
                facts.intent_options.iter().copied(),
                choice.intent,
                AudioEdit::Intent,
                |intent| intent_label(intent).into(),
                false,
            ),
        ];
        if self.mixed.contains(&AudioField::Intent) || self.mixed.contains(&AudioField::Format) {
            rows.push(muted("Choose one output format and audio handling setting to edit encoding together.",self.theme).debug_selector(||"mixed-audio-handling".into()).into_any_element());
            return rows;
        }
        if choice.intent != AudioIntent::Encode {
            return rows;
        }
        match disclosure {
            Some(disclosure) => {
                let glyph = if disclosure.open { "▾" } else { "▸" };
                let summary = if self.mixed.is_empty() {
                    encoding_summary(choice, facts)
                } else {
                    "Mixed".into()
                };
                let title = format!("{glyph} Encoding settings · {summary}");
                let trigger = div()
                    .id(SharedString::from(format!("{}-advanced", self.prefix)))
                    .debug_selector(|| "audio-encoding-toggle".into())
                    .pt(px(2.0))
                    .text_size(px(BODY_TEXT))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(color(self.theme.text_primary))
                    .cursor_pointer()
                    .on_click(disclosure.on_toggle)
                    .aria_expanded(disclosure.open)
                    .aria_value(summary)
                    .child(title.clone());
                rows.push(focusable(
                    trigger,
                    Role::Button,
                    "Encoding settings",
                    self.theme,
                ));
                if disclosure.open {
                    builder.conversion_rows(choice, facts, &mut rows);
                }
            }
            None => builder.conversion_rows(choice, facts, &mut rows),
        }
        rows
    }
}

impl RowBuilder<'_> {
    fn row<T: Copy + PartialEq + 'static>(
        &self,
        (key, label): (&str, &'static str),
        values: impl IntoIterator<Item = T>,
        current: T,
        edit: fn(T) -> AudioEdit,
        name: impl Fn(T) -> String,
        disabled: bool,
    ) -> AnyElement {
        let editor = self.editor;
        let id = SharedString::from(format!("{}-{key}", editor.prefix));
        let values: Vec<_> = values.into_iter().collect();
        let field = match edit(current) {
            AudioEdit::Format(_) => AudioField::Format,
            AudioEdit::Intent(_) => AudioField::Intent,
            AudioEdit::Encoder(_) => AudioField::Encoder,
            AudioEdit::FaacProfile(_) => AudioField::FaacProfile,
            AudioEdit::RateControl(_) => AudioField::RateControl,
            AudioEdit::Quality(_) => AudioField::Quality,
            AudioEdit::NativeSpeed(_) => AudioField::NativeSpeed,
            AudioEdit::Bitrate(_) => AudioField::Bitrate,
            AudioEdit::SampleRate(_) => AudioField::SampleRate,
            AudioEdit::Channels(_) => AudioField::Channels,
        };
        let mixed = editor.mixed.contains(&field);
        let selected = values.iter().position(|value| !mixed && *value == current);
        let fallback = if mixed {
            "Differs across titles".to_string()
        } else {
            name(current)
        };
        let labels = values
            .iter()
            .map(|v| SharedString::from(name(*v)))
            .collect();
        let link = editor.link.clone();
        let target = Rc::clone(&self.target);
        let dropdown = Dropdown::new(id.clone(), label, labels, editor.theme)
            .unselected(fallback)
            .selected(selected)
            .disabled(disabled)
            .open(editor.open == Some(id.as_ref()))
            .on_toggle((editor.toggle)(id))
            .on_choose(move |index, _, cx| {
                if let Some(value) = values.get(index).copied() {
                    let intent = match target.as_ref() {
                        AudioTarget::Defaults => {
                            SessionIntent::SetDefaultAudio { edit: edit(value) }
                        }
                        AudioTarget::Titles(title_ids) => SessionIntent::SetTitleAudio {
                            title_ids: title_ids.clone(),
                            edit: edit(value),
                        },
                    };
                    link.dispatch_session(intent, cx).detach();
                }
            });
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .w(px(116.0))
                    .child((editor.label)(label, editor.theme)),
            )
            .child(div().flex_1().min_w(px(0.0)).child(dropdown))
            .into_any_element()
    }

    fn conversion_rows(
        &self,
        choice: &AudioChoice,
        facts: &AudioChoiceFacts,
        rows: &mut Vec<AnyElement>,
    ) {
        let encoders = facts
            .encoder_options
            .iter()
            .filter(|option| option.available)
            .map(|option| option.encoder);
        rows.push(self.row(
            ("encoder", "Encoder"),
            encoders,
            facts.effective_encoder,
            AudioEdit::Encoder,
            |encoder| encoder_label(encoder).into(),
            facts.encoder_locked,
        ));
        if self.editor.mixed.contains(&AudioField::Encoder) {
            return;
        }
        if facts.effective_encoder == EncoderType::NativeAac
            && !facts.native_speed_options.is_empty()
        {
            let fastest = facts.native_speed_options.last().copied();
            rows.push(self.row(
                ("native-speed", "NMR speed"),
                facts.native_speed_options.iter().copied(),
                choice.native_speed,
                AudioEdit::NativeSpeed,
                move |speed| native_speed_label(speed, fastest),
                false,
            ));
            rows.push(
                div()
                    .pl(px(124.0))
                    .child(muted(
                        "Higher values trade some quality for faster encoding.",
                        self.editor.theme,
                    ))
                    .into_any_element(),
            );
        }
        self.profile_and_rate_rows(choice, facts, rows);
        {
            let rates = std::iter::once(SampleRateConfig::Auto).chain(
                facts
                    .allowed_sample_rates
                    .iter()
                    .copied()
                    .map(SampleRateConfig::Explicit),
            );
            rows.push(self.row(
                ("sample-rate", "Sample Rate"),
                rates,
                choice.sample_rate,
                AudioEdit::SampleRate,
                sample_rate_label,
                false,
            ));
        }
        if !facts.sample_rate_supported {
            let theme = self.editor.theme;
            let message = if self.editor.mixed.is_empty() {
                let encoder = if facts.effective_encoder == EncoderType::Faac {
                    faac_profile_label(choice.faac_profile)
                } else {
                    encoder_label(facts.effective_encoder)
                };
                format!(
                    "{} isn’t supported by {encoder}. Choose Auto or another rate.",
                    sample_rate_label(choice.sample_rate)
                )
            } else {
                "Some sample rates aren’t supported by the selected encoders. Choose Auto or another rate.".to_owned()
            };
            rows.push(
                muted(message, theme)
                    .text_color(color(theme.text_error))
                    .debug_selector(|| "sample-rate-warning".into())
                    .into_any_element(),
            );
        }
        rows.push(self.row(
            ("channels", "Channels"),
            facts.channel_options.iter().copied(),
            choice.channels,
            AudioEdit::Channels,
            |channels| channels_label(channels).into(),
            false,
        ));
    }

    fn profile_and_rate_rows(
        &self,
        choice: &AudioChoice,
        facts: &AudioChoiceFacts,
        rows: &mut Vec<AnyElement>,
    ) {
        let faac = facts.effective_encoder == EncoderType::Faac;
        if faac {
            rows.push(self.row(
                ("faac-profile", "Profile"),
                facts.faac_profiles.iter().copied(),
                choice.faac_profile,
                AudioEdit::FaacProfile,
                |profile| faac_profile_label(profile).into(),
                false,
            ));
            let rate_modes = faac_rate_modes(&facts.allowed_modes);
            if !rate_modes.is_empty() {
                rows.push(self.row(
                    ("faac-rate-control", "Rate control"),
                    rate_modes,
                    choice.faac_rate_control,
                    AudioEdit::RateControl,
                    |control| rate_control_label(control).into(),
                    false,
                ));
            }
        } else {
            rows.push(self.readonly_profile_row(facts));
        }
        if faac && self.editor.mixed.contains(&AudioField::RateControl) {
            return;
        }
        if faac && choice.faac_rate_control == FaacRateControl::Vbr {
            rows.push(self.row(
                ("faac-quality", "Quality"),
                FAAC_QUALITY_PRESETS.iter().copied(),
                choice.faac_quality,
                AudioEdit::Quality,
                |q| format!("Q{q}"),
                false,
            ));
        } else {
            rows.push(self.bitrate(facts));
        }
    }

    fn readonly_profile_row(&self, facts: &AudioChoiceFacts) -> AnyElement {
        let editor = self.editor;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .w(px(116.0))
                    .child((editor.label)("Profile", editor.theme)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(28.0))
                    .px(px(10.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(color(editor.theme.border_primary))
                    .bg(color(editor.theme.bg_inset))
                    .text_size(px(BODY_TEXT))
                    .text_color(color(editor.theme.text_secondary))
                    .child(said(readonly_profile_label(facts)))
                    .child(chip("read-only", editor.theme)),
            )
            .into_any_element()
    }
}

pub(super) fn summary_text(audio: &AudioSnapshot) -> String {
    let choice = &audio.defaults.choice;
    format!(
        "{} · {}",
        format_with_codec(&audio.defaults.facts.format_options, choice.format),
        intent_label(choice.intent)
    )
}
