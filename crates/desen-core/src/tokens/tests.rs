//! Tests of the DTCG layer: `crates/desen-core/src/tokens/tests.rs`.
//! Severity-based checks (`is_valid`) need the D46xx registry rows; the
//! rest compare codes and spans only.

#![allow(clippy::unwrap_used)]

use super::color::{self, ColorSpace};
use super::format::{self, Document, Shadows, StrokeStyle, Token, TokenType, Value};
use super::resolver::{self, Origin, Source, Step};
use super::*;
use crate::binding::tree::JsonNode;
use crate::value::Color;

fn node(text: &str) -> JsonNode {
    format::parse(text).unwrap()
}

/// The codes of a token file's findings, in order.
fn codes(text: &str) -> Vec<&'static str> {
    let root = node(text);
    format::read(&root).findings.iter().map(|f| f.code).collect()
}

/// The findings of a token file as (code, the text each one points at).
fn located(text: &str) -> Vec<(&'static str, String)> {
    let root = node(text);
    format::read(&root).findings.iter().map(|f| (f.code, text[f.span.0..f.span.1].to_string())).collect()
}

fn token<'a, 'j>(document: &'a Document<'j>, path: &str) -> &'a Token<'j> {
    document.tokens.iter().find(|t| t.path.join(".") == path).unwrap()
}

const BLUE: &str = r##"{"colorSpace": "srgb", "components": [0, 0.4, 0.8], "hex": "#0066cc"}"##;

// --- Format: structure ---------------------------------------------------

#[test]
fn reads_groups_tokens_and_group_types() {
    let text = format!(
        r#"{{"color": {{"$type": "color", "$description": "Brand", "blue": {{"$value": {BLUE}}},
            "primary": {{"$value": "{{color.blue}}", "$deprecated": "Use blue."}}}}}}"#
    );
    let root = node(&text);
    let read = format::read(&root);
    assert_eq!(read.findings, Vec::new());
    let doc = &read.document;
    assert_eq!(doc.groups.len(), 2);
    assert_eq!(doc.groups[1].path, ["color"]);
    assert_eq!(doc.groups[1].meta.description.as_ref().map(|d| d.value.as_str()), Some("Brand"));
    let blue = token(doc, "color.blue");
    assert_eq!(blue.ty, Some(TokenType::Color));
    assert!(matches!(blue.value, Some(Value::Color(_))));
    let primary = token(doc, "color.primary");
    assert_eq!((primary.ty, primary.alias), (Some(TokenType::Color), Some(format::TokenId(0))));
    assert!(
        matches!(&primary.value, Some(Value::Alias(Reference::Alias { path, .. })) if path == &["color", "blue"])
    );
    assert_eq!(
        primary.meta.deprecated.as_ref().map(|d| &d.value),
        Some(&format::Deprecated::Because("Use blue.".to_string()))
    );
}

#[test]
fn reports_structure_errors_where_they_are() {
    let text = r#"{"a": {"$type": "number", "x": {"$value": 1, "child": {"$value": 2}},
        "b.c": {"$value": 1}, "$color": 1, "d": 5, "e": {"$value": 1, "$note": 1},
        "f": {"$type": "Number", "$value": 1}, "f": {"$value": 2}}}"#;
    assert_eq!(
        located(text),
        [
            ("D4601", "\"f\"".to_string()),
            ("D4602", "\"child\"".to_string()),
            ("D4602", "\"b.c\"".to_string()),
            ("D4602", "\"$color\"".to_string()),
            ("D4602", "5".to_string()),
            ("D4602", "\"$note\"".to_string()),
            ("D4602", "\"Number\"".to_string()),
        ]
    );
    assert_eq!(codes("[1]"), ["D4602"]);
}

#[test]
fn json_errors_are_d4601() {
    assert_eq!(format::parse("{\"a\": }").unwrap_err().code, INVALID_JSON);
    assert_eq!(format::parse_bytes(b"{\"a\": \"\xff\"}").unwrap_err().span, (7, 7));
}

#[test]
fn a_type_is_never_guessed() {
    // No `$type` on the token, its alias target or any group (§5.2.2).
    let text = r#"{"g": {"n": {"$value": 1}, "m": {"$value": "{g.n}"}}}"#;
    // Only `n` is reported: `m` has no type only through it.
    assert_eq!(located(text), [("D4602", "\"n\"".to_string())]);
    // An alias takes its target's type before the group's.
    let text = format!(
        r#"{{"c": {{"$type": "color", "b": {{"$value": {BLUE}}}}}, "n": {{"$type": "number", "x": {{"$value": "{{c.b}}"}}}}}}"#
    );
    let root = node(&text);
    let read = format::read(&root);
    assert_eq!(read.findings, Vec::new());
    assert_eq!(token(&read.document, "n.x").ty, Some(TokenType::Color));
}

// --- Format: references --------------------------------------------------

#[test]
fn reports_broken_aliases() {
    let text = r#"{"g": {"$type": "number", "one": {"$value": 1},
        "to-group": {"$value": "{g}"}, "nothing": {"$value": "{g.none}"},
        "bad": {"$value": "{g.one"}, "inner": {"$value": "{g.$value}"}}}"#;
    assert_eq!(
        located(text),
        [
            ("D4604", "\"{g}\"".to_string()),
            ("D4604", "\"{g.none}\"".to_string()),
            ("D4604", "\"{g.one\"".to_string()),
            ("D4604", "\"{g.$value}\"".to_string()),
        ]
    );
}

#[test]
fn reports_every_member_of_a_cycle() {
    let text = r#"{"g": {"$type": "number", "a": {"$value": "{g.b}"}, "b": {"$value": "{g.c}"},
        "c": {"$value": "{g.a}"}, "d": {"$value": "{g.a}"}}}"#;
    let root = node(text);
    let read = format::read(&root);
    let cycle: Vec<_> =
        read.findings.iter().map(|f| (f.code, &text[f.span.0..f.span.1], f.related.len())).collect();
    assert_eq!(cycle, [("D4604", "\"a\"", 2), ("D4604", "\"b\"", 2), ("D4604", "\"c\"", 2)]);
}

#[test]
fn an_alias_has_the_type_it_declares() {
    let text = format!(
        r#"{{"c": {{"$type": "color", "b": {{"$value": {BLUE}}}}}, "x": {{"$type": "number", "$value": "{{c.b}}"}}}}"#
    );
    assert_eq!(located(&text), [("D4604", "\"number\"".to_string())]);
}

#[test]
fn reads_the_ref_examples() {
    // Format §6.6.2 example 21 and §7.1.2 example 32.
    let text = format!(
        r##"{{"base": {{"$value": {BLUE}}}, "alias": {{"$ref": "#/base"}},
            "colors": {{"blue": {{"$value": {BLUE}, "$type": "color"}}}},
            "semantic": {{"primary": {{"$ref": "#/colors/blue/$value", "$type": "color"}},
            "primaryHue": {{"$ref": "#/colors/blue/$value/components/0", "$type": "number"}}}}}}"##
    );
    let root = node(&text);
    let read = format::read(&root);
    // Example 21 gives `base` no type, and `alias` has none through it.
    let found: Vec<_> = read.findings.iter().map(|f| (f.code, &text[f.span.0..f.span.1])).collect();
    assert_eq!(found, [("D4602", "\"base\"")]);
    let doc = &read.document;
    assert_eq!(token(doc, "alias").alias, Some(token_id(doc, "base")));
    assert_eq!(token(doc, "semantic.primary").alias, Some(token_id(doc, "colors.blue")));
    let hue = token(doc, "semantic.primaryHue");
    assert_eq!((hue.alias, hue.ty), (None, Some(TokenType::Number)));
    assert!(matches!(hue.value, Some(Value::Alias(Reference::Pointer { .. }))));
}

fn token_id(document: &Document<'_>, path: &str) -> format::TokenId {
    format::TokenId(document.tokens.iter().position(|t| t.path.join(".") == path).unwrap())
}

#[test]
fn checks_property_references() {
    // Format §7.3.2 example 36, and a pointer to a value of the wrong kind.
    let text = r##"{"base": {"spacing": {"$value": {"value": 16, "unit": "px"}, "$type": "dimension"}},
        "layout": {"$type": "dimension",
            "small": {"$value": {"value": {"$ref": "#/base/spacing/$value/value"}, "unit": "rem"}},
            "large": {"$value": {"value": 32, "unit": {"$ref": "#/base/spacing/$value/unit"}}},
            "wrong": {"$value": {"value": {"$ref": "#/base/spacing/$value/unit"}, "unit": "px"}},
            "curly": {"$value": {"value": "{base.spacing}", "unit": "px"}}}}"##;
    assert_eq!(
        located(text),
        [
            ("D4604", "{\"$ref\": \"#/base/spacing/$value/unit\"}".to_string()),
            ("D4604", "\"{base.spacing}\"".to_string()),
        ]
    );
}

#[test]
fn a_composite_field_alias_has_the_field_type() {
    let text = r##"{"size": {"$type": "dimension", "s": {"$value": {"value": 1, "unit": "px"}}},
        "line": {"$type": "border", "b": {"$value": {"color": "{size.s}", "width": "{size.s}", "style": "solid"}}}}"##;
    assert_eq!(located(text), [("D4604", "\"{size.s}\"".to_string())]);
}

#[test]
fn reads_extends_and_root_tokens() {
    // Format §6.4 example 13, with a `$root` token (§6.2).
    let text = format!(
        r#"{{"button": {{"$type": "color", "background": {{"$value": {BLUE}}}, "text": {{"$value": {BLUE}}},
            "$root": {{"$value": {BLUE}}}}},
          "button-primary": {{"$extends": "{{button}}", "background": {{"$value": {BLUE}}}}},
          "use": {{"$type": "color", "text": {{"$value": "{{button-primary.text}}"}},
            "root": {{"$value": "{{button.$root}}"}}}}}}"#
    );
    let root = node(&text);
    let read = format::read(&root);
    assert_eq!(read.findings, Vec::new());
    let doc = &read.document;
    assert_eq!(doc.groups[2].base, Some(format::GroupId(1)));
    assert_eq!(token(doc, "use.text").alias, Some(token_id(doc, "button.text")));
    assert_eq!(token(doc, "use.root").alias, Some(token_id(doc, "button.$root")));
    // The local member replaces the inherited one; its type is the base's.
    assert_eq!(token(doc, "button-primary.background").ty, Some(TokenType::Color));
}

#[test]
fn reports_bad_bases() {
    let text = r#"{"t": {"$type": "number", "$value": 1}, "a": {"$extends": "{t}"},
        "b": {"$extends": "{c}"}, "c": {"$extends": "{b}"}, "d": {"inner": {"$extends": "{d}"}}}"#;
    let found: Vec<_> = located(text).into_iter().collect();
    assert_eq!(
        found,
        [
            ("D4604", "\"{t}\"".to_string()),
            ("D4604", "\"{d}\"".to_string()),
            ("D4604", "\"b\"".to_string()),
            ("D4604", "\"c\"".to_string()),
        ]
    );
}

// --- Format: values ------------------------------------------------------

#[test]
fn decodes_every_type() {
    let text = format!(
        r#"{{"t": {{
          "c": {{"$type": "color", "$value": {BLUE}}},
          "d": {{"$type": "dimension", "$value": {{"value": 0.5, "unit": "rem"}}}},
          "f": {{"$type": "fontFamily", "$value": ["Inter", "Arial"]}},
          "w": {{"$type": "fontWeight", "$value": "semi-bold"}},
          "u": {{"$type": "duration", "$value": {{"value": 0.2, "unit": "s"}}}},
          "e": {{"$type": "cubicBezier", "$value": [0.4, -2, 0.2, 3]}},
          "n": {{"$type": "number", "$value": 1.5}},
          "s": {{"$type": "strokeStyle", "$value": {{"dashArray": [{{"value": 2, "unit": "px"}}], "lineCap": "round"}}}},
          "b": {{"$type": "border", "$value": {{"color": "{{t.c}}", "width": "{{t.d}}", "style": "dashed"}}}},
          "r": {{"$type": "transition", "$value": {{"duration": "{{t.u}}", "delay": {{"value": 0, "unit": "ms"}}, "timingFunction": "{{t.e}}"}}}},
          "h": {{"$type": "shadow", "$value": [{{"color": "{{t.c}}", "offsetX": "{{t.d}}", "offsetY": "{{t.d}}",
                "blur": "{{t.d}}", "spread": "{{t.d}}", "inset": true}}, "{{t.one}}"]}},
          "one": {{"$type": "shadow", "$value": {{"color": "{{t.c}}", "offsetX": "{{t.d}}", "offsetY": "{{t.d}}",
                "blur": "{{t.d}}", "spread": "{{t.d}}"}}}},
          "g": {{"$type": "gradient", "$value": [{{"color": "{{t.c}}", "position": 42}}]}},
          "y": {{"$type": "typography", "$value": {{"fontFamily": "{{t.f}}", "fontSize": "{{t.d}}",
                "fontWeight": 700, "letterSpacing": "{{t.d}}", "lineHeight": 1.2}}}}}}}}"#
    );
    let root = node(&text);
    let read = format::read(&root);
    assert_eq!(read.findings, Vec::new());
    let doc = &read.document;
    let weight = |path| match &token(doc, path).value {
        Some(Value::FontWeight(w)) => (w.weight, w.name),
        other => panic!("{other:?}"),
    };
    assert_eq!(weight("t.w"), (600.0, Some("semi-bold")));
    assert!(matches!(&token(doc, "t.s").value, Some(Value::StrokeStyle(StrokeStyle::Dashes { .. }))));
    assert!(
        matches!(&token(doc, "t.h").value, Some(Value::Shadow(Shadows::List(items))) if items.len() == 2)
    );
    match &token(doc, "t.g").value {
        Some(Value::Gradient(stops)) => assert_eq!(stops[0].literal().unwrap().clamped_position(), Some(1.0)),
        other => panic!("{other:?}"),
    }
    // References inside values keep the token they name.
    let border = token(doc, "t.b");
    assert_eq!(border.references.len(), 2);
    assert_eq!(border.references[0].1, Some(token_id(doc, "t.c")));
}

#[test]
fn values_that_do_not_match_their_type_are_d4603() {
    let cases = [
        (r#"{"$type": "dimension", "$value": {"value": 1, "unit": "em"}}"#, "\"em\""),
        (r#"{"$type": "dimension", "$value": "4px"}"#, "\"4px\""),
        (r#"{"$type": "fontWeight", "$value": 1001}"#, "1001"),
        (r#"{"$type": "fontWeight", "$value": "Bold"}"#, "\"Bold\""),
        (r#"{"$type": "cubicBezier", "$value": [1.2, 0, 0.5, 1]}"#, "1.2"),
        (r#"{"$type": "cubicBezier", "$value": [0, 0, 1]}"#, "[0, 0, 1]"),
        (r#"{"$type": "duration", "$value": {"value": 1, "unit": "min"}}"#, "\"min\""),
        (r#"{"$type": "strokeStyle", "$value": "wavy"}"#, "\"wavy\""),
        (r#"{"$type": "number", "$value": "1"}"#, "\"1\""),
    ];
    for (token_text, at) in cases {
        let text = format!(r#"{{"g": {{"t": {token_text}}}}}"#);
        assert_eq!(located(&text), [("D4603", at.to_string())], "{token_text}");
    }
    // A missing and an extra composite field (§9.2).
    let text = format!(
        r#"{{"c": {{"$type": "color", "b": {{"$value": {BLUE}}}}},
            "x": {{"$type": "border", "$value": {{"color": "{{c.b}}", "width": {{"value": 1, "unit": "px"}}}}}},
            "y": {{"$type": "transition", "$value": {{"duration": {{"value": 1, "unit": "ms"}},
                "delay": {{"value": 1, "unit": "ms"}}, "timingFunction": [0, 0, 1, 1], "easing": 1}}}}}}"#
    );
    assert_eq!(codes(&text), ["D4603", "D4603"]);
}

// --- Color -----------------------------------------------------------------

fn decode_color(text: &str) -> (Option<color::ColorValue>, Vec<(&'static str, String)>) {
    let root = node(text);
    let mut out = Decoded::default();
    let value = color::decode(&root, &mut out);
    (value, out.findings.iter().map(|f| (f.code, text[f.span.0..f.span.1].to_string())).collect())
}

#[test]
fn validates_color_values() {
    assert!(decode_color(BLUE).0.is_some());
    let cases = [
        (r#"{"colorSpace": "srgb", "components": [0, 1.5, 0]}"#, "1.5"),
        (r#"{"colorSpace": "srgb", "components": [0, 1]}"#, "[0, 1]"),
        (r#"{"colorSpace": "SRGB", "components": [0, 1, 0]}"#, "\"SRGB\""),
        (r#"{"colorSpace": "hsl", "components": [360, 50, 50]}"#, "360"),
        (r#"{"colorSpace": "srgb", "components": [0, 0, 0], "alpha": 2}"#, "2"),
        (r##"{"colorSpace": "srgb", "components": [0, 0, 0], "hex": "#000"}"##, "\"#000\""),
        (r#"{"colorSpace": "srgb", "components": [0, "auto", 0]}"#, "\"auto\""),
        (r#"{"colorSpace": "srgb", "components": [0, 0, 0], "space": 1}"#, "\"space\""),
        (r##""#0066cc""##, "\"#0066cc\""),
    ];
    for (text, at) in cases {
        assert_eq!(decode_color(text).1, [("D4603", at.to_string())], "{text}");
    }
    // Hue excludes 360 but takes everything below it; `none` is a component.
    assert!(decode_color(r#"{"colorSpace": "oklch", "components": [0.5, 0.2, 359.9]}"#).0.is_some());
    assert!(decode_color(r#"{"colorSpace": "hsl", "components": ["none", 0, 50]}"#).0.is_some());
    assert_eq!(ColorSpace::ALL.map(ColorSpace::name).len(), 14);
}

/// A finding's code and the text it spans.
type Coded = (&'static str, String);

fn srgb8(text: &str) -> Result<(Color, Vec<Coded>), Coded> {
    let value = decode_color(text).0.unwrap();
    color::to_srgb8(&value)
        .map(|(c, w)| (c, w.iter().map(|f| (f.code, text[f.span.0..f.span.1].to_string())).collect()))
        .map_err(|f| (f.code, text[f.span.0..f.span.1].to_string()))
}

#[test]
fn reads_srgb_into_eight_bits() {
    assert_eq!(srgb8(BLUE), Ok((Color { r: 0, g: 102, b: 204, a: 255 }, Vec::new())));
    // Format §6.2 example 10: 0.867 is no 8-bit channel; it reads as 221.
    let (color, warnings) =
        srgb8(r##"{"colorSpace": "srgb", "components": [0.867, 0, 0], "hex": "#dd0000", "alpha": 0.5}"##)
            .unwrap();
    assert_eq!(color, Color { r: 221, g: 0, b: 0, a: 128 });
    assert_eq!(warnings, [("D4610", "0.867".to_string()), ("D4610", "0.5".to_string())]);
    let (_, warnings) =
        srgb8(r##"{"colorSpace": "srgb", "components": [1, 1, 1], "hex": "#fffffe"}"##).unwrap();
    assert_eq!(warnings, [("D4610", "\"#fffffe\"".to_string())]);
}

#[test]
fn refuses_what_eight_bit_srgb_cannot_hold() {
    assert_eq!(
        srgb8(r#"{"colorSpace": "display-p3", "components": [1, 0, 0]}"#),
        Err(("D4607", "\"display-p3\"".to_string()))
    );
    assert_eq!(
        srgb8(r#"{"colorSpace": "srgb", "components": [1, "none", 0]}"#),
        Err(("D4607", "\"none\"".to_string()))
    );
    let referenced = r##"{"colorSpace": "srgb", "components": [{"$ref": "#/x"}, 0, 0]}"##;
    assert_eq!(srgb8(referenced).unwrap_err().0, "D4607");
}

#[test]
fn every_eight_bit_color_survives_export_and_import() {
    for c in 0..=255u8 {
        let color = Color { r: c, g: 255 - c, b: c / 2, a: c };
        let text = color::to_json(color).to_text();
        assert_eq!(srgb8(&text), Ok((color, Vec::new())), "{text}");
    }
    assert_eq!(
        color::to_json(Color { r: 13, g: 153, b: 255, a: 255 }).to_text(),
        r##"{"colorSpace":"srgb","components":[0.050980392156862744,0.6,1],"hex":"#0D99FF"}"##
    );
    assert_eq!(color::channel(0.5), (128, false));
    assert_eq!(color::channel(0.4), (102, true));
}

// --- Resolver ----------------------------------------------------------------

fn resolver_codes(text: &str) -> Vec<(&'static str, String)> {
    let root = node(text);
    resolver::read(&root).findings.iter().map(|f| (f.code, text[f.span.0..f.span.1].to_string())).collect()
}

const RESOLVER_TEXT: &str = r##"{"version": "2025.10", "name": "acme/brand",
  "sets": {"base": {"sources": [{"color": {"$type": "number", "a": {"$value": 1}}}, {"$ref": "tokens/base.tokens.json"}]}},
  "modifiers": {"theme": {"contexts": {"light": [{"$ref": "themes/light.json#/color"}], "dark": [{"$ref": "#/$defs/dark"}]},
    "default": "light"}},
  "resolutionOrder": [{"$ref": "#/sets/base"}, {"$ref": "#/modifiers/theme"},
    {"type": "modifier", "name": "size", "contexts": {"s": [], "l": []}}],
  "$defs": {"dark": {"color": {"$type": "number", "a": {"$value": 2}}}}}"##;

#[test]
fn reads_a_resolver_document() {
    let root = node(RESOLVER_TEXT);
    let read = resolver::read(&root);
    assert_eq!(read.findings, Vec::new());
    let r = &read.resolver;
    assert_eq!(r.order, [Step::Set(0), Step::Modifier(0), Step::Modifier(1)]);
    assert_eq!(r.modifiers[1].origin, Origin::Inline);
    assert!(
        matches!(&r.sets[0].sources[1], Source::File { path, pointer: None, .. } if path.value == "tokens/base.tokens.json")
    );
    assert!(matches!(&r.modifiers[0].contexts[0].sources[0], Source::File { pointer: Some(_), .. }));
    assert!(matches!(&r.modifiers[0].contexts[1].sources[0], Source::Local { .. }));
    // Inputs: `theme` defaults to light; `size` has no default.
    let inputs = node(r#"{"size": "l"}"#);
    let selection = r.select(Some(&inputs)).unwrap();
    assert_eq!(selection.get("theme").map(String::as_str), Some("light"));
    let sources = r.sources(&selection);
    assert_eq!(sources.len(), 3);
    assert!(matches!(sources[2], Source::File { .. }));
}

#[test]
fn checks_resolution_inputs() {
    let root = node(RESOLVER_TEXT);
    let read = resolver::read(&root);
    let check = |text: &str| {
        let inputs = node(text);
        read.resolver.select(Some(&inputs)).unwrap_err().len()
    };
    assert_eq!(check(r#"{"size": "xl"}"#), 1);
    assert_eq!(check(r#"{"size": "s", "mode": "x"}"#), 1);
    assert_eq!(check(r#"{"size": 1}"#), 1);
    assert_eq!(read.resolver.select(None).unwrap_err().len(), 1);
}

#[test]
fn reports_resolver_errors() {
    let cases = [
        (r#"{"version": "2025.11", "resolutionOrder": []}"#, "\"2025.11\""),
        (r#"{"version": "2025.10"}"#, r#"{"version": "2025.10"}"#),
        (r#"{"version": "2025.10", "resolutionOrder": [], "extra": 1}"#, "\"extra\""),
        (r#"{"version": "2025.10", "sets": {"s": {}}, "resolutionOrder": []}"#, "{}"),
        (r#"{"version": "2025.10", "modifiers": {"m": {"contexts": {}}}, "resolutionOrder": []}"#, "{}"),
        (
            r#"{"version": "2025.10", "modifiers": {"m": {"contexts": {"a": [], "b": []}, "default": "c"}}, "resolutionOrder": []}"#,
            "\"c\"",
        ),
        (r##"{"version": "2025.10", "resolutionOrder": [{"$ref": "#/nothing"}]}"##, "\"#/nothing\""),
        (
            r##"{"version": "2025.10", "resolutionOrder": [{"$ref": "#/resolutionOrder"}]}"##,
            "\"#/resolutionOrder\"",
        ),
        (
            r#"{"version": "2025.10", "resolutionOrder": [{"name": "x", "sources": []}]}"#,
            r#"{"name": "x", "sources": []}"#,
        ),
        (
            r#"{"version": "2025.10", "resolutionOrder": [{"type": "set", "name": "x", "sources": [{"$ref": "../a.json"}]}]}"#,
            "\"../a.json\"",
        ),
        (
            r#"{"version": "2025.10", "resolutionOrder": [{"type": "set", "name": "x", "sources": [{"$ref": "https://x.test/a.json"}]}]}"#,
            "\"https://x.test/a.json\"",
        ),
        (
            r#"{"version": "2025.10", "resolutionOrder": [{"type": "set", "name": "x", "sources": [{"$ref": "a.json#sets/x"}]}]}"#,
            "\"a.json#sets/x\"",
        ),
    ];
    for (text, at) in cases {
        assert_eq!(resolver_codes(text), [("D4605", at.to_string())], "{text}");
    }
    // `context` is a typo of `contexts` (§4.1.5.1), not an alias of it.
    let text = r#"{"version": "2025.10", "modifiers": {"m": {"context": {"a": [], "b": []}}}, "resolutionOrder": []}"#;
    let found = resolver_codes(text);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0], ("D4605", "\"context\"".to_string()));
    // Inline names are unique; a source never names a modifier or itself.
    let text = r##"{"version": "2025.10", "modifiers": {"m": {"contexts": {"a": [], "b": []}}},
      "resolutionOrder": [{"type": "set", "name": "x", "sources": [{"$ref": "#/modifiers/m"}]},
        {"type": "set", "name": "x", "sources": []},
        {"type": "set", "name": "y", "sources": [{"$ref": "#/resolutionOrder/2/sources/0"}]}]}"##;
    assert_eq!(resolver_codes(text).iter().map(|(code, _)| *code).collect::<Vec<_>>(), ["D4605"; 3]);
}

#[test]
fn a_single_context_is_a_warning() {
    let text =
        r#"{"version": "2025.10", "modifiers": {"m": {"contexts": {"only": []}}}, "resolutionOrder": []}"#;
    assert_eq!(resolver_codes(text), [("D4611", "{\"only\": []}".to_string())]);
}

#[test]
fn sibling_members_override_a_referenced_set() {
    let text = r##"{"version": "2025.10", "sets": {"base": {"sources": [], "description": "Base"}},
      "resolutionOrder": [{"$ref": "#/sets/base", "sources": [{"a": {"$type": "number", "$value": 1}}]}]}"##;
    let root = node(text);
    let read = resolver::read(&root);
    assert_eq!(read.findings, Vec::new());
    let set = &read.resolver.sets[1];
    assert_eq!(set.origin, Origin::Override(0));
    assert_eq!((set.sources.len(), set.description.as_ref().map(|d| d.value.as_str())), (1, Some("Base")));
    assert_eq!(read.resolver.order, [Step::Set(1)]);
}

// --- Shared ------------------------------------------------------------------

#[test]
fn families_include_direct_dependency_fonts_as_written() {
    let paths = [
        "assets/fonts/inter/400.ttf",
        "assets/fonts/inter/700.ttf",
        "packages/ui/assets/fonts/serif/400.ttf",
        "packages/ui/packages/icons/assets/fonts/glyphs/400.ttf",
        "packages/ui/templates/button.dsn",
    ];
    assert_eq!(families(paths), ["inter", "ui::serif"]);
}

#[test]
fn parses_references() {
    assert_eq!(alias_path("plain"), None);
    assert_eq!(alias_path("{a.b.$root}"), Some(Ok(vec!["a".into(), "b".into(), "$root".into()])));
    assert_eq!(alias_path("{a b.c d}"), Some(Ok(vec!["a b".into(), "c d".into()])));
    for text in ["{}", "{a..b}", "{a.$root.b}", "{$value}", "{a.b", "{a.b} more"] {
        assert!(matches!(alias_path(text), Some(Err(_))), "{text}");
    }
    assert_eq!(ref_pointer("#/a%20b/~1c").unwrap().text(), "/a b/~1c");
    assert_eq!(ref_pointer("#").unwrap().text(), "");
    for text in ["/a", "a.json#/a", "#/a%2", "#/a%+1", "#/a~2"] {
        assert!(ref_pointer(text).is_err(), "{text}");
    }
}

// The path cases stay around the existing 256-container limit; this is not
// a crashing-depth probe. Only the already-public native codec is exercised.
fn export_path_package(segments: usize, with_modes: bool) -> crate::syntax::document::Package {
    use crate::syntax::document::{Axis, Collection, Manifest, ModeValue, Package, TokenMeta, VarEntry};
    let path = std::iter::repeat_n("g", segments).collect::<Vec<_>>().join(".");
    let entry = VarEntry {
        name: path,
        value: crate::value::Value::Number(4.0),
        modes: with_modes.then(|| {
            vec![
                ModeValue { mode: "light".into(), value: crate::value::Value::Number(4.0), note: None },
                ModeValue { mode: "dark".into(), value: crate::value::Value::Number(8.0), note: None },
            ]
        }),
        meta: TokenMeta::default(),
        note: None,
    };
    let collection = Collection {
        name: "spacing".into(),
        ty: crate::syntax::parse_type("number").unwrap(),
        axis: with_modes.then(|| Axis {
            name: "theme".into(),
            modes: vec!["light".into(), "dark".into()],
            note: None,
        }),
        meta: TokenMeta::default(),
        scope: None,
        groups: Vec::new(),
        entries: vec![entry],
        note: None,
        file: None,
    };
    Package {
        language: 1,
        manifest: Manifest {
            owner: "proof".into(),
            name: "paths".into(),
            options: Vec::new(),
            uses: None,
            renames: None,
            note: None,
            file: None,
        },
        contract: None,
        types: None,
        variables: std::collections::BTreeMap::from([("spacing".into(), collection)]),
        pages: std::collections::BTreeMap::new(),
        templates: std::collections::BTreeMap::new(),
        samples: std::collections::BTreeMap::new(),
    }
}

#[test]
fn native_export_dotted_paths_obey_the_existing_json_nesting_limit() {
    let limit = crate::base::json::MAX_DEPTH;
    // Format adds root+collection around its path. Mode contexts add five
    // more container ancestors than the standalone Format tree.
    for (modes, segments, accepted) in [
        (false, limit - 2, true),
        (false, limit - 1, false),
        (true, limit - 7, true),
        (true, limit - 6, false),
    ] {
        let package = export_path_package(segments, modes);
        match super::export(&package, None) {
            Ok(exported) => {
                assert!(accepted, "native JSON depth must be refused before building/cloning the tree");
                assert!(crate::base::json::parse(&exported.tokens).is_ok());
                if let Some(resolver) = exported.resolver {
                    assert!(crate::base::json::parse(&resolver).is_ok());
                }
            }
            Err(found) => {
                assert!(!accepted, "valid boundary must keep its previous generated bytes: {found:?}");
                assert!(found.iter().any(|d| d.code == super::NO_DTCG_FORM));
            }
        }
    }
}

#[test]
fn native_export_sibling_scan_refusal_precedes_path_mutation() {
    use super::export::{ExportError, ExportSink, ExportWork};
    struct StopAtSibling {
        walks: usize,
    }
    impl ExportSink for StopAtSibling {
        type Error = &'static str;
        fn before(&mut self, _: ExportWork<'_>) -> Result<(), Self::Error> {
            let active = super::export::EXPORT_PATH_ACTIVE.with(std::cell::Cell::get);
            let walks = super::export::EXPORT_PATH_WALKS.with(std::cell::Cell::get);
            if active && walks > self.walks { Err("sibling-refusal") } else { Ok(()) }
        }
        fn write(&mut self, value: &crate::base::json::Json) -> Result<String, Self::Error> {
            Ok(value.to_pretty_text())
        }
    }
    let package = export_path_package(3, false);
    let mutations = super::export::EXPORT_PATH_MUTATIONS.with(std::cell::Cell::get);
    let walks = super::export::EXPORT_PATH_WALKS.with(std::cell::Cell::get);
    let result = super::export_controlled(&package, None, &mut StopAtSibling { walks });
    assert!(matches!(result, Err(ExportError::Write("sibling-refusal"))));
    assert_eq!(super::export::EXPORT_PATH_MUTATIONS.with(std::cell::Cell::get), mutations);
}
