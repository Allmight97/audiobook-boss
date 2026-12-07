#[cfg(any(not(target_os = "macos"), test))]
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use abb_engine::Engine;
use tauri::{AppHandle, Manager, Runtime};

#[derive(Default)]
pub(crate) struct HeldFiles(Mutex<Vec<PathBuf>>);

impl HeldFiles {
    fn paths(&self) -> MutexGuard<'_, Vec<PathBuf>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn open<R: Runtime>(app: &AppHandle<R>, urls: Vec<tauri::Url>) {
    let paths: Vec<PathBuf> = urls
        .into_iter()
        .filter_map(|url| url.to_file_path().ok())
        .collect();
    open_paths(app, paths);
}

#[cfg(any(not(target_os = "macos"), test))]
pub(crate) fn collect_launch_paths<I>(args: I) -> Vec<PathBuf>
where
    I: IntoIterator<Item = OsString>,
{
    let mut paths = Vec::new();
    let mut literal_only = false;
    for raw in args {
        if !literal_only {
            if raw == "--" {
                literal_only = true;
                continue;
            }
            if raw.to_str().is_some_and(|text| text.starts_with('-')) {
                continue;
            }
        }
        if raw.is_empty() {
            continue;
        }
        if let Some(text) = raw.to_str() {
            if let Ok(url) = tauri::Url::parse(text) {
                if url.scheme() == "file" {
                    if let Ok(path) = url.to_file_path() {
                        paths.push(path);
                    }
                    continue;
                }
            }
        }
        paths.push(PathBuf::from(raw));
    }
    paths
}

#[cfg(any(not(target_os = "macos"), test))]
pub(crate) fn open_launch_args<R: Runtime, I>(app: &AppHandle<R>, args: I)
where
    I: IntoIterator<Item = OsString>,
{
    open_paths(app, collect_launch_paths(args));
}

fn open_paths<R: Runtime>(app: &AppHandle<R>, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    match app.try_state::<Engine>() {
        Some(engine) => import(&engine, paths),
        None => {
            log::info!("Holding {} opened files for the engine", paths.len());
            app.state::<HeldFiles>().paths().extend(paths);
        }
    }
}

pub(crate) fn import_on_start<R: Runtime>(app: &AppHandle<R>, engine: &Engine) {
    #[cfg(not(target_os = "macos"))]
    open_launch_args(app, std::env::args_os().skip(1));
    import_held(app, engine);
}

pub(crate) fn import_held<R: Runtime>(app: &AppHandle<R>, engine: &Engine) {
    let paths = std::mem::take(&mut *app.state::<HeldFiles>().paths());
    if !paths.is_empty() {
        import(engine, paths);
    }
}

fn import(engine: &Engine, paths: Vec<PathBuf>) {
    if let Err(error) = tauri::async_runtime::block_on(engine.open_audio_files(paths)) {
        log::warn!("Opened audio files were not imported: {error}");
    }
}

#[cfg(test)]
#[path = "opened_files_tests.rs"]
mod tests;
