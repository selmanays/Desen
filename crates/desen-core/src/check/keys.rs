//! Key forms (spec 01 §6.12, 06 §3): which `data.schema` entry a property
//! key names and what its key part says.

use std::rc::Rc;

use crate::schema::{self, Class, SchemaEntry};
use crate::syntax::node::Node;
use crate::value::Value;

/// The target of an `events.capture` or `events.listen` key.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum EventRef {
    /// A custom event name.
    Custom(Rc<str>),
    /// An ontology event with its filter arguments.
    Ontology { entry: &'static SchemaEntry, args: Vec<Value> },
}

/// A classified property key.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum KeyForm {
    /// A leaf, mode group, alias, group with a shorthand or composite type,
    /// declaration key or `structure.each`.
    Plain(&'static SchemaEntry),
    /// An ontology event key with its written filter arguments.
    Event {
        entry: &'static SchemaEntry,
        args: Vec<Value>,
    },
    On(Rc<str>),
    Capture(EventRef),
    Listen {
        thing: Rc<str>,
        event: EventRef,
    },
    When {
        condition: Value,
        changes: bool,
    },
    Handle {
        entry: &'static SchemaEntry,
        var: Value,
    },
}

/// Why a key fits no form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyError {
    pub code: &'static str,
    pub message: String,
}

fn error(code: &'static str, message: String) -> KeyError {
    KeyError { code, message }
}

/// The path and the argument values of a canonical key text.
pub(crate) fn key_parts(key: &str) -> Option<(&str, Vec<Value>)> {
    let Some(open) = key.find('(') else { return Some((key, Vec::new())) };
    let path = key.get(..open)?;
    let inner = key.get(open + 1..)?.strip_suffix(')')?;
    let mut args = Vec::new();
    for part in crate::syntax::order::split_arguments(inner) {
        args.push(crate::syntax::parse_expr(part).ok()?);
    }
    Some((path, args))
}

/// Why `entry` cannot be written as a key, or `None` when it can stand as
/// a plain key.
fn plain_key_error(entry: &SchemaEntry) -> Option<KeyError> {
    let path = entry.path;
    match entry.class {
        Class::Leaf | Class::ModeGroup | Class::Alias | Class::Declaration => None,
        Class::Group if entry.shorthand.is_some() || !entry.composite.is_empty() => None,
        Class::Group => Some(error(
            "D2101",
            format!("`{path}` is a group without a shorthand; write its leaves as separate lines."),
        )),
        Class::Construct if path == "structure.each" => None,
        Class::Value => Some(error("D2102", format!("`{path}` is a value, not a path that takes a line."))),
        class => Some(error(
            "D2104",
            format!("A {} path like `{path}` cannot be a property key.", class_word(class)),
        )),
    }
}

pub(crate) fn class_word(class: Class) -> &'static str {
    match class {
        Class::Leaf => "leaf",
        Class::Group => "group",
        Class::Alias => "alias",
        Class::ModeGroup => "mode group",
        Class::Alternative => "alternative",
        Class::Readout => "readout",
        Class::Handler => "handler",
        Class::Declaration => "declaration",
        Class::Construct => "construct",
        Class::Value => "value",
        Class::Function => "function",
        Class::Request => "request",
    }
}

/// An event path that a key may select: a handler without a key form.
fn event_ref(rest: &str, args: Vec<Value>, what: &str) -> Result<EventRef, KeyError> {
    if !rest.contains('.') {
        if !args.is_empty() {
            return Err(error("D2701", format!("The custom event `{rest}` takes no key arguments.")));
        }
        return Ok(EventRef::Custom(Rc::from(rest)));
    }
    match schema::entry(rest) {
        Some(entry) if entry.is_event() => Ok(EventRef::Ontology { entry, args }),
        Some(entry) if matches!(entry.path, "network.stream" | "network.response") => Err(error(
            "D2104",
            format!("`{}` is only written as a handle key, not after `{what}`.", entry.path),
        )),
        Some(entry) => {
            Err(error("D2104", format!("`{}` is not an event, so `{what}` cannot select it.", entry.path)))
        }
        None => Err(error("D2102", format!("`{rest}` is not an event of `data.schema`."))),
    }
}

/// Classifies a canonical key text (01 §6.12).
pub(crate) fn classify(key: &str) -> Result<KeyForm, KeyError> {
    let Some((path, args)) = key_parts(key) else {
        return Err(error("D2102", format!("`{key}` is not a key.")));
    };
    if let Some(name) = path.strip_prefix("events.on.") {
        if name.contains('.') || !args.is_empty() {
            return Err(error("D2102", format!("`events.on` takes one custom event name, not `{name}`.")));
        }
        return Ok(KeyForm::On(Rc::from(name)));
    }
    if let Some(rest) = path.strip_prefix("events.capture.") {
        return event_ref(rest, args, "events.capture").map(KeyForm::Capture);
    }
    if let Some(rest) = path.strip_prefix("events.listen.") {
        let Some((thing, event)) = rest.split_once('.') else {
            return Err(error("D2701", format!("`events.listen.{rest}` names a thing but no event.")));
        };
        let event = event_ref(event, args, "events.listen")?;
        return Ok(KeyForm::Listen { thing: Rc::from(thing), event });
    }
    let Some(entry) = schema::entry(path) else {
        return Err(error("D2102", format!("`{path}` is not a path of `data.schema`.")));
    };
    match entry.path {
        "logic.when" => {
            let mut args = args.into_iter();
            let Some(condition) = args.next() else {
                return Err(error("D2701", "`logic.when` needs a condition: `logic.when(c)`.".to_string()));
            };
            let changes = match args.next() {
                None => false,
                Some(Value::Symbol(s)) if &*s == "changes" => true,
                Some(_) => {
                    return Err(error(
                        "D2701",
                        "The second argument of `logic.when` can only be `changes`.".to_string(),
                    ));
                }
            };
            if args.next().is_some() {
                return Err(error("D2701", "`logic.when` takes at most two arguments.".to_string()));
            }
            return Ok(KeyForm::When { condition, changes });
        }
        "network.stream" | "network.response" => {
            let mut args = args.into_iter();
            return match (args.next(), args.next()) {
                (Some(var), None) => Ok(KeyForm::Handle { entry, var }),
                _ => Err(error("D2701", format!("`{}` takes exactly one `$handle`.", entry.path))),
            };
        }
        "events.on" | "events.capture" | "events.listen" => {
            return Err(error(
                "D2701",
                format!("`{}` needs the event it selects: `{}.<event>`.", entry.path, entry.path),
            ));
        }
        _ => {}
    }
    if entry.is_event() {
        return Ok(KeyForm::Event { entry, args });
    }
    if let Some(e) = plain_key_error(entry) {
        return Err(e);
    }
    if !args.is_empty() {
        return Err(error("D2701", format!("`{}` takes no key arguments.", entry.path)));
    }
    Ok(KeyForm::Plain(entry))
}

/// Whether a filter argument is a literal constant (06 §3.2 item 2).
pub(crate) fn is_literal_constant(value: &Value) -> bool {
    match value {
        Value::Expr(node) => matches!(&**node, Node::Qualified { .. }),
        Value::List(_) | Value::Record(_) | Value::Thing(_) => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(key: &str) -> &'static str {
        classify(key).err().map_or("ok", |e| e.code)
    }

    #[test]
    fn classifies_key_forms() {
        assert!(matches!(classify("geometry.size.width"), Ok(KeyForm::Plain(_))));
        assert!(matches!(classify("geometry.size"), Ok(KeyForm::Plain(_))));
        assert!(matches!(classify("layout.distribution.padding.horizontal"), Ok(KeyForm::Plain(_))));
        assert!(matches!(classify("state.local"), Ok(KeyForm::Plain(_))));
        assert!(matches!(classify("structure.each"), Ok(KeyForm::Plain(_))));
        assert!(matches!(classify("interaction.pointer.click"), Ok(KeyForm::Event { .. })));
        assert!(
            matches!(classify("interaction.keyboard.key(\"Enter\")"), Ok(KeyForm::Event { args, .. }) if args.len() == 1)
        );
        assert!(matches!(classify("events.on.press"), Ok(KeyForm::On(name)) if &*name == "press"));
        assert!(matches!(
            classify("events.capture.interaction.pointer.press"),
            Ok(KeyForm::Capture(EventRef::Ontology { .. }))
        ));
        assert!(matches!(
            classify("events.listen.list.interaction.pointer.press"),
            Ok(KeyForm::Listen { thing, .. }) if &*thing == "list"
        ));
        assert!(matches!(classify("logic.when($a, changes)"), Ok(KeyForm::When { changes: true, .. })));
        assert!(matches!(classify("logic.when($a > 1)"), Ok(KeyForm::When { changes: false, .. })));
        assert!(matches!(classify("network.response($h)"), Ok(KeyForm::Handle { .. })));
    }

    #[test]
    fn reports_bad_keys() {
        assert_eq!(code("geometry.sizes"), "D2102");
        assert_eq!(code("geometry.size.fill"), "D2102");
        assert_eq!(code("appearance.fill"), "D2101");
        assert_eq!(code("geometry.space.bounds"), "D2104");
        assert_eq!(code("logic.functions.math.abs"), "D2104");
        assert_eq!(code("geometry.position.relative"), "D2104");
        assert_eq!(code("logic.when($a, later)"), "D2701");
        assert_eq!(code("logic.when"), "D2701");
        assert_eq!(code("geometry.size.width(1)"), "D2701");
        assert_eq!(code("events.capture.network.response($h)"), "D2104");
        assert_eq!(code("identity.name"), "D2104");
    }
}
