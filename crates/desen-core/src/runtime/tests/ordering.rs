//! Keyed watcher rounds keep their observable sequence with one sibling scan.

use super::*;
use crate::runtime::world::take_order_scans;

pub(crate) fn document(n: usize) -> Package {
    package(
        "s",
        &[(
            "screens/s.dsn",
            &format!(
                "thing s\n  state.local: {{ $items: list<number> = range({n}), $epoch = 0, $seq = 0, $show = true }}\n  \
                 interaction.pointer.click: [set $seq = 0, increment $epoch]\n  \
                 interaction.pointer.double-click: [set $items = reverse($items), set $seq = 0, increment $epoch]\n  \
                 interaction.pointer.context: [set $items = slice($items, 0, {half}), set $seq = 0, increment $epoch]\n  \
                 interaction.pointer.press: [set $items = range({n}), set $seq = 0, increment $epoch]\n  \
                 interaction.pointer.wheel: [set $show = false, set $seq = 0, increment $epoch]\n  \
                 interaction.pointer.move: [set $show = true, set $seq = 0, increment $epoch]\n\n  \
                 thing row\n    structure.each: $items as $item key $item\n    existence.mounted: $show\n    \
                 state.local: {{ $rank = -1 }}\n    \
                 logic.when($epoch, changes): [set $rank = $seq, increment $seq]\n\n    \
                 thing child\n      state.local: {{ $rank = -1 }}\n      \
                 logic.when($epoch, changes): [set $rank = $seq, increment $seq]\n",
                half = n / 2,
            ),
        )],
    )
}

fn ranks(h: &mut Harness, keys: &[usize]) -> Vec<ThingRef> {
    let root = h.rt.root().unwrap();
    let rows: Vec<_> = keys.iter().map(|key| h.find(&format!("screens/s.dsn#s/row[{key}]"))).collect();
    assert_eq!(h.rt.children(root), rows, "keyed sibling order");
    for (rank, &row) in rows.iter().enumerate() {
        assert_eq!(h.state(row, "rank"), Value::Number((2 * rank) as f64), "parent watcher action sequence");
        let child = h.find(&format!("{}/child", h.rt.identity(row).unwrap()));
        assert_eq!(
            h.state(child, "rank"),
            Value::Number((2 * rank + 1) as f64),
            "child watcher action sequence"
        );
    }
    assert_eq!(h.state(root, "seq"), Value::Number((2 * keys.len()) as f64));
    assert!(h.diagnostics().is_empty());
    rows
}

fn fire(h: &mut Harness, event: &str) -> usize {
    let root = h.rt.root().unwrap();
    take_order_scans();
    h.fire(root, event, Payload::none());
    take_order_scans()
}

#[test]
fn watcher_order_scans_once() {
    let n = 48;
    let mut rounds = Vec::new();
    let mut h = Harness::launch(&document(n));
    let original: Vec<_> = (0..n).map(|key| h.find(&format!("screens/s.dsn#s/row[{key}]"))).collect();
    let work = fire(&mut h, "interaction.pointer.click");
    assert_eq!(ranks(&mut h, &(0..n).collect::<Vec<_>>()), original);
    rounds.push((work, 3 * n + 1, "initial"));

    let work = fire(&mut h, "interaction.pointer.double-click");
    assert_eq!(
        ranks(&mut h, &(0..n).rev().collect::<Vec<_>>()),
        original.iter().rev().copied().collect::<Vec<_>>()
    );
    rounds.push((work, 3 * n + 1, "reorder"));

    let work = fire(&mut h, "interaction.pointer.context");
    let kept: Vec<_> = original.iter().skip(n / 2).rev().copied().collect();
    assert_eq!(ranks(&mut h, &(n / 2..n).rev().collect::<Vec<_>>()), kept);
    rounds.push((work, 3 * (n / 2) + 1, "shrinking"));
    for &removed in original.iter().take(n / 2) {
        assert!(!h.rt.is_mounted(removed));
    }

    fire(&mut h, "interaction.pointer.press");
    let root = h.rt.root().unwrap();
    for (key, &previous) in original.iter().enumerate().take(n / 2) {
        let remounted = h.find(&format!("screens/s.dsn#s/row[{key}]"));
        assert_ne!(remounted, previous);
        assert_eq!(h.state(remounted, "rank"), Value::Number(-1.0), "fresh changes watcher baseline");
    }
    assert_eq!(h.state(root, "seq"), Value::Number(n as f64));
    let work = fire(&mut h, "interaction.pointer.click");
    let remounted = ranks(&mut h, &(0..n).collect::<Vec<_>>());
    rounds.push((work, 3 * n + 1, "remount"));
    assert_eq!(&remounted[n / 2..], &original[n / 2..]);

    rounds.push((fire(&mut h, "interaction.pointer.wheel"), 0, "hide"));
    assert!(h.rt.children(root).is_empty());
    assert!(remounted.iter().all(|&row| !h.rt.is_mounted(row)));
    rounds.push((fire(&mut h, "interaction.pointer.move"), 0, "reveal"));
    for row in h.rt.children(root) {
        assert_eq!(h.state(row, "rank"), Value::Number(-1.0));
    }
    let work = fire(&mut h, "interaction.pointer.click");
    let current = ranks(&mut h, &(0..n).collect::<Vec<_>>());
    assert!(current.iter().zip(remounted).all(|(&new, old)| new != old));
    rounds.push((work, 3 * n + 1, "another round"));
    for (work, bound, label) in rounds {
        assert!(work <= bound, "{work} sibling entries scanned for {} watchers in {label}", 2 * n);
    }
}
