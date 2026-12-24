use super::stage_table::{for_event, ChildStep, Ending};
use super::WorkProgressStage;
use abb_media_pipeline::processing::EventStage;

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
