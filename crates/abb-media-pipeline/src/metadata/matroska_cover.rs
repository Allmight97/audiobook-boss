pub(super) fn is_cover(name: &str, mime: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(
        stem,
        "cover" | "small_cover" | "cover_land" | "small_cover_land"
    ) && matches!(extension, "jpg" | "jpeg" | "png")
        && matches!(mime, "image/jpeg" | "image/png")
}
