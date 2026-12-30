use abb_engine::remote_source::{ReleaseGrabSnapshot, ReleaseGrabStatus, RemoteReleaseProtocol};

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
