use super::{AudioTarget, RowBuilder};
use crate::link::SessionLink;
use crate::theme::Theme;
use crate::ui::text_field::TextField;
use abb_engine::session::{AudioChoiceFacts, AudioEdit, AudioField, SessionIntent};
use gpui::{div, prelude::*, px, AnyElement, App, RenderOnce, SharedString, Window};
use gpui_base::input::InputEvent;
use std::rc::Rc;

#[derive(IntoElement)]
struct Bitrate {
    id: String,
    link: SessionLink,
    target: Rc<AudioTarget>,
    current: Option<u16>,
    min: u16,
    max: u16,
    theme: Theme,
}

impl RowBuilder<'_> {
    pub(super) fn bitrate(&self, facts: &AudioChoiceFacts) -> AnyElement {
        let editor = self.editor;
        let field = Bitrate {
            id: format!("{}-bitrate", editor.prefix),
            link: editor.link.clone(),
            target: self.target.clone(),
            current: (!editor.mixed.contains(&AudioField::Bitrate)).then_some(facts.bitrate_kbps),
            min: facts.bitrate_kbps_min,
            max: facts.bitrate_kbps_max,
            theme: *editor.theme,
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .w(px(116.0))
                    .child((editor.label)("Bitrate (kbps)", editor.theme)),
            )
            .child(field)
            .into_any_element()
    }
}

impl RenderOnce for Bitrate {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            link,
            target,
            current,
            min,
            max,
            theme,
        } = self;
        let key = SharedString::from(format!("{id}-{target:?}-{min}-{max}"));
        let field = window.use_keyed_state(key, cx, |window, cx| {
            let input = TextField::new("Bitrate (kbps)", "Mixed", |_, _, _| {}, window, cx);
            let original = Rc::new(std::cell::Cell::new(current));
            let last = original.clone();
            let subscription =
                window.subscribe(input.state(), cx, move |state, event, window, cx| {
                    if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        return;
                    }
                    let value = state.read(cx).value();
                    let original =
                        SharedString::from(last.get().map(|v| v.to_string()).unwrap_or_default());
                    if value == original {
                        return;
                    }
                    let Some(kbps) = value
                        .trim()
                        .parse::<u16>()
                        .ok()
                        .filter(|v| (min..=max).contains(v))
                    else {
                        link.refuse(format!("Enter a bitrate from {min} to {max} kbps."), cx);
                        state.update(cx, |s, cx| s.set_value(original, window, cx));
                        return;
                    };
                    let edit = AudioEdit::Bitrate(kbps);
                    let intent = match target.as_ref() {
                        AudioTarget::Defaults => SessionIntent::SetDefaultAudio { edit },
                        AudioTarget::Titles(title_ids) => SessionIntent::SetTitleAudio {
                            title_ids: title_ids.clone(),
                            edit,
                        },
                    };
                    last.set(Some(kbps));
                    link.dispatch_session(intent, cx).detach();
                });
            (input, subscription, original)
        });
        let (input, _, original) = field.read(cx);
        original.set(current);
        let value = current.map(|v| v.to_string()).unwrap_or_default();
        if !input.is_focused(window, cx) && input.value(cx).as_ref() != value {
            let state = input.state().clone();
            state.update(cx, |s, cx| s.set_value(value, window, cx));
        }
        let input = &field.read(cx).0;
        div()
            .flex_1()
            .min_w(px(0.))
            .debug_selector(move || id.clone())
            .child(input.render(&theme))
    }
}
