use super::*;
use std::sync::Mutex;

#[test]
fn emitted_progress_normalizes_non_finite_percentage() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let emitter = ProgressEmitter::new(
        JobIdentity {
            operation_id: "operation".to_string(),
            job_id: None,
            input_index: 7,
        },
        Arc::new(move |event: &ProgressEvent| {
            sink.lock()
                .expect("capture progress event")
                .push(event.percentage);
        }),
    );

    emitter.emit_converting_progress(f32::NAN, "Encoding", None, None);

    assert_eq!(*events.lock().expect("read progress events"), [0.0]);
}
