use std::sync::Arc;
use std::time::Duration;

use gpui::TestAppContext;

use super::import_opened_files;
use crate::platform::HeldFiles;
use crate::test_support::{rig, Rig};

fn wait_for_titles(rig: &Rig, expected: usize, cx: &mut TestAppContext) {
    for _ in 0..400 {
        cx.run_until_parked();
        rig.drain(cx);
        if cx.read(|cx| rig.link.parts.titles.read(cx).value.titles.len()) == expected {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        cx.read(|cx| rig.link.parts.titles.read(cx).value.titles.len()),
        expected
    );
}

#[gpui::test]
fn opened_files_reach_session_titles_before_and_after_launch(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let initial = rig.wav("launch-first");
    let later = rig.wav("launch-second");
    let held = Arc::new(HeldFiles::default());
    held.hold(vec![initial]);

    cx.update(|cx| {
        import_opened_files(rig.link.clone(), Arc::clone(&held), cx);
    });
    wait_for_titles(&rig, 1, cx);

    held.hold(vec![later]);
    wait_for_titles(&rig, 2, cx);
}
