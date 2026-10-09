//! Geometry readouts read from a running package's expressions
//! (schema/01 G13, schema/00 §10).

use super::package::{MANIFEST, loaded, shown};
use super::*;

/// A 400 × 300 window: `framed` is 200 × 100 at (10, 10) with uneven
/// paddings and a border; `list` is a scroller below it. `widths` and
/// `heights` have one copy per value their `each` reads, so their sources
/// read the geometry while the things mount, before their first layout.
const APP: &str = "thing app
  geometry.size.width: self.responsive.viewport.width
  geometry.size.height: self.responsive.viewport.height
  layout.flow: vertical
  layout.distribution.padding: 10
  state.derived: { $local = @framed.geometry.space.content(local), $viewport = @framed.geometry.space.content(viewport), $world = @list.geometry.space.content(world), $bounds = @framed.geometry.space.bounds(local) }

  thing framed
    geometry.size.width: 200
    geometry.size.height: 100
    layout.distribution.padding.top: 6
    layout.distribution.padding.end: 8
    layout.distribution.padding.bottom: 4
    layout.distribution.padding.start: 12
    appearance.border.width: 3
    appearance.border.color: #000000

  thing list
    geometry.size.width: 200
    geometry.size.height: 60
    layout.distribution.padding: 5
    scroll.scrollable: true

  thing widths
    content.text.value: \"{$width}\"
    structure.each: [$local.width] as $width

  thing heights
    content.text.value: \"{$height}\"
    structure.each: [$bounds.height] as $height

  thing local
    content.text.value: \"{$local.x} {$local.y} {$local.width} {$local.height}\"

  thing viewport
    content.text.value: \"{$viewport.x} {$viewport.y} {$viewport.width} {$viewport.height}\"

  thing world
    content.text.value: \"{$world.x} {$world.y} {$world.width} {$world.height}\"
";

/// `geometry.space.content` (schema/01 G13, L1): the content box, the
/// border box inset by the paddings, whatever the border; a scroller's is
/// its own box's. A value read while its things mount, before their first
/// layout, reads them as never laid out (schema/00 §10.7) rather than
/// failing, and the first frame's layout passes settle it (07 §7.2).
#[test]
fn the_content_box_is_read_in_every_space() {
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", APP.as_bytes())]);
    assert_eq!(shown(&mut engine, "local"), Value::text("12 6 180 90"));
    assert_eq!(shown(&mut engine, "viewport"), Value::text("22 16 180 90"));
    assert_eq!(shown(&mut engine, "world"), Value::text("5 5 190 50"));
    let copies: Vec<Value> = ["widths[180]", "heights[100]"]
        .iter()
        .map(|copy| {
            let copy = engine.find(&format!("screens/app.dsn#app/{copy}")).expect("a copy per value");
            let geometry = engine.pipeline.geometry();
            engine.program.leaf(&geometry, copy, crate::leaf!("content.text.value"))
        })
        .collect();
    assert_eq!(copies, [Value::text("180"), Value::text("100")]);
}
