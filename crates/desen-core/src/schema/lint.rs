//! The schema lint of schema/00 §19, run over the whole table.
//!
//! The engine refuses to start on a violation, so each rule is a test. A few
//! rows of the current spec break a rule; they are listed in `KNOWN` with the
//! rule they break, and a test fails both on a new violation and on a listed
//! one that has been fixed, so the list tracks the spec exactly.

use super::*;
use std::collections::BTreeSet;

/// Spec rows that break a lint rule today: (rule, path).
const KNOWN: &[(&str, &str)] = &[
    // §2: `range` applies to leaves and readouts; these groups and aliases
    // carry `px only` for their shorthand.
    ("column-class:range", "layout.distribution.padding"),
    ("column-class:range", "layout.distribution.padding.horizontal"),
    ("column-class:range", "layout.distribution.padding.vertical"),
    ("column-class:range", "appearance.border.width"),
    ("column-class:range", "appearance.border.width.horizontal"),
    ("column-class:range", "appearance.border.width.vertical"),
    // §2: `conventions` applies to leaves and groups; these handlers and this
    // declaration list one (the §16 catalogue names them as the sources).
    ("column-class:conventions", "input.commit"),
    ("column-class:conventions", "navigation.back"),
    ("column-class:conventions", "state.history"),
    // §6.2: a readout default is a constant; this one is prose.
    ("default-constant", "geometry.space.convert"),
    // §3.2: a handler's facet is `key …; actions` or `actions`.
    ("options-class", "logic.when"),
    ("options-class", "events.on"),
    ("options-class", "events.listen"),
    ("options-class", "events.capture"),
    ("options-class", "network.response"),
    ("options-class", "network.stream"),
    // §3.2: `structure.each`'s facet is `repeat`.
    ("options-class", "structure.each"),
    // §15.2: facet parts that are prose rather than a form.
    ("options-form", "content.image.crop"),
    ("options-form", "interaction.keyboard.key"),
    ("options-form", "manipulation.payload"),
    ("options-form", "state.local"),
    ("options-form", "state.derived"),
    ("options-form", "logic.when"),
    ("options-form", "logic.if"),
    ("options-form", "logic.match"),
    ("options-form", "logic.derive"),
    ("options-form", "logic.after"),
    ("options-form", "logic.each"),
    ("options-form", "logic.functions.time.now"),
    ("options-form", "logic.functions.identity.uid"),
    ("options-form", "events.emit"),
    ("options-form", "actions.set"),
    ("options-form", "actions.toggle"),
    ("options-form", "actions.increment"),
    ("options-form", "actions.add"),
    ("options-form", "actions.remove"),
    ("options-form", "actions.scroll"),
    ("options-form", "actions.navigate"),
    ("options-form", "actions.open"),
    ("options-form", "actions.invoke"),
    ("options-form", "data.binding"),
    ("options-form", "navigation.route"),
    ("options-form", "motion.transition.enter.easing"),
    ("options-form", "motion.transition.exit.easing"),
    ("options-form", "motion.animation.easing"),
    ("options-form", "structure.each"),
    ("options-form", "structure.spread"),
    ("options-form", "structure.package"),
    ("options-form", "structure.package.source"),
    ("options-form", "structure.package.entry"),
    ("options-form", "structure.package.data"),
    ("options-form", "structure.package.statuses"),
];

/// Collects violations of one rule and compares them with `KNOWN`.
struct Rule {
    name: &'static str,
    found: BTreeSet<String>,
    details: Vec<String>,
}

impl Rule {
    fn new(name: &'static str) -> Self {
        Rule { name, found: BTreeSet::new(), details: Vec::new() }
    }

    fn check(&mut self, ok: bool, entry: &SchemaEntry, detail: impl FnOnce() -> String) {
        if !ok {
            self.found.insert(entry.path.to_string());
            self.details.push(format!("{}: {}", entry.path, detail()));
        }
    }

    fn finish(self) {
        let known: BTreeSet<String> =
            KNOWN.iter().filter(|(rule, _)| *rule == self.name).map(|(_, path)| path.to_string()).collect();
        let new: Vec<&String> =
            self.details.iter().filter(|d| !known.iter().any(|k| d.starts_with(&format!("{k}: ")))).collect();
        let fixed: Vec<&String> = known.difference(&self.found).collect();
        assert!(
            new.is_empty(),
            "{}: new violations:\n{}",
            self.name,
            new.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")
        );
        assert!(fixed.is_empty(), "{}: listed in KNOWN but no longer violated: {fixed:?}", self.name);
    }
}

const RESERVED: &[&str] =
    &["true", "false", "none", "self", "parent", "event", "and", "or", "not", "in", "match", "var"];
const BUILTIN_TYPES: &[&str] = &[
    "boolean", "number", "text", "length", "duration", "angle", "color", "time", "symbol", "path",
    "datapath", "none", "any", "thing", "file", "image", "vector", "font", "expr", "list", "map", "source",
    "handle", "stream", "action",
];

/// NAME of spec 01 §3: `[A-Za-z_][A-Za-z0-9_]*(-[A-Za-z0-9_]+)*`, ASCII.
fn is_name(text: &str) -> bool {
    let word = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let mut parts = text.split('-');
    let head = parts.next().unwrap_or("");
    word(head) && head.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && parts.all(word)
}

/// A symbol member: a lowercase NAME that no rule forbids (spec 01 §4.3).
fn is_valid_member(text: &str) -> bool {
    is_name(text)
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && !RESERVED.contains(&text)
        && !BUILTIN_TYPES.contains(&text)
        && text != "bind"
        && text != "_"
}

#[derive(Debug, Clone, PartialEq)]
enum Token<'a> {
    Name(&'a str),
    Punct(char),
    Other(&'a str),
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < text.len() {
        let c = text[i..].chars().next().unwrap_or(' ');
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < text.len() {
                let b = bytes[i];
                let joins = b == b'-' && bytes.get(i + 1).is_some_and(|n| n.is_ascii_alphanumeric());
                if b.is_ascii_alphanumeric() || b == b'_' || (joins && i > start) {
                    i += 1;
                } else {
                    break;
                }
            }
            out.push(Token::Name(&text[start..i]));
        } else if c.is_ascii_digit() || c == '#' || c == '"' {
            let start = i;
            let quoted = c == '"';
            i += c.len_utf8();
            while i < text.len() {
                let d = text[i..].chars().next().unwrap_or(' ');
                if quoted {
                    i += d.len_utf8();
                    if d == '"' {
                        break;
                    }
                } else if d.is_ascii_alphanumeric() || d == '.' || d == '%' {
                    i += 1;
                } else {
                    break;
                }
            }
            out.push(Token::Other(&text[start..i]));
        } else if c.is_whitespace() {
            i += c.len_utf8();
        } else {
            out.push(Token::Punct(c));
            i += c.len_utf8();
        }
    }
    out
}

/// The symbol members a type text names: lowercase names in type position
/// that are not built-in types, fields, parameters, defaults or `desen::`.
fn members(ty: &str) -> Vec<&str> {
    let toks = tokens(ty);
    let mut out = Vec::new();
    let mut in_default = false;
    for (i, tok) in toks.iter().enumerate() {
        match tok {
            Token::Punct('=') => in_default = true,
            Token::Punct(',' | ')' | '}') => in_default = false,
            Token::Name(name) => {
                let next = toks.get(i + 1);
                let is_label = next == Some(&Token::Punct(':'));
                let qualified =
                    next == Some(&Token::Punct(':')) && toks.get(i + 2) == Some(&Token::Punct(':'));
                let after_qualifier = i >= 2
                    && toks.get(i - 1) == Some(&Token::Punct(':'))
                    && toks.get(i - 2) == Some(&Token::Punct(':'));
                let lowercase = name.starts_with(|c: char| c.is_ascii_lowercase());
                if in_default || is_label || qualified || after_qualifier || !lowercase {
                    continue;
                }
                if BUILTIN_TYPES.contains(name) || *name == "lit" {
                    continue;
                }
                out.push(*name);
            }
            _ => {}
        }
    }
    out
}

/// The top-level `|` members of a type, without `?` and parentheses.
fn union_members(ty: &str) -> Vec<&str> {
    let mut t = ty.trim();
    if let Some(inner) = t.strip_suffix('?') {
        t = inner.trim();
    }
    if t.starts_with('(') && t.ends_with(')') && balanced(&t[1..t.len() - 1]) {
        t = &t[1..t.len() - 1];
    }
    split_top(t, '|')
}

fn balanced(text: &str) -> bool {
    let (mut depth, mut previous) = (0i32, ' ');
    for c in text.chars() {
        let arrow = c == '>' && previous == '-';
        previous = c;
        match c {
            '(' | '<' | '{' | '[' => depth += 1,
            ')' | '>' | '}' | ']' if !arrow => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
    }
    depth == 0
}

fn split_top(text: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start, mut previous) = (0i32, 0, ' ');
    for (i, c) in text.char_indices() {
        let arrow = c == '>' && previous == '-';
        previous = c;
        match c {
            '(' | '<' | '{' | '[' => depth += 1,
            ')' | '>' | '}' | ']' if !arrow => depth -= 1,
            _ if c == sep && depth == 0 => {
                out.push(text[start..i].trim());
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(text[start..].trim());
    out.into_iter().filter(|s| !s.is_empty()).collect()
}

fn number_with_unit(text: &str, units: &[&str]) -> Option<f64> {
    units.iter().find_map(|unit| text.strip_suffix(unit).and_then(|number| number.parse::<f64>().ok()))
}

/// Whether a default's source text is a constant of one union member.
fn is_constant_of(ty: &str, value: &str) -> bool {
    if ty.trim_end().ends_with('?') && value == "none" {
        return true;
    }
    if let Some((_, result)) = ty.rsplit_once(") → ") {
        return is_constant_of(result, value);
    }
    union_members(ty).iter().any(|member| is_constant_of_member(member, value))
}

fn is_constant_of_member(member: &str, value: &str) -> bool {
    let is_record = value.starts_with('{') && value.ends_with('}');
    let is_list = value.starts_with('[') && value.ends_with(']');
    let is_symbol = is_valid_member(value) || value == "default";
    match member {
        "boolean" => value == "true" || value == "false",
        "number" => value.parse::<f64>().is_ok(),
        "length" => value.parse::<f64>().is_ok() || number_with_unit(value, &["%", "px"]).is_some(),
        "duration" => number_with_unit(value, &["ms", "s"]).is_some(),
        "angle" => number_with_unit(value, &["deg"]).is_some(),
        "color" => is_color(value),
        "text" => value.len() >= 2 && value.starts_with('"') && value.ends_with('"'),
        "symbol" | "font" => is_symbol,
        "any" => true,
        _ if member.starts_with("list<") => is_list,
        _ if member.starts_with("map<") => is_record,
        _ if member.starts_with('{') => is_record,
        _ if member.starts_with(|c: char| c.is_ascii_uppercase()) => {
            is_record || is_symbol || is_color(value)
        }
        _ if member.starts_with(|c: char| c.is_ascii_lowercase()) => member == value,
        _ => false,
    }
}

fn is_color(value: &str) -> bool {
    value
        .strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Whether a numeric default lies in a schema/00 §13.1 range.
fn in_range(range: &str, value: &str) -> bool {
    let number = |text: &str| -> Option<f64> {
        let t = text.trim();
        t.parse::<f64>().ok().or_else(|| number_with_unit(t, &["ms", "s", "deg", "%", "px"]))
    };
    for form in range.split(", ") {
        let form = form.trim();
        if form == "px" {
            if value.ends_with('%') {
                return false;
            }
            continue;
        }
        if form.starts_with("every ") {
            continue;
        }
        let Some(v) = number(value) else { continue };
        let (integer, bounds) = match form.strip_prefix("integer ") {
            Some(rest) => (true, rest),
            None => (false, form),
        };
        if integer && v.fract() != 0.0 {
            return false;
        }
        let ok = if let Some(low) = bounds.strip_prefix("≥ ") {
            number(low).is_some_and(|low| v >= low)
        } else if let Some(high) = bounds.strip_prefix("≤ ") {
            number(high).is_some_and(|high| v <= high)
        } else if let Some(low) = bounds.strip_prefix("> ") {
            number(low).is_some_and(|low| v > low)
        } else if let Some((low, high)) = bounds.split_once("..") {
            number(low).zip(number(high)).is_some_and(|(low, high)| low <= v && v <= high)
        } else {
            false
        };
        if !ok {
            return false;
        }
    }
    true
}

fn parent_entry(e: &SchemaEntry) -> Option<&'static SchemaEntry> {
    e.parent().and_then(entry)
}

// --------------------------------------------------------------- §19.1 names

#[test]
fn names() {
    let mut rule = Rule::new("names");
    for e in entries() {
        rule.check(
            e.path.split('.').all(|s| is_name(s) && s.starts_with(|c: char| c.is_ascii_lowercase())),
            e,
            || "a segment is not a lowercase NAME".into(),
        );
        for alternative in e.alternatives {
            rule.check(is_valid_member(alternative), e, || format!("alternative `{alternative}`"));
        }
        if e.class == Class::Value {
            rule.check(is_valid_member(e.name()), e, || "value name".into());
        }
        let mut typed: Vec<&str> = e.ty.into_iter().collect();
        typed.extend(e.shorthand);
        typed.extend(e.arguments.iter().map(|a| a.ty));
        for ty in typed {
            for member in members(ty) {
                rule.check(is_valid_member(member), e, || format!("member `{member}` in `{ty}`"));
            }
        }
    }
    rule.finish();
    let own = [
        Class::Leaf,
        Class::Group,
        Class::Alias,
        Class::ModeGroup,
        Class::Alternative,
        Class::Readout,
        Class::Handler,
        Class::Declaration,
        Class::Construct,
        Class::Value,
        Class::Function,
        Class::Request,
    ]
    .map(Class::as_str);
    let others = [Bind::No, Bind::Held, Bind::Edge].map(Bind::as_str);
    let runtime = [Runtime::No, Runtime::Resolved, Runtime::Effective].map(Runtime::as_str);
    let activation = [Activation::Yes, Activation::No, Activation::MatchingPress, Activation::Inherit]
        .map(Activation::as_str);
    for symbol in own.iter().chain(&others).chain(&runtime).chain(&activation) {
        assert!(is_valid_member(symbol), "SchemaEntry enumeration member `{symbol}`");
    }
}

// ---------------------------------------------------------------- §19.2 tree

#[test]
fn tree() {
    let mut rule = Rule::new("tree");
    let all = entries();
    assert_eq!(all.len(), paths().len());
    let mut sorted: Vec<&str> = paths().to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), all.len(), "paths are unique");
    for (index, e) in all.iter().enumerate() {
        assert_eq!(entry(e.path).map(|found| found.path), Some(e.path));
        assert_eq!(order_key(e.path), u32::try_from(index).ok());
        let key = sort_key(e.path).unwrap_or(&[]);
        match parent_entry(e) {
            None => {
                rule.check(e.parent().is_none() && key == [e.order], e, || "domain key".into());
            }
            Some(parent) => {
                rule.check(parent.class != Class::Leaf, e, || "a leaf has a child".into());
                let parent_key = sort_key(parent.path).unwrap_or(&[]);
                rule.check(key.len() == parent_key.len() + 1 && key.starts_with(parent_key), e, || {
                    "sort key does not extend its parent's".into()
                });
                rule.check(key.last() == Some(&e.order), e, || "sort key does not end in order".into());
                if e.class == Class::Alternative {
                    rule.check(parent.class == Class::ModeGroup, e, || {
                        "alternative outside a mode group".into()
                    });
                }
            }
        }
        if let Some(next) = all.get(index + 1) {
            let next_key = sort_key(next.path).unwrap_or(&[]);
            rule.check(key < next_key, e, || "entries are not in sort-key order".into());
        }
    }
    let parents: BTreeSet<&str> = all.iter().filter_map(|e| e.parent()).chain([""]).collect();
    for parent in parents {
        let orders: Vec<u16> = children(parent).map(|c| c.order).collect();
        let expected: Vec<u16> = (1..).take(orders.len()).collect();
        assert_eq!(orders, expected, "orders of the children of `{parent}` are 1..n");
    }
    for e in all.iter().filter(|e| e.class == Class::ModeGroup) {
        let alternatives: Vec<&str> =
            children(e.path).filter(|c| c.class == Class::Alternative).map(|c| c.name()).collect();
        rule.check(alternatives == e.alternatives, e, || {
            format!("alternatives {:?} vs entries {alternatives:?}", e.alternatives)
        });
        let ty = e.ty.unwrap_or("");
        if !ty.starts_with(|c: char| c.is_ascii_uppercase()) {
            rule.check(union_members(ty) == e.alternatives, e, || format!("type `{ty}` vs alternatives"));
        }
    }
    let domains: Vec<u16> = domains().map(|d| d.order).collect();
    assert_eq!(domains, (1..=23).collect::<Vec<u16>>());
    rule.finish();
}

// ------------------------------------------------------ §19.3 and §19.10 since

#[test]
fn since() {
    for e in entries() {
        assert_eq!(
            e.since, "1.0",
            "{}: language 1 rows are 1.0 (§19.10); §19.3 has no earlier minor",
            e.path
        );
    }
}

// ------------------------------------------------------- §19.4 class columns

#[test]
fn columns_fit_class() {
    use Class::*;
    let mut rules: Vec<Rule> = Vec::new();
    let mut column = |name: &'static str, applies: &[Class], empty: bool, e: &SchemaEntry| {
        let rule_name: &'static str = match name {
            "default" => "column-class:default",
            "static" => "column-class:static",
            "bind" => "column-class:bind",
            "shorthand" => "column-class:shorthand",
            "covers" => "column-class:covers",
            "composite" => "column-class:composite",
            "activators" => "column-class:activators",
            "alternatives" => "column-class:alternatives",
            "animatable" => "column-class:animatable",
            "frame" => "column-class:frame",
            "layout" => "column-class:layout",
            "range" => "column-class:range",
            "handler" => "column-class:handler",
            "conventions" => "column-class:conventions",
            "request" => "column-class:request",
            "env" => "column-class:env",
            "syntax" => "column-class:syntax",
            _ => "column-class:other",
        };
        let position = match rules.iter().position(|r| r.name == rule_name) {
            Some(p) => p,
            None => {
                rules.push(Rule::new(rule_name));
                rules.len() - 1
            }
        };
        if let Some(rule) = rules.get_mut(position) {
            rule.check(empty || applies.contains(&e.class), e, || {
                format!("`{name}` set on a {}", e.class.as_str())
            });
        }
    };
    for e in entries() {
        column("default", &[Leaf, ModeGroup, Readout], e.default == "none", e);
        column("static", &[Leaf, Group], !e.is_static, e);
        column("bind", &[Leaf], e.bind == Bind::No, e);
        column("shorthand", &[Group, Alias], e.shorthand.is_none(), e);
        column("covers", &[Group, Alias], e.covers.is_empty(), e);
        column("composite", &[Group], e.composite.is_empty(), e);
        column("activators", &[Group], e.activators.is_empty(), e);
        column("alternatives", &[ModeGroup], e.alternatives.is_empty(), e);
        column("animatable", &[Leaf, Group, Alias], !e.animatable, e);
        column("frame", &[Leaf], !e.frame, e);
        column("layout", &[Readout], !e.layout, e);
        column("range", &[Leaf, Readout], e.range.is_none(), e);
        let handler_empty = e.key.is_none()
            && e.arguments.is_empty()
            && e.payload.is_none()
            && !e.bubbles
            && e.builtins.is_empty()
            && e.activation == Activation::No;
        column("handler", &[Handler], handler_empty, e);
        column("conventions", &[Leaf, Group], e.conventions.is_empty(), e);
        column("request", &[Request], !e.gesture && e.permission.is_none(), e);
        column("env", &[Function], !e.env, e);
        column("syntax", &[Construct, Declaration], e.syntax.is_none(), e);
    }
    let mut types = Rule::new("column-class:type");
    let mut runtime = Rule::new("column-class:runtime");
    let mut options = Rule::new("options-class");
    for e in entries() {
        let ty_ok = match e.class {
            Group | Alias | Alternative => e.ty.is_none(),
            Handler => e.ty == Some("action | list<action>"),
            Declaration => {
                e.ty == Some(if e.path == "events.custom" { "event-declarations" } else { "declarations" })
            }
            // §3.2: `structure.each`'s value is a repeat clause; `read:`
            // constructs have the type they read.
            Construct if e.path == "structure.each" => e.ty == Some("repeat") && e.runtime == Runtime::No,
            Construct => e.ty.is_none() == (e.runtime == Runtime::No),
            Leaf | ModeGroup | Readout | Value | Function | Request => e.ty.is_some(),
        };
        types.check(ty_ok, e, || format!("type {:?}", e.ty));
        let runtime_ok = match e.class {
            Leaf | ModeGroup | Readout => true,
            Construct => e.runtime != Runtime::Effective,
            _ => e.runtime == Runtime::No,
        };
        runtime.check(runtime_ok, e, || format!("runtime {:?}", e.runtime));
        if e.class == Alias {
            types.check(e.shorthand.is_some(), e, || "an alias without a shorthand".into());
        }
        let facet = e.options;
        let options_ok = match e.class {
            Readout => facet.starts_with("read"),
            Function => facet.starts_with("call"),
            Request => facet.starts_with("params"),
            Handler => facet == "actions" || (facet.starts_with("key ") && facet.ends_with("; actions")),
            Declaration => facet.starts_with("entries"),
            Alternative | Value => facet == "—",
            ModeGroup => facet.starts_with("enum"),
            Construct if e.path == "structure.each" => facet == "repeat",
            Construct if e.path == "identity.name" => facet == "name",
            Construct => facet == "—" || facet.starts_with("operands"),
            Leaf | Group | Alias => true,
        };
        options.check(options_ok, e, || format!("facet `{facet}`"));
    }
    for rule in rules.into_iter().chain([types, runtime, options]) {
        rule.finish();
    }
}

// ------------------------------------------------------ §19.5 none and default

#[test]
fn none_rule_and_defaults() {
    let mut none_rule = Rule::new("none-rule");
    let mut constant = Rule::new("default-constant");
    let mut range = Rule::new("default-range");
    for e in entries().iter().filter(|e| matches!(e.class, Class::Leaf | Class::Readout | Class::ModeGroup)) {
        let ty = e.ty.unwrap_or("");
        let result = ty.rsplit_once(") → ").map_or(ty, |(_, result)| result).trim();
        // `any` includes `none` (spec 05 §3.1), so it counts as optional.
        let optional = result.ends_with('?') || result == "any";
        none_rule.check(optional == (e.default == "none"), e, || {
            format!("type `{ty}` with default `{}`", e.default)
        });
        constant.check(is_constant_of(ty, e.default), e, || {
            format!("`{}` is not a constant of `{ty}`", e.default)
        });
        if let Some(bounds) = e.range {
            range.check(in_range(bounds, e.default), e, || format!("`{}` outside `{bounds}`", e.default));
        }
        if e.class == Class::ModeGroup {
            constant.check(e.alternatives.contains(&e.default), e, || "default is not an alternative".into());
        }
    }
    none_rule.finish();
    constant.finish();
    range.finish();
}

// ------------------------------------------------ §19.6 shorthand and composite

#[test]
fn shorthands_and_composites() {
    let mut rule = Rule::new("shorthand");
    for e in entries() {
        if let Some(shorthand) = e.shorthand {
            rule.check(!shorthand.starts_with('{'), e, || "a record shorthand".into());
            rule.check(!e.covers.is_empty(), e, || "a shorthand covers nothing".into());
            for covered in e.covers {
                let leaf = entry(covered);
                let accepts = leaf.is_some_and(|leaf| {
                    let target = leaf.ty.unwrap_or("");
                    let wanted = union_members(shorthand);
                    let offered = union_members(target);
                    (!shorthand.ends_with('?') || target.ends_with('?'))
                        && wanted.iter().all(|m| offered.contains(m))
                });
                rule.check(accepts, e, || format!("`{covered}` does not accept `{shorthand}`"));
            }
        }
        if e.class == Class::Alias {
            let siblings: Vec<&str> = children(e.parent().unwrap_or(""))
                .filter(|c| c.class == Class::Leaf)
                .map(|c| c.path)
                .collect();
            rule.check(e.covers.iter().all(|c| siblings.contains(c)), e, || {
                "covers are not sibling leaves".into()
            });
        }
        if !e.composite.is_empty() {
            let mut covered: Vec<&str> = Vec::new();
            for field in e.composite {
                let child = entry(&format!("{}.{field}", e.path));
                let ok = child.is_some_and(|c| {
                    c.class == Class::Leaf
                        || (matches!(c.class, Class::Group | Class::Alias) && c.shorthand.is_some())
                });
                rule.check(ok, e, || format!("composite field `{field}`"));
                if let Some(c) = child {
                    if c.class == Class::Leaf {
                        covered.push(c.path);
                    } else {
                        covered.extend(c.covers);
                    }
                }
            }
            covered.sort_by_key(|p| order_key(p));
            rule.check(covered == e.covers, e, || "covers differ from the composite's leaves".into());
            rule.check(!e.animatable, e, || "a composite is not animatable (§7.3)".into());
        }
    }
    rule.finish();
}

// ------------------------------------------------------------- §19.7 lists

#[test]
fn activators_bind_and_static_lists() {
    for e in entries() {
        for activator in e.activators {
            assert_eq!(
                entry(activator).map(|a| a.class),
                Some(Class::Leaf),
                "{}: activator {activator}",
                e.path
            );
        }
    }
    let bind: Vec<(&str, Bind)> =
        entries().iter().filter(|e| e.bind != Bind::No).map(|e| (e.path, e.bind)).collect();
    assert_eq!(
        bind,
        [
            ("content.video.time", Bind::Edge),
            ("content.audio.time", Bind::Edge),
            ("interaction.focus.focused", Bind::Edge),
            ("manipulation.selection.value", Bind::Held),
            ("manipulation.selection.values", Bind::Held),
            ("scroll.offset", Bind::Held),
            ("scroll.zoom.value", Bind::Held),
            ("input.value", Bind::Held),
            ("input.selection", Bind::Edge),
        ],
        "bind leaves are exactly schema/00 §9.1"
    );
    let static_leaves: Vec<&str> =
        entries().iter().filter(|e| e.is_static && e.class == Class::Leaf).map(|e| e.path).collect();
    assert_eq!(
        static_leaves,
        [
            "navigation.route",
            "structure.slot.placeholder",
            "structure.slot.fill",
            "structure.template",
            "structure.example",
            "structure.instance",
        ],
        "static leaves are exactly schema/00 §12"
    );
    let static_groups: Vec<&str> =
        entries().iter().filter(|e| e.is_static && e.class != Class::Leaf).map(|e| e.path).collect();
    assert_eq!(static_groups, ["structure.slot"]);
    for e in entries().iter().filter(|e| e.bind != Bind::No || e.is_static) {
        assert!(!e.animatable, "{}: bind and static leaves are not animatable", e.path);
    }
}

// ------------------------------------------------ §19.8 handlers, conventions

#[test]
fn handlers_and_conventions() {
    const KEYS: &[&str] =
        &[".<custom-event>", ".<event>", ".<thing>.<event>", "(<condition>[, changes])", "(<handle>)"];
    for e in entries().iter().filter(|e| e.class == Class::Handler) {
        if let Some(key) = e.key {
            assert!(KEYS.contains(&key), "{}: key form `{key}` is not in §15.6", e.path);
            assert!(e.arguments.is_empty(), "{}: a keyed path has no filter arguments", e.path);
        }
        for argument in e.arguments {
            if argument.required {
                assert_eq!(argument.default, "none", "{}: required argument {}", e.path, argument.name);
            } else {
                assert!(
                    is_constant_of(argument.ty, argument.default),
                    "{}: argument {} default `{}` is not a constant of `{}`",
                    e.path,
                    argument.name,
                    argument.default,
                    argument.ty
                );
            }
            assert!(is_name(argument.name), "{}: argument name {}", e.path, argument.name);
        }
    }
    for e in entries() {
        for id in e.conventions {
            let number = id.strip_prefix('C').and_then(|n| n.parse::<u8>().ok());
            assert!(
                number.is_some_and(|n| (1..=22).contains(&n)),
                "{}: convention {id} is not in the §16 catalogue",
                e.path
            );
        }
    }
}

// ------------------------------------------------------------- §19.9 options

const FORMS: &[&str] = &[
    "enum",
    "bool",
    "steps",
    "token",
    "text",
    "symbols",
    "name",
    "things",
    "ids",
    "refs",
    "templates",
    "screens",
    "slots",
    "assets",
    "vectors",
    "paths",
    "list of",
    "map",
    "path map",
    "record",
    "chord",
    "locales",
    "params",
    "modes",
    "lvalue",
    "key",
    "actions",
    "operands",
    "entries",
    "repeat",
    "read",
    "call",
    "—",
    "known key",
    "known keys",
];

/// Whether a facet part starts with a §15.2 form keyword.
fn is_form(part: &str) -> bool {
    FORMS.iter().any(|form| {
        part.strip_prefix(form).is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', ':', ',', '(']))
    })
}

/// A `f: X` sub-part of a `record`, `params`, `read`, `call` or constructor form.
fn is_sub_part(part: &str) -> bool {
    let Some((head, _)) = part.split_once(':') else { return false };
    let head = head.trim_end_matches(" (lit)");
    let names: Vec<&str> = head.split(", ").flat_map(|n| n.split(" and ")).collect();
    !names.is_empty() && names.iter().all(|n| is_name(n.trim()))
}

fn facet_parts(options: &str) -> Vec<&str> {
    split_top(options, ';')
}

#[test]
fn options_facets() {
    let mut form = Rule::new("options-form");
    let mut fits = Rule::new("options-type");
    let mut tokens_rule = Rule::new("tokens");
    for e in entries() {
        let parts = facet_parts(e.options);
        let mut takes_sub_parts = false;
        for part in &parts {
            let ok = is_form(part) || (takes_sub_parts && is_sub_part(part));
            form.check(ok, e, || format!("`{part}` in `{}`", e.options));
            if is_form(part) {
                takes_sub_parts = true;
            }
            if let Some(rest) = part.strip_prefix("token ±") {
                fits.check(rest == "number" || rest == "length", e, || format!("`{part}`"));
            }
            if let (Some(listed), Some(ty)) = (part.strip_prefix("enum "), e.ty)
                && matches!(e.class, Class::Leaf | Class::ModeGroup)
                && !listed.starts_with("of ")
            {
                let offered = union_members(ty);
                // An open `symbol` takes any member; a union lists them.
                let closed = offered.iter().all(|m| is_valid_member(m) || BUILTIN_TYPES.contains(m))
                    && !offered.contains(&"symbol");
                if closed {
                    for symbol in listed.split(", ") {
                        fits.check(offered.contains(&symbol), e, || format!("`{symbol}` is not in `{ty}`"));
                    }
                }
            }
            if *part == "bool"
                && let Some(ty) = e.ty.or(e.shorthand)
            {
                fits.check(union_members(ty).contains(&"boolean"), e, || format!("bool for `{ty}`"));
            }
        }
        if e.is_static {
            fits.check(!e.options.contains("lvalue"), e, || "static entry offers lvalue".into());
            fits.check(!e.tokens, e, || "static entry offers tokens".into());
        }
        if e.bind != Bind::No {
            fits.check(e.options.contains("lvalue"), e, || "bind leaf without lvalue".into());
        }
        let assignable = matches!(e.class, Class::Leaf | Class::Alias | Class::ModeGroup)
            || (e.class == Class::Group && (e.shorthand.is_some() || !e.composite.is_empty()));
        if assignable {
            fits.check(e.options != "—", e, || "assignable entry offers nothing".into());
        }
        let ty = if e.class == Class::Leaf { e.ty } else { e.shorthand };
        let needs_tokens = !e.is_static
            && (matches!(e.class, Class::Leaf | Class::Alias)
                || (e.class == Class::Group && e.shorthand.is_some()))
            && ty.is_some_and(|ty| {
                union_members(ty)
                    .iter()
                    .any(|m| ["color", "Paint", "length", "number", "duration", "angle", "font"].contains(m))
            });
        let composite = !e.composite.is_empty() || e.path == "appearance.effect.shadow";
        if needs_tokens || composite {
            tokens_rule.check(e.tokens, e, || "must take tokens (§14 item 4)".into());
        }
        tokens_rule.check(
            e.tokens == parts.iter().any(|p| p.split([' ', ',', ':', '(']).any(|w| w == "token")),
            e,
            || "tokens differs from the facet".into(),
        );
    }
    form.finish();
    fits.finish();
    tokens_rule.finish();
}

#[test]
fn lint_helpers() {
    assert!(is_name("focus-visible") && is_name("x-1") && !is_name("-x") && !is_name("a--b"));
    assert!(is_valid_member("i-beam") && !is_valid_member("none") && !is_valid_member("text"));
    assert_eq!(members("(space: SpaceRef) → Point?"), Vec::<&str>::new());
    assert_eq!(members("(button: PointerButton? = primary)"), Vec::<&str>::new());
    assert_eq!(members("(line | multiline)?"), ["line", "multiline"]);
    assert_eq!(members("list<{ code: text, severity: error | warning }>"), ["error", "warning"]);
    assert_eq!(members("(t: text, format: lit markdown) → list<desen::Block>"), ["markdown"]);
    assert_eq!(union_members("(thing | Point)?"), ["thing", "Point"]);
    assert!(is_constant_of("length | fill | fit", "fit") && is_constant_of("Align?", "none"));
    assert!(!is_constant_of("number", "the input value unchanged"));
    assert!(in_range("px, ≥ 0", "0") && !in_range("px", "50%") && !in_range("> 0", "0"));
    assert!(in_range("integer ≥ 1", "1") && !in_range("0..1", "2") && in_range("≥ 0ms", "300ms"));
}
