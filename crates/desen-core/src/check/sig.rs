//! Signatures written in `data.schema` columns (schema/00 §3.2): function
//! overloads, parameterized readouts, requests and payload records.
//!
//! The notation is the one of spec 05 §14: `(x: N, step: N? = none) → N`,
//! overloads joined by `; `, `…` for a variadic tail, `lit` for a literal
//! symbol parameter and `T -> U` for a lambda parameter. Plain types are read
//! with the language's own type grammar (`lower_text`), so a bare uppercase
//! name is an engine type; the single letters of 05 §14.3 are type
//! variables.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::types::lower::{NameContext, lower_text};
use crate::types::{Type, TypeName};

/// The type variables of 05 §14.3 as they appear in signatures.
pub(crate) const TYPE_VARS: [&str; 6] = ["T", "U", "K", "N", "M", "R"];

/// A parameter or result type of a signature.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SigType {
    /// A type; type variables are `Type::Named` engine names in `TYPE_VARS`.
    Plain(Type),
    /// `P -> R`, optionally wrapped as `(P -> R)?`.
    Func { param: Type, result: Type, optional: bool },
    /// `lit a`: a literal symbol that selects the overload.
    Lit(Rc<str>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SigParam {
    pub name: Rc<str>,
    pub ty: SigType,
    /// The default's source text; a parameter with a default may be left out.
    pub default: Option<Rc<str>>,
    pub input_formats: Vec<crate::value::TextFormat>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Overload {
    pub params: Vec<SigParam>,
    /// The last parameter repeats (`…`).
    pub variadic: bool,
    pub result: Type,
}

impl Overload {
    /// The fewest arguments a call can pass.
    pub fn min_args(&self) -> usize {
        self.params.iter().filter(|p| p.default.is_none()).count()
    }

    pub fn accepts_count(&self, n: usize) -> bool {
        n >= self.min_args() && (self.variadic || n <= self.params.len())
    }

    /// The parameter an argument at `index` meets.
    pub fn param(&self, index: usize) -> Option<&SigParam> {
        match self.params.get(index) {
            Some(p) => Some(p),
            None if self.variadic => self.params.last(),
            None => None,
        }
    }

    /// The overload as written in the schema, for messages.
    pub fn text(&self) -> String {
        let mut out = String::from("(");
        for (i, p) in self.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&p.name);
            out.push_str(": ");
            out.push_str(&sig_type_text(&p.ty));
            if let Some(d) = &p.default {
                out.push_str(" = ");
                out.push_str(d);
            }
        }
        if self.variadic {
            out.push_str(", …");
        }
        out.push_str(") → ");
        out.push_str(&self.result.to_string());
        out
    }
}

fn sig_type_text(ty: &SigType) -> String {
    match ty {
        SigType::Plain(t) => t.to_string(),
        SigType::Func { param, result, optional: false } => format!("{param} -> {result}"),
        SigType::Func { param, result, optional: true } => format!("({param} -> {result})?"),
        SigType::Lit(name) => format!("lit {name}"),
    }
}

/// Whether `ty` is a signature type variable.
pub(crate) fn type_var(ty: &Type) -> Option<&str> {
    match ty {
        Type::Named(TypeName { package: Some(p), name })
            if &**p == "desen" && TYPE_VARS.contains(&&**name) =>
        {
            Some(name)
        }
        _ => None,
    }
}

/// Splits `text` at `sep` where no bracket is open.
fn split_top<'t>(text: &'t str, sep: &str) -> Vec<&'t str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes.get(i) {
            Some(b'(' | b'[' | b'{' | b'<') => depth += 1,
            Some(b')' | b']' | b'}') => depth -= 1,
            // `->` is not a closing bracket.
            Some(b'>') if i == 0 || bytes.get(i - 1) != Some(&b'-') => depth -= 1,
            _ => {}
        }
        if depth == 0 && text.get(i..).is_some_and(|rest| rest.starts_with(sep)) {
            parts.push(text.get(start..i).unwrap_or("").trim());
            i += sep.len();
            start = i;
            continue;
        }
        i += 1;
    }
    parts.push(text.get(start..).unwrap_or("").trim());
    parts
}

thread_local! {
    // Schema text is immutable and finite. Parsed types and signatures are
    // independent of the package being checked; authored types do not enter here.
    static TYPES: RefCell<BTreeMap<&'static str, Option<Type>>> = const { RefCell::new(BTreeMap::new()) };
    static SIGNATURES: RefCell<BTreeMap<&'static str, Option<Vec<Overload>>>> = const { RefCell::new(BTreeMap::new()) };
}

/// Reads a plain type text in the schema's name context.
pub(crate) fn plain_type(text: &'static str) -> Option<Type> {
    let text = text.trim();
    TYPES.with(|cache| {
        if let Some(ty) = cache.borrow().get(text) {
            return ty.clone();
        }
        let ty = lower_text(text, NameContext::Schema).ok();
        cache.borrow_mut().insert(text, ty.clone());
        ty
    })
}

fn param_type(text: &'static str) -> Option<SigType> {
    let text = text.trim();
    if let Some(name) = text.strip_prefix("lit ") {
        return Some(SigType::Lit(Rc::from(name.trim())));
    }
    let (inner, optional) = match text.strip_prefix('(').and_then(|t| t.strip_suffix(")?")) {
        Some(inner) if inner.contains("->") => (inner, true),
        _ => (text, false),
    };
    let arrow = split_top(inner, "->");
    match arrow.as_slice() {
        [param, result] => {
            Some(SigType::Func { param: plain_type(param)?, result: plain_type(result)?, optional })
        }
        _ => plain_type(text).map(SigType::Plain),
    }
}

/// Parses one `(params) → result` overload.
fn overload(text: &'static str) -> Option<Overload> {
    let text = text.trim();
    let arrow = split_top(text, "→");
    let [params, result] = arrow.as_slice() else { return None };
    let inner = params.strip_prefix('(')?.strip_suffix(')')?;
    let mut out = Vec::new();
    let mut variadic = false;
    if !inner.trim().is_empty() {
        for part in split_top(inner, ",") {
            if part == "…" {
                variadic = true;
                continue;
            }
            let (name, rest) = part.split_once(':')?;
            let (ty, default) = match split_top(rest, " = ").as_slice() {
                [ty, default] => (*ty, Some(Rc::from(*default))),
                [ty] => (*ty, None),
                _ => return None,
            };
            out.push(SigParam {
                name: Rc::from(name.trim()),
                ty: param_type(ty)?,
                default,
                input_formats: Vec::new(),
            });
        }
    }
    Some(Overload { params: out, variadic, result: plain_type(result)? })
}

/// Parses a signature column: overloads joined by `;`.
pub(crate) fn signatures(text: &'static str) -> Option<Vec<Overload>> {
    let text = text.trim();
    SIGNATURES.with(|cache| {
        if let Some(overloads) = cache.borrow().get(text) {
            return overloads.clone();
        }
        let overloads: Option<Vec<_>> = split_top(text, ";").into_iter().map(overload).collect();
        cache.borrow_mut().insert(text, overloads.clone());
        overloads
    })
}

/// Whether a type column holds a signature rather than a type.
pub(crate) fn is_signature(text: &str) -> bool {
    text.contains('→')
}

/// One field of an event payload.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PayloadField {
    Value(Type),
    /// A field called with arguments: `position: (space: SpaceRef) → Point`.
    Call(Vec<Overload>),
}

/// Parses a payload column. The record form is
/// `{ value: text, position: (space: SpaceRef) → Point }`; the older names
/// form (`value cause changed`, `position(space)`) takes its field types
/// from the event payload tables of spec 06 and schema/03.
pub(crate) fn payload(event: &str, text: &'static str) -> Option<Vec<(Rc<str>, PayloadField)>> {
    let text = text.trim();
    if let Some(inner) = text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
        let mut fields = Vec::new();
        for part in split_top(inner, ",") {
            if part.is_empty() {
                continue;
            }
            let (name, ty) = part.split_once(':')?;
            let field = if is_signature(ty) {
                PayloadField::Call(signatures(ty)?)
            } else {
                PayloadField::Value(plain_type(ty)?)
            };
            fields.push((Rc::from(name.trim()), field));
        }
        return Some(fields);
    }
    text.split_whitespace().map(|word| named_payload_field(event, word)).collect()
}

fn named_payload_field(event: &str, word: &str) -> Option<(Rc<str>, PayloadField)> {
    if let Some(name) = word.strip_suffix("(space)") {
        let call = signatures("(space: SpaceRef) → Point")?;
        return Some((Rc::from(name), PayloadField::Call(call)));
    }
    let ty = match (event, word) {
        ("interaction.keyboard.composition", "text") => "text",
        ("input.commit", "value") => "text",
        ("input.commit", "cause") => "enter | leave",
        (_, "button") => "PointerButton",
        (_, "type") => "PointerType",
        (_, "pressure" | "count" | "scale" | "from" | "to") => "number",
        (_, "modifiers") => "Modifiers",
        (_, "target") if event.starts_with("manipulation.draggable") => "thing?",
        (_, "target") => "thing",
        (_, "over" | "source") => "thing?",
        (_, "cancelled" | "moved" | "dropped" | "repeat" | "changed") => "boolean",
        (_, "wheel") => "Point",
        (_, "direction") => "SwipeDirection",
        (_, "angle" | "change") => "angle",
        (_, "key" | "physical") => "text",
        (_, "text") => "text?",
        (_, "payload" | "item") => "any",
        (_, "files") => "list<file>",
        (_, "zone") => "ResizeZone",
        _ => return None,
    };
    Some((Rc::from(word), PayloadField::Value(plain_type(ty)?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema;

    #[test]
    fn reads_function_overloads() {
        let count = signatures(
            "(xs: list<T>) → number; (m: map<T>) → number; (t: text) → number; (xs: list<T>, f: T -> boolean) → number",
        )
        .unwrap();
        assert_eq!(count.len(), 4);
        assert!(matches!(count[3].params[1].ty, SigType::Func { optional: false, .. }));
        let min = signatures("(a: N, b: N, …) → N; (xs: list<N>) → N?").unwrap();
        assert!(min[0].variadic && min[0].accepts_count(5) && !min[0].accepts_count(1));
        let floor = signatures("(x: N, step: N? = none) → N").unwrap();
        assert_eq!(floor[0].min_args(), 1);
        let insert =
            signatures("(root: R, node: N, parent: (N -> boolean)? = none, at: number? = none) → R").unwrap();
        assert!(matches!(insert[0].params[2].ty, SigType::Func { optional: true, .. }));
        let parse = signatures("(t: text, format: lit numeric) → number?").unwrap();
        assert_eq!(parse[0].params[1].ty, SigType::Lit(Rc::from("numeric")));
        assert!(type_var(&plain_type("T").unwrap()).is_some());
        assert!(type_var(&plain_type("Point").unwrap()).is_none());
    }

    /// Every function, readout and request signature of the schema reads.
    #[test]
    fn every_schema_signature_reads() {
        let mut failures = Vec::new();
        for entry in schema::entries() {
            let Some(ty) = entry.ty else { continue };
            if is_signature(ty) && signatures(ty).is_none() {
                failures.push(format!("{}: {ty}", entry.path));
            }
            if let Some(p) = entry.payload
                && payload(entry.path, p).is_none()
            {
                failures.push(format!("{} payload: {p}", entry.path));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn reads_both_payload_forms() {
        let typed =
            payload("input.commit", "{ value: text, cause: enter | leave, changed: boolean }").unwrap();
        let named = payload("input.commit", "value cause changed").unwrap();
        assert_eq!(typed, named);
        let click = payload("interaction.pointer.click", "position(space) button").unwrap();
        assert!(matches!(click[0].1, PayloadField::Call(_)));
    }
}
