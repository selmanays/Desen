//! The option sets (08 §8.5): each question's candidates, kept only when
//! they are globally valid and change the editor's state. A cascading
//! question (the property tree, schema/00 §15.7) offers a level only when
//! an option is under it, and a command only when it can be completed.

use std::rc::Rc;

use super::facet::{self, Candidate, InputKind};
use super::names;
use super::tree::{self, parameters};
use super::{
    CanvasPlacement, Choice, Command, CommandKind, CreateKind, Editor, Input, Level, LineRef, Pick,
    Placement, Query, Target, ThingRef,
};
use crate::schema::{self, Class, SchemaEntry};
use crate::syntax::document::Thing;
use crate::value::Value;

pub(crate) fn options(editor: &Editor, query: &Query) -> Vec<Choice> {
    let all = Want::All;
    match query {
        Query::Command => CommandKind::ALL
            .iter()
            .copied()
            .filter(|&kind| has_option(editor, kind))
            .map(|kind| Choice { label: kind.label().to_string(), pick: Pick::Command(kind) })
            .collect(),
        Query::OpenPage => open(editor, all),
        Query::SelectTarget => select(editor, all),
        Query::AddPlacement => placements(editor, None, all),
        Query::SetTarget(level) => set_target(editor, level.as_ref(), all),
        Query::SetValue(line) => set_value(editor, line, all),
        Query::SetScope(identity) => scope_paths(editor, identity, all),
        Query::RemoveTarget => remove_target(editor, all),
        Query::MoveTarget => move_target(editor, all),
        Query::MovePlacement(thing) => placements(editor, Some(thing), all),
        Query::DeleteTarget => delete_target(editor, all),
        Query::RenameTarget => rename_target(editor, all),
        Query::RenameName(target) => rename_name(editor, target, all),
        Query::CreateKind => create_kind(editor, all),
        Query::CreateName(kind) => create_name(editor, *kind, all),
        Query::PlaceTarget => place_targets(editor, all),
        Query::PlaceX(thing) => coordinate(editor, thing, "x"),
        Query::PlaceY(thing) => coordinate(editor, thing, "y"),
        Query::SetEntryTarget => entry_targets(editor, all),
    }
}

/// Whether a question wants every option or only needs to know one exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    All,
    Any,
}

/// Keeps the candidates `valid` accepts; with `Want::Any`, stops at the
/// first.
fn keep<T>(
    candidates: impl IntoIterator<Item = T>,
    want: Want,
    mut valid: impl FnMut(&T) -> Option<Choice>,
) -> Vec<Choice> {
    let mut out = Vec::new();
    for candidate in candidates {
        if let Some(choice) = valid(&candidate) {
            out.push(choice);
            if want == Want::Any {
                break;
            }
        }
    }
    out
}

fn has_option(editor: &Editor, kind: CommandKind) -> bool {
    let any = Want::Any;
    !match kind {
        CommandKind::Open => open(editor, any),
        CommandKind::Select => select(editor, any),
        CommandKind::Add => placements(editor, None, any),
        CommandKind::Set => set_target(editor, None, any),
        CommandKind::Remove => remove_target(editor, any),
        CommandKind::Move => move_target(editor, any),
        CommandKind::Delete => delete_target(editor, any),
        CommandKind::Create => create_kind(editor, any),
        CommandKind::Rename => rename_target(editor, any),
        CommandKind::Place => place_targets(editor, any),
        CommandKind::SetEntry => entry_targets(editor, any),
    }
    .is_empty()
}

fn choice(label: impl Into<String>, pick: Pick) -> Choice {
    Choice { label: label.into(), pick }
}

fn open(editor: &Editor, want: Want) -> Vec<Choice> {
    keep(tree::pages(editor.document()), want, |page| {
        editor.offered(&Command::Open(page.clone())).then(|| choice(page.file(), Pick::Page(page.clone())))
    })
}

/// Open-workspace Things retain authored order. Other authored source nodes
/// follow in file/identity order, then none, from the same native index (08 §8.5).
fn select(editor: &Editor, want: Want) -> Vec<Choice> {
    let targets: Vec<Option<ThingRef>> = match editor.page() {
        Some(page) => tree::things_of(editor.document(), page).into_iter().map(Some).collect(),
        None => Vec::new(),
    };
    let mut choices = keep(targets, want, |target| {
        let label = target.as_ref().map_or_else(|| "none".to_string(), ThingRef::identity);
        editor
            .offered(&Command::Select(target.clone()))
            .then(|| choice(label, Pick::Selection(target.clone())))
    });
    if want == Want::Any && !choices.is_empty() {
        return choices;
    }
    if editor.canonical_bytes().is_some() {
        for path in crate::syntax::lines::local_file_paths(editor.document()).unwrap_or_default() {
            let Some(identities) = editor.source_nodes.in_file(editor.document(), &path) else { continue };
            for identity in identities.iter() {
                // Thing choices above retain their existing authored order.
                if tree::thing_at(editor.document(), identity).is_some() {
                    continue;
                }
                if editor.offered(&Command::SelectNode(identity.clone())) {
                    choices.push(choice(identity, Pick::SourceSelection(identity.clone())));
                    if want == Want::Any {
                        return choices;
                    }
                }
            }
        }
    }
    if editor.offered(&Command::Select(None)) {
        choices.push(choice("none", Pick::Selection(None)));
    }
    choices
}

/// `area` of the edited workspace, then for each thing of that file in
/// document order `inside`, and for a non-root one `before` and `after`
/// (08 §8.5 `add.placement`). A move leaves out its own subtree.
fn placement_candidates(editor: &Editor, moving: Option<&ThingRef>) -> Vec<Placement> {
    let mut out = Vec::new();
    let workspace = if moving.is_some() { editor.page().cloned() } else { editor.edited_page() };
    if let Some(page) = workspace {
        out.push(Placement::Area(page));
    }
    let pages = if moving.is_some() {
        tree::pages(editor.document())
    } else {
        editor.edited_page().into_iter().collect()
    };
    for page in &pages {
        if moving.is_some() && Some(page) != editor.page() {
            out.push(Placement::Area(page.clone()));
        }
        for thing in tree::things_of(editor.document(), page) {
            if moving.is_some_and(|m| thing.is_within(m)) {
                continue;
            }
            out.push(Placement::Inside(thing.clone()));
            out.push(Placement::Before(thing.clone()));
            out.push(Placement::After(thing));
        }
    }
    out
}

fn placements(editor: &Editor, moving: Option<&ThingRef>, want: Want) -> Vec<Choice> {
    keep(placement_candidates(editor, moving), want, |placement| {
        let command = match moving {
            Some(thing) => Command::Move(thing.clone(), placement.clone()),
            None => Command::Add(placement.clone()),
        };
        editor.offered(&command).then(|| choice(placement.label(), Pick::Placement(placement.clone())))
    })
}

/// Whether a line can take a value from `candidates`: a different value
/// that is globally valid (08 §8.5, §8.6 item 4). A free input counts when
/// one of its sample values does.
fn value_ok(editor: &Editor, line: &LineRef, current: Option<&Value>, candidate: &Candidate) -> bool {
    let offered =
        |value: &Value| Some(value) != current && editor.offered(&Command::Set(line.clone(), value.clone()));
    match candidate {
        Candidate::Value(value) => offered(value),
        Candidate::Input(input) => facet::samples(input).iter().any(offered),
    }
}

fn current<'d>(thing: &'d Thing, key: &str) -> Option<&'d Value> {
    match thing.arguments.get(key) {
        Some(member) if !key.contains('.') => Some(&member.value),
        _ => thing.property(key).map(|m| &m.value),
    }
}

fn has_value(editor: &Editor, thing: &Thing, line: &LineRef) -> bool {
    let current = current(thing, &line.key);
    facet::candidates(editor, line).iter().any(|c| value_ok(editor, line, current, c))
}

fn value_label(line: &LineRef, value: &Value) -> String {
    crate::syntax::format_value(&line.key, value, true).unwrap_or_else(|| format!("{value:?}"))
}

fn set_value(editor: &Editor, line: &LineRef, want: Want) -> Vec<Choice> {
    let Some(thing) = tree::thing(editor.document(), &line.thing) else { return Vec::new() };
    let current = current(thing, &line.key);
    keep(facet::candidates(editor, line), want, |candidate| {
        if !value_ok(editor, line, current, candidate) {
            return None;
        }
        Some(match candidate {
            Candidate::Value(value) => choice(value_label(line, value), Pick::Value(value.clone())),
            Candidate::Input(input) => choice(input.kind.label(), Pick::Input(input.clone())),
        })
    })
}

/// A class that can stand on a line (schema/00 §15.7 item 2).
fn lineable(entry: &SchemaEntry) -> bool {
    match entry.class {
        Class::Leaf | Class::ModeGroup | Class::Alias | Class::Handler | Class::Declaration => true,
        Class::Group => entry.shorthand.is_some() || !entry.composite.is_empty(),
        Class::Construct => entry.path == "structure.each",
        _ => false,
    }
}

/// A new line for `entry`: not yet on the thing, and able to take a value.
fn new_line(editor: &Editor, thing_ref: &ThingRef, thing: &Thing, entry: &SchemaEntry) -> bool {
    lineable(entry)
        && thing.property(entry.path).is_none()
        && has_value(editor, thing, &LineRef::new(thing_ref, entry.path))
}

/// Whether a child entry shows at a level: an alternative's configuration
/// only when a literal mode of the thing selects it (schema/00 §15.7 item
/// 5); values, readouts and functions never do.
fn visible(thing: &Thing, entry: &SchemaEntry) -> bool {
    match entry.class {
        Class::Alternative => entry.parent().is_some_and(|mode| {
            matches!(thing.property(mode).map(|m| &m.value), Some(Value::Symbol(s)) if **s == *entry.name())
        }),
        Class::Value | Class::Readout | Class::Function | Class::Request => false,
        _ => true,
    }
}

/// Whether some new line is under `path` (its own entry excluded).
fn below(editor: &Editor, thing_ref: &ThingRef, thing: &Thing, path: &str) -> bool {
    schema::children(path).any(|child| visible(thing, child) && under(editor, thing_ref, thing, child))
}

/// Whether `entry` or an entry under it can be a new line.
fn under(editor: &Editor, thing_ref: &ThingRef, thing: &Thing, entry: &SchemaEntry) -> bool {
    new_line(editor, thing_ref, thing, entry) || below(editor, thing_ref, thing, entry.path)
}

/// The instance's parameters that have no argument yet, in declaration
/// order.
fn missing_parameters(editor: &Editor, thing: &Thing) -> Vec<String> {
    let Some(Value::Symbol(template)) = thing.property("structure.instance").map(|m| &m.value) else {
        return Vec::new();
    };
    let Some(root) = editor.document().template(template).and_then(|t| t.root()) else {
        return Vec::new();
    };
    parameters(root)
        .into_iter()
        .map(|p| p.name.to_string())
        .filter(|name| !thing.arguments.contains_key(name))
        .collect()
}

/// `set.target` (08 §8.5, schema/00 §15.7). The first level holds the
/// edited thing's lines, in canonical order, that can take another value;
/// then the domains; then `arguments`. A deeper level holds its own entry
/// when that can be a new line, then its children.
fn set_target(editor: &Editor, level: Option<&Level>, want: Want) -> Vec<Choice> {
    let Some(thing_ref) = editor.edited() else { return Vec::new() };
    let Some(thing) = tree::thing(editor.document(), thing_ref) else { return Vec::new() };
    enum Item<'a> {
        Line(String),
        Path(&'a SchemaEntry, bool),
        Arguments,
    }
    let items: Vec<Item<'_>> = match level {
        None => {
            let mut items: Vec<Item<'_>> = thing
                .arguments
                .keys()
                .chain(thing.properties.iter().map(|(k, _)| k))
                .map(|k| Item::Line(k.clone()))
                .collect();
            items.extend(schema::domains().map(|d| Item::Path(d, true)));
            items.push(Item::Arguments);
            items
        }
        Some(Level::Path(path)) => {
            let Some(entry) = schema::entry(path) else { return Vec::new() };
            let mut items = vec![Item::Path(entry, false)];
            items.extend(schema::children(path).filter(|c| visible(thing, c)).map(|c| Item::Path(c, true)));
            items
        }
        Some(Level::Arguments) => missing_parameters(editor, thing).into_iter().map(Item::Line).collect(),
    };
    keep(items, want, |item| match item {
        Item::Line(key) => {
            let line = LineRef::new(thing_ref, key);
            has_value(editor, thing, &line).then(|| choice(key.clone(), Pick::Line(line)))
        }
        // An entry with lines under it is a level of its own; one without
        // is picked directly.
        Item::Path(entry, descend) => {
            if *descend && below(editor, thing_ref, thing, entry.path) {
                Some(choice(format!("{}.*", entry.path), Pick::Level(Level::Path(entry.path.to_string()))))
            } else if new_line(editor, thing_ref, thing, entry) {
                Some(choice(entry.path, Pick::Line(LineRef::new(thing_ref, entry.path))))
            } else {
                None
            }
        }
        Item::Arguments => missing_parameters(editor, thing)
            .iter()
            .any(|name| has_value(editor, thing, &LineRef::new(thing_ref, name)))
            .then(|| choice("arguments.*", Pick::Level(Level::Arguments))),
    })
}

/// `remove.target`: the edited thing's lines whose removal adds no error.
fn remove_target(editor: &Editor, want: Want) -> Vec<Choice> {
    let Some(thing_ref) = editor.edited() else { return Vec::new() };
    let Some(thing) = tree::thing(editor.document(), thing_ref) else { return Vec::new() };
    let keys = thing.arguments.keys().chain(thing.properties.iter().map(|(k, _)| k));
    keep(keys, want, |key| {
        let line = LineRef::new(thing_ref, key);
        editor.offered(&Command::Remove(line.clone())).then(|| choice(key.as_str(), Pick::Line(line)))
    })
}

/// The edited file's non-root things, in document order.
fn editable_things(editor: &Editor) -> Vec<ThingRef> {
    editor
        .edited_page()
        .map(|page| tree::things_of(editor.document(), &page).into_iter().collect())
        .unwrap_or_default()
}

fn move_target(editor: &Editor, want: Want) -> Vec<Choice> {
    keep(editable_things(editor), want, |thing| {
        (!placements(editor, Some(thing), Want::Any).is_empty())
            .then(|| choice(thing.identity(), Pick::Target(Target::Thing(thing.clone()))))
    })
}

/// The edited file's non-root things, then every page.
fn targets(editor: &Editor) -> Vec<Target> {
    let mut out: Vec<Target> = editable_things(editor).into_iter().map(Target::Thing).collect();
    out.extend(tree::pages(editor.document()).into_iter().map(Target::Page));
    out
}

fn delete_target(editor: &Editor, want: Want) -> Vec<Choice> {
    keep(targets(editor), want, |target| {
        editor
            .offered(&Command::Delete(target.clone()))
            .then(|| choice(target.identity(), Pick::Target(target.clone())))
    })
}

fn rename_target(editor: &Editor, want: Want) -> Vec<Choice> {
    keep(targets(editor), want, |target| {
        (!rename_name(editor, target, Want::Any).is_empty())
            .then(|| choice(target.identity(), Pick::Target(target.clone())))
    })
}

fn current_name(target: &Target) -> &str {
    match target {
        Target::Thing(thing) => thing.name(),
        Target::Page(page) => &page.name,
    }
}

/// `rename.name` (08 §8.5, §8.7 item 2): the engine's name when it differs
/// from the current one, then a free name, offered when some name
/// completes the rename.
fn rename_name(editor: &Editor, target: &Target, want: Want) -> Vec<Choice> {
    let current = current_name(target).to_string();
    let engine = names::engine_name(editor.document(), target);
    let valid =
        |name: &str| name != current && editor.offered(&Command::Rename(target.clone(), name.to_string()));
    let mut candidates: Vec<Pick> = Vec::new();
    if let Some(name) = &engine {
        candidates.push(Pick::Name(name.clone()));
    }
    candidates.push(Pick::Input(Input { kind: InputKind::Name, key: String::new(), range: None }));
    keep(candidates, want, |pick| match pick {
        Pick::Name(name) => valid(name).then(|| choice(name.clone(), pick.clone())),
        _ => {
            let samples = [engine.clone(), Some(format!("{current}-2"))];
            samples
                .iter()
                .flatten()
                .any(|name| valid(name))
                .then(|| choice(InputKind::Name.label(), pick.clone()))
        }
    })
}

fn create_kind(editor: &Editor, want: Want) -> Vec<Choice> {
    keep(
        [CreateKind::Page, CreateKind::Template, CreateKind::Type, CreateKind::ContractType],
        want,
        |&kind| {
            (!create_name(editor, kind, Want::Any).is_empty()).then(|| choice(kind.label(), Pick::Kind(kind)))
        },
    )
}

/// `create.name`: the engine's name, then a free name.
fn create_name(editor: &Editor, kind: CreateKind, want: Want) -> Vec<Choice> {
    let engine = names::create_name(editor.document(), kind, None);
    let valid = editor.offered(&Command::Create(kind, engine.clone()));
    if !valid {
        return Vec::new();
    }
    let input = Pick::Input(Input { kind: InputKind::Name, key: String::new(), range: None });
    let all = [choice(engine.clone(), Pick::Name(engine)), choice(InputKind::Name.label(), input)];
    match want {
        Want::All => all.to_vec(),
        Want::Any => all.into_iter().take(1).collect(),
    }
}

/// Independent roots have authoring positions; their geometry is unrelated.
fn place_targets(editor: &Editor, want: Want) -> Vec<Choice> {
    keep(editable_things(editor).into_iter().filter(ThingRef::is_root), want, |thing| {
        (!coordinate(editor, thing, "x").is_empty() || !coordinate(editor, thing, "y").is_empty())
            .then(|| choice(thing.identity(), Pick::Target(Target::Thing(thing.clone()))))
    })
}

fn coordinate(editor: &Editor, thing: &ThingRef, axis: &str) -> Vec<Choice> {
    if !thing.is_root() || tree::thing(editor.document(), thing).is_none() {
        return Vec::new();
    }
    let current = tree::position(editor.document(), thing);
    let possible = [0.0, 1.0, -1.0].into_iter().any(|value| {
        let next = if axis == "x" {
            CanvasPlacement { x: value, y: current.y }
        } else {
            CanvasPlacement { x: current.x, y: value }
        };
        editor.offered(&Command::Place(thing.clone(), next))
    });
    if possible {
        vec![choice(
            InputKind::Number.label(),
            Pick::Input(Input { kind: InputKind::Number, key: axis.to_string(), range: None }),
        )]
    } else {
        Vec::new()
    }
}

/// The `set.value` options of a collection's scope node (08 §8.5): each
/// schema path of two or more segments at or under which a token line
/// takes the collection's type (02 §8.10, D2105) and that is not at or
/// under a path the scope lists, added to the listed paths with the
/// scope's strictness; without a scope, each such path alone and not
/// strict. Each is judged like any command.
fn scope_paths(editor: &Editor, identity: &str, want: Want) -> Vec<Choice> {
    let document = editor.document();
    let Some((file, node)) = identity.split_once('#') else { return Vec::new() };
    let Some(name) = node.strip_suffix("/scope") else { return Vec::new() };
    if file != format!("variables/{name}.dsn") {
        return Vec::new();
    }
    let Some(collection) = document.variables.get(name) else { return Vec::new() };
    let Some(ty) = crate::check::tokens::collection_type(collection) else { return Vec::new() };
    let types = crate::check::package_types(document);
    let (strict, listed) =
        collection.scope.as_ref().map_or((false, &[][..]), |scope| (scope.strict, scope.paths.as_slice()));
    let listed_at = |path: &str| {
        listed
            .iter()
            .any(|p| path == p || path.strip_prefix(p.as_str()).is_some_and(|rest| rest.starts_with('.')))
    };
    let candidates = schema::entries()
        .iter()
        .map(|entry| entry.path)
        .filter(|path| path.contains('.') && !listed_at(path))
        .filter(|path| !crate::check::tokens::covered_by(path, &ty, &types).is_empty());
    keep(candidates, want, |path| {
        let mut paths: Vec<Value> = listed.iter().map(|p| Value::path(p)).collect();
        paths.push(Value::path(path));
        let mut record = crate::value::Record::new();
        record.insert(Rc::from("strict"), Value::Boolean(strict));
        record.insert(Rc::from("paths"), Value::list(paths));
        let value = Value::record(record);
        let label = crate::syntax::format_value("", &value, true)?;
        let command = Command::SetDeclaration(identity.to_string(), value.clone());
        editor.offered(&command).then(|| choice(label, Pick::Value(value)))
    })
}

fn entry_targets(editor: &Editor, want: Want) -> Vec<Choice> {
    let mut targets: Vec<Option<String>> =
        editor.document().screens().map(|(name, _)| Some(name.to_string())).collect();
    targets.push(None);
    keep(targets, want, |name| {
        editor
            .offered(&Command::SetEntry(name.clone()))
            .then(|| choice(name.clone().unwrap_or_else(|| "none".to_string()), Pick::Entry(name.clone())))
    })
}
