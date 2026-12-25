#[expect(
    unsafe_code,
    reason = "GPUI 0.3.0 never tells macOS which control in its window has keyboard focus"
)]
pub fn report_the_focused_control() {
    // SAFETY: GPUIWindow is the NSWindow subclass that GPUI registers at load, this binary links
    // accesskit_macos statically, and the app calls this once.
    unsafe { accesskit_macos::add_focus_forwarder_to_window_class("GPUIWindow") }
}
