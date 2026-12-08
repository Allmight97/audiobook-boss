mod collision;
mod commit;
mod file_lock;
mod folder_records;
mod parent_dirs;
mod plan;
mod review;
mod supplemental;
mod types;

#[cfg(test)]
mod contract_tests;
#[cfg(test)]
mod plan_table_tests;

use crate::errors::MediaError;

pub(crate) use commit::{
    cleanup_failure_warning, commit_output_artifact, finalized_output_success, OutputCommitRequest,
};
pub use file_lock::{lock_output_file, FileIdentity, OutputFileLock};
pub use folder_records::OutputFolderRecords;
pub use parent_dirs::ensure_output_parent_dirs;
pub(crate) use parent_dirs::OutputParentDirCleanup;
pub(crate) use plan::OutputPlanLedger;
pub(crate) use review::{enforce_output_plan_review, OutputPlanReview};
pub(crate) use supplemental::{
    commit_supplemental_output_assets_for_output, inspect_supplemental_pdf,
};
pub use supplemental::{
    publish_supplemental_pdf, SupplementalOutputAssetCommitRequest,
    SupplementalOutputAssetsCommitRequest, SupplementalProcessingAsset,
};
pub use types::{
    CollisionPolicy, NamingPreset, OutputCollisionInfo, OutputCollisionKind, OutputKind,
    OutputNamingConfig, OutputReviewRequirement, PlannedOutput, PlannedOutputAction,
};
pub use types::{OutputVerdict, ResolvedOutputPlan};

impl From<abb_output_artifact_core::OutputArtifactCoreError> for MediaError {
    fn from(error: abb_output_artifact_core::OutputArtifactCoreError) -> Self {
        match error {
            abb_output_artifact_core::OutputArtifactCoreError::InvalidInput(message) => {
                MediaError::InvalidInput(message)
            }
            abb_output_artifact_core::OutputArtifactCoreError::FileValidation(message) => {
                MediaError::FileValidation(message)
            }
        }
    }
}
