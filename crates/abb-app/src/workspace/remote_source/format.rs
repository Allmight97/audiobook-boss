use abb_engine::remote_source::{
    AcquisitionProgress, ReleaseGrabSnapshot, ReleaseGrabStatus, RemoteReleaseProtocol, RemoteTitle,
};

pub fn format_release_size_bytes(size_bytes: u64) -> String {
    if size_bytes == 0 {
        return "Unknown size".to_string();
    }
    let mb = size_bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{mb:.1} MB")
    }
}

pub fn release_protocol_label(protocol: &RemoteReleaseProtocol) -> &'static str {
    match protocol {
        RemoteReleaseProtocol::Usenet => "nzb",
        RemoteReleaseProtocol::Torrent => "torrent",
        RemoteReleaseProtocol::Unknown => "unknown",
    }
}

pub fn release_protocol_name(protocol: &RemoteReleaseProtocol) -> &'static str {
    match protocol {
        RemoteReleaseProtocol::Usenet => "usenet",
        RemoteReleaseProtocol::Torrent => "torrent",
        RemoteReleaseProtocol::Unknown => "unknown",
    }
}

pub fn bytes_label(progress: &AcquisitionProgress) -> Option<String> {
    format_progress_bytes(
        progress.bytes_downloaded.map(|bytes| bytes.get()),
        progress.bytes_total.map(|bytes| bytes.get()),
    )
}

pub fn format_progress_bytes(downloaded: Option<u64>, total: Option<u64>) -> Option<String> {
    let downloaded = downloaded? as f64 / (1024.0 * 1024.0);
    match total.filter(|total| *total > 0) {
        Some(total) => {
            let total_mb = total as f64 / (1024.0 * 1024.0);
            Some(format!("{downloaded:.1} / {total_mb:.1} MB"))
        }
        None => Some(format!("{downloaded:.1} MB downloaded")),
    }
}

pub fn progress_title_label(progress: &AcquisitionProgress, title: Option<&RemoteTitle>) -> String {
    format_progress_title(
        &progress.message,
        progress.position.map(|pos| (pos.index, pos.total)),
        title.map(|item| item.title.as_str()),
        progress.current_title_id.is_some(),
    )
}

pub fn format_progress_title(
    message: &str,
    position: Option<(u32, u32)>,
    title_name: Option<&str>,
    has_current_title: bool,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some((index, total)) = position {
        parts.push(format!("{index}/{total}"));
    }
    if let Some(title) = title_name {
        parts.push(title.to_string());
    } else if has_current_title {
        parts.push("Selected title".to_string());
    }
    if parts.is_empty() {
        return message.to_string();
    }
    let prefix = message.trim_end_matches('.');
    format!("{prefix}: {}", parts.join(" - "))
}

pub fn grab_button_label(grab: Option<&ReleaseGrabSnapshot>) -> &'static str {
    match grab.map(|item| &item.status) {
        None => "Grab",
        Some(ReleaseGrabStatus::Queued) => "Queued",
        Some(ReleaseGrabStatus::Sending) => "Sending…",
        Some(ReleaseGrabStatus::Sent) => "✓ Sent",
        Some(ReleaseGrabStatus::Error) => "Retry",
    }
}

pub fn multi_select_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd+Click to select multiple releases."
    } else {
        "Ctrl+Click to select multiple releases."
    }
}
