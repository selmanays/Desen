//! The DTCG Format (2025.10): a token file read into a located tree of
//! groups and tokens, each token typed and its value decoded by its type.
//!
//! [`parse`] reads the JSON (D4601); [`read`] builds the [`Document`] and
//! reports every structural finding at once, so one pass shows a designer
//! all that is wrong with a file:
//!
//! - An object with `$value` is a token, one without is a group (§6.1). A
//!   `$ref` object without `$value` and without children is classified by
//!   where it points, since §6.1 does not: at a token or inside one it is a
//!   token alias (§7.1.2 examples), at a group it is a group that inherits
//!   (§6.4.8). A token with children, an unknown `$` member or a bad name is
//!   D4602.
//! - A token's type is its own `$type`, else the type of the token its
//!   whole value aliases, else the nearest group's `$type`, where an
//!   inheriting group without one takes its base's (§5.2.2, §6.7.3); the
//!   type is never guessed from the value. No type is D4602.
//! - `{a.b}` names a token through the groups, inherited members included
//!   (§6.4, §7.1.1); `$ref` is an RFC 6901 pointer into the document as
//!   written (§7.4.1), resolved with [`Pointer`]. A reference that names
//!   nothing or a group, has the wrong type or is circular is D4604, and a
//!   cycle reports each member (§7.2.3). [`read_in`] lets an alias whose
//!   first segment names nothing at the file's top name a token outside
//!   the file, by the type a caller gives.
//! - A literal value is decoded by its type (§8, §9; colors by [`color`]);
//!   a value that does not match is D4603. References are kept, never
//!   replaced by what they name.
//!
//! [`Pointer`]: crate::binding::Pointer

use std::collections::{BTreeMap, BTreeSet};

use super::color::{self, ColorValue};
use super::{
    Decoded, Expect, Finding, INVALID_JSON, Located, Part, REFERENCE, Reference, STRUCTURE, VALUE,
    alias_path, part, ref_object, ref_pointer, repeated_names,
};
use crate::base::json::{MAX_DEPTH, Span};
use crate::binding::tree::{self, JsonKind, JsonNode};

/// The types of Format §8 and §9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TokenType {
    Color,
    Dimension,
    FontFamily,
    FontWeight,
    Duration,
    CubicBezier,
    Number,
    StrokeStyle,
    Border,
    Transition,
    Shadow,
    Gradient,
    Typography,
}

impl TokenType {
    pub const ALL: [TokenType; 13] = [
        TokenType::Color,
        TokenType::Dimension,
        TokenType::FontFamily,
        TokenType::FontWeight,
        TokenType::Duration,
        TokenType::CubicBezier,
        TokenType::Number,
        TokenType::StrokeStyle,
        TokenType::Border,
        TokenType::Transition,
        TokenType::Shadow,
        TokenType::Gradient,
        TokenType::Typography,
    ];

    /// The `$type` text.
    pub fn name(self) -> &'static str {
        match self {
            TokenType::Color => "color",
            TokenType::Dimension => "dimension",
            TokenType::FontFamily => "fontFamily",
            TokenType::FontWeight => "fontWeight",
            TokenType::Duration => "duration",
            TokenType::CubicBezier => "cubicBezier",
            TokenType::Number => "number",
            TokenType::StrokeStyle => "strokeStyle",
            TokenType::Border => "border",
            TokenType::Transition => "transition",
            TokenType::Shadow => "shadow",
            TokenType::Gradient => "gradient",
            TokenType::Typography => "typography",
        }
    }

    /// The type a `$type` text names; type names are case-sensitive
    /// (§5.2.2).
    pub fn from_name(name: &str) -> Option<TokenType> {
        TokenType::ALL.into_iter().find(|ty| ty.name() == name)
    }
}

/// `$deprecated` (§5.2.4): `true`, `false`, or a text that explains.
#[derive(Debug, Clone, PartialEq)]
pub enum Deprecated {
    Yes,
    No,
    Because(String),
}

/// The metadata of a group or token. A group's `$deprecated` is not
/// copied onto its children here; whoever reads it decides.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meta<'j> {
    pub description: Option<Located<String>>,
    pub deprecated: Option<Located<Deprecated>>,
    /// `$extensions` as written: vendor data a save keeps (§5.2.3).
    pub extensions: Option<&'j JsonNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Child {
    Group(GroupId),
    Token(TokenId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group<'j> {
    /// Names from the root; empty for the root group.
    pub path: Vec<String>,
    pub span: Span,
    /// Where the name is; the whole text for the root.
    pub name_span: Span,
    pub parent: Option<GroupId>,
    pub declared_type: Option<Located<TokenType>>,
    pub meta: Meta<'j>,
    /// `$extends`, or a group's `$ref` (§6.4.8), as written.
    pub extends: Option<Reference>,
    /// The group it names, once that is a valid base (§6.4).
    pub base: Option<GroupId>,
    /// Members in document order; `$root` is a token member.
    pub children: Vec<(String, Child)>,
}

/// What a token holds: its `$value`, or the `$ref` of a token alias.
#[derive(Debug, Clone, PartialEq)]
pub enum Raw<'j> {
    Value(&'j JsonNode),
    Ref(Reference),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token<'j> {
    /// Names from the root, the token's own last; `$root` for a group root.
    pub path: Vec<String>,
    pub span: Span,
    pub name_span: Span,
    pub group: GroupId,
    pub declared_type: Option<Located<TokenType>>,
    pub meta: Meta<'j>,
    /// `None` only when `$ref` was malformed (reported).
    pub raw: Option<Raw<'j>>,
    /// The type, when it can be determined (§5.2.2).
    pub ty: Option<TokenType>,
    /// The token its whole value aliases, one step; `None` for a literal
    /// and for a pointer to a part of a value.
    pub alias: Option<TokenId>,
    /// The terminal value is an array, including through aliases.
    pub is_list: bool,
    /// The decoded value, when the token is valid.
    pub value: Option<Value>,
    /// Every reference inside the value, with the token it names when it
    /// names a whole one.
    pub references: Vec<(Reference, Option<TokenId>)>,
}

/// A token file: its groups and tokens in document order; `groups[0]` is
/// the root.
#[derive(Debug, Clone, PartialEq)]
pub struct Document<'j> {
    pub root: &'j JsonNode,
    /// The root's `$schema`, kept and not read (as Resolver §4.4).
    pub schema: Option<Located<String>>,
    pub groups: Vec<Group<'j>>,
    pub tokens: Vec<Token<'j>>,
}

impl<'j> Document<'j> {
    pub fn group(&self, id: GroupId) -> Option<&Group<'j>> {
        self.groups.get(id.0)
    }

    pub fn token(&self, id: TokenId) -> Option<&Token<'j>> {
        self.tokens.get(id.0)
    }
}

/// A read document and every finding about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Read<'j> {
    pub document: Document<'j>,
    pub findings: Vec<Finding>,
}

impl Read<'_> {
    /// Whether no finding is an error.
    pub fn is_valid(&self) -> bool {
        !self.findings.iter().any(Finding::is_error)
    }
}

/// A decoded `$value`.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// The whole value is a reference: to a token, or to a part of a value.
    Alias(Reference),
    Color(ColorValue),
    Dimension(Dimension),
    FontFamily(FontFamily),
    FontWeight(FontWeight),
    Duration(Duration),
    CubicBezier(CubicBezier),
    Number(Located<f64>),
    StrokeStyle(StrokeStyle),
    Border(Border),
    Transition(Transition),
    Shadow(Shadows),
    Gradient(Vec<Part<Stop>>),
    Typography(Box<Typography>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionUnit {
    Px,
    Rem,
}

/// `{value, unit}` (§8.2).
#[derive(Debug, Clone, PartialEq)]
pub struct Dimension {
    pub value: Part<Located<f64>>,
    pub unit: Part<Located<DimensionUnit>>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DurationUnit {
    Ms,
    S,
}

/// `{value, unit}` (§8.5).
#[derive(Debug, Clone, PartialEq)]
pub struct Duration {
    pub value: Part<Located<f64>>,
    pub unit: Part<Located<DurationUnit>>,
    pub span: Span,
}

/// A family or a list of them, most preferred first (§8.3).
#[derive(Debug, Clone, PartialEq)]
pub struct FontFamily {
    pub families: Vec<Part<Located<String>>>,
    /// Whether it was written as a list.
    pub list: bool,
    pub span: Span,
}

/// A weight from 1 to 1000, and the §8.4 name it was written as.
#[derive(Debug, Clone, PartialEq)]
pub struct FontWeight {
    pub weight: f64,
    pub name: Option<&'static str>,
    pub span: Span,
}

/// `[P1x, P1y, P2x, P2y]`, x from 0 to 1 (§8.6).
#[derive(Debug, Clone, PartialEq)]
pub struct CubicBezier {
    pub points: [Part<Located<f64>>; 4],
    pub span: Span,
}

/// A keyword of §9.3, or dashes.
#[derive(Debug, Clone, PartialEq)]
pub enum StrokeStyle {
    Keyword(Located<&'static str>),
    Dashes { dash_array: Vec<Part<Dimension>>, line_cap: Part<Located<&'static str>>, span: Span },
}

/// `{color, width, style}` (§9.4).
#[derive(Debug, Clone, PartialEq)]
pub struct Border {
    pub color: Part<ColorValue>,
    pub width: Part<Dimension>,
    pub style: Part<StrokeStyle>,
    pub span: Span,
}

/// `{duration, delay, timingFunction}` (§9.5).
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    pub duration: Part<Duration>,
    pub delay: Part<Duration>,
    pub timing_function: Part<CubicBezier>,
    pub span: Span,
}

/// One shadow (§9.6); `inset` absent is `false`.
#[derive(Debug, Clone, PartialEq)]
pub struct Shadow {
    pub color: Part<ColorValue>,
    pub offset_x: Part<Dimension>,
    pub offset_y: Part<Dimension>,
    pub blur: Part<Dimension>,
    pub spread: Part<Dimension>,
    pub inset: Option<Part<Located<bool>>>,
    pub span: Span,
}

/// A shadow value: one object, or a list whose items are shadows or
/// references to single shadows (§9.6).
#[derive(Debug, Clone, PartialEq)]
pub enum Shadows {
    One(Box<Shadow>),
    List(Vec<Part<Shadow>>),
}

/// A gradient stop (§9.7). `position` is kept as written; it reads as
/// clamped to 0..1.
#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    pub color: Part<ColorValue>,
    pub position: Part<Located<f64>>,
    pub span: Span,
}

impl Stop {
    /// The written position clamped to 0..1, as §9.7 reads it.
    pub fn clamped_position(&self) -> Option<f64> {
        self.position.literal().map(|p| p.value.clamp(0.0, 1.0))
    }
}

/// `{fontFamily, fontSize, fontWeight, letterSpacing, lineHeight}` (§9.8).
#[derive(Debug, Clone, PartialEq)]
pub struct Typography {
    pub font_family: Part<FontFamily>,
    pub font_size: Part<Dimension>,
    pub font_weight: Part<FontWeight>,
    pub letter_spacing: Part<Dimension>,
    pub line_height: Part<Located<f64>>,
    pub span: Span,
}

/// The JSON of a token file (D4601).
pub fn parse(text: &str) -> Result<JsonNode, Finding> {
    tree::parse(text, MAX_DEPTH)
        .map_err(|error| Finding::new(INVALID_JSON, format!("{error}."), (error.offset, error.offset)))
}

/// The text and JSON of a token file's bytes (D4601 when not UTF-8).
pub fn parse_bytes(bytes: &[u8]) -> Result<(&str, JsonNode), Finding> {
    let text = std::str::from_utf8(bytes).map_err(|error| {
        let at = error.valid_up_to();
        Finding::new(INVALID_JSON, "A token file is UTF-8.", (at, at))
    })?;
    Ok((text, parse(text)?))
}

/// What a curly alias may name outside the file: the type of the token at
/// `path` and whether its value is a list, or `None`.
pub type Outside<'a> = &'a dyn Fn(&[String]) -> Option<(TokenType, bool)>;

/// Reads a parsed token file.
pub fn read(root: &JsonNode) -> Read<'_> {
    fn nothing(_: &[String]) -> Option<(TokenType, bool)> {
        None
    }
    read_in(root, &nothing)
}

/// [`read`], where an alias whose first segment names nothing at the
/// file's top names the token `outside` gives, if it gives one; a group of
/// the file is never completed from outside.
pub fn read_in<'j>(root: &'j JsonNode, outside: Outside<'_>) -> Read<'j> {
    read_parts(root, outside, true)
}

/// Structural and inheritance facts needed before the inherited children
/// exist. Token type/value/alias checks run on the materialized document.
pub(super) fn read_groups<'j>(root: &'j JsonNode, outside: Outside<'_>) -> Read<'j> {
    read_parts(root, outside, false)
}

fn read_parts<'j>(root: &'j JsonNode, outside: Outside<'_>, values: bool) -> Read<'j> {
    let mut read = read_structure(root, None);
    if !read.document.groups.is_empty() {
        if values {
            Linker::run(&mut read.document, &mut read.findings, outside);
        } else {
            Linker::groups(&mut read.document, &mut read.findings, outside);
        }
    }
    read
}

/// Unlinked written groups, with pure `$ref` objects classified against
/// the previous effective tree during inheritance materialization.
pub(super) fn read_structure<'j>(
    root: &'j JsonNode,
    references: Option<&BTreeMap<String, bool>>,
) -> Read<'j> {
    let mut findings = Vec::new();
    repeated_names(root, &mut findings);
    let mut classes = classify_refs(root);
    if let Some(references) = references {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if let Some(class) = classes.get_mut(&node.span)
                && let Some(reference) = node.get("$ref").and_then(JsonNode::as_str)
                && let Some(known) = references.get(reference)
            {
                *class = *known;
            }
            if let Some(members) = node.members() {
                stack.extend(members.iter().map(|m| &m.value));
            }
        }
    }
    let mut builder = Builder { classes, schema: None, groups: Vec::new(), tokens: Vec::new(), findings };
    if root.members().is_some() {
        builder.group(root, None, Vec::new(), root.span);
    } else {
        builder.refuse(STRUCTURE, "A token file is a JSON object: its root group (§6).", root.span);
    }
    let Builder { schema, groups, tokens, findings, .. } = builder;
    Read { document: Document { root, schema, groups, tokens }, findings }
}

/// The target classes of the original source pointers in a provisional
/// merged tree. Provisional findings are not the final acceptance gate.
pub(super) fn reference_classes(root: &JsonNode, references: &BTreeSet<String>) -> BTreeMap<String, bool> {
    let read = read_groups(root, &|_| None);
    let groups: BTreeSet<Span> = read.document.groups.iter().map(|g| g.span).collect();
    references
        .iter()
        .map(|text| {
            let token = ref_pointer(text)
                .ok()
                .and_then(|p| p.resolve(root))
                .is_none_or(|node| !groups.contains(&node.span));
            (text.clone(), token)
        })
        .collect()
}

/// Whether each `$ref` object without `$value` and without children is a
/// token (`true`) or a group: it is a token when its pointer names a token
/// or a place inside one, a group when it names a group. A chain of such
/// objects takes the class of its end; an unresolvable one, or one in a
/// cycle, counts as a token, so its reference is reported.
fn classify_refs(root: &JsonNode) -> BTreeMap<Span, bool> {
    let mut tokens: BTreeMap<usize, usize> = BTreeMap::new();
    let mut groups: BTreeSet<Span> = BTreeSet::from([root.span]);
    let mut pending: Vec<(Span, Option<Span>)> = Vec::new();
    let mut stack = vec![root];
    while let Some(group) = stack.pop() {
        for member in group.members().unwrap_or_default() {
            let node = &member.value;
            let Some(members) = node.members() else { continue };
            let plain = members.iter().all(|m| m.name.starts_with('$'));
            if node.get("$value").is_some() {
                tokens.insert(node.span.0, node.span.1);
            } else if plain && node.get("$ref").is_some() {
                let target = node
                    .get("$ref")
                    .and_then(JsonNode::as_str)
                    .and_then(|text| ref_pointer(text).ok())
                    .and_then(|pointer| pointer.resolve(root))
                    .map(|target| target.span);
                pending.push((node.span, target));
            } else if !member.name.starts_with('$') || member.name == "$root" {
                groups.insert(node.span);
                stack.push(node);
            }
        }
    }
    let inside_token =
        |span: Span| tokens.range(..=span.0).next_back().is_some_and(|(_, &end)| span.1 <= end);
    let waiting: BTreeSet<Span> = pending.iter().map(|(span, _)| *span).collect();
    let mut classes = BTreeMap::new();
    loop {
        let mut changed = false;
        for &(span, target) in &pending {
            if classes.contains_key(&span) {
                continue;
            }
            let class = match target {
                None => Some(true),
                Some(target) if inside_token(target) => Some(true),
                Some(target) if groups.contains(&target) => Some(false),
                Some(target) if waiting.contains(&target) => classes.get(&target).copied(),
                Some(_) => Some(true),
            };
            if let Some(class) = class {
                classes.insert(span, class);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (span, _) in pending {
        classes.entry(span).or_insert(true);
    }
    classes
}

enum Kind {
    Group,
    Token,
}

struct Builder<'j> {
    classes: BTreeMap<Span, bool>,
    schema: Option<Located<String>>,
    groups: Vec<Group<'j>>,
    tokens: Vec<Token<'j>>,
    findings: Vec<Finding>,
}

impl<'j> Builder<'j> {
    fn refuse(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.findings.push(Finding::new(code, message, span));
    }

    fn kind(&self, node: &JsonNode) -> Option<Kind> {
        let members = node.members()?;
        if node.get("$value").is_some() {
            return Some(Kind::Token);
        }
        let plain = members.iter().all(|m| m.name.starts_with('$'));
        if plain && node.get("$ref").is_some() && self.classes.get(&node.span) == Some(&true) {
            return Some(Kind::Token);
        }
        Some(Kind::Group)
    }

    /// A group and, depth first in document order, its members. Depth is
    /// bounded by the JSON's own nesting limit.
    fn group(
        &mut self,
        node: &'j JsonNode,
        parent: Option<GroupId>,
        path: Vec<String>,
        name_span: Span,
    ) -> GroupId {
        let id = GroupId(self.groups.len());
        self.groups.push(Group {
            path: path.clone(),
            span: node.span,
            name_span,
            parent,
            declared_type: None,
            meta: Meta::default(),
            extends: None,
            base: None,
            children: Vec::new(),
        });
        let mut declared_type = None;
        let mut meta = Meta::default();
        let mut extends: Option<Reference> = None;
        let mut children = Vec::new();
        for member in node.members().unwrap_or_default() {
            let value = &member.value;
            match member.name.as_str() {
                "$type" => declared_type = self.type_name(value),
                "$description" | "$deprecated" | "$extensions" => self.meta(&member.name, value, &mut meta),
                "$extends" | "$ref" => {
                    if extends.is_some() {
                        self.refuse(
                            STRUCTURE,
                            "A group inherits from one group: `$extends` or `$ref`, not both.",
                            member.name_span,
                        );
                        continue;
                    }
                    extends = self.base_reference(&member.name, value);
                }
                "$schema" if parent.is_none() => match value.as_str() {
                    Some(text) => self.schema = Some(Located { value: text.to_string(), span: value.span }),
                    None => self.refuse(STRUCTURE, "`$schema` is a text.", value.span),
                },
                "$root" => match self.kind(value) {
                    Some(Kind::Token) => {
                        let token = self.token(value, id, extend(&path, "$root"), member.name_span);
                        children.push((member.name.clone(), Child::Token(token)));
                    }
                    _ => self.refuse(
                        STRUCTURE,
                        "`$root` is a token: an object with `$value` (§6.2).",
                        value.span,
                    ),
                },
                name if name.starts_with('$') => self.refuse(
                    STRUCTURE,
                    format!(
                        "`{name}` is not a group property, and a name never starts with `$` (§5.1.1, §6.3)."
                    ),
                    member.name_span,
                ),
                name => {
                    if name.contains(['{', '}', '.']) {
                        self.refuse(
                            STRUCTURE,
                            format!("`{name}` is not a name: a name has no `{{`, `}}` or `.` (§5.1.1)."),
                            member.name_span,
                        );
                        continue;
                    }
                    let child = match self.kind(value) {
                        None => {
                            self.refuse(
                                STRUCTURE,
                                format!("`{name}` is a group or a token: an object."),
                                value.span,
                            );
                            continue;
                        }
                        Some(Kind::Token) => {
                            Child::Token(self.token(value, id, extend(&path, name), member.name_span))
                        }
                        Some(Kind::Group) => {
                            Child::Group(self.group(value, Some(id), extend(&path, name), member.name_span))
                        }
                    };
                    children.push((name.to_string(), child));
                }
            }
        }
        if let Some(group) = self.groups.get_mut(id.0) {
            group.declared_type = declared_type;
            group.meta = meta;
            group.extends = extends;
            group.children = children;
        }
        id
    }

    fn token(&mut self, node: &'j JsonNode, group: GroupId, path: Vec<String>, name_span: Span) -> TokenId {
        let mut declared_type = None;
        let mut meta = Meta::default();
        let mut raw = None;
        for member in node.members().unwrap_or_default() {
            let value = &member.value;
            match member.name.as_str() {
                "$value" | "$ref" if raw.is_some() => {
                    self.refuse(STRUCTURE, "A token has `$value` or `$ref`, not both.", member.name_span);
                }
                "$value" => raw = Some(Raw::Value(value)),
                "$ref" => {
                    let mut decoded = Decoded::default();
                    let reference = match value.as_str() {
                        Some(text) => ref_pointer(text)
                            .map(|pointer| Reference::Pointer { pointer, span: node.span })
                            .map_err(|message| decoded.refuse(REFERENCE, message, value.span))
                            .ok(),
                        None => {
                            decoded.refuse(REFERENCE, "`$ref` is a text: `#/…`.", value.span);
                            None
                        }
                    };
                    self.findings.extend(decoded.findings);
                    raw = reference.map(Raw::Ref);
                }
                "$type" => declared_type = self.type_name(value),
                "$description" | "$deprecated" | "$extensions" => self.meta(&member.name, value, &mut meta),
                name if name.starts_with('$') => self.refuse(
                    STRUCTURE,
                    format!("`{name}` is not a token property (§5.2)."),
                    member.name_span,
                ),
                name => self.refuse(
                    STRUCTURE,
                    format!("A token has no children, but `{name}` sits beside its `$value` (§6.1)."),
                    member.name_span,
                ),
            }
        }
        let id = TokenId(self.tokens.len());
        self.tokens.push(Token {
            path,
            span: node.span,
            name_span,
            group,
            declared_type,
            meta,
            raw,
            ty: None,
            alias: None,
            is_list: false,
            value: None,
            references: Vec::new(),
        });
        id
    }

    fn type_name(&mut self, value: &JsonNode) -> Option<Located<TokenType>> {
        match value.as_str().map(|text| (text, TokenType::from_name(text))) {
            Some((_, Some(ty))) => Some(Located { value: ty, span: value.span }),
            Some((text, None)) => {
                self.refuse(STRUCTURE, format!("`{text}` is not a type of the Format (§8, §9)."), value.span);
                None
            }
            None => {
                self.refuse(STRUCTURE, "`$type` is a text.", value.span);
                None
            }
        }
    }

    fn meta(&mut self, name: &str, value: &'j JsonNode, meta: &mut Meta<'j>) {
        match (name, &value.kind) {
            ("$description", JsonKind::String(text)) => {
                meta.description = Some(Located { value: text.clone(), span: value.span });
            }
            ("$deprecated", JsonKind::Bool(yes)) => {
                let value_ = if *yes { Deprecated::Yes } else { Deprecated::No };
                meta.deprecated = Some(Located { value: value_, span: value.span });
            }
            ("$deprecated", JsonKind::String(text)) => {
                meta.deprecated =
                    Some(Located { value: Deprecated::Because(text.clone()), span: value.span });
            }
            ("$extensions", JsonKind::Object(_)) => meta.extensions = Some(value),
            ("$description", _) => self.refuse(STRUCTURE, "`$description` is a text (§5.2.1).", value.span),
            ("$deprecated", _) => {
                self.refuse(STRUCTURE, "`$deprecated` is `true`, `false` or a text (§5.2.4).", value.span);
            }
            _ => self.refuse(STRUCTURE, "`$extensions` is an object of vendor data (§5.2.3).", value.span),
        }
    }

    /// The reference of `$extends` (an alias or a `#/…` text, §6.4.5) or of
    /// a group's `$ref` (a `#/…` text, §6.4.8).
    fn base_reference(&mut self, name: &str, value: &JsonNode) -> Option<Reference> {
        let Some(text) = value.as_str() else {
            self.refuse(REFERENCE, format!("`{name}` is a text that names a group."), value.span);
            return None;
        };
        if name == "$extends"
            && let Some(path) = alias_path(text)
        {
            return match path {
                Ok(path) => Some(Reference::Alias { path, span: value.span }),
                Err(message) => {
                    self.refuse(REFERENCE, message, value.span);
                    None
                }
            };
        }
        match ref_pointer(text) {
            Ok(pointer) => Some(Reference::Pointer { pointer, span: value.span }),
            Err(message) => {
                self.refuse(REFERENCE, message, value.span);
                None
            }
        }
    }
}

fn extend(path: &[String], name: &str) -> Vec<String> {
    let mut path = path.to_vec();
    path.push(name.to_string());
    path
}

fn path_text(path: &[String]) -> String {
    path.join(".")
}

/// Where a reference lands.
#[derive(Debug, Clone, Copy)]
enum Target<'j> {
    Token(TokenId),
    Group(GroupId),
    /// A place inside a token's `$value`.
    Part(&'j JsonNode),
    /// A token outside the file: its type and whether its value is a list.
    Outside(TokenType, bool),
}

#[derive(Debug, Clone, Copy)]
enum Slot {
    Group(GroupId),
    TokenObject(TokenId),
    TokenValue(TokenId),
}

/// A reference followed to the literal it ends at, and the token it named
/// at its first step when that was a whole token.
#[derive(Clone, Copy)]
enum End<'j> {
    Literal(&'j JsonNode),
    Outside(TokenType, bool),
}

struct Followed<'j> {
    token: Option<TokenId>,
    end: End<'j>,
}

/// The second pass: bases, aliases, types and values, once every group and
/// token is known.
struct Linker<'d, 'j> {
    doc: &'d Document<'j>,
    slots: BTreeMap<Span, Slot>,
    /// Start → (end, token) of every token's `$value`.
    values: BTreeMap<usize, (usize, TokenId)>,
    names: Vec<BTreeMap<&'d str, Child>>,
    bases: Vec<Option<GroupId>>,
    outside: Outside<'d>,
    /// The type of the outside token each token's whole value aliases.
    external: Vec<Option<(TokenType, bool)>>,
    findings: Vec<Finding>,
}

impl<'d, 'j> Linker<'d, 'j> {
    fn groups(document: &mut Document<'j>, findings: &mut Vec<Finding>, outside: Outside<'_>) {
        let (bases, mut inherited) = {
            let mut linker = Linker::new(document, outside);
            linker.bases();
            (linker.bases, linker.findings)
        };
        findings.append(&mut inherited);
        for (group, base) in document.groups.iter_mut().zip(bases) {
            group.base = base;
        }
    }

    fn run(document: &mut Document<'j>, findings: &mut Vec<Finding>, outside: Outside<'_>) {
        let (bases, aliases, types, lists, values) = {
            let mut linker = Linker::new(document, outside);
            linker.bases();
            let (aliases, broken) = linker.aliases();
            let types = linker.types(&aliases, &broken);
            let lists = linker.lists(&aliases, &broken);
            let values = linker.values(&aliases, &broken, &types);
            findings.append(&mut linker.findings);
            (linker.bases, aliases, types, lists, values)
        };
        for (group, base) in document.groups.iter_mut().zip(bases) {
            group.base = base;
        }
        for ((((token, alias), ty), is_list), (value, references)) in
            document.tokens.iter_mut().zip(aliases).zip(types).zip(lists).zip(values)
        {
            token.alias = alias;
            token.ty = ty;
            token.is_list = is_list;
            token.value = value;
            token.references = references;
        }
    }

    fn new(doc: &'d Document<'j>, outside: Outside<'d>) -> Self {
        let mut slots = BTreeMap::new();
        let mut values = BTreeMap::new();
        for (index, group) in doc.groups.iter().enumerate() {
            slots.insert(group.span, Slot::Group(GroupId(index)));
        }
        for (index, token) in doc.tokens.iter().enumerate() {
            slots.insert(token.span, Slot::TokenObject(TokenId(index)));
            if let Some(Raw::Value(value)) = &token.raw {
                slots.insert(value.span, Slot::TokenValue(TokenId(index)));
                values.insert(value.span.0, (value.span.1, TokenId(index)));
            }
        }
        let names = doc
            .groups
            .iter()
            .map(|group| {
                let mut names = BTreeMap::new();
                for (name, child) in &group.children {
                    names.entry(name.as_str()).or_insert(*child);
                }
                names
            })
            .collect();
        Linker {
            doc,
            slots,
            values,
            names,
            bases: vec![None; doc.groups.len()],
            outside,
            external: vec![None; doc.tokens.len()],
            findings: Vec::new(),
        }
    }

    fn refuse(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.findings.push(Finding::new(code, message, span));
    }

    fn token(&self, id: TokenId) -> Option<&'d Token<'j>> {
        self.doc.tokens.get(id.0)
    }

    /// A member of a group, else of its base and the base's base (§6.4.2).
    fn find(&self, group: GroupId, name: &str) -> Option<Child> {
        let mut at = group;
        for _ in 0..=self.bases.len() {
            if let Some(child) = self.names.get(at.0).and_then(|names| names.get(name)) {
                return Some(*child);
            }
            at = self.bases.get(at.0).copied().flatten()?;
        }
        None
    }

    fn lookup(&self, path: &[String]) -> Option<Child> {
        let mut at = Child::Group(GroupId(0));
        for segment in path {
            let Child::Group(group) = at else { return None };
            at = self.find(group, segment)?;
        }
        Some(at)
    }

    fn target(&self, reference: &Reference) -> Result<Target<'j>, String> {
        match reference {
            Reference::Alias { path, .. } => match self.lookup(path) {
                Some(Child::Token(token)) => Ok(Target::Token(token)),
                Some(Child::Group(group)) => Ok(Target::Group(group)),
                None => match self.outside_of(path) {
                    Some((ty, list)) => Ok(Target::Outside(ty, list)),
                    None => Err(format!("`{}` names nothing in this file.", reference.text())),
                },
            },
            Reference::Pointer { pointer, .. } => {
                let node = pointer
                    .resolve(self.doc.root)
                    .ok_or_else(|| format!("`{}` names nothing in this document.", reference.text()))?;
                match self.slots.get(&node.span) {
                    Some(Slot::TokenObject(token) | Slot::TokenValue(token)) => Ok(Target::Token(*token)),
                    Some(Slot::Group(group)) => Ok(Target::Group(*group)),
                    None if self.inside_value(node.span) => Ok(Target::Part(node)),
                    None => {
                        Err(format!("`{}` names neither a token nor a part of a value.", reference.text()))
                    }
                }
            }
        }
    }

    /// The outside token an alias names: only when its first segment names
    /// nothing at the top.
    fn outside_of(&self, path: &[String]) -> Option<(TokenType, bool)> {
        let first = path.first()?;
        if self.find(GroupId(0), first).is_some() {
            return None;
        }
        (self.outside)(path)
    }

    fn inside_value(&self, span: Span) -> bool {
        self.values.range(..=span.0).next_back().is_some_and(|(_, &(end, _))| span.1 <= end)
    }

    /// Each group's base (§6.4): a group, not the group itself or one that
    /// contains it, and no cycle. Bases are found by the members as
    /// written, before any inheritance.
    fn bases(&mut self) {
        let doc = self.doc;
        let mut bases = vec![None; doc.groups.len()];
        for (index, group) in doc.groups.iter().enumerate() {
            let Some(reference) = &group.extends else { continue };
            match self.target(reference) {
                Ok(Target::Group(base)) if self.contains(base, GroupId(index)) => self.refuse(
                    REFERENCE,
                    format!("`{}` names this group or one that contains it.", reference.text()),
                    reference.span(),
                ),
                Ok(Target::Group(base)) => bases[index] = Some(base),
                Ok(_) => self.refuse(
                    REFERENCE,
                    format!("`{}` names a token; a group inherits from a group (§6.4).", reference.text()),
                    reference.span(),
                ),
                Err(message) => self.refuse(REFERENCE, message, reference.span()),
            }
        }
        let edges: Vec<Option<usize>> = bases.iter().map(|base| base.map(|g: GroupId| g.0)).collect();
        for cycle in cycles(&edges) {
            for &member in &cycle {
                let group = &doc.groups[member];
                let mut finding = Finding::new(
                    REFERENCE,
                    format!("`{}` inherits from itself through `$extends` (§6.4.4).", path_text(&group.path)),
                    group.name_span,
                );
                for &other in cycle.iter().filter(|&&other| other != member) {
                    let other = &doc.groups[other];
                    finding
                        .related
                        .push((format!("`{}` is in the cycle.", path_text(&other.path)), other.name_span));
                }
                self.findings.push(finding);
                bases[member] = None;
            }
        }
        for (index, group) in doc.groups.iter().enumerate() {
            let Some(local) = &group.declared_type else { continue };
            let mut base = bases[index];
            while let Some(id) = base {
                let inherited = &doc.groups[id.0];
                if let Some(ty) = &inherited.declared_type
                    && ty.value != local.value
                {
                    let mut finding = Finding::new(
                        REFERENCE,
                        "A group's local `$type` conflicts with its extended group's constraint (§6.7.3).",
                        local.span,
                    );
                    finding.related.push(("The inherited type constraint.".to_string(), ty.span));
                    self.findings.push(finding);
                    break;
                }
                base = bases[id.0];
            }
        }
        self.bases = bases;
    }

    /// Whether `outer` is `inner` or one of its ancestors.
    fn contains(&self, outer: GroupId, inner: GroupId) -> bool {
        let mut at = Some(inner);
        while let Some(group) = at {
            if group == outer {
                return true;
            }
            at = self.doc.groups.get(group.0).and_then(|g| g.parent);
        }
        false
    }

    /// The whole-value reference of a token, if its value is one.
    fn whole_reference(&mut self, token: &Token<'j>) -> Result<Option<Reference>, ()> {
        let node = match &token.raw {
            None => return Err(()),
            Some(Raw::Ref(reference)) => return Ok(Some(reference.clone())),
            Some(Raw::Value(node)) => node,
        };
        let mut decoded = Decoded::default();
        let reference = match ref_object(node, &mut decoded) {
            Some(reference) => reference,
            None => match node.as_str().and_then(alias_path) {
                Some(Ok(path)) => Some(Reference::Alias { path, span: node.span }),
                Some(Err(message)) => {
                    decoded.refuse(REFERENCE, message, node.span);
                    None
                }
                None => return Ok(None),
            },
        };
        let failed = !decoded.findings.is_empty();
        self.findings.append(&mut decoded.findings);
        if failed { Err(()) } else { Ok(reference) }
    }

    /// Each token's alias, one step, and whether its reference is broken;
    /// then every alias cycle, each member reported (§7.2.3).
    fn aliases(&mut self) -> (Vec<Option<TokenId>>, Vec<bool>) {
        let doc = self.doc;
        let count = doc.tokens.len();
        let mut aliases = vec![None; count];
        let mut broken = vec![false; count];
        for (index, token) in doc.tokens.iter().enumerate() {
            let reference = match self.whole_reference(token) {
                Ok(Some(reference)) => reference,
                Ok(None) => continue,
                Err(()) => {
                    broken[index] = true;
                    continue;
                }
            };
            match self.target(&reference) {
                Ok(Target::Token(target)) => aliases[index] = Some(target),
                Ok(Target::Outside(ty, list)) => self.external[index] = Some((ty, list)),
                Ok(Target::Part(_)) => {}
                Ok(Target::Group(_)) => {
                    broken[index] = true;
                    self.refuse(
                        REFERENCE,
                        format!("`{}` names a group, not a token (§6.2).", reference.text()),
                        reference.span(),
                    );
                }
                Err(message) => {
                    broken[index] = true;
                    self.refuse(REFERENCE, message, reference.span());
                }
            }
        }
        let edges: Vec<Option<usize>> = aliases.iter().map(|alias| alias.map(|t: TokenId| t.0)).collect();
        for cycle in cycles(&edges) {
            for &member in &cycle {
                let token = &doc.tokens[member];
                let mut finding = Finding::new(
                    REFERENCE,
                    format!("`{}` is part of a reference cycle (§7.2.3).", path_text(&token.path)),
                    token.name_span,
                );
                for &other in cycle.iter().filter(|&&other| other != member) {
                    let other = &doc.tokens[other];
                    finding
                        .related
                        .push((format!("`{}` is in the cycle.", path_text(&other.path)), other.name_span));
                }
                self.findings.push(finding);
                aliases[member] = None;
                broken[member] = true;
            }
        }
        (aliases, broken)
    }

    /// The type of a group's tokens that have no other: its own `$type`,
    /// else its base's, walking up the parents (§6.7.3).
    fn group_type(&self, group: GroupId) -> Option<TokenType> {
        let mut at = Some(group);
        while let Some(outer) = at {
            let mut base = Some(outer);
            for _ in 0..=self.bases.len() {
                let Some(id) = base else { break };
                if let Some(ty) = self.doc.groups.get(id.0).and_then(|g| g.declared_type.as_ref()) {
                    return Some(ty.value);
                }
                base = self.bases.get(id.0).copied().flatten();
            }
            at = self.doc.groups.get(outer.0).and_then(|g| g.parent);
        }
        None
    }

    /// The terminal shape is independent of an explicit type: `shadow`
    /// may be one value or an array. Resolve each alias edge once.
    fn lists(&self, aliases: &[Option<TokenId>], broken: &[bool]) -> Vec<bool> {
        let mut lists = vec![None; self.doc.tokens.len()];
        for start in 0..lists.len() {
            let mut chain = Vec::new();
            let mut at = start;
            let list = loop {
                if let Some(known) = lists[at] {
                    break known;
                }
                if broken[at] {
                    break false;
                }
                chain.push(at);
                if let Some((_, list)) = self.external[at] {
                    break list;
                }
                if let Some(next) = aliases[at] {
                    at = next.0;
                    continue;
                }
                let token = &self.doc.tokens[at];
                break match self.whole_reference_quiet(token).and_then(|r| self.follow(&r).ok()) {
                    Some(Followed { end: End::Outside(_, list), .. }) => list,
                    Some(Followed { end: End::Literal(node), .. }) => matches!(node.kind, JsonKind::Array(_)),
                    None => {
                        matches!(&token.raw, Some(Raw::Value(node)) if matches!(node.kind, JsonKind::Array(_)))
                    }
                };
            };
            for index in chain {
                lists[index] = Some(list);
            }
            lists[start] = Some(list);
        }
        lists.into_iter().map(|list| list.unwrap_or(false)).collect()
    }

    /// Every token's type (§5.2.2): declared, else its alias target's, else
    /// its groups'. A token whose reference is broken has none and no
    /// further finding.
    fn types(&mut self, aliases: &[Option<TokenId>], broken: &[bool]) -> Vec<Option<TokenType>> {
        let doc = self.doc;
        let count = doc.tokens.len();
        let mut types: Vec<Option<Option<TokenType>>> = vec![None; count];
        for start in 0..count {
            // Walk the alias chain (acyclic now) to a known or typed token,
            // then give the chain its type.
            let mut chain = Vec::new();
            let mut at = start;
            let ty = loop {
                if let Some(known) = types[at] {
                    break known;
                }
                let token = &doc.tokens[at];
                chain.push(at);
                if let Some(declared) = &token.declared_type {
                    break Some(declared.value);
                }
                if broken[at] {
                    break None;
                }
                match aliases[at] {
                    Some(next) => at = next.0,
                    None => {
                        break self.external[at].map(|(ty, _)| ty).or_else(|| self.group_type(token.group));
                    }
                }
            };
            for index in chain.into_iter().rev() {
                let own = doc.tokens[index].declared_type.as_ref().map(|d| d.value);
                types[index] = Some(own.or(if broken[index] { None } else { ty }));
            }
        }
        let types: Vec<Option<TokenType>> = types.into_iter().map(Option::flatten).collect();
        for (index, token) in doc.tokens.iter().enumerate() {
            // A token that aliases another has no type only through it,
            // and the target carries the finding.
            if broken[index] || (aliases[index].is_some() && types[index].is_none()) {
                continue;
            }
            if types[index].is_none() {
                self.refuse(
                    STRUCTURE,
                    format!(
                        "`{}` has no type: neither it, the token it aliases nor a group around it has `$type` (§5.2.2).",
                        path_text(&token.path)
                    ),
                    token.name_span,
                );
            }
            if let (Some(declared), Some(target)) = (&token.declared_type, aliases[index])
                && let Some(target_type) = types[target.0].filter(|&t| t != declared.value)
            {
                let target_path = path_text(&doc.tokens[target.0].path);
                self.refuse(
                    REFERENCE,
                    format!(
                        "`{}` is a `{}` but aliases `{target_path}`, a `{}`.",
                        path_text(&token.path),
                        declared.value.name(),
                        target_type.name()
                    ),
                    declared.span,
                );
            }
            if let (Some(declared), Some((outside, _))) = (&token.declared_type, self.external[index])
                && outside != declared.value
            {
                let target = self.whole_reference_quiet(token).map(|r| r.text()).unwrap_or_default();
                self.refuse(
                    REFERENCE,
                    format!(
                        "`{}` is a `{}` but aliases `{target}` of the package, a `{}`.",
                        path_text(&token.path),
                        declared.value.name(),
                        outside.name()
                    ),
                    declared.span,
                );
            }
        }
        types
    }

    /// Every typed token's decoded value and the references inside it.
    #[allow(clippy::type_complexity)]
    fn values(
        &mut self,
        aliases: &[Option<TokenId>],
        broken: &[bool],
        types: &[Option<TokenType>],
    ) -> Vec<(Option<Value>, Vec<(Reference, Option<TokenId>)>)> {
        let doc = self.doc;
        let mut out = Vec::with_capacity(doc.tokens.len());
        for (index, token) in doc.tokens.iter().enumerate() {
            let (Some(ty), false) = (types[index], broken[index]) else {
                out.push((None, Vec::new()));
                continue;
            };
            let whole = match self.whole_reference_quiet(token) {
                Some(reference) => reference,
                None => {
                    let Some(Raw::Value(node)) = &token.raw else {
                        out.push((None, Vec::new()));
                        continue;
                    };
                    let mut decoded = Decoded::default();
                    let value = decode(ty, node, &mut decoded);
                    let failed = !decoded.findings.is_empty();
                    self.findings.append(&mut decoded.findings);
                    let mut references = Vec::new();
                    for pending in &decoded.pending {
                        references.push((pending.reference.clone(), self.check(pending, types)));
                    }
                    out.push((if failed { None } else { value }, references));
                    continue;
                }
            };
            // A pointer to a part of a value reads as the token's own type.
            if aliases[index].is_none() && self.external[index].is_none() {
                match self.follow(&whole) {
                    Ok(Followed { end: End::Literal(node), .. }) if literal_is(ty, node) => {}
                    Ok(Followed { end: End::Outside(outside, _), .. }) if outside == ty => {}
                    Ok(_) => self.refuse(
                        REFERENCE,
                        format!("`{}` does not name a `{}`.", whole.text(), ty.name()),
                        whole.span(),
                    ),
                    Err(message) => self.refuse(REFERENCE, message, whole.span()),
                }
            }
            out.push((Some(Value::Alias(whole.clone())), vec![(whole, aliases[index])]));
        }
        out
    }

    /// [`Self::whole_reference`] for a token already reported on.
    fn whole_reference_quiet(&self, token: &Token<'j>) -> Option<Reference> {
        match &token.raw {
            Some(Raw::Ref(reference)) => Some(reference.clone()),
            Some(Raw::Value(node)) => {
                let mut scratch = Decoded::default();
                match ref_object(node, &mut scratch) {
                    Some(reference) => reference,
                    None => match node.as_str().and_then(alias_path) {
                        Some(Ok(path)) => Some(Reference::Alias { path, span: node.span }),
                        _ => None,
                    },
                }
            }
            None => None,
        }
    }

    /// Checks a reference inside a value against what it must name, and
    /// gives the whole token it names, if it names one.
    fn check(&mut self, pending: &super::Pending, types: &[Option<TokenType>]) -> Option<TokenId> {
        let reference = &pending.reference;
        let followed = match self.follow(reference) {
            Ok(followed) => followed,
            Err(message) => {
                self.refuse(REFERENCE, message, reference.span());
                return None;
            }
        };
        let is_list = match followed.end {
            End::Literal(node) => matches!(node.kind, JsonKind::Array(_)),
            End::Outside(_, list) => list,
        };
        let typed = |want: TokenType| match (&followed.end, followed.token) {
            (End::Outside(ty, _), _) => *ty == want,
            (_, Some(token)) => types[token.0].is_none_or(|ty| ty == want),
            (End::Literal(node), None) => literal_is(want, node),
        };
        let (ok, what) = match pending.expect {
            Expect::Type(ty) => (typed(ty), format!("a `{}`", ty.name())),
            Expect::Single(ty) => (!is_list && typed(ty), format!("one `{}`", ty.name())),
            Expect::Literal(what, test) => {
                (matches!(followed.end, End::Literal(node) if test(node)), what.to_string())
            }
        };
        if !ok {
            self.refuse(REFERENCE, format!("`{}` does not name {what}.", reference.text()), reference.span());
        }
        followed.token
    }

    /// Follows a reference through tokens, `$ref` objects and aliases to
    /// the literal it ends at. Every step lands on a new place, else the
    /// chain is a cycle (§7.2.3).
    fn follow(&self, reference: &Reference) -> Result<Followed<'j>, String> {
        let mut visited = BTreeSet::new();
        let mut first = None;
        let mut current = reference.clone();
        let mut hop = 0usize;
        loop {
            let node = match self.target(&current)? {
                Target::Token(token) => {
                    if hop == 0 {
                        first = Some(token);
                    }
                    let Some(token) = self.token(token) else {
                        return Err(format!("`{}` names nothing in this file.", current.text()));
                    };
                    match &token.raw {
                        Some(Raw::Value(value)) => *value,
                        Some(Raw::Ref(next)) => {
                            if !visited.insert(token.span) {
                                return Err(format!(
                                    "`{}` is part of a reference cycle (§7.2.3).",
                                    reference.text()
                                ));
                            }
                            current = next.clone();
                            hop += 1;
                            continue;
                        }
                        None => return Err(format!("`{}` names a token without a value.", current.text())),
                    }
                }
                Target::Group(_) => {
                    return Err(format!("`{}` names a group, not a token (§6.2).", current.text()));
                }
                Target::Part(node) => node,
                Target::Outside(ty, list) => {
                    return Ok(Followed { token: first, end: End::Outside(ty, list) });
                }
            };
            if !visited.insert(node.span) {
                return Err(format!("`{}` is part of a reference cycle (§7.2.3).", reference.text()));
            }
            let mut scratch = Decoded::default();
            if let Some(next) = ref_object(node, &mut scratch) {
                current =
                    next.ok_or_else(|| format!("`{}` leads to a malformed `$ref`.", reference.text()))?;
            } else if let Some(Ok(path)) = node.as_str().and_then(alias_path) {
                current = Reference::Alias { path, span: node.span };
            } else {
                return Ok(Followed { token: first, end: End::Literal(node) });
            }
            hop += 1;
        }
    }
}

/// The cycles of a graph in which each node has at most one edge, each
/// cycle's nodes in path order; nodes are indices.
fn cycles(edges: &[Option<usize>]) -> Vec<Vec<usize>> {
    let next = |node: usize| edges.get(node).copied().flatten();
    let mut state = vec![0u8; edges.len()];
    let mut found = Vec::new();
    for start in 0..edges.len() {
        let mut path = Vec::new();
        let mut at = Some(start);
        while let Some(node) = at {
            match state.get(node) {
                Some(0) => {
                    state[node] = 1;
                    path.push(node);
                    at = next(node);
                }
                Some(1) => {
                    if let Some(position) = path.iter().position(|&n| n == node) {
                        found.push(path[position..].to_vec());
                    }
                    break;
                }
                _ => break,
            }
        }
        for node in path {
            state[node] = 2;
        }
    }
    found
}

/// Whether a literal reads as a value of `ty`; references inside it are
/// not followed.
fn literal_is(ty: TokenType, node: &JsonNode) -> bool {
    let mut scratch = Decoded::default();
    decode(ty, node, &mut scratch).is_some() && scratch.findings.is_empty()
}

/// Decodes a literal `$value` by its type (§8, §9), D4603 when it does not
/// match. References inside it go to `out.pending`.
pub fn decode(ty: TokenType, node: &JsonNode, out: &mut Decoded) -> Option<Value> {
    Some(match ty {
        TokenType::Color => Value::Color(color::decode(node, out)?),
        TokenType::Dimension => Value::Dimension(dimension(node, out)?),
        TokenType::FontFamily => Value::FontFamily(font_family(node, out)?),
        TokenType::FontWeight => Value::FontWeight(font_weight(node, out)?),
        TokenType::Duration => Value::Duration(duration(node, out)?),
        TokenType::CubicBezier => Value::CubicBezier(cubic_bezier(node, out)?),
        TokenType::Number => Value::Number(number(node, "A number token", out)?),
        TokenType::StrokeStyle => Value::StrokeStyle(stroke_style(node, out)?),
        TokenType::Border => Value::Border(border(node, out)?),
        TokenType::Transition => Value::Transition(transition(node, out)?),
        TokenType::Shadow => Value::Shadow(shadows(node, out)?),
        TokenType::Gradient => Value::Gradient(gradient(node, out)?),
        TokenType::Typography => Value::Typography(Box::new(typography(node, out)?)),
    })
}

/// Checks an object value's fields: each of `required`, and nothing but
/// them and `optional` (§9.2). `None` when it is no object or misses a
/// field; an unknown field is reported and decoding goes on.
fn fields(
    node: &JsonNode,
    what: &str,
    required: &[&str],
    optional: &[&str],
    out: &mut Decoded,
) -> Option<()> {
    let list = |names: &[&str]| names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
    let Some(members) = node.members() else {
        out.refuse(VALUE, format!("A {what} is an object with {}.", list(required)), node.span);
        return None;
    };
    for member in members {
        if !required.contains(&member.name.as_str()) && !optional.contains(&member.name.as_str()) {
            out.refuse(
                VALUE,
                format!("`{}` is not a field of a {what} (§9.2).", member.name),
                member.name_span,
            );
        }
    }
    let missing: Vec<&str> = required.iter().copied().filter(|name| node.get(name).is_none()).collect();
    if !missing.is_empty() {
        out.refuse(VALUE, format!("A {what} has {}.", list(&missing)), node.span);
        return None;
    }
    Some(())
}

fn is_number(node: &JsonNode) -> bool {
    matches!(node.kind, JsonKind::Number(_))
}

fn is_unit_number(node: &JsonNode) -> bool {
    matches!(node.kind, JsonKind::Number(x) if (0.0..=1.0).contains(&x))
}

fn is_text(node: &JsonNode) -> bool {
    matches!(node.kind, JsonKind::String(_))
}

fn is_bool(node: &JsonNode) -> bool {
    matches!(node.kind, JsonKind::Bool(_))
}

fn is_stop(node: &JsonNode) -> bool {
    let mut scratch = Decoded::default();
    stop(node, &mut scratch).is_some() && scratch.findings.is_empty()
}

fn number(node: &JsonNode, what: &str, out: &mut Decoded) -> Option<Located<f64>> {
    match node.kind {
        JsonKind::Number(x) => Some(Located { value: x, span: node.span }),
        _ => {
            out.refuse(VALUE, format!("{what} is a number."), node.span);
            None
        }
    }
}

/// The name in `names` that `node` is, for keyword values.
fn keyword(node: &JsonNode, names: &[&'static str]) -> Option<Located<&'static str>> {
    let text = node.as_str()?;
    names.iter().find(|&&name| name == text).map(|&name| Located { value: name, span: node.span })
}

fn number_part(node: &JsonNode, what: &'static str, out: &mut Decoded) -> Option<Part<Located<f64>>> {
    part(node, Expect::Literal("a number", is_number), false, out, |n, out| number(n, what, out))
}

fn dimension(node: &JsonNode, out: &mut Decoded) -> Option<Dimension> {
    let before = out.findings.len();
    fields(node, "dimension", &["value", "unit"], &[], out)?;
    let value = node.get("value").and_then(|n| number_part(n, "`value`", out));
    let unit = node.get("unit").and_then(|n| {
        part(n, Expect::Literal("`px` or `rem`", is_dimension_unit), false, out, |n, out| {
            let unit = match n.as_str() {
                Some("px") => DimensionUnit::Px,
                Some("rem") => DimensionUnit::Rem,
                _ => {
                    out.refuse(VALUE, "The `unit` of a dimension is `px` or `rem` (§8.2).", n.span);
                    return None;
                }
            };
            Some(Located { value: unit, span: n.span })
        })
    });
    if out.findings.len() > before {
        return None;
    }
    Some(Dimension { value: value?, unit: unit?, span: node.span })
}

fn is_dimension_unit(node: &JsonNode) -> bool {
    matches!(node.as_str(), Some("px" | "rem"))
}

fn duration(node: &JsonNode, out: &mut Decoded) -> Option<Duration> {
    let before = out.findings.len();
    fields(node, "duration", &["value", "unit"], &[], out)?;
    let value = node.get("value").and_then(|n| number_part(n, "`value`", out));
    let unit = node.get("unit").and_then(|n| {
        part(n, Expect::Literal("`ms` or `s`", is_duration_unit), false, out, |n, out| {
            let unit = match n.as_str() {
                Some("ms") => DurationUnit::Ms,
                Some("s") => DurationUnit::S,
                _ => {
                    out.refuse(VALUE, "The `unit` of a duration is `ms` or `s` (§8.5).", n.span);
                    return None;
                }
            };
            Some(Located { value: unit, span: n.span })
        })
    });
    if out.findings.len() > before {
        return None;
    }
    Some(Duration { value: value?, unit: unit?, span: node.span })
}

fn is_duration_unit(node: &JsonNode) -> bool {
    matches!(node.as_str(), Some("ms" | "s"))
}

fn font_family(node: &JsonNode, out: &mut Decoded) -> Option<FontFamily> {
    let family = |n: &JsonNode, out: &mut Decoded| match &n.kind {
        JsonKind::String(text) => Some(Located { value: text.clone(), span: n.span }),
        _ => {
            out.refuse(VALUE, "A font family is a text (§8.3).", n.span);
            None
        }
    };
    match &node.kind {
        JsonKind::String(text) => Some(FontFamily {
            families: vec![Part::Literal(Located { value: text.clone(), span: node.span })],
            list: false,
            span: node.span,
        }),
        JsonKind::Array(items) => {
            let before = out.findings.len();
            let families: Vec<_> = items
                .iter()
                .filter_map(|item| {
                    part(item, Expect::Literal("a font family name", is_text), false, out, family)
                })
                .collect();
            if out.findings.len() > before {
                return None;
            }
            Some(FontFamily { families, list: true, span: node.span })
        }
        _ => {
            out.refuse(VALUE, "A font family is a text or a list of texts (§8.3).", node.span);
            None
        }
    }
}

/// The weight names of §8.4, case-sensitive.
pub const WEIGHT_NAMES: [(&str, u16); 18] = [
    ("thin", 100),
    ("hairline", 100),
    ("extra-light", 200),
    ("ultra-light", 200),
    ("light", 300),
    ("normal", 400),
    ("regular", 400),
    ("book", 400),
    ("medium", 500),
    ("semi-bold", 600),
    ("demi-bold", 600),
    ("bold", 700),
    ("extra-bold", 800),
    ("ultra-bold", 800),
    ("black", 900),
    ("heavy", 900),
    ("extra-black", 950),
    ("ultra-black", 950),
];

fn font_weight(node: &JsonNode, out: &mut Decoded) -> Option<FontWeight> {
    let weight = match &node.kind {
        JsonKind::Number(x) if (1.0..=1000.0).contains(x) => {
            Some(FontWeight { weight: *x, name: None, span: node.span })
        }
        JsonKind::String(text) => {
            WEIGHT_NAMES.iter().find(|(name, _)| name == text).map(|&(name, weight)| FontWeight {
                weight: f64::from(weight),
                name: Some(name),
                span: node.span,
            })
        }
        _ => None,
    };
    if weight.is_none() {
        out.refuse(VALUE, "A font weight is a number from 1 to 1000 or a weight name of §8.4.", node.span);
    }
    weight
}

fn cubic_bezier(node: &JsonNode, out: &mut Decoded) -> Option<CubicBezier> {
    let Some(items) = node.items().filter(|items| items.len() == 4) else {
        out.refuse(VALUE, "A cubic Bézier is a list of four numbers (§8.6).", node.span);
        return None;
    };
    let before = out.findings.len();
    let mut points = Vec::with_capacity(4);
    for (index, item) in items.iter().enumerate() {
        let x = index % 2 == 0;
        let expect = if x {
            Expect::Literal("an x coordinate from 0 to 1", is_unit_number)
        } else {
            Expect::Literal("a number", is_number)
        };
        points.extend(part(item, expect, false, out, |n, out| {
            let point = number(n, "A control point coordinate", out)?;
            if x && !(0.0..=1.0).contains(&point.value) {
                out.refuse(VALUE, "An x coordinate of a cubic Bézier is from 0 to 1 (§8.6).", n.span);
                return None;
            }
            Some(point)
        }));
    }
    if out.findings.len() > before {
        return None;
    }
    let points: [Part<Located<f64>>; 4] = points.try_into().ok()?;
    Some(CubicBezier { points, span: node.span })
}

/// The stroke style keywords of §9.3.
pub const STROKE_KEYWORDS: [&str; 8] =
    ["solid", "dashed", "dotted", "double", "groove", "ridge", "outset", "inset"];

/// The line caps of §9.3.
pub const LINE_CAPS: [&str; 3] = ["round", "butt", "square"];

fn stroke_style(node: &JsonNode, out: &mut Decoded) -> Option<StrokeStyle> {
    if let JsonKind::String(_) = node.kind {
        let found = keyword(node, &STROKE_KEYWORDS);
        if found.is_none() {
            out.refuse(
                VALUE,
                "A stroke style is a keyword of §9.3 or an object with `dashArray` and `lineCap`.",
                node.span,
            );
        }
        return found.map(StrokeStyle::Keyword);
    }
    let before = out.findings.len();
    fields(node, "stroke style", &["dashArray", "lineCap"], &[], out)?;
    let mut dash_array = Vec::new();
    match node.get("dashArray").and_then(JsonNode::items) {
        Some(items) => {
            for item in items {
                dash_array.extend(part(item, Expect::Type(TokenType::Dimension), true, out, dimension));
            }
        }
        None => out.refuse(VALUE, "`dashArray` is a list of dimensions (§9.3).", node.span),
    }
    let line_cap = node.get("lineCap").and_then(|n| {
        part(n, Expect::Literal("a line cap", is_line_cap), false, out, |n, out| {
            let found = keyword(n, &LINE_CAPS);
            if found.is_none() {
                out.refuse(VALUE, "`lineCap` is `round`, `butt` or `square` (§9.3).", n.span);
            }
            found
        })
    });
    if out.findings.len() > before {
        return None;
    }
    Some(StrokeStyle::Dashes { dash_array, line_cap: line_cap?, span: node.span })
}

fn is_line_cap(node: &JsonNode) -> bool {
    keyword(node, &LINE_CAPS).is_some()
}

fn border(node: &JsonNode, out: &mut Decoded) -> Option<Border> {
    let before = out.findings.len();
    fields(node, "border", &["color", "width", "style"], &[], out)?;
    let color =
        node.get("color").and_then(|n| part(n, Expect::Type(TokenType::Color), true, out, color::decode));
    let width =
        node.get("width").and_then(|n| part(n, Expect::Type(TokenType::Dimension), true, out, dimension));
    let style = node
        .get("style")
        .and_then(|n| part(n, Expect::Type(TokenType::StrokeStyle), true, out, stroke_style));
    if out.findings.len() > before {
        return None;
    }
    Some(Border { color: color?, width: width?, style: style?, span: node.span })
}

fn transition(node: &JsonNode, out: &mut Decoded) -> Option<Transition> {
    let before = out.findings.len();
    fields(node, "transition", &["duration", "delay", "timingFunction"], &[], out)?;
    let duration_ =
        node.get("duration").and_then(|n| part(n, Expect::Type(TokenType::Duration), true, out, duration));
    let delay =
        node.get("delay").and_then(|n| part(n, Expect::Type(TokenType::Duration), true, out, duration));
    let timing = node
        .get("timingFunction")
        .and_then(|n| part(n, Expect::Type(TokenType::CubicBezier), true, out, cubic_bezier));
    if out.findings.len() > before {
        return None;
    }
    Some(Transition { duration: duration_?, delay: delay?, timing_function: timing?, span: node.span })
}

fn shadows(node: &JsonNode, out: &mut Decoded) -> Option<Shadows> {
    let Some(items) = node.items() else {
        return shadow(node, out).map(|s| Shadows::One(Box::new(s)));
    };
    let before = out.findings.len();
    let list: Vec<_> = items
        .iter()
        .filter_map(|item| part(item, Expect::Single(TokenType::Shadow), true, out, shadow))
        .collect();
    if out.findings.len() > before {
        return None;
    }
    Some(Shadows::List(list))
}

fn shadow(node: &JsonNode, out: &mut Decoded) -> Option<Shadow> {
    let before = out.findings.len();
    fields(node, "shadow", &["color", "offsetX", "offsetY", "blur", "spread"], &["inset"], out)?;
    let color =
        node.get("color").and_then(|n| part(n, Expect::Type(TokenType::Color), true, out, color::decode));
    let length = |name: &str, out: &mut Decoded| {
        node.get(name).and_then(|n| part(n, Expect::Type(TokenType::Dimension), true, out, dimension))
    };
    let (offset_x, offset_y, blur, spread) =
        (length("offsetX", out), length("offsetY", out), length("blur", out), length("spread", out));
    let inset = node.get("inset").map(|n| {
        part(n, Expect::Literal("a boolean", is_bool), false, out, |n, out| match n.kind {
            JsonKind::Bool(inset) => Some(Located { value: inset, span: n.span }),
            _ => {
                out.refuse(VALUE, "`inset` is `true` or `false` (§9.6).", n.span);
                None
            }
        })
    });
    if out.findings.len() > before {
        return None;
    }
    Some(Shadow {
        color: color?,
        offset_x: offset_x?,
        offset_y: offset_y?,
        blur: blur?,
        spread: spread?,
        inset: inset.flatten(),
        span: node.span,
    })
}

fn gradient(node: &JsonNode, out: &mut Decoded) -> Option<Vec<Part<Stop>>> {
    let Some(items) = node.items() else {
        out.refuse(VALUE, "A gradient is a list of stops (§9.7).", node.span);
        return None;
    };
    let before = out.findings.len();
    let stops: Vec<_> = items
        .iter()
        .filter_map(|item| part(item, Expect::Literal("a gradient stop", is_stop), true, out, stop))
        .collect();
    if out.findings.len() > before {
        return None;
    }
    Some(stops)
}

fn stop(node: &JsonNode, out: &mut Decoded) -> Option<Stop> {
    let before = out.findings.len();
    fields(node, "gradient stop", &["color", "position"], &[], out)?;
    let color =
        node.get("color").and_then(|n| part(n, Expect::Type(TokenType::Color), true, out, color::decode));
    let position = node.get("position").and_then(|n| {
        part(n, Expect::Type(TokenType::Number), true, out, |n, out| number(n, "`position`", out))
    });
    if out.findings.len() > before {
        return None;
    }
    Some(Stop { color: color?, position: position?, span: node.span })
}

fn typography(node: &JsonNode, out: &mut Decoded) -> Option<Typography> {
    let before = out.findings.len();
    let names = ["fontFamily", "fontSize", "fontWeight", "letterSpacing", "lineHeight"];
    fields(node, "typography value", &names, &[], out)?;
    let font_family_ = node
        .get("fontFamily")
        .and_then(|n| part(n, Expect::Type(TokenType::FontFamily), true, out, font_family));
    let font_size =
        node.get("fontSize").and_then(|n| part(n, Expect::Type(TokenType::Dimension), true, out, dimension));
    let font_weight_ = node
        .get("fontWeight")
        .and_then(|n| part(n, Expect::Type(TokenType::FontWeight), true, out, font_weight));
    let letter_spacing = node
        .get("letterSpacing")
        .and_then(|n| part(n, Expect::Type(TokenType::Dimension), true, out, dimension));
    let line_height = node.get("lineHeight").and_then(|n| {
        part(n, Expect::Type(TokenType::Number), true, out, |n, out| number(n, "`lineHeight`", out))
    });
    if out.findings.len() > before {
        return None;
    }
    Some(Typography {
        font_family: font_family_?,
        font_size: font_size?,
        font_weight: font_weight_?,
        letter_spacing: letter_spacing?,
        line_height: line_height?,
        span: node.span,
    })
}
