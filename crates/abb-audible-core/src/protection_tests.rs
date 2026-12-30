use super::*;

#[test]
fn classifies_media_containers_by_extension() {
    assert_eq!(
        classify_media_container_path(Path::new("book.m4b")),
        MediaContainerKind::M4b
    );
    assert_eq!(
        classify_media_container_path(Path::new("book.aax")),
        MediaContainerKind::Aax
    );
    assert_eq!(
        classify_media_container_path(Path::new("book.aaxc")),
        MediaContainerKind::Aaxc
    );
    assert_eq!(
        classify_media_container_path(Path::new("book.mpd")),
        MediaContainerKind::Dash
    );
}

#[test]
fn maps_container_and_drm_to_protection_kind() {
    assert_eq!(
        protection_for_container(MediaContainerKind::M4b, None),
        MediaProtectionKind::None
    );
    assert_eq!(
        protection_for_container(MediaContainerKind::Aax, Some("Mpeg")),
        MediaProtectionKind::AudibleAax
    );
    assert_eq!(
        protection_for_container(MediaContainerKind::Aaxc, Some("Mpeg")),
        MediaProtectionKind::AudibleAaxc
    );
    assert_eq!(
        protection_for_container(MediaContainerKind::M4b, Some("Widevine")),
        MediaProtectionKind::Widevine
    );
}
