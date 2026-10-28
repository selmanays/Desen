//! Transport of the existing structural option queries; no second validity
//! model. Every choice comes from `Editor::options` in the session's context.

use crate::base::json::Json;
use crate::editor::{
    Command, CreateKind, Editor, Level, LineRef, Page, Pick, Placement, Query, Target, ThingRef,
};
use crate::syntax;

use super::wire::{self, Error, Result, object, text};

pub(super) fn options(editor: &Editor, input: &Json) -> Result<Json> {
    let query = query(input)?;
    let key = match &query {
        Query::SetValue(line) => line.key.as_str(),
        _ => "",
    };
    let choices = editor
        .options(&query)
        .into_iter()
        .map(|choice| {
            let mut fields = vec![("label", text(&choice.label))];
            let (kind, value) = match choice.pick {
                Pick::Command(kind) => ("command", text(kind.label())),
                Pick::Page(page) => ("page", text(&page.file())),
                Pick::Selection(selection) => {
                    ("selection", selection.as_ref().map_or(Json::Null, |thing| text(&thing.identity())))
                }
                Pick::SourceSelection(identity) => ("selection", text(&identity)),
                Pick::Placement(placement) => ("placement", placement_json(&placement)),
                Pick::Level(Level::Path(path)) => ("level", text(&path)),
                Pick::Level(Level::Arguments) => ("level", text("arguments")),
                Pick::Line(line) => ("line", text(&line.identity())),
                Pick::Value(value) => {
                    let source = syntax::format_value(key, &value, true).ok_or_else(|| {
                        Error::new("unprintable-value", "An editor option has no source form.")
                    })?;
                    ("value", object(vec![("$desen", text(&source))]))
                }
                Pick::Input(input) => (
                    "input",
                    object(vec![
                        ("kind", text(input.kind.name())),
                        ("key", text(&input.key)),
                        ("range", input.range.map_or(Json::Null, text)),
                    ]),
                ),
                Pick::Target(target) => ("target", text(&target.identity())),
                Pick::Name(name) => ("name", text(&name)),
                Pick::Kind(kind) => ("create-kind", text(kind.label())),
                Pick::Entry(entry) => ("entry", entry.as_deref().map_or(Json::Null, text)),
            };
            fields.extend([("kind", text(kind)), ("value", value)]);
            Ok(object(fields))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(object(vec![
        ("coverage", text("structural")),
        ("validity", text("global-on-completion")),
        ("choices", Json::Array(choices)),
    ]))
}

pub(super) fn complete(editor: &Editor, input: &Json, label: &str, source: &str) -> Result<Command> {
    let query = query(input)?;
    let option =
        editor.options(&query).into_iter().find(|choice| choice.label == label).ok_or_else(|| {
            Error::new("invalid-input", "The input is not offered in the current editor context.")
        })?;
    let Pick::Input(input) = option.pick else {
        return Err(Error::new("invalid-input", "The selected option is not a free input."));
    };
    editor.complete(&query, &input, source).map_err(Error::rejection)
}

fn placement_json(placement: &Placement) -> Json {
    let (at, target) = match placement {
        Placement::Area(page) => ("area", page.file()),
        Placement::Inside(thing) => ("inside", thing.identity()),
        Placement::Before(thing) => ("before", thing.identity()),
        Placement::After(thing) => ("after", thing.identity()),
    };
    object(vec![("at", text(at)), ("target", text(&target))])
}

fn thing(input: &Json) -> Result<ThingRef> {
    let target = wire::required_text(input, "target")?;
    ThingRef::from_identity(target)
        .ok_or_else(|| Error::new("invalid-request", "The target must be a document thing identity."))
}

fn target(input: &Json) -> Result<Target> {
    let target = wire::required_text(input, "target")?;
    if let Some(page) = Page::from_file(target) {
        return Ok(Target::Page(page));
    }
    ThingRef::from_identity(target)
        .map(Target::Thing)
        .ok_or_else(|| Error::new("invalid-request", "The target must be a page or document thing identity."))
}

fn create_kind(input: &Json) -> Result<CreateKind> {
    Ok(match wire::required_text(input, "kind")? {
        "page" => CreateKind::Page,
        "template" => CreateKind::Template,
        "type" => CreateKind::Type,
        "contract-type" => CreateKind::ContractType,
        "data-member" => CreateKind::DataMember,
        "action-member" => CreateKind::ActionMember,
        "collection" => CreateKind::Collection,
        _ => return Err(Error::new("unsupported-query", "The editor does not offer this create kind.")),
    })
}

fn query(input: &Json) -> Result<Query> {
    let name = wire::required_text(input, "name")?;
    let allowed = match name {
        "set-value" | "move-placement" | "rename-name" | "place-x" | "place-y" => &["name", "target"][..],
        "set-target" => &["name", "level"],
        "create-name" => &["name", "kind"],
        _ => &["name"],
    };
    wire::fields(input, allowed)?;
    Ok(match name {
        "command" => Query::Command,
        "open-page" => Query::OpenPage,
        "select-target" => Query::SelectTarget,
        "add-placement" => Query::AddPlacement,
        "set-target" => Query::SetTarget(wire::optional_text(input, "level")?.map(|level| {
            if level == "arguments" { Level::Arguments } else { Level::Path(level.to_string()) }
        })),
        "set-value" => {
            let target = wire::required_text(input, "target")?;
            match LineRef::from_identity(target) {
                Some(line) => Query::SetValue(line),
                // A collection's scope node (08 §8.5).
                None if target.starts_with("variables/") && target.ends_with("/scope") => {
                    Query::SetScope(target.to_string())
                }
                None => {
                    return Err(Error::new(
                        "invalid-request",
                        "The target must be a document line identity or a collection's scope node.",
                    ));
                }
            }
        }
        "remove-target" => Query::RemoveTarget,
        "move-target" => Query::MoveTarget,
        "move-placement" => Query::MovePlacement(thing(input)?),
        "delete-target" => Query::DeleteTarget,
        "rename-target" => Query::RenameTarget,
        "rename-name" => Query::RenameName(target(input)?),
        "create-kind" => Query::CreateKind,
        "create-name" => Query::CreateName(create_kind(input)?),
        "place-target" => Query::PlaceTarget,
        "place-x" => Query::PlaceX(thing(input)?),
        "place-y" => Query::PlaceY(thing(input)?),
        "set-entry-target" => Query::SetEntryTarget,
        _ => return Err(Error::new("unsupported-query", "This editor query is not implemented.")),
    })
}
