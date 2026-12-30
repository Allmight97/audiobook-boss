#[cfg(target_os = "macos")]
mod about;
#[cfg(target_os = "macos")]
mod focus;
mod identity;
mod log_file;
mod open;
mod opened_files;
mod paths;
mod window_size;

#[cfg(target_os = "macos")]
pub use about::show_about_panel;
#[cfg(target_os = "macos")]
pub use focus::report_the_focused_control;
pub use identity::{
    current_launch_identity, current_run_id, production_identity_refusal,
    refuses_production_identity, window_title, LaunchIdentity, BUILD_REVISION,
};
pub use log_file::init_logger;
pub use open::{open_path, open_url, reveal_path, REVEAL_ACTION};
#[cfg(not(target_os = "macos"))]
pub use opened_files::collect_launch_paths;
pub use opened_files::{paths_from_urls, HeldFiles};
pub use paths::{current_app_paths, AppPaths};
pub use window_size::{monitor_fit_window_size, MIN_HEIGHT, MIN_WIDTH};

#[cfg(test)]
#[path = "platform_tests.rs"]
mod tests;
