use std::collections::HashMap;
use std::path::PathBuf;

use abb_media_pipeline::metadata::CoverArtPassthroughPolicy;
use abb_media_pipeline::processing::plan::{InspectedProcessingPlan, PlannedProcessingJob};
use abb_media_pipeline::processing::OperationKind;

use super::cover_address;
use crate::work_runtime::{ChildJobStatus, OperationId, OperationSnapshot};

#[derive(Clone, Default)]
pub(crate) enum TitleArtwork {
    #[default]
    None,
    Bytes(Vec<u8>),
    Source(PathBuf),
}

impl TitleArtwork {
    fn of(job: &PlannedProcessingJob) -> Self {
        if let Some(bytes) = job
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.cover_art.clone())
        {
            Self::Bytes(bytes)
        } else if job.cover_art_passthrough == CoverArtPassthroughPolicy::Preserve {
            Self::Source(job.input_path.clone())
        } else {
            Self::None
        }
    }

    pub(crate) fn of_first(inspected: &InspectedProcessingPlan) -> Self {
        inspected.plan.jobs.first().map_or(Self::None, Self::of)
    }
}

#[derive(Default)]
pub(crate) struct ExportArtwork(HashMap<OperationId, HashMap<usize, TitleArtwork>>);

impl ExportArtwork {
    pub(crate) fn keep(&mut self, id: OperationId, inspected: &InspectedProcessingPlan) {
        let titles = inspected.plan.jobs.iter();
        let artwork = titles.map(|job| (job.input_index, TitleArtwork::of(job)));
        self.0.insert(id, artwork.collect());
    }

    pub(crate) fn title(&self, id: &OperationId, index: usize) -> Option<TitleArtwork> {
        self.0.get(id)?.get(&index).cloned()
    }

    pub(crate) fn forget(&mut self, id: &OperationId) {
        self.0.remove(id);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportCover {
    pub address: String,
    pub title: String,
}

pub fn export_cover(operation: &OperationSnapshot) -> Option<ExportCover> {
    if operation.kind != OperationKind::ProcessingBatch || operation.state.is_finished() {
        return None;
    }
    let titles = &operation.children;
    let running = titles
        .iter()
        .find(|title| matches!(title.status, ChildJobStatus::Running { .. }));
    let queued = || {
        titles
            .iter()
            .find(|title| matches!(title.status, ChildJobStatus::Queued { .. }))
    };
    let title = running.or_else(queued)?;
    Some(ExportCover {
        address: cover_address::export(&operation.operation_id, title.input_index?),
        title: title.label.clone(),
    })
}
