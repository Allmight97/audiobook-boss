use super::*;
use std::path::PathBuf;

fn custom_template(template: &str) -> OutputPlan {
    let mut plan = OutputPlan::default();
    plan.set_directory("/out".to_string());
    plan.set_preset(NamingPreset::CustomTemplate);
    plan.set_template(template.to_string());
    plan
}

fn reason_for(template: &str) -> String {
    let metadata = AudiobookMetadata::default();
    let source = PathBuf::from("/books/a.m4b");
    match custom_template(template).preview(Some((&metadata, &source, AudiobookFormat::M4b))) {
        OutputPreview::Unavailable { message } => message,
        other @ (OutputPreview::NoDirectory
        | OutputPreview::NoTitle
        | OutputPreview::Path { .. }) => panic!("expected an unavailable preview, got {other:?}"),
    }
}

fn assert_no_error_prefix(reason: &str) {
    for prefix in ["Invalid input", "File validation failed"] {
        assert!(!reason.starts_with(prefix), "{reason}");
    }
}

#[test]
fn a_refused_template_names_its_problem_with_no_error_prefix() {
    for (template, problem) in [("{foo}", "{foo}"), ("../{title}", "traversal")] {
        let reason = reason_for(template);

        assert_no_error_prefix(&reason);
        assert!(reason.contains(problem), "{reason}");
    }
}
