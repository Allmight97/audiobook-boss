use super::{InfoTip, TipEvent};

#[test]
fn a_click_on_a_pinned_tip_closes_it_even_after_mouse_down_dismissed_it() {
    use InfoTip::{Closed, Pinned};
    for state in [Pinned, Closed] {
        assert_eq!(state.apply(TipEvent::Click { shown: Pinned }), Closed);
    }
}
