use super::*;

fn log_identity(operation_id: &str, job_id: &str, input_index: usize) -> JobIdentity {
    JobIdentity {
        operation_id: operation_id.to_string(),
        job_id: Some(job_id.to_string()),
        input_index,
    }
}

#[test]
fn processing_job_record_format_pins_started_and_terminal_contracts() {
    assert_eq!(
        format_processing_job_record(
            &log_identity("operation-012", "job-123", 0),
            ProcessingJobLogEvent::Started,
            ProcessingJobLogStatus::Running,
            None,
        ),
        "processing_job event=started operation_id=operation-012 job_id=job-123 input_index=0 kind=processing_batch status=running"
    );

    assert_eq!(
        format_processing_job_record(
            &log_identity(
                "operation-123",
                "job-456",
                4),
            ProcessingJobLogEvent::Terminal,
            ProcessingJobLogStatus::Success,
            Some(321),
        ),
        "processing_job event=terminal operation_id=operation-123 job_id=job-456 input_index=4 kind=processing_batch status=success elapsed_ms=321"
    );

    assert_eq!(
        format_processing_job_record(
            &log_identity(
                "operation-123",
                "job-789",
                5),
            ProcessingJobLogEvent::Terminal,
            ProcessingJobLogStatus::Cancelled,
            Some(654),
        ),
        "processing_job event=terminal operation_id=operation-123 job_id=job-789 input_index=5 kind=processing_batch status=cancelled elapsed_ms=654"
    );
}

#[test]
fn the_requested_fields_are_logged_with_their_operation_but_never_their_value() {
    use crate::metadata::{MetadataIntentPatch, PatchOp};

    assert_eq!(
        describe_requested_fields(Some(&MetadataIntentPatch {
            title: Some(PatchOp::Set("Private title".to_string())),
            artist: Some(PatchOp::Clear),
            ..Default::default()
        })),
        "artist=clear,title=set"
    );
    assert_eq!(describe_requested_fields(None), "none");
}
