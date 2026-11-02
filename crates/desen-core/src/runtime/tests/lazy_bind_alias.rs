//! A real unused bind-alias cache owns no Graph node until its first consumer.
use super::*;

fn fixture(count: usize, second_bind: bool) -> crate::syntax::document::Package {
    let items = (0..count).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
    let source = format!(
        r#"thing s
  state.local: {{ $values: list<number> = [0, 0], $selected = 1, $created = 0, $watches = 0 }}
  interaction.pointer.press: set $selected = 0
  interaction.pointer.release: set $selected = 1

  thing row
    structure.instance: pair
    structure.each: [{items}] as $item key $item
    first: $values[0]
    second: $values[$selected]
    state.local: {{ $id: text = uid() }}
    lifecycle.create: increment $created
    logic.when($selected, changes): increment $watches
"#
    );
    let bind = if second_bind { "bind " } else { "" };
    let template = format!(
        "thing pair\n  structure.template: true\n  structure.parameters: {{ $first: bind number = 0, $second: {bind}number = 0 }}\n  interaction.pointer.click: increment $first\n"
    );
    package("s", &[("screens/s.dsn", source.as_str()), ("templates/pair.dsn", template.as_str())])
}

#[test]
fn unused_bind_alias_guards_materialize_on_first_real_write_without_changing_mount_effects() {
    const N: usize = 32;
    let mut one = Harness::launch(&fixture(N, false));
    let mut two = Harness::launch(&fixture(N, true));
    assert!(one.diagnostics().is_empty());
    assert!(two.diagnostics().is_empty());
    assert_eq!(
        two.rt.g.len(),
        one.rt.g.len(),
        "an unread alias guard is a cache address, not one allocated Graph node per instance"
    );
    let a = one.find("screens/s.dsn#s");
    let b = two.find("screens/s.dsn#s");
    assert_eq!(one.state(a, "created"), Value::Number(N as f64));
    assert_eq!(two.state(b, "created"), Value::Number(N as f64));
    for i in 0..N {
        let path = format!("screens/s.dsn#s/row[{i}]");
        let x = one.find(&path);
        let y = two.find(&path);
        assert_eq!(
            one.state(x, "id"),
            two.state(y, "id"),
            "lazy cache allocation cannot consume UID or mount order"
        );
    }
    let x = one.find("screens/s.dsn#s/row[0]");
    let y = two.find("screens/s.dsn#s/row[0]");
    one.click(x);
    two.click(y);
    assert!(one.diagnostics().is_empty());
    assert!(two.diagnostics().is_empty());
    assert_eq!(one.state(a, "values"), two.state(b, "values"));
    assert_eq!(
        two.rt.g.len(),
        one.rt.g.len() + 1,
        "only the actual first alias consumer materializes one guard"
    );
    let warm = two.rt.g.len();
    two.click(y);
    assert_eq!(two.rt.g.len(), warm, "the same guard is reused");
    two.fire(b, "interaction.pointer.press", Payload::none());
    assert_eq!(
        two.state(b, "watches"),
        Value::Number(N as f64),
        "watchers keep their actual baseline and lifetime"
    );
    let before = two.state(b, "values");
    two.click(y);
    assert_eq!(two.state(b, "values"), before, "newly overlapping bind targets are still rejected");
    assert!(
        two.diagnostics().iter().any(|d| d.starts_with("R7002 ")),
        "the unchanged alias diagnostic must reach the actual write"
    );
    two.fire(b, "interaction.pointer.release", Payload::none());
    assert!(two.diagnostics().is_empty());
    two.click(y);
    assert!(two.diagnostics().is_empty(), "separating targets makes the existing guard writable again");
}
