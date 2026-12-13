use abb_engine::app_settings::{SettingsRecovery, SettingsUnit};
use abb_engine::audio::{AudioFile, AudioStatus, ProbedAudio};
use abb_engine::session::{
    InputNotice, SortDirection, SubmissionStatus, SubmitRefusal, TitleSnapshot,
};

#[cfg(target_os = "macos")]
const QUIT_SHORTCUT: &str = "⌘Q";
#[cfg(not(target_os = "macos"))]
const QUIT_SHORTCUT: &str = "Ctrl+Q";

pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "---".to_string();
    }
    let whole = seconds.floor() as u64;
    let (hours, minutes, secs) = (whole / 3600, (whole % 3600) / 60, whole % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

pub fn format_file_size(bytes: f64) -> String {
    if !bytes.is_finite() {
        return "---".to_string();
    }
    let units = ["B", "KB", "MB", "GB"];
    let mut size = bytes;
    let mut unit = 0;
    while size >= 1024.0 && unit < units.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.1} {}", units[unit])
}

pub fn format_bitrate(bits_per_second: Option<u32>) -> String {
    match bits_per_second {
        Some(bits) if bits > 0 => {
            let kbps = (f64::from(bits) / 100.0).round() / 10.0;
            format!("{kbps} kbps")
        }
        Some(_) | None => "N/A".to_string(),
    }
}

pub fn basename(file: &AudioFile) -> String {
    file.path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| file.path.to_string_lossy().into_owned())
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn ready_details(
    file: &AudioFile,
    probed: &ProbedAudio,
    duration: f64,
    size: f64,
    chapters: usize,
) -> String {
    let artist = file
        .artist
        .as_deref()
        .map(|artist| format!("{artist} • "))
        .unwrap_or_default();
    let length = if duration > 0.0 {
        format_duration(duration)
    } else {
        "---".to_string()
    };
    let bytes = if size > 0.0 {
        format_file_size(size)
    } else {
        "---".to_string()
    };
    let chapters = if chapters > 0 {
        format!(" • {}", plural(chapters, "chapter", "chapters"))
    } else {
        String::new()
    };
    format!("{artist}{length} • {bytes} • {}{chapters}", probed.format)
}

pub fn file_details(file: &AudioFile) -> String {
    match &file.status {
        AudioStatus::Ready(probed) => ready_details(
            file,
            probed,
            probed.duration,
            probed.size,
            probed.chapter_plan.chapters.len(),
        ),
        AudioStatus::RemovedFinished => "Exported. Its download was removed to save space; \
                                         acquire it again to export it again."
            .to_string(),
        AudioStatus::Failed { error } => format!("Error: {error}"),
    }
}

pub fn title_details(title: &TitleSnapshot) -> String {
    match (&title.anchor.status, title.sources.len() > 1) {
        (AudioStatus::Ready(probed), true) => ready_details(
            &title.anchor,
            probed,
            title.totals.duration_seconds,
            title.totals.size_bytes,
            title.totals.chapter_count,
        ),
        (AudioStatus::Ready(_) | AudioStatus::Failed { .. } | AudioStatus::RemovedFinished, _) => {
            file_details(&title.anchor)
        }
    }
}

pub fn channel_label(channels: u32) -> String {
    match channels {
        1 => "Mono".to_string(),
        2 => "Stereo".to_string(),
        other => format!("{other} channels"),
    }
}

pub fn audio_properties(file: &AudioFile) -> String {
    let probed = file.probed();
    let bitrate = probed
        .and_then(|probed| probed.bitrate)
        .map_or("Bitrate unknown".to_string(), |bits| {
            format_bitrate(Some(bits))
        });
    let rate = probed
        .and_then(|probed| probed.sample_rate)
        .map_or("Sample rate unknown".to_string(), |rate| {
            format!("{} kHz", f64::from(rate) / 1000.0)
        });
    let channels = probed
        .and_then(|probed| probed.channels)
        .filter(|channels| *channels > 0)
        .map_or("Channels unknown".to_string(), channel_label);
    let codec = probed
        .and_then(|probed| probed.codec_label.as_deref())
        .map(str::trim)
        .filter(|codec| !codec.is_empty())
        .unwrap_or("Codec unknown");
    [bitrate, rate, channels, codec.to_string()].join(" · ")
}

pub fn status_label(file: &AudioFile) -> &'static str {
    match file.status {
        AudioStatus::Ready(_) => "Ready",
        AudioStatus::Failed { .. } => "Not readable",
        AudioStatus::RemovedFinished => "Exported",
    }
}

pub fn list_counts(titles: &[TitleSnapshot]) -> String {
    let files: usize = titles.iter().map(|title| title.sources.len()).sum();
    format!(
        "{} · {files} files",
        plural(titles.len(), "title", "titles")
    )
}

pub fn sort_label(direction: SortDirection) -> &'static str {
    match direction {
        SortDirection::Descending => "Sort: Z-A",
        SortDirection::None | SortDirection::Ascending => "Sort: A-Z",
    }
}

pub fn notice_text(notice: &InputNotice) -> String {
    match notice {
        InputNotice::OrderLocked => {
            "Order locked while processing. Wait for completion to add files.".to_string()
        }
        InputNotice::NoSupportedFiles { formats_text } => {
            format!("No supported audio files found. Please use {formats_text} files.")
        }
        InputNotice::DuplicatesOnly => {
            "No new files added. All analyzed files were already in the list.".to_string()
        }
        InputNotice::SkippedPaths { skipped } => {
            std::iter::once("Skipped what ABB could not read:".to_string())
                .chain(
                    skipped
                        .iter()
                        .map(|path| format!("{} ({})", path.path, path.reason)),
                )
                .collect::<Vec<_>>()
                .join("\n")
        }
        InputNotice::AnalysisFailed { error } => error.message.clone(),
    }
}

pub fn refusal_text(reason: &SubmitRefusal) -> String {
    match reason {
        SubmitRefusal::NoTitles => "Import at least one audio file before encoding.".to_string(),
        SubmitRefusal::NoValidTitles => "No readable audio files are ready to encode.".to_string(),
        SubmitRefusal::NoOutputDirectory => "Choose an output folder before encoding.".to_string(),
        SubmitRefusal::InvalidSource => "One or more source files are not readable.".to_string(),
        SubmitRefusal::AudioChoiceRequired => {
            "Choose an audio format for grouped titles before encoding.".to_string()
        }
        SubmitRefusal::ChapterReview { message } | SubmitRefusal::DraftInvalid { message } => {
            message.clone()
        }
        SubmitRefusal::NoTarget => "No export target is selected.".to_string(),
        SubmitRefusal::SaveInProgress => {
            "Wait for metadata Save to finish before encoding.".to_string()
        }
        SubmitRefusal::Busy => "An export is already preparing.".to_string(),
        SubmitRefusal::MissingTitle { label, .. } => {
            format!("{label} has no title. Select it and type a title before processing.")
        }
        SubmitRefusal::SourceRemoved => "A source file was removed before encoding.".to_string(),
        SubmitRefusal::Closing => "ABB is shutting down.".to_string(),
        SubmitRefusal::RestartStale => "This restart offer is no longer current.".to_string(),
    }
}

pub fn submission_text(status: &SubmissionStatus) -> String {
    match status {
        SubmissionStatus::Preparing { preview: true } => "Preparing preview...".to_string(),
        SubmissionStatus::Preparing { preview: false } => "Preparing export...".to_string(),
        SubmissionStatus::Refused { reason } => refusal_text(reason),
        SubmissionStatus::ReviewRequired => {
            "Existing output files need a decision before encoding.".to_string()
        }
        SubmissionStatus::Blocked { message } => message.clone(),
        SubmissionStatus::Failed { error } => error.message.clone(),
        SubmissionStatus::Submitted {
            title, left_out, ..
        } if *left_out > 0 => format!("Started {title} ({left_out} left out)."),
        SubmissionStatus::Submitted { title, .. } => format!("Started {title}."),
        SubmissionStatus::Previewing => "Rendering preview...".to_string(),
        SubmissionStatus::PreviewFinished { .. } => "Preview finished.".to_string(),
        SubmissionStatus::Cancelled => "Export cancelled.".to_string(),
        SubmissionStatus::FinishedBeforeRestart { .. } => {
            "This title finished before restarting.".to_string()
        }
    }
}

fn unit_label(unit: SettingsUnit) -> String {
    match unit {
        SettingsUnit::KeepAwake => "keep computer awake while working".to_string(),
        SettingsUnit::PressQuitTwice => format!("press {QUIT_SHORTCUT} twice to quit"),
        SettingsUnit::JobLimit => "number of jobs".to_string(),
        SettingsUnit::AcquisitionLane => "default import source".to_string(),
        SettingsUnit::AacDecoder => "AAC decoder".to_string(),
        SettingsUnit::IndexerConnection => "Indexer URL and categories".to_string(),
        SettingsUnit::EncoderDefaults => "audio defaults".to_string(),
        SettingsUnit::OutputDefaults => "output folder and naming".to_string(),
        SettingsUnit::StartupBehavior => "startup settings".to_string(),
        SettingsUnit::PinnedDefaults => "pinned defaults".to_string(),
    }
}

pub fn recovery_text(recovery: &SettingsRecovery) -> String {
    let mut parts = Vec::new();
    if !recovery.reset.is_empty() {
        let units: Vec<String> = recovery.reset.iter().copied().map(unit_label).collect();
        parts.push(format!(
            "ABB no longer accepts these saved settings, so they are back to their defaults: {}.",
            units.join(", ")
        ));
    }
    if let Some(file) = &recovery.set_aside_as {
        parts.push(format!(
            "ABB couldn't read your settings file, so every setting is back to its default. \
             The file was kept as {file} in ABB's settings folder."
        ));
    }
    if recovery.reset.contains(&SettingsUnit::IndexerConnection) || recovery.set_aside_as.is_some()
    {
        parts.push("A saved Indexer API key stays stored; enter the same URL to use it.".into());
    }
    parts.join(" ")
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
