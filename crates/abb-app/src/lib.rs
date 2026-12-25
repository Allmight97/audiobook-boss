#![deny(unsafe_code)]

mod bridge;
mod covered;
mod launch;
mod link;
mod platform;
mod quit;
mod shell;
mod store;
mod theme;
mod ui;
mod workspace;

#[cfg(test)]
mod test_support;

use std::sync::Arc;

use gpui::Application;

use platform::{
    current_app_paths, current_launch_identity, current_run_id, init_logger, paths_from_urls,
    production_identity_refusal, refuses_production_identity, HeldFiles,
};

pub fn run() {
    let identity = current_launch_identity();
    let paths = current_app_paths(&identity.identifier);
    let refused = refuses_production_identity(cfg!(debug_assertions), &identity.identifier);
    if refused {
        eprintln!("{}", production_identity_refusal());
    } else {
        init_logger(paths.as_ref().map(|paths| paths.log_dir.as_path()));
    }
    log::info!(
        "build_identity run_id={} app_id={} app_version={} revision={} pid={} {}",
        current_run_id(),
        identity.identifier,
        env!("CARGO_PKG_VERSION"),
        platform::BUILD_REVISION,
        std::process::id(),
        abb_engine::media_build_identity()
    );

    let held = Arc::new(HeldFiles::default());
    #[cfg(not(target_os = "macos"))]
    held.hold(platform::collect_launch_paths(std::env::args_os().skip(1)));
    let application = Application::with_platform(gpui_platform::current_platform(false));
    let opened = Arc::clone(&held);
    application.on_open_urls(move |urls| opened.hold(paths_from_urls(urls)));

    let bridge = if refused {
        Err(launch::StartupFailure::refused())
    } else {
        launch::start_bridge(&identity, paths)
    };
    let runtime_owner = bridge.as_ref().ok().cloned();
    let _entered = runtime_owner.as_ref().map(|bridge| bridge.enter());
    #[cfg(target_os = "macos")]
    platform::report_the_focused_control();
    application.run(move |cx| launch::launch(&identity, bridge, held, cx));
}
