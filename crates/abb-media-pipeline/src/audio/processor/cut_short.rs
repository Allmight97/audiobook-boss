use std::path::Path;

use crate::errors::sanitize_path_for_display;

const TOLERATED_SHORTFALL_SECONDS: f64 = 1.0;

pub(super) struct SourceRead {
    pub(super) seconds: f64,
    pub(super) length_estimated: bool,
}

impl SourceRead {
    pub(super) fn cut_short_warning(
        &self,
        source: &Path,
        stated_seconds: f64,
        more_follow: bool,
    ) -> Option<String> {
        if self.length_estimated || stated_seconds - self.seconds <= TOLERATED_SHORTFALL_SECONDS {
            return None;
        }
        let chapters = if more_follow {
            " Chapters after it start too late."
        } else {
            ""
        };
        Some(format!(
            "{} ended at {}, but its length is given as {}. The file may be incomplete.{chapters}",
            sanitize_path_for_display(source),
            clock(self.seconds),
            clock(stated_seconds),
        ))
    }
}

fn clock(seconds: f64) -> String {
    let whole = seconds.round() as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours == 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
#[path = "cut_short_tests.rs"]
mod tests;
