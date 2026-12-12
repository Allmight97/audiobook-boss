use std::time::Duration;

use abb_engine::app_settings::SettingsSnapshot;
use abb_engine::remote_source::{
    RemoteAcquisitionSnapshot, RemoteLibrarySnapshot, RemoteUiSnapshot,
};
use abb_engine::session::{
    AudioSnapshot, LookupSnapshot, MetadataSnapshot, OutputSnapshot, SelectionSnapshot,
    SessionUpdate, TitlesSnapshot,
};
use abb_engine::work_runtime::WorkOperationsSnapshot;
use gpui::{App, AppContext, Entity};

pub trait Revisioned {
    fn revision(&self) -> u64;
}

macro_rules! revisioned {
    ($($ty:ty),* $(,)?) => {
        $(impl Revisioned for $ty {
            fn revision(&self) -> u64 {
                self.revision
            }
        })*
    };
}

revisioned!(
    TitlesSnapshot,
    SelectionSnapshot,
    MetadataSnapshot,
    LookupSnapshot,
    AudioSnapshot,
    OutputSnapshot,
    RemoteUiSnapshot,
    RemoteLibrarySnapshot,
    RemoteAcquisitionSnapshot,
    SettingsSnapshot,
    WorkOperationsSnapshot,
);

pub struct Part<T> {
    pub revision: u64,
    pub value: T,
}

impl<T: Revisioned> Part<T> {
    pub fn new(value: T) -> Self {
        Self {
            revision: value.revision(),
            value,
        }
    }

    pub fn accept(&mut self, next: T) -> bool {
        if next.revision() <= self.revision {
            return false;
        }
        self.revision = next.revision();
        self.value = next;
        true
    }
}

pub fn offer<T: Revisioned + 'static>(part: &Entity<Part<T>>, next: T, cx: &mut App) {
    part.update(cx, |part, cx| {
        if part.accept(next) {
            cx.notify();
        }
    });
}

macro_rules! session_parts {
    ($($field:ident: $ty:ty),* $(,)?) => {
        pub struct SessionParts {
            $(pub $field: Entity<Part<$ty>>,)*
        }

        impl SessionParts {
            pub fn new(initial: SessionUpdate, cx: &mut App) -> Result<Self, String> {
                $(let $field = initial.$field.ok_or_else(|| {
                    format!("The engine's first snapshot has no {}.", stringify!($field))
                })?;)*
                Ok(Self {
                    $($field: cx.new(|_| Part::new($field)),)*
                })
            }

            pub fn apply_session_update(&self, update: SessionUpdate, cx: &mut App) {
                $(if let Some(next) = update.$field {
                    offer(&self.$field, next, cx);
                })*
            }
        }
    };
}

session_parts!(
    titles: TitlesSnapshot,
    selection: SelectionSnapshot,
    metadata: MetadataSnapshot,
    lookup: LookupSnapshot,
    audio: AudioSnapshot,
    output: OutputSnapshot,
    remote: RemoteUiSnapshot,
    remote_library: RemoteLibrarySnapshot,
    remote_acquisition: RemoteAcquisitionSnapshot,
);

pub type WorkStore = Part<WorkOperationsSnapshot>;
pub type SettingsStore = Part<SettingsSnapshot>;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct NoticeStore {
    pub refusal: Option<String>,
    pub quit_reminder: Option<u32>,
    reminder_serial: u64,
}

impl NoticeStore {
    pub fn refuse(&mut self, message: String) {
        self.refusal = Some(message);
    }

    pub fn dismiss_refusal(&mut self) {
        self.refusal = None;
    }

    pub fn remind_of_quit(&mut self, window_ms: u32) -> u64 {
        self.quit_reminder = Some(window_ms);
        self.reminder_serial += 1;
        self.reminder_serial
    }

    pub fn end_quit_reminder(&mut self, serial: u64) -> bool {
        let current = serial == self.reminder_serial && self.quit_reminder.is_some();
        if current {
            self.quit_reminder = None;
        }
        current
    }
}

pub fn remind_of_quit(notices: &Entity<NoticeStore>, window_ms: u32, cx: &mut App) {
    let serial = notices.update(cx, |notices, cx| {
        cx.notify();
        notices.remind_of_quit(window_ms)
    });
    let notices = notices.downgrade();
    let timer = cx
        .background_executor()
        .timer(Duration::from_millis(u64::from(window_ms)));
    cx.spawn(async move |cx| {
        timer.await;
        let ended = notices.update(cx, |notices, cx| {
            if notices.end_quit_reminder(serial) {
                cx.notify();
            }
        });
        if ended.is_err() {
            log::debug!("The quit reminder closed with its window");
        }
    })
    .detach();
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
