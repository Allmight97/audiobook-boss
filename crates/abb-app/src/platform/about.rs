use objc2::runtime::AnyObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAboutPanelOptionVersion, NSApplication};
use objc2_foundation::{NSDictionary, NSString};

#[expect(
    unsafe_code,
    reason = "AppKit's About window takes its build label through an untyped dictionary"
)]
pub fn show_about_panel() {
    let Some(main_thread) = MainThreadMarker::new() else {
        log::warn!("The About window can open only from the main thread");
        return;
    };
    let build = NSString::from_str(super::BUILD_REVISION);
    let build: &AnyObject = &build;
    // SAFETY: AppKit defines this constant key and documents its value as an NSString.
    unsafe {
        let options = NSDictionary::from_slices(&[NSAboutPanelOptionVersion], &[build]);
        NSApplication::sharedApplication(main_thread)
            .orderFrontStandardAboutPanelWithOptions(&options);
    }
}
