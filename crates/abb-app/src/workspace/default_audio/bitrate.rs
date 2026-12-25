use super::{AudioTarget, RowBuilder};
use crate::link::SessionLink;
use crate::theme::Theme;
use crate::ui::text_field::TextField;
use abb_engine::session::{AudioChoiceFacts, AudioEdit, AudioField, SessionIntent};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, RenderOnce, SharedString, Subscription, Window,
};
use gpui_base::input::{Escape, InputEvent};
use std::cell::Cell;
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

struct BitrateField {
    input: TextField,
    entry: Rc<BitrateEntry>,
    _subscription: Subscription,
}

struct BitrateEntry {
    link: SessionLink,
    target: Rc<AudioTarget>,
    min: u16,
    max: u16,
    settled: Cell<Option<u16>>,
}

impl BitrateEntry {
    fn settled_text(&self) -> SharedString {
        let settled = self.settled.get();
        SharedString::from(settled.map(|kbps| kbps.to_string()).unwrap_or_default())
    }

    fn settle(&self, typed: &SharedString, cx: &mut App) {
        if *typed == self.settled_text() {
            return;
        }
        let (min, max) = (self.min, self.max);
        let Some(kbps) = typed
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|kbps| (min..=max).contains(kbps))
        else {
            self.link
                .refuse(format!("Enter a bitrate from {min} to {max} kbps."), cx);
            return;
        };
        self.settled.set(Some(kbps));
        let edit = AudioEdit::Bitrate(kbps);
        let intent = match self.target.as_ref() {
            AudioTarget::Defaults => SessionIntent::SetDefaultAudio { edit },
            AudioTarget::Titles(title_ids) => SessionIntent::SetTitleAudio {
                title_ids: title_ids.clone(),
                edit,
            },
        };
        self.link.dispatch_session(intent, cx).detach();
    }
}

impl BitrateField {
    fn new(entry: BitrateEntry, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = TextField::new("Bitrate (kbps)", "Mixed", |_, _, _| {}, window, cx);
        let entry = Rc::new(entry);
        let settling = Rc::clone(&entry);
        let subscription = window.subscribe(input.state(), cx, move |state, event, window, cx| {
            if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                return;
            }
            let typed = state.read(cx).value();
            settling.settle(&typed, cx);
            let settled = settling.settled_text();
            if state.read(cx).value() != settled {
                state.update(cx, |state, cx| state.set_value(settled, window, cx));
            }
        });
        cx.on_release(|field, cx| {
            let typed = field.input.value(cx);
            field.entry.settle(&typed, cx);
        })
        .detach();
        Self {
            input,
            entry,
            _subscription: subscription,
        }
    }

    fn follow(&self, current: Option<u16>, window: &mut Window, cx: &mut App) {
        if self.entry.settled.get() != current && !self.input.is_focused(window, cx) {
            self.entry.settled.set(current);
            self.input.set(&self.entry.settled_text(), window, cx);
        }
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
            let entry = BitrateEntry {
                link,
                target,
                min,
                max,
                settled: Cell::new(None),
            };
            BitrateField::new(entry, window, cx)
        });
        field.update(cx, |field, cx| field.follow(current, window, cx));
        let input = field.read(cx).input.render(&theme);
        div()
            .flex_1()
            .min_w(px(0.))
            .debug_selector(move || id.clone())
            .on_action(move |_: &Escape, window, cx| {
                field.update(cx, |field, cx| {
                    field.input.set(&field.entry.settled_text(), window, cx);
                });
                cx.propagate();
            })
            .child(input)
    }
}
