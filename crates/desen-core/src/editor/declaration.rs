//! Declaration edits use the same identity, checker and atomic command path
//! as thing edits (08 §6.1, §8.3 and §8.10).

use super::tree::Edit;
use super::{CreateKind, Rejection};
use crate::syntax::document::{
    Contract, Field, Member, MemberDecl, Package, Param, Sample, TypeDecl, TypeFile,
};
use crate::syntax::node::{NameOrHole, Node};
use crate::value::{Record, Value};

struct Address<'a> {
    file: &'a str,
    kind: &'a str,
    name: &'a str,
    part: Option<&'a str>,
}

fn address(identity: &str) -> Option<Address<'_>> {
    let (file, path) = identity.split_once('#')?;
    if !matches!(file, "contract.dsn" | "types.dsn") {
        return None;
    }
    let (node, part) = path.split_once('/').map_or((path, None), |(node, part)| (node, Some(part)));
    let (kind, name) = node.split_once(':')?;
    if !matches!(kind, "type" | "action" | "data") || (file == "types.dsn" && kind != "type") {
        return None;
    }
    crate::syntax::lexer::is_name(name).then_some(Address { file, kind, name, part })
}

pub(crate) fn recognizes(identity: &str) -> bool {
    address(identity).is_some()
}

/// The existing type value at a declaration identity. Key/options are values,
/// not type sites; the builder shares this native address resolver.
pub(crate) fn get_type<'a>(document: &'a Package, identity: &str) -> Option<&'a Value> {
    let at = address(identity)?;
    let part = at.part?;
    if at.kind == "type" {
        let declarations = if at.file == "types.dsn" {
            &document.types.as_ref()?.types
        } else {
            &document.contract.as_ref()?.types
        };
        let declaration = declarations.iter().find(|item| item.name == at.name)?;
        if part == "alias" {
            return declaration.alias.as_ref();
        }
        let name = part.strip_prefix("field:")?;
        return declaration.fields.iter().find(|field| field.name == name).map(|field| &field.ty);
    }
    let contract = document.contract.as_ref()?;
    let declarations = if at.kind == "action" { &contract.actions } else { &contract.data };
    let member = declarations.iter().find(|member| member.name == at.name)?;
    if part == "result" {
        return Some(&member.result);
    }
    let name = part.strip_prefix("param:")?;
    member.params.iter().find(|parameter| parameter.name == name).map(|parameter| &parameter.ty)
}

fn missing(identity: &str) -> Rejection {
    Rejection::new(format!("There is no declaration node `{identity}`."))
}

fn type_value(value: &Value) -> Result<(), Rejection> {
    if value.as_node().is_some_and(Node::is_type) {
        Ok(())
    } else {
        Err(Rejection::new("A declaration type needs a type node."))
    }
}

fn contract(document: &mut Package) -> &mut Contract {
    document.contract.get_or_insert_with(|| Contract {
        types: Vec::new(),
        data: Vec::new(),
        actions: Vec::new(),
        file: None,
    })
}

fn types<'a>(document: &'a mut Package, file: &str) -> Option<&'a mut Vec<TypeDecl>> {
    if file == "types.dsn" {
        document.types.as_mut().map(|f| &mut f.types)
    } else {
        document.contract.as_mut().map(|c| &mut c.types)
    }
}

fn members<'a>(document: &'a mut Package, kind: &str) -> Option<&'a mut Vec<MemberDecl>> {
    document.contract.as_mut().map(|c| if kind == "action" { &mut c.actions } else { &mut c.data })
}

fn named_type<'a>(document: &'a mut Package, at: &Address<'_>) -> Option<&'a mut TypeDecl> {
    types(document, at.file)?.iter_mut().find(|t| t.name == at.name)
}

fn named_member<'a>(document: &'a mut Package, at: &Address<'_>) -> Option<&'a mut MemberDecl> {
    members(document, at.kind)?.iter_mut().find(|m| m.name == at.name)
}

fn name_free(document: &Package, kind: CreateKind, name: &str) -> Result<(), Rejection> {
    let is_type = matches!(kind, CreateKind::Type | CreateKind::ContractType);
    let valid =
        if is_type { crate::syntax::lexer::is_type_name(name) } else { crate::syntax::lexer::is_name(name) };
    if !valid {
        return Err(Rejection::new(format!("`{name}` is not a declaration name.")));
    }
    let taken = if is_type {
        document
            .types
            .iter()
            .flat_map(|f| &f.types)
            .chain(document.contract.iter().flat_map(|c| &c.types))
            .any(|t| t.name == name)
    } else {
        document.contract.iter().flat_map(|c| c.data.iter().chain(&c.actions)).any(|m| m.name == name)
            || document.samples.contains_key(name)
    };
    if taken {
        Err(Rejection::new(format!("The declaration name `{name}` is already used.")))
    } else {
        Ok(())
    }
}

pub(crate) fn create(
    edit: &mut Edit,
    kind: CreateKind,
    name: &str,
    ty: Option<&Value>,
) -> Result<(), Rejection> {
    name_free(&edit.document, kind, name)?;
    match kind {
        CreateKind::Type | CreateKind::ContractType => {
            if ty.is_some() {
                return Err(Rejection::new("A record type is created without a result type."));
            }
            let declaration =
                TypeDecl { name: name.to_string(), key: None, fields: Vec::new(), alias: None, note: None };
            let file = if kind == CreateKind::Type {
                edit.document
                    .types
                    .get_or_insert_with(|| TypeFile { types: Vec::new(), file: None })
                    .types
                    .push(declaration);
                "types.dsn"
            } else {
                contract(&mut edit.document).types.push(declaration);
                "contract.dsn"
            };
            edit.written.push(format!("{file}#type:{name}"));
        }
        CreateKind::ActionMember | CreateKind::DataMember => {
            let ty =
                ty.ok_or_else(|| Rejection::new("Creating a contract member requires its result type."))?;
            type_value(ty)?;
            let declaration = MemberDecl {
                name: name.to_string(),
                params: Vec::new(),
                result: ty.clone(),
                options: Vec::new(),
                note: None,
            };
            let contract = contract(&mut edit.document);
            let kind = if kind == CreateKind::ActionMember {
                contract.actions.push(declaration);
                "action"
            } else {
                contract.data.push(declaration);
                "data"
            };
            edit.document.samples.insert(
                name.to_string(),
                Sample { name: name.to_string(), options: Vec::new(), note: None, file: None },
            );
            edit.written.extend([format!("contract.dsn#{kind}:{name}"), format!("samples/{name}.dsn")]);
        }
        _ => return Err(Rejection::new("This is not a declaration kind.")),
    }
    Ok(())
}

pub(crate) fn set(edit: &mut Edit, identity: &str, value: &Value) -> Result<(), Rejection> {
    if value.is_none() {
        return remove(edit, identity);
    }
    let at = address(identity).ok_or_else(|| missing(identity))?;
    let part =
        at.part.ok_or_else(|| Rejection::new("`set` names a declaration value, not its declaration."))?;
    if at.kind == "type" {
        let declaration = named_type(&mut edit.document, &at).ok_or_else(|| missing(identity))?;
        if let Some(name) = part.strip_prefix("field:").filter(|n| crate::syntax::lexer::is_name(n)) {
            type_value(value)?;
            declaration.alias = None;
            if let Some(field) = declaration.fields.iter_mut().find(|f| f.name == name) {
                field.ty = value.clone();
            } else {
                declaration.fields.push(Field { name: name.to_string(), ty: value.clone(), note: None });
            }
        } else if part == "alias" {
            type_value(value)?;
            declaration.fields.clear();
            declaration.key = None;
            declaration.alias = Some(value.clone());
        } else if part == "key" {
            let Value::Text(name) = value else {
                return Err(Rejection::new("A type's key is a field name as text."));
            };
            if !crate::syntax::lexer::is_name(name) {
                return Err(Rejection::new("A type's key needs a field name."));
            }
            declaration.key = Some(name.to_string());
        } else {
            return Err(missing(identity));
        }
    } else {
        let declaration = named_member(&mut edit.document, &at).ok_or_else(|| missing(identity))?;
        if let Some(name) = part.strip_prefix("param:").filter(|n| crate::syntax::lexer::is_name(n)) {
            type_value(value)?;
            if let Some(param) = declaration.params.iter_mut().find(|p| p.name == name) {
                param.ty = value.clone();
            } else {
                declaration.params.push(Param { name: name.to_string(), ty: value.clone() });
            }
        } else if part == "result" {
            type_value(value)?;
            declaration.result = value.clone();
        } else if let Some(name) =
            part.strip_prefix("option:").filter(|n| crate::syntax::parser::MEMBER_OPTIONS.contains(n))
        {
            if let Some((_, member)) = declaration.options.iter_mut().find(|(key, _)| key == name) {
                member.value = value.clone();
            } else {
                declaration.options.push((name.to_string(), Member::new(value.clone())));
            }
        } else {
            return Err(missing(identity));
        }
    }
    // Cross-field errors (key, alias, params and result) belong to the whole declaration.
    edit.written.push(format!("{}#{}:{}", at.file, at.kind, at.name));
    Ok(())
}

pub(crate) fn remove(edit: &mut Edit, identity: &str) -> Result<(), Rejection> {
    let at = address(identity).ok_or_else(|| missing(identity))?;
    let removed = if at.kind == "type" {
        if let Some(part) = at.part {
            let declaration = named_type(&mut edit.document, &at).ok_or_else(|| missing(identity))?;
            match part {
                "key" => declaration.key.take().is_some(),
                "alias" => declaration.alias.take().is_some(),
                _ => {
                    if let Some(name) = part.strip_prefix("field:") {
                        let before = declaration.fields.len();
                        declaration.fields.retain(|f| f.name != name);
                        before != declaration.fields.len()
                    } else {
                        false
                    }
                }
            }
        } else {
            let declarations = types(&mut edit.document, at.file).ok_or_else(|| missing(identity))?;
            let before = declarations.len();
            declarations.retain(|t| t.name != at.name);
            before != declarations.len()
        }
    } else if let Some(part) = at.part {
        let declaration = named_member(&mut edit.document, &at).ok_or_else(|| missing(identity))?;
        if let Some(name) = part.strip_prefix("param:") {
            let before = declaration.params.len();
            declaration.params.retain(|p| p.name != name);
            before != declaration.params.len()
        } else if let Some(name) = part.strip_prefix("option:") {
            let before = declaration.options.len();
            declaration.options.retain(|(key, _)| key != name);
            before != declaration.options.len()
        } else {
            false
        }
    } else {
        let declarations = members(&mut edit.document, at.kind).ok_or_else(|| missing(identity))?;
        let before = declarations.len();
        declarations.retain(|m| m.name != at.name);
        if before == declarations.len() {
            false
        } else {
            let sample = format!("samples/{}.dsn", at.name);
            edit.document.samples.remove(at.name);
            edit.map.add(sample, None);
            true
        }
    };
    if !removed {
        return Err(missing(identity));
    }
    if edit
        .document
        .contract
        .as_ref()
        .is_some_and(|c| c.types.is_empty() && c.data.is_empty() && c.actions.is_empty())
    {
        edit.document.contract = None;
    }
    if edit.document.types.as_ref().is_some_and(|t| t.types.is_empty()) {
        edit.document.types = None;
    }
    edit.map.add(identity.to_string(), None);
    edit.written.push(format!("{}#{}:{}", at.file, at.kind, at.name));
    Ok(())
}

pub(crate) fn rename(edit: &mut Edit, identity: &str, name: &str) -> Result<(), Rejection> {
    let at = address(identity).ok_or_else(|| missing(identity))?;
    if at.part.is_some() {
        return Err(Rejection::new(
            "This build renames declarations; field and parameter renames are not implemented.",
        ));
    }
    if name == at.name {
        return Ok(());
    }
    if edit
        .document
        .manifest
        .options
        .iter()
        .find(|(key, _)| key == "version")
        .is_some_and(|(_, member)| matches!(&member.value, Value::Text(version) if &**version != "0.0.0"))
    {
        return Err(Rejection::new(
            "Renaming a published declaration requires its last-published baseline; this engine build does not provide it.",
        ));
    }
    let kind = match (at.file, at.kind) {
        ("types.dsn", "type") => CreateKind::Type,
        (_, "type") => CreateKind::ContractType,
        (_, "action") => CreateKind::ActionMember,
        _ => CreateKind::DataMember,
    };
    name_free(&edit.document, kind, name)?;
    if at.kind == "type" {
        named_type(&mut edit.document, &at).ok_or_else(|| missing(identity))?.name = name.to_string();
    } else {
        named_member(&mut edit.document, &at).ok_or_else(|| missing(identity))?.name = name.to_string();
        if let Some(mut sample) = edit.document.samples.remove(at.name) {
            sample.name = name.to_string();
            edit.document.samples.insert(name.to_string(), sample);
        }
        edit.map.add(format!("samples/{}.dsn", at.name), Some(format!("samples/{name}.dsn")));
    }
    rewrite_document(&mut edit.document, &mut |node| match node {
        Node::TNamed { package: None, name: target } if at.kind == "type" && &**target == at.name => {
            Some(Value::expr(Node::TNamed { package: None, name: name.into() }))
        }
        Node::MemberCall { member, args } if at.kind != "type" && &**member == at.name => {
            Some(Value::expr(Node::MemberCall { member: name.into(), args: args.clone() }))
        }
        Node::Invoke { target: NameOrHole::Name(target), arguments }
            if at.kind != "type" && &**target == at.name =>
        {
            Some(Value::expr(Node::Invoke {
                target: NameOrHole::Name(name.into()),
                arguments: arguments.clone(),
            }))
        }
        _ => None,
    });
    edit.map.add(identity.to_string(), Some(format!("{}#{}:{name}", at.file, at.kind)));
    edit.written.push(format!("{}#{}:{name}", at.file, at.kind));
    Ok(())
}

pub(super) fn rewrite_document(document: &mut Package, f: &mut dyn FnMut(&Node) -> Option<Value>) {
    fn rewrite(value: &Value, f: &mut dyn FnMut(&Node) -> Option<Value>) -> Value {
        match value {
            Value::Record(fields) => {
                Value::record(fields.iter().map(|(key, v)| (key.clone(), rewrite(v, f))).collect::<Record>())
            }
            Value::List(items) => Value::list(items.iter().map(|v| rewrite(v, f)).collect()),
            _ => super::refs::map_value(value, f),
        }
    }
    fn declaration(declaration: &mut TypeDecl, f: &mut dyn FnMut(&Node) -> Option<Value>) {
        if let Some(alias) = &mut declaration.alias {
            *alias = rewrite(alias, f);
        }
        for field in &mut declaration.fields {
            field.ty = rewrite(&field.ty, f);
        }
    }
    for declaration_ in document.types.iter_mut().flat_map(|f| &mut f.types) {
        declaration(declaration_, f);
    }
    // Parameter and state types (`var(c)`) live in declaration values,
    // which the line rewrite below reaches.
    if let Some(contract) = &mut document.contract {
        for declaration_ in &mut contract.types {
            declaration(declaration_, f);
        }
        for member in contract.data.iter_mut().chain(&mut contract.actions) {
            member.result = rewrite(&member.result, f);
            for param in &mut member.params {
                param.ty = rewrite(&param.ty, f);
            }
            for (_, option) in &mut member.options {
                option.value = rewrite(&option.value, f);
            }
        }
    }
    for tree in
        document.pages.values_mut().flat_map(|page| &mut page.trees).chain(document.templates.values_mut())
    {
        for thing in &mut tree.things {
            for member in thing.arguments.values_mut() {
                member.value = rewrite(&member.value, f);
            }
            for (_, member) in &mut thing.properties {
                member.value = rewrite(&member.value, f);
            }
        }
    }
    for collection in document.variables.values_mut() {
        collection.ty = rewrite(&collection.ty, f);
        for entry in &mut collection.entries {
            entry.value = rewrite(&entry.value, f);
            if let Some(modes) = &mut entry.modes {
                for mode in modes {
                    mode.value = rewrite(&mode.value, f);
                }
            }
        }
    }
    for sample in document.samples.values_mut() {
        for (_, member) in &mut sample.options {
            member.value = rewrite(&member.value, f);
        }
    }
}
