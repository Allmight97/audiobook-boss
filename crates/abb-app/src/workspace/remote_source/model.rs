use std::cmp::Ordering;
use std::collections::HashSet;

use abb_engine::app_settings::AcquisitionLane;
use abb_engine::remote_source::{
    ProviderId, RemoteAccountStatus, RemoteAcquisitionSnapshot, RemoteRelease, RemoteTitle,
    RemoteUiSnapshot,
};

use super::format::{release_protocol_label, release_protocol_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseSort {
    Seeders,
    Size,
}

impl ReleaseSort {
    pub const ALL: [Self; 2] = [Self::Seeders, Self::Size];

    pub fn label(self) -> &'static str {
        match self {
            Self::Seeders => "Most seeders",
            Self::Size => "Largest first",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Seeders => 0,
            Self::Size => 1,
        }
    }

    pub fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Seeders,
            _ => Self::Size,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaneControls {
    pub logout: bool,
    pub connect: bool,
    pub library: bool,
    pub search: bool,
    pub setup_hint: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct TitleFilter<'a> {
    pub query: &'a str,
    pub supplemental_pdf_only: bool,
    pub hide_unavailable: bool,
}

pub fn provider_from_lane(lane: AcquisitionLane) -> ProviderId {
    match lane {
        AcquisitionLane::Audible => ProviderId::Audible,
        AcquisitionLane::Indexer => ProviderId::Indexer,
    }
}

pub fn lane_controls(remote: &RemoteUiSnapshot) -> LaneControls {
    let connected = remote
        .account
        .as_ref()
        .is_some_and(|account| account.status == RemoteAccountStatus::Connected);
    match remote.lane {
        ProviderId::Audible => LaneControls {
            logout: connected,
            connect: !connected,
            library: connected,
            search: false,
            setup_hint: false,
        },
        ProviderId::Indexer => LaneControls {
            logout: false,
            connect: false,
            library: false,
            search: connected,
            setup_hint: !connected,
        },
    }
}

pub fn status_message(
    remote: &RemoteUiSnapshot,
    acquisition: &RemoteAcquisitionSnapshot,
    local_error: Option<&str>,
) -> String {
    if let Some(error) = local_error.filter(|text| !text.trim().is_empty()) {
        return error.to_string();
    }
    match remote.lane {
        ProviderId::Indexer => remote.indexer.message.clone(),
        ProviderId::Audible => match &acquisition.job {
            Some(job) if !job.state.is_done() => job.progress.message.clone(),
            Some(_) | None => remote.audible_message.clone(),
        },
    }
}

pub fn visible_title_indices(titles: &[RemoteTitle], filter: TitleFilter<'_>) -> Vec<usize> {
    let normalized = filter.query.trim().to_lowercase();
    titles
        .iter()
        .enumerate()
        .filter(|(_, title)| !filter.supplemental_pdf_only || title.supplemental_pdf_available)
        .filter(|(_, title)| !filter.hide_unavailable || title.availability.acquirable)
        .filter(|(_, title)| normalized.is_empty() || title_matches_query(title, &normalized))
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
pub fn visible_titles<'a>(
    titles: &'a [RemoteTitle],
    filter: TitleFilter<'_>,
) -> Vec<&'a RemoteTitle> {
    visible_title_indices(titles, filter)
        .into_iter()
        .map(|index| &titles[index])
        .collect()
}

fn title_matches_query(title: &RemoteTitle, normalized: &str) -> bool {
    let haystack = format!(
        "{} {} {}",
        title.title,
        title.authors.join(" "),
        title.narrators.join(" ")
    )
    .to_lowercase();
    haystack.contains(normalized)
}

pub fn selected_title_summary(selected_ids: &[String], visible: &[&RemoteTitle]) -> String {
    let count = selected_ids.len();
    if count == 0 {
        return "0 selected".to_string();
    }
    let visible_ids: HashSet<&str> = visible
        .iter()
        .map(|title| title.title_id.as_str())
        .collect();
    let hidden = selected_ids
        .iter()
        .filter(|id| !visible_ids.contains(id.as_str()))
        .count();
    let title_word = plural_title(count);
    if hidden == 0 {
        return format!("{count} {title_word} selected");
    }
    let hidden_word = plural_title(hidden);
    format!("{count} {title_word} selected ({hidden} {hidden_word} hidden by filter)")
}

fn plural_title(count: usize) -> &'static str {
    if count == 1 {
        "title"
    } else {
        "titles"
    }
}

pub fn visible_releases<'a>(
    releases: &'a [RemoteRelease],
    query: &str,
    sort: ReleaseSort,
) -> Vec<&'a RemoteRelease> {
    let normalized = query.trim().to_lowercase();
    let mut visible: Vec<&'a RemoteRelease> = releases
        .iter()
        .filter(|release| normalized.is_empty() || release_matches_query(release, &normalized))
        .collect();
    visible.sort_by(|left, right| compare_releases(left, right, sort));
    visible
}

fn release_matches_query(release: &RemoteRelease, normalized: &str) -> bool {
    let mut parts = vec![
        release.title.as_str(),
        release.indexer.as_str(),
        release_protocol_name(&release.protocol),
        release_protocol_label(&release.protocol),
    ];
    for category in &release.categories {
        parts.push(category.name.as_str());
    }
    parts.join(" ").to_lowercase().contains(normalized)
}

fn compare_releases(left: &RemoteRelease, right: &RemoteRelease, sort: ReleaseSort) -> Ordering {
    if sort == ReleaseSort::Size {
        let by_size = right.size_bytes.get().cmp(&left.size_bytes.get());
        if by_size != Ordering::Equal {
            return by_size;
        }
    }
    right
        .seeders
        .unwrap_or(0)
        .cmp(&left.seeders.unwrap_or(0))
        .then_with(|| left.title.to_lowercase().cmp(&right.title.to_lowercase()))
        .then_with(|| left.title.cmp(&right.title))
        .then_with(|| left.guid.cmp(&right.guid))
}

pub fn hidden_release_selection_count(
    selected_keys: &[String],
    visible: &[&RemoteRelease],
) -> usize {
    let visible_keys: HashSet<&str> = visible.iter().map(|release| release.key.as_str()).collect();
    selected_keys
        .iter()
        .filter(|key| !visible_keys.contains(key.as_str()))
        .count()
}
