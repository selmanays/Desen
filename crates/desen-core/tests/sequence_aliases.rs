//! Transparent aliases preserve collection and interpolation semantics.

#[test]
fn collection_and_interpolation_aliases_keep_the_types_of_their_definitions() {
    let manifest = (
        "package.dsn".into(),
        b"desen 1\n\npackage test/sequence-aliases\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
    );
    let files = [
        manifest.clone(),
        (
            "types.dsn".into(),
            br#"type Amount = number

type Labels = OptionalLabels

type OptionalLabels = list<text>?

type Lookup = map<text>?
"#
            .to_vec(),
        ),
        (
            "pages/home.dsn".into(),
            br#"page home

thing home
  state.local: { $labels: Labels = ["a"], $lookup: Lookup = { a: "A" }, $amount: Amount = 2 }

  thing row
    content.text.value: $item
    structure.each: $labels

  thing map-row
    content.text.value: $item
    structure.each: $lookup

    thing key
      content.text.value: $index

  thing first
    content.text.value: $labels[0]

  thing found
    content.text.value: $lookup["a"]

  thing amount
    content.text.value: "{$amount}"
"#
            .to_vec(),
        ),
    ];
    let (_, diagnostics) = desen_core::check::check_files(&files);
    assert!(diagnostics.iter().all(|d| !d.is_error()), "transparent aliases: {diagnostics:?}");

    let invalid = [
        manifest,
        (
            "types.dsn".into(),
            br#"type Position = number?

type Key = text?

type Flag = boolean
"#
            .to_vec(),
        ),
        (
            "pages/home.dsn".into(),
            br#"page home

thing home
  state.local: { $items: list<number> = [1], $position: Position = 0, $map: map<text> = {}, $key: Key = "a", $flag: Flag = true }

  thing indexed
    geometry.position.x: $items[$position]
    content.text.value: $map[$key]

  thing invalid-text
    content.text.value: "{$flag}"
"#
            .to_vec(),
        ),
    ];
    let (_, diagnostics) = desen_core::check::check_files(&invalid);
    assert_eq!(diagnostics.iter().filter(|d| d.code == "D2301").count(), 2, "{diagnostics:?}");
    assert_eq!(diagnostics.iter().filter(|d| d.code == "D2504").count(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics.iter().filter(|d| d.is_error()).count(), 3, "{diagnostics:?}");
}
