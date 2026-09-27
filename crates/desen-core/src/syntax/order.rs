//! Canonical order (spec 08 §3): property keys by ontology order, options by
//! their fixed lists.

use std::cmp::Ordering;

use super::document::Member;
use crate::schema::order_key;

const PREFIXES: [&str; 3] = ["events.on.", "events.capture.", "events.listen."];

/// The parts of a key text that decide its place (08 §3.2).
#[derive(Debug, PartialEq, Eq)]
struct KeySort<'k> {
    /// The ontology order of the key's path, or of its prefix entry.
    order: Option<u32>,
    /// For a prefix key, the text after the prefix.
    suffix: &'k str,
    /// The canonical texts of the key arguments.
    args: Vec<&'k str>,
    full: &'k str,
}

/// Splits `inner` at the commas that separate key arguments, skipping
/// commas inside brackets and texts.
pub(crate) fn split_arguments(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut in_text = false;
    let mut interpolation = 0i32;
    let mut escaped = false;
    let mut start = 0;
    for (i, c) in inner.char_indices() {
        if in_text && interpolation == 0 {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_text = false;
            } else if c == '{' {
                interpolation = 1;
            }
            continue;
        }
        if in_text {
            match c {
                '{' => interpolation += 1,
                '}' => interpolation -= 1,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_text = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[start..].trim());
    parts
}

fn key_sort(key: &str) -> KeySort<'_> {
    let (path, args) = match key.find('(') {
        Some(open) if key.ends_with(')') => (&key[..open], split_arguments(&key[open + 1..key.len() - 1])),
        _ => (key, Vec::new()),
    };
    for prefix in PREFIXES {
        if let Some(suffix) = path.strip_prefix(prefix) {
            let entry = &prefix[..prefix.len() - 1];
            return KeySort { order: order_key(entry), suffix, args, full: key };
        }
    }
    KeySort { order: order_key(path), suffix: "", args, full: key }
}

/// Compares two canonical key texts in canonical order.
pub(crate) fn compare_keys(a: &str, b: &str) -> Ordering {
    let (ka, kb) = (key_sort(a), key_sort(b));
    match (ka.order, kb.order) {
        (Some(x), Some(y)) => x
            .cmp(&y)
            .then_with(|| ka.suffix.as_bytes().cmp(kb.suffix.as_bytes()))
            .then_with(|| {
                let aa: Vec<&[u8]> = ka.args.iter().map(|s| s.as_bytes()).collect();
                let bb: Vec<&[u8]> = kb.args.iter().map(|s| s.as_bytes()).collect();
                aa.cmp(&bb)
            })
            .then_with(|| ka.full.as_bytes().cmp(kb.full.as_bytes())),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => ka.full.as_bytes().cmp(kb.full.as_bytes()),
    }
}

pub(crate) fn sort_properties(properties: &mut [(String, Member)]) {
    properties.sort_by(|(a, _), (b, _)| compare_keys(a, b));
}

/// Orders options: the known names in their fixed order, then the others
/// by name (08 §3.3).
pub(crate) fn sort_members(members: &mut [(String, Member)], known: &[&str]) {
    let rank = |name: &str| known.iter().position(|k| *k == name).unwrap_or(known.len());
    members.sort_by(|(a, _), (b, _)| rank(a).cmp(&rank(b)).then_with(|| a.as_bytes().cmp(b.as_bytes())));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(keys: &[&str]) -> Vec<String> {
        let mut keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
        keys.sort_by(|a, b| compare_keys(a, b));
        keys
    }

    #[test]
    fn orders_key_arguments() {
        assert_eq!(
            sorted(&[
                "interaction.keyboard.key(\"Space\", release)",
                "interaction.keyboard.key(\"Enter\")",
                "interaction.keyboard.key(\"Space\")",
                "interaction.keyboard.key(\"ArrowLeft\")",
            ]),
            [
                "interaction.keyboard.key(\"ArrowLeft\")",
                "interaction.keyboard.key(\"Enter\")",
                "interaction.keyboard.key(\"Space\")",
                "interaction.keyboard.key(\"Space\", release)",
            ]
        );
        assert_eq!(
            sorted(&["logic.when($x + 1)", "logic.when($x, changes)", "logic.when($x)"]),
            ["logic.when($x)", "logic.when($x, changes)", "logic.when($x + 1)"]
        );
    }

    #[test]
    fn orders_domains_prefixes_and_unknown_keys() {
        assert_eq!(
            sorted(&[
                "zeta.unknown",
                "structure.template",
                "events.custom",
                "events.capture.interaction.pointer.press",
                "events.listen.list.interaction.pointer.press",
                "events.on.press",
                "events.on.choose",
                "logic.when($a)",
                "state.local",
                "interaction.pointer.click",
                "alpha.unknown",
                "layout.flow",
            ]),
            [
                "layout.flow",
                "interaction.pointer.click",
                "state.local",
                "logic.when($a)",
                "events.on.choose",
                "events.on.press",
                "events.listen.list.interaction.pointer.press",
                "events.capture.interaction.pointer.press",
                "events.custom",
                "structure.template",
                "alpha.unknown",
                "zeta.unknown",
            ]
        );
    }

    #[test]
    fn splits_arguments_outside_texts_and_brackets() {
        assert_eq!(split_arguments("\"a, b\", [1, 2], f(x, y)"), ["\"a, b\"", "[1, 2]", "f(x, y)"]);
        assert_eq!(split_arguments("\"{$a}, \\\"\", c"), ["\"{$a}, \\\"\"", "c"]);
    }
}
