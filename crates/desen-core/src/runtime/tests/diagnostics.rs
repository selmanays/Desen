//! Runtime diagnostic aggregation (10 §5.3).

use super::*;

#[test]
fn repeated_runtime_diagnostics_keep_distinct_details_once() {
    let package = package("s", &[("screens/s.dsn", "thing s\n")]);
    let mut h = Harness::launch(&package);
    let root = h.find("screens/s.dsn#s");
    h.rt.begin_task(&mut *h.host, TaskKind::Layout, h.time);
    let origin = h.rt.w.thing_origin(root);
    for code in ["R7104", "R7005", "R7019"] {
        h.rt.w.report(code, "First detail.".into(), origin.clone());
        h.rt.w.report(code, "Second detail.".into(), origin.clone());
        h.rt.w.report(code, "First detail.".into(), origin.clone());
    }
    let diagnostics = h.rt.take_diagnostics();
    assert_eq!(diagnostics.len(), 3);
    for (diagnostic, code) in diagnostics.iter().zip(["R7104", "R7005", "R7019"]) {
        assert_eq!(diagnostic.code, code);
        assert_eq!(diagnostic.message, "First detail.\nSecond detail.");
        assert_eq!(diagnostic.identity.as_deref(), Some("screens/s.dsn#s"));
        assert_eq!(diagnostic.task, Some(2));
    }
}

#[test]
fn repeated_multiline_details_do_not_duplicate_or_cross_tasks() {
    let package = package("s", &[("screens/s.dsn", "thing s\n")]);
    let mut h = Harness::launch(&package);
    h.rt.begin_task(&mut *h.host, TaskKind::Layout, h.time);
    let detail = "First detail.\nSecond detail.";
    h.rt.w.report("R7019", detail.into(), None);
    h.rt.w.report("R7019", detail.into(), None);
    h.rt.end_task(&mut *h.host);
    h.rt.begin_task(&mut *h.host, TaskKind::Layout, h.time + 1.0);
    h.rt.w.report("R7019", "Third detail.".into(), None);
    h.rt.w.report("R7019", "Fourth detail.".into(), None);
    let diagnostics = h.rt.take_diagnostics();
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0].message, detail);
    assert_eq!(diagnostics[0].task, Some(2));
    assert_eq!(diagnostics[1].message, "Third detail.\nFourth detail.");
    assert_eq!(diagnostics[1].task, Some(3));
}
