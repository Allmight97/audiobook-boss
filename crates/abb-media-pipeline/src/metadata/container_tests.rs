use super::Container;

#[test]
fn names_a_container_from_a_format_name_or_an_extension() {
    for (format_name, container) in [
        ("mov,mp4,m4a,3gp,3g2,mj2", Container::Mp4),
        ("mp4", Container::Mp4),
        ("matroska,webm", Container::Matroska),
        ("mp3", Container::Mp3),
        ("aac", Container::Adts),
        ("wav", Container::Wav),
        ("flac", Container::Other("flac".to_string())),
    ] {
        assert_eq!(
            Container::from_format_name(format_name),
            container,
            "{format_name}"
        );
    }
    for (extension, container) in [
        ("m4b", Some(Container::Mp4)),
        ("mka", Some(Container::Matroska)),
        ("xyz", None),
    ] {
        assert_eq!(
            Container::from_extension(extension),
            container,
            "{extension}"
        );
    }
}

#[test]
fn matroska_stores_chapter_ends_and_mp4_derives_them() {
    assert!(!Container::Mp4.stores_chapter_ends());
    assert!(Container::Matroska.stores_chapter_ends());
}
