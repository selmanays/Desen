//! Derived values: the computations behind every derived node (07 §5.2).
//!
//! Property leaves resolve by precedence (03 §11): the thing's own lines,
//! its own `structure.spread`, the template root's lines, the template
//! root's spread, then the `data.schema` default. Inside a rank a smaller
//! coverage comes first. The first candidate whose value is not `none`
//! decides; a candidate that fails gives the schema default and is reported
//! (07 §15). Effective leaves then inherit along the logical parents
//! (schema/00 §10.2).

use std::cell::RefCell;
use std::rc::Rc;

use super::BindSource;
use super::evaluate;
use super::scope::{Cx, EVALUATION_STEPS, Scope};
use super::world::{Budget, CopyId, G, LayerKind, LeafInfo, NodeKind, Site, SlotId, WatcherId};
use crate::compile::{DefaultKey, FileKind, Layer, PropLine, Source, VariableValue, spread_reaches};
use crate::eval::{EvalError, EvalResult, Locals};
use crate::leaf;
use crate::reactive::{Compute, NodeId, ReadError};
use crate::schema::{self, Leaf};
use crate::types::lower::{NameContext, lower_text};
use crate::types::{Type, zero_value};
use crate::value::{Record, ThingRef, Value};

#[cfg(test)]
thread_local! {
    static COMPUTATIONS: RefCell<Option<std::collections::BTreeMap<NodeId, usize>>> = const { RefCell::new(None) };
}

#[cfg(test)]
pub(super) fn take_computations() -> std::collections::BTreeMap<NodeId, usize> {
    COMPUTATIONS.with(|runs| runs.borrow_mut().replace(Default::default()).unwrap_or_default())
}

impl Compute<Value, EvalError, Rc<str>> for Cx<'_> {
    fn project<'v>(&self, value: &'v Value, key: &Rc<str>) -> Option<&'v Value> {
        let Value::Record(record) = value else { return None };
        let selected = record.get(key).unwrap_or(&Value::None);
        (!selected.has_runtime_references()).then_some(selected)
    }

    fn replaced(&mut self, old: Value) {
        if self.w.exact {
            self.w.replaced.push(old);
        }
    }

    fn compute(&mut self, g: &mut G, node: NodeId) -> Result<Value, ReadError<EvalError>> {
        #[cfg(test)]
        COMPUTATIONS.with(|runs| {
            if let Some(runs) = &mut *runs.borrow_mut() {
                *runs.entry(node).or_default() += 1;
            }
        });
        let Some(kind) = self.w.nodes.get(&node).copied() else { return Err(ReadError::Removed) };
        self.w.budgets.push(Budget::Evaluation(EVALUATION_STEPS));
        let result = match kind {
            NodeKind::Derived { thing, layer, index } => derived(self, g, thing, layer, index),
            NodeKind::DataSource { thing, layer, index } => {
                super::canvas::source(self, g, Site::Thing(thing, layer), index)
            }
            NodeKind::DataArguments { site, index, .. } => super::sources::arguments(self, g, site, index),
            NodeKind::Param { copy, index } => param(self, g, copy, index),
            NodeKind::BindAliases { copy } => super::actions::bind_aliases(self, g, copy),
            NodeKind::Line { thing, layer, index } => line(self, g, thing, layer, index),
            NodeKind::Spread { thing, layer } => spread(self, g, thing, layer),
            NodeKind::Leaf { thing, leaf } => Ok(resolve_leaf(self, g, thing, leaf)),
            NodeKind::PresentedLeaf { thing, leaf } => super::presentation::compute(self, g, thing, leaf),
            NodeKind::MotionEnabled { thing } => super::presentation::clock::source_enabled(self, g, thing),
            NodeKind::MotionStops { thing, leaf } => super::presentation::prepare(self, g, thing, leaf),
            NodeKind::TransitionSource { thing, leaf } => {
                super::presentation::transition::source(self, g, thing, leaf)
            }
            NodeKind::AnimationGate { thing, leaf } => {
                super::presentation::animation::gate(self, g, thing, leaf)
            }
            NodeKind::Held { thing, leaf } => {
                Ok(assigned(self, g, thing, leaf, false).unwrap_or(Value::None))
            }
            NodeKind::Effective { thing, leaf } => compute_effective(self, g, thing, leaf),
            NodeKind::Selection { thing } => super::selection::selected(self, g, thing),
            NodeKind::InputValidation { thing } => input_validation(self, g, thing),
            NodeKind::WindowTextRange { thing, signal } => super::window_range::value(self, g, thing, signal),
            NodeKind::ImageInput { thing, leaf } => super::images::input(self, g, thing, leaf),
            NodeKind::MediaInput { thing, source } => super::media::input(self, g, thing, source),
            NodeKind::Mounted { copy } => mounted(self, g, copy),
            NodeKind::Source { slot } => source(self, g, slot),
            NodeKind::Test { watcher } => test(self, g, watcher),
            NodeKind::IdIndex => id_index(self, g),
            NodeKind::AccessibilityModal => super::accessibility::modal(self, g),
            NodeKind::AccessibilityOwnership => super::accessibility::ownership(self, g),
            NodeKind::AccessibilityLive { thing } => super::accessibility::input(self, g, thing),
        };
        self.w.budgets.pop();
        result.map_err(ReadError::Failed)
    }
}

/// Native root configuration is a tracked cell only in worlds that use
/// it. Ordinary worlds allocate no additional mode node.
fn root_modes(cx: &mut Cx<'_>, g: &mut G) -> EvalResult<Record> {
    if let Some(canvas) = &cx.w.canvas {
        return Ok(canvas.modes.clone());
    }
    match cx.w.root_modes {
        Some(cell) => match cx.read(g, cell)? {
            Value::Record(modes) => Ok((*modes).clone()),
            _ => Ok(Record::new()),
        },
        None => Ok(Record::new()),
    }
}

/// Evaluates a value at a site outside any action.
pub(crate) fn eval_at(cx: &mut Cx<'_>, g: &mut G, site: Site, value: &Value) -> EvalResult<Value> {
    if !matches!(value, Value::Expr(_)) {
        return Ok(value.clone());
    }
    let mut locals = Locals::new();
    let mut scope = Scope { cx, g, site, event: None, tokens: Default::default() };
    evaluate::value(value, &mut locals, &mut scope)
}

pub(super) fn convert_at(cx: &Cx<'_>, site: Site, value: Value, ty: &Type) -> EvalResult<Value> {
    let types = cx.w.program.asset_types(cx.w.site_def(site));
    evaluate::convert(value, ty, &types)
}

fn layer_def<'p>(program: &'p crate::compile::Program, cx: &Cx<'_>, site: Site) -> Option<&'p Layer> {
    cx.w.site_def(site).and_then(|d| program.def(d)).map(|d| &d.layer)
}

fn missing() -> EvalError {
    EvalError::new("R7011", "The thing is not mounted.")
}

fn derived(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, layer: LayerKind, index: usize) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    let site = Site::Thing(thing, layer);
    let decl = layer_def(&program, cx, site).and_then(|l| l.derived.get(index)).ok_or_else(missing)?;
    let value = eval_at(cx, g, site, &decl.value)?;
    match &decl.ty {
        Some(ty) => convert_at(cx, site, value, ty),
        None => Ok(value),
    }
}

/// A parameter value (03 §4.1–§4.2): the argument, evaluated in the host
/// scope; its default, or `none`, when the argument is missing or `none`.
fn param(cx: &mut Cx<'_>, g: &mut G, copy: CopyId, index: usize) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    let slot = cx.w.copy(copy).map(|c| c.slot).ok_or_else(missing)?;
    let def = program.def(cx.w.slot(slot).ok_or_else(missing)?.def).ok_or_else(missing)?;
    let template = def.instance_of.and_then(|t| program.def(t));
    // A screen root's parameters are its own.
    let decl = match template {
        Some(t) => t.layer.params.get(index),
        None => def.layer.params.get(index),
    }
    .ok_or_else(missing)?;
    let argument =
        cx.w.slot(slot)
            .and_then(|s| s.arguments.as_ref())
            .and_then(|args| args.get(&decl.name))
            .cloned()
            .or_else(|| def.arguments.iter().find(|(name, _)| *name == decl.name).map(|(_, v)| v.clone()));
    let value = match argument {
        Some(argument) => {
            let site = Site::Copy(copy, LayerKind::Own);
            let value = eval_at(cx, g, site, &argument)?;
            if value.is_none() { value } else { convert_at(cx, site, value, &decl.ty)? }
        }
        None => Value::None,
    };
    // A default is a constant of the declaring layer: the template's, or a
    // screen root's own.
    let declaring = if template.is_some() { LayerKind::Template } else { LayerKind::Own };
    let value = match (value, &decl.default) {
        (Value::None, Some(default)) => {
            let site = Site::Copy(copy, declaring);
            let value = eval_at(cx, g, site, default)?;
            if value.is_none() { value } else { convert_at(cx, site, value, &decl.ty)? }
        }
        (value, _) => value,
    };
    // On the canvas a missing required argument takes its type's zero value
    // (08 §11.1 item 7); an instance without one is empty and has no copy
    // parameters (`Program::for_canvas`).
    if value.is_none()
        && !decl.ty.is_optional()
        && cx.w.canvas.is_some()
        && let Some(zero) = zero_of(cx, &decl.ty)
    {
        return param_value(decl, zero, &program.types);
    }
    if value.is_none() && !decl.ty.is_optional() {
        return Err(EvalError::new(
            "R7006",
            format!("The required parameter `${}` has no value.", decl.name),
        ));
    }
    param_value(decl, value, &program.types)
}

/// A parameter's value at its argument boundary (05 §3.8 item 3):
/// converted to its type and put in its `range` (04 §1.2). A parameter
/// range has only clamping forms (D3017), so no value takes a fallback.
pub(super) fn param_value(
    decl: &crate::compile::ParamDecl,
    value: Value,
    types: &dyn crate::types::TypeEnv,
) -> EvalResult<Value> {
    let value = evaluate::convert(value, &decl.ty, types)?;
    match &decl.range {
        Some(range) => range.apply(value, &Value::None),
        None => Ok(value),
    }
}

fn line(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, layer: LayerKind, index: usize) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    let site = Site::Thing(thing, layer);
    let line = layer_def(&program, cx, site).and_then(|l| l.props.get(index)).ok_or_else(missing)?;
    if &*line.key == "state.mode" && matches!(line.value, Value::Expr(_)) {
        // A thing's own `state.mode` resolves its `var()`s in its parent's
        // modes (04 §7.2 item 7).
        let mut locals = Locals::new();
        let mut tokens = super::scope::Tokens::default();
        tokens.parent_modes = true;
        let mut scope = Scope { cx, g, site, event: None, tokens };
        return evaluate::value(&line.value, &mut locals, &mut scope);
    }
    let value = eval_at(cx, g, site, &line.value)?;
    let ty = schema::entry(&line.key)
        .and_then(|entry| entry.ty)
        .and_then(|ty| lower_text(ty, NameContext::Schema).ok());
    match ty.filter(|ty| asset_type(ty, &program.types, 0)) {
        Some(ty) => convert_at(cx, site, value, &ty),
        None => Ok(value),
    }
}

fn asset_type(ty: &Type, types: &dyn crate::types::TypeEnv, depth: usize) -> bool {
    if depth >= 64 {
        return false;
    }
    match ty {
        Type::Image | Type::Vector | Type::Font => true,
        Type::Optional(inner) | Type::List(inner) | Type::Map(inner) => asset_type(inner, types, depth + 1),
        Type::Record(fields) => fields.iter().any(|field| asset_type(&field.ty, types, depth + 1)),
        Type::Union(members) => members.iter().any(|ty| asset_type(ty, types, depth + 1)),
        Type::Named(name) => {
            types.named(name).is_some_and(|named| asset_type(&named.definition, types, depth + 1))
        }
        _ => false,
    }
}

thread_local! {
    static LEAF_INFO: RefCell<Vec<Option<Rc<LeafInfo>>>> =
        RefCell::new(vec![None; schema::entries().len()]);
}

/// Fixed schema metadata, parsed once per thread and shared by runtimes.
pub(crate) fn leaf_info(cx: &mut Cx<'_>, leaf: Leaf) -> Rc<LeafInfo> {
    if let Some(Some(info)) = cx.w.leaf_info.get(leaf.index()) {
        return info.clone();
    }
    let info = LEAF_INFO.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache[leaf.index()]
            .get_or_insert_with(|| {
                let entry = leaf.entry();
                Rc::new(LeafInfo {
                    default: entry
                        .map_or(Value::None, |e| crate::syntax::parse_expr(e.default).unwrap_or(Value::None)),
                    ty: entry.and_then(|e| e.ty).and_then(|t| lower_text(t, NameContext::Schema).ok()),
                    range: entry.and_then(|e| e.range).and_then(Range::parse),
                })
            })
            .clone()
    });
    if let Some(slot) = cx.w.leaf_info.get_mut(leaf.index()) {
        *slot = Some(info.clone());
    }
    info
}

fn screen_leaf_type(cx: &Cx<'_>, thing: ThingRef, leaf: Leaf) -> Option<Type> {
    let def = cx.w.program.def(cx.w.thing(thing)?.def)?;
    let file = cx.w.program.files.get(def.file.0 as usize)?;
    if file.kind == FileKind::Screen && file.root == def.id {
        crate::check::screen_size_type(leaf.path())
    } else {
        None
    }
}

/// A spread map normalized to one value per leaf (03 §9): group and alias
/// keys expand to their leaves, a smaller coverage wins, equal coverages go
/// to the later key (R7016), and entries that do not apply are skipped
/// (R7015).
fn spread(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, layer: LayerKind) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    let site = Site::Thing(thing, layer);
    let source = layer_def(&program, cx, site).and_then(|l| l.spread.clone()).ok_or_else(missing)?;
    let map = match eval_at(cx, g, site, &source)? {
        Value::Record(map) => map,
        Value::None => return Ok(Value::record(Record::new())),
        other => {
            let value =
                evaluate::convert(other, &crate::types::Type::map(crate::types::Type::Any), &program.types)?;
            match value {
                Value::Record(map) => map,
                _ => return Ok(Value::record(Record::new())),
            }
        }
    };
    let identity = cx.w.site_origin(site);
    let mut out: Vec<(Leaf, u32, Value)> = Vec::new();
    for (key, value) in map.iter() {
        let Some(targets) = spread_targets(key) else {
            cx.w.report(
                "R7015",
                format!("The spread key `{key}` does not apply to a leaf."),
                Some(identity.clone()),
            );
            continue;
        };
        if matches!(value, Value::Expr(_)) {
            cx.w.report(
                "R7015",
                format!("The spread value of `{key}` is an expression."),
                Some(identity.clone()),
            );
            continue;
        }
        if value.is_none() {
            continue;
        }
        let coverage = targets.len() as u32;
        for leaf in targets {
            let info = leaf_info(cx, leaf);
            let screen_type = screen_leaf_type(cx, thing, leaf);
            let converted = match screen_type.as_ref().or(info.ty.as_ref()) {
                Some(ty) => convert_at(cx, site, value.clone(), ty),
                None => Ok(value.clone()),
            };
            let Ok(converted) = converted else {
                cx.w.report(
                    "R7015",
                    format!("The spread value of `{key}` does not fit `{}`.", leaf.path()),
                    Some(identity.clone()),
                );
                continue;
            };
            match out.iter_mut().find(|(l, _, _)| *l == leaf) {
                Some(slot) if slot.1 < coverage => {}
                Some(slot) => {
                    if slot.1 == coverage {
                        cx.w.report(
                            "R7016",
                            format!("Two spread keys set `{}`; `{key}` came later and won.", leaf.path()),
                            Some(identity.clone()),
                        );
                    }
                    *slot = (leaf, coverage, converted);
                }
                None => out.push((leaf, coverage, converted)),
            }
        }
    }
    Ok(Value::record(out.into_iter().map(|(leaf, _, value)| (Rc::from(leaf.path()), value)).collect()))
}

/// The leaves a spread key assigns, or `None` for a key spread never takes
/// (03 §9 items 2–3, schema/00 §3.1).
fn spread_targets(key: &str) -> Option<Vec<Leaf>> {
    let leaves = schema::covered_leaves(key)?;
    let allowed = |leaf: &Leaf| spread_reaches(*leaf) && leaf.entry().is_some_and(|e| !e.is_static);
    (!leaves.is_empty() && leaves.iter().all(allowed)).then_some(leaves)
}

/// A property line's value for one of its leaves.
fn extract(line: &PropLine, value: &Value, leaf: Leaf) -> Value {
    let whole = line.whole.contains(&leaf);
    let composite = line.composite.iter().find(|t| t.leaf == leaf);
    match (whole, composite, value) {
        (_, Some(target), Value::Record(record)) => {
            target.field.and_then(|f| record.get(f)).cloned().unwrap_or(Value::None)
        }
        (true, _, value) => value.clone(),
        _ => Value::None,
    }
}

/// The sources of a leaf of a thing of `def`, strongest first (03 §11.1–
/// §11.2).
fn sources(program: &crate::compile::Program, def: crate::compile::DefId, leaf: Leaf) -> &[Source] {
    program.def(def).map_or(&[], |d| d.leaves.of(leaf))
}

pub(crate) fn line_node(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    layer: LayerKind,
    index: usize,
) -> Option<NodeId> {
    if let Some(id) = cx.w.thing(thing)?.lines.get(&(layer, index)) {
        return Some(*id);
    }
    let id = cx.derived(g, NodeKind::Line { thing, layer, index });
    cx.w.thing_mut(thing)?.lines.insert((layer, index), id);
    Some(id)
}

fn spread_node(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, layer: LayerKind) -> Option<NodeId> {
    if let Some(id) = cx.w.thing(thing)?.spreads.get(&layer) {
        return Some(*id);
    }
    let id = cx.derived(g, NodeKind::Spread { thing, layer });
    cx.w.thing_mut(thing)?.spreads.insert(layer, id);
    Some(id)
}

/// The resolved value of a leaf: precedence, conversion and range.
fn resolve_leaf(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> Value {
    if let Some(value) = assigned(cx, g, thing, leaf, true) {
        if leaf.is_edge()
            && let Some(moved) = moved(cx, g, thing, leaf, &value)
        {
            return moved;
        }
        return value;
    }
    let info = leaf_info(cx, leaf);
    // An unassigned bind leaf is uncontrolled: the engine holds its value.
    if leaf.is_bind()
        && let Some(cell) = bind_cell(cx, g, thing, leaf)
    {
        return cx.read(g, cell).unwrap_or_else(|_| info.default.clone());
    }
    info.default.clone()
}

/// The value the first source that assigns a leaf gives it (03 §11), after
/// conversion and range; `None` when no source assigns it. A failing
/// source gives the schema default, reported when `report` says so.
pub(crate) fn assigned(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
    report: bool,
) -> Option<Value> {
    let program = cx.w.program.clone();
    let info = leaf_info(cx, leaf);
    let (def, template) = cx.w.thing(thing).map(|t| (t.def, t.template))?;
    for &source in sources(&program, def, leaf) {
        let layer = match source {
            Source::Line(layer, _) | Source::Spread(layer) => layer,
        };
        let mut observed = None;
        let found = match source {
            Source::Line(layer, index) => {
                let Some(line) = program
                    .def(if layer == LayerKind::Own { def } else { template.unwrap_or(def) })
                    .and_then(|d| d.layer.props.get(index))
                else {
                    continue;
                };
                let Some(node) = line_node(cx, g, thing, layer, index) else { continue };
                match line.composite.iter().find(|target| target.leaf == leaf).and_then(|t| t.field) {
                    Some(field) => {
                        g.read_deferred(node, cx).map_err(super::scope::read_error).map(|(value, ticket)| {
                            let selected = extract(line, &value, leaf);
                            observed = ticket.map(|ticket| (ticket, value, field));
                            selected
                        })
                    }
                    None => cx.read(g, node).map(|v| extract(line, &v, leaf)),
                }
            }
            Source::Spread(layer) => {
                let Some(node) = spread_node(cx, g, thing, layer) else { continue };
                g.read_deferred(node, cx).map_err(super::scope::read_error).map(|(value, ticket)| {
                    let selected = match &value {
                        Value::Record(map) => map.get(leaf.path()).cloned().unwrap_or(Value::None),
                        _ => Value::None,
                    };
                    observed = ticket.map(|ticket| (ticket, value, leaf.path()));
                    selected
                })
            }
        };
        let value = match found {
            Ok(Value::None) => {
                if let Some((ticket, value, field)) = observed {
                    g.refine(ticket, &value, Some(Rc::from(field)), cx);
                }
                continue;
            }
            Ok(value) => finish(cx, thing, layer, leaf, &info, value),
            Err(error) => Err(error),
        };
        // A conversion failure is reported even though the leaf returns its
        // default. Keep the whole read so another source change reports it again.
        if value.is_ok()
            && let Some((ticket, value, field)) = observed
        {
            g.refine(ticket, &value, Some(Rc::from(field)), cx);
        }
        return Some(value.unwrap_or_else(|error| {
            if report {
                let identity = cx.w.thing_origin(thing);
                cx.w.report(error.code, format!("`{}`: {}", leaf.path(), error.message), identity);
            }
            info.default.clone()
        }));
    }
    None
}

/// A successful immutable literal resolution needs no per-copy reactive node.
/// Dynamic precedence, binds, moved edges and failing values keep ordinary reads.
pub(crate) fn fixed_leaf(cx: &mut Cx<'_>, thing: ThingRef, leaf: Leaf) -> Option<Value> {
    if leaf.is_bind() {
        return None;
    }
    let (def, template) = cx.w.thing(thing).map(|t| (t.def, t.template))?;
    let slot = cx.w.program.def(def)?.leaves.slot(leaf);
    if let Some(Some(value)) = slot.and_then(|slot| cx.w.fixed_leaves.get(def.0 as usize)?.get(slot)) {
        return value.clone();
    }
    let program = cx.w.program.clone();
    let sources = &program.def(def)?.leaves;
    let info = leaf_info(cx, leaf);
    let resolved = (|| {
        for source in slot.map_or(&[][..], |slot| sources.sources(slot)) {
            let Source::Line(layer, index) = *source else { return None };
            let line = program
                .def(if layer == LayerKind::Own { def } else { template.unwrap_or(def) })?
                .layer
                .props
                .get(index)?;
            if !line.value.is_plain() {
                return None;
            }
            let value = extract(line, &line.value, leaf);
            if !value.is_none() {
                return finish(cx, thing, layer, leaf, &info, value).ok();
            }
        }
        Some(info.default.clone())
    })();
    if let Some(slot) = slot
        && let Some(leaves) = cx.w.fixed_leaves.get_mut(def.0 as usize)
    {
        if leaves.is_empty() {
            leaves.resize(sources.len(), None);
        }
        leaves[slot] = Some(resolved.clone());
    }
    resolved
}

/// Where a bind leaf's value comes from now (schema/00 §9.2).
pub(crate) fn source_kind(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> BindSource {
    match winning_line(cx, g, thing, leaf) {
        None => BindSource::Uncontrolled,
        Some((layer, value)) => {
            let scope = Scope {
                cx: &mut *cx,
                g: &mut *g,
                site: Site::Thing(thing, layer),
                event: None,
                tokens: Default::default(),
            };
            if super::actions::is_lvalue(&scope, &value) { BindSource::TwoWay } else { BindSource::OneWay }
        }
    }
}

/// The source that currently assigns a leaf: a property line (its layer and
/// written value) or, for a spread entry, the layer with `none`. `None`
/// when no source assigns it. A bind leaf's line whose value is an lvalue
/// is two-way whatever its value (schema/00 §9.2), so it assigns the leaf
/// even while the lvalue is `none`.
pub(crate) fn winning_line(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
) -> Option<(LayerKind, Value)> {
    let program = cx.w.program.clone();
    let (def, template) = cx.w.thing(thing).map(|t| (t.def, t.template))?;
    let bind = leaf.is_bind();
    for &source in sources(&program, def, leaf) {
        match source {
            Source::Line(layer, index) => {
                let line = program
                    .def(if layer == LayerKind::Own { def } else { template.unwrap_or(def) })
                    .and_then(|d| d.layer.props.get(index))?;
                let node = line_node(cx, g, thing, layer, index)?;
                let two_way = bind && {
                    let scope = Scope {
                        cx: &mut *cx,
                        g: &mut *g,
                        site: Site::Thing(thing, layer),
                        event: None,
                        tokens: Default::default(),
                    };
                    super::actions::is_lvalue(&scope, &line.value)
                };
                match cx.read(g, node).map(|v| extract(line, &v, leaf)) {
                    Ok(Value::None) if !two_way => continue,
                    _ => return Some((layer, line.value.clone())),
                }
            }
            Source::Spread(layer) => {
                let node = spread_node(cx, g, thing, layer)?;
                if let Ok(Value::Record(map)) = cx.read(g, node)
                    && map.get(leaf.path()).is_some_and(|v| !v.is_none())
                {
                    return Some((layer, Value::None));
                }
            }
        }
    }
    None
}

/// A source's value converted to the leaf's type and put in its range.
fn finish(
    cx: &Cx<'_>,
    thing: ThingRef,
    layer: LayerKind,
    leaf: Leaf,
    info: &LeafInfo,
    value: Value,
) -> EvalResult<Value> {
    let screen_type = screen_leaf_type(cx, thing, leaf);
    let converted = match screen_type.as_ref().or(info.ty.as_ref()) {
        // Literal fast paths keep the declaring layer's lexical asset owner
        // just as a reactive line does.
        Some(ty) => convert_at(cx, Site::Thing(thing, layer), value, ty),
        None => Ok(value),
    };
    converted.and_then(|v| match &info.range {
        Some(range) => range.apply(v, &info.default),
        None => Ok(v),
    })
}

/// The resolved value of a leaf of a mounted thing.
///
/// A leaf that no line or spread of the thing can assign and that is not a
/// bind leaf reads its schema default for as long as the thing stays
/// mounted (03 §11.2 item 4): it gets no node. Its readers depend on the
/// thing's presence cell instead, which goes when the thing's leaf nodes
/// go, so they recompute as they would through the leaf's own node. Any
/// first read makes that cell.
pub(crate) fn leaf(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    let presence = cx.w.thing(thing).ok_or_else(missing)?.leaves.presence();
    let presence = match presence {
        Some(id) => id,
        None => {
            let id = g.cell(Value::None);
            if let Some(t) = cx.w.thing_mut(thing) {
                t.leaves.set_presence(id);
            }
            id
        }
    };
    let Some(node) = leaf_node(cx, g, thing, leaf)? else {
        cx.read(g, presence)?;
        return Ok(leaf_info(cx, leaf).default.clone());
    };
    cx.read(g, node)
}

/// The native cache address, without reading its value or creating the
/// first-read presence fact. The normal resolver and test oracle share it.
pub(super) fn leaf_node(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
) -> EvalResult<Option<NodeId>> {
    let t = cx.w.thing(thing).ok_or_else(missing)?;
    let Some((slot, slots)) =
        cx.w.program.def(t.def).and_then(|d| Some((d.leaves.slot(leaf)?, d.leaves.len())))
    else {
        return Ok(None);
    };
    if let Some(node) = t.leaves.get(slot) {
        return Ok(Some(node));
    }
    let id = cx.derived(g, NodeKind::Leaf { thing, leaf });
    if let Some(t) = cx.w.thing_mut(thing) {
        t.leaves.insert(slot, slots, id);
    }
    Ok(Some(id))
}

/// Starts following, from its mount, what each bind leaf of a thing a
/// source can assign is assigned (schema/00 §9.3 item 5), so a leaf released
/// before anything read it still starts from its last value.
pub(crate) fn hold_binds(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) {
    let program = cx.w.program.clone();
    let Some(def) = cx.w.thing(thing).and_then(|t| program.def(t.def)) else { return };
    for &leaf in def.leaves.assigned_binds() {
        hold(cx, g, thing, leaf);
    }
}

/// Starts following what a bind leaf's sources assign when each of them
/// can stop assigning it: none is a two-way line, which assigns it whatever
/// its value (schema/00 §9.2). Each check point keeps the value they
/// assign, for the engine to start from when they stop (§9.3 item 5).
fn hold(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) {
    let program = cx.w.program.clone();
    let Some((def, template)) = cx.w.thing(thing).map(|t| (t.def, t.template)) else { return };
    let sources = sources(&program, def, leaf);
    let two_way = |cx: &mut Cx<'_>, g: &mut G, source: &Source| {
        let Source::Line(layer, index) = *source else { return false };
        let line_def = if layer == LayerKind::Own { def } else { template.unwrap_or(def) };
        let Some(line) = program.def(line_def).and_then(|d| d.layer.props.get(index)) else { return false };
        let scope = Scope { cx, g, site: Site::Thing(thing, layer), event: None, tokens: Default::default() };
        super::actions::is_lvalue(&scope, &line.value)
    };
    if sources.is_empty() || sources.iter().any(|source| two_way(cx, g, source)) {
        return;
    }
    // The next check point takes the first value, from what has committed
    // by then (07 §4.3).
    let id = cx.derived(g, NodeKind::Held { thing, leaf });
    g.set_eager(id, true);
    if let Some(t) = cx.w.thing_mut(thing) {
        t.holds.insert(leaf, (id, Value::None));
    }
}

/// A check point's look at a held bind leaf whose sources changed: when
/// they stopped assigning it, the value the engine holds for it starts as
/// the last one they assigned (schema/00 §9.3 item 5).
pub(crate) fn release(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) {
    let Some((id, last)) = cx.w.thing(thing).and_then(|t| t.holds.get(&leaf).cloned()) else { return };
    let now = cx.read(g, id).unwrap_or(Value::None);
    // A move made while the sources gave the last value left the leaf's
    // last effective value in the engine's cell already.
    if now.is_none()
        && !last.is_none()
        && !moved_against(cx, g, thing, leaf).same(&last)
        && let Some(cell) = bind_cell(cx, g, thing, leaf)
    {
        super::transaction::write_kept(cx.w, g, cell, last);
    }
    if let Some(held) = cx.w.thing_mut(thing).and_then(|t| t.holds.get_mut(&leaf)) {
        held.1 = now;
    }
}

/// A built-in wrote a bind leaf no source assigns, and what it wrote is
/// final (07 §4.1 item 4): when the sources stopped assigning the leaf since
/// the last check point, the next one does not start the leaf from their
/// last value over the write.
pub(crate) fn cancel_release(cx: &mut Cx<'_>, thing: ThingRef, leaf: Leaf) {
    if let Some(held) = cx.w.thing_mut(thing).and_then(|t| t.holds.get_mut(&leaf)) {
        held.1 = Value::None;
    }
}

/// A built-in's change to a one-way `edge` leaf (schema/00 §9.2 item 3):
/// the engine holds the new value until the leaf's source gives another
/// one, and writes nothing back. Returns whether a value the engine holds
/// changed.
pub(crate) fn move_edge(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf, value: Value) -> bool {
    let Some(against) = assigned(cx, g, thing, leaf, false) else { return false };
    let (Some(cell), Some(mark)) = (bind_cell(cx, g, thing, leaf), move_cell(cx, g, thing, leaf)) else {
        return false;
    };
    let moved = super::transaction::write_kept(cx.w, g, cell, value);
    let marked = super::transaction::write_kept(cx.w, g, mark, against);
    if !cx.w.moves.contains(&(thing, leaf)) {
        cx.w.moves.push((thing, leaf));
    }
    moved || marked
}

/// The value a built-in moved a one-way `edge` leaf to, while the leaf's
/// source still gives `value`, the value it gave then.
fn moved(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf, value: &Value) -> Option<Value> {
    let mark = move_cell(cx, g, thing, leaf)?;
    if cx.read(g, mark).ok().is_none_or(|current| !current.same(value))
        || source_kind(cx, g, thing, leaf) != BindSource::OneWay
    {
        return None;
    }
    let cell = bind_cell(cx, g, thing, leaf)?;
    cx.read(g, cell).ok()
}

/// The value a one-way `edge` leaf's source gave when a built-in last
/// moved the leaf, `none` while the leaf takes the source's value.
fn moved_against(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> Value {
    let mark = cx.w.thing(thing).and_then(|t| t.moved.get(&leaf).copied());
    mark.and_then(|mark| cx.read(g, mark).ok()).unwrap_or(Value::None)
}

/// A check point's look at the one-way `edge` leaves built-ins moved: a
/// move ends once the leaf's source gives another value than it gave then,
/// or no one-way source assigns the leaf (schema/00 §9.2 item 3).
pub(crate) fn end_moves(cx: &mut Cx<'_>, g: &mut G) {
    for (thing, leaf) in std::mem::take(&mut cx.w.moves) {
        let Some(mark) = cx.w.thing(thing).and_then(|t| t.moved.get(&leaf).copied()) else { continue };
        let against = cx.read(g, mark).unwrap_or(Value::None);
        let now = match source_kind(cx, g, thing, leaf) {
            BindSource::OneWay => assigned(cx, g, thing, leaf, false),
            _ => None,
        };
        if now.as_ref().is_some_and(|now| now.same(&against)) {
            cx.w.moves.push((thing, leaf));
        } else {
            super::transaction::write_kept(cx.w, g, mark, Value::None);
        }
    }
}

/// The effective value of a leaf (schema/00 §10.2).
pub(crate) fn effective(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    match effective_node(cx, g, thing, leaf)? {
        Some(node) => cx.read(g, node),
        None => self::leaf(cx, g, thing, leaf),
    }
}

/// Only leaves with native effective-value semantics own these addresses.
/// Constructing one performs neither inheritance nor a source read.
pub(super) fn effective_node(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
) -> EvalResult<Option<NodeId>> {
    if leaf.entry().map(|entry| entry.runtime) != Some(schema::Runtime::Effective) {
        return Ok(None);
    }
    if let Some(node) = cx.w.thing(thing).ok_or_else(missing)?.effective.get(&leaf) {
        return Ok(Some(*node));
    }
    let id = cx.derived(g, NodeKind::Effective { thing, leaf });
    if let Some(t) = cx.w.thing_mut(thing) {
        t.effective.insert(leaf, id);
    }
    Ok(Some(id))
}

fn truthy(value: &Value) -> bool {
    matches!(value, Value::Boolean(true))
}

fn compute_effective(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    const VISIBLE: Leaf = leaf!("existence.visible");
    const ENABLED: Leaf = leaf!("existence.enabled");
    const EDITABLE: Leaf = leaf!("manipulation.editable");
    const HIDDEN: Leaf = leaf!("accessibility.semantics.hidden");
    const DIRECTION: Leaf = leaf!("layout.direction");
    const LANGUAGE: Leaf = leaf!("accessibility.semantics.language");
    const CLIPPING: Leaf = leaf!("appearance.clipping");
    const FOCUSABLE: Leaf = leaf!("interaction.focus.focusable");
    const CURSOR: Leaf = leaf!("interaction.cursor");
    const MODE: Leaf = leaf!("state.mode");
    let own = self::leaf(cx, g, thing, leaf)?;
    let parent = cx.w.thing(thing).and_then(|t| t.parent);
    let inherited = |cx: &mut Cx<'_>, g: &mut G| -> EvalResult<Option<Value>> {
        match parent {
            Some(p) => effective(cx, g, p, leaf).map(Some),
            None => Ok(None),
        }
    };
    Ok(match leaf {
        VISIBLE => {
            // An assigned visibility override replaces the effective value
            // (06 §2.5, `show` and `hide`).
            let cell = visibility_cell(cx, g, thing).ok_or_else(missing)?;
            match cx.read(g, cell)? {
                Value::Boolean(b) => Value::Boolean(b),
                _ => {
                    let up = inherited(cx, g)?.is_none_or(|v| truthy(&v));
                    Value::Boolean(truthy(&own) && up)
                }
            }
        }
        ENABLED | EDITABLE => {
            let up = inherited(cx, g)?.is_none_or(|v| truthy(&v));
            Value::Boolean(truthy(&own) && up)
        }
        HIDDEN => {
            let up = inherited(cx, g)?.is_some_and(|v| truthy(&v));
            Value::Boolean(truthy(&own) || up)
        }
        DIRECTION | LANGUAGE => {
            if !own.is_none() {
                own
            } else {
                match inherited(cx, g)? {
                    Some(v) => v,
                    None => {
                        let path = if leaf == DIRECTION {
                            "responsive.preference.direction"
                        } else {
                            "responsive.preference.locale"
                        };
                        Scope {
                            cx,
                            g,
                            site: Site::Thing(thing, LayerKind::Own),
                            event: None,
                            tokens: Default::default(),
                        }
                        .global_readout(path, Some(thing))?
                    }
                }
            }
        }
        CLIPPING => {
            let scroller = truthy(&self::leaf(cx, g, thing, leaf!("scroll.scrollable"))?);
            Value::Boolean(truthy(&own) || scroller)
        }
        FOCUSABLE => {
            let enabled = truthy(&effective(cx, g, thing, ENABLED)?);
            let visible = truthy(&effective(cx, g, thing, VISIBLE)?);
            Value::Boolean(
                enabled
                    && visible
                    && match own {
                        Value::Boolean(b) => b,
                        _ => text_input(cx, g, thing)?,
                    },
            )
        }
        CURSOR => {
            if !matches!(&own, Value::Symbol(s) if &**s == "auto") {
                own
            } else if text_input(cx, g, thing)? || selectable_text(cx, g, thing)? {
                Value::symbol("i-beam")
            } else {
                inherited(cx, g)?.unwrap_or_else(|| Value::symbol("default"))
            }
        }
        MODE => {
            let axes = cx.w.program.axes();
            // A canvas root inherits `scope.modes` (08 §9.1 item 3, 04 §7.3
            // item 4).
            let mut merged = match inherited(cx, g)? {
                Some(Value::Record(r)) => (*r).clone(),
                Some(_) => Record::new(),
                None => root_modes(cx, g)?,
            };
            if let Value::Record(own) = &own {
                for (axis, mode) in own.iter() {
                    if axes.contains(axis) && !mode.is_none() {
                        merged.insert(axis.clone(), mode.clone());
                    }
                }
            }
            Value::record(merged)
        }
        _ => own,
    })
}

/// A text input with editing on (schema/03 C17, `focusable: auto`).
fn text_input(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> EvalResult<bool> {
    let kind = self::leaf(cx, g, thing, leaf!("input.type"))?;
    Ok(!kind.is_none() && truthy(&self::leaf(cx, g, thing, leaf!("input.editable"))?))
}

/// Non-empty selectable text (schema/03 P4).
fn selectable_text(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> EvalResult<bool> {
    let text = self::leaf(cx, g, thing, leaf!("content.text.value"))?;
    let non_empty = matches!(&text, Value::Text(t) if !t.is_empty());
    Ok(non_empty && truthy(&self::leaf(cx, g, thing, leaf!("content.text.selection.enabled"))?))
}

/// `existence.mounted` of a copy, before its thing exists (07 §8.2 item 3).
fn mounted(cx: &mut Cx<'_>, g: &mut G, copy: CopyId) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    let slot = cx.w.copy(copy).map(|c| c.slot).ok_or_else(missing)?;
    let def = program.def(cx.w.slot(slot).ok_or_else(missing)?.def).ok_or_else(missing)?;
    let template = def.instance_of.and_then(|t| program.def(t));
    let lines = [
        (LayerKind::Own, def.layer.mounted.as_ref()),
        (LayerKind::Template, template.and_then(|t| t.layer.mounted.as_ref())),
    ];
    for (layer, line) in lines {
        let Some(line) = line else { continue };
        match eval_at(cx, g, Site::Copy(copy, layer), line)? {
            Value::None => continue,
            Value::Boolean(b) => return Ok(Value::Boolean(b)),
            other => {
                return Err(EvalError::new(
                    "R7006",
                    format!("`existence.mounted` is not a boolean: {other:?}."),
                ));
            }
        }
    }
    Ok(Value::Boolean(true))
}

/// The default key of an item whose element type the checker could not
/// give (03 §8.3 item 1): a scalar or a symbol keys itself; a record is
/// keyed by the `key` field of the package's keyed named types it is a
/// value of, with no fields beyond theirs (a runtime value has its type's
/// exact shape, 05 §3.8 item 4). `None` when no keyed type fits, or two
/// fitting types have different key fields.
fn dynamic_key(program: &crate::compile::Program, item: &Value) -> Option<Value> {
    match item {
        Value::Text(_) | Value::Number(_) | Value::Boolean(_) | Value::Color(_) | Value::Symbol(_) => {
            Some(item.clone())
        }
        Value::Record(record) => {
            let mut found: Option<&Rc<str>> = None;
            for named in program.types.keyed() {
                let crate::types::Type::Record(fields) = program.types.unfold(&named.definition) else {
                    continue;
                };
                let own_fields = record.iter().all(|(k, _)| fields.iter().any(|f| f.name == *k));
                let ty = crate::types::Type::Named(named.name.clone());
                if !own_fields || !evaluate::fits(item, &ty, &program.types) {
                    continue;
                }
                match (found, &named.key) {
                    (Some(field), Some(key)) if field != key => return None,
                    (_, Some(key)) => found = Some(key),
                    (_, None) => {}
                }
            }
            found.and_then(|field| record.get(field).cloned())
        }
        _ => None,
    }
}

/// A `structure.each` source as `[key, item, index]` triples (03 §8,
/// 07 §9): evaluated in the scope of the thing's lexical parent, keys with
/// the item aliases bound.
fn source(cx: &mut Cx<'_>, g: &mut G, slot: SlotId) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    let s = cx.w.slot(slot).ok_or_else(missing)?;
    let def = program.def(s.def).ok_or_else(missing)?;
    let repeat = def.repeat.as_ref().ok_or_else(missing)?;
    let site = match s.lexical {
        Some((parent, layer)) => Site::Thing(parent, layer),
        None => Site::Definition(s.def),
    };
    let items: Vec<(Value, Value)> = match eval_at(cx, g, site, &repeat.source)? {
        Value::None => Vec::new(),
        Value::List(items) => {
            items.iter().enumerate().map(|(i, item)| (item.clone(), Value::Number(i as f64))).collect()
        }
        Value::Record(map) => map.iter().map(|(k, v)| (v.clone(), Value::Text(k.clone()))).collect(),
        other => {
            return Err(EvalError::new(
                "R7006",
                format!("A `structure.each` source is not a list or map: {other:?}."),
            ));
        }
    };
    let is_map = items.first().is_some_and(|(_, index)| matches!(index, Value::Text(_)));
    let mut out = Vec::with_capacity(items.len());
    for (item, index) in items {
        let key = match &repeat.key {
            Some(expression) => {
                let mut locals = Locals::new();
                locals.push_frame();
                locals.bind(repeat.item.clone(), item.clone());
                if let Some(name) = &repeat.index {
                    locals.bind(name.clone(), index.clone());
                }
                let mut scope = Scope { cx, g, site, event: None, tokens: Default::default() };
                evaluate::value(expression, &mut locals, &mut scope)?
            }
            None if is_map => index.clone(),
            None => match (&repeat.default_key, &item) {
                (DefaultKey::Field(field), Value::Record(record)) => {
                    record.get(field).cloned().unwrap_or(Value::None)
                }
                (DefaultKey::Dynamic, _) => match dynamic_key(&program, &item) {
                    Some(key) => key,
                    None => {
                        // D3302's case reached at runtime: the copy is still
                        // keyed, by its whole item, but not silently.
                        let origin = super::mount::slot_origin(cx, slot);
                        cx.w.report(
                            "D3302",
                            format!(
                                "A `structure.each` item {} has no default key; add `key` with a text, \
                                 number or symbol.",
                                crate::eval::ops::kind_name(&item)
                            ),
                            Some(origin),
                        );
                        item.clone()
                    }
                },
                _ => item.clone(),
            },
        };
        out.push(Value::list(vec![key, item, index]));
    }
    Ok(Value::list(out))
}

/// A watcher's value: for `logic.when(e, changes)` the value of `e`; for
/// `logic.when(c)` whether `c` holds, as the test position it is (05 §8.4).
fn test(cx: &mut Cx<'_>, g: &mut G, watcher: WatcherId) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    let w = cx.w.watcher(watcher).ok_or_else(missing)?;
    let site = Site::Thing(w.thing, w.layer);
    let line = w.line;
    let (value, changes) = layer_def(&program, cx, site)
        .and_then(|l| l.handlers.get(line))
        .and_then(|h| match &h.kind {
            crate::compile::HandlerKind::When { test, changes } => Some((test.clone(), *changes)),
            _ => None,
        })
        .ok_or_else(missing)?;
    if changes {
        return eval_at(cx, g, site, &value);
    }
    let mut locals = Locals::new();
    let mut scope = Scope { cx, g, site, event: None, tokens: Default::default() };
    evaluate::test(&value, &mut locals, &mut scope).map(Value::Boolean)
}

/// Whether a thing may carry an `identity.id`: a line covers it or a
/// spread may set it.
pub(crate) fn may_have_id(program: &crate::compile::Program, def: crate::compile::DefId) -> bool {
    !sources(program, def, leaf!("identity.id")).is_empty()
}

/// The id index (05 §6.5): id text → the mounted things carrying it, in
/// tree pre-order.
fn id_index(cx: &mut Cx<'_>, g: &mut G) -> EvalResult<Value> {
    // Only things that may carry an id change it (`World::id_structure`).
    let structure = cx.w.id_structure;
    cx.read(g, structure)?;
    let program = cx.w.program.clone();
    let mut index = Record::new();
    for r in cx.w.pre_order() {
        let Some(def) = cx.w.thing(r).map(|t| t.def) else { continue };
        if !may_have_id(&program, def) {
            continue;
        }
        if let Ok(Value::Text(id)) = self::leaf(cx, g, r, leaf!("identity.id")) {
            let mut things = match index.get(&id) {
                Some(Value::List(items)) => items.to_vec(),
                _ => Vec::new(),
            };
            things.push(Value::Thing(r));
            index.insert(id, Value::list(things));
        }
    }
    Ok(Value::record(index))
}

/// A global readout (schema/00 §10.9).
pub(crate) fn global(cx: &mut Cx<'_>, g: &mut G, path: &'static str) -> EvalResult<Value> {
    match path {
        "data.schema.entries" => Ok(super::globals::schema_entries()),
        "data.schema.diagnostics" => Ok(super::globals::schema_diagnostics()),
        "data.package.files" => Ok(super::globals::package_files(&mut cx.w.package_files)),
        _ => match cx.w.globals.get(path).copied() {
            Some(cell) => {
                if let Some(canvas) = cx.w.canvas.as_mut()
                    && canvas.mounting > 0
                {
                    canvas.mount_reads.insert(path);
                }
                cx.read(g, cell)
            }
            None => Ok(super::globals::readout_default(path)),
        },
    }
}

/// Native validation is reactive even while the input has never had focus.
/// Reading the effective leaves records the actual value/error/rule dependencies.
fn input_validation(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> EvalResult<Value> {
    let kind = effective(cx, g, thing, leaf!("input.type"))?;
    let line = matches!(&kind,Value::Symbol(kind) if &**kind == "line");
    if !line && !matches!(&kind,Value::Symbol(kind) if &**kind == "multiline") {
        return Ok(Value::Boolean(true));
    }
    let value = effective(cx, g, thing, leaf!("input.value"))?;
    let Value::Text(value) = value else { return Ok(Value::Boolean(false)) };
    let required = effective(cx, g, thing, leaf!("input.required"))? == Value::Boolean(true);
    let no_error = effective(cx, g, thing, leaf!("input.validation.error"))? == Value::None;
    let mask = if line { effective(cx, g, thing, leaf!("input.formatting.mask"))? } else { Value::None };
    let complete = match mask {
        Value::None => true,
        Value::Text(mask) => crate::interaction::text_mask::Mask::parse(&mask)
            .is_some_and(|mask| mask.complete(&value, &crate::text::EngineUnicode)),
        _ => false,
    };
    Ok(Value::Boolean(!(required && value.trim().is_empty()) && no_error && complete))
}

/// A per-thing readout the engine stage maintains; unset readouts read
/// their schema default (schema/00 §10.5).
pub(crate) fn readout(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, path: &'static str) -> EvalResult<Value> {
    if path == "navigation.current" && cx.w.canvas.is_none() {
        return super::navigation::current(cx, g, thing);
    }
    let cell = readout_cell(cx, g, thing, path).ok_or_else(missing)?;
    cx.read(g, cell)
}

pub(crate) fn readout_cell(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    path: &'static str,
) -> Option<NodeId> {
    let t = cx.w.thing(thing)?;
    if let Some(id) = t.readouts.get(path) {
        return Some(*id);
    }
    if path == super::window_range::PATH && cx.w.canvas.is_none() {
        return super::window_range::cells(cx, g, thing).map(|(_, output)| output);
    }
    if path == "manipulation.selected" && cx.w.canvas.is_none() {
        let id = cx.derived(g, NodeKind::Selection { thing });
        cx.w.thing_mut(thing)?.readouts.insert(path, id);
        return Some(id);
    }
    if path == "input.validation.valid" && cx.w.canvas.is_none() {
        let id = cx.derived(g, NodeKind::InputValidation { thing });
        cx.w.thing_mut(thing)?.readouts.insert(path, id);
        return Some(id);
    }
    // On the canvas a readout is forced or its schema default (08 §9.1
    // item 3): the canvas has no engine to maintain it.
    let forced = cx.w.canvas.as_ref().and_then(|c| c.forced(&t.identity, path));
    let default = forced.unwrap_or_else(|| super::globals::readout_default(path));
    let id = g.cell(default);
    cx.w.thing_mut(thing)?.readouts.insert(path, id);
    Some(id)
}

/// A thing's visibility override cell (06 §2.5): `none` until `show` or
/// `hide` assigns it; every mount starts unassigned.
pub(crate) fn visibility_cell(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> Option<NodeId> {
    if let Some(id) = cx.w.thing(thing)?.visibility {
        return Some(id);
    }
    let id = g.cell(Value::None);
    cx.w.thing_mut(thing)?.visibility = Some(id);
    Some(id)
}

/// The cell holding an uncontrolled bind leaf's engine value.
pub(crate) fn bind_cell(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> Option<NodeId> {
    if let Some(id) = cx.w.thing(thing)?.binds.get(&leaf) {
        return Some(*id);
    }
    let info = leaf_info(cx, leaf);
    let id = g.cell(info.default.clone());
    cx.w.thing_mut(thing)?.binds.insert(leaf, id);
    Some(id)
}

/// The cell of a one-way `edge` leaf's move (`ThingRec::moved`).
fn move_cell(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> Option<NodeId> {
    if let Some(id) = cx.w.thing(thing)?.moved.get(&leaf) {
        return Some(*id);
    }
    let id = g.cell(Value::None);
    cx.w.thing_mut(thing)?.moved.insert(leaf, id);
    Some(id)
}

/// `var(c.e)` (04 §7.2): the entry's value in the effective mode of the
/// site's thing for the collection's axis; with `parent_modes`, of its
/// parent's (item 7), a root's being the canvas scope's.
pub(super) fn variable_type(cx: &Cx<'_>, site: Site, collection: &str) -> Option<Type> {
    let program = &cx.w.program;
    let collections = cx.w.site_def(site).map_or(&program.variables, |def| program.variables_of(def));
    collections.get(collection).map(|collection| collection.ty.clone())
}

pub(crate) fn variable_value(
    cx: &mut Cx<'_>,
    g: &mut G,
    site: Site,
    collection: &str,
    entry: &str,
    parent_modes: bool,
) -> EvalResult<Value> {
    let program = cx.w.program.clone();
    // A dependency's template reads its own collections (04 §7.1 item 2).
    let collections = match cx.w.site_def(site) {
        Some(def) => program.variables_of(def),
        None => &program.variables,
    };
    let c = collections
        .get(collection)
        .ok_or_else(|| EvalError::new("D1104", format!("There is no variable collection `{collection}`.")))?;
    let value = c
        .entries
        .get(entry)
        .ok_or_else(|| EvalError::new("D1104", format!("`{collection}` has no entry `{entry}`.")))?;
    match value {
        VariableValue::Single(v) => Ok(v.clone()),
        VariableValue::Modes(modes) => {
            let owner = if parent_modes {
                cx.w.site_parent(site)
            } else {
                cx.w.site_thing(site).or_else(|| cx.w.site_parent(site))
            };
            let mode = match (owner, &c.axis) {
                (Some(owner), Some((axis, _))) => match effective(cx, g, owner, leaf!("state.mode"))? {
                    Value::Record(map) => map.get(axis).cloned(),
                    _ => None,
                },
                (None, Some((axis, _))) if parent_modes => root_modes(cx, g)?.get(axis).cloned(),
                _ => None,
            };
            let chosen = mode
                .and_then(|m| match m {
                    Value::Symbol(m) => modes.iter().find(|(name, _)| *name == m).map(|(_, v)| v.clone()),
                    _ => None,
                })
                .or_else(|| {
                    let first = c.axis.as_ref().and_then(|(_, list)| list.first().cloned());
                    first.and_then(|f| modes.iter().find(|(name, _)| *name == f).map(|(_, v)| v.clone()))
                })
                .or_else(|| modes.first().map(|(_, v)| v.clone()));
            chosen.ok_or_else(|| EvalError::new("D1104", format!("`{collection}.{entry}` has no value.")))
        }
    }
}

/// The zero value of a type, if it has one.
pub(crate) fn zero_of(cx: &Cx<'_>, ty: &crate::types::Type) -> Option<Value> {
    zero_value(ty, &cx.w.program.types).map(|z| evaluate::zero(&z))
}

/// A value range (schema/00 §13.1).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Range {
    pub min: Option<Bound>,
    pub max: Option<Bound>,
    /// `> a`: out-of-range values take the default.
    pub above: Option<Bound>,
    pub integer: bool,
    pub px_only: bool,
    /// `every item …` and `every field …`: the bounds hold for each item
    /// of a list or each field of a record.
    pub every: bool,
}

/// A range bound with the kind of value it bounds: `0`, `0ms`, `0deg`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bound {
    pub amount: f64,
    pub unit: Unit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    Number,
    /// Milliseconds.
    Duration,
    /// Degrees.
    Angle,
}

impl Bound {
    /// A bound literal: a number, duration or angle, `-` or `−` signed.
    fn parse(text: &str) -> Option<Bound> {
        let text = text.trim();
        let (sign, text) = match text.strip_prefix('-').or_else(|| text.strip_prefix('−')) {
            Some(rest) => (-1.0, rest.trim_start()),
            None => (1.0, text),
        };
        let (amount, unit) = match crate::syntax::parse_expr(text).ok()? {
            Value::Number(x) => (x, Unit::Number),
            Value::Duration(ms) => (ms, Unit::Duration),
            Value::Angle(deg) => (deg, Unit::Angle),
            _ => return None,
        };
        Some(Bound { amount: sign * amount, unit })
    }
}

impl Range {
    /// Parses a `range` column; `None` for a form it does not know.
    pub fn parse(text: &str) -> Option<Range> {
        let mut range =
            Range { min: None, max: None, above: None, integer: false, px_only: false, every: false };
        for part in text.split(',').map(str::trim) {
            let mut part = part;
            if part == "px" || part == "px only" {
                range.px_only = true;
                continue;
            }
            if let Some(rest) = part.strip_prefix("every item").or_else(|| part.strip_prefix("every field")) {
                range.every = true;
                part = rest.trim();
            }
            if let Some(rest) = part.strip_prefix("integer") {
                range.integer = true;
                part = rest.trim();
            }
            if let Some(rest) = part.strip_prefix('≥') {
                range.min = Some(Bound::parse(rest)?);
            } else if let Some(rest) = part.strip_prefix('≤') {
                range.max = Some(Bound::parse(rest)?);
            } else if let Some(rest) = part.strip_prefix('>') {
                range.above = Some(Bound::parse(rest)?);
            } else if let Some((a, b)) = part.split_once("..") {
                range.min = Some(Bound::parse(a)?);
                range.max = Some(Bound::parse(b)?);
            } else {
                return None;
            }
        }
        Some(range)
    }

    /// Applies the range to a resolved value (schema/00 §13.2): to each
    /// item or field for an `every` range. A value out of a `> a` range
    /// gives the leaf its default.
    pub fn apply(&self, value: Value, default: &Value) -> EvalResult<Value> {
        let out = match value {
            Value::List(items) if self.every => {
                let mut out = Vec::with_capacity(items.len());
                for item in items.iter() {
                    match self.one(item.clone())? {
                        Some(item) => out.push(item),
                        None => return Ok(default.clone()),
                    }
                }
                Some(Value::list(out))
            }
            Value::Record(fields) if self.every => {
                let mut out = Record::new();
                for (name, field) in fields.iter() {
                    match self.one(field.clone())? {
                        Some(field) => {
                            out.insert(name.clone(), field);
                        }
                        None => return Ok(default.clone()),
                    }
                }
                Some(Value::record(out))
            }
            value => self.one(value)?,
        };
        Ok(out.unwrap_or_else(|| default.clone()))
    }

    /// Applies the bounds to one number, duration or angle; a bound of
    /// another kind does not apply. `None` when the value is out of a
    /// `> a` range.
    fn one(&self, value: Value) -> EvalResult<Option<Value>> {
        let (mut x, unit) = match value {
            Value::Length { .. } if self.px_only => {
                return Err(EvalError::new("R7004", "Only a px length is allowed here, not a `%` part."));
            }
            Value::Number(x) => (x, Unit::Number),
            Value::Duration(ms) => (ms, Unit::Duration),
            Value::Angle(deg) => (deg, Unit::Angle),
            other => return Ok(Some(other)),
        };
        let bound = |b: Option<Bound>| b.filter(|b| b.unit == unit).map(|b| b.amount);
        if let Some(above) = bound(self.above)
            && x <= above
        {
            return Ok(None);
        }
        if self.integer {
            x = x.floor();
        }
        if let Some(min) = bound(self.min) {
            x = x.max(min);
        }
        if let Some(max) = bound(self.max) {
            x = x.min(max);
        }
        let x = if x == 0.0 { 0.0 } else { x };
        Ok(Some(match unit {
            Unit::Number => Value::Number(x),
            Unit::Duration => Value::Duration(x),
            Unit::Angle => Value::Angle(x),
        }))
    }
}

/// Path-map values use the exact leaf conversion and range rules, while
/// explicit none remains a motion endpoint (M8).
pub(super) fn motion_value(cx: &mut Cx<'_>, thing: ThingRef, leaf: Leaf, value: Value) -> EvalResult<Value> {
    let info = leaf_info(cx, leaf);
    finish(cx, thing, LayerKind::Own, leaf, &info, value)
}

/// The common engine-side bind write.
pub(crate) fn builtin_write(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
    value: Value,
) -> EvalResult<bool> {
    write_bound(cx, g, thing, leaf, value, false)
}

/// Recorded physical facts share ordinary binding semantics, without being
/// treated as fresh authored writes by their own media owner.
pub(crate) fn synchronize_write(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
    value: Value,
) -> EvalResult<bool> {
    write_bound(cx, g, thing, leaf, value, true)
}

fn write_bound(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
    value: Value,
    synchronize: bool,
) -> EvalResult<bool> {
    match super::props::winning_line(cx, g, thing, leaf) {
        None => {
            super::props::cancel_release(cx, thing, leaf);
            match super::props::bind_cell(cx, g, thing, leaf) {
                Some(cell) => Ok(super::transaction::write_kept(cx.w, g, cell, value)),
                None => Ok(false),
            }
        }
        Some((layer, line)) => {
            let site = super::world::Site::Thing(thing, layer);
            let two_way = super::actions::is_lvalue(
                &super::scope::Scope { cx, g, site, event: None, tokens: Default::default() },
                &line,
            );
            if two_way {
                let prior = cx.w.history.via_input;
                cx.w.history.via_input = leaf == crate::leaf!("input.value");
                let result = if synchronize {
                    super::actions::synchronize_lvalue(cx, g, site, &line, value)
                } else {
                    super::actions::write_lvalue(cx, g, site, &line, value)
                };
                cx.w.history.via_input = prior;
                result
            } else if leaf.is_edge() {
                Ok(super::props::move_edge(cx, g, thing, leaf, value))
            } else {
                Ok(false)
            }
        }
    }
}
