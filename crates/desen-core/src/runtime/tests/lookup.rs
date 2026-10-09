//! Unmount visibility (05 §6.3.6) through a retained derived value (07 §5).

use super::*;

#[test]
fn derived_lookup_leaves_before_destroy() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: toggle $open\n  \
             state.local: { $open = true, $log: list<text> = [] }\n  \
             state.derived: { $found = @a }\n\n  thing a\n    \
             existence.mounted: $open\n    \
             lifecycle.destroy: add ($found == none ? \"none\" : \"stale\") to $log\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let root = h.find("screens/s.dsn#s");
    let a = h.find("screens/s.dsn#s/a");
    assert_eq!(h.state(root, "found"), Value::Thing(a));
    h.click(root);
    assert_eq!(h.state(root, "log"), texts(&["none"]));
    assert_eq!(h.state(root, "found"), Value::None);
    assert!(!h.rt.is_mounted(a));
    h.click(root);
    let remounted = h.find("screens/s.dsn#s/a");
    assert_ne!(a, remounted);
    assert_eq!(h.state(root, "found"), Value::Thing(remounted));
    assert_eq!(h.state(root, "log"), texts(&["none"]));
    assert!(h.diagnostics().is_empty());
}
