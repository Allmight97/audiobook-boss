use super::*;

#[test]
fn progress_never_goes_backward_across_stages() {
    let mut last = 0.0;
    for stage in [
        AcquisitionStage::License,
        AcquisitionStage::Download,
        AcquisitionStage::Decryption,
        AcquisitionStage::Validation,
        AcquisitionStage::ImportHandoff,
    ] {
        for fraction in [0.0, 0.5, 1.0] {
            let percentage = acquisition_progress(stage, Some(fraction), None, None).percentage;
            assert!(
                percentage >= last,
                "{stage:?} at {fraction} went back from {last} to {percentage}"
            );
            last = percentage;
        }
    }
    assert!(last <= 100.0);
}

#[test]
fn a_title_scope_names_its_place_in_the_batch() {
    let progress = acquisition_progress(AcquisitionStage::Download, Some(0.5), None, None);
    let scoped = acquisition_progress_for_current_title(progress, "B000000001", 2, 3);

    assert_eq!(scoped.current_title_id.as_deref(), Some("B000000001"));
    assert_eq!(scoped.position, Some(ItemPosition { index: 2, total: 3 }));
}

#[test]
fn multi_title_progress_is_one_batch_bar() {
    let halfway = || acquisition_progress(AcquisitionStage::Download, Some(0.5), None, None);

    let first = acquisition_progress_for_current_title(halfway(), "B1", 1, 2);
    let second = acquisition_progress_for_current_title(halfway(), "B2", 2, 2);
    let only = acquisition_progress_for_current_title(halfway(), "B1", 1, 1);

    assert!((first.percentage - 20.0).abs() < 0.001);
    assert!((second.percentage - 70.0).abs() < 0.001);
    assert!((only.percentage - 40.0).abs() < 0.001);
}
