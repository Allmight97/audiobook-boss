use super::*;
use crate::remote_source::tests::test_runtime;
use tempfile::TempDir;

pub(super) fn awaiting_handoff() -> audible_lane::AudibleSignIn {
    let (_, pending) = crate::remote_source::AudibleProvider::start_auth().expect("auth url");
    audible_lane::AudibleSignIn::AwaitingHandoff(pending)
}

fn refusal(result: Result<UiAction>) -> String {
    match result {
        Err(AppError::InvalidInput(message)) => message,
        _ => panic!("the intent should be refused as invalid input"),
    }
}

#[tokio::test]
async fn the_indexer_lane_is_busy_while_a_reset_holds_its_reservation() {
    let root = TempDir::new().expect("temp root");
    let runtime = test_runtime(&root);
    runtime
        .ui_begin(RemoteUiIntent::SelectLane {
            lane: ProviderId::Indexer,
        })
        .finish()
        .await
        .expect("lane");
    runtime.ui().snapshot.account_status = RemoteDraftStatus::Succeeded;
    assert!(!runtime.ui_snapshot().busy);

    let reservation = runtime.reset_lease().expect("an idle Indexer");
    assert!(runtime.ui_snapshot().busy);
    drop(reservation);

    assert!(!runtime.ui_snapshot().busy);
}

#[test]
fn a_sign_in_in_progress_is_refused_by_every_account_action_in_one_wording() {
    let wording = "Wait for the current account change to finish.";
    for sign_in in [
        audible_lane::AudibleSignIn::Starting,
        audible_lane::AudibleSignIn::Completing,
    ] {
        let mut ui = UiState::default();
        ui.audible.sign_in = sign_in;
        for intent in [
            RemoteUiIntent::SelectLane {
                lane: ProviderId::Audible,
            },
            RemoteUiIntent::Disconnect,
            RemoteUiIntent::AcquireSelected,
        ] {
            assert_eq!(refusal(ui.begin(intent)), wording);
        }
        assert_eq!(
            refusal(ui.begin(RemoteUiIntent::RefreshLibrary)),
            "Wait for the current Audible work before refreshing."
        );
    }
}

#[test]
fn the_indexer_refuses_work_in_one_wording_whatever_it_is_busy_with() {
    let wording = "Wait for the current Indexer search, grab, or save to finish.";
    let busy_states: [fn(&mut UiState); 4] = [
        |ui| ui.snapshot.indexer.searching = true,
        |ui| ui.indexer.grabbing = true,
        |ui| ui.snapshot.connection.save = RemoteDraftStatus::Running,
        |ui| ui.indexer.resetting = true,
    ];
    for make_busy in busy_states {
        let mut ui = UiState::default();
        ui.snapshot.lane = ProviderId::Indexer;
        make_busy(&mut ui);
        let search = RemoteUiIntent::SearchReleases {
            author: "Author".into(),
            title: String::new(),
        };
        assert_eq!(refusal(ui.begin(search)), wording);
        assert_eq!(refusal(ui.begin(RemoteUiIntent::GrabSelected)), wording);
    }
}

#[test]
fn a_lane_change_supersedes_the_library_read_and_the_same_lane_keeps_its_search() {
    let mut ui = UiState::default();
    let library = ui.audible.library_request;

    ui.change_lane(ProviderId::Indexer);

    assert_eq!(ui.audible.library_request, library + 1);

    let search = ui.indexer.search_request;
    ui.change_lane(ProviderId::Indexer);

    assert_eq!(ui.indexer.search_request, search);
}
