use super::*;
use crate::session::runtime::in_flight::InFlight;

#[test]
fn a_dropped_claim_reopens_its_gate() {
    let rig = rig();
    let session = &rig.session;
    assert!(session.lock().sweeping.take());
    assert!(session.lock().deferred_writer.take());
    session.lock().hold_keeping_location();
    assert!(session.lock().keeping_location());

    drop(session.sweep_claim());
    drop(session.writer_claim());
    drop(session.kept_location());

    assert!(!session.lock().sweeping.held());
    assert!(!session.lock().deferred_writer.held());
    assert!(!session.lock().keeping_location());
}

#[test]
fn a_claim_ended_in_its_transition_is_not_ended_twice() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static ENDS: AtomicUsize = AtomicUsize::new(0);
    fn count_end(_: &mut SessionState) {
        ENDS.fetch_add(1, Ordering::SeqCst);
    }
    let claimed = rig();
    let elsewhere = rig();
    let claim = InFlight::new(&claimed.session, count_end);

    claim.end_in(&mut elsewhere.session.lock());

    assert_eq!(ENDS.load(Ordering::SeqCst), 1);
}
