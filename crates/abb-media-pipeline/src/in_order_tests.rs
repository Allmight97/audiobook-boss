use super::*;
use std::time::Duration;

#[test]
fn slow_items_still_arrive_in_order_and_nothing_follows_a_stop() {
    let items: Vec<u64> = (0..40).collect();
    let work = |item: &u64| {
        std::thread::sleep(Duration::from_millis((40 - item) % 7));
        *item
    };
    let mut all = Vec::new();
    for_each_in_order(&items, work, |item| {
        all.push(item);
        ControlFlow::Continue(())
    });
    assert_eq!(all, items);

    let mut delivered = Vec::new();
    for_each_in_order(&items, work, |item| {
        delivered.push(item);
        if item == 4 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    assert_eq!(delivered, [0, 1, 2, 3, 4]);
}
