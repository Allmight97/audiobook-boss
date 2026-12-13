mod cover_art;
mod form;

use std::cell::Cell;
use std::rc::Rc;

use abb_engine::session::{MetadataField, SessionIntent};
use gpui::{div, prelude::*, px, Context, Entity, IntoElement, Render, Subscription, Window};

use crate::link::SessionLink;
use crate::theme::Theme;
use crate::ui::cover_cache::CoverCache;
use crate::ui::text_field::{TextArea, TextField};
use crate::ui::{panel, section_header};

pub struct MetadataPanel {
    link: SessionLink,
    covers: Entity<CoverCache>,
    fields: Vec<(MetadataField, TextField)>,
    description: TextArea,
    cover_url: TextField,
    syncing: Rc<Cell<bool>>,
    last_binding: u64,
    _subscriptions: Vec<Subscription>,
}

impl MetadataPanel {
    pub fn new(
        link: SessionLink,
        covers: Entity<CoverCache>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let syncing = Rc::new(Cell::new(false));
        let fields = MetadataField::ALL
            .into_iter()
            .filter(|field| *field != MetadataField::Description)
            .map(|field| {
                let link = link.clone();
                let syncing = Rc::clone(&syncing);
                let state = TextField::new(
                    placeholder(field),
                    move |value, _, cx| {
                        if syncing.get() {
                            return;
                        }
                        let binding = link.parts.metadata.read(cx).value.binding;
                        link.dispatch_session(
                            SessionIntent::SetField {
                                binding,
                                field,
                                value: value.to_string(),
                            },
                            cx,
                        )
                        .detach();
                    },
                    window,
                    cx,
                );
                (field, state)
            })
            .collect();
        let link_for_description = link.clone();
        let description_syncing = Rc::clone(&syncing);
        let description = TextArea::new(
            "Description",
            2,
            move |value, _, cx| {
                if description_syncing.get() {
                    return;
                }
                let binding = link_for_description.parts.metadata.read(cx).value.binding;
                link_for_description
                    .dispatch_session(
                        SessionIntent::SetField {
                            binding,
                            field: MetadataField::Description,
                            value: value.to_string(),
                        },
                        cx,
                    )
                    .detach();
            },
            window,
            cx,
        );
        let cover_url = TextField::new("Paste image URL (https://...)", |_, _, _| {}, window, cx);
        let metadata = link.parts.metadata.clone();
        let covers_subscription = cx.observe(&covers, |_, _, cx| cx.notify());
        let appearance = cx.observe_window_appearance(window, |_, _, cx| cx.notify());
        let mut panel = Self {
            link,
            covers,
            fields,
            description,
            cover_url,
            syncing,
            last_binding: 0,
            _subscriptions: vec![
                cx.observe(&metadata, |_, _, cx| cx.notify()),
                covers_subscription,
                appearance,
            ],
        };
        panel.sync_fields(window, cx, true);
        panel
    }

    fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>, force: bool) {
        let snapshot = self.link.parts.metadata.read(cx).value.clone();
        let binding_changed = snapshot.binding != self.last_binding;
        if !force && !binding_changed {
            self.syncing.set(true);
            for field in &snapshot.form.fields {
                if let Some((_, state)) = self.fields.iter().find(|(key, _)| *key == field.field) {
                    state.sync(&field.value, window, cx);
                }
                if field.field == MetadataField::Description {
                    self.description.sync(&field.value, window, cx);
                }
            }
            self.syncing.set(false);
            return;
        }
        self.syncing.set(true);
        for field in &snapshot.form.fields {
            if let Some((_, state)) = self.fields.iter().find(|(key, _)| *key == field.field) {
                state.state().update(cx, |state, cx| {
                    state.set_value(field.value.clone(), window, cx)
                });
            }
            if field.field == MetadataField::Description {
                self.description.state().update(cx, |state, cx| {
                    state.set_value(field.value.clone(), window, cx)
                });
            }
        }
        self.syncing.set(false);
        self.last_binding = snapshot.binding;
    }
}

impl Render for MetadataPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_fields(window, cx, false);
        let snapshot = self.link.parts.metadata.read(cx).value.clone();
        let theme = Theme::for_appearance(window.appearance());
        panel(theme)
            .debug_selector(|| "metadata-section".into())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(section_header("Metadata Manager"))
                    .child(form::header_actions(&snapshot, theme, cx)),
            )
            .child(
                div()
                    .debug_selector(|| "metadata-panel".into())
                    .flex()
                    .flex_row()
                    .gap(px(16.0))
                    .items_start()
                    .child(
                        div()
                            .w(px(196.0))
                            .flex_none()
                            .child(cover_art::render(self, &snapshot, theme, window, cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(form::render(self, &snapshot, theme, cx)),
                    ),
            )
    }
}

fn placeholder(field: MetadataField) -> &'static str {
    match field {
        MetadataField::Title => "Book title",
        MetadataField::Date => "YYYY or YYYY-MM",
        MetadataField::Author => "Author",
        MetadataField::Narrator => "Narrator",
        MetadataField::Series => "Series name",
        MetadataField::SeriesPart => "#",
        MetadataField::Subseries => "Sub-series name",
        MetadataField::SubseriesPart => "#",
        MetadataField::Genre => "Genre",
        MetadataField::Description => "Description",
    }
}

#[cfg(test)]
#[path = "metadata_tests.rs"]
mod tests;
