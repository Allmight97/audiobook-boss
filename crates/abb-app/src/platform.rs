mod identity;
mod log_file;
mod open;
mod opened_files;
mod paths;
mod window_size;

pub use identity::{
    current_launch_identity, current_run_id, dev_identifier_for_root, launch_identity,
    launch_run_id, production_identity_refusal, refuses_production_identity, window_title,
    LaunchIdentity, BUILD_REVISION, PRODUCTION_IDENTIFIER, PRODUCT_NAME,
};
pub use log_file::{
    init_logger, open_log, LogFile, Rotation, StderrAndFile, CURRENT_LOG, LAUNCH_LOCK,
    MAX_LOG_BYTES, PREVIOUS_LOG,
};
pub use open::{open_command, open_path, open_url, reveal_path, OpenAction};
pub use opened_files::{collect_launch_paths, paths_from_urls, HeldFiles};
pub use paths::{app_paths_for, current_app_paths, debug_log_dir, AppPaths, PathOs};
pub use window_size::{monitor_fit_window_size, MIN_HEIGHT, MIN_WIDTH};

#[cfg(test)]
#[path = "platform_tests.rs"]
mod tests;
