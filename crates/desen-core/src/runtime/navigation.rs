//! Destination mounts and URL routes (03 §13–14, schema/04 N1–N5).
use std::collections::BTreeMap;
use std::rc::Rc;

use desen_frame::{NavigationOperation, Request};

use super::mount;
use super::scope::Cx;
use super::world::{Effect, G, Site, SlotId, World};
use crate::compile::{DefId, Program};
use crate::eval::{EvalError, EvalResult};
use crate::types::Type;
use crate::value::{Record, ThingRef, Value};

const DESTINATIONS: usize = 64;

#[derive(Debug, Clone)]
pub(crate) struct Destination {
    pub root: ThingRef,
    slot: SlotId,
    screen: DefId,
    arguments: Record,
}

impl Destination {
    /// About how many heap bytes its arguments hold.
    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        self.arguments.heap_bytes(seen)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Command {
    screen: Option<DefId>,
    arguments: Record,
    replace: bool,
    history_back: bool,
}

impl Command {
    /// About how many heap bytes its arguments hold.
    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        self.arguments.heap_bytes(seen)
    }
}

fn pattern(program: &Program, screen: DefId) -> Option<&str> {
    program.def(screen)?.layer.props.iter().find_map(|p| {
        if p.key.as_ref() == "navigation.route"
            && let Value::Text(text) = &p.value
        {
            return Some(text.as_ref());
        }
        None
    })
}

fn arguments(cx: &mut Cx<'_>, g: &mut G, screen: DefId, given: &Record) -> EvalResult<Record> {
    let program = cx.w.program.clone();
    let def = program.def(screen).ok_or_else(|| EvalError::new("R7101", "No such screen."))?;
    let template = program.file(def.file).is_some_and(|file| file.kind == crate::compile::FileKind::Template);
    let example = if template {
        match def.examples.first().and_then(|example| example.arguments.as_ref()) {
            Some(arguments) => match super::props::eval_at(cx, g, Site::Definition(screen), arguments)? {
                Value::Record(arguments) => Some(arguments),
                _ => {
                    return Err(EvalError::new(
                        "R7006",
                        "A template main example must contain argument fields.",
                    ));
                }
            },
            None => None,
        }
    } else {
        None
    };
    if given.iter().any(|(name, _)| !def.layer.params.iter().any(|parameter| parameter.name == *name)) {
        return Err(EvalError::new("R7005", "The entry received an unknown parameter."));
    }
    let mut out = Record::new();
    for param in &def.layer.params {
        let value = match given.get(&param.name).filter(|v| !v.is_none()).or_else(|| {
            example.as_ref().and_then(|example| example.get(&param.name)).filter(|value| !value.is_none())
        }) {
            Some(value) => value.clone(),
            None => match &param.default {
                Some(value) => super::props::eval_at(cx, g, Site::Definition(screen), value)?,
                None if template => super::props::zero_of(cx, &param.ty).unwrap_or(Value::None),
                None => Value::None,
            },
        };
        if value.is_none() && !program.types.unfold(&param.ty).is_optional() {
            return Err(EvalError::new(
                "R7006",
                format!("The required parameter `${}` has no value.", param.name),
            ));
        }
        out.insert(param.name.clone(), super::props::param_value(param, value, &program.types)?);
    }
    Ok(out)
}

/// An entry's changing host arguments update the same mounted copy.
/// Native parameter conversion, ranges and fallback are shared with launch.
pub(crate) fn source_arguments(cx: &mut Cx<'_>, g: &mut G, given: Record) -> EvalResult<()> {
    if cx.w.source_pending_entry {
        let entry = cx.w.program.entry.ok_or_else(|| EvalError::new("R7101", "The source has no entry."))?;
        let args = arguments(cx, g, entry, &given)?;
        // Retry only the entry mount. The launched world's RNG, clock,
        // memory store and request ledger are not reinitialized.
        if push(cx, g, entry, args, false) {
            cx.w.source_entry = cx.w.root;
            cx.w.source_pending_entry = false;
            address(cx, g, NavigationOperation::Replace);
        }
        return Ok(());
    }
    let Some(root) = cx.w.source_entry.filter(|root| cx.w.is_mounted(*root)) else { return Ok(()) };
    let Some((def, copy)) = cx.w.thing(root).map(|thing| (thing.def, thing.copy)) else { return Ok(()) };
    let Some((slot, params)) = cx.w.copy(copy).map(|copy| (copy.slot, copy.params.clone())) else {
        return Ok(());
    };
    let next = arguments(cx, g, def, &given)?;
    let before = cx.w.slot(slot).and_then(|slot| slot.arguments.clone()).unwrap_or_default();
    if before == next {
        return Ok(());
    }
    if let Some(slot) = cx.w.slot_mut(slot) {
        slot.arguments = Some(next.clone());
    }
    let program = cx.w.program.clone();
    for (param, node) in mount::declared_params(&program, def, true).iter().zip(params) {
        if before.get(&param.name) == next.get(&param.name) {
            continue;
        }
        if mount::own_bind_cell(&program, def, param) {
            if let Some(value) = next.get(&param.name) {
                super::transaction::write_kept(cx.w, g, node, value.clone());
            }
        } else {
            g.invalidate(node);
        }
    }
    if let Some(destination) = cx.w.destinations.iter_mut().find(|destination| destination.root == root) {
        destination.arguments = next;
    }
    if let Some(&cell) = cx.w.globals.get("navigation.history") {
        let value = history(cx.w);
        super::transaction::write_kept(cx.w, g, cell, value);
    }
    Ok(())
}

/// Queue only effects of a successful action savepoint. Mount changes run
/// in maintenance after the action transaction commits.
pub(crate) fn request(
    cx: &mut Cx<'_>,
    g: &mut G,
    screen: Option<DefId>,
    args: Record,
    replace: bool,
) -> EvalResult<()> {
    let args = match screen {
        Some(screen) => arguments(cx, g, screen, &args)?,
        None => args,
    };
    if let Some(task) = &mut cx.w.task {
        task.effects.push(Effect::Navigate { screen, arguments: args, replace, history_back: false });
    }
    Ok(())
}

pub(crate) fn commit(w: &mut World, from: usize) {
    let Some(task) = &mut w.task else { return };
    let mut retained = Vec::new();
    for effect in task.effects.drain(from..) {
        match effect {
            Effect::Navigate { screen, arguments, replace, history_back } => {
                w.pending_navigation.push_back(Command { screen, arguments, replace, history_back });
            }
            effect => retained.push(effect),
        }
    }
    task.effects.extend(retained);
}

fn descriptor(program: &Program, screen: DefId, args: &Record, overlay: bool) -> Value {
    let mut fields: Record = [
        (Rc::from("screen"), Value::text(program.def(screen).map_or("", |d| &d.name))),
        (Rc::from("arguments"), Value::record(args.clone())),
    ]
    .into_iter()
    .collect();
    if overlay {
        fields.insert(Rc::from("overlay"), Value::Boolean(false));
    }
    Value::record(fields)
}

fn history(w: &World) -> Value {
    Value::list(
        w.destinations
            .iter()
            .map(|d| descriptor(&w.program, d.screen, &d.arguments, false))
            .collect::<Vec<_>>(),
    )
}

fn sync(cx: &mut Cx<'_>, g: &mut G) {
    let value = history(cx.w);
    if let Some(&cell) = cx.w.globals.get("navigation.history") {
        g.write(cell, value);
    }
    cx.w.root = cx.w.destinations.last().map(|d| d.root);
    cx.w.root_slot = cx.w.destinations.last().map(|d| d.slot);
    // A screen mounted before it joined the stack joins its id lookups now.
    mount::bump_id_structure(cx, g);
}

pub(crate) fn current(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> EvalResult<Value> {
    // A current descriptor never changes within a mount, but its reader
    // must invalidate when that mount is removed.
    cx.read(g, cx.w.structure)?;
    let mut root = thing;
    while let Some(parent) = cx.w.thing(root).and_then(|t| t.parent) {
        root = parent;
    }
    if let Some(&cell) = cx.w.globals.get("navigation.history") {
        cx.read(g, cell)?;
    }
    if let Some(dest) = cx.w.destinations.iter().find(|d| d.root == root) {
        return Ok(descriptor(&cx.w.program, dest.screen, &dest.arguments, true));
    }
    // The mount's create/mount handlers run before the mount is added
    // to the stack; its root slot already carries its frozen arguments.
    let t = cx.w.thing(root).ok_or_else(|| EvalError::new("R7011", "The thing is not mounted."))?;
    let slot = cx.w.copy(t.copy).and_then(|c| cx.w.slot(c.slot));
    Ok(descriptor(
        &cx.w.program,
        t.def,
        slot.and_then(|s| s.arguments.as_ref()).unwrap_or(&Record::new()),
        true,
    ))
}

fn address(cx: &mut Cx<'_>, g: &mut G, operation: NavigationOperation) {
    let dest = cx.w.destinations.last().cloned();
    let url = dest.and_then(|d| url(cx, g, d.screen, &d.arguments));
    if let Some(task) = &mut cx.w.task {
        task.effects.push(Effect::Request(Request::Navigation { operation, url, input: None }));
    }
}

fn remove(cx: &mut Cx<'_>, g: &mut G, dest: Destination) {
    mount::unmount(cx, g, dest.root);
    mount::bury_slot(cx, g, dest.slot);
}

fn push(cx: &mut Cx<'_>, g: &mut G, screen: DefId, args: Record, replace: bool) -> bool {
    let old_root = cx.w.root;
    let old_slot = cx.w.root_slot;
    let slot = mount::add_root(cx, g, screen, args.clone());
    let root =
        cx.w.slot(slot).and_then(|s| s.copies.first()).and_then(|c| cx.w.copy(*c)).and_then(|c| c.thing);
    let Some(root) = root else {
        mount::bury_slot(cx, g, slot);
        cx.w.root = old_root;
        cx.w.root_slot = old_slot;
        return false;
    };
    if replace && let Some(old) = cx.w.destinations.pop() {
        remove(cx, g, old);
    }
    cx.w.destinations.push(Destination { root, slot, screen, arguments: args });
    if let Some(reload) = cx.w.reload.as_mut()
        && let Some(index) = reload.current
    {
        reload.roots.insert(root, index);
    }
    if cx.w.destinations.len() > DESTINATIONS {
        let oldest = cx.w.destinations.remove(0);
        remove(cx, g, oldest);
        cx.w.report(
            "R7210",
            format!("The destination stack exceeded {DESTINATIONS}; its oldest mount was removed."),
            None,
        );
    }
    sync(cx, g);
    true
}

pub(crate) fn maintain(cx: &mut Cx<'_>, g: &mut G) {
    // The fixed queue belongs to committed transactions. Lifecycle actions
    // join the next maintenance after this transaction commits.
    let commands = std::mem::take(&mut cx.w.pending_navigation);
    if !commands.is_empty() {
        cx.w.dirty_parents.full = true;
    }
    for command in commands {
        match command.screen {
            Some(screen) if command.history_back => {
                let found =
                    cx.w.destinations
                        .iter()
                        .enumerate()
                        .rev()
                        .skip(1)
                        .find(|(_, d)| d.screen == screen && d.arguments == command.arguments)
                        .map(|(i, _)| i);
                if let Some(index) = found {
                    while cx.w.destinations.len() > index + 1 {
                        if let Some(old) = cx.w.destinations.pop() {
                            remove(cx, g, old);
                        }
                    }
                    sync(cx, g);
                    address(cx, g, NavigationOperation::Back);
                } else if push(cx, g, screen, command.arguments, true) {
                    address(cx, g, NavigationOperation::Back);
                }
            }
            Some(screen) => {
                if push(cx, g, screen, command.arguments, command.replace) {
                    address(
                        cx,
                        g,
                        if command.replace {
                            NavigationOperation::Replace
                        } else {
                            NavigationOperation::Push
                        },
                    );
                }
            }
            None if cx.w.destinations.len() > 1 => {
                if let Some(old) = cx.w.destinations.pop() {
                    remove(cx, g, old);
                }
                sync(cx, g);
                address(cx, g, NavigationOperation::Back);
            }
            None => {
                super::requests::observe(cx, "navigation.back", &Record::new());
            }
        }
    }
}

pub(crate) fn reload_destinations(w: &World) -> Vec<super::reload::Destination> {
    w.destinations
        .iter()
        .map(|destination| super::reload::Destination {
            identity: w.program.runtime_identity(destination.screen),
            arguments: destination.arguments.clone(),
        })
        .collect()
}

/// Rebuild through the ordinary argument validation and root mount path.
/// Destination ordinals distinguish repeated copies of the same screen.
fn launch_reloaded(cx: &mut Cx<'_>, g: &mut G, entry: DefId, given: &Record) -> Option<bool> {
    let reload = cx.w.reload.as_ref()?;
    let program = cx.w.program.clone();
    if reload.destinations.is_empty()
        || reload.configured_entry.as_deref() != Some(program.runtime_identity(entry).as_str())
    {
        return None;
    }
    let saved = reload.destinations.clone();
    let source_entry = reload.source_entry;
    let definitions: BTreeMap<_, _> = program
        .screens
        .values()
        .copied()
        .chain([entry])
        .map(|definition| (program.runtime_identity(definition), definition))
        .collect();
    if let Some(reload) = cx.w.reload.as_mut() {
        reload.navigation_restored = true;
    }
    let mut mounted = false;
    for (index, destination) in saved.into_iter().enumerate() {
        let Some(&definition) = definitions.get(&destination.identity) else { continue };
        let given = if Some(index) == source_entry { given.clone() } else { destination.arguments };
        if let Some(reload) = cx.w.reload.as_mut() {
            reload.current = Some(index);
        }
        match arguments(cx, g, definition, &given) {
            Ok(arguments) => {
                mounted |= push(cx, g, definition, arguments, false);
            }
            Err(error) => {
                let origin = cx.w.site_origin(Site::Definition(definition));
                cx.w.report(error.code, error.message, Some(origin));
            }
        }
    }
    if !cx.w.destinations.is_empty() {
        address(cx, g, NavigationOperation::Replace);
    }
    Some(mounted)
}

pub(crate) fn launch(cx: &mut Cx<'_>, g: &mut G, link: Option<&str>, given: Record) -> bool {
    let cell = g.cell(Value::list(Vec::new()));
    cx.w.globals.insert("navigation.history", cell);
    let Some(entry) = cx.w.program.entry else { return false };
    if let Some(restored) = launch_reloaded(cx, g, entry, &given) {
        return restored;
    }
    let matched = link.and_then(|link| matched(cx, g, link));
    let mut entry_args = matched
        .as_ref()
        .filter(|(screen, _)| *screen == entry)
        .map(|(_, args)| args.clone())
        .unwrap_or_default();
    for (name, value) in given.iter() {
        entry_args.insert(name.clone(), value.clone());
    }
    let mounted = match arguments(cx, g, entry, &entry_args) {
        Ok(args) => push(cx, g, entry, args, false),
        Err(error) => {
            let origin = cx.w.site_origin(Site::Definition(entry));
            cx.w.report(error.code, error.message, Some(origin));
            false
        }
    };
    if let Some((screen, args)) = matched.filter(|(screen, _)| *screen != entry) {
        push(cx, g, screen, args, false);
    }
    if !cx.w.destinations.is_empty() {
        address(cx, g, NavigationOperation::Replace);
    }
    mounted
}

pub(crate) fn deep_link(cx: &mut Cx<'_>, g: &mut G, link: &str) -> bool {
    match matched(cx, g, link) {
        Some((screen, args)) => request(cx, g, Some(screen), args, false).is_ok(),
        None => {
            cx.w.report("R7101", "No screen route matches the deep link.".into(), None);
            false
        }
    }
}

pub(crate) fn history_back(cx: &mut Cx<'_>, g: &mut G, link: &str) -> bool {
    let Some((screen, arguments)) = matched(cx, g, link) else {
        cx.w.report("R7101", "No screen route matches the browser back target.".into(), None);
        return false;
    };
    if let Some(task) = &mut cx.w.task {
        task.effects.push(Effect::Navigate {
            screen: Some(screen),
            arguments,
            replace: true,
            history_back: true,
        });
        true
    } else {
        false
    }
}

pub(crate) fn back(cx: &mut Cx<'_>, g: &mut G) -> bool {
    if cx.w.destinations.len() <= 1 {
        return super::requests::observe(cx, "navigation.back", &Record::new());
    }
    request(cx, g, None, Record::new(), false).is_ok()
}

fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3)?;
            let digit = |b: u8| (b as char).to_digit(16).map(|n| n as u8);
            out.push(digit(hex[0])? * 16 + digit(hex[1])?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    const HEX: &[u8] = b"0123456789ABCDEF";
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 15) as usize] as char);
        }
    }
    out
}

fn scalar(text: &str, ty: &Type, program: &Program) -> Option<Value> {
    let mut ty = ty.clone();
    for _ in 0..16 {
        ty = program.types.unfold(&ty);
        if let Type::Optional(inner) = ty {
            ty = (*inner).clone();
        } else {
            break;
        }
    }
    match ty {
        Type::Text => Some(Value::text(text)),
        Type::Boolean => match text {
            "true" => Some(Value::Boolean(true)),
            "false" => Some(Value::Boolean(false)),
            _ => None,
        },
        Type::Number => {
            let value = text.strip_prefix('-').unwrap_or(text);
            let mut parts = value.split('.');
            let whole = parts.next()?;
            if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let fraction = parts.next().unwrap_or("");
            if value.contains('.') && (fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit())) {
                return None;
            }
            if parts.next().is_some() {
                return None;
            }
            let digits = [whole.as_bytes(), fraction.as_bytes()].concat();
            let number =
                crate::base::number::decimal_to_f64(text.starts_with('-'), &digits, -(fraction.len() as i64));
            number.is_finite().then_some(Value::Number(number))
        }
        Type::Symbols(names) => {
            names.iter().find(|name| name.as_ref() == text).map(|name| Value::Symbol(name.clone()))
        }
        _ => None,
    }
}

fn parts(link: &str) -> Option<(&str, &str)> {
    let link = link.split('#').next()?;
    let path = if let Some((_, rest)) = link.split_once("://") {
        let start = rest.find(['/', '?']).unwrap_or(rest.len());
        &rest[start..]
    } else {
        link
    };
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let path = if path.is_empty() { "/" } else { path };
    path.starts_with('/').then_some((path, query))
}

fn segments(path: &str) -> Vec<&str> {
    let path = path.strip_prefix('/').unwrap_or(path).trim_end_matches('/');
    if path.is_empty() { Vec::new() } else { path.split('/').collect() }
}

fn matched(cx: &mut Cx<'_>, g: &mut G, link: &str) -> Option<(DefId, Record)> {
    let (path, query) = parts(link)?;
    let incoming: Vec<String> = segments(path).into_iter().map(decode).collect::<Option<_>>()?;
    let mut queries = BTreeMap::new();
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        // The first occurrence decides, including an invalid first value.
        if let Some(key) = decode(key) {
            queries.entry(key).or_insert_with(|| decode(value));
        }
    }
    let program = cx.w.program.clone();
    let mut candidates: Vec<(usize, Vec<bool>, DefId, Record)> = Vec::new();
    for &screen in program.screens.values() {
        let Some(route) = pattern(&program, screen) else { continue };
        let expected = segments(route);
        let wildcard = route == "*";
        if !wildcard && expected.len() != incoming.len() {
            continue;
        }
        let def = program.def(screen)?;
        let mut given = Record::new();
        let mut literals = Vec::new();
        let mut valid = true;
        if !wildcard {
            for (part, text) in expected.iter().zip(&incoming) {
                if let Some(name) = part.strip_prefix(':') {
                    let value = def
                        .layer
                        .params
                        .iter()
                        .find(|p| p.name.as_ref() == name)
                        .and_then(|p| scalar(text, &p.ty, &program));
                    if let Some(value) = value {
                        given.insert(Rc::from(name), value);
                    } else {
                        valid = false;
                        break;
                    }
                    literals.push(false);
                } else {
                    if *part != text {
                        valid = false;
                        break;
                    }
                    literals.push(true);
                }
            }
        }
        if !valid {
            continue;
        }
        for param in &def.layer.params {
            if given.get(&param.name).is_some() {
                continue;
            }
            if let Some(text) = queries.get(param.name.as_ref()) {
                if let Some(value) = text.as_ref().and_then(|text| scalar(text, &param.ty, &program)) {
                    given.insert(param.name.clone(), value);
                } else {
                    valid = false;
                    break;
                }
            }
        }
        if valid && let Ok(args) = arguments(cx, g, screen, &given) {
            candidates.push((
                if wildcard { 0 } else { literals.iter().filter(|&&x| x).count() + 1 },
                literals,
                screen,
                args,
            ));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    candidates.into_iter().next().map(|(_, _, screen, args)| (screen, args))
}

fn format(value: &Value) -> Option<String> {
    match value {
        Value::Text(text) | Value::Symbol(text) => Some(text.to_string()),
        Value::Boolean(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn url(cx: &mut Cx<'_>, g: &mut G, screen: DefId, args: &Record) -> Option<String> {
    let program = cx.w.program.clone();
    let route = pattern(&program, screen)?;
    if route == "*" {
        return None;
    }
    let mut used = Vec::new();
    let mut path = String::from("/");
    let mut paths = Vec::new();
    for part in segments(route) {
        paths.push(if let Some(name) = part.strip_prefix(':') {
            used.push(name.to_string());
            encode(&format(args.get(name)?)?)
        } else {
            encode(part)
        });
    }
    path.push_str(&paths.join("/"));
    let def = program.def(screen)?;
    let mut query = Vec::new();
    for param in &def.layer.params {
        if used.iter().any(|name| name == param.name.as_ref()) {
            continue;
        }
        let Some(value) = args.get(&param.name) else { continue };
        let default = param
            .default
            .as_ref()
            .and_then(|v| super::props::eval_at(cx, g, Site::Definition(screen), v).ok())
            .unwrap_or(Value::None);
        if value == &default {
            continue;
        }
        if let Some(value) = format(value)
            && scalar(&value, &param.ty, &program).is_some()
        {
            query.push(format!("{}={}", encode(&param.name), encode(&value)));
        }
    }
    if !query.is_empty() {
        path.push('?');
        path.push_str(&query.join("&"));
    }
    Some(path)
}
