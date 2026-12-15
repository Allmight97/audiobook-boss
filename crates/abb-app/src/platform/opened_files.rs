use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use tokio::sync::Notify;

#[derive(Default)]
pub struct HeldFiles {
    paths: Mutex<Vec<PathBuf>>,
    arrived: Notify,
}

impl HeldFiles {
    pub fn hold(&self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        log::info!("Holding {} opened files for the engine", paths.len());
        self.paths
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(paths);
        self.arrived.notify_one();
    }

    pub fn take(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *self.paths.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub async fn arrived(&self) {
        self.arrived.notified().await;
    }
}

fn file_url_path(text: &str) -> Option<Option<PathBuf>> {
    let url = url::Url::parse(text).ok()?;
    (url.scheme() == "file").then(|| url.to_file_path().ok())
}

pub fn paths_from_urls(urls: Vec<String>) -> Vec<PathBuf> {
    urls.iter()
        .filter_map(|url| file_url_path(url).flatten())
        .collect()
}

#[cfg(any(test, not(target_os = "macos")))]
pub fn collect_launch_paths<I>(args: I) -> Vec<PathBuf>
where
    I: IntoIterator<Item = std::ffi::OsString>,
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
        match raw.to_str().and_then(file_url_path) {
            Some(path) => paths.extend(path),
            None => paths.push(PathBuf::from(raw)),
        }
    }
    paths
}
