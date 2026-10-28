//! DTCG token files: the 2025.10 Format, Color and Resolver reports of the
//! Design Tokens Community Group (Final Community Group Reports, 28
//! October 2025), read with the core's own JSON (02 §8.10).
//!
//! This layer knows DTCG and nothing of Desen packages:
//!
//! - [`format`] reads a token file into a located tree of groups and
//!   tokens, determines each token's type as Format §5.2.2 says, follows
//!   `{a.b}` aliases and `$ref` pointers and decodes every value by its
//!   type (D4601–D4604).
//! - [`color`] holds the Color module: its fourteen color spaces, their
//!   ranges, `hex`, and the one reading into Desen's 8-bit sRGB `color`
//!   (D4603, D4607, D4610).
//! - [`resolver`] reads a resolver document into its sets, modifiers and
//!   resolution order, and validates the inputs of one resolution (D4605,
//!   D4611).
//!
//! - [`map`] is the one table between DTCG types and Desen collection
//!   types, read in both directions.
//! - [`import`] reads a Format file, or a Resolver and the files it names,
//!   against a destination package into ordinary general editor commands
//!   (D4606–D4609, D4611); the caller runs them as one atomic
//!   `run-commands`.
//! - [`export`] writes a package's collections as a Format file and, with
//!   a mode axis, a Resolver document, deterministically (D4612, D4613).
//!
//! Every function is pure: no file, network or clock. A file reference of
//! a resolver is only named here; the caller supplies the files.

pub mod color;
pub mod export;
pub mod format;
pub mod import;
pub mod map;
pub mod resolver;
mod shadow;

pub use export::{ExportError, ExportSink, ExportWork, Exported, export, export_controlled, export_with};
pub use import::{Imported, Source, Summary, import};

/// The font families of a package's files, in name order: each folder
/// under `assets/fonts/` (02 §7.5 item 1), and as `alias::name` each one
/// under a direct dependency's vendored `packages/<alias>/assets/fonts/`
/// (§6.2, §6.3); a transitive dependency's families are not visible. Names
/// are kept as written, so an import matches them exactly.
pub fn families<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    fn family(path: &str) -> Option<&str> {
        path.strip_prefix("assets/fonts/")?.split_once('/').map(|(family, _)| family)
    }
    let mut out: Vec<String> = paths
        .into_iter()
        .filter_map(|path| match path.strip_prefix("packages/") {
            Some(rest) => {
                let (alias, rest) = rest.split_once('/')?;
                family(rest).map(|name| format!("{alias}::{name}"))
            }
            None => family(path).map(str::to_string),
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use crate::base::json::{Span, line_column};
use crate::binding::Pointer;
use crate::binding::tree::{JsonKind, JsonNode};
use crate::diag::{Diagnostic, Location, Related, Severity, code_info};
use format::TokenType;

/// Not UTF-8, invalid JSON, or a member name repeated in one object.
pub const INVALID_JSON: &str = "D4601";
/// DTCG structure: a bad name, a token with children, an unknown `$`
/// property or `$type`, an undeterminable type, metadata of the wrong kind.
pub const STRUCTURE: &str = "D4602";
/// A value that does not match its type: shape, unit, range, a missing or
/// extra composite field, or a `run.desen` source that says something else
/// than its `$value`.
pub const VALUE: &str = "D4603";
/// A reference that is malformed, names nothing or a group, has the wrong
/// type or is circular, including `$extends`.
pub const REFERENCE: &str = "D4604";
/// An invalid resolver document or resolution input.
pub const RESOLVER: &str = "D4605";
/// Not a Desen collection, group, entry, axis or mode name (mapping).
pub const NAME: &str = "D4606";
/// A value Desen does not represent: rem, a color space other than sRGB, a
/// `none` component, a reference to a part of a value.
pub const UNREPRESENTED_VALUE: &str = "D4607";
/// A structure Desen does not represent (mapping).
pub const UNREPRESENTED_STRUCTURE: &str = "D4608";
/// A conflict with the destination package (mapping).
pub const CONFLICT: &str = "D4609";
/// Warning: a color rounded to 8 bits, or a `hex` that differs from it.
pub const ROUNDED: &str = "D4610";
/// Warning: information that is dropped, such as a single context.
pub const DROPPED: &str = "D4611";
/// An entry or collection with no DTCG form (export).
pub const NO_DTCG_FORM: &str = "D4612";
/// Warning: a collection skipped by an export of all collections.
pub const SKIPPED: &str = "D4613";

/// A refusal or warning of the codec, located in the JSON text it read.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    /// Other places of the same finding with a short message each, such as
    /// the other members of a reference cycle.
    pub related: Vec<(String, Span)>,
}

impl Finding {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Finding { code, message: message.into(), span, related: Vec::new() }
    }

    /// Whether the registry makes the code an error; a code it does not
    /// know is one.
    pub fn is_error(&self) -> bool {
        code_info(self.code).is_none_or(|info| matches!(info.severity, Severity::Error))
    }

    /// The diagnostic of this finding in `file`, whose text is `text`
    /// (10 §2.2: the DTCG path as given and a location from the spans).
    pub fn diagnostic(&self, text: &str, file: &str) -> Diagnostic {
        let mut d =
            Diagnostic::new(self.code, self.message.clone()).in_file(file).at(location(text, self.span));
        for (message, span) in &self.related {
            d = d.with_related(Related {
                message: message.clone(),
                file: file.to_string(),
                location: Some(location(text, *span)),
                identity: None,
            });
        }
        d
    }
}

fn location(text: &str, (start, end): Span) -> Location {
    let place = |offset: usize| {
        let (line, column) = line_column(text, offset);
        (u32::try_from(line).unwrap_or(u32::MAX), u32::try_from(column).unwrap_or(u32::MAX))
    };
    let ((line, column), (end_line, end_column)) = (place(start), place(end));
    Location { line, column, end_line, end_column }
}

/// A value and the byte range of its text.
#[derive(Debug, Clone, PartialEq)]
pub struct Located<T> {
    pub value: T,
    pub span: Span,
}

/// A reference in a token file (Format §7).
#[derive(Debug, Clone, PartialEq)]
pub enum Reference {
    /// `"{a.b.c}"`: the `$value` of the token at that path (§7.1.1). The
    /// last segment may be `$root`, a group's root token (§6.2).
    Alias { path: Vec<String>, span: Span },
    /// `{"$ref": "#/…"}`: the value at an RFC 6901 pointer into the same
    /// document, a whole token or a part of a value (§7.1.2, §7.3).
    Pointer { pointer: Pointer, span: Span },
}

impl Reference {
    pub fn span(&self) -> Span {
        match self {
            Reference::Alias { span, .. } | Reference::Pointer { span, .. } => *span,
        }
    }

    /// The reference as written: `{a.b}` or `#/a/b`.
    pub fn text(&self) -> String {
        match self {
            Reference::Alias { path, .. } => format!("{{{}}}", path.join(".")),
            Reference::Pointer { pointer, .. } => format!("#{}", pointer.text()),
        }
    }
}

/// A part of a value: written, or taken from elsewhere by a reference.
#[derive(Debug, Clone, PartialEq)]
pub enum Part<T> {
    Literal(T),
    Reference(Reference),
}

impl<T> Part<T> {
    pub fn literal(&self) -> Option<&T> {
        match self {
            Part::Literal(value) => Some(value),
            Part::Reference(_) => None,
        }
    }
}

/// What a reference inside a value must name; checked once the whole
/// document is read.
#[derive(Debug, Clone, Copy)]
pub enum Expect {
    /// A value of this type: a token of the type, or a part of a value that
    /// reads as one.
    Type(TokenType),
    /// One item of a list value: a token of the type whose value is a
    /// single object, never a list (Format §9.6: items are not flattened).
    Single(TokenType),
    /// A literal part, named for messages, and its check.
    Literal(&'static str, fn(&JsonNode) -> bool),
}

/// A reference found while decoding a value, with what it must name.
#[derive(Debug, Clone)]
pub struct Pending {
    pub reference: Reference,
    pub expect: Expect,
}

/// What decoding a value found besides the value: its findings and the
/// references still to check.
#[derive(Debug, Default)]
pub struct Decoded {
    pub findings: Vec<Finding>,
    pub pending: Vec<Pending>,
}

impl Decoded {
    pub(crate) fn refuse(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.findings.push(Finding::new(code, message, span));
    }
}

/// Reads one part of a value: a `$ref` object, a curly alias where `curly`
/// allows one (a whole value, a composite field or a list item; §7.3 keeps
/// property-level references to `$ref`), or else a literal by `literal`.
pub(crate) fn part<T>(
    node: &JsonNode,
    expect: Expect,
    curly: bool,
    out: &mut Decoded,
    literal: impl FnOnce(&JsonNode, &mut Decoded) -> Option<T>,
) -> Option<Part<T>> {
    if let Some(reference) = ref_object(node, out) {
        let reference = reference?;
        out.pending.push(Pending { reference: reference.clone(), expect });
        return Some(Part::Reference(reference));
    }
    if let JsonKind::String(text) = &node.kind {
        match alias_path(text) {
            Some(Ok(path)) if curly => {
                let reference = Reference::Alias { path, span: node.span };
                out.pending.push(Pending { reference: reference.clone(), expect });
                return Some(Part::Reference(reference));
            }
            Some(Ok(_)) => {
                out.refuse(
                    REFERENCE,
                    "A curly alias names a whole token; a part of a value is referenced with `$ref` (Format §7.3).",
                    node.span,
                );
                return None;
            }
            Some(Err(message)) if curly => {
                out.refuse(REFERENCE, message, node.span);
                return None;
            }
            _ => {}
        }
    }
    literal(node, out).map(Part::Literal)
}

/// A curly alias (Format §7.1.1, §7.4.4): `None` for a text that does not
/// start with `{`, `Some(Err(message))` for one that is not a whole alias,
/// and the path of segments split on `.` otherwise. A segment is a name:
/// not empty, without `{`, `}` or `.`, and starting with `$` only when it is
/// the last segment `$root` (§5.1.1, §6.2).
pub fn alias_path(text: &str) -> Option<Result<Vec<String>, String>> {
    let rest = text.strip_prefix('{')?;
    let Some(inner) = rest.strip_suffix('}') else {
        return Some(Err(format!("`{text}` is not an alias: an alias is the whole text `{{group.token}}`.")));
    };
    let segments: Vec<&str> = inner.split('.').collect();
    let last = segments.len().saturating_sub(1);
    for (index, segment) in segments.iter().enumerate() {
        let root = index == last && *segment == "$root";
        if segment.is_empty() || segment.contains(['{', '}']) || (segment.starts_with('$') && !root) {
            return Some(Err(format!("`{text}` is not an alias: `{segment}` is not a token or group name.")));
        }
    }
    Some(Ok(segments.into_iter().map(str::to_string).collect()))
}

/// The pointer of a `$ref` text: `#` and an RFC 6901 pointer, as a URI
/// fragment, so `%XX` escapes are decoded first (RFC 6901 §6). The Format
/// addresses only its own document (§7.4.1); any other text is an error
/// message.
pub fn ref_pointer(text: &str) -> Result<Pointer, String> {
    let Some(fragment) = text.strip_prefix('#') else {
        return Err(format!("`{text}` does not point into this document: a `$ref` is `#/…`."));
    };
    let decoded = percent_decode(fragment).ok_or_else(|| format!("`{text}` has an invalid `%` escape."))?;
    Pointer::parse(&decoded).ok_or_else(|| format!("`{text}` is not a JSON Pointer (RFC 6901)."))
}

fn percent_decode(text: &str) -> Option<String> {
    if !text.contains('%') {
        return Some(text.to_string());
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            // `from_str_radix` alone would take a sign: `%+1`.
            let hex = text.get(i + 1..i + 3).filter(|hex| hex.bytes().all(|c| c.is_ascii_hexdigit()))?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A `$ref` object inside a value: `None` when `node` is not an object with
/// `$ref`, `Some(None)` when it is one but malformed (the finding is in
/// `out`), else its reference. Inside a value it has no other member: the
/// Format gives `$ref` no siblings there.
pub(crate) fn ref_object(node: &JsonNode, out: &mut Decoded) -> Option<Option<Reference>> {
    let members = node.members()?;
    let member = members.iter().find(|m| m.name == "$ref")?;
    if members.len() > 1 {
        out.refuse(STRUCTURE, "A `$ref` object inside a value has no other member.", node.span);
        return Some(None);
    }
    let Some(text) = member.value.as_str() else {
        out.refuse(REFERENCE, "`$ref` is a text: `#/…`.", member.value.span);
        return Some(None);
    };
    match ref_pointer(text) {
        Ok(pointer) => Some(Some(Reference::Pointer { pointer, span: node.span })),
        Err(message) => {
            out.refuse(REFERENCE, message, member.value.span);
            Some(None)
        }
    }
}

/// D4601 for a name written twice in any object: which member a reader
/// takes is unknown. Meant to replace `binding/file.rs`'s D4501 walk as one
/// `JsonNode` method that takes the code.
pub(crate) fn repeated_names(node: &JsonNode, out: &mut Vec<Finding>) {
    match &node.kind {
        JsonKind::Object(members) => {
            let mut seen = BTreeSet::new();
            for member in members {
                if !seen.insert(member.name.as_str()) {
                    out.push(Finding::new(
                        INVALID_JSON,
                        format!("`{}` is written twice in this object.", member.name),
                        member.name_span,
                    ));
                }
                repeated_names(&member.value, out);
            }
        }
        JsonKind::Array(items) => items.iter().for_each(|item| repeated_names(item, out)),
        _ => {}
    }
}

#[cfg(test)]
pub(crate) mod legacy_export;
#[cfg(test)]
mod legacy_json;
