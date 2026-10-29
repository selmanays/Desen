//! The canonical printer (spec 08 §3–§4): spacing, parentheses, literal
//! text, shape-based line breaking and comments.
//!
//! The printer writes N(d). A node without a normal form (08 §5.2) makes the
//! whole print fail with `Unprintable`; callers then return no text.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use super::document::{
    Collection, Contract, DesignPage, File, FileNote, LineNote, Manifest, Member, MemberDecl, Note, Sample,
    ThingId, ThingTree, TokenMeta, TypeDecl, TypeFile,
};
use super::lexer::{self, MAX_NESTING, is_escaped, is_name, is_type_name, is_var_name};
use super::node::{BinaryOp, MatchSubject, NameOrHole, Node, UnaryOp};
use super::normal::{depth_exceeds, for_each_child, normalize_file, normalize_value};
use super::parser::expr::{ACTION_WORDS, GENERIC_TYPES, is_builtin_type};
use crate::value::{Color, Value};

/// A node that has no canonical text (08 §5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unprintable;

type Out = Result<(), Unprintable>;

/// The same existing authored placements predicate for printer and identity index.
pub(crate) fn has_placements(page: &DesignPage) -> bool {
    !page.placements.is_empty() || page.placements_note.is_some()
}

/// The native printer's topology and lexical identity guards. The structural
/// index reuses these without generating text or choosing another depth limit.
pub(crate) struct TreeVisit {
    seen: Vec<bool>,
}
impl TreeVisit {
    pub(crate) fn new(tree: &ThingTree) -> Self {
        Self { seen: vec![false; tree.things.len()] }
    }
    pub(crate) fn enter<'t>(
        &mut self,
        tree: &'t ThingTree,
        id: ThingId,
        depth: usize,
    ) -> Result<&'t super::document::Thing, Unprintable> {
        check(depth <= MAX_NESTING)?;
        let seen = self.seen.get_mut(id.0 as usize).ok_or(Unprintable)?;
        check(!*seen)?;
        *seen = true;
        let thing = tree.get(id).ok_or(Unprintable)?;
        check(is_name(&thing.name))?;
        check(depth == 0 || thing.file.is_none())?;
        Ok(thing)
    }
}

// Precedence levels of printed expressions, lowest first.
const P_COND: u8 = 0;
const P_OR: u8 = 1;
const P_AND: u8 = 2;
const P_NOT: u8 = 3;
const P_CMP: u8 = 4;
const P_COAL: u8 = 5;
const P_SUM: u8 = 6;
const P_PROD: u8 = 7;
const P_UNARY: u8 = 8;
const P_ATOM: u8 = 9;

/// Words that can never be a bare name in an expression (01 §4.2).
const RESERVED: [&str; 12] =
    ["true", "false", "none", "self", "parent", "event", "and", "or", "not", "in", "match", "var"];

/// Documents deeper than this are refused before normalizing them.
const RAW_DEPTH_LIMIT: usize = 256;

#[derive(Clone, Copy)]
struct Ctx {
    /// Every container stays on one line.
    single: bool,
    /// An action may stand here.
    item: bool,
    /// Inside an interpolation, where no text literal may appear.
    interpolation: bool,
}

impl Ctx {
    fn expr(self) -> Ctx {
        Ctx { item: false, ..self }
    }

    fn item(self) -> Ctx {
        Ctx { item: true, ..self }
    }
}

/// How a value's containers break (08 §4.5).
#[derive(Clone, Copy, Default)]
struct Shape {
    /// The depth of the deepest container (0 when there is none).
    depth: u32,
    /// Some container in the value breaks, outside one-line contexts.
    breaks: bool,
    /// The value is a container that breaks.
    own: bool,
}

/// An action item (08 §4.5 item 5.1).
fn is_action_item(value: &Value) -> bool {
    match value {
        Value::Symbol(name) => matches!(&**name, "prevent" | "stop" | "close"),
        Value::Expr(node) => match &**node {
            Node::Match { arms, .. } => arms.iter().any(|a| is_action_item(&a.value)),
            node => node.is_action(),
        },
        _ => false,
    }
}

fn join(shapes: impl Iterator<Item = Shape>) -> Shape {
    shapes.fold(Shape::default(), |a, b| Shape {
        depth: a.depth.max(b.depth),
        breaks: a.breaks || b.breaks,
        own: false,
    })
}

/// A container from the shapes of its elements and of its other parts.
fn container(count: usize, actions: usize, elements: Shape, others: Shape) -> Shape {
    let depth = 1 + elements.depth.max(others.depth);
    let own = count > 0 && (actions >= 2 || count > 4 || elements.breaks || depth > 2);
    Shape { depth, breaks: own || others.breaks, own }
}

fn shape(value: &Value) -> Shape {
    match value {
        Value::List(items) => container(
            items.len(),
            items.iter().filter(|i| is_action_item(i)).count(),
            join(items.iter().map(shape)),
            Shape::default(),
        ),
        Value::Record(record) => {
            container(record.len(), 0, join(record.iter().map(|(_, v)| shape(v))), Shape::default())
        }
        Value::Expr(node) => match &**node {
            Node::List { items } => container(
                items.len(),
                items.iter().filter(|i| is_action_item(i)).count(),
                join(items.iter().map(shape)),
                Shape::default(),
            ),
            Node::Record { entries } => {
                container(entries.len(), 0, join(entries.iter().map(|(_, v)| shape(v))), Shape::default())
            }
            Node::Declarations { entries } => container(
                entries.len(),
                0,
                join(entries.iter().filter_map(|e| e.value.as_ref()).map(shape)),
                Shape::default(),
            ),
            Node::EventDeclarations { entries } => {
                container(entries.len(), 0, Shape::default(), Shape::default())
            }
            Node::Match { subject, arms } => {
                let subject = match subject {
                    MatchSubject::Subject(s) => shape(s),
                    MatchSubject::Tuple(items) => join(items.iter().map(shape)),
                    MatchSubject::Guard => Shape::default(),
                };
                let arms_shape =
                    join(arms.iter().map(|a| join([shape(&a.pattern), shape(&a.value)].into_iter())));
                container(arms.len(), 0, arms_shape, subject)
            }
            // Interpolations are one-line contexts: their insides do not
            // shape the text around them (08 §4.5 item 3).
            Node::Text { .. } => Shape::default(),
            node if node.is_type() => Shape::default(),
            node => {
                let mut children = Vec::new();
                for_each_child(node, &mut |c| children.push(shape(c)));
                join(children.into_iter())
            }
        },
        _ => Shape::default(),
    }
}

/// True when this container itself is laid out broken.
fn container_breaks(value: &Value) -> bool {
    shape(value).own
}

// ---- Literal text (08 §4.4) ------------------------------------------------

/// The shortest decimal that reads back as `x`, without an exponent.
pub(crate) fn number_text(x: f64) -> Option<String> {
    if !x.is_finite() {
        return None;
    }
    Some(if x == 0.0 { "0".to_string() } else { format!("{x}") })
}

fn duration_text(ms: f64) -> Option<String> {
    if !ms.is_finite() {
        return None;
    }
    if ms == 0.0 {
        return Some("0ms".to_string());
    }
    for (unit, factor) in [("h", 3_600_000.0), ("min", 60_000.0), ("s", 1_000.0)] {
        let count = ms / factor;
        if count.fract() == 0.0 && count * factor == ms {
            return Some(format!("{}{unit}", number_text(count)?));
        }
    }
    Some(format!("{}ms", number_text(ms)?))
}

fn color_text(color: Color) -> String {
    if color.a == 255 {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", color.r, color.g, color.b, color.a)
    }
}

/// Escaping is emitted by the one native producer in bounded UTF-8 chunks.
/// The sink sees every byte before the destination allocates it.
const WRITE_CHUNK: usize = 1024;
fn escaped_chunks(text: &str, emit: &mut dyn FnMut(&str) -> Out) -> Out {
    let mut buffer = [0_u8; WRITE_CHUNK + 16];
    let mut used = 0;
    for c in text.chars() {
        let mut scalar = [0_u8; 4];
        let escaped;
        let part: &str = match c {
            '\\' => "\\\\",
            '"' => "\\\"",
            '{' => "\\{",
            '}' => "\\}",
            '\n' => "\\n",
            '\t' => "\\t",
            c if is_escaped(c) => {
                escaped = format!("\\u{{{:X}}}", c as u32);
                &escaped
            }
            c => c.encode_utf8(&mut scalar),
        };
        buffer[used..used + part.len()].copy_from_slice(part.as_bytes());
        used += part.len();
        if used >= WRITE_CHUNK {
            emit(std::str::from_utf8(&buffer[..used]).map_err(|_| Unprintable)?)?;
            used = 0;
        }
    }
    if used != 0 {
        emit(std::str::from_utf8(&buffer[..used]).map_err(|_| Unprintable)?)?;
    }
    Ok(())
}

fn is_dotted_names(text: &str) -> bool {
    text.split('.').all(is_name)
}

fn is_symbol_name(name: &str) -> bool {
    is_name(name) && !RESERVED.contains(&name)
}

fn is_path_text(path: &str) -> bool {
    let mut segments = path.split('.');
    let first_ok = segments.next().is_some_and(is_symbol_name);
    first_ok && path.contains('.') && path.split('.').all(is_name)
}

/// Two or more NAMEs joined by `.`: a scope path or a dotted group path.
fn is_scope_path(text: &str) -> bool {
    text.contains('.') && text.split('.').all(is_name)
}

// ---- The printer -------------------------------------------------------------

struct WriteControl<'a> {
    observe: &'a mut dyn FnMut(&str) -> bool,
    failed: bool,
}
type Control<'a> = Rc<RefCell<WriteControl<'a>>>;

struct Printer<'a> {
    out: String,
    control: Option<Control<'a>>,
    /// Indentation of the current physical line.
    line_indent: usize,
    /// The byte ranges of printed nodes, when a caller asked for them.
    spans: Option<Vec<Span>>,
    /// Whether each node is also marked over its whole text
    /// (`format_file_nodes`).
    whole: bool,
    merge_breaks: BTreeSet<usize>,
    span_entries: BTreeSet<usize>,
}

/// What a printed span belongs to; a node is named by its address in the
/// printed document (see `format_file_spans`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpanKind {
    /// A `Value`: an expression, a literal, a type or a whole line value.
    Value,
    /// The key or name of an argument, property or option line (`Member`).
    Key,
    /// The name of a `thing NAME` line (`Thing`).
    Thing,
    /// A workspace page declaration (`DesignPage`).
    Page,
    /// A page's placements line (`DesignPage`).
    Placements,
    /// One page position (`CanvasPlacement`).
    CanvasPlacement,
    /// An explicitly authored `structure.each` alias (`Rc<str>`).
    RepeatAlias,
    /// A declaration entry (`DeclEntry`).
    Entry,
    /// An `events.custom` entry (`EventDecl`).
    Event,
    /// The name of a `type` declaration (`TypeDecl`).
    TypeDecl,
    /// An optional native type key clause.
    TypeKey,
    /// A temporary record entry remapped to an actual page placement.
    RecordEntry,
    /// A field line of a type (`Field`).
    Field,
    /// The `package owner/name` line (`Manifest`).
    Manifest,
    /// A `uses` or `renames` line (`Section`).
    Section,
    /// A `uses` entry line (`Use`).
    Use,
    /// A `renames` line (`Rename`).
    Rename,
    /// A `data` or `action` member line (`MemberDecl`).
    MemberDecl,
    /// A member's parameter (`Param`).
    Param,
    /// The `variables` line (`Collection`).
    Collection,
    /// The `mode` line of a collection (`Axis`).
    Axis,
    /// A collection entry's line (`VarEntry`).
    VarEntry,
    /// A mode line of an entry (`ModeValue`).
    ModeValue,
    /// A collection's `scope` line (`Scope`).
    Scope,
    /// A collection's `group` line (`Group`).
    Group,
    /// The `sample` line (`Sample`).
    Sample,
}

/// A byte range of the canonical text and the node printed there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub kind: SpanKind,
    pub addr: usize,
    pub start: usize,
    pub end: usize,
}

/// The address that names `node` in a span.
pub fn span_addr<T>(node: &T) -> usize {
    node as *const T as usize
}

fn check(ok: bool) -> Out {
    if ok { Ok(()) } else { Err(Unprintable) }
}

impl<'a> Printer<'a> {
    fn new() -> Self {
        Printer {
            out: String::new(),
            control: None,
            line_indent: 0,
            spans: None,
            whole: false,
            merge_breaks: BTreeSet::new(),
            span_entries: BTreeSet::new(),
        }
    }

    /// A printer for a part that is printed apart and then copied in.
    fn probe(&self) -> Printer<'a> {
        Printer {
            out: String::new(),
            control: self.control.clone(),
            line_indent: self.line_indent,
            spans: self.spans.as_ref().map(|_| Vec::new()),
            whole: self.whole,
            merge_breaks: self.merge_breaks.clone(),
            span_entries: self.span_entries.clone(),
        }
    }

    /// Copies a probe's text and spans in at the current end.
    fn take_probe(&mut self, probe: Printer<'a>) -> Out {
        self.sink_ok()?;
        let base = self.out.len();
        if let (Some(spans), Some(found)) = (&mut self.spans, probe.spans) {
            spans.extend(found.into_iter().map(|s| Span { start: s.start + base, end: s.end + base, ..s }));
        }
        // Probe bytes were already observed before their first allocation.
        // They enter final output once; copying them cannot charge them again.
        self.out.push_str(&probe.out);
        self.line_indent = probe.line_indent;
        Ok(())
    }

    fn mark<T>(&mut self, kind: SpanKind, node: &T, start: usize) {
        let end = self.out.len();
        if let Some(spans) = &mut self.spans {
            spans.push(Span { kind, addr: span_addr(node), start, end });
        }
    }

    /// Marks where `node` starts: here, on the current line.
    fn mark_start<T>(&mut self, kind: SpanKind, node: &T) {
        let start = self.out.len();
        self.mark(kind, node, start);
    }

    /// Marks `node`'s whole text, from `begin` to here, for a caller that
    /// asked for whole nodes: its own `before` comments, its lines, value
    /// and sub-nodes, and its `end` comments.
    fn close<T>(&mut self, kind: SpanKind, node: &T, begin: usize) {
        self.close_at(kind, span_addr(node), begin);
    }

    fn close_at(&mut self, kind: SpanKind, addr: usize, begin: usize) {
        let end = self.out.len();
        if self.whole
            && let Some(spans) = &mut self.spans
        {
            spans.push(Span { kind, addr, start: begin, end });
        }
    }

    fn observing(observe: &'a mut dyn FnMut(&str) -> bool) -> Self {
        let mut printer = Self::new();
        printer.control = Some(Rc::new(RefCell::new(WriteControl { observe, failed: false })));
        printer
    }

    fn sink_ok(&self) -> Out {
        check(!self.control.as_ref().is_some_and(|control| control.borrow().failed))
    }

    fn emit(&mut self, mut text: &str) -> Out {
        self.sink_ok()?;
        while !text.is_empty() {
            let mut end = text.len().min(WRITE_CHUNK);
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            let (chunk, rest) = text.split_at(end);
            if let Some(control) = &self.control {
                let mut control = control.borrow_mut();
                if !(control.observe)(chunk) {
                    control.failed = true;
                    return Err(Unprintable);
                }
            }
            self.out.push_str(chunk);
            text = rest;
        }
        Ok(())
    }

    fn push(&mut self, text: &str) -> Out {
        self.emit(text)
    }

    fn literal(&mut self, text: &str) -> Out {
        self.emit("\"")?;
        escaped_chunks(text, &mut |chunk| self.emit(chunk))?;
        self.emit("\"")
    }

    fn variable(&mut self, name: &str) -> Out {
        check(is_var_name(name))?;
        self.push("$")?;
        self.push(name)
    }

    fn record_key(&mut self, key: &str, ctx: Ctx) -> Out {
        if is_dotted_names(key) {
            self.emit(key)
        } else if ctx.interpolation {
            Err(Unprintable)
        } else {
            self.literal(key)
        }
    }

    fn newline(&mut self, indent: usize) -> Out {
        self.push("\n")?;
        for _ in 0..indent {
            self.push(" ")?;
        }
        self.line_indent = indent;
        Ok(())
    }

    /// Writes `value` at a position that requires precedence `min`.
    fn value(&mut self, value: &Value, min: u8, ctx: Ctx) -> Out {
        self.sink_ok()?;
        let start = self.out.len();
        self.value_text(value, min, ctx)?;
        self.mark(SpanKind::Value, value, start);
        Ok(())
    }

    fn value_text(&mut self, value: &Value, min: u8, ctx: Ctx) -> Out {
        match value {
            Value::None => self.push("none")?,
            Value::Boolean(b) => self.push(if *b { "true" } else { "false" })?,
            Value::Number(x) => {
                let text = number_text(*x).ok_or(Unprintable)?;
                self.paren_open(*x < 0.0 && min > P_UNARY)?;
                self.push(&text)?;
                self.paren_close(*x < 0.0 && min > P_UNARY)?;
            }
            Value::Length { px, pct } => {
                let percent = number_text(*pct).ok_or(Unprintable)?;
                let precedence = if *px != 0.0 {
                    P_SUM
                } else if *pct < 0.0 {
                    P_UNARY
                } else {
                    P_ATOM
                };
                let wrap = precedence < min;
                self.paren_open(wrap)?;
                self.push(&percent)?;
                self.push("%")?;
                if *px != 0.0 {
                    let magnitude = number_text(px.abs()).ok_or(Unprintable)?;
                    self.push(if *px > 0.0 { " + " } else { " - " })?;
                    self.push(&magnitude)?;
                }
                self.paren_close(wrap)?;
            }
            Value::Flex(x) => self.signed(number_text(*x).map(|t| format!("{t}fr")), *x < 0.0, min)?,
            Value::Duration(x) => self.signed(duration_text(*x), *x < 0.0, min)?,
            Value::Angle(x) => self.signed(number_text(*x).map(|t| format!("{t}deg")), *x < 0.0, min)?,
            Value::Color(color) => self.push(&color_text(*color))?,
            Value::Text(text) => {
                check(!ctx.interpolation)?;
                self.literal(text)?;
            }
            Value::Symbol(name) => {
                check(is_symbol_name(name))?;
                self.push(name)?;
            }
            Value::Path(path) => {
                check(is_path_text(path))?;
                self.push(path)?;
            }
            Value::List(items) => self.list(items, ctx, container_breaks(value))?,
            Value::Record(record) => self.record(
                record.entries(),
                ctx,
                container_breaks(value) || self.merge_breaks.contains(&span_addr(value)),
            )?,
            Value::Expr(node) => self.node(value, node, min, ctx)?,
            // Runtime kinds have no literal form (08 §5.2 item 1).
            Value::Thing(_)
            | Value::Time(_)
            | Value::File(_)
            | Value::Image(_)
            | Value::Handle(_)
            | Value::Source(_)
            | Value::Asset(_) => {
                return Err(Unprintable);
            }
        }
        Ok(())
    }

    fn signed(&mut self, text: Option<String>, negative: bool, min: u8) -> Out {
        let text = text.ok_or(Unprintable)?;
        let wrap = negative && min > P_UNARY;
        self.paren_open(wrap)?;
        self.push(&text)?;
        self.paren_close(wrap)?;
        Ok(())
    }

    fn paren_open(&mut self, wrap: bool) -> Out {
        if wrap {
            self.push("(")?;
        }
        Ok(())
    }

    fn paren_close(&mut self, wrap: bool) -> Out {
        if wrap {
            self.push(")")?;
        }
        Ok(())
    }

    /// Writes elements on one line or broken, each through `element`.
    fn elements<T>(
        &mut self,
        open: &str,
        close: &str,
        items: &[T],
        broken: bool,
        spaced: bool,
        mut element: impl FnMut(&mut Self, &T) -> Out,
    ) -> Out {
        let broken = broken || items.iter().any(|item| self.merge_breaks.contains(&span_addr(item)));
        self.push(open)?;
        if items.is_empty() {
            self.push(close)?;
            return Ok(());
        }
        if broken {
            let base = self.line_indent;
            for item in items {
                self.newline(base + 2)?;
                element(self, item)?;
                self.push(",")?;
            }
            self.newline(base)?;
        } else {
            if spaced {
                self.push(" ")?;
            }
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    self.push(", ")?;
                }
                element(self, item)?;
            }
            if spaced {
                self.push(" ")?;
            }
        }
        self.push(close)?;
        Ok(())
    }

    fn list(&mut self, items: &[Value], ctx: Ctx, broken: bool) -> Out {
        let broken = broken && !ctx.single;
        self.elements("[", "]", items, broken, false, |p, item| p.item(item, ctx))
    }

    fn record(&mut self, entries: &[(Rc<str>, Value)], ctx: Ctx, broken: bool) -> Out {
        let broken = broken && !ctx.single;
        let mut keys: Vec<&str> = entries.iter().map(|(k, _)| &**k).collect();
        keys.sort_unstable();
        check(keys.windows(2).all(|w| w.first() != w.get(1)))?;
        self.elements("{", "}", entries, broken, true, |p, entry| {
            let (key, value) = entry;
            let begin = p.out.len();
            p.record_key(key, ctx)?;
            p.push(": ")?;
            p.value(value, P_COND, ctx.expr())?;
            if p.span_entries.contains(&span_addr(entry)) {
                p.mark(SpanKind::RecordEntry, entry, begin);
            }
            Ok(())
        })
    }

    /// Writes a value at an item position (01 §6.9 item 3).
    fn item(&mut self, value: &Value, ctx: Ctx) -> Out {
        if value.as_node().is_some_and(Node::is_action) {
            return self.value(value, P_COND, ctx.item());
        }
        // An expression that would read as an action gets parentheses (R3).
        let mut probe = self.probe();
        probe.value(value, P_COND, ctx.item())?;
        // The probe's text is reused, so each subtree is printed once.
        let wrap = reads_as_action(&probe.out);
        self.paren_open(wrap)?;
        self.take_probe(probe)?;
        self.paren_close(wrap)?;
        Ok(())
    }

    fn args(&mut self, args: &[Value], ctx: Ctx) -> Out {
        self.push("(")?;
        for (i, arg) in args.iter().enumerate() {
            if i > 0 {
                self.push(", ")?;
            }
            if let Some(Node::Lambda { params, body }) = arg.as_node() {
                let start = self.out.len();
                self.lambda(params, body, ctx)?;
                self.mark(SpanKind::Value, arg, start);
            } else {
                self.value(arg, P_COND, ctx.expr())?;
            }
        }
        self.push(")")?;
        Ok(())
    }

    fn lambda(&mut self, params: &[Rc<str>], body: &Value, ctx: Ctx) -> Out {
        match params {
            [one] => self.variable(one)?,
            [a, b] => {
                self.push("(")?;
                self.variable(a)?;
                self.push(", ")?;
                self.variable(b)?;
                self.push(")")?;
            }
            _ => return Err(Unprintable),
        }
        self.push(" -> ")?;
        self.value(body, P_COND, ctx.expr())
    }

    fn named_args(&mut self, args: &[(Rc<str>, Value)], ctx: Ctx) -> Out {
        let mut names: Vec<&str> = args.iter().map(|(k, _)| &**k).collect();
        names.sort_unstable();
        check(names.windows(2).all(|w| w.first() != w.get(1)))?;
        self.push("(")?;
        for (i, (name, value)) in args.iter().enumerate() {
            check(is_name(name))?;
            if i > 0 {
                self.push(", ")?;
            }
            self.push(name)?;
            self.push(": ")?;
            self.value(value, P_COND, ctx.expr())?;
        }
        self.push(")")?;
        Ok(())
    }

    /// A postfix target: bare names and literals that cannot take a postfix
    /// directly get parentheses.
    /// `next` is the postfix that follows: `.`, `(` or `[`.
    fn target(&mut self, target: &Value, next: char, ctx: Ctx) -> Out {
        let wrap = match target {
            Value::Symbol(_) | Value::Path(_) => true,
            // `1.x` would read as a number with a trailing dot.
            Value::Number(_) => next == '.',
            Value::Expr(node) => match **node {
                Node::Qualified { .. } => true,
                // Brackets right after `@name` are copy keys (01 §7.11).
                Node::Thing { .. } => next == '[',
                _ => false,
            },
            _ => false,
        };
        if wrap {
            self.push("(")?;
            self.value(target, P_COND, ctx.expr())?;
            self.push(")")?;
            return Ok(());
        }
        self.value(target, P_ATOM, ctx.expr())
    }

    fn thingref(&mut self, value: &Value, ctx: Ctx) -> Out {
        match value.as_node() {
            Some(Node::Thing { .. } | Node::ThingId { .. } | Node::SelfRef | Node::Parent | Node::Hole) => {
                self.value(value, P_ATOM, ctx.expr())
            }
            _ => Err(Unprintable),
        }
    }

    fn lvalue(&mut self, value: &Value, ctx: Ctx) -> Out {
        fn shaped(value: &Value, top: bool) -> bool {
            match value.as_node() {
                Some(Node::Var { .. }) => true,
                Some(Node::Hole) => top,
                Some(
                    Node::Member { target, .. } | Node::Index { target, .. } | Node::Select { target, .. },
                ) => shaped(target, false),
                _ => false,
            }
        }
        check(shaped(value, true))?;
        self.value(value, P_ATOM, ctx.expr())
    }

    fn name_or_hole(&mut self, name: &NameOrHole, var: bool) -> Out {
        match name {
            NameOrHole::Hole => self.push("?")?,
            NameOrHole::Name(n) if var => self.variable(n)?,
            NameOrHole::Name(n) => {
                check(is_name(n))?;
                self.push(n)?;
            }
        }
        Ok(())
    }

    fn record_operand(&mut self, value: &Option<Value>, ctx: Ctx) -> Out {
        match value {
            None => Ok(()),
            Some(v) if matches!(v, Value::Record(_)) || matches!(v.as_node(), Some(Node::Record { .. })) => {
                self.push(" ")?;
                self.value(v, P_ATOM, ctx.expr())
            }
            Some(_) => Err(Unprintable),
        }
    }

    fn node(&mut self, value: &Value, node: &Node, min: u8, ctx: Ctx) -> Out {
        if node.is_action() && !ctx.item {
            return Err(Unprintable);
        }
        let e = ctx.expr();
        match node {
            Node::Var { name } => self.variable(name)?,
            Node::Thing { name, keys } => {
                check(is_name(name))?;
                self.push("@")?;
                self.push(name)?;
                for key in keys {
                    self.push("[")?;
                    self.value(key, P_COND, e)?;
                    self.push("]")?;
                }
            }
            Node::ThingId { id } => {
                self.push("@{")?;
                self.value(id, P_COND, e)?;
                self.push("}")?;
            }
            Node::SelfRef => self.push("self")?,
            Node::Parent => self.push("parent")?,
            Node::Event => self.push("event")?,
            Node::Variable { collection, entry } => {
                check(is_name(collection) && crate::syntax::lexer::is_entry_path(entry))?;
                self.push("var(")?;
                self.push(collection)?;
                self.push(".")?;
                self.push(entry)?;
                self.push(")")?;
            }
            Node::VariablePart { variable, path } => {
                let Some(Node::Variable { collection, entry }) = variable.as_node() else {
                    return Err(Unprintable);
                };
                check(
                    is_name(collection)
                        && crate::syntax::lexer::is_entry_path(entry)
                        && crate::syntax::node::variable_path(path),
                )?;
                self.push("var(")?;
                self.push(collection)?;
                self.push(".")?;
                self.push(entry)?;
                self.push(", ")?;
                self.value(path, P_COND, e)?;
                self.push(")")?;
            }
            Node::Qualified { package, name } => {
                check(is_symbol_name(package) && is_name(name))?;
                self.push(package)?;
                self.push("::")?;
                self.push(name)?;
            }
            Node::Call { function, args } => {
                check(is_symbol_name(function))?;
                self.push(function)?;
                self.args(args, ctx)?;
            }
            Node::Member { target, name } => {
                check(is_name(name))?;
                self.target(target, '.', ctx)?;
                self.push(".")?;
                self.push(name)?;
            }
            Node::StateOf { target, name } => {
                self.target(target, '.', ctx)?;
                self.push(".")?;
                self.variable(name)?;
            }
            Node::Apply { target, args } => {
                check(!args.iter().any(|a| matches!(a.as_node(), Some(Node::Lambda { .. }))))?;
                self.target(target, '(', ctx)?;
                self.args(args, ctx)?;
            }
            Node::Index { target, index } => {
                self.target(target, '[', ctx)?;
                self.push("[")?;
                self.value(index, P_COND, e)?;
                self.push("]")?;
            }
            Node::Select { target, field, value: v, tree } => {
                check(is_name(field))?;
                self.target(target, '[', ctx)?;
                self.push(if *tree { "[tree " } else { "[" })?;
                self.push(field)?;
                self.push(": ")?;
                self.value(v, P_COND, e)?;
                self.push("]")?;
            }
            Node::Unary { operator: UnaryOp::Minus, operand } => {
                let wrap = min > P_UNARY;
                self.paren_open(wrap)?;
                self.push("-")?;
                self.value(operand, P_UNARY, e)?;
                self.paren_close(wrap)?;
            }
            Node::Unary { operator: UnaryOp::Not, operand } => {
                let wrap = min > P_NOT;
                self.paren_open(wrap)?;
                self.push("not ")?;
                self.value(operand, P_NOT, e)?;
                self.paren_close(wrap)?;
            }
            Node::Binary { operator, left, right } => self.binary(*operator, left, right, min, e)?,
            Node::Cond { test, then, otherwise } => {
                let wrap = min > P_COND;
                self.paren_open(wrap)?;
                self.value(test, P_OR, e)?;
                self.push(" ? ")?;
                self.value(then, P_COND, e)?;
                self.push(" : ")?;
                self.value(otherwise, P_COND, e)?;
                self.paren_close(wrap)?;
            }
            Node::Match { subject, arms } => self.match_node(value, subject, arms, ctx)?,
            Node::List { items } => self.list(items, ctx, container_breaks(value))?,
            Node::Record { entries } => self.record(entries, ctx, container_breaks(value))?,
            Node::Text { parts } => {
                check(!ctx.interpolation)?;
                self.push("\"")?;
                for part in parts {
                    match part {
                        Value::Text(text) => escaped_chunks(text, &mut |chunk| self.emit(chunk))?,
                        other => {
                            self.push("{")?;
                            self.value(
                                other,
                                P_COND,
                                Ctx { single: true, item: false, interpolation: true },
                            )?;
                            self.push("}")?;
                        }
                    }
                }
                self.push("\"")?;
            }
            Node::Lambda { .. }
            | Node::MemberCall { .. }
            | Node::Declarations { .. }
            | Node::EventDeclarations { .. }
            | Node::Repeat { .. } => return Err(Unprintable),
            Node::Wild | Node::Alt { .. } | Node::Tuple { .. } | Node::TypeTest { .. } => {
                return Err(Unprintable);
            }
            Node::Hole => self.push("?")?,
            Node::Set { target, value: v } => {
                self.push("set ")?;
                self.lvalue(target, ctx)?;
                self.push(" = ")?;
                self.item(v, ctx)?;
            }
            Node::Let { name, value: v } => {
                self.push("let ")?;
                self.variable(name)?;
                self.push(" = ")?;
                self.item(v, ctx)?;
            }
            Node::Toggle { target, item } => {
                self.push("toggle ")?;
                if let Some(item) = item {
                    check(!item.is_none())?;
                    self.value(item, P_SUM, e)?;
                    self.push(" in ")?;
                }
                self.lvalue(target, ctx)?;
            }
            Node::Increment { target, by } => {
                self.push("increment ")?;
                self.lvalue(target, ctx)?;
                self.optional_operand(" by ", by, e)?;
            }
            Node::Add { value: v, target, at } => {
                self.push("add ")?;
                self.value(v, P_COND, e)?;
                self.push(" to ")?;
                self.lvalue(target, ctx)?;
                self.optional_operand(" at ", at, e)?;
            }
            Node::Remove { value: v, target } => {
                self.push("remove ")?;
                self.value(v, P_COND, e)?;
                self.push(" from ")?;
                self.lvalue(target, ctx)?;
            }
            Node::Show { thing } => {
                self.push("show ")?;
                self.thingref(thing, ctx)?;
            }
            Node::Hide { thing } => {
                self.push("hide ")?;
                self.thingref(thing, ctx)?;
            }
            Node::Focus { thing } => {
                self.push("focus ")?;
                if thing.is_none() {
                    self.push("none")?;
                } else {
                    self.thingref(thing, ctx)?;
                }
            }
            Node::Scroll { thing, to, animated } => {
                self.push("scroll ")?;
                self.thingref(thing, ctx)?;
                self.push(" to ")?;
                self.value(to, P_COND, e)?;
                if *animated {
                    self.push(" animated")?;
                }
            }
            Node::Navigate { screen, arguments, replace, back } => {
                self.push("navigate ")?;
                match (screen, back) {
                    (None, true) => {
                        check(arguments.is_none() && !replace)?;
                        self.push("back")?;
                    }
                    (Some(NameOrHole::Hole), false) => {
                        check(arguments.is_none() && !replace)?;
                        self.push("?")?;
                    }
                    (Some(NameOrHole::Name(name)), false) => {
                        check(is_name(name) && &**name != "back")?;
                        self.push(name)?;
                        self.record_operand(arguments, ctx)?;
                        if *replace {
                            self.push(" replace")?;
                        }
                    }
                    _ => return Err(Unprintable),
                }
            }
            Node::Open { url, target, arguments } => {
                self.push("open ")?;
                if *url {
                    check(arguments.is_none())?;
                    self.push("url ")?;
                    self.value(target, P_COND, e)?;
                } else {
                    match target {
                        Value::Text(name) if is_name(name) && !matches!(&**name, "url") => {
                            self.push(name)?;
                            self.record_operand(arguments, ctx)?;
                        }
                        v if matches!(v.as_node(), Some(Node::Hole)) && arguments.is_none() => {
                            self.push("?")?
                        }
                        _ => return Err(Unprintable),
                    }
                }
            }
            Node::Copy { value: v } => {
                self.push("copy ")?;
                self.value(v, P_COND, e)?;
            }
            Node::Invoke { target, arguments } => {
                self.push("invoke ")?;
                match target {
                    NameOrHole::Hole => {
                        check(arguments.is_empty())?;
                        self.push("?")?;
                    }
                    NameOrHole::Name(name) => {
                        check(is_dotted_names(name))?;
                        self.push(name)?;
                        self.named_args(arguments, ctx)?;
                    }
                }
            }
            Node::Cancel { handle } => {
                self.push("cancel ")?;
                self.value(handle, P_COND, e)?;
            }
            Node::Reload { source } => {
                self.push("reload ")?;
                self.name_or_hole(source, true)?;
            }
            Node::Emit { event, payload } => {
                self.push("emit ")?;
                self.name_or_hole(event, false)?;
                self.record_operand(payload, ctx)?;
            }
            Node::Undo { state } => {
                self.push("undo ")?;
                self.name_or_hole(state, true)?;
            }
            Node::Redo { state } => {
                self.push("redo ")?;
                self.name_or_hole(state, true)?;
            }
            Node::ClearHistory { state } => {
                self.push("clear-history ")?;
                self.name_or_hole(state, true)?;
            }
            Node::GroupHistory { state, key } => {
                self.push("group-history ")?;
                self.name_or_hole(state, true)?;
                self.push(" by ")?;
                self.value(key, P_COND, e)?;
            }
            Node::If { test, then, otherwise } => {
                self.push("if ")?;
                self.value(test, P_COND, e)?;
                self.push(" then ")?;
                self.item(then, ctx)?;
                if let Some(otherwise) = otherwise {
                    check(!otherwise.is_none())?;
                    self.push(" else ")?;
                    self.item(otherwise, ctx)?;
                }
            }
            Node::Each { source, item, index, body } => {
                self.push("each ")?;
                self.value(source, P_COND, e)?;
                self.push(" as ")?;
                self.variable(item)?;
                if let Some(index) = index {
                    self.push(", ")?;
                    self.variable(index)?;
                }
                self.push(" do ")?;
                self.item(body, ctx)?;
            }
            Node::Timer { op, delay, body } => {
                self.push(op.text())?;
                self.push(" ")?;
                self.value(delay, P_COND, e)?;
                self.push(" do ")?;
                self.item(body, ctx)?;
            }
            node if node.is_type() => self.type_node(value)?,
            _ => return Err(Unprintable),
        }
        Ok(())
    }

    fn optional_operand(&mut self, connector: &str, operand: &Option<Value>, ctx: Ctx) -> Out {
        if let Some(v) = operand {
            check(!v.is_none())?;
            self.push(connector)?;
            self.value(v, P_COND, ctx)?;
        }
        Ok(())
    }

    fn binary(&mut self, op: BinaryOp, left: &Value, right: &Value, min: u8, ctx: Ctx) -> Out {
        let (prec, left_min, right_min) = match op {
            BinaryOp::Or => (P_OR, P_OR, P_AND),
            BinaryOp::And => (P_AND, P_AND, P_NOT),
            // A `??` operand of a comparison takes parentheses (08 §4.3).
            op if op.is_comparison() => (P_CMP, P_SUM, P_SUM),
            BinaryOp::Coalesce => (P_COAL, P_SUM, P_COAL),
            BinaryOp::Add | BinaryOp::Sub => (P_SUM, P_SUM, P_PROD),
            _ => (P_PROD, P_PROD, P_UNARY),
        };
        let wrap = prec < min;
        self.paren_open(wrap)?;
        self.value(left, left_min, ctx)?;
        self.push(" ")?;
        self.push(op.text())?;
        self.push(" ")?;
        self.value(right, right_min, ctx)?;
        self.paren_close(wrap)?;
        Ok(())
    }

    fn match_node(
        &mut self,
        value: &Value,
        subject: &MatchSubject,
        arms: &[super::node::MatchArm],
        ctx: Ctx,
    ) -> Out {
        let e = ctx.expr();
        self.push("match ")?;
        let guard = matches!(subject, MatchSubject::Guard);
        match subject {
            MatchSubject::Subject(s) => {
                let mut probe = self.probe();
                probe.value(s, P_COAL, e)?;
                let wrap = probe.out.starts_with('{');
                self.paren_open(wrap)?;
                self.take_probe(probe)?;
                self.paren_close(wrap)?;
                self.push(" ")?;
            }
            MatchSubject::Tuple(items) => {
                check(items.len() >= 2)?;
                self.push("(")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.push(", ")?;
                    }
                    self.value(item, P_COND, e)?;
                }
                self.push(") ")?;
            }
            MatchSubject::Guard => {}
        }
        let broken = container_breaks(value) && !ctx.single;
        self.elements("{", "}", arms, broken, true, |p, arm| {
            if guard {
                match &arm.pattern {
                    Value::Expr(node) if matches!(**node, Node::Wild) => p.push("_")?,
                    Value::Symbol(name) if &**name == "_" => p.push("(_)")?,
                    pattern => p.value(pattern, P_OR, e)?,
                }
            } else {
                p.pattern(&arm.pattern)?;
            }
            p.push(": ")?;
            p.item(&arm.value, ctx)
        })
    }

    fn pattern(&mut self, pattern: &Value) -> Out {
        self.sink_ok()?;
        match pattern {
            Value::Symbol(name) => {
                check(
                    is_symbol_name(name)
                        && name.starts_with(|c: char| !c.is_ascii_uppercase())
                        && !is_builtin_type(name)
                        && &**name != "_",
                )?;
                self.push(name)?;
            }
            Value::List(_) | Value::Record(_) => return Err(Unprintable),
            Value::Expr(node) => match &**node {
                Node::Wild => self.push("_")?,
                Node::Hole => self.push("?")?,
                Node::Alt { options } => {
                    check(options.len() >= 2)?;
                    for (i, option) in options.iter().enumerate() {
                        check(!matches!(option.as_node(), Some(Node::Alt { .. })))?;
                        if i > 0 {
                            self.push(" | ")?;
                        }
                        self.pattern(option)?;
                    }
                }
                Node::Tuple { items } => {
                    check(items.len() >= 2)?;
                    self.push("(")?;
                    for (i, item) in items.iter().enumerate() {
                        if i > 0 {
                            self.push(", ")?;
                        }
                        self.pattern(item)?;
                    }
                    self.push(")")?;
                }
                Node::TypeTest { ty } => match ty.as_node() {
                    Some(Node::TBuiltin { name, args }) if args.is_empty() && &**name != "none" => {
                        check(is_builtin_type(name))?;
                        self.push(name)?;
                    }
                    Some(Node::TNamed { .. }) => self.type_node(ty)?,
                    _ => return Err(Unprintable),
                },
                Node::Qualified { name, .. } if !is_type_name(name) => {
                    self.value(pattern, P_ATOM, Ctx { single: true, item: false, interpolation: false })?;
                }
                _ => return Err(Unprintable),
            },
            Value::Path(path) => {
                check(is_path_text(path))?;
                self.push(path)?;
            }
            Value::Length { px, .. } if *px != 0.0 => return Err(Unprintable),
            literal => {
                self.value(literal, P_UNARY, Ctx { single: true, item: false, interpolation: false })?
            }
        }
        Ok(())
    }

    fn type_node(&mut self, ty: &Value) -> Out {
        self.sink_ok()?;
        let start = self.out.len();
        self.type_text(ty)?;
        self.mark(SpanKind::Value, ty, start);
        Ok(())
    }

    fn type_text(&mut self, ty: &Value) -> Out {
        let Some(node) = ty.as_node() else {
            return Err(Unprintable);
        };
        match node {
            Node::Hole => self.push("?")?,
            Node::TBuiltin { name, args } => {
                check(is_builtin_type(name))?;
                self.push(name)?;
                if GENERIC_TYPES.contains(&&**name) {
                    check(!args.is_empty())?;
                }
                if !args.is_empty() {
                    self.push("<")?;
                    for (i, arg) in args.iter().enumerate() {
                        if i > 0 {
                            self.push(", ")?;
                        }
                        self.union_member_or_union(arg)?;
                    }
                    self.push(">")?;
                }
            }
            Node::TNamed { package, name } => {
                check(is_type_name(name))?;
                if let Some(package) = package {
                    check(is_symbol_name(package))?;
                    self.push(package)?;
                    self.push("::")?;
                }
                self.push(name)?;
            }
            Node::TSymbol { name } => {
                check(is_name(name) && !is_type_name(name) && !is_builtin_type(name) && &**name != "bind")?;
                self.push(name)?;
            }
            Node::TToken { collection } => {
                check(is_name(collection))?;
                self.push("var(")?;
                self.push(collection)?;
                self.push(")")?;
            }
            Node::TRecord { fields } => {
                let mut names: Vec<&str> = fields.iter().map(|(k, _)| &**k).collect();
                names.sort_unstable();
                check(names.windows(2).all(|w| w.first() != w.get(1)))?;
                if fields.is_empty() {
                    self.push("{}")?;
                } else {
                    self.push("{ ")?;
                    for (i, (name, field)) in fields.iter().enumerate() {
                        check(is_name(name))?;
                        if i > 0 {
                            self.push(", ")?;
                        }
                        self.push(name)?;
                        self.push(": ")?;
                        self.union_member_or_union(field)?;
                    }
                    self.push(" }")?;
                }
            }
            Node::TUnion { members } => {
                check(members.len() >= 2)?;
                for (i, member) in members.iter().enumerate() {
                    check(!matches!(
                        member.as_node(),
                        Some(Node::TUnion { .. } | Node::TOptional { .. } | Node::TBind { .. })
                    ))?;
                    if i > 0 {
                        self.push(" | ")?;
                    }
                    self.type_node(member)?;
                }
            }
            Node::TOptional { ty: inner } => {
                match inner.as_node() {
                    Some(Node::TUnion { .. } | Node::Hole) => {
                        self.push("(")?;
                        self.type_node(inner)?;
                        self.push(")")?;
                    }
                    Some(Node::TOptional { .. } | Node::TBind { .. }) => return Err(Unprintable),
                    _ => self.type_node(inner)?,
                }
                self.push("?")?;
            }
            Node::TBind { .. } => return Err(Unprintable),
            _ => return Err(Unprintable),
        }
        Ok(())
    }

    fn union_member_or_union(&mut self, ty: &Value) -> Out {
        check(!matches!(ty.as_node(), Some(Node::TBind { .. })))?;
        self.type_node(ty)
    }

    /// A parameter type: `bind` only at its head (01 §6.11).
    fn param_type(&mut self, ty: &Value) -> Out {
        if let Some(Node::TBind { ty: inner }) = ty.as_node() {
            self.push("bind ")?;
            return self.union_member_or_union(inner);
        }
        self.type_node(ty)
    }

    /// The whole value of a property, argument, option or entry line.
    fn line_value(&mut self, key: Option<&str>, value: &Value, ctx: Ctx) -> Out {
        let path = key.map(|k| k.split('(').next().unwrap_or(k));
        match (path, value.as_node()) {
            (Some("data.binding"), Some(Node::Declarations { entries })) => {
                self.declarations(value, entries, true, ctx)
            }
            (Some("data.binding"), _) => match value {
                Value::Record(record) if record.is_empty() => {
                    self.push("{}")?;
                    Ok(())
                }
                _ => Err(Unprintable),
            },
            (Some("events.custom"), Some(Node::EventDeclarations { entries })) => {
                let broken = container_breaks(value) && !ctx.single;
                let mut names: Vec<&str> = entries.iter().map(|e| &*e.name).collect();
                names.sort_unstable();
                check(names.windows(2).all(|w| w.first() != w.get(1)))?;
                self.elements("[", "]", entries, broken, false, |p, entry| {
                    check(is_name(&entry.name))?;
                    let start = p.out.len();
                    p.push(&entry.name)?;
                    if let Some(payload) = &entry.payload {
                        p.push(": ")?;
                        p.type_node(payload)?;
                    }
                    p.mark(SpanKind::Event, entry, start);
                    Ok(())
                })
            }
            (Some("events.custom"), _) => match value {
                Value::List(items) if items.is_empty() => {
                    self.push("[]")?;
                    Ok(())
                }
                _ => Err(Unprintable),
            },
            (Some("structure.each"), Some(Node::Repeat { source, item, index, key })) => {
                self.value(source, P_COND, ctx.expr())?;
                match (item, index) {
                    (Some(item), index) => {
                        self.push(" as ")?;
                        let start = self.out.len();
                        self.variable(item)?;
                        self.mark(SpanKind::RepeatAlias, item, start);
                        if let Some(index) = index {
                            self.push(", ")?;
                            let start = self.out.len();
                            self.variable(index)?;
                            self.mark(SpanKind::RepeatAlias, index, start);
                        }
                    }
                    (None, None) => {}
                    (None, Some(_)) => return Err(Unprintable),
                }
                if let Some(key) = key {
                    check(!key.is_none())?;
                    self.push(" key ")?;
                    self.value(key, P_COND, ctx.expr())?;
                }
                Ok(())
            }
            (Some("structure.each"), _) => Err(Unprintable),
            (Some(path), Some(Node::Declarations { entries })) if path.contains('.') => {
                self.declarations(value, entries, false, ctx)
            }
            _ => self.item(value, ctx),
        }
    }

    fn declarations(
        &mut self,
        value: &Value,
        entries: &[super::node::DeclEntry],
        binding: bool,
        ctx: Ctx,
    ) -> Out {
        check(!entries.is_empty())?;
        let mut names: Vec<&str> = entries.iter().map(|e| &*e.name).collect();
        names.sort_unstable();
        check(names.windows(2).all(|w| w.first() != w.get(1)))?;
        let broken = container_breaks(value) && !ctx.single;
        self.elements("{", "}", entries, broken, true, |p, entry| {
            let start = p.out.len();
            p.decl_entry(entry, binding, ctx)?;
            p.mark(SpanKind::Entry, entry, start);
            Ok(())
        })
    }

    fn decl_entry(&mut self, entry: &super::node::DeclEntry, binding: bool, ctx: Ctx) -> Out {
        self.variable(&entry.name)?;
        if binding {
            check(entry.ty.is_none() && entry.key.is_none())?;
            self.push(" = ")?;
            return match entry.value.as_ref().and_then(Value::as_node) {
                Some(Node::MemberCall { member, args }) => {
                    check(is_symbol_name(member))?;
                    self.push(member)?;
                    self.named_args(args, ctx)
                }
                Some(Node::Hole) => {
                    self.push("?")?;
                    Ok(())
                }
                _ => Err(Unprintable),
            };
        }
        if let Some(ty) = &entry.ty {
            self.push(": ")?;
            self.param_type(ty)?;
        }
        if let Some(range) = &entry.range {
            self.push(" range ")?;
            self.literal(range)?;
        }
        if let Some(v) = &entry.value {
            check(!v.is_none())?;
            self.push(" = ")?;
            self.value(v, P_COND, ctx.expr())?;
        }
        if let Some(key) = &entry.key {
            self.push(" key ")?;
            self.literal(key)?;
        }
        Ok(())
    }

    // ---- Lines and files ----------------------------------------------------------

    /// Writes `// text` on a new line at `indent`; returns where it starts.
    fn comment_line(&mut self, indent: usize, text: &str) -> Result<usize, Unprintable> {
        self.sink_ok()?;
        check(comment_ok(text))?;
        self.indent_line(indent)?;
        let start = self.out.len();
        if text.is_empty() {
            self.push("//")?;
        } else {
            self.push("// ")?;
            self.push(text)?;
        }
        Ok(start)
    }

    /// Starts a new physical line at `indent`, unless the output is empty.
    fn indent_line(&mut self, indent: usize) -> Out {
        if self.out.is_empty() {
            for _ in 0..indent {
                self.push(" ")?;
            }
            self.line_indent = indent;
        } else {
            self.newline(indent)?;
        }
        Ok(())
    }

    fn blank_line(&mut self) -> Out {
        if !self.out.is_empty() {
            self.push("\n")?;
        }
        Ok(())
    }

    /// Writes a node's `before` comments and starts its own line, all at
    /// `indent`; returns where the node's text begins, its comments
    /// included.
    fn open(&mut self, indent: usize, before: &[String]) -> Result<usize, Unprintable> {
        let mut begin = None;
        for text in before {
            let start = self.comment_line(indent, text)?;
            begin.get_or_insert(start);
        }
        self.indent_line(indent)?;
        Ok(begin.unwrap_or(self.out.len()))
    }

    fn after(&mut self, after: &Option<String>) -> Out {
        if let Some(text) = after {
            check(comment_ok(text))?;
            if text.is_empty() {
                self.push(" //")?;
            } else {
                self.push(" // ")?;
                self.push(text)?;
            }
        }
        Ok(())
    }

    fn end(&mut self, indent: usize, note: &Option<Note>) -> Out {
        if let Some(note) = note {
            for text in &note.end {
                self.comment_line(indent + 2, text)?;
            }
        }
        Ok(())
    }

    fn note_parts(note: &Option<Note>) -> (&[String], Option<String>) {
        match note {
            Some(n) => (&n.before, n.after.clone()),
            None => (&[], None),
        }
    }

    fn line_note_parts(note: &Option<LineNote>) -> (&[String], Option<String>) {
        match note {
            Some(n) => (&n.before, n.after.clone()),
            None => (&[], None),
        }
    }

    /// `key: value` with its comments, at `indent`.
    fn member_line(&mut self, indent: usize, key: &str, member: &Member, value_key: Option<&str>) -> Out {
        self.marked_member_line(indent, key, member, value_key, None)
    }

    /// `member_line` for a line that stands for another node too, which
    /// `node` marks where the line starts.
    fn marked_member_line(
        &mut self,
        indent: usize,
        key: &str,
        member: &Member,
        value_key: Option<&str>,
        node: Option<(SpanKind, usize)>,
    ) -> Out {
        let (before, after) = Self::line_note_parts(&member.note);
        let begin = self.open(indent, before)?;
        let start = self.out.len();
        if let (Some((kind, addr)), Some(spans)) = (node, &mut self.spans) {
            spans.push(Span { kind, addr, start, end: start });
        }
        self.push(key)?;
        self.mark(SpanKind::Key, member, start);
        self.push(": ")?;
        let level = indent / 2;
        check(!depth_exceeds(&member.value, MAX_NESTING.saturating_sub(level)))?;
        let ctx = Ctx { single: false, item: true, interpolation: false };
        self.line_value(value_key, &member.value, ctx)?;
        self.after(&after)?;
        self.close(SpanKind::Key, member, begin);
        if let Some((kind, addr)) = node {
            self.close_at(kind, addr, begin);
        }
        Ok(())
    }

    fn file_head(&mut self, file: &Option<FileNote>) -> Out {
        if let Some(note) = file {
            for text in &note.head {
                self.comment_line(0, text)?;
            }
            if !note.head.is_empty() {
                self.blank_line()?;
            }
        }
        Ok(())
    }

    fn file_tail(&mut self, file: &Option<FileNote>) -> Out {
        if let Some(note) = file
            && !note.tail.is_empty()
        {
            self.blank_line()?;
            for text in &note.tail {
                self.comment_line(0, text)?;
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Option<String> {
        self.emit("\n").ok()?;
        Some(self.out)
    }

    fn thing(&mut self, tree: &ThingTree, id: ThingId, indent: usize, visited: &mut TreeVisit) -> Out {
        let thing = visited.enter(tree, id, indent / 2)?;
        let (before, after) = Self::note_parts(&thing.note);
        let begin = self.open(indent, before)?;
        self.push("thing ")?;
        let start = self.out.len();
        self.push(&thing.name)?;
        self.mark(SpanKind::Thing, thing, start);
        self.after(&after)?;
        let body = indent + 2;
        for (name, member) in &thing.arguments {
            check(is_name(name) && !name.contains('.'))?;
            self.member_line(body, name, member, None)?;
        }
        let mut last: Option<&str> = None;
        for (key, member) in &thing.properties {
            let canonical = super::parse_key(key).map_err(|_| Unprintable)?;
            check(canonical == *key)?;
            check(last.is_none_or(|l| super::order::compare_keys(l, key).is_lt()))?;
            last = Some(key);
            self.member_line(body, key, member, Some(key))?;
        }
        let mut first_line = thing.arguments.is_empty() && thing.properties.is_empty();
        for child in &thing.children {
            if !first_line {
                self.blank_line()?;
            }
            first_line = false;
            self.thing(tree, *child, body, visited)?;
        }
        self.end(indent, &thing.note)?;
        self.close(SpanKind::Thing, thing, begin);
        Ok(())
    }

    fn type_decl(&mut self, decl: &TypeDecl) -> Out {
        check(is_type_name(&decl.name))?;
        let (before, after) = Self::note_parts(&decl.note);
        let begin = self.open(0, before)?;
        self.push("type ")?;
        let start = self.out.len();
        self.push(&decl.name)?;
        self.mark(SpanKind::TypeDecl, decl, start);
        if let Some(alias) = &decl.alias {
            check(decl.fields.is_empty() && decl.key.is_none())?;
            check(decl.note.as_ref().is_none_or(|n| n.end.is_empty()))?;
            check(!depth_exceeds(alias, MAX_NESTING))?;
            let alias_begin = self.out.len();
            self.push(" = ")?;
            self.type_node(alias)?;
            self.close(SpanKind::Value, alias, alias_begin);
            self.after(&after)?;
            self.close(SpanKind::TypeDecl, decl, begin);
            return Ok(());
        }
        if let Some(key) = &decl.key {
            check(is_name(key))?;
            let key_clause_begin = self.out.len();
            self.push(" key ")?;
            let key_begin = self.out.len();
            self.push(key)?;
            self.mark(SpanKind::TypeKey, decl, key_begin);
            self.close(SpanKind::TypeKey, decl, key_clause_begin);
        }
        self.after(&after)?;
        let mut names: Vec<&str> = decl.fields.iter().map(|f| f.name.as_str()).collect();
        names.sort_unstable();
        check(names.windows(2).all(|w| w.first() != w.get(1)))?;
        for field in &decl.fields {
            check(is_name(&field.name))?;
            check(!depth_exceeds(&field.ty, MAX_NESTING - 1))?;
            let (before, after) = Self::line_note_parts(&field.note);
            let field_begin = self.open(2, before)?;
            let start = self.out.len();
            self.push(&field.name)?;
            self.push(": ")?;
            self.type_node(&field.ty)?;
            self.mark(SpanKind::Field, field, start);
            self.after(&after)?;
            self.close(SpanKind::Field, field, field_begin);
        }
        self.end(0, &decl.note)?;
        self.close(SpanKind::TypeDecl, decl, begin);
        Ok(())
    }

    fn member_decl(&mut self, word: &str, decl: &MemberDecl) -> Out {
        check(is_name(&decl.name))?;
        let (before, after) = Self::note_parts(&decl.note);
        let begin = self.open(0, before)?;
        self.mark_start(SpanKind::MemberDecl, decl);
        self.push(word)?;
        self.push(" ")?;
        self.push(&decl.name)?;
        // A parameter written twice prints as written; the checker reports
        // it (D4003).
        let broken = decl.params.len() > 4;
        self.elements("(", ")", &decl.params, broken, false, |p, param| {
            check(is_name(&param.name))?;
            check(!depth_exceeds(&param.ty, MAX_NESTING - 1))?;
            let start = p.out.len();
            p.mark_start(SpanKind::Param, param);
            p.push(&param.name)?;
            p.push(": ")?;
            p.type_node(&param.ty)?;
            p.close(SpanKind::Param, param, start);
            Ok(())
        })?;
        self.push(": ")?;
        check(!depth_exceeds(&decl.result, MAX_NESTING))?;
        self.type_node(&decl.result)?;
        self.after(&after)?;
        self.options(2, &decl.options, &super::parser::MEMBER_OPTIONS)?;
        self.end(0, &decl.note)?;
        self.close(SpanKind::MemberDecl, decl, begin);
        Ok(())
    }

    fn options(&mut self, indent: usize, options: &[(String, Member)], known: &[&str]) -> Out {
        let mut sorted = options.to_vec();
        super::order::sort_members(&mut sorted, known);
        check(sorted.iter().zip(options).all(|((a, _), (b, _))| a == b))?;
        check(options.windows(2).all(|w| w.first().map(|x| &x.0) != w.get(1).map(|x| &x.0)))?;
        for (name, member) in options {
            check(is_name(name))?;
            self.member_line(indent, name, member, None)?;
        }
        Ok(())
    }

    fn contract(&mut self, contract: &Contract) -> Out {
        check(!(contract.types.is_empty() && contract.data.is_empty() && contract.actions.is_empty()))?;
        self.file_head(&contract.file)?;
        let mut first = true;
        for decl in &contract.types {
            if !first {
                self.blank_line()?;
            }
            first = false;
            self.type_decl(decl)?;
        }
        for (word, decls) in [("data", &contract.data), ("action", &contract.actions)] {
            for decl in decls {
                if !first {
                    self.blank_line()?;
                }
                first = false;
                self.member_decl(word, decl)?;
            }
        }
        self.file_tail(&contract.file)
    }

    fn types_file(&mut self, types: &TypeFile) -> Out {
        check(!types.types.is_empty())?;
        self.file_head(&types.file)?;
        for (i, decl) in types.types.iter().enumerate() {
            if i > 0 {
                self.blank_line()?;
            }
            self.type_decl(decl)?;
        }
        self.file_tail(&types.file)
    }

    fn collection(&mut self, collection: &Collection) -> Out {
        check(is_name(&collection.name))?;
        self.file_head(&collection.file)?;
        let (before, after) = Self::note_parts(&collection.note);
        let begin = self.open(0, before)?;
        self.mark_start(SpanKind::Collection, collection);
        self.push("variables ")?;
        self.push(&collection.name)?;
        self.push(": ")?;
        check(!depth_exceeds(&collection.ty, MAX_NESTING))?;
        self.type_node(&collection.ty)?;
        self.after(&after)?;
        if let Some(axis) = &collection.axis {
            check(is_name(&axis.name) && !axis.modes.is_empty() && axis.modes.iter().all(|m| is_name(m)))?;
            let (before, after) = Self::line_note_parts(&axis.note);
            let axis_begin = self.open(2, before)?;
            self.mark_start(SpanKind::Axis, axis);
            self.push("mode ")?;
            self.push(&axis.name)?;
            self.push(": ")?;
            for (index, mode) in axis.modes.iter().enumerate() {
                if index != 0 {
                    self.push(" | ")?;
                }
                self.push(mode)?;
            }
            self.after(&after)?;
            self.close(SpanKind::Axis, axis, axis_begin);
        }
        self.meta_lines(2, &collection.meta)?;
        if let Some(scope) = &collection.scope {
            check(!scope.paths.is_empty() && scope.paths.iter().all(|p| is_scope_path(p)))?;
            let mut paths: Vec<&str> = scope.paths.iter().map(String::as_str).collect();
            paths.sort_unstable();
            check(paths.windows(2).all(|w| w.first() != w.get(1)))?;
            let (before, after) = Self::line_note_parts(&scope.note);
            let scope_begin = self.open(2, before)?;
            self.mark_start(SpanKind::Scope, scope);
            self.push(if scope.strict { "scope strict " } else { "scope " })?;
            for (index, path) in scope.paths.iter().enumerate() {
                if index != 0 {
                    self.push(", ")?;
                }
                self.push(path)?;
            }
            self.after(&after)?;
            self.close(SpanKind::Scope, scope, scope_begin);
        }
        check(collection.groups.windows(2).all(|w| w[0].path < w[1].path))?;
        for group in &collection.groups {
            check(is_scope_path(&group.path) || is_name(&group.path))?;
            let (before, after) = Self::note_parts(&group.note);
            let group_begin = self.open(2, before)?;
            self.mark_start(SpanKind::Group, group);
            self.push("group ")?;
            self.push(&group.path)?;
            self.after(&after)?;
            self.meta_lines(4, &group.meta)?;
            self.end(2, &group.note)?;
            self.close(SpanKind::Group, group, group_begin);
        }
        let mut names: Vec<&str> = collection.entries.iter().map(|e| e.name.as_str()).collect();
        names.sort_unstable();
        check(names.windows(2).all(|w| w.first() != w.get(1)))?;
        for entry in &collection.entries {
            check(crate::syntax::lexer::is_entry_path(&entry.name))?;
            match &entry.modes {
                None if !entry.meta.is_empty() => {
                    let (before, after) = Self::note_parts(&entry.note);
                    let entry_begin = self.open(2, before)?;
                    self.mark_start(SpanKind::VarEntry, entry);
                    let start = self.out.len();
                    self.push(&entry.name)?;
                    self.push(": ")?;
                    check(!depth_exceeds(&entry.value, MAX_NESTING.saturating_sub(1)))?;
                    let ctx = Ctx { single: false, item: true, interpolation: false };
                    self.line_value(None, &entry.value, ctx)?;
                    self.mark(SpanKind::Value, &entry.value, start + entry.name.len() + 2);
                    self.after(&after)?;
                    self.meta_lines(4, &entry.meta)?;
                    self.end(2, &entry.note)?;
                    self.close(SpanKind::VarEntry, entry, entry_begin);
                }
                None => {
                    check(entry.note.as_ref().is_none_or(|n| n.end.is_empty()))?;
                    let note = entry
                        .note
                        .as_ref()
                        .map(|n| LineNote { before: n.before.clone(), after: n.after.clone() });
                    let member = Member { value: entry.value.clone(), note };
                    let node = Some((SpanKind::VarEntry, span_addr(entry)));
                    self.marked_member_line(2, &entry.name, &member, None, node)?;
                }
                Some(modes) => {
                    check(entry.value.is_none())?;
                    let (before, after) = Self::note_parts(&entry.note);
                    let entry_begin = self.open(2, before)?;
                    self.mark_start(SpanKind::VarEntry, entry);
                    self.push(&entry.name)?;
                    self.after(&after)?;
                    self.meta_lines(4, &entry.meta)?;
                    let mut names: Vec<&str> = modes.iter().map(|m| m.mode.as_str()).collect();
                    names.sort_unstable();
                    check(names.windows(2).all(|w| w.first() != w.get(1)))?;
                    for mode in modes {
                        check(is_name(&mode.mode))?;
                        let member = Member { value: mode.value.clone(), note: mode.note.clone() };
                        let node = Some((SpanKind::ModeValue, span_addr(mode)));
                        self.marked_member_line(4, &mode.mode, &member, None, node)?;
                    }
                    self.end(2, &entry.note)?;
                    self.close(SpanKind::VarEntry, entry, entry_begin);
                }
            }
        }
        self.end(0, &collection.note)?;
        self.close(SpanKind::Collection, collection, begin);
        self.file_tail(&collection.file)
    }

    /// The metadata lines of a collection, a group or an entry (02 §8.11):
    /// `description`, `deprecated`, then the extensions by key.
    fn meta_lines(&mut self, indent: usize, meta: &TokenMeta) -> Out {
        if let Some(member) = &meta.description {
            check(matches!(member.value, Value::Text(_)))?;
            self.keyword_line(indent, "description ", member)?;
        }
        if let Some(member) = &meta.deprecated {
            check(matches!(member.value, Value::Text(_) | Value::Boolean(_)))?;
            self.keyword_line(indent, "deprecated ", member)?;
        }
        check(meta.extensions.windows(2).all(|w| w[0].0.as_bytes() < w[1].0.as_bytes()))?;
        for (key, member) in &meta.extensions {
            check(member.value.is_plain())?;
            self.keyword_line_with(indent, member, |printer| {
                printer.push("extension ")?;
                printer.literal(key)?;
                printer.push(": ")
            })?;
        }
        Ok(())
    }

    /// A line that is a keyword and a value: `prefix` then `member`'s value.
    fn keyword_line(&mut self, indent: usize, prefix: &str, member: &Member) -> Out {
        self.keyword_line_with(indent, member, |printer| printer.push(prefix))
    }

    fn keyword_line_with(
        &mut self,
        indent: usize,
        member: &Member,
        prefix: impl FnOnce(&mut Self) -> Out,
    ) -> Out {
        let (before, after) = Self::line_note_parts(&member.note);
        let begin = self.open(indent, before)?;
        let start = self.out.len();
        prefix(self)?;
        self.mark(SpanKind::Key, member, start);
        let level = indent / 2;
        check(!depth_exceeds(&member.value, MAX_NESTING.saturating_sub(level)))?;
        let ctx = Ctx { single: false, item: true, interpolation: false };
        self.line_value(None, &member.value, ctx)?;
        self.after(&after)?;
        self.close(SpanKind::Key, member, begin);
        Ok(())
    }

    fn page(&mut self, page: &DesignPage) -> Out {
        check(is_name(&page.name))?;
        self.file_head(&page.file)?;
        let (before, after) = Self::note_parts(&page.note);
        let begin = self.open(0, before)?;
        self.mark_start(SpanKind::Page, page);
        self.push("page ")?;
        self.push(&page.name)?;
        self.after(&after)?;
        if has_placements(page) {
            let mut entries = crate::value::Record::new();
            for (name, point) in &page.placements {
                check(is_name(name) && point.x.is_finite() && point.y.is_finite())?;
                entries.insert(
                    Rc::from(name.as_str()),
                    Value::record(
                        [(Rc::from("x"), Value::Number(point.x)), (Rc::from("y"), Value::Number(point.y))]
                            .into_iter()
                            .collect(),
                    ),
                );
            }
            let member = Member { value: Value::record(entries), note: page.placements_note.clone() };
            let entry_addresses: Vec<_> = match &member.value {
                Value::Record(entries) if self.spans.is_some() => {
                    entries.entries().iter().map(span_addr).collect()
                }
                _ => Vec::new(),
            };
            self.span_entries.extend(entry_addresses.iter().copied());
            let force = page.placements.values().any(|point| self.merge_breaks.contains(&span_addr(point)));
            if force {
                self.merge_breaks.insert(span_addr(&member.value));
            }
            let first_span = self.spans.as_ref().map_or(0, Vec::len);
            self.marked_member_line(
                2,
                "placements",
                &member,
                None,
                Some((SpanKind::Placements, span_addr(page))),
            )?;
            self.merge_breaks.remove(&span_addr(&member.value));
            for address in entry_addresses {
                self.span_entries.remove(&address);
            }
            if let (Some(spans), Value::Record(entries)) = (&mut self.spans, &member.value) {
                let mut mapped: Vec<Span> = spans[first_span..]
                    .iter()
                    .filter(|span| span.kind == SpanKind::Placements)
                    .copied()
                    .collect();
                for (name, point) in &page.placements {
                    if let Some(entry) = entries.entries().iter().find(|(key, _)| &**key == name.as_str())
                        && let Some(span) = spans[first_span..]
                            .iter()
                            .find(|span| span.kind == SpanKind::RecordEntry && span.addr == span_addr(entry))
                            .or_else(|| {
                                spans[first_span..].iter().find(|span| {
                                    span.kind == SpanKind::Value && span.addr == span_addr(&entry.1)
                                })
                            })
                    {
                        mapped.push(Span {
                            kind: SpanKind::CanvasPlacement,
                            addr: span_addr(point),
                            ..*span
                        });
                    }
                }
                // The ordinary value spans name temporary records, not page nodes.
                spans.truncate(first_span);
                spans.extend(mapped);
            }
        }
        self.end(0, &page.note)?;
        // The page's roots are nodes of its file, not of the page.
        self.close(SpanKind::Page, page, begin);
        for tree in &page.trees {
            check(tree.root().is_some_and(|root| root.file.is_none()))?;
            self.blank_line()?;
            let mut visited = TreeVisit::new(tree);
            self.thing(tree, tree.root, 0, &mut visited)?;
        }
        self.file_tail(&page.file)
    }

    fn sample(&mut self, sample: &Sample) -> Out {
        check(is_name(&sample.name))?;
        self.file_head(&sample.file)?;
        let (before, after) = Self::note_parts(&sample.note);
        let begin = self.open(0, before)?;
        self.mark_start(SpanKind::Sample, sample);
        self.push("sample ")?;
        self.push(&sample.name)?;
        self.after(&after)?;
        self.options(2, &sample.options, &super::parser::SAMPLE_OPTIONS)?;
        self.end(0, &sample.note)?;
        self.close(SpanKind::Sample, sample, begin);
        self.file_tail(&sample.file)
    }

    fn manifest(&mut self, language: u32, manifest: &Manifest) -> Out {
        check(lexer::is_package_part(&manifest.owner) && lexer::is_package_part(&manifest.name))?;
        check(manifest.file.as_ref().is_none_or(|f| f.head.is_empty()))?;
        self.push(&format!("desen {language}"))?;
        self.blank_line()?;
        let (before, after) = Self::note_parts(&manifest.note);
        let begin = self.open(0, before)?;
        self.mark_start(SpanKind::Manifest, manifest);
        self.push("package ")?;
        self.push(&manifest.owner)?;
        self.push("/")?;
        self.push(&manifest.name)?;
        self.after(&after)?;
        for (name, member) in &manifest.options {
            let ok = match (name.as_str(), &member.value) {
                ("version" | "engine", Value::Text(_)) => true,
                ("entry", Value::Symbol(s)) => is_name(s),
                _ => false,
            };
            check(ok)?;
        }
        self.options(2, &manifest.options, &super::parser::MANIFEST_OPTIONS)?;
        if let Some(uses) = &manifest.uses {
            check(!uses.entries.is_empty())?;
            check(uses.entries.windows(2).all(|w| w.first().map(|u| &u.alias) < w.get(1).map(|u| &u.alias)))?;
            let (before, after) = Self::note_parts(&uses.note);
            let section_begin = self.open(2, before)?;
            self.mark_start(SpanKind::Section, uses);
            self.push("uses")?;
            self.after(&after)?;
            for entry in &uses.entries {
                check(is_name(&entry.alias))?;
                let (before, after) = Self::line_note_parts(&entry.note);
                let entry_begin = self.open(4, before)?;
                self.mark_start(SpanKind::Use, entry);
                self.push(&entry.alias)?;
                self.push(": ")?;
                self.literal(&entry.pin)?;
                self.after(&after)?;
                self.close(SpanKind::Use, entry, entry_begin);
            }
            self.end(2, &uses.note)?;
            self.close(SpanKind::Section, uses, section_begin);
        }
        if let Some(renames) = &manifest.renames {
            check(!renames.entries.is_empty())?;
            let (before, after) = Self::note_parts(&renames.note);
            let section_begin = self.open(2, before)?;
            self.mark_start(SpanKind::Section, renames);
            self.push("renames")?;
            self.after(&after)?;
            for entry in &renames.entries {
                check(is_name(&entry.kind) && is_rename_ref(&entry.from) && is_rename_ref(&entry.to))?;
                let (before, after) = Self::line_note_parts(&entry.note);
                let entry_begin = self.open(4, before)?;
                self.mark_start(SpanKind::Rename, entry);
                self.push(&entry.kind)?;
                self.push(" ")?;
                self.push(&entry.from)?;
                self.push(" -> ")?;
                self.push(&entry.to)?;
                self.after(&after)?;
                self.close(SpanKind::Rename, entry, entry_begin);
            }
            self.end(2, &renames.note)?;
            self.close(SpanKind::Section, renames, section_begin);
        }
        self.end(0, &manifest.note)?;
        self.close(SpanKind::Manifest, manifest, begin);
        self.file_tail(&manifest.file)
    }
}

fn is_rename_ref(text: &str) -> bool {
    match text.split_once('.') {
        None => is_name(text),
        Some((first, second)) => {
            is_name(first) && (is_name(second) || second.strip_prefix('$').is_some_and(is_var_name))
        }
    }
}

/// A comment text must not hold a line break, a tab or an escaped character
/// (08 §5.2 item 4). Trailing spaces are dropped when a comment is read
/// (01 §3.1 item 2), so a text that ends with one cannot be written either.
fn comment_ok(text: &str) -> bool {
    !text.ends_with(' ') && !text.chars().any(|c| c == '\n' || c == '\r' || c == '\t' || is_escaped(c))
}

/// True when `text`, at an item position, would be read as an action (R3).
fn reads_as_action(text: &str) -> bool {
    let word_end =
        text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(text.len());
    let word = &text[..word_end];
    if !ACTION_WORDS.contains(&word) {
        return false;
    }
    let chars: Vec<char> = text.chars().collect();
    let lexed = lexer::lex(&chars, false, "", lexer::Mode::Value, 1);
    let parser = super::parser::Parser::new(lexed, "", false);
    parser.starts_action_probe()
}

/// The one-line canonical text of an expression, as in key arguments and
/// interpolations (01 §7.13).
pub(crate) fn inline_text(value: &Value) -> Option<String> {
    let mut printer = Printer::new();
    printer.value(value, P_COND, Ctx { single: true, item: false, interpolation: false }).ok()?;
    Some(printer.out)
}

fn printable_value(value: &Value) -> Option<Value> {
    if depth_exceeds(value, RAW_DEPTH_LIMIT) {
        return None;
    }
    let value = normalize_value(value);
    if depth_exceeds(&value, MAX_NESTING) {
        return None;
    }
    Some(value)
}

/// Formats one expression inside a text interpolation with the native
/// grammar, including its prohibition on nested text literals.
pub(crate) fn format_interpolation_part(value: &Value) -> Option<String> {
    let value = printable_value(value)?;
    let mut printer = Printer::new();
    printer.value(&value, P_COND, Ctx { single: true, item: false, interpolation: true }).ok()?;
    Some(printer.out)
}

/// The native pattern grammar, shared by typed pattern construction.
pub(crate) fn format_pattern(value: &Value) -> Option<String> {
    let value = printable_value(value)?;
    let mut printer = Printer::new();
    printer.pattern(&value).ok()?;
    Some(printer.out)
}

/// A source type, or the head type of a template parameter. Only the latter
/// admits a root `bind`; inner type grammar remains the same native grammar.
pub fn format_type(value: &Value, parameter: bool) -> Option<String> {
    type_with_printer(value, parameter, Printer::new())
}
pub(crate) fn format_type_with(
    value: &Value,
    parameter: bool,
    observe: &mut dyn FnMut(&str) -> bool,
) -> Option<String> {
    type_with_printer(value, parameter, Printer::observing(observe))
}
fn type_with_printer(value: &Value, parameter: bool, mut printer: Printer<'_>) -> Option<String> {
    let value = printable_value(value)?;
    if parameter {
        printer.param_type(&value).ok()?;
    } else {
        printer.type_node(&value).ok()?;
    }
    printer.sink_ok().ok()?;
    Some(printer.out)
}

/// `format-value(key, value, single_line)` (08§4.5 item8).
pub fn format_value(key: &str, value: &Value, single_line: bool) -> Option<String> {
    value_with_printer(key, value, single_line, Printer::new())
}
pub(crate) fn format_value_with(
    key: &str,
    value: &Value,
    single_line: bool,
    observe: &mut dyn FnMut(&str) -> bool,
) -> Option<String> {
    value_with_printer(key, value, single_line, Printer::observing(observe))
}
fn value_with_printer(
    key: &str,
    value: &Value,
    single_line: bool,
    mut printer: Printer<'_>,
) -> Option<String> {
    let value = printable_value(value)?;
    let ctx = Ctx { single: single_line, item: true, interpolation: false };
    let value_key = key.contains('.').then_some(key);
    printer.line_value(value_key, &value, ctx).ok()?;
    printer.sink_ok().ok()?;
    Some(printer.out)
}

/// The one-line text of a value already in normal form, with the spans of
/// its nodes (see `format_file_spans`); the value is not normalized again.
pub fn format_value_spans(key: &str, value: &Value) -> Option<(String, Vec<Span>)> {
    if depth_exceeds(value, MAX_NESTING) {
        return None;
    }
    let mut printer = Printer {
        out: String::new(),
        control: None,
        line_indent: 0,
        spans: Some(Vec::new()),
        whole: false,
        merge_breaks: BTreeSet::new(),
        span_entries: BTreeSet::new(),
    };
    let ctx = Ctx { single: true, item: true, interpolation: false };
    let value_key = key.contains('.').then_some(key);
    printer.line_value(value_key, value, ctx).ok()?;
    Some((printer.out, printer.spans.unwrap_or_default()))
}

/// Whether a document value of `file` nests too deep to be normalized
/// and printed.
pub(crate) fn values_too_deep(file: &File) -> bool {
    let mut too_deep = false;
    let mut visit = |v: &Value| too_deep = too_deep || depth_exceeds(v, RAW_DEPTH_LIMIT);
    match file {
        File::Page(page) => {
            for thing in page.trees.iter().flat_map(|tree| &tree.things) {
                thing.arguments.values().for_each(|m| visit(&m.value));
                thing.properties.iter().for_each(|(_, m)| visit(&m.value));
            }
        }
        File::Thing(tree) => {
            for thing in &tree.things {
                thing.arguments.values().for_each(|m| visit(&m.value));
                thing.properties.iter().for_each(|(_, m)| visit(&m.value));
            }
        }
        File::Contract(contract) => {
            for decl in &contract.types {
                decl.fields.iter().for_each(|f| visit(&f.ty));
                decl.alias.iter().for_each(&mut visit);
            }
            for decl in contract.data.iter().chain(&contract.actions) {
                decl.params.iter().for_each(|p| visit(&p.ty));
                visit(&decl.result);
                decl.options.iter().for_each(|(_, m)| visit(&m.value));
            }
        }
        File::Types(types) => {
            for decl in &types.types {
                decl.fields.iter().for_each(|f| visit(&f.ty));
                decl.alias.iter().for_each(&mut visit);
            }
        }
        File::Variables(collection) => {
            visit(&collection.ty);
            for entry in &collection.entries {
                visit(&entry.value);
                entry.modes.iter().flatten().for_each(|m| visit(&m.value));
            }
        }
        File::Sample(sample) => sample.options.iter().for_each(|(_, m)| visit(&m.value)),
        File::Package { manifest, .. } => manifest.options.iter().for_each(|(_, m)| visit(&m.value)),
    }
    too_deep
}

/// The canonical text of one file's document, or `None` when a node has no
/// normal form (08 §5.2).
pub fn format_file(file: &File) -> Option<String> {
    if values_too_deep(file) {
        return None;
    }
    let file = normalize_file(file);
    print_file(&file, Printer::new()).map(|(text, _)| text)
}

#[cfg(test)]
thread_local! {
    pub(crate) static FILE_PRINTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The normal canonical file producer with a sink consulted before each
/// bounded UTF-8 chunk is appended. Probes are charged only on first write.
pub(crate) fn format_file_with(file: &File, observe: &mut dyn FnMut(&str) -> bool) -> Option<String> {
    #[cfg(test)]
    FILE_PRINTS.with(|n| n.set(n.get() + 1));
    if values_too_deep(file) {
        return None;
    }
    let file = normalize_file(file);
    print_file(&file, Printer::observing(observe)).map(|(text, _)| text)
}

/// The text of a document already in normal form (`normalize_file`), with
/// the byte range of every printed node. A span names its node by address
/// (`span_addr`) in `file` itself, so the spans hold only while `file` is
/// neither mutated nor cloned. For a normal-form file the text is its
/// canonical text; the file is not normalized again.
pub fn format_file_spans(file: &File) -> Option<(String, Vec<Span>)> {
    print_spans(file, false)
}

/// `format_file_spans` with every node also marked over its whole text:
/// from its first `before` comment to the end of its last line, its value,
/// sub-nodes and `end` comments included. A node keeps its first mark, so
/// it still starts where `format_file_spans` marks it; the widest of its
/// marks is its text.
pub(super) fn format_file_nodes(file: &File) -> Option<(String, Vec<Span>)> {
    print_spans(file, true)
}

fn print_spans(file: &File, whole: bool) -> Option<(String, Vec<Span>)> {
    #[cfg(test)]
    FILE_PRINTS.with(|n| n.set(n.get() + 1));
    if values_too_deep(file) {
        return None;
    }
    let printer = Printer {
        out: String::new(),
        control: None,
        line_indent: 0,
        spans: Some(Vec::new()),
        whole,
        merge_breaks: BTreeSet::new(),
        span_entries: BTreeSet::new(),
    };
    print_file(file, printer).map(|(text, spans)| (text, spans.unwrap_or_default()))
}

fn print_file(file: &File, mut printer: Printer<'_>) -> Option<(String, Option<Vec<Span>>)> {
    let result = match file {
        File::Package { language, manifest } => printer.manifest(*language, manifest),
        File::Contract(contract) => printer.contract(contract),
        File::Types(types) => printer.types_file(types),
        File::Variables(collection) => printer.collection(collection),
        File::Sample(sample) => printer.sample(sample),
        File::Page(page) => printer.page(page),
        File::Thing(tree) => {
            let root = tree.root().ok_or(Unprintable);
            match root {
                Ok(root) => {
                    let file_note = root.file.clone();
                    let mut visited = TreeVisit::new(tree);
                    printer
                        .file_head(&file_note)
                        .and_then(|_| printer.thing(tree, tree.root, 0, &mut visited))
                        .and_then(|_| printer.file_tail(&file_note))
                }
                Err(e) => Err(e),
            }
        }
    };
    result.ok()?;
    let spans = printer.spans.take();
    Some((printer.finish()?, spans))
}

#[cfg(test)]
mod collection_streaming_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::syntax::document::{Axis, Scope, TokenMeta, VarEntry};
    use crate::syntax::node::expr;
    use std::cell::Cell;

    fn collection() -> Collection {
        Collection {
            name: "measure".to_string(),
            ty: expr(Node::TBuiltin { name: Rc::from("number"), args: Vec::new() }),
            axis: None,
            meta: TokenMeta::default(),
            scope: None,
            groups: Vec::new(),
            entries: vec![VarEntry {
                name: "base".to_string(),
                value: Value::Number(1.0),
                modes: None,
                meta: TokenMeta::default(),
                note: None,
            }],
            note: None,
            file: None,
        }
    }

    fn assert_first_item_can_stop_before_copy(
        collection: &Collection,
        first: &str,
        expected_prefix: &str,
        expected_text: &str,
    ) {
        let calls = Cell::new(0usize);
        let rejected = Cell::new(0usize);
        let mut observe = |chunk: &str| {
            calls.set(calls.get() + 1);
            if chunk.starts_with(first) {
                rejected.set(rejected.get() + 1);
                assert_eq!(
                    chunk.as_ptr(),
                    first.as_ptr(),
                    "the observer must receive the borrowed item before any joined-list copy exists"
                );
                assert_eq!(chunk, first, "later items must not be combined ahead of the observer");
                false
            } else {
                true
            }
        };
        let mut printer = Printer::observing(&mut observe);
        assert!(printer.collection(collection).is_err());
        assert_eq!(rejected.get(), 1, "the actual item callback must have refused the write");
        assert_eq!(printer.out, expected_prefix, "the refused item must not enter the destination");
        let stopped_at = calls.get();
        assert!(printer.push("must remain unwritten").is_err());
        assert_eq!(calls.get(), stopped_at, "cancellation must remain sticky without another callback");
        assert_eq!(printer.out, expected_prefix);
        drop(printer);

        let mut ordinary = Printer::new();
        ordinary.spans = Some(Vec::new());
        ordinary.collection(collection).unwrap();
        let ordinary_spans = ordinary.spans.clone().unwrap();
        let ordinary_text = ordinary.finish().unwrap();
        let mut chunks = Vec::new();
        let mut accept = |chunk: &str| {
            chunks.push(chunk.to_string());
            true
        };
        let mut streamed = Printer::observing(&mut accept);
        streamed.spans = Some(Vec::new());
        streamed.collection(collection).unwrap();
        let streamed_spans = streamed.spans.clone().unwrap();
        let streamed_text = streamed.finish().unwrap();
        assert_eq!(ordinary_text, expected_text);
        assert_eq!(streamed_text, ordinary_text);
        assert_eq!(chunks.concat(), streamed_text, "accepted canonical chunks must preserve byte order");
        assert_eq!(streamed_spans, ordinary_spans, "byte ranges and node identities must be unchanged");
    }

    #[test]
    fn canonical_mode_stream_can_refuse_the_borrowed_item_before_join_allocation() {
        let mut collection = collection();
        collection.axis = Some(Axis {
            name: "density".to_string(),
            modes: vec!["compact".to_string(), "comfortable".to_string(), "spacious".to_string()],
            note: None,
        });
        let first = &collection.axis.as_ref().unwrap().modes[0];
        assert_first_item_can_stop_before_copy(
            &collection,
            first,
            "variables measure: number\n  mode density: ",
            "variables measure: number\n  mode density: compact | comfortable | spacious\n  base: 1\n",
        );
    }

    #[test]
    fn canonical_scope_stream_can_refuse_the_borrowed_item_before_join_allocation() {
        let mut collection = collection();
        collection.scope = Some(Scope {
            strict: true,
            paths: vec!["geometry.size.width".to_string(), "geometry.size.height".to_string()],
            note: None,
        });
        let first = &collection.scope.as_ref().unwrap().paths[0];
        assert_first_item_can_stop_before_copy(
            &collection,
            first,
            "variables measure: number\n  scope strict ",
            "variables measure: number\n  scope strict geometry.size.width, geometry.size.height\n  base: 1\n",
        );
    }
}

/// Whole native node spans with the same bounded streaming producer.
pub(super) fn format_file_nodes_with(
    file: &File,
    observe: &mut dyn FnMut(&str) -> bool,
) -> Option<(String, Vec<Span>)> {
    #[cfg(test)]
    FILE_PRINTS.with(|n| n.set(n.get() + 1));
    if values_too_deep(file) {
        return None;
    }
    let mut printer = Printer::observing(observe);
    printer.whole = true;
    printer.spans = Some(Vec::new());
    print_file(file, printer).map(|(text, spans)| (text, spans.unwrap_or_default()))
}

/// Conflict metadata configures the existing producer only; ordinary output
/// and its literal/key/context grammar remain owned by the single Printer.
pub(super) fn format_merge_nodes(file: &File, nodes: BTreeSet<usize>) -> Option<(String, Vec<Span>)> {
    if values_too_deep(file) {
        return None;
    }
    let mut printer = Printer::new();
    printer.whole = true;
    printer.spans = Some(Vec::new());
    printer.merge_breaks = nodes;
    print_file(file, printer).map(|(text, spans)| (text, spans.unwrap_or_default()))
}

// Candidate-only native printer prefix; original BASE lacks the sink API.
#[cfg(test)]
mod a3_meter_tests {
    use super::*;
    #[test]
    fn a3_native_output_sink_stops_inside_a_literal_and_counts_final_bytes_exactly() {
        let source =
            format!("page home\n\nthing home\n  content.text.value: \"{}\"\n", "a\\n\\{b\\}".repeat(384));
        let (file, diagnostics) = crate::syntax::parse_file("pages/home.dsn", source.as_bytes());
        assert!(diagnostics.is_empty());
        let file = file.unwrap();
        let expected = format_file(&file).unwrap();
        let mut total = 0;
        let printed = format_file_with(&file, &mut |chunk| {
            total += chunk.len();
            true
        })
        .unwrap();
        assert_eq!(printed, expected);
        assert_eq!(total, expected.len());
        let mut written = 0;
        let mut calls = 0;
        let stopped = format_file_with(&file, &mut |chunk| {
            let count = chunk.len();
            calls += 1;
            if written + count > 1200 {
                return false;
            }
            written += count;
            true
        });
        assert!(stopped.is_none());
        assert!(written <= 1200 && written < total);
        assert!(written >= WRITE_CHUNK, "a literal chunk must have been appended before cancellation");
        assert!(calls > 1, "cancellation must happen during native emission");
    }
}
