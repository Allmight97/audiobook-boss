use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::remote_source::progress::{
    acquisition_progress, acquisition_progress_for_current_title, AcquisitionProgress,
    AcquisitionStage,
};

#[derive(Clone, Copy)]
pub(in crate::remote_source::providers::audible) struct TitleProgressContext<'a> {
    pub(super) title_id: &'a str,
    pub(super) item_index: u32,
    pub(super) total_items: u32,
}

pub(in crate::remote_source::providers::audible) fn title_progress(
    context: TitleProgressContext<'_>,
    stage: AcquisitionStage,
    fraction: Option<f32>,
    bytes_downloaded: Option<u64>,
    bytes_total: Option<u64>,
) -> AcquisitionProgress {
    with_title_progress(
        acquisition_progress(stage, fraction, bytes_downloaded, bytes_total),
        context,
    )
}

pub(in crate::remote_source::providers::audible) fn with_title_progress(
    progress: AcquisitionProgress,
    context: TitleProgressContext<'_>,
) -> AcquisitionProgress {
    acquisition_progress_for_current_title(
        progress,
        context.title_id,
        context.item_index,
        context.total_items,
    )
}

pub(super) struct Screen<Show> {
    show: Mutex<Show>,
    downloading: AtomicBool,
}

impl<Show: FnMut(AcquisitionProgress)> Screen<Show> {
    pub(super) fn new(show: Show) -> Self {
        Self {
            show: Mutex::new(show),
            downloading: AtomicBool::new(true),
        }
    }

    pub(super) fn show_download(&self, progress: AcquisitionProgress) {
        self.downloading.store(true, Ordering::Relaxed);
        self.show(progress);
    }

    fn show(&self, progress: AcquisitionProgress) {
        let mut show = self.show.lock().unwrap_or_else(PoisonError::into_inner);
        show(progress);
    }

    pub(super) fn show_when_nothing_downloads(&self, progress: AcquisitionProgress) {
        if !self.downloading.load(Ordering::Relaxed) {
            self.show(progress);
        }
    }

    pub(super) fn nothing_downloads(&self) {
        self.downloading.store(false, Ordering::Relaxed);
    }
}
