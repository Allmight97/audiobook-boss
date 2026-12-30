use super::stage::ChildStep;
use super::WorkProgressStage;
use abb_media_pipeline::processing::{EventStage, ProcessResultStatus};

#[test]
fn every_event_stage_maps_to_its_child_and_stage() {
    use ChildStep::{Ended, Running};
    use EventStage as Event;
    use ProcessResultStatus as Result;
    use WorkProgressStage as Stage;
    let rows = [
        (
            Event::Analyzing,
            Running(Stage::Analyzing),
            Stage::Analyzing,
        ),
        (
            Event::Converting,
            Running(Stage::Converting),
            Stage::Converting,
        ),
        (Event::Writing, Running(Stage::Writing), Stage::Writing),
        (Event::Completed, Ended(Result::Success), Stage::Complete),
        (Event::Skipped, Ended(Result::Skipped), Stage::Complete),
        (Event::Failed, Ended(Result::Failed), Stage::Failed),
        (Event::Cancelled, Ended(Result::Cancelled), Stage::Cancelled),
    ];
    for (event, step, stage) in rows {
        assert_eq!(ChildStep::from(event), step, "{event:?}");
        assert_eq!(step.stage(), stage, "{event:?}");
    }
}
