pub(crate) fn companions_of<'a>(
    titles: &'a crate::session::TitlesSnapshot,
    source_id: &str,
) -> &'a [String] {
    titles
        .titles
        .iter()
        .flat_map(|title| &title.sources)
        .find(|source| source.file.input_id == source_id)
        .map_or(&[], |source| source.companions.as_slice())
}

pub(crate) fn has_companions(titles: &crate::session::TitlesSnapshot) -> bool {
    titles
        .titles
        .iter()
        .flat_map(|title| &title.sources)
        .any(|source| !source.companions.is_empty())
}
