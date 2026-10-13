//! The id index changes only with the things that may carry an id.

use super::*;

#[test]
fn the_id_index_follows_only_things_that_may_carry_an_id() {
    let document = package(
        "s",
        &[(
            "screens/s.dsn",
            r#"thing s
  state.local: { $rows: list<number> = [1, 2, 3], $marks: list<text> = ["a", "b"], $extra = false }
  state.derived: { $hit = @{"b"}.content.text.value, $first = @{"c"}.content.text.value }
  interaction.pointer.click: set $rows = count($rows) > 3 ? [1, 2, 3] : [1, 2, 3, 4, 5]
  interaction.pointer.double-click: set $marks = count($marks) > 2 ? ["a", "b"] : ["c", "b", "a"]
  interaction.pointer.press: set $extra = not $extra

  thing row
    structure.each: $rows as $row
    content.text.value: "row {$row}"

  thing mark
    structure.each: $marks as $mark
    identity.id: $mark
    content.text.value: "mark {$mark}"

  thing late
    existence.mounted: $extra
    identity.id: "c"
    content.text.value: "late"
"#,
        )],
    );
    let mut h = Harness::launch(&document);
    let root = h.find("screens/s.dsn#s");
    let index = h.rt.w.id_index;
    let check = |h: &mut Harness, first: &str| {
        assert_eq!(h.state(root, "hit"), Value::text("mark b"));
        assert_eq!(h.state(root, "first"), if first.is_empty() { Value::None } else { Value::text(first) });
    };
    check(&mut h, "");
    super::super::props::take_computations();
    for _ in 0..6 {
        h.click(root);
        check(&mut h, "");
    }
    let unrelated = super::super::props::take_computations().get(&index).copied().unwrap_or(0);
    // Things that may carry an id: a reorder, new copies, a conditional mount.
    h.fire(root, "interaction.pointer.double-click", Payload::none());
    check(&mut h, "mark c");
    h.fire(root, "interaction.pointer.press", Payload::none());
    check(&mut h, "mark c");
    h.fire(root, "interaction.pointer.double-click", Payload::none());
    check(&mut h, "late");
    h.fire(root, "interaction.pointer.press", Payload::none());
    check(&mut h, "");
    assert_eq!(unrelated, 0, "rows without ids rebuilt the id index");
}
