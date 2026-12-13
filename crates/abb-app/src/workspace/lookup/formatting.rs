use abb_engine::metadata_lookup::{MetadataSource, OnlineMetadataResult};
use abb_engine::session::{LookupQueuePosition, LookupStatus, QueueStep};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusMessage {
    pub text: String,
    pub tone: StatusTone,
}

fn info(text: impl Into<String>) -> StatusMessage {
    StatusMessage {
        text: text.into(),
        tone: StatusTone::Info,
    }
}

fn success(text: impl Into<String>) -> StatusMessage {
    StatusMessage {
        text: text.into(),
        tone: StatusTone::Success,
    }
}

fn error(text: impl Into<String>) -> StatusMessage {
    StatusMessage {
        text: text.into(),
        tone: StatusTone::Error,
    }
}

fn after_step(step: Option<QueueStep>) -> &'static str {
    match step {
        None => "",
        Some(QueueStep::Applied) => "Metadata applied. ",
        Some(QueueStep::AppliedWithoutCover) => "Metadata applied, but cover art failed to load. ",
        Some(QueueStep::Skipped) => "Skipped. ",
    }
}

fn found_status(count: usize, partial: bool, after: Option<QueueStep>) -> StatusMessage {
    let found = if partial {
        format!(
            "Found {count} results. Some lookup data was unavailable; showing available results."
        )
    } else {
        format!("Found {count} results.")
    };
    let tone = if after == Some(QueueStep::AppliedWithoutCover) {
        StatusTone::Error
    } else if partial {
        StatusTone::Info
    } else {
        StatusTone::Success
    };
    StatusMessage {
        text: format!("{}{found}", after_step(after)),
        tone,
    }
}

pub fn status_message(status: Option<&LookupStatus>) -> StatusMessage {
    let Some(status) = status else {
        return info(String::new());
    };
    match status {
        LookupStatus::NoValidTitle => error("Select a valid file to search metadata."),
        LookupStatus::QueryRequired { after } => error(format!(
            "{}Enter a title, author, or ASIN to search.",
            after_step(*after)
        )),
        LookupStatus::Searching => info("Searching metadata sources…"),
        LookupStatus::Found {
            count,
            partial,
            after,
        } => found_status(*count, *partial, *after),
        LookupStatus::SearchFailed { after } => error(format!(
            "{}Search failed. Check your query and try again.",
            after_step(*after)
        )),
        LookupStatus::SearchSuperseded => error("Search stopped because it changed. Search again."),
        LookupStatus::NoTitleQueued => error("Select at least one file before applying metadata."),
        LookupStatus::Applying => info("Applying metadata…"),
        LookupStatus::ApplySuperseded => {
            error("Apply stopped because the search changed. Apply again.")
        }
        LookupStatus::ApplyRejected => error(
            "Could not apply metadata to the selected file. Review pending edits and try again.",
        ),
        LookupStatus::Applied { cover_failed: true } => {
            error("Metadata applied to form, but cover art failed to load.")
        }
        LookupStatus::Applied {
            cover_failed: false,
        } => success("Metadata applied to form."),
        LookupStatus::QueueComplete { cover_failed: true } => {
            error("Queue complete, but cover art failed to load.")
        }
        LookupStatus::QueueComplete {
            cover_failed: false,
        } => success("Queue complete."),
        LookupStatus::NextTitleRejected { cover_failed } => {
            let prefix = if *cover_failed {
                "Cover art failed to load. "
            } else {
                ""
            };
            error(format!(
                "{prefix}Could not select the next file. Review pending metadata edits and try again."
            ))
        }
    }
}

pub fn queue_context(position: Option<&LookupQueuePosition>) -> String {
    match position {
        Some(position) => format!(
            "File {} of {}: {}",
            position.index + 1,
            position.total,
            position.label
        ),
        None => "No files selected.".to_string(),
    }
}

pub fn format_publication_date(value: Option<&str>) -> String {
    match value.filter(|text| !text.is_empty()) {
        Some(text) => text.to_string(),
        None => "—".to_string(),
    }
}

pub fn format_duration_hours(duration_seconds: Option<u32>) -> String {
    match duration_seconds.filter(|seconds| *seconds > 0) {
        Some(seconds) => format!("{}h", (f64::from(seconds) / 3600.0).round() as u64),
        None => "—".to_string(),
    }
}

pub fn format_series_summary(result: &OnlineMetadataResult) -> String {
    let mut parts = Vec::new();
    if let Some(series) = result.series.as_deref().filter(|text| !text.is_empty()) {
        match result
            .series_part
            .as_deref()
            .filter(|text| !text.is_empty())
        {
            Some(part) => parts.push(format!("Series: {series} #{part}")),
            None => parts.push(format!("Series: {series}")),
        }
    }
    if let Some(subseries) = result.subseries.as_deref().filter(|text| !text.is_empty()) {
        match result
            .subseries_part
            .as_deref()
            .filter(|text| !text.is_empty())
        {
            Some(part) => parts.push(format!("Sub-series: {subseries} #{part}")),
            None => parts.push(format!("Sub-series: {subseries}")),
        }
    }
    if parts.is_empty() {
        "Series: —".to_string()
    } else {
        parts.join(" • ")
    }
}

pub fn source_label(result: &OnlineMetadataResult) -> &'static str {
    match result.source {
        MetadataSource::Audnexus => {
            if result.audible_only == Some(true) {
                "Audible-only"
            } else {
                "Audnexus"
            }
        }
        MetadataSource::Openlibrary => "OpenLibrary",
    }
}

pub fn joined_or_dash(label: &str, items: &[String]) -> String {
    if items.is_empty() {
        format!("{label}: —")
    } else {
        format!("{label}: {}", items.join(", "))
    }
}

#[cfg(test)]
#[path = "formatting_tests.rs"]
mod tests;
