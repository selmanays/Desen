//! Existing Harness/observer APIs. No new timer snapshot fields are named.
use super::*;

fn timer_fixture(delay: u32, body: &str, prefix: &str) -> Harness {
    let source = format!(
        "thing app\n  state.local: {{ $count = 0, $created: text = uid() }}\n  lifecycle.mount: [{prefix}after {delay}ms do {body}]\n"
    );
    let mut h = Harness::launch(&package("app", &[("screens/app.dsn", &source)]));
    assert!(h.diagnostics().is_empty(), "the real existing timer fixture must launch");
    h
}
fn timers(h: &Harness) -> Vec<(u64, u64)> {
    h.rt.action_timers(1000.0).into_iter().map(|t| (t.id, t.due.to_bits())).collect()
}
#[test]
fn oracle_observes_actual_pending_action_timer_delay() {
    let a = timer_fixture(20, "increment $count", "");
    let b = timer_fixture(40, "increment $count", "");
    assert_eq!(a.rt.g.len(), b.rt.g.len());
    let before = timers(&a);
    assert_eq!(before.len(), 1);
    let snapshot = a.rt.oracle_observation();
    assert_ne!(
        snapshot,
        b.rt.oracle_observation(),
        "equal current cells/seq are not equal future timer deadlines"
    );
    assert_eq!(
        snapshot,
        a.rt.oracle_observation(),
        "observing does not pull, drain or retain live capabilities"
    );
    assert_eq!(before, timers(&a));
}
#[test]
fn oracle_observes_actual_pending_action_timer_body() {
    let a = timer_fixture(20, "increment $count", "");
    let b = timer_fixture(20, "set $count = 2", "");
    assert_eq!(timers(&a), timers(&b));
    assert_ne!(
        a.rt.oracle_observation(),
        b.rt.oracle_observation(),
        "same deadline/current state but different real deferred actions"
    );
}
#[test]
fn oracle_observes_actual_captured_timer_local_values() {
    let a = timer_fixture(20, "set $count = $captured", "let $captured = 7, ");
    let b = timer_fixture(20, "set $count = $captured", "let $captured = 9, ");
    assert_eq!(timers(&a), timers(&b));
    assert_ne!(
        a.rt.oracle_observation(),
        b.rt.oracle_observation(),
        "same deferred expression needs its real captured lexical environment"
    );
}
