use super::stage_table::{
    finished_stage, for_event, for_result, ChildStep, Ending, CANCELLING_STAGE,
};
use super::{FinishedStatus, WorkProgressStage};
use abb_media_pipeline::processing::{EventStage, ProcessResultStatus};

#[test]
fn every_result_status_maps_to_its_child_and_stage() {
    use ProcessResultStatus as Result;
    use WorkProgressStage as Stage;
    let rows = [
        (Result::Success, Ending::Completed, Stage::Complete),
        (Result::Skipped, Ending::Skipped, Stage::Complete),
        (Result::Cancelled, Ending::Cancelled, Stage::Cancelled),
        (Result::Failed, Ending::Failed, Stage::Failed),
    ];
    for (result, ending, stage) in rows {
        assert_eq!(for_result(result), (ending, stage), "{result:?}");
    }
}

#[test]
fn every_event_stage_maps_to_its_child_and_stage() {
    use ChildStep::{Ended, Running};
    use EventStage as Event;
    use WorkProgressStage as Stage;
    let rows = [
        (Event::Analyzing, Running, Stage::Analyzing),
        (Event::Converting, Running, Stage::Converting),
        (Event::Writing, Running, Stage::Writing),
        (Event::Completed, Ended(Ending::Completed), Stage::Complete),
        (Event::Skipped, Ended(Ending::Skipped), Stage::Complete),
        (Event::Failed, Ended(Ending::Failed), Stage::Failed),
        (Event::Cancelled, Ended(Ending::Cancelled), Stage::Cancelled),
    ];
    for (event, child, stage) in rows {
        let row = for_event(event);
        assert_eq!((row.child, row.stage), (child, stage), "{event:?}");
    }
}

#[test]
fn each_finished_status_shows_its_stage_and_cancelling_shows_the_cleaning_stage() {
    use FinishedStatus as Status;
    let rows = [
        (Status::Completed, WorkProgressStage::Complete),
        (Status::Mixed, WorkProgressStage::Complete),
        (Status::Cancelled, WorkProgressStage::Cancelled),
        (Status::Failed, WorkProgressStage::Failed),
    ];
    for (status, stage) in rows {
        assert_eq!(finished_stage(status), stage, "{status:?}");
    }
    assert_eq!(CANCELLING_STAGE, WorkProgressStage::Cleaning);
}
