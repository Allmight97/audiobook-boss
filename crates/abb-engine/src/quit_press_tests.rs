use std::time::{Duration, Instant};

use super::{QuitPress, QuitPresses, QUIT_PRESS_WINDOW};

#[test]
fn the_second_press_inside_the_window_quits_and_a_kept_open_app_asks_again() {
    let presses = QuitPresses::default();
    let first = Instant::now();
    let second = first + QUIT_PRESS_WINDOW;
    assert_eq!(presses.press(first, true), QuitPress::PressAgain);
    assert_eq!(presses.press(second, true), QuitPress::Proceed);
    assert_eq!(presses.press(second, true), QuitPress::PressAgain);
}

#[test]
fn a_press_after_the_window_starts_over() {
    let presses = QuitPresses::default();
    let first = Instant::now();
    assert_eq!(presses.press(first, true), QuitPress::PressAgain);
    let late = first + QUIT_PRESS_WINDOW + Duration::from_millis(1);
    assert_eq!(presses.press(late, true), QuitPress::PressAgain);
    assert_eq!(presses.press(late, true), QuitPress::Proceed);
}
