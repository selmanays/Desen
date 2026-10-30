//! Shared authored fixtures for native architecture and actual Wasm diagnostics.

pub(super) const MANIFEST: &str =
    "desen 1\n\npackage acme/app\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

/// The screen's runtime identity and its control that writes one value.
pub(super) const HOME: &str = "screens/home.dsn#home";

/// A keyed list of `n` cards; each card is a template instance with one
/// text. The control edits the title of the middle card.
pub(super) fn list(n: usize) -> Vec<(String, String)> {
    let home = format!(
        "thing home\n  state.local: {{\n    $gen: number = 0,\n    \
         $items: list<Item> = map(range({n}), $i -> {{ id: \"i{{$i}}\", title: \"Item {{$i}}\" }}),\n  }}\n\n  \
         thing bump\n    geometry.size: 20\n    appearance.fill.color: #3366FF\n    \
         interaction.pointer.click: [\n      set $items[{mid}].title = \"Edited {{$gen}}\",\n      set $gen = $gen + 1,\n    ]\n\n  \
         thing rows\n    geometry.size.height: fill\n    scroll.scrollable: true\n\n    \
         thing card\n      title: $item.title\n      structure.instance: card\n      \
         structure.each: $items as $item\n",
        mid = n / 2
    );
    vec![
        ("types.dsn".into(), "type Item key id\n  id: text\n  title: text\n".into()),
        (
            "templates/card.dsn".into(),
            "thing card\n  structure.template: true\n  structure.parameters: { $title: text = \"\" }\n  \
             layout.distribution.padding: 4\n\n  thing label\n    content.text.value: $title\n"
                .into(),
        ),
        ("screens/home.dsn".into(), home),
    ]
}

/// The same list with cards of seven things: fills, borders, two texts and
/// a nested group, so the cost per mounted thing shows apart from the cost
/// per list entry.
pub(super) fn rich_list(n: usize) -> Vec<(String, String)> {
    let mut files = list(n);
    files[1].1 = "thing card\n  structure.template: true\n  structure.parameters: { $title: text = \"\" }\n  \
                  layout.flow: horizontal\n  layout.distribution.gap: 4\n  layout.distribution.padding: 4\n  \
                  appearance.border.width: 1\n  appearance.border.color: #DDDDDD\n\n  \
                  thing swatch\n    geometry.size: 12\n    appearance.fill.color: #FF9900\n\n  \
                  thing texts\n    layout.distribution.gap: 2\n\n    \
                  thing label\n      content.text.value: $title\n\n    \
                  thing detail\n      content.text.value: \"{count($title)} letters\"\n      content.text.size: 10\n\n  \
                  thing badge\n    layout.distribution.padding: 2\n    appearance.fill.color: #EEEEEE\n\n    \
                  thing mark\n      content.text.value: \"#\"\n"
        .into();
    files
}

/// `n` numbers, few things: derived values over the whole list. The control
/// changes one number, so the change is the derived work alone.
pub(super) fn derived(n: usize) -> Vec<(String, String)> {
    let home = format!(
        "thing home\n  state.local: {{ $gen: number = 0, $values: list<number> = range({n}) }}\n  state.derived: {{\n    \
         $even = filter($values, $v -> mod($v, 2) == 0),\n    $labels = map($even, $v -> \"v{{$v}}\"),\n    \
         $summary = \"{{count($labels)}} even of {{count($values)}}\",\n  }}\n\n  \
         thing bump\n    geometry.size: 20\n    appearance.fill.color: #3366FF\n    \
         interaction.pointer.click: [\n      set $values[0] = ($values[0] ?? 0) + 1,\n      set $gen = $gen + 1,\n    ]\n\n  \
         thing summary\n    content.text.value: $summary\n"
    );
    vec![("screens/home.dsn".into(), home)]
}
