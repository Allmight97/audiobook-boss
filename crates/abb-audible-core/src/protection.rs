use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaContainerKind {
    M4b,
    M4a,
    Aax,
    Aaxc,
    Dash,
    SupplementalPdf,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaProtectionKind {
    None,
    AudibleAax,
    AudibleAaxc,
    AudibleDash,
    Widevine,
    UnknownProtected,
}

pub(crate) fn classify_media_container_path(path: &Path) -> MediaContainerKind {
    match path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .as_deref()
    {
        Some("m4b") => MediaContainerKind::M4b,
        Some("m4a") => MediaContainerKind::M4a,
        Some("aax") => MediaContainerKind::Aax,
        Some("aaxc") => MediaContainerKind::Aaxc,
        Some("mpd") | Some("dash") => MediaContainerKind::Dash,
        Some("pdf") => MediaContainerKind::SupplementalPdf,
        _ => MediaContainerKind::Unknown,
    }
}

pub(crate) fn protection_for_container(
    container: MediaContainerKind,
    drm_kind: Option<&str>,
) -> MediaProtectionKind {
    if drm_kind.is_some_and(|kind| kind.eq_ignore_ascii_case("widevine")) {
        return MediaProtectionKind::Widevine;
    }

    match container {
        MediaContainerKind::M4b | MediaContainerKind::M4a | MediaContainerKind::SupplementalPdf => {
            MediaProtectionKind::None
        }
        MediaContainerKind::Aax => MediaProtectionKind::AudibleAax,
        MediaContainerKind::Aaxc => MediaProtectionKind::AudibleAaxc,
        MediaContainerKind::Dash => MediaProtectionKind::AudibleDash,
        MediaContainerKind::Unknown => {
            if drm_kind.is_some() {
                MediaProtectionKind::UnknownProtected
            } else {
                MediaProtectionKind::None
            }
        }
    }
}

pub(crate) fn container_is_import_ready_audio(container: MediaContainerKind) -> bool {
    matches!(container, MediaContainerKind::M4b | MediaContainerKind::M4a)
}

#[cfg(test)]
#[path = "protection_tests.rs"]
mod tests;
