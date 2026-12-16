use super::audio_choice::AudioEdit;
use super::lookup::{LookupApplyMode, LookupSource};
use super::metadata_form::{FieldAction, MetadataField};
use super::state::SessionUpdate;
use super::working_set::{MoveDirection, SelectionModifiers};
use crate::AppErrorEnvelope;
use abb_media_pipeline::metadata::CueChoice;
use abb_media_pipeline::output_artifact::{CollisionPolicy, NamingPreset};

#[derive(Debug, Clone)]
pub enum CoverEdit {
    File(String),
    Drop(Vec<String>),
    Url(String),
    Paste(String),
    Clear,
}

#[derive(Debug, Clone)]
pub enum SessionIntent {
    Remote {
        intent: crate::remote_source::RemoteUiIntent,
    },
    Import {
        paths: Vec<String>,
    },
    SelectFile {
        title_id: String,
        modifiers: SelectionModifiers,
    },
    SelectAll,
    ClearSelection,
    RemoveTitles {
        title_ids: Vec<String>,
    },
    ConfirmRemoval(super::RemovalReview),
    ClearAll,
    MoveFile {
        title_id: String,
        direction: MoveDirection,
    },
    ReorderFiles {
        title_id: String,
        to: usize,
    },
    ToggleSort,
    RestoreImportOrder,
    GroupSelected,
    Ungroup {
        title_id: String,
    },
    ReorderSources {
        title_id: String,
        from: usize,
        to: usize,
    },
    ChooseCue {
        input_id: String,
        choice: CueChoice,
    },
    Submit,
    Preview,
    ChooseCollisionPolicy {
        review_id: u64,
        policy: CollisionPolicy,
    },
    CancelCollisionReview {
        review_id: u64,
    },
    RestartTitle {
        title_id: String,
        revision: u64,
    },
    KeepTitleLocation {
        title_id: String,
        revision: u64,
    },

    CancelPreview {
        run_id: String,
        child_job_id: Option<String>,
    },
    TakePreviewOutput {
        run_id: String,
    },

    SetOutputDirectory {
        directory: String,
    },
    SetNamingPreset {
        preset: NamingPreset,
    },
    SetIncludeYear {
        include_year: bool,
    },
    SetNamingTemplate {
        template: String,
    },

    SetDefaultAudio {
        edit: AudioEdit,
    },
    SetTitleAudio {
        title_ids: Vec<String>,
        edit: AudioEdit,
    },
    ApplyDefaultAudio {
        title_ids: Vec<String>,
    },

    SetField {
        binding: u64,
        field: MetadataField,
        value: String,
    },
    SetFieldAction {
        binding: u64,
        field: MetadataField,
        action: FieldAction,
    },
    EditCover {
        binding: u64,
        edit: CoverEdit,
    },
    Save,

    LookupOpen,
    LookupClose,
    LookupSearch,
    LookupApply {
        index: usize,
        revision: u64,
    },
    LookupSkip,
    LookupSetTitleQuery {
        value: String,
    },
    LookupSetAuthorQuery {
        value: String,
    },
    LookupSetSource {
        source: LookupSource,
    },
    LookupSetApplyMode {
        mode: LookupApplyMode,
    },
    LookupSetReplaceCover {
        replace: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum SessionOutcome {
    ReviewRemoval(super::RemovalReview),
    Applied,
    RemoteSaved,
    RemoteAuthStarted {
        authorization: crate::remote_source::RemoteAuthStartResponse,
    },
    Rejected {
        error: AppErrorEnvelope,
    },
    DraftRejected {
        message: Option<String>,
    },
    CoverLoadFailed,
    PreviewOutput {
        path: Option<String>,
    },
    Superseded,
    EditLost,
}

#[derive(Debug, Clone)]
pub struct SessionReply {
    pub outcome: SessionOutcome,
    pub update: SessionUpdate,
}
