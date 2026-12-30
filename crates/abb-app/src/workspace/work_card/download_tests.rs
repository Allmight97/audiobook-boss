use abb_engine::remote_source::{
    AcquisitionHandoff, AcquisitionJob, AcquisitionJobState, AcquisitionProgress,
    AcquisitionSnapshot, AcquisitionStage, HandoffRefusal, ItemPosition, JobEnding, PdfHandoff,
    RemoteAcquisitionFailureKind, RemoteAcquisitionSnapshot, RemoteLibrarySnapshot,
    RemoteSourceDiagnostic, RemoteTitle, RemoteTitleAvailability, TitlesHandoff,
};
use gpui::{App, TestAppContext, VisualTestContext};

use super::super::tests::open_card;
use super::{segments, standing};
use crate::platform::REVEAL_ACTION;
use crate::store::offer;
use crate::test_support::{click, rig, shows, Rig, Tree};
use crate::theme::DARK;
use crate::workspace::work_card::job::Standing;

pub fn downloading_two_books() -> AcquisitionSnapshot {
    AcquisitionSnapshot {
        job: AcquisitionJob {
            job_id: "download-1".into(),
            progress: AcquisitionProgress {
                stage: AcquisitionStage::Download,
                percentage: 70.0,
                message: "Downloading audiobook.".into(),
                bytes_downloaded: Some(126 * 1024 * 1024),
                bytes_total: Some(300 * 1024 * 1024),
                current_title_id: Some("dune".into()),
                position: Some(ItemPosition { index: 2, total: 2 }),
            },
            diagnostics: Vec::new(),
        },
        state: AcquisitionJobState::Running,
    }
}

pub fn ended(ending: JobEnding, problem: Option<&str>) -> AcquisitionSnapshot {
    let mut job = downloading_two_books();
    job.state = AcquisitionJobState::Done { ending };
    job.job.diagnostics = problem
        .into_iter()
        .map(|message| RemoteSourceDiagnostic {
            kind: RemoteAcquisitionFailureKind::DownloadFailed,
            title_id: None,
            message: message.into(),
        })
        .collect();
    job
}

pub fn imported(count: usize) -> JobEnding {
    JobEnding::Handoff {
        handoff: AcquisitionHandoff::Titles(TitlesHandoff::Imported { count }),
    }
}

pub fn show_download(rig: &Rig, job: AcquisitionSnapshot, cx: &mut App) {
    let parts = &rig.link.parts;
    let library = RemoteLibrarySnapshot {
        revision: parts.remote_library.read(cx).value.revision + 1,
        titles: vec![RemoteTitle {
            title_id: "dune".into(),
            title: "Dune".into(),
            authors: Vec::new(),
            narrators: Vec::new(),
            cover: None,
            supplemental_pdf_available: false,
            availability: RemoteTitleAvailability::Available,
        }],
        diagnostics: Vec::new(),
    };
    let acquisition = RemoteAcquisitionSnapshot {
        revision: parts.remote_acquisition.read(cx).value.revision + 1,
        acquiring: false,
        job: Some(Box::new(job)),
    };
    offer(&parts.remote_library, library, cx);
    offer(&parts.remote_acquisition, acquisition, cx);
}

fn read_with(rig: &Rig, job: AcquisitionSnapshot, cx: &mut VisualTestContext) -> Tree {
    cx.update(|_, cx| show_download(rig, job, cx));
    cx.run_until_parked();
    Tree::read(cx)
}

#[gpui::test]
fn a_download_shows_its_book_its_progress_and_a_cancel(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let tree = read_with(&rig, downloading_two_books(), &mut cx);
    for text in [
        "Audible download: Dune",
        "Downloading audiobook · 2 of 2",
        "126.0 of 300.0 MB · 70%",
        "1 running",
    ] {
        assert!(tree.says(text), "missing {text}");
    }
    assert!(tree.find("Button", "Cancel Audible download").is_some());
    assert!(!shows(&mut cx, "work-invitation"));
}

#[gpui::test]
fn a_long_book_title_leaves_the_progress_and_cancel_inside_the_row(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    cx.update(|_, cx| {
        show_download(&rig, downloading_two_books(), cx);
        let library = &rig.link.parts.remote_library;
        let mut long = (*library.read(cx).value).clone();
        long.revision += 1;
        long.titles[0].title = "The Strange Case of ".repeat(20);
        offer(library, long, cx);
    });
    cx.run_until_parked();
    let row = cx.debug_bounds("download-row").expect("row");
    let activity = cx.debug_bounds("work-activity").expect("activity");
    let percent = cx.debug_bounds("work-percent").expect("percent");
    let cancel = cx.debug_bounds("cancel-download").expect("cancel");
    assert!(
        activity.right() <= percent.left(),
        "{activity:?} {percent:?}"
    );
    assert!(cancel.right() <= row.right(), "{cancel:?} {row:?}");
}

#[gpui::test]
fn cancel_reaches_the_download_it_belongs_to(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    read_with(&rig, downloading_two_books(), &mut cx);
    click(&rig, &mut cx, "cancel-download");
    let refused = cx.read(|cx| rig.link.notices.read(cx).refusal.clone());
    let refused = refused.expect("the engine never started this download");
    assert!(refused.contains("Remote acquisition job"), "{refused}");
}

#[gpui::test]
fn a_download_being_imported_can_no_longer_be_cancelled(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let mut job = downloading_two_books();
    job.state = AcquisitionJobState::HandingOver;
    let tree = read_with(&rig, job, &mut cx);
    assert!(tree.says("Audible download: Dune"));
    assert!(tree.find("Button", "Cancel Audible download").is_none());
}

#[gpui::test]
fn a_finished_download_says_how_it_ended_and_shows_no_progress(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let job = ended(imported(1), Some("Emma could not be downloaded."));
    let tree = read_with(&rig, job, &mut cx);
    assert!(tree.says("1 acquired title imported. Emma could not be downloaded."));
    assert!(!shows(&mut cx, "work-percent"));
    assert!(!tree.says("1 running"));
}

#[gpui::test]
fn a_saved_pdf_can_be_shown_in_its_folder(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let handoff = AcquisitionHandoff::Pdf(PdfHandoff::Saved {
        path: "/library/Dune.pdf".into(),
    });
    let job = ended(JobEnding::Handoff { handoff }, None);
    let tree = read_with(&rig, job, &mut cx);
    let reveal = format!("{REVEAL_ACTION}: Audible download");
    assert!(tree.find("Button", &reveal).is_some());
}

#[test]
fn a_download_stands_as_its_ending_does() {
    let removed = JobEnding::Handoff {
        handoff: AcquisitionHandoff::Titles(TitlesHandoff::Removed {
            reason: HandoffRefusal::NothingAdded,
        }),
    };
    for (job, expected) in [
        (downloading_two_books(), Standing::Running),
        (ended(imported(2), None), Standing::Done),
        (ended(imported(1), Some("One failed.")), Standing::Warned),
        (ended(removed, None), Standing::Failed),
        (ended(JobEnding::Failed, None), Standing::Failed),
        (ended(JobEnding::Cancelled, None), Standing::Cancelled),
    ] {
        assert_eq!(standing(&job), expected);
    }
}

#[test]
fn each_book_fills_its_own_share_of_the_download_bar() {
    let fractions: Vec<f32> = segments(&downloading_two_books().progress, &DARK)
        .iter()
        .map(|segment| (segment.fraction * 10.0).round() / 10.0)
        .collect();
    assert_eq!(fractions, [1.0, 0.4]);
}
