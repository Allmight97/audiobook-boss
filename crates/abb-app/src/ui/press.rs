use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    px, AccessibleAction, AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, IntoElement, LayoutId, Modifiers, MouseButton,
    MouseDownEvent, MouseUpEvent, ParentElement, Pixels, PlatformInput, StatefulInteractiveElement,
    Window,
};
use gpui_base::{ElementExt as _, ScrollbarHandle};

type Region = Rc<dyn ScrollbarHandle>;

thread_local! {
    static REGIONS: RefCell<Vec<Region>> = const { RefCell::new(Vec::new()) };
    static DRAWN: RefCell<Option<Vec<Spot>>> = const { RefCell::new(None) };
}

#[derive(Clone)]
struct Spot {
    hitbox: Hitbox,
    regions: Vec<Region>,
}

pub fn pressable<E: StatefulInteractiveElement + ParentElement>(element: E) -> E {
    let spot = Rc::new(RefCell::new(None));
    let drawn = Rc::clone(&spot);
    element
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            let spot: Option<Spot> = spot.borrow().clone();
            if let Some(spot) = spot {
                press(spot, window, cx);
            }
        })
        .on_prepaint(move |bounds, window, _| {
            if !window.is_a11y_active() {
                return;
            }
            let spot = Spot {
                hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
                regions: REGIONS.with_borrow(Clone::clone),
            };
            DRAWN.with_borrow_mut(|drawn| drawn.as_mut().map(|drawn| drawn.push(spot.clone())));
            *drawn.borrow_mut() = Some(spot);
        })
}

fn press(spot: Spot, window: &mut Window, cx: &mut App) {
    if spot.is_reachable(window) {
        click(&spot, window, cx);
        return;
    }
    window.defer(cx, move |window, cx| {
        match spot.brought_into_view(window, cx) {
            Some(spot) => click(&spot, window, cx),
            None => log::warn!("A control was not pressed because something covers it."),
        }
    });
}

fn click(spot: &Spot, window: &mut Window, cx: &mut App) {
    let position = spot.hitbox.center();
    let (button, modifiers, click_count) = (MouseButton::Left, Modifiers::default(), 1);
    window.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count,
            first_mouse: false,
        }),
        cx,
    );
    window.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers,
            click_count,
        }),
        cx,
    );
}

fn spots_in_a_new_frame(window: &mut Window, cx: &mut App) -> Vec<Spot> {
    DRAWN.set(Some(Vec::new()));
    window.draw(cx).clear(cx);
    DRAWN.take().unwrap_or_default()
}

impl Spot {
    fn is_reachable(&self, window: &Window) -> bool {
        self.hitbox.is_hovered_at(self.hitbox.center(), window)
    }

    fn brought_into_view(&self, window: &mut Window, cx: &mut App) -> Option<Self> {
        let mut target = self.hitbox.bounds;
        for region in self.regions.iter().rev() {
            target.origin.y += scroll_to(region.as_ref(), target);
        }
        let distance = |spot: &Self| (spot.hitbox.origin.y - target.origin.y).abs();
        spots_in_a_new_frame(window, cx)
            .into_iter()
            .filter(|spot| {
                spot.hitbox.size == target.size
                    && spot.hitbox.origin.x == target.origin.x
                    && distance(spot) < target.size.height / 2.0
            })
            .min_by(|a, b| distance(a).cmp(&distance(b)))
            .filter(|spot| spot.is_reachable(window))
    }
}

fn scroll_to(region: &dyn ScrollbarHandle, target: Bounds<Pixels>) -> Pixels {
    let viewport = region.viewport_bounds();
    let above = viewport.top() - target.top();
    let below = target.bottom() - viewport.bottom();
    let shift = if above > px(0.0) || target.size.height > viewport.size.height {
        above
    } else if below > px(0.0) {
        -below
    } else {
        return px(0.0);
    };
    let before = region.offset();
    let furthest = (viewport.size.height - region.content_size().height).min(px(0.0));
    let mut after = before;
    after.y = (before.y + shift).clamp(furthest, px(0.0));
    region.set_offset(after);
    after.y - before.y
}

pub struct ScrollScope {
    region: Region,
    content: AnyElement,
}

impl ScrollScope {
    pub fn new(region: impl ScrollbarHandle, content: impl IntoElement) -> Self {
        Self {
            region: Rc::new(region),
            content: content.into_any_element(),
        }
    }
}

impl Element for ScrollScope {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.content.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        REGIONS.with_borrow_mut(|regions| regions.push(Rc::clone(&self.region)));
        self.content.prepaint(window, cx);
        REGIONS.with_borrow_mut(Vec::pop);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.content.paint(window, cx);
    }
}

#[cfg(test)]
pub fn press_at(bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let spot = spots_in_a_new_frame(window, cx)
        .into_iter()
        .find(|spot| spot.hitbox.bounds == bounds)
        .expect("a pressable control with these bounds");
    press(spot, window, cx);
}

#[cfg(test)]
pub fn pressable_count(window: &mut Window, cx: &mut App) -> usize {
    spots_in_a_new_frame(window, cx).len()
}
