//! Completeness of active presentation capabilities, using resolved sources.
//! The same checks serve live scenes and inert canvas examples.

use super::{Leaf, entry};
use crate::{leaf, value::Value};

pub fn missing(capability: &str, read: &mut impl FnMut(Leaf) -> Value) -> Vec<&'static str> {
    entry(capability)
        .into_iter()
        .flat_map(|entry| entry.requires.iter().copied())
        .filter(|path| Leaf::of(path).is_none_or(|leaf| read(leaf).is_none()))
        .collect()
}

pub fn validate(
    read: &mut impl FnMut(Leaf) -> Value,
    children: bool,
) -> Vec<(&'static str, Vec<&'static str>)> {
    let positive = |value: Value| match value {
        Value::Number(value) => value > 0.0,
        Value::Length { px, pct } => px > 0.0 || pct > 0.0,
        _ => false,
    };
    let border = [
        leaf!("appearance.border.width.top"),
        leaf!("appearance.border.width.end"),
        leaf!("appearance.border.width.bottom"),
        leaf!("appearance.border.width.start"),
    ]
    .into_iter()
    .any(|leaf| positive(read(leaf)));
    let input =
        matches!(read(leaf!("input.type")), Value::Symbol(kind) if matches!(&*kind, "line" | "multiline"));
    let multiline = read(leaf!("input.type")) == Value::symbol("multiline");
    let text = input || matches!(read(leaf!("content.text.value")), Value::Text(text) if !text.is_empty());
    let scroll = read(leaf!("scroll.scrollable")) == Value::Boolean(true);
    let zoom = scroll
        && [leaf!("scroll.zoom.value"), leaf!("scroll.zoom.min"), leaf!("scroll.zoom.max")]
            .into_iter()
            .any(|leaf| !read(leaf).is_none());
    let bars = scroll
        && matches!(read(leaf!("scroll.scrollbar.visibility")), Value::Symbol(mode) if matches!(&*mode, "auto" | "visible"));
    let placeholder =
        input && matches!(read(leaf!("input.placeholder")), Value::Text(text) if !text.is_empty());
    let caret = input && positive(read(leaf!("input.caret.width")));
    let flow = read(leaf!("layout.flow"));
    let sticky = read(leaf!("geometry.position")) == Value::symbol("sticky");
    let groups = [
        ("appearance.border", border),
        ("content.text", text),
        ("content.text.value", text && !input),
        ("input.type", multiline),
        ("input", input),
        ("input.placeholder", placeholder),
        ("input.caret", caret),
        ("scroll", scroll),
        ("scroll.zoom", zoom),
        ("scroll.scrollbar", bars),
        ("layout", children),
        ("layout.distribution", children && matches!(&flow, Value::Symbol(s) if &**s != "free")),
        ("layout.flow.wrap", children && flow == Value::symbol("wrap")),
        ("layout.flow.grid", children && flow == Value::symbol("grid")),
        ("geometry.position.sticky", sticky),
    ];
    groups
        .into_iter()
        .filter(|(_, active)| *active)
        .filter_map(|(capability, _)| {
            let paths = missing(capability, read);
            (!paths.is_empty()).then_some((capability, paths))
        })
        .collect()
}
