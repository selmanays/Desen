//! Borrowed canonical document fields. The native writer and its bounded
//! preflight consume this same projection; no document or expression copy is
//! needed to discover a collection's actual size.
use super::*;
use crate::eval::{
    env::EvalResult,
    limits::{self, ValueWork},
};

#[derive(Clone, Copy)]
pub(super) enum Part<'a> {
    V(&'a Value),
    T(&'a str),
    RawText(&'a Rc<str>),
    Sym(&'static str),
    Num(f64),
    Bool(bool),
    File(&'a crate::value::FileRef),
    Nil,
    Tree(&'a ThingTree),
    R(Fields<'a>),
    L(List<'a>),
    M(Map<'a>),
}
#[derive(Clone, Copy)]
pub(super) enum Fields<'a> {
    Folder(&'a Folder),
    Manifest(&'a Manifest),
    Contract(&'a Contract),
    Types(&'a TypeFile),
    Type(&'a TypeDecl),
    Field(&'a Field),
    Declaration(&'a MemberDecl),
    Param(&'a Param),
    Uses(&'a Section<Use>),
    Renames(&'a Section<Rename>),
    Use(&'a Use),
    Rename(&'a Rename),
    Member(&'a Member),
    Collection(&'a Collection),
    Axis(&'a Axis),
    Scope(&'a Scope),
    Group(&'a Group),
    Entry(&'a VarEntry),
    Mode(&'a ModeValue),
    Sample(&'a Sample),
    Page(&'a DesignPage),
    Point(&'a CanvasPlacement),
    Asset(&'a Asset),
    Vendored(&'a Vendored),
    FileNote(&'a FileNote),
    LineNote(&'a LineNote),
    Note(&'a Note),
    Thing(&'a ThingTree, ThingId),
}
#[derive(Clone, Copy)]
pub(super) enum List<'a> {
    Types(&'a [TypeDecl]),
    Declarations(&'a [MemberDecl]),
    Fields(&'a [Field]),
    Params(&'a [Param]),
    Uses(&'a [Use]),
    Renames(&'a [Rename]),
    Entries(&'a [VarEntry]),
    Groups(&'a [Group]),
    Modes(&'a [ModeValue]),
    Assets(&'a [Asset]),
    Texts(&'a [String]),
    Trees(&'a [ThingTree]),
    Children(&'a ThingTree, &'a [ThingId]),
}
#[derive(Clone, Copy)]
pub(super) enum Map<'a> {
    Collections(&'a BTreeMap<String, Collection>),
    Pages(&'a BTreeMap<String, DesignPage>),
    Templates(&'a BTreeMap<String, ThingTree>),
    Samples(&'a BTreeMap<String, Sample>),
    Vendors(&'a BTreeMap<String, Vendored>),
    Placements(&'a BTreeMap<String, CanvasPlacement>),
    Members(&'a [(String, Member)]),
    Arguments(&'a BTreeMap<String, Member>),
    Files(&'a [(String, Content)]),
}
fn optional<'a, T>(value: Option<&'a T>, f: impl FnOnce(&'a T) -> Fields<'a>) -> Part<'a> {
    value.map_or(Part::Nil, |v| Part::R(f(v)))
}
fn text_opt(value: &Option<String>) -> Part<'_> {
    value.as_deref().map_or(Part::Nil, Part::T)
}
fn value_opt(value: &Option<Value>) -> Part<'_> {
    value.as_ref().map_or(Part::Nil, Part::V)
}

impl<'a> Fields<'a> {
    pub(super) fn len(self) -> usize {
        let mut count = 0;
        let _: Result<(), std::convert::Infallible> = self.visit(|_, _| {
            count += 1;
            Ok(())
        });
        count
    }
    pub(super) fn visit<E>(self, mut f: impl FnMut(&str, Part<'a>) -> Result<(), E>) -> Result<(), E> {
        use Part::*;
        match self {
            Self::Folder(node) => {
                f("language", Num(node.package.language as f64))?;
                f("manifest", R(Fields::Manifest(&node.package.manifest)))?;
                f("contract", optional(node.package.contract.as_ref(), Fields::Contract))?;
                f("types", optional(node.package.types.as_ref(), Fields::Types))?;
                f("variables", M(Map::Collections(&node.package.variables)))?;
                f("pages", M(Map::Pages(&node.package.pages)))?;
                f("templates", M(Map::Templates(&node.package.templates)))?;
                f("samples", M(Map::Samples(&node.package.samples)))?;
                f("images", L(List::Assets(&node.images)))?;
                f("vectors", L(List::Assets(&node.vectors)))?;
                f("fonts", L(List::Assets(&node.fonts)))?;
                f("dependencies", M(Map::Vendors(&node.dependencies)))?;
                f("embedded", M(Map::Vendors(&node.embedded)))?;
            }
            Self::Manifest(node) => {
                f("owner", T(&node.owner))?;
                f("name", T(&node.name))?;
                f("options", M(Map::Members(&node.options)))?;
                f("uses", optional(node.uses.as_ref(), Fields::Uses))?;
                f("renames", optional(node.renames.as_ref(), Fields::Renames))?;
                f("note", optional(node.note.as_ref(), Fields::Note))?;
                f("file", optional(node.file.as_ref(), Fields::FileNote))?;
            }
            Self::Contract(node) => {
                f("types", L(List::Types(&node.types)))?;
                f("data", L(List::Declarations(&node.data)))?;
                f("actions", L(List::Declarations(&node.actions)))?;
                f("file", optional(node.file.as_ref(), Fields::FileNote))?;
            }
            Self::Types(node) => {
                f("types", L(List::Types(&node.types)))?;
                f("file", optional(node.file.as_ref(), Fields::FileNote))?;
            }
            Self::Type(node) => {
                f("name", T(&node.name))?;
                f("key", text_opt(&node.key))?;
                f("fields", L(List::Fields(&node.fields)))?;
                f("alias", value_opt(&node.alias))?;
                f("note", optional(node.note.as_ref(), Fields::Note))?;
            }
            Self::Field(node) => {
                f("name", T(&node.name))?;
                f("type", V(&node.ty))?;
                f("note", optional(node.note.as_ref(), Fields::LineNote))?;
            }
            Self::Declaration(node) => {
                f("name", T(&node.name))?;
                f("params", L(List::Params(&node.params)))?;
                f("result", V(&node.result))?;
                f("options", M(Map::Members(&node.options)))?;
                f("note", optional(node.note.as_ref(), Fields::Note))?;
            }
            Self::Param(node) => {
                f("name", T(&node.name))?;
                f("type", V(&node.ty))?;
            }
            Self::Uses(node) => {
                f("entries", L(List::Uses(&node.entries)))?;
                f("note", optional(node.note.as_ref(), Fields::Note))?;
            }
            Self::Renames(node) => {
                f("entries", L(List::Renames(&node.entries)))?;
                f("note", optional(node.note.as_ref(), Fields::Note))?;
            }
            Self::Use(node) => {
                f("alias", T(&node.alias))?;
                f("pin", T(&node.pin))?;
                f("note", optional(node.note.as_ref(), Fields::LineNote))?;
            }
            Self::Rename(node) => {
                f("kind", T(&node.kind))?;
                f("from", T(&node.from))?;
                f("to", T(&node.to))?;
                f("note", optional(node.note.as_ref(), Fields::LineNote))?;
            }
            Self::Member(node) => {
                f("value", V(&node.value))?;
                f("note", optional(node.note.as_ref(), Fields::LineNote))?;
            }
            Self::Collection(node) => {
                f("name", T(&node.name))?;
                f("type", V(&node.ty))?;
                f("axis", optional(node.axis.as_ref(), Fields::Axis))?;
                f("entries", L(List::Entries(&node.entries)))?;
                f("note", optional(node.note.as_ref(), Fields::Note))?;
                f("file", optional(node.file.as_ref(), Fields::FileNote))?;
                f("description", optional(node.meta.description.as_ref(), Fields::Member))?;
                f("deprecated", optional(node.meta.deprecated.as_ref(), Fields::Member))?;
                f("extensions", M(Map::Members(&node.meta.extensions)))?;
                f("groups", L(List::Groups(&node.groups)))?;
                f("scope", optional(node.scope.as_ref(), Fields::Scope))?;
            }
            Self::Axis(node) => {
                f("name", T(&node.name))?;
                f("modes", L(List::Texts(&node.modes)))?;
                f("note", optional(node.note.as_ref(), Fields::LineNote))?;
            }
            Self::Scope(node) => {
                f("strict", Bool(node.strict))?;
                f("paths", L(List::Texts(&node.paths)))?;
                f("note", optional(node.note.as_ref(), Fields::LineNote))?;
            }
            Self::Group(node) => {
                f("path", T(&node.path))?;
                f("description", optional(node.meta.description.as_ref(), Fields::Member))?;
                f("deprecated", optional(node.meta.deprecated.as_ref(), Fields::Member))?;
                f("extensions", M(Map::Members(&node.meta.extensions)))?;
                f("note", optional(node.note.as_ref(), Fields::Note))?;
            }
            Self::Entry(node) => {
                f("name", T(&node.name))?;
                f("value", V(&node.value))?;
                f("modes", node.modes.as_deref().map_or(Nil, |m| L(List::Modes(m))))?;
                f("note", optional(node.note.as_ref(), Fields::Note))?;
                f("description", optional(node.meta.description.as_ref(), Fields::Member))?;
                f("deprecated", optional(node.meta.deprecated.as_ref(), Fields::Member))?;
                f("extensions", M(Map::Members(&node.meta.extensions)))?;
            }
            Self::Mode(node) => {
                f("mode", T(&node.mode))?;
                f("value", V(&node.value))?;
                f("note", optional(node.note.as_ref(), Fields::LineNote))?;
            }
            Self::Sample(node) => {
                f("name", T(&node.name))?;
                f("options", M(Map::Members(&node.options)))?;
                f("note", optional(node.note.as_ref(), Fields::Note))?;
                f("file", optional(node.file.as_ref(), Fields::FileNote))?;
            }
            Self::Page(node) => {
                f("name", T(&node.name))?;
                f("things", L(List::Trees(&node.trees)))?;
                f("placements", M(Map::Placements(&node.placements)))?;
                f("note", optional(node.note.as_ref(), Fields::Note))?;
                f("file", optional(node.file.as_ref(), Fields::FileNote))?;
                f("placements-note", optional(node.placements_note.as_ref(), Fields::LineNote))?;
            }
            Self::Point(node) => {
                f("x", Num(node.x))?;
                f("y", Num(node.y))?;
            }
            Self::Asset(node) => {
                f("name", T(&node.name))?;
                f("variant", text_opt(&node.variant))?;
                f("format", Sym(node.format.name()))?;
                f("data", File(&node.data))?;
            }
            Self::Vendored(node) => {
                f("document", R(Fields::Folder(&node.folder)))?;
                f("files", M(Map::Files(&node.files)))?;
            }
            Self::FileNote(node) => {
                f("head", L(List::Texts(&node.head)))?;
                f("tail", L(List::Texts(&node.tail)))?;
            }
            Self::LineNote(node) => {
                f("before", L(List::Texts(&node.before)))?;
                f("after", text_opt(&node.after))?;
            }
            Self::Note(node) => {
                f("before", L(List::Texts(&node.before)))?;
                f("after", text_opt(&node.after))?;
                f("end", L(List::Texts(&node.end)))?;
            }
            Self::Thing(tree, id) => {
                if let Some(node) = tree.get(id) {
                    f("name", T(&node.name))?;
                    f("arguments", M(Map::Arguments(&node.arguments)))?;
                    f("properties", M(Map::Members(&node.properties)))?;
                    f("children", L(List::Children(tree, &node.children)))?;
                    f("note", optional(node.note.as_ref(), Fields::Note))?;
                    f("file", optional(node.file.as_ref(), Fields::FileNote))?;
                }
            }
        }
        Ok(())
    }
}
impl<'a> List<'a> {
    pub(super) fn len(self) -> usize {
        match self {
            Self::Types(v) => v.len(),
            Self::Declarations(v) => v.len(),
            Self::Fields(v) => v.len(),
            Self::Params(v) => v.len(),
            Self::Uses(v) => v.len(),
            Self::Renames(v) => v.len(),
            Self::Entries(v) => v.len(),
            Self::Groups(v) => v.len(),
            Self::Modes(v) => v.len(),
            Self::Assets(v) => v.len(),
            Self::Texts(v) => v.len(),
            Self::Trees(v) => v.len(),
            Self::Children(_, v) => v.len(),
        }
    }
    pub(super) fn visit<E>(self, mut f: impl FnMut(Part<'a>) -> Result<(), E>) -> Result<(), E> {
        match self {
            Self::Types(v) => {
                for v in v {
                    f(Part::R(Fields::Type(v)))?;
                }
            }
            Self::Declarations(v) => {
                for v in v {
                    f(Part::R(Fields::Declaration(v)))?;
                }
            }
            Self::Fields(v) => {
                for v in v {
                    f(Part::R(Fields::Field(v)))?;
                }
            }
            Self::Params(v) => {
                for v in v {
                    f(Part::R(Fields::Param(v)))?;
                }
            }
            Self::Uses(v) => {
                for v in v {
                    f(Part::R(Fields::Use(v)))?;
                }
            }
            Self::Renames(v) => {
                for v in v {
                    f(Part::R(Fields::Rename(v)))?;
                }
            }
            Self::Entries(v) => {
                for v in v {
                    f(Part::R(Fields::Entry(v)))?;
                }
            }
            Self::Groups(v) => {
                for v in v {
                    f(Part::R(Fields::Group(v)))?;
                }
            }
            Self::Modes(v) => {
                for v in v {
                    f(Part::R(Fields::Mode(v)))?;
                }
            }
            Self::Assets(v) => {
                for v in v {
                    f(Part::R(Fields::Asset(v)))?;
                }
            }
            Self::Texts(v) => {
                for v in v {
                    f(Part::T(v))?;
                }
            }
            Self::Trees(v) => {
                for v in v {
                    f(Part::Tree(v))?;
                }
            }
            Self::Children(tree, v) => {
                for id in v {
                    f(Part::R(Fields::Thing(tree, *id)))?;
                }
            }
        }
        Ok(())
    }
}
impl<'a> Map<'a> {
    pub(super) fn len(self) -> usize {
        match self {
            Self::Collections(v) => v.len(),
            Self::Pages(v) => v.len(),
            Self::Templates(v) => v.len(),
            Self::Samples(v) => v.len(),
            Self::Vendors(v) => v.len(),
            Self::Placements(v) => v.len(),
            Self::Members(v) => v.len(),
            Self::Arguments(v) => v.len(),
            Self::Files(v) => v.len(),
        }
    }
    pub(super) fn visit<E>(self, mut f: impl FnMut(&'a str, Part<'a>) -> Result<(), E>) -> Result<(), E> {
        match self {
            Self::Collections(items) => {
                for (k, v) in items {
                    f(k, Part::R(Fields::Collection(v)))?;
                }
            }
            Self::Pages(items) => {
                for (k, v) in items {
                    f(k, Part::R(Fields::Page(v)))?;
                }
            }
            Self::Templates(items) => {
                for (k, v) in items {
                    f(k, Part::Tree(v))?;
                }
            }
            Self::Samples(items) => {
                for (k, v) in items {
                    f(k, Part::R(Fields::Sample(v)))?;
                }
            }
            Self::Vendors(items) => {
                for (k, v) in items {
                    f(k, Part::R(Fields::Vendored(v)))?;
                }
            }
            Self::Placements(items) => {
                for (k, v) in items {
                    f(k, Part::R(Fields::Point(v)))?;
                }
            }
            Self::Members(items) => {
                for (k, v) in items {
                    f(k, Part::R(Fields::Member(v)))?;
                }
            }
            Self::Arguments(items) => {
                for (k, v) in items {
                    f(k, Part::R(Fields::Member(v)))?;
                }
            }
            Self::Files(items) => {
                for (k, v) in items {
                    f(
                        k,
                        match v {
                            Content::Text(v) => Part::RawText(v),
                            Content::File(v) => Part::File(v),
                        },
                    )?;
                }
            }
        }
        Ok(())
    }
}

pub(super) fn value(part: Part<'_>) -> Value {
    use std::convert::Infallible;
    match part {
        Part::V(v) => v.clone(),
        Part::T(v) => Value::text(v),
        Part::RawText(v) => Value::Text(v.clone()),
        Part::Sym(v) => Value::symbol(v),
        Part::Num(v) => Value::Number(v),
        Part::Bool(v) => Value::Boolean(v),
        Part::File(v) => Value::File(v.clone()),
        Part::Nil => Value::None,
        // Preserve writer identity and checker/source context on nested documents.
        Part::R(Fields::Folder(folder)) => super::package_value(folder),
        Part::R(Fields::Thing(tree, id)) if tree.get(id).is_none() => Value::None,
        Part::Tree(tree) => super::tree(tree),
        Part::R(fields) => record_value(fields),
        Part::L(list) => {
            let mut values = Vec::with_capacity(list.len());
            let _: Result<(), Infallible> = list.visit(|v| {
                values.push(value(v));
                Ok(())
            });
            Value::list(values)
        }
        Part::M(map) => {
            let mut values = Vec::with_capacity(map.len());
            let _: Result<(), Infallible> = map.visit(|k, v| {
                values.push((Rc::from(k), value(v)));
                Ok(())
            });
            Value::record(values.into_iter().collect())
        }
    }
}

pub(super) fn record_value(fields: Fields<'_>) -> Value {
    let mut values = Vec::with_capacity(fields.len());
    let _: Result<(), std::convert::Infallible> = fields.visit(|k, v| {
        values.push((Rc::from(k), value(v)));
        Ok(())
    });
    Value::record(values.into_iter().collect())
}

/// Validates each actual collection before a result vector/map allocation.
/// Native expressions use the same canonical node fields as get/put and
/// persistence through ValueWork. `depth` is encoded runtime nesting, so a
/// node's fields/children add only their real record/list levels.
pub(super) fn validate(part: Part<'_>, depth: usize, work: &mut ValueWork<'_>) -> EvalResult<()> {
    if depth > limits::VALUE_NESTING {
        return Err(limits::too_deep());
    }
    match part {
        Part::Tree(tree) => validate(Part::R(Fields::Thing(tree, tree.root)), depth, work)?,
        Part::V(v) => {
            if depth + limits::nesting(v) > limits::VALUE_NESTING {
                return Err(limits::too_deep());
            }
            work.validate(v)?;
        }
        Part::T(v) | Part::Sym(v) => {
            super::validate_text(v, work)?;
        }
        // Published source bytes are not normalized or copied into a new text.
        Part::RawText(v) => {
            work.validate(&Value::Text(v.clone()))?;
        }
        Part::R(fields) => {
            if depth == limits::VALUE_NESTING {
                return Err(limits::too_deep());
            }
            limits::check_entries(fields.len())?;
            work.charge(fields.len() as u64)?;
            fields.visit(|k, v| {
                super::validate_text(k, work)?;
                validate(v, depth + 1, work)
            })?;
        }
        Part::L(list) => {
            if depth == limits::VALUE_NESTING {
                return Err(limits::too_deep());
            }
            limits::check_entries(list.len())?;
            work.charge(list.len() as u64)?;
            list.visit(|v| validate(v, depth + 1, work))?;
        }
        Part::M(map) => {
            if depth == limits::VALUE_NESTING {
                return Err(limits::too_deep());
            }
            limits::check_entries(map.len())?;
            work.charge(map.len() as u64)?;
            map.visit(|k, v| {
                super::validate_text(k, work)?;
                validate(v, depth + 1, work)
            })?;
        }
        Part::Num(_) | Part::Bool(_) | Part::File(_) | Part::Nil => {}
    }
    Ok(())
}
