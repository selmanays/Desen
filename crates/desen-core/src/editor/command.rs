//! The shared `desen::Command` encoding for Rust editor commands. This is
//! data conversion only; the ordinary command runner owns its semantics.

use std::rc::Rc;

use super::{Command, Placement};
use crate::value::{Record, Value};

/// Encodes a typed editor command for `run-command` or `run-commands`.
/// Identity and placement fields use the same canonical spelling as the
/// reader. Value and type nodes are preserved without source roundtrips.
pub fn command_value(command: &Command) -> Value {
    let mut fields = Record::new();
    let op = match command {
        Command::Open(_) => "open",
        Command::Select(_) | Command::SelectNode(_) => "select",
        Command::Add(_) | Command::AddPlaced(_, _) | Command::AddNamed(_, _, _) => "add",
        Command::Set(_, _) | Command::SetDeclaration(_, _) => "set",
        Command::Remove(_) | Command::RemoveDeclaration(_) => "remove",
        Command::Move(_, _) | Command::MoveDeclaration(_, _, _) => "move",
        Command::Delete(_) | Command::DeleteDeclaration(_) => "delete",
        Command::Rename(_, _) | Command::RenameDeclaration(_, _) => "rename",
        Command::Create(_, _) | Command::CreateTyped(_, _, _) => "create",
        Command::Place(_, _) => "place",
        Command::SetEntry(_) => "set-entry",
        Command::AddAsset { .. } => "add-asset",
    };
    fields.insert(Rc::from("op"), Value::symbol(op));
    match command {
        Command::AddAsset { folder, name, variant, file } => {
            fields.insert(Rc::from("folder"), Value::symbol(folder));
            fields.insert(Rc::from("name"), Value::text(name));
            fields.insert(Rc::from("variant"), variant.as_ref().map_or(Value::None, |v| Value::text(v)));
            fields.insert(Rc::from("file"), Value::File(file.clone()));
        }
        Command::Open(page) => {
            fields.insert(Rc::from("target"), Value::text(&page.file()));
        }
        Command::SelectNode(identity) => {
            fields.insert(Rc::from("target"), Value::text(identity));
        }
        Command::Select(thing) => {
            fields.insert(
                Rc::from("target"),
                thing.as_ref().map_or(Value::None, |thing| Value::text(&thing.identity())),
            );
        }
        Command::Add(at) | Command::AddPlaced(at, _) => {
            fields.insert(Rc::from("placement"), placement(at));
        }
        Command::AddNamed(at, name, _) => {
            fields.insert(Rc::from("placement"), placement(at));
            fields.insert(Rc::from("name"), Value::text(name));
        }
        Command::Set(line, value) => {
            fields.insert(Rc::from("target"), Value::text(&line.identity()));
            fields.insert(Rc::from("value"), value.clone());
        }
        Command::SetDeclaration(identity, value) => {
            fields.insert(Rc::from("target"), Value::text(identity));
            fields.insert(Rc::from("value"), value.clone());
        }
        Command::Remove(line) => {
            fields.insert(Rc::from("target"), Value::text(&line.identity()));
        }
        Command::Move(thing, at) => {
            fields.insert(Rc::from("target"), Value::text(&thing.identity()));
            fields.insert(Rc::from("placement"), placement(at));
        }
        Command::MoveDeclaration(identity, before, sibling) => {
            fields.insert(Rc::from("target"), Value::text(identity));
            let at = if *before { "before" } else { "after" };
            fields.insert(
                Rc::from("placement"),
                Value::record(
                    [(Rc::from("at"), Value::symbol(at)), (Rc::from("target"), Value::text(sibling))]
                        .into_iter()
                        .collect(),
                ),
            );
        }
        Command::Delete(target) | Command::Rename(target, _) => {
            fields.insert(Rc::from("target"), Value::text(&target.identity()));
        }
        Command::RemoveDeclaration(identity)
        | Command::DeleteDeclaration(identity)
        | Command::RenameDeclaration(identity, _) => {
            fields.insert(Rc::from("target"), Value::text(identity));
        }
        Command::Create(kind, name) | Command::CreateTyped(kind, name, _) => {
            fields.insert(Rc::from("kind"), Value::symbol(kind.label()));
            fields.insert(Rc::from("name"), Value::text(name));
        }
        Command::Place(thing, _) => {
            fields.insert(Rc::from("target"), Value::text(&thing.identity()));
        }
        Command::SetEntry(name) => {
            fields.insert(Rc::from("target"), name.as_ref().map_or(Value::None, |name| Value::text(name)));
        }
    }
    match command {
        Command::Rename(_, name) | Command::RenameDeclaration(_, name) => {
            fields.insert(Rc::from("name"), Value::text(name));
        }
        Command::CreateTyped(_, _, ty) => {
            fields.insert(Rc::from("type"), ty.clone());
        }
        Command::AddPlaced(_, position)
        | Command::Place(_, position)
        | Command::AddNamed(_, _, Some(position)) => {
            fields.insert(Rc::from("x"), Value::Number(position.x));
            fields.insert(Rc::from("y"), Value::Number(position.y));
        }
        _ => {}
    }
    Value::record(fields)
}

fn placement(placement: &Placement) -> Value {
    let (at, target) = match placement {
        Placement::Area(page) => ("area", page.file()),
        Placement::Inside(thing) => ("inside", thing.identity()),
        Placement::Before(thing) => ("before", thing.identity()),
        Placement::After(thing) => ("after", thing.identity()),
    };
    Value::record(
        [(Rc::from("at"), Value::symbol(at)), (Rc::from("target"), Value::text(&target))]
            .into_iter()
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::editor::{CanvasPlacement, CreateKind, Editor, LineRef, Page, Target, ThingRef, run_command};
    use crate::syntax::document::Content;
    use crate::syntax::node::{Node, expr};

    fn thing(path: &str) -> ThingRef {
        ThingRef { page: Page::new("home"), path: path.split('/').map(str::to_string).collect() }
    }

    fn fixture() -> (Editor, Value) {
        let files = [
            ("package.dsn", "desen 1\n\npackage acme/commands\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"),
            (
                "pages/home.dsn",
                "page home\n\nthing home\n  structure.screen: true\n\n  thing card\n    content.text.value: \"Card\"\n\n  thing other\n",
            ),
            ("pages/work.dsn", "page work\n"),
            ("types.dsn", "type Draft\n  title: text\n"),
        ];
        let (package, diagnostics) = crate::syntax::parse_package(
            &files
                .iter()
                .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
                .collect::<Vec<_>>(),
        );
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let editor = Editor::new(&package.unwrap());
        assert!(editor.errors().is_empty(), "{:#?}", editor.errors());
        let editor = editor.apply(&Command::Select(Some(thing("home/card")))).unwrap();
        let folder = crate::syntax::folder::read_folder(
            files.into_iter().map(|(file, text)| (file.to_string(), Content::Text(Rc::from(text)))).collect(),
            &[],
        );
        (editor, crate::eval::package_map::package_value(&folder))
    }

    fn field(value: &Value, key: &str) -> Value {
        let Value::Record(record) = value else { panic!("a result record") };
        record.get(key).cloned().unwrap()
    }

    fn equivalent(command: Command) {
        let (editor, document) = fixture();
        let expected = editor.apply(&command).unwrap_or_else(|error| panic!("{command:?}: {error:#?}"));
        let page = editor.page().map(|page| Value::text(&page.file()));
        let selection = editor.selection().map(|thing| Value::text(&thing.identity()));
        let (result, _) =
            run_command(&document, &command_value(&command), selection.as_ref(), page.as_ref()).unwrap();
        assert_eq!(field(&result, "refusal"), Value::None, "{command:?}");
        let written = crate::eval::package_map::written_value(&field(&result, "document")).unwrap();
        assert_eq!(written.package, *expected.document(), "{command:?}");
        assert_eq!(
            crate::syntax::format_package(&written.package),
            crate::syntax::format_package(expected.document()),
            "{command:?}"
        );
        assert_eq!(
            field(&result, "page"),
            expected.page().map_or(Value::None, |page| Value::text(&page.file())),
            "{command:?}"
        );
        assert_eq!(
            field(&result, "selection"),
            expected.selection().map_or(Value::None, |thing| Value::text(&thing.identity())),
            "{command:?}"
        );
    }

    #[test]
    fn encoded_commands_use_the_same_document_and_context_semantics_as_rust_commands() {
        let line = LineRef::new(&thing("home/card"), "content.text.value");
        for command in [
            Command::Open(Page::new("work")),
            Command::Select(Some(thing("home/other"))),
            Command::Select(None),
            Command::Add(Placement::Area(Page::new("work"))),
            Command::Add(Placement::Inside(thing("home/card"))),
            Command::Add(Placement::Before(thing("home/card"))),
            Command::Add(Placement::After(thing("home/card"))),
            Command::AddPlaced(Placement::Area(Page::new("work")), CanvasPlacement { x: -12.5, y: 24.0 }),
            Command::AddNamed(Placement::Inside(thing("home/card")), "email-field".to_string(), None),
            Command::AddNamed(
                Placement::Area(Page::new("work")),
                "sign-in".to_string(),
                Some(CanvasPlacement { x: 40.0, y: -8.0 }),
            ),
            Command::Set(line.clone(), Value::text("Updated")),
            Command::Remove(line),
            Command::Move(thing("home/card"), Placement::Inside(thing("home/other"))),
            Command::Delete(Target::Thing(thing("home/card"))),
            Command::Delete(Target::Page(Page::new("work"))),
            Command::Rename(Target::Thing(thing("home/card")), "tile".to_string()),
            Command::Rename(Target::Page(Page::new("work")), "drafts".to_string()),
            Command::Create(CreateKind::Page, "new-work".to_string()),
            Command::Create(CreateKind::Template, "new-part".to_string()),
            Command::Create(CreateKind::Type, "Message".to_string()),
            Command::Place(thing("home"), CanvasPlacement { x: 7.0, y: -9.5 }),
            Command::SetEntry(Some("home".to_string())),
            Command::SetEntry(None),
        ] {
            equivalent(command);
        }
    }

    #[test]
    fn encoded_declaration_commands_preserve_type_nodes_and_share_the_runner() {
        let text_type = expr(Node::TBuiltin { name: Rc::from("text"), args: Vec::new() });
        for command in [
            Command::CreateTyped(CreateKind::ActionMember, "send".to_string(), text_type.clone()),
            Command::CreateTyped(
                CreateKind::DataMember,
                "messages".to_string(),
                expr(Node::TBuiltin { name: Rc::from("list"), args: vec![text_type.clone()] }),
            ),
            Command::SetDeclaration("types.dsn#type:Draft/field:message".to_string(), text_type),
            Command::RemoveDeclaration("types.dsn#type:Draft/field:title".to_string()),
            Command::DeleteDeclaration("types.dsn#type:Draft".to_string()),
            Command::RenameDeclaration("types.dsn#type:Draft".to_string(), "Packet".to_string()),
        ] {
            equivalent(command);
        }
    }

    #[test]
    fn encoding_preserves_authored_map_order_and_explicit_none_targets() {
        let value = Value::record(
            [(Rc::from("z"), Value::text("last")), (Rc::from("a"), Value::text("first"))]
                .into_iter()
                .collect(),
        );
        let command =
            command_value(&Command::Set(LineRef::new(&thing("home"), "identity.metadata"), value.clone()));
        assert!(field(&command, "value").same(&value));
        assert_eq!(field(&command_value(&Command::Select(None)), "target"), Value::None);
        assert_eq!(field(&command_value(&Command::SetEntry(None)), "target"), Value::None);
    }

    #[test]
    fn an_unreachable_contract_type_is_refused_in_both_entry_points() {
        let (editor, document) = fixture();
        let command = Command::Create(CreateKind::ContractType, "Receipt".to_string());
        let error = editor.apply(&command).unwrap_err();
        assert!(error.diagnostics.iter().any(|diagnostic| diagnostic.code == "D4001"));
        let (result, _) = run_command(&document, &command_value(&command), None, None).unwrap();
        assert!(!field(&result, "refusal").is_none());
        assert!(field(&result, "document").same(&document));
        let diagnostics = field(&result, "diagnostics");
        let Value::List(diagnostics) = diagnostics else { panic!("a diagnostic list") };
        assert!(diagnostics.iter().any(|diagnostic| field(diagnostic, "code") == Value::text("D4001")));
    }
}
