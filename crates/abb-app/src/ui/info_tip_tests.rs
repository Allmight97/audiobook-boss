use super::{InfoTip, TipEvent};

#[test]
fn hover_peeks_and_click_pins() {
    use InfoTip::{Closed, Hovered, Pinned};
    assert_eq!(Closed.apply(TipEvent::Hover(true)), Hovered);
    assert_eq!(Hovered.apply(TipEvent::Hover(false)), Closed);
    assert_eq!(Pinned.apply(TipEvent::Hover(false)), Pinned);
    assert_eq!(Pinned.apply(TipEvent::Hover(true)), Pinned);
    assert_eq!(Hovered.apply(TipEvent::Click { shown: Hovered }), Pinned);
    assert_eq!(Closed.apply(TipEvent::Click { shown: Pinned }), Closed);
    assert_eq!(Pinned.apply(TipEvent::Dismiss), Closed);
}
