use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Window};

pub const WATCHED: Duration = Duration::from_millis(250);
pub const UNWATCHED: Duration = Duration::from_secs(2);

pub fn keep_controls_current(window: &mut Window, cx: &mut App) {
    let running = Rc::new(Cell::new(false));
    if !window.is_visible() {
        redraw_until_shown(&running, window, cx);
    }
    window
        .observe_window_visibility(move |visibility, window, cx| {
            if !visibility.is_visible() {
                redraw_until_shown(&running, window, cx);
            }
        })
        .detach();
}

fn redraw_until_shown(running: &Rc<Cell<bool>>, window: &Window, cx: &mut App) {
    if running.replace(true) {
        return;
    }
    let running = Rc::clone(running);
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let mut wait = WATCHED;
        loop {
            cx.background_executor().timer(wait).await;
            let next = handle.update(cx, |_, window, cx| {
                (!window.is_visible()).then(|| {
                    window.draw(cx).clear(cx);
                    if window.is_a11y_active() {
                        WATCHED
                    } else {
                        UNWATCHED
                    }
                })
            });
            match next {
                Ok(Some(next)) => wait = next,
                Ok(None) | Err(_) => break,
            }
        }
        running.set(false);
    })
    .detach();
}
