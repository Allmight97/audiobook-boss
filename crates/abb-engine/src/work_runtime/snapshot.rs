use super::tally::tally;
use super::types::{
    ChildCounts, ChildJobSnapshot, OperationId, OperationPhase, OperationSnapshot,
    ProgressSnapshot, WorkOperationStatus,
};
use abb_media_pipeline::processing::{OperationKind, PayloadTitle};
use std::path::Path;

pub(crate) fn new_processing_snapshot(
    operation_id: OperationId,
    sequence: u64,
    title: String,
    titles: &[PayloadTitle],
) -> OperationSnapshot {
    let children = titles
        .iter()
        .enumerate()
        .map(|(index, title)| ChildJobSnapshot {
            input_id: Some(title.input_id.clone()),
            source_input_ids: title
                .sources
                .iter()
                .map(|source| source.input_id.clone())
                .collect(),
            ..new_child(
                &operation_id,
                format!("input-{index}"),
                basename(&title.anchor),
                Some(title.anchor.clone()),
                Some(index),
            )
        })
        .collect();

    let mut snapshot = OperationSnapshot {
        operation_id,
        sequence,
        revision: 0,
        kind: OperationKind::ProcessingBatch,
        status: WorkOperationStatus::Accepted,
        phase: OperationPhase::Accepted,
        title,
        started_at_ms: None,
        finished_at_ms: None,
        cancellable: true,
        cancel_requested: false,
        progress: ProgressSnapshot::pending("Accepted for background processing."),
        children,
        counts: ChildCounts::default(),
        log_tail: Vec::new(),
    };
    tally(&mut snapshot);
    snapshot
}

pub(crate) fn new_metadata_save_snapshot(
    operation_id: OperationId,
    sequence: u64,
    title: String,
    input_files: &[String],
) -> OperationSnapshot {
    let children = input_files
        .iter()
        .enumerate()
        .map(|(index, path)| {
            new_child(
                &operation_id,
                format!("metadata-{index}"),
                basename(path),
                Some(path.clone()),
                Some(index),
            )
        })
        .collect();

    let mut snapshot = OperationSnapshot {
        operation_id,
        sequence,
        revision: 0,
        kind: OperationKind::MetadataSave,
        status: WorkOperationStatus::Accepted,
        phase: OperationPhase::Accepted,
        title,
        started_at_ms: None,
        finished_at_ms: None,
        cancellable: true,
        cancel_requested: false,
        progress: ProgressSnapshot::pending("Queued for metadata save."),
        children,
        counts: ChildCounts::default(),
        log_tail: Vec::new(),
    };
    tally(&mut snapshot);
    snapshot
}

fn new_child(
    operation_id: &OperationId,
    child_job_id: String,
    label: String,
    source_path: Option<String>,
    input_index: Option<usize>,
) -> ChildJobSnapshot {
    ChildJobSnapshot {
        child_job_id,
        operation_id: operation_id.clone(),
        label,
        status: super::ChildJobStatus::Queued { position: 0, of: 0 },
        started_at_ms: None,
        finished_at_ms: None,
        progress: ProgressSnapshot::pending("Queued."),
        source_path,
        input_index,
        source_input_ids: Vec::new(),
        input_id: None,
        job_id: None,
        cancellable: false,
        cancel_requested: false,
        message: None,
        output_path: None,
        supplemental_warning: None,
        warnings: Vec::new(),
        output_update: None,
    }
}

fn basename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| path.to_string())
}
