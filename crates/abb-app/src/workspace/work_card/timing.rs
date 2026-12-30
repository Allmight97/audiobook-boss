use abb_engine::work_runtime::ProgressSnapshot;

fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, (seconds % 3600) / 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub(super) fn took(started_at_ms: Option<i64>, finished_at_ms: i64) -> Option<String> {
    let elapsed = u64::try_from(finished_at_ms - started_at_ms?).unwrap_or(0);
    Some(format!("took {}", clock((elapsed + 500) / 1000)))
}

pub(super) fn percent_and_time_left(progress: &ProgressSnapshot) -> String {
    let percent = format!("{:.0}%", progress.percentage);
    match progress.eta_seconds.filter(|eta| eta.is_finite()) {
        Some(eta) => format!("{percent} · {} left", clock(eta.max(0.0).round() as u64)),
        None => percent,
    }
}
