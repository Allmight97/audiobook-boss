const MAX_MONITOR_RATIO: f64 = 0.94;
const TARGET_ASPECT_RATIO: f64 = 16.0 / 10.0;
const PREFERRED_WIDTH: f64 = 1600.0;
pub const MIN_WIDTH: f64 = 1440.0;
pub const MIN_HEIGHT: f64 = 900.0;

pub fn monitor_fit_window_size(
    work_area_width: u32,
    work_area_height: u32,
    scale_factor: f64,
) -> Option<(f64, f64)> {
    if work_area_width == 0 || work_area_height == 0 {
        return None;
    }
    if !scale_factor.is_finite() || scale_factor <= 0.0 {
        return None;
    }

    let max_width = (f64::from(work_area_width) / scale_factor * MAX_MONITOR_RATIO).floor();
    let max_height = (f64::from(work_area_height) / scale_factor * MAX_MONITOR_RATIO).floor();
    if max_width == 0.0 || max_height == 0.0 {
        return None;
    }

    let mut width = max_width.min(PREFERRED_WIDTH);
    let mut height = (width / TARGET_ASPECT_RATIO).round();
    if height > max_height {
        height = max_height;
        width = (height * TARGET_ASPECT_RATIO).round();
    }
    width = width.min(max_width);
    height = height.min(max_height);
    if width < MIN_WIDTH || height < MIN_HEIGHT {
        width = max_width;
        height = max_height;
    }
    Some((width.max(1.0), height.max(1.0)))
}
