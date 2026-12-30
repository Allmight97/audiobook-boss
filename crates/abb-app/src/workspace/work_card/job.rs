use abb_engine::processing::{OperationKind, OutputUpdateStatus};
use abb_engine::session::{export_cover, ExportCover, OutputSnapshot};
use abb_engine::work_runtime::{
    ActiveStatus, ChildJobSnapshot, ChildJobStatus, OperationSnapshot, OperationState, TitleCancel,
    WorkOperationsSnapshot, WorkProgressStage,
};

use super::timing::took;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Export,
    Save,
    Preview,
}

impl Kind {
    pub(super) fn done(self) -> &'static str {
        match self {
            Self::Export => "Exported",
            Self::Save => "Saved",
            Self::Preview => "Finished",
        }
    }
}

pub(super) struct Job<'a> {
    pub(super) op: &'a OperationSnapshot,
    pub(super) kind: Kind,
    pub(super) cover: Option<ExportCover>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Standing {
    Failed,
    Running,
    Warned,
    Waiting,
    Done,
    Skipped,
    Cancelled,
}

impl Standing {
    pub(super) const SHOWN_IN_ORDER: [Self; 7] = [
        Self::Failed,
        Self::Running,
        Self::Warned,
        Self::Waiting,
        Self::Done,
        Self::Skipped,
        Self::Cancelled,
    ];

    pub(super) fn of(title: &ChildJobSnapshot) -> Self {
        match title.status {
            ChildJobStatus::Queued { .. } => Self::Waiting,
            ChildJobStatus::Running { .. } => Self::Running,
            ChildJobStatus::Completed { .. } if notes(title).iter().any(|note| note.warns) => {
                Self::Warned
            }
            ChildJobStatus::Completed { .. } => Self::Done,
            ChildJobStatus::Skipped(_) => Self::Skipped,
            ChildJobStatus::Cancelled(_) => Self::Cancelled,
            ChildJobStatus::Failed(_) => Self::Failed,
        }
    }

    pub(super) fn folds(self) -> bool {
        match self {
            Self::Failed | Self::Running | Self::Warned => false,
            Self::Waiting | Self::Done | Self::Skipped | Self::Cancelled => true,
        }
    }

    pub(super) fn text(self, kind: Kind) -> String {
        match self {
            Self::Failed => "Failed".into(),
            Self::Running => "Running".into(),
            Self::Warned => format!("{} with a warning", kind.done()),
            Self::Waiting => "Waiting".into(),
            Self::Done => kind.done().into(),
            Self::Skipped => "Skipped".into(),
            Self::Cancelled => "Cancelled".into(),
        }
    }

    pub(super) fn count_text(self, count: usize, kind: Kind) -> String {
        match self {
            Self::Warned => format!("{count} with a warning"),
            Self::Failed
            | Self::Running
            | Self::Waiting
            | Self::Done
            | Self::Skipped
            | Self::Cancelled => format!("{count} {}", self.text(kind).to_lowercase()),
        }
    }
}

pub(super) struct Note {
    pub(super) text: String,
    pub(super) warns: bool,
}

pub(super) fn notes(title: &ChildJobSnapshot) -> Vec<Note> {
    let ended_early = matches!(
        title.status,
        ChildJobStatus::Skipped(_) | ChildJobStatus::Cancelled(_) | ChildJobStatus::Failed(_)
    );
    let reason = title.message.iter().filter(|_| ended_early);
    let warnings = title.warnings.iter().chain(&title.supplemental_warning);
    let update = title.output_update.as_ref().map(|update| {
        let (text, warns) = match &update.status {
            OutputUpdateStatus::Applied => ("Output metadata updated.".into(), false),
            OutputUpdateStatus::Waiting => ("Waiting to update output metadata.".into(), false),
            OutputUpdateStatus::Failed { message } => {
                (format!("Output metadata update failed. {message}"), true)
            }
            OutputUpdateStatus::NotApplied => {
                ("Output metadata changes were not applied.".into(), true)
            }
        };
        Note { text, warns }
    });
    let note = |warns| {
        move |text: &String| Note {
            text: text.clone(),
            warns,
        }
    };
    reason
        .map(note(false))
        .chain(warnings.map(note(true)))
        .chain(update)
        .collect()
}

pub(super) fn can_cancel(title: &ChildJobSnapshot) -> bool {
    matches!(
        title.status,
        ChildJobStatus::Queued {
            cancel: TitleCancel::Offered,
            ..
        } | ChildJobStatus::Running {
            cancel: TitleCancel::Offered,
            ..
        }
    )
}

pub(super) fn stage_text(title: &ChildJobSnapshot) -> &'static str {
    if title.status.cancel_requested() {
        return "Cancelling";
    }
    match title.progress.stage {
        WorkProgressStage::Pending => "Waiting",
        WorkProgressStage::Analyzing => "Analyzing",
        WorkProgressStage::Converting => "Converting",
        WorkProgressStage::Writing => "Writing",
        WorkProgressStage::Cleaning => "Cleaning up",
        WorkProgressStage::Complete => "Complete",
        WorkProgressStage::Failed => "Failed",
        WorkProgressStage::Cancelled => "Cancelled",
    }
}

impl<'a> Job<'a> {
    pub(super) fn all(output: &'a OutputSnapshot, work: &'a WorkOperationsSnapshot) -> Vec<Self> {
        let preview = output.preview_run.iter().map(|run| Self {
            op: &run.operation,
            kind: Kind::Preview,
            cover: run.cover.clone().map(|address| ExportCover {
                address,
                title: run.operation.title.clone(),
            }),
        });
        let listed = work
            .order
            .iter()
            .filter_map(|id| work.operations.iter().find(|op| &op.operation_id == id))
            .map(|op| Self {
                op,
                kind: match op.kind {
                    OperationKind::ProcessingBatch => Kind::Export,
                    OperationKind::MetadataSave => Kind::Save,
                },
                cover: export_cover(op),
            });
        preview.chain(listed).collect()
    }

    pub(super) fn name(&self) -> String {
        match self.kind {
            Kind::Preview => format!("Preview of {}", self.op.title),
            Kind::Export | Kind::Save => self.op.title.clone(),
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.op.state.is_finished()
    }

    pub(super) fn only_title(&self) -> Option<&'a ChildJobSnapshot> {
        match self.op.children.as_slice() {
            [only] => Some(only),
            _ => None,
        }
    }

    pub(super) fn titles(&self, standing: Standing) -> Vec<&'a ChildJobSnapshot> {
        self.op
            .children
            .iter()
            .filter(|title| Standing::of(title) == standing)
            .collect()
    }

    pub(super) fn has_details(&self) -> bool {
        match self.only_title() {
            Some(only) => !notes(only).is_empty(),
            None => !self.op.children.is_empty(),
        }
    }

    pub(super) fn opens_by_itself(&self) -> bool {
        let failed = !self.titles(Standing::Failed).is_empty();
        failed || (!self.finished() && self.only_title().is_none())
    }

    pub(super) fn activity(&self) -> String {
        match self.op.state {
            OperationState::Active {
                status: ActiveStatus::Cancelling,
                ..
            } => "Cancelling".into(),
            OperationState::Accepted => "Waiting".into(),
            OperationState::Active {
                status: ActiveStatus::Running,
                ..
            }
            | OperationState::Finished { .. } => match self.only_title() {
                Some(only) => stage_text(only).into(),
                None => {
                    let counts = &self.op.counts;
                    let total = self.op.children.len();
                    let left = (counts.queued + counts.running) as usize;
                    format!("{} of {total} finished", total.saturating_sub(left))
                }
            },
        }
    }

    pub(super) fn outcome(&self) -> Vec<(Standing, String)> {
        if let Some(only) = self.only_title() {
            let standing = Standing::of(only);
            return vec![(standing, standing.text(self.kind))];
        }
        let done = self.titles(Standing::Done).len() + self.titles(Standing::Warned).len();
        let mut counts = Vec::new();
        for (standing, count) in [
            (Standing::Done, done),
            (Standing::Warned, self.titles(Standing::Warned).len()),
            (Standing::Skipped, self.titles(Standing::Skipped).len()),
            (Standing::Cancelled, self.titles(Standing::Cancelled).len()),
            (Standing::Failed, self.titles(Standing::Failed).len()),
        ] {
            if count > 0 {
                counts.push((standing, standing.count_text(count, self.kind)));
            }
        }
        counts
    }

    pub(super) fn time_taken(&self) -> Option<String> {
        match self.op.state {
            OperationState::Finished {
                started_at_ms,
                finished_at_ms,
                ..
            } if self.op.counts.completed > 0 => took(started_at_ms, finished_at_ms),
            OperationState::Accepted
            | OperationState::Active { .. }
            | OperationState::Finished { .. } => None,
        }
    }
}
