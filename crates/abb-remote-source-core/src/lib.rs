use serde::{Deserialize, Serialize};

mod js_safe;

pub use js_safe::{JsSafeI64, JsSafeU64, OutsideJsSafeRange};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum AcquisitionStage {
    License,
    Download,
    Decryption,
    Validation,
    ImportHandoff,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AcquisitionProgress {
    pub stage: AcquisitionStage,
    #[specta(type = specta_typescript::Number)]
    pub percentage: f32,
    pub message: String,
    pub bytes_downloaded: Option<JsSafeU64>,
    pub bytes_total: Option<JsSafeU64>,
    pub current_title_id: Option<String>,
    pub position: Option<ItemPosition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ItemPosition {
    pub index: u32,
    pub total: u32,
}

pub fn acquisition_progress(
    stage: AcquisitionStage,
    fraction: Option<f32>,
    bytes_downloaded: Option<JsSafeU64>,
    bytes_total: Option<JsSafeU64>,
) -> AcquisitionProgress {
    let fraction = fraction
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let (start, end, message) = match stage {
        AcquisitionStage::License => (0.0, 15.0, "Requesting download license."),
        AcquisitionStage::Download => (15.0, 65.0, "Downloading audiobook."),
        AcquisitionStage::Decryption => (65.0, 90.0, "Decrypting audiobook."),
        AcquisitionStage::Validation => (90.0, 97.0, "Validating acquired audiobook."),
        AcquisitionStage::ImportHandoff => (97.0, 100.0, "Importing acquired audiobook."),
    };

    AcquisitionProgress {
        stage,
        percentage: start + ((end - start) * fraction),
        message: message.to_string(),
        bytes_downloaded,
        bytes_total,
        current_title_id: None,
        position: None,
    }
}

pub fn acquisition_progress_for_current_title(
    mut progress: AcquisitionProgress,
    title_id: impl Into<String>,
    item_index: u32,
    total_items: u32,
) -> AcquisitionProgress {
    if total_items > 0 {
        let completed_titles = item_index.clamp(1, total_items) - 1;
        progress.percentage =
            (completed_titles as f32 * 100.0 + progress.percentage) / total_items as f32;
    }
    progress.current_title_id = Some(title_id.into());
    progress.position = Some(ItemPosition {
        index: item_index,
        total: total_items,
    });
    progress
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
