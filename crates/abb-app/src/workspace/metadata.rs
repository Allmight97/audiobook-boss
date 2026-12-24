use abb_engine::session::CoverEdit;
mod cover_art;
mod form;

use std::cell::Cell;
use std::rc::Rc;

use abb_engine::session::{MetadataField, SessionIntent};
use gpui::{
    div, prelude::*, px, App, Context, Entity, IntoElement, Render, SharedString, Subscription,
    Window,
};
use gpui_base::input::InputEvent;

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
    displayed_binding: Rc<Cell<u64>>,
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
        let displayed_binding = Rc::new(Cell::new(0));
        let edit = |field: MetadataField| {
            let (link, syncing) = (link.clone(), Rc::clone(&syncing));
            let displayed_binding = Rc::clone(&displayed_binding);
            move |value: SharedString, _: &mut Window, cx: &mut App| {
                if syncing.get() {
                    return;
                }
                let intent = SessionIntent::SetField {
                    binding: displayed_binding.get(),
                    field,
                    value: value.to_string(),
                };
                link.dispatch_session(intent, cx).detach();
            }
        };
        let fields = MetadataField::ALL
            .into_iter()
            .filter(|field| *field != MetadataField::Description)
            .map(|field| {
                (
                    field,
                    TextField::new(
                        form::label(field),
                        placeholder(field),
                        edit(field),
                        window,
                        cx,
                    ),
                )
            })
            .collect();
        let description = TextArea::new(
            form::label(MetadataField::Description),
            "Description",
            2,
            edit(MetadataField::Description),
            window,
            cx,
        );
        let cover_url = TextField::new(
            "Cover image URL",
            "Paste image URL (https://...)",
            |_, _, _| {},
            window,
            cx,
        );
        let cover_url_enter =
            cx.subscribe(cover_url.state(), |panel, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let url = panel.cover_url.value(cx).to_string();
                    panel.dispatch(
                        SessionIntent::EditCover {
                            binding: panel.displayed_binding.get(),
                            edit: CoverEdit::Url(url),
                        },
                        cx,
                    );
                }
            });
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
            displayed_binding,
            _subscriptions: vec![
                cx.observe(&metadata, |_, _, cx| cx.notify()),
                covers_subscription,
                appearance,
                cover_url_enter,
            ],
        };
        panel.sync_fields(window, cx, true);
        panel
    }

    fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>, force: bool) {
        let snapshot = self.link.parts.metadata.read(cx).value.clone();
        let rebind = force || snapshot.binding != self.displayed_binding.get();
        self.syncing.set(true);
        for field in &snapshot.form.fields {
            let value = field.value.as_str();
            if field.field == MetadataField::Description {
                if rebind {
                    self.description.set(value, window, cx);
                } else {
                    self.description.sync(value, window, cx);
                }
            } else if let Some((_, input)) = self.fields.iter().find(|(key, _)| *key == field.field)
            {
                if rebind {
                    input.set(value, window, cx);
                } else {
                    input.sync(value, window, cx);
                }
            }
        }
        self.syncing.set(false);
        self.displayed_binding.set(snapshot.binding);
    }
}

impl Render for MetadataPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_fields(window, cx, false);
        let snapshot = self.link.parts.metadata.read(cx).value.clone();
        let theme = Theme::for_appearance(window.appearance());
        panel(theme)
            .debug_selector(|| "metadata-section".into())
            .child(section_header("Metadata Manager"))
            .child(
                div()
                    .debug_selector(|| "metadata-panel".into())
                    .flex()
                    .flex_row()
                    .gap(px(16.0))
                    .items_start()
                    .child(
                        div()
                            .w(px(COVER_COLUMN))
                            .flex_none()
                            .child(cover_art::render(self, &snapshot, theme, cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(form::render(self, &snapshot, theme, cx)),
                    ),
            )
            .child(form::footer_actions(&snapshot, theme, cx))
    }
}

const COVER_COLUMN: f32 = 184.0;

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
