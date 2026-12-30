use abb_audible_core::{library_items_from_page, LibraryItem};
use serde_json::Value;

use crate::remote_source::{RemoteTitle, RemoteTitleAvailability};

pub(super) fn parse_library_titles(payload: &Value) -> Vec<RemoteTitle> {
    library_items_from_page(payload)
        .into_iter()
        .map(remote_title)
        .collect()
}

fn remote_title(item: LibraryItem) -> RemoteTitle {
    RemoteTitle {
        availability: title_availability(&item),
        title_id: item.title_id,
        title: item
            .title
            .unwrap_or_else(|| "Untitled Audible title".to_string()),
        authors: item.authors,
        narrators: item.narrators,
        cover: item
            .cover_url
            .as_deref()
            .map(crate::session::cover_remote_address),
        supplemental_pdf_available: item.supplemental_pdf_available,
    }
}

fn title_availability(item: &LibraryItem) -> RemoteTitleAvailability {
    if item.revoked {
        RemoteTitleAvailability::Revoked
    } else if item.playable != Some(false) {
        RemoteTitleAvailability::Available
    } else if item.ayce == Some(true) {
        RemoteTitleAvailability::CatalogOnly
    } else {
        RemoteTitleAvailability::ProviderUnavailable
    }
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;
