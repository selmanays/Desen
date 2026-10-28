//! The value candidates of a line (schema/00 §15.2–§15.4): the forms of
//! the entry's options facet that give constants, symbols and tokens, and
//! the free literal inputs its type allows. Each candidate is judged by
//! validity before it is offered.

use std::rc::Rc;

use super::tree::{self, parameters};
use super::{Editor, LineRef, Pick, Rejection};
use crate::check::PackageTypes;
use crate::schema::{self, Class, SchemaEntry};
use crate::syntax::document::{Package, Thing};
use crate::syntax::node::{DeclEntry, Node, UnaryOp, expr};
use crate::types::lower::{NameContext, lower, lower_param, lower_text};
use crate::types::{Type, TypeEnv};
use crate::value::Value;

/// The kind of a literal input offered by the general value builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InputKind {
    /// Text, written or made by a text model (schema/00 §15.2 `text`).
    Text,
    Number,
    Length,
    Duration,
    Angle,
    Color,
    Fraction,
    Symbol,
    Path,
    /// A name (08 §8.7): written or made by a text model.
    Name,
}

impl InputKind {
    /// The option's label; `<` cannot start a symbol or a key, so it never
    /// equals another option's label.
    pub fn label(self) -> String {
        format!("<{}>", self.name())
    }

    pub fn name(self) -> &'static str {
        match self {
            InputKind::Text => "text",
            InputKind::Number => "number",
            InputKind::Length => "length",
            InputKind::Duration => "duration",
            InputKind::Angle => "angle",
            InputKind::Color => "color",
            InputKind::Fraction => "fraction",
            InputKind::Symbol => "symbol",
            InputKind::Path => "path",
            InputKind::Name => "name",
        }
    }
}

/// A free input option: what may be typed, for which line.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub kind: InputKind,
    /// The key of the line the value is for; empty for a name.
    pub key: String,
    /// The line's value range in schema/00 §13.1 notation, when it has one.
    pub range: Option<&'static str>,
}

impl Input {
    /// Reads what was typed: the literal's value, or a name. Whether the
    /// value fits the line (its range, the name's uniqueness) is the
    /// command's validity (08 §8.4), which [`Editor::complete`] judges.
    pub(crate) fn read(&self, text: &str) -> Result<Pick, Rejection> {
        match self.kind {
            InputKind::Name => Ok(Pick::Name(text.to_string())),
            InputKind::Text => Ok(Pick::Value(Value::text(text))),
            kind => {
                let value = crate::syntax::parse_value(&self.key, text).map_err(|diagnostics| Rejection {
                    message: format!("`{text}` is not a {} literal.", kind.name()),
                    diagnostics,
                })?;
                if !fits(kind, &value) {
                    return Err(Rejection::new(format!("`{text}` is not a {} literal.", kind.name())));
                }
                Ok(Pick::Value(value))
            }
        }
    }
}

/// A value to judge: a single value, or a free input.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Candidate {
    Value(Value),
    Input(Input),
}

/// One form of an options facet, as far as a single choice can fill it.
#[derive(Debug, Clone, PartialEq)]
enum Form<'a> {
    Enum(Vec<&'a str>),
    EnumOf(&'a str),
    /// `enum` followed by prose: the members of the line's own type.
    EnumOfLine,
    Bool,
    Steps(Vec<&'a str>),
    Token {
        signed: bool,
    },
    Text,
    Symbols(&'a str),
    Templates,
    Slots,
    /// The modes of the axes the package's collections declare.
    Modes,
    /// A form that needs the value builder, or data this engine does not
    /// have (assets, locales): no single-choice candidate.
    Other,
}

/// The note that limits a form to a `templates/` root (schema/05
/// `structure.template`).
const TEMPLATE_ROOT_ONLY: &str = "offered only on a templates/ root";

/// The forms of an options column, in order (schema/00 §15.2): `;`
/// separates forms, ` or ` alternatives of one position; a trailing
/// parenthesized remark is a note, returned with its form. A part (`f: X`)
/// belongs to the form it follows and is built by the value builder.
fn forms(options: &str) -> Vec<(Form<'_>, Option<&str>)> {
    let mut out = Vec::new();
    for segment in options.split(';') {
        for alternative in segment.split(" or ") {
            let text = alternative.trim();
            let (text, note) = match text.find(" (") {
                Some(at) if text.ends_with(')') => {
                    (text.get(..at).unwrap_or(text).trim(), text.get(at + 2..text.len() - 1))
                }
                _ => (text, None),
            };
            out.push((form(text), note));
        }
    }
    out
}

fn list(text: &str) -> Vec<&str> {
    text.split(',').map(str::trim).filter(|s| !s.is_empty()).collect()
}

/// A symbol member's spelling: a NAME that starts with a lowercase ASCII
/// letter (02 §4.3). `enum Align` lists no member: `Align` is a type name.
fn member(text: &str) -> bool {
    crate::syntax::lexer::is_name(text) && text.starts_with(|c: char| c.is_ascii_lowercase())
}

fn form(text: &str) -> Form<'_> {
    let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
    let rest = rest.trim();
    match word {
        "enum" => match rest.strip_prefix("of ") {
            Some(ty) => Form::EnumOf(ty.trim()),
            None if !rest.is_empty() && list(rest).iter().all(|m| member(m)) => Form::Enum(list(rest)),
            None => Form::Other,
        },
        "enum:" => Form::EnumOfLine,
        "bool" if rest.is_empty() => Form::Bool,
        "steps" => Form::Steps(list(rest)),
        "token" if !rest.contains(':') => Form::Token { signed: rest.starts_with('±') },
        "text" if rest.is_empty() => Form::Text,
        "symbols" if !rest.is_empty() => Form::Symbols(rest),
        "templates" if rest.is_empty() => Form::Templates,
        "refs" if rest == "templates" => Form::Templates,
        "slots" if rest.is_empty() => Form::Slots,
        "refs" if rest == "slots" => Form::Slots,
        "modes" if rest.is_empty() => Form::Modes,
        _ => Form::Other,
    }
}

/// The symbol members of a type, in type order.
fn symbols(ty: &Type, env: &dyn TypeEnv, out: &mut Vec<Rc<str>>, depth: u32) {
    if depth > 32 {
        return;
    }
    match ty {
        Type::Symbols(members) => out.extend(members.iter().cloned()),
        Type::Union(members) => members.iter().for_each(|m| symbols(m, env, out, depth + 1)),
        Type::Optional(inner) => symbols(inner, env, out, depth + 1),
        Type::Named(name) => {
            if let Some(named) = env.named(name) {
                symbols(&named.definition, env, out, depth + 1);
            }
        }
        _ => {}
    }
}

/// The literal kinds a type accepts, in type order.
fn literal_kinds(ty: &Type, env: &dyn TypeEnv, out: &mut Vec<InputKind>, depth: u32) {
    if depth > 32 {
        return;
    }
    let kind = match ty {
        Type::Number => InputKind::Number,
        Type::Length => InputKind::Length,
        Type::Duration => InputKind::Duration,
        Type::Angle => InputKind::Angle,
        Type::Color => InputKind::Color,
        Type::Flex => InputKind::Fraction,
        Type::Symbol => InputKind::Symbol,
        Type::Path => InputKind::Path,
        Type::Union(members) => return members.iter().for_each(|m| literal_kinds(m, env, out, depth + 1)),
        Type::Optional(inner) => return literal_kinds(inner, env, out, depth + 1),
        Type::Named(name) => {
            if let Some(named) = env.named(name) {
                literal_kinds(&named.definition, env, out, depth + 1);
            }
            return;
        }
        _ => return,
    };
    if !out.contains(&kind) {
        out.push(kind);
    }
}

fn has_text(ty: &Type, env: &dyn TypeEnv, depth: u32) -> bool {
    depth <= 32
        && match ty {
            Type::Text => true,
            Type::Union(members) => members.iter().any(|m| has_text(m, env, depth + 1)),
            Type::Optional(inner) => has_text(inner, env, depth + 1),
            Type::Named(name) => env.named(name).is_some_and(|n| has_text(&n.definition, env, depth + 1)),
            _ => false,
        }
}

/// The tokens of a document, read once per revision (schema/00 §15.2
/// `token`, §15.4): each collection's lowered type, entries in written
/// order and the policy its scope gives. Candidates are prefiltered here by
/// type, scope, strictness and `var(c)`; validity then judges only those.
pub(crate) struct TokenIndex {
    /// By name.
    collections: Vec<Indexed>,
    types: PackageTypes,
}

impl std::fmt::Debug for TokenIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenIndex").field("collections", &self.collections.len()).finish()
    }
}

struct Indexed {
    name: Rc<str>,
    ty: Option<Type>,
    entries: Vec<Rc<str>>,
    /// Whether the scope is strict, and what it covers.
    scope: Option<(bool, std::collections::BTreeSet<&'static str>)>,
}

impl TokenIndex {
    pub(crate) fn new(document: &Package) -> Self {
        let types = crate::check::package_types(document);
        let collections = document
            .variables
            .values()
            .map(|c| {
                let ty = crate::check::tokens::collection_type(c);
                let scope = c.scope.as_ref().map(|scope| {
                    let covered = ty
                        .as_ref()
                        .map(|ty| crate::check::tokens::covered(scope, ty, &types))
                        .unwrap_or_default();
                    (scope.strict, covered)
                });
                Indexed {
                    name: Rc::from(c.name.as_str()),
                    ty,
                    entries: c.entries.iter().map(|e| Rc::from(e.name.as_str())).collect(),
                    scope,
                }
            })
            .collect();
        TokenIndex { collections, types }
    }

    fn tokens_of<'a>(&'a self, fits: impl Fn(&Indexed) -> bool + 'a) -> impl Iterator<Item = Value> + 'a {
        self.collections.iter().filter(move |c| fits(c)).flat_map(|c| {
            c.entries
                .iter()
                .map(move |e| expr(Node::Variable { collection: c.name.clone(), entry: e.clone() }))
        })
    }

    fn fits(&self, c: &Indexed, ty: Option<&Type>) -> bool {
        match (ty, &c.ty) {
            (Some(target), Some(source)) => crate::types::assignable(source, target, &self.types),
            (None, _) => true,
            _ => false,
        }
    }

    /// Whether strict collections cover the line keyed `key`: then only
    /// their tokens are valid there (02 §8.10).
    fn strict(&self, key: &str) -> bool {
        self.collections.iter().any(|c| {
            c.scope
                .as_ref()
                .is_some_and(|(strict, covered)| *strict && crate::check::tokens::covers_line(covered, key))
        })
    }

    /// The tokens a property line keyed `key` of type `ty` takes: of the
    /// collections whose type fits and that are unscoped or cover the
    /// line, and only of the strict ones when strict collections cover it.
    fn for_line(&self, key: &str, ty: Option<&Type>) -> Vec<Value> {
        let covers = |c: &Indexed| {
            c.scope.as_ref().is_some_and(|(_, covered)| crate::check::tokens::covers_line(covered, key))
        };
        let strict =
            self.collections.iter().any(|c| covers(c) && c.scope.as_ref().is_some_and(|(strict, _)| *strict));
        self.tokens_of(|c| {
            self.fits(c, ty)
                && if strict {
                    covers(c) && c.scope.as_ref().is_some_and(|(strict, _)| *strict)
                } else {
                    c.scope.is_none() || covers(c)
                }
        })
        .collect()
    }

    /// The tokens a parameter typed `ty` takes; a `var(c)` parameter only
    /// `c`'s.
    fn for_parameter(&self, ty: &Type, limit: Option<&str>) -> Vec<Value> {
        match limit {
            Some(name) => self.tokens_of(|c| &*c.name == name).collect(),
            None => self.tokens_of(|c| self.fits(c, Some(ty))).collect(),
        }
    }

    /// The tokens of the `text` type.
    fn text(&self) -> Vec<Value> {
        self.tokens_of(|c| c.ty == Some(Type::Text)).collect()
    }
}

/// Each line of every page in document order: pages by kind and name,
/// things in pre-order, arguments then properties.
fn lines(document: &Package) -> Vec<(&str, &Value)> {
    let mut out = Vec::new();
    for (_, tree) in document.source_trees() {
        for (id, _) in tree::preorder(tree) {
            let Some(thing) = tree.get(id) else { continue };
            out.extend(thing.arguments.iter().map(|(k, m)| (k.as_str(), &m.value)));
            out.extend(thing.properties.iter().map(|(k, m)| (k.as_str(), &m.value)));
        }
    }
    out
}

/// The texts in a value, outside interpolations.
fn texts_in(value: &Value, out: &mut Vec<Value>) {
    match value {
        Value::Text(_) => out.push(value.clone()),
        Value::List(items) => items.iter().for_each(|v| texts_in(v, out)),
        Value::Record(record) => record.iter().for_each(|(_, v)| texts_in(v, out)),
        Value::Expr(node) => {
            if !matches!(&**node, Node::Text { .. }) {
                crate::syntax::normal::for_each_child(node, &mut |v| texts_in(v, out));
            }
        }
        _ => {}
    }
}

fn push_unique(out: &mut Vec<Value>, value: Value) {
    if !out.contains(&value) {
        out.push(value);
    }
}

/// The texts already in the package: this key's first, then the others,
/// in document order, each once (schema/00 §15.2 `text`).
fn package_texts(document: &Package, key: &str) -> Vec<Value> {
    let all = lines(document);
    let mut out = Vec::new();
    for pass in [true, false] {
        for (k, value) in &all {
            if (*k == key) == pass {
                let mut found = Vec::new();
                texts_in(value, &mut found);
                found.into_iter().for_each(|t| push_unique(&mut out, t));
            }
        }
    }
    out
}

/// Whether a line keyed `key` gives its whole value to the leaf `path`:
/// the leaf's own line, or a shorthand group's or alias's line that covers
/// it (schema/00 §7.2).
fn gives(key: &str, path: &str) -> bool {
    key == path
        || schema::entry(key).is_some_and(|e| {
            matches!(e.class, Class::Group | Class::Alias)
                && e.shorthand.is_some()
                && e.composite.is_empty()
                && e.covers.contains(&path)
        })
}

/// The symbols already used as the value of `path`, written on its own
/// line or through a shorthand, and a new one (schema/00 §15.2 `symbols
/// p`).
fn used_symbols(document: &Package, path: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for (k, value) in lines(document) {
        if gives(k, path) && matches!(value, Value::Symbol(_)) {
            push_unique(&mut out, value.clone());
        }
    }
    let fresh = super::names::symbol_name(&out);
    out.push(Value::symbol(&fresh));
    out
}

/// The slots a fill thing can fill: the placeholder names in the template
/// of its parent instance, `default` left out (schema/00 §15.2 `slots`).
fn slots(document: &Package, line: &LineRef) -> Vec<Value> {
    let parent = line.thing.parent().and_then(|p| tree::thing(document, &p).cloned());
    let template = match parent.as_ref().and_then(|p| p.property("structure.instance")).map(|m| &m.value) {
        Some(Value::Symbol(name)) => document.template(name),
        _ => None,
    };
    let mut out = Vec::new();
    if let Some(tree) = template {
        for (id, _) in tree::preorder(tree) {
            let Some(thing) = tree.get(id) else { continue };
            for key in ["structure.slot", "structure.slot.placeholder"] {
                if let Some(Value::Symbol(name)) = thing.property(key).map(|m| &m.value)
                    && &**name != "default"
                {
                    push_unique(&mut out, Value::Symbol(name.clone()));
                }
            }
        }
    }
    out
}

/// The entry of a property key and the type its value has: a leaf's or mode
/// group's type, a group's or alias's shorthand type.
fn property_entry(key: &str) -> Option<(&'static SchemaEntry, Option<&'static str>)> {
    let entry = schema::entry(key)?;
    let ty = match entry.class {
        Class::Leaf | Class::ModeGroup => entry.ty,
        Class::Alias => entry.shorthand,
        Class::Group if entry.shorthand.is_some() => entry.shorthand,
        Class::Group if !entry.composite.is_empty() => None,
        _ => return None,
    };
    Some((entry, ty))
}

/// The instance's parameter an argument line names.
fn parameter(document: &Package, thing: &Thing, name: &str) -> Option<DeclEntry> {
    let Some(Value::Symbol(template)) = thing.property("structure.instance").map(|m| &m.value) else {
        return None;
    };
    let root = document.template(template)?.root()?;
    parameters(root).into_iter().find(|p| &*p.name == name)
}

fn property_type(document: &Package, line: &LineRef, ty: Option<&str>) -> Option<Type> {
    let screen_root = line.thing.is_root()
        && tree::tree(document, &line.thing).is_some_and(|tree| tree::role(tree, "screen"));
    if screen_root && let Some(ty) = crate::check::screen_size_type(&line.key) {
        return Some(ty);
    }
    ty.and_then(|ty| lower_text(ty, NameContext::Schema).ok())
}

/// The candidates of a line, in the order they are offered: the facet's
/// forms in order, then a free input for each literal kind of the line's
/// type, after the constants and tokens (08 §8.6 item 2).
pub(crate) fn candidates(editor: &Editor, line: &LineRef) -> Vec<Candidate> {
    document_candidates(editor.document(), &editor.tokens(), line, editor.context.axes())
}

pub(crate) fn document_candidates(
    document: &Package,
    index: &TokenIndex,
    line: &LineRef,
    vendored: &[(String, Vec<String>)],
) -> Vec<Candidate> {
    let Some(thing) = tree::thing(document, &line.thing) else { return Vec::new() };
    let env = PackageTypes::new();
    let mut out = Candidates::default();
    if line.is_argument() {
        let Some(declared) = parameter(document, thing, &line.key) else { return Vec::new() };
        let Some(param) = declared.ty.as_ref().and_then(|t| lower_param(t, NameContext::Package).ok()) else {
            return Vec::new();
        };
        // A `bind` argument is an lvalue: the value builder makes it.
        if param.bind {
            return Vec::new();
        }
        let limit = declared.ty.as_ref().and_then(crate::check::tokens::limit);
        let types = crate::check::package_types(document);
        argument_candidates(document, index, &line.key, &param.ty, limit, &types, &mut out);
        return out.0;
    }
    let Some((entry, ty)) = property_entry(&line.key) else { return Vec::new() };
    let ty = property_type(document, line, ty);
    let line_type = ty.clone().or_else(|| crate::check::plain_type(entry));
    let template_root = line.thing.is_root() && line.thing.page.kind == super::PageKind::Template;
    for (form, note) in forms(entry.options) {
        if note == Some(TEMPLATE_ROOT_ONLY) && !template_root {
            continue;
        }
        match form {
            Form::Enum(members) => out.values(
                members
                    .into_iter()
                    .filter(|member| {
                        ty.as_ref()
                            .is_none_or(|ty| crate::types::assignable(&Type::symbols([*member]), ty, &env))
                    })
                    .map(Value::symbol),
            ),
            Form::EnumOf(name) => {
                let mut found = Vec::new();
                if let Ok(t) = lower_text(name, NameContext::Schema) {
                    symbols(&t, &env, &mut found, 0);
                }
                out.values(found.into_iter().map(Value::Symbol));
            }
            Form::EnumOfLine => {
                let mut found = Vec::new();
                if let Some(t) = &ty {
                    symbols(t, &env, &mut found, 0);
                }
                out.values(found.into_iter().map(Value::Symbol));
            }
            Form::Bool => out.values([Value::Boolean(true), Value::Boolean(false)]),
            Form::Steps(items) => out.values(
                items.into_iter().filter_map(|i| crate::syntax::parse_expr(i).ok()).filter(Value::is_plain),
            ),
            Form::Token { signed } => {
                let all = index.for_line(&line.key, line_type.as_ref());
                out.values(all.iter().cloned());
                if signed {
                    out.values(
                        all.into_iter().map(|t| expr(Node::Unary { operator: UnaryOp::Minus, operand: t })),
                    );
                }
            }
            Form::Text => {
                out.input(Input { kind: InputKind::Text, key: line.key.clone(), range: entry.range });
                out.values(package_texts(document, &line.key));
                out.values(index.text());
            }
            Form::Symbols(path) => out.values(used_symbols(document, path)),
            Form::Templates => out.values(document.templates().map(|(name, _)| Value::symbol(name))),
            Form::Slots => out.values(slots(document, line)),
            Form::Modes => out.values(modes(document, thing, &line.key, vendored)),
            Form::Other => {}
        }
    }
    let mut kinds = Vec::new();
    if let Some(t) = &ty {
        literal_kinds(t, &env, &mut kinds, 0);
    }
    // Property facets own their named/catalog choices. The temporary free
    // property literals are the scalar kinds in 08 §8.6; generic symbol/path
    // grammar remains available to typed arguments and the partial builder.
    for kind in kinds.into_iter().filter(|kind| {
        matches!(
            kind,
            InputKind::Number
                | InputKind::Length
                | InputKind::Duration
                | InputKind::Angle
                | InputKind::Color
                | InputKind::Fraction
        )
    }) {
        out.input(Input { kind, key: line.key.clone(), range: entry.range });
    }
    out.0
}

/// Input metadata is a local type query, not a globally valid command
/// option. Tokens must still have the line's declared type.
pub(crate) fn controls(
    document: &Package,
    line: &LineRef,
    context: &crate::check::Context,
) -> Vec<Candidate> {
    let types = crate::check::package_types(document);
    let ty = if line.is_argument() {
        tree::thing(document, &line.thing)
            .and_then(|thing| parameter(document, thing, &line.key))
            .and_then(|param| param.ty)
            .and_then(|ty| lower_param(&ty, NameContext::Package).ok())
            .map(|param| param.ty)
    } else {
        property_entry(&line.key).and_then(|(_, ty)| property_type(document, line, ty))
    };
    let index = TokenIndex::new(document);
    // A literal is not valid on a line strict collections cover (D2210).
    let strict = !line.is_argument() && index.strict(&line.key);
    document_candidates(document, &index, line, context.axes())
        .into_iter()
        .filter(|candidate| match candidate {
            Candidate::Value(value) => {
                let (token, signed) = match value.as_node() {
                    Some(Node::Variable { .. }) => (value, false),
                    Some(Node::Unary { operator: UnaryOp::Minus, operand }) => (operand, true),
                    _ => return true,
                };
                let Some(Node::Variable { collection, .. }) = token.as_node() else { return true };
                let Some(source) = document
                    .variables
                    .get(&**collection)
                    .and_then(|c| lower(&c.ty, NameContext::Package).ok())
                else {
                    return false;
                };
                let mut kinds = Vec::new();
                literal_kinds(&source, &types, &mut kinds, 0);
                let numeric = !signed
                    || kinds.iter().any(|kind| {
                        matches!(
                            kind,
                            InputKind::Number
                                | InputKind::Length
                                | InputKind::Duration
                                | InputKind::Angle
                                | InputKind::Fraction
                        )
                    });
                numeric && ty.as_ref().is_some_and(|target| crate::types::assignable(&source, target, &types))
            }
            Candidate::Input(_) => !strict,
        })
        .collect()
}

/// The `modes` candidates of a line: for each axis the package's
/// collections declare, by name and in axis order, each of its modes set
/// in the line's literal map, or alone when the line has none (schema/04
/// `state.mode`). They are judged like any value.
fn modes(document: &Package, thing: &Thing, key: &str, vendored: &[(String, Vec<String>)]) -> Vec<Value> {
    let current = match thing.property(key).map(|member| &member.value) {
        Some(Value::Record(map)) => (**map).clone(),
        _ => crate::value::Record::new(),
    };
    let mut axes: Vec<(&str, Vec<&str>)> = Vec::new();
    for (name, values) in document
        .variables
        .values()
        .filter_map(|c| c.axis.as_ref())
        .map(|a| (a.name.as_str(), a.modes.as_slice()))
        .chain(vendored.iter().map(|(name, modes)| (name.as_str(), modes.as_slice())))
    {
        let at = match axes.iter().position(|(found, _)| *found == name) {
            Some(at) => at,
            None => {
                axes.push((name, Vec::new()));
                axes.len() - 1
            }
        };
        if let Some((_, modes)) = axes.get_mut(at) {
            for mode in values {
                if !modes.contains(&mode.as_str()) {
                    modes.push(mode);
                }
            }
        }
    }
    let mut out = Vec::new();
    for (name, modes) in axes {
        for mode in modes {
            let mut map = current.clone();
            map.insert(Rc::from(name), Value::symbol(mode));
            out.push(Value::record(map));
        }
    }
    out
}

/// Candidates in order, each once.
#[derive(Default)]
struct Candidates(Vec<Candidate>);

impl Candidates {
    fn values(&mut self, values: impl IntoIterator<Item = Value>) {
        for value in values {
            let candidate = Candidate::Value(value);
            if !self.0.contains(&candidate) {
                self.0.push(candidate);
            }
        }
    }

    fn input(&mut self, input: Input) {
        if !self.0.iter().any(|c| matches!(c, Candidate::Input(i) if i.kind == input.kind)) {
            self.0.push(Candidate::Input(input));
        }
    }
}

/// An instance argument's candidates, from its parameter's type (schema/00
/// §15.3): symbols and booleans, then tokens, then text, then literals.
fn argument_candidates(
    document: &Package,
    index: &TokenIndex,
    key: &str,
    ty: &Type,
    limit: Option<&str>,
    env: &dyn TypeEnv,
    out: &mut Candidates,
) {
    // A `var(c)` parameter takes the tokens of `c` only (05 §3.1).
    if limit.is_some() {
        out.values(index.for_parameter(ty, limit));
        return;
    }
    let mut found = Vec::new();
    symbols(ty, env, &mut found, 0);
    out.values(found.into_iter().map(Value::Symbol));
    if boolean(ty, env, 0) {
        out.values([Value::Boolean(true), Value::Boolean(false)]);
    }
    let mut kinds = Vec::new();
    literal_kinds(ty, env, &mut kinds, 0);
    if !kinds.is_empty() {
        out.values(index.for_parameter(ty, None));
    }
    if has_text(ty, env, 0) {
        out.input(Input { kind: InputKind::Text, key: key.to_string(), range: None });
        out.values(package_texts(document, key));
        out.values(index.text());
    }
    for kind in kinds {
        out.input(Input { kind, key: key.to_string(), range: None });
    }
}

fn boolean(ty: &Type, env: &dyn TypeEnv, depth: u32) -> bool {
    depth <= 32
        && match ty {
            Type::Boolean => true,
            Type::Union(members) => members.iter().any(|m| boolean(m, env, depth + 1)),
            Type::Optional(inner) => boolean(inner, env, depth + 1),
            Type::Named(name) => env.named(name).is_some_and(|n| boolean(&n.definition, env, depth + 1)),
            _ => false,
        }
}

/// Whether `value` is a literal of the input's kind.
fn fits(kind: InputKind, value: &Value) -> bool {
    // A bare NAME has the document representation of a symbol, even when
    // the native expected-path rule reads it as a one-segment ontology path.
    if let (InputKind::Path, Value::Symbol(name)) = (kind, value) {
        return schema::entry(name).is_some_and(|entry| entry.class != Class::Value);
    }
    matches!(
        (kind, value),
        (InputKind::Number, Value::Number(_))
            | (InputKind::Length, Value::Number(_) | Value::Length { .. })
            | (InputKind::Duration, Value::Duration(_))
            | (InputKind::Angle, Value::Angle(_))
            | (InputKind::Color, Value::Color(_))
            | (InputKind::Fraction, Value::Flex(_))
            | (InputKind::Text, Value::Text(_))
            | (InputKind::Symbol, Value::Symbol(_))
            | (InputKind::Path, Value::Path(_))
    )
}

/// Values a free input could take, tried in turn to tell whether some
/// value completes the line (08 §8.6 item 4): the line's default first.
pub(crate) fn samples(input: &Input) -> Vec<Value> {
    if input.kind == InputKind::Path {
        // A real native schema path witnesses only the input route. It is
        // never selected as the author's value or used as a fallback.
        return schema::entries()
            .iter()
            .filter(|entry| entry.class != Class::Value && entry.path.contains('.'))
            .find_map(|entry| {
                crate::syntax::parse_expr(entry.path).ok().filter(|value| fits(InputKind::Path, value))
            })
            .into_iter()
            .collect();
    }
    let default = schema::entry(&input.key)
        .and_then(|e| crate::syntax::parse_expr(e.default).ok())
        .filter(Value::is_plain);
    let texts: &[&str] = match input.kind {
        InputKind::Number => &["0", "1", "10", "100", "-1"],
        InputKind::Length => &["0", "1", "10", "100", "50%"],
        InputKind::Duration => &["0ms", "100ms", "1s"],
        InputKind::Angle => &["0deg", "90deg"],
        InputKind::Color => &["#000000", "#FFFFFF"],
        InputKind::Fraction => &["1fr", "2fr"],
        InputKind::Text => &["\"Text\"", "\"\""],
        InputKind::Symbol => &["member"],
        InputKind::Path | InputKind::Name => &[],
    };
    let mut out: Vec<Value> = Vec::new();
    for value in default.into_iter().chain(texts.iter().filter_map(|t| crate::syntax::parse_expr(t).ok())) {
        if fits(input.kind, &value) && !out.contains(&value) {
            out.push(value);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_enum_lists_symbol_members_only() {
        assert_eq!(forms("enum start, end"), [(Form::Enum(vec!["start", "end"]), None)]);
        assert_eq!(forms("enum of Align"), [(Form::EnumOf("Align"), None)]);
        assert_eq!(forms("enum Align"), [(Form::Other, None)]);
    }
}
