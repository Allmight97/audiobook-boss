use super::types::OutputVerdict;
use super::types::{CollisionPolicy, ResolvedOutputPlan};
use crate::errors::{MediaError, Result};

pub struct OutputPlanReview<'a> {
    pub(crate) expected_signature: Option<&'a str>,
    pub(crate) current_signature: &'a str,
    pub(crate) collision_policy: CollisionPolicy,
}

pub fn enforce_output_plan_review<'a>(
    review: OutputPlanReview<'_>,
    outputs: impl IntoIterator<Item = &'a ResolvedOutputPlan>,
) -> Result<()> {
    let outputs = outputs.into_iter().collect::<Vec<_>>();

    if let Some(signature) = review.expected_signature {
        if signature != review.current_signature {
            return Err(MediaError::FileValidation(
                "Output collision state changed after review. Review the collision dialog and try again."
                    .to_string(),
            ));
        }
    }

    if review.collision_policy != CollisionPolicy::Fail && review.expected_signature.is_none() {
        return Err(MediaError::InvalidInput(
            "Collision policy selections require a reviewed preflight plan.".to_string(),
        ));
    }

    if let Some(output) = outputs
        .iter()
        .copied()
        .find(|output| output.verdict() == OutputVerdict::Blocked)
    {
        return Err(MediaError::FileValidation(output.review_message()));
    }

    if review.expected_signature.is_none() {
        if let Some(output) = outputs
            .iter()
            .copied()
            .find(|output| output.verdict() == OutputVerdict::Review)
        {
            return Err(MediaError::FileValidation(output.review_message()));
        }
    }

    Ok(())
}
