//! Evaluation sites and their scopes (spec 05 §6, 03 §1.4).
//!
//! `Cx` is everything a computation needs besides the reactive graph: the
//! world and the engine stage's `Host`. `Scope` is the `eval::Env` of one
//! site. Names resolve along the site's lexical chain: first the
//! `structure.each` aliases of the site's thing and its lexical ancestors,
//! then their declarations (05 §6.1). An instance root's template layer
//! sees the instance's parameters and the template root's declarations and
//! nothing above them (the file boundary).

use std::rc::Rc;

use super::Host;
use super::world::{
    Budget, CanvasEnvironment, CopyId, G, LayerKind, NodeKind, Payload, PayloadCall, Site, World,
};
use crate::compile::{Declared, DefId, Layer};
use crate::eval::{Env, EvalError, EvalResult, NodeStatics, VarRead};
use crate::reactive::{NodeId, ReadError};
use crate::schema::{self, Class, Leaf, Runtime as Facet};
use crate::syntax::node::Node;
use crate::types::TypeEnv;
use crate::value::{Record, ThingRef, Value};

/// TASK_STEPS and EVALUATION_STEPS (07 §16).
pub(crate) const TASK_STEPS: u64 = 10_000_000;
pub(crate) const EVALUATION_STEPS: u64 = 10_000_000;

pub(crate) struct Cx<'a> {
    pub w: &'a mut World,
    pub host: &'a mut dyn Host,
}

/// A graph read failure as an evaluation failure (07 §5.8, §8.5).
pub(crate) fn read_error(error: ReadError<EvalError>) -> EvalError {
    match error {
        ReadError::Failed(error) => error,
        ReadError::Cycle => EvalError::new("R7010", "The value depends on itself."),
        ReadError::Removed => {
            EvalError::new("R7011", "The value belongs to a thing that is no longer mounted.")
        }
    }
}

pub(crate) fn detached() -> EvalError {
    EvalError::new("R7011", "The thing is not mounted.")
}

impl Cx<'_> {
    pub fn read(&mut self, g: &mut G, id: NodeId) -> EvalResult<Value> {
        g.read(id, self).map_err(read_error)
    }

    /// Registers a derived node.
    pub fn derived(&mut self, g: &mut G, kind: NodeKind) -> NodeId {
        let id = g.derived();
        self.w.nodes.insert(id, kind);
        id
    }

    /// First real read of a fixed lexical declaration. Constructing its cache
    /// does not evaluate a value or alter mount/task/request/UID identities.
    pub fn derived_declaration(
        &mut self,
        g: &mut G,
        thing: ThingRef,
        layer: LayerKind,
        index: usize,
    ) -> Option<NodeId> {
        let (definition, cached) = {
            let record = self.w.thing(thing)?;
            match layer {
                LayerKind::Own => (record.def, record.own.derived.get(&index).copied()),
                LayerKind::Template => (record.template?, record.template_decls.derived.get(&index).copied()),
            }
        };
        self.w.program.def(definition)?.layer.derived.get(index)?;
        if let Some(node) = cached {
            if g.contains(node) {
                return Some(node);
            }
            self.w.nodes.remove(&node);
        }
        let node = self.derived(g, NodeKind::Derived { thing, layer, index });
        let record = self.w.thing_mut(thing)?;
        let nodes = match layer {
            LayerKind::Own => &mut record.own,
            LayerKind::Template => &mut record.template_decls,
        };
        nodes.derived.insert(index, node);
        Some(node)
    }

    /// A parameter's cache address is separate from its lexical declaration.
    /// Its default/argument is evaluated only by the existing Param computation.
    pub fn parameter_node(&mut self, g: &mut G, copy: CopyId, index: usize) -> Option<NodeId> {
        let instance = self.w.copy(copy)?;
        if let Some(&node) = instance.params.get(&index) {
            return Some(node);
        }
        let slot = self.w.slot(instance.slot)?;
        let definition = super::mount::params_def(&self.w.program, slot.def, slot.parent.is_none())?;
        self.w.program.def(definition)?.layer.params.get(index)?;
        let thing = instance.thing;
        let node = self.derived(g, NodeKind::Param { copy, index });
        self.w.copy_mut(copy)?.params.insert(index, node);
        if let Some(record) = thing.and_then(|thing| self.w.thing_mut(thing)) {
            let declarations =
                if record.template.is_some() { &mut record.template_decls } else { &mut record.own };
            declarations.params.insert(index, node);
        }
        Some(node)
    }

    /// First actual read of an each item. The copy already owns the exact
    /// current source value; readonly declaration lookup does not allocate.
    pub fn item_node(&mut self, g: &mut G, copy: CopyId) -> Option<NodeId> {
        let instance = self.w.copy(copy)?;
        if let Some(node) = instance.item.filter(|node| g.contains(*node)) {
            return Some(node);
        }
        let value = instance.item_source.as_ref()?.clone();
        let node = g.cell(value);
        self.w.copy_mut(copy)?.item = Some(node);
        Some(node)
    }

    /// First actual read of an each index. Its source value is already
    /// owned by the copy; creating the reactive address evaluates nothing.
    pub fn index_node(&mut self, g: &mut G, copy: CopyId) -> Option<NodeId> {
        let instance = self.w.copy(copy)?;
        if let Some(node) = instance.index.filter(|node| g.contains(*node)) {
            return Some(node);
        }
        let value = instance.index_source.as_ref()?.clone();
        let node = g.cell(value);
        self.w.copy_mut(copy)?.index = Some(node);
        Some(node)
    }

    pub fn remove_node(&mut self, g: &mut G, id: NodeId) {
        self.w.nodes.remove(&id);
        g.remove(id);
    }
}

/// The declarations of one layer of a thing (or a copy's parameters).
struct Frame {
    copy: Option<CopyId>,
    thing: Option<ThingRef>,
    layer: LayerKind,
}

fn frame_of(w: &World, site: Site) -> Frame {
    match site {
        Site::Definition(_) => Frame { copy: None, thing: None, layer: LayerKind::Own },
        Site::Thing(r, layer) => Frame { copy: w.thing(r).map(|t| t.copy), thing: Some(r), layer },
        Site::Copy(c, layer) => Frame { copy: Some(c), thing: None, layer },
    }
}

/// The lexical parent frame of an own-layer frame.
fn lexical_parent(w: &World, frame: &Frame) -> Option<Frame> {
    let copy = w.copy(frame.copy?)?;
    let (parent, layer) = w.slot(copy.slot)?.lexical?;
    Some(Frame { copy: w.thing(parent).map(|t| t.copy), thing: Some(parent), layer })
}

#[cfg(test)]
thread_local! {
    static DECL_CLONES: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

#[cfg(test)]
pub(crate) fn take_decl_clones() -> (usize, usize) {
    DECL_CLONES.with(|count| count.replace((0, 0)))
}

fn clone_decl_type(ty: &crate::types::Type) -> crate::types::Type {
    #[cfg(test)]
    DECL_CLONES.with(|count| {
        let (types, arguments) = count.get();
        count.set((types + 1, arguments));
    });
    ty.clone()
}

fn clone_decl_argument(argument: &Value) -> Value {
    #[cfg(test)]
    DECL_CLONES.with(|count| {
        let (types, arguments) = count.get();
        count.set((types, arguments + 1));
    });
    argument.clone()
}

/// What a `$name` resolves to.
#[derive(Debug, Clone)]
pub(crate) enum VarRef<T = crate::types::Type, V = Value> {
    /// A `structure.each` item declaration, before its address is needed.
    ItemAlias {
        copy: CopyId,
    },
    IndexAlias {
        copy: CopyId,
    },
    Param {
        copy: CopyId,
        index: usize,
    },
    /// A `bind` parameter without an argument: the instance's own cell.
    BindCell {
        node: NodeId,
        ty: T,
    },
    /// A `bind` parameter: reads and writes go to the argument's lvalue.
    BindArgument {
        copy: CopyId,
        index: usize,
        argument: V,
    },
    Local {
        node: NodeId,
        ty: T,
    },
    Derived(NodeId),
    /// Read-only declaration identity, before or after its cache exists.
    DeferredDerived {
        thing: ThingRef,
        layer: LayerKind,
        index: usize,
    },
}

enum NodeAddress {
    Ready(NodeId),
    Item { copy: CopyId },
    Index { copy: CopyId },
    Parameter { copy: CopyId, index: usize },
    Derived { thing: ThingRef, layer: LayerKind, index: usize },
}

impl NodeAddress {
    fn materialize(self, cx: &mut Cx<'_>, g: &mut G) -> Option<NodeId> {
        match self {
            Self::Ready(node) => Some(node),
            Self::Item { copy } => cx.item_node(g, copy),
            Self::Index { copy } => cx.index_node(g, copy),
            Self::Parameter { copy, index } => cx.parameter_node(g, copy, index),
            Self::Derived { thing, layer, index } => cx.derived_declaration(g, thing, layer, index),
        }
    }
}

impl<T, V> VarRef<T, V> {
    fn node(self) -> NodeAddress {
        match self {
            VarRef::Derived(node) => NodeAddress::Ready(node),
            VarRef::ItemAlias { copy } => NodeAddress::Item { copy },
            VarRef::IndexAlias { copy } => NodeAddress::Index { copy },
            VarRef::BindCell { node, .. } | VarRef::Local { node, .. } => NodeAddress::Ready(node),
            VarRef::Param { copy, index } | VarRef::BindArgument { copy, index, .. } => {
                NodeAddress::Parameter { copy, index }
            }
            VarRef::DeferredDerived { thing, layer, index } => NodeAddress::Derived { thing, layer, index },
        }
    }
}

impl VarRef<&crate::types::Type, &Value> {
    fn into_owned(self) -> VarRef {
        match self {
            VarRef::ItemAlias { copy } => VarRef::ItemAlias { copy },
            VarRef::IndexAlias { copy } => VarRef::IndexAlias { copy },
            VarRef::Param { copy, index } => VarRef::Param { copy, index },
            VarRef::Derived(node) => VarRef::Derived(node),
            VarRef::DeferredDerived { thing, layer, index } => {
                VarRef::DeferredDerived { thing, layer, index }
            }
            VarRef::BindCell { node, ty } => VarRef::BindCell { node, ty: clone_decl_type(ty) },
            VarRef::BindArgument { copy, index, argument } => {
                VarRef::BindArgument { copy, index, argument: clone_decl_argument(argument) }
            }
            VarRef::Local { node, ty } => VarRef::Local { node, ty: clone_decl_type(ty) },
        }
    }
}

pub(crate) struct Scope<'s, 'a> {
    pub cx: &'s mut Cx<'a>,
    pub g: &'s mut G,
    pub site: Site,
    pub event: Option<&'s Payload>,
    pub tokens: Tokens,
}

/// How one evaluation resolves its `var()`s (04 §7.2).
#[derive(Debug, Default)]
pub(crate) struct Tokens {
    /// The entries whose values it is evaluating, innermost last: one met
    /// again is a cycle (D2201, 02 §8.5 item 5), and the read fails.
    resolving: Vec<(Rc<str>, Rc<str>)>,
    /// It evaluates a thing's own `state.mode` line, whose `var()`s
    /// resolve in the parent's modes (item 7).
    pub parent_modes: bool,
}

impl Scope<'_, '_> {
    fn read(&mut self, id: NodeId) -> EvalResult<Value> {
        self.cx.read(self.g, id)
    }

    fn layer_of(&self, def: DefId) -> Option<&Layer> {
        self.cx.w.program.def(def).map(|d| &d.layer)
    }

    /// `$name` along the lexical chain (05 §6.1 items 3–4). A source
    /// declaration reads its capability; only field access reads its data.
    pub fn lookup(&mut self, name: &str) -> EvalResult<Value> {
        match self.find_var(name) {
            Some(id) => match self.cx.w.requests.sources.reference(id) {
                Some(source) => Ok(Value::Source(source)),
                None => self.read(id),
            },
            None => Err(EvalError::new("D1006", format!("`${name}` is not declared here."))),
        }
    }

    /// The node holding `$name` as seen from the site.
    pub fn find_var(&mut self, name: &str) -> Option<NodeId> {
        let address = self.resolve(name)?.node();
        address.materialize(self.cx, self.g)
    }

    /// What `$name` names as seen from the site (05 §6.1 items 3–4).
    pub fn find_decl(&self, name: &str) -> Option<VarRef> {
        self.resolve(name).map(VarRef::into_owned)
    }

    fn resolve(&self, name: &str) -> Option<VarRef<&crate::types::Type, &Value>> {
        let w = &*self.cx.w;
        // Aliases of the site thing and its lexical ancestors.
        let mut frame = Some(frame_of(w, self.site));
        while let Some(f) = frame {
            if f.layer == LayerKind::Template {
                break;
            }
            if let Some(copy) = f.copy.and_then(|c| w.copy(c))
                && let Some(repeat) =
                    w.slot(copy.slot).and_then(|s| w.program.def(s.def)).and_then(|d| d.repeat.as_ref())
            {
                if *repeat.item == *name {
                    return copy.item_source.as_ref().and(f.copy).map(|copy| VarRef::ItemAlias { copy });
                }
                if repeat.index.as_deref() == Some(name) {
                    return copy.index_source.as_ref().and(f.copy).map(|copy| VarRef::IndexAlias { copy });
                }
            }
            frame = lexical_parent(w, &f);
        }
        // Declarations of the site thing and its lexical ancestors.
        let mut frame = Some(frame_of(w, self.site));
        while let Some(f) = frame {
            let (def, nodes, file_boundary) = match f.layer {
                LayerKind::Template => {
                    let def = match (f.thing, f.copy) {
                        (Some(r), _) => w.thing(r).and_then(|t| t.template),
                        (None, Some(c)) => w
                            .copy(c)
                            .and_then(|c| w.slot(c.slot))
                            .and_then(|s| w.program.def(s.def)?.instance_of),
                        _ => None,
                    }?;
                    (def, f.thing.and_then(|r| w.thing(r)).map(|t| &t.template_decls), true)
                }
                LayerKind::Own => match f.thing.and_then(|r| w.thing(r)) {
                    Some(t) => (t.def, Some(&t.own), false),
                    None => {
                        // A root copy before its thing exists still has its
                        // parameters (its `existence.mounted` reads them).
                        let root = f.copy.and_then(|c| w.copy(c)).and_then(|c| w.slot(c.slot));
                        match root.filter(|s| s.parent.is_none()) {
                            Some(slot) => (slot.def, None, true),
                            None => {
                                frame = lexical_parent(w, &f);
                                continue;
                            }
                        }
                    }
                },
            };
            let layer = self.layer_of(def)?;
            match (layer.declared(name), nodes) {
                // Parameters live on the copy: a template's are the
                // instance's arguments, a screen root's are its own.
                (Some(Declared::Param(i)), _) => {
                    let copy = f.copy.and_then(|c| w.copy(c))?;
                    let param = layer.params.get(i)?;
                    if !param.bind {
                        return Some(VarRef::Param { copy: f.copy?, index: i });
                    }
                    let instance = w.slot(copy.slot).and_then(|s| w.program.def(s.def));
                    let argument = instance.and_then(|d| d.arguments.iter().find(|(n, _)| *n == param.name));
                    return Some(match argument {
                        Some((_, argument)) => VarRef::BindArgument { copy: f.copy?, index: i, argument },
                        None => VarRef::BindCell { node: *copy.params.get(&i)?, ty: &param.ty },
                    });
                }
                (Some(Declared::Local(i)), Some(nodes)) => {
                    let local = layer.locals.get(i)?;
                    return nodes.locals.get(i).map(|node| VarRef::Local { node: *node, ty: &local.ty });
                }
                (Some(Declared::Derived(i)), Some(_)) => {
                    return Some(VarRef::DeferredDerived { thing: f.thing?, layer: f.layer, index: i });
                }
                (Some(Declared::Source(i)), Some(nodes)) => {
                    return nodes.sources.get(i).copied().map(VarRef::Derived);
                }
                _ => {}
            }
            if file_boundary {
                return None;
            }
            frame = lexical_parent(w, &f);
        }
        None
    }

    /// A thing a read goes through: mounted, or being unmounted (its
    /// `lifecycle.destroy` still reads it).
    fn thing_ref(&self, value: &Value) -> EvalResult<ThingRef> {
        match value {
            Value::Thing(r) if self.cx.w.thing(*r).is_some() => Ok(*r),
            Value::Thing(_) => Err(detached()),
            _ => Err(EvalError::new("R7011", "A capability read needs a thing.")),
        }
    }

    /// Resolves an independent root's context once, then shares it with
    /// each copy below it, including copies whose arguments run before mount.
    fn canvas_environment(&mut self, receiver: Option<ThingRef>) -> Option<Rc<CanvasEnvironment>> {
        if self.cx.w.canvas.as_ref()?.environments.is_empty() {
            return None;
        }
        let mut copy = match receiver {
            Some(r) => self.cx.w.thing(r)?.copy,
            None => frame_of(self.cx.w, self.site).copy?,
        };
        let mut copies = Vec::new();
        let context = loop {
            if let Some(context) = self.cx.w.canvas.as_ref()?.contexts.get(&copy) {
                break context.clone();
            }
            copies.push(copy);
            let current = self.cx.w.copy(copy)?;
            let slot = self.cx.w.slot(current.slot)?;
            if let Some(parent) = slot.parent {
                copy = self.cx.w.thing(parent)?.copy;
                continue;
            }
            let identity = super::mount::identity_of(self.cx, slot, &current.key, slot.def);
            let entry = self.cx.w.canvas.as_ref()?.environments.get(&identity).cloned();
            break Rc::new(CanvasEnvironment::of(
                identity,
                self.cx.w.environment_values.as_ref(),
                entry.as_ref(),
            ));
        };
        let canvas = self.cx.w.canvas.as_mut()?;
        for copy in copies {
            canvas.contexts.insert(copy, context.clone());
        }
        Some(context)
    }

    pub(crate) fn global_readout(
        &mut self,
        path: &'static str,
        receiver: Option<ThingRef>,
    ) -> EvalResult<Value> {
        if (path.starts_with("responsive.") || path.starts_with("system.window."))
            && let Some(context) = self.canvas_environment(receiver)
            && let Some(value) = context.readouts.get(path)
        {
            let engine = super::globals::from_engine(path, &context.update);
            if engine {
                super::props::global(self.cx, self.g, path)?;
            }
            if let Some(canvas) = self.cx.w.canvas.as_mut() {
                canvas
                    .context_reads
                    .entry((context.identity.clone(), path))
                    .or_insert_with(|| (value.clone(), engine));
            }
            return Ok(value.clone());
        }
        super::props::global(self.cx, self.g, path)
    }

    /// A forced global readout on the canvas (08 §9.1 item 3), forced only
    /// through `"*"`: a global readout has one value for the whole drawing
    /// (schema/00 §10 item 9). `None` when it is not forced: it then reads
    /// as in a running package, so `data.schema.*` is this engine's schema
    /// and `data.package.files` its default `{}`, as the canvas's runtime
    /// was loaded from no archive. `responsive.*` and `system.window.*`
    /// always come from the scope's environment, and a per-thing readout's
    /// forced value is what its cell starts with (`props::readout_cell`).
    fn canvas_readout(&self, path: &'static str) -> Option<Value> {
        let canvas = self.cx.w.canvas.as_ref()?;
        if !is_global(path) || path.starts_with("responsive.") || path.starts_with("system.window.") {
            return None;
        }
        canvas.forced_global(path)
    }

    /// The thing `self` would be for identity comparisons (05 §6.5): the
    /// site's thing, or the parent a copy would mount under.
    fn reference_thing(&self) -> Option<ThingRef> {
        self.cx.w.site_thing(self.site).or_else(|| self.cx.w.site_parent(self.site))
    }
}

fn decl_node(
    layer: &Layer,
    nodes: &super::world::DeclNodes,
    name: &str,
    params: bool,
    thing: ThingRef,
    kind: LayerKind,
    copy: CopyId,
) -> Option<NodeAddress> {
    if params && let Some(index) = layer.params.iter().position(|p| &*p.name == name) {
        return Some(NodeAddress::Parameter { copy, index });
    }
    if let Some(i) = layer.locals.iter().position(|l| &*l.name == name) {
        return nodes.locals.get(i).copied().map(NodeAddress::Ready);
    }
    if let Some(i) = layer.derived.iter().position(|d| &*d.name == name) {
        return Some(NodeAddress::Derived { thing, layer: kind, index: i });
    }
    if let Some(i) = layer.sources.iter().position(|s| &*s.name == name) {
        return nodes.sources.get(i).copied().map(NodeAddress::Ready);
    }
    None
}

/// Global readouts: one value for the whole package (schema/00 §10.9).
fn is_global(path: &str) -> bool {
    path.starts_with("data.schema.")
        || path.starts_with("data.package.")
        || path.starts_with("system.window.")
        || path.starts_with("system.permissions.")
        || path == "system.clipboard.formats"
        || path == "navigation.history"
        || (path.starts_with("responsive.") && !path.starts_with("responsive.container."))
}

impl Env for Scope<'_, '_> {
    fn file_image(&mut self, file: &crate::value::FileRef) -> EvalResult<Value> {
        Ok(self.cx.w.images.file_image(file).map_or(Value::None, Value::Image))
    }

    fn source_field(&mut self, source: &crate::value::SourceRef, field: &str) -> EvalResult<Value> {
        super::sources::field(self.cx, self.g, source, field)
    }

    fn handle_field(&mut self, handle: &crate::value::HandleRef, field: &str) -> EvalResult<Value> {
        super::requests::field(self.cx, self.g, handle, field)
    }

    fn var(&mut self, name: &str) -> EvalResult<Value> {
        self.lookup(name)
    }

    fn var_read(&mut self, name: &str) -> EvalResult<VarRead> {
        let found = self
            .resolve(name)
            .ok_or_else(|| EvalError::new("D1006", format!("`${name}` is not declared here.")))?;
        let node = found.node().materialize(self.cx, self.g).ok_or_else(detached)?;
        if let Some(source) = self.cx.w.requests.sources.reference(node) {
            return Ok(VarRead::whole(Value::Source(source)));
        }
        let (value, ticket) = self.g.read_deferred(node, self.cx).map_err(read_error)?;
        Ok(VarRead { value, ticket })
    }

    fn refine_var_read(&mut self, read: &mut VarRead, key: Option<&Rc<str>>) {
        if let Some(ticket) = read.ticket.take() {
            self.g.refine(ticket, &read.value, key.cloned(), self.cx);
        }
    }

    fn self_thing(&mut self) -> EvalResult<Value> {
        match self.cx.w.site_thing(self.site) {
            Some(r) => Ok(Value::Thing(r)),
            None => Err(EvalError::new("R7011", "`self` does not exist before the thing is mounted.")),
        }
    }

    fn parent_thing(&mut self) -> EvalResult<Value> {
        Ok(self.cx.w.site_parent(self.site).map_or(Value::None, Value::Thing))
    }

    fn event(&mut self) -> EvalResult<Value> {
        match self.event {
            Some(payload) => Ok(payload.fields.clone()),
            None => Err(EvalError::new("D2309", "`event` has no value here.")),
        }
    }

    fn event_call(&mut self, field: &str, args: &[Value]) -> EvalResult<Value> {
        let call = self
            .event
            .and_then(|p| p.calls.iter().find(|(n, _)| &**n == field).map(|(_, c)| c.clone()))
            .ok_or_else(|| EvalError::new("D2505", format!("The payload has no field `{field}(…)`.")))?;
        let space = args.first().cloned().unwrap_or(Value::None);
        let thing = self.cx.w.site_thing(self.site).ok_or_else(detached)?;
        let point = |x: f64, y: f64| -> Value {
            Value::record(
                [(Rc::from("x"), Value::Number(x)), (Rc::from("y"), Value::Number(y))]
                    .into_iter()
                    .collect::<Record>(),
            )
        };
        match call {
            PayloadCall::Point { x, y } => {
                if let Some(result) = self.cx.host.payload_point(thing, (x, y), &space) {
                    return result;
                }
                self.readout_call(
                    &Value::Thing(thing),
                    "geometry.space.convert",
                    &[point(x, y), Value::symbol("viewport"), space],
                )
            }
            PayloadCall::Delta { from, to } => {
                let epoch = self.cx.w.layout_epoch;
                self.read(epoch)?;
                if let Some(result) =
                    self.cx.host.payload_vector(thing, (to.0 - from.0, to.1 - from.1), &space)
                {
                    return result;
                }
                let a = self.readout_call(
                    &Value::Thing(thing),
                    "geometry.space.convert",
                    &[point(from.0, from.1), Value::symbol("viewport"), space.clone()],
                )?;
                let b = self.readout_call(
                    &Value::Thing(thing),
                    "geometry.space.convert",
                    &[point(to.0, to.1), Value::symbol("viewport"), space],
                )?;
                let coord = |v: &Value, k: &str| match v {
                    Value::Record(r) => match r.get(k) {
                        Some(Value::Number(n)) => *n,
                        _ => 0.0,
                    },
                    _ => 0.0,
                };
                let dx = coord(&b, "x") - coord(&a, "x");
                let dy = coord(&b, "y") - coord(&a, "y");
                Ok(point(dx, dy))
            }
        }
    }

    fn thing_named(&mut self, name: &str, keys: &[Value]) -> EvalResult<Value> {
        // Reads depend on the tree's structure.
        let structure = self.cx.w.structure;
        self.read(structure)?;
        Ok(super::names::thing_named(self.cx.w, self.site, name, keys).map_or(Value::None, Value::Thing))
    }

    fn thing_by_id(&mut self, id: &Value) -> EvalResult<Value> {
        let index = self.cx.w.id_index;
        let index = self.read(index)?;
        let Value::Text(id) = id else {
            return Err(EvalError::new("R7006", "An `@{…}` lookup needs a text."));
        };
        let reference = self.reference_thing();
        let (found, tie) = super::names::thing_by_id(self.cx.w, &index, id, reference);
        if tie {
            let identity = self.cx.w.site_origin(self.site);
            self.cx.w.report(
                "R7001",
                format!(
                    "`@{{\"{id}\"}}` found two things at the same distance; the first in tree order was used."
                ),
                Some(identity),
            );
        }
        Ok(found.map_or(Value::None, Value::Thing))
    }

    fn variable(&mut self, collection: &str, entry: &str) -> EvalResult<Value> {
        if self.tokens.resolving.iter().any(|(c, e)| **c == *collection && **e == *entry) {
            return Err(EvalError::new("D2201", format!("`var({collection}.{entry})` reaches itself.")));
        }
        let parent_modes = self.tokens.parent_modes;
        let value =
            super::props::variable_value(self.cx, self.g, self.site, collection, entry, parent_modes)?;
        let mut locals = crate::eval::Locals::new();
        self.tokens.resolving.push((Rc::from(collection), Rc::from(entry)));
        let result = super::evaluate::value(&value, &mut locals, self);
        self.tokens.resolving.pop();
        let value = result?;
        match super::props::variable_type(self.cx, self.site, collection) {
            Some(ty) => super::props::convert_at(self.cx, self.site, value, &ty),
            None => Ok(value),
        }
    }

    fn qualified_asset(&mut self, package: &str, name: &str) -> EvalResult<Value> {
        let reference = format!("{package}::{name}");
        self.cx
            .w
            .program
            .qualified_asset(self.cx.w.site_def(self.site), &reference)
            .map(Value::Asset)
            .ok_or_else(|| {
                EvalError::new(
                    "R7006",
                    format!("`{reference}` is not an unambiguous asset in this lexical package."),
                )
            })
    }

    fn capability(&mut self, thing: &Value, segments: &[Rc<str>]) -> EvalResult<(Value, usize)> {
        let r = self.thing_ref(thing)?;
        for used in (1..=segments.len()).rev() {
            let path = segments.get(..used).unwrap_or(&[]).join(".");
            let Some(entry) = schema::entry(&path) else { continue };
            let value = match entry.class {
                Class::Leaf | Class::ModeGroup => {
                    let Some(leaf) = Leaf::of(entry.path) else { continue };
                    match entry.runtime {
                        Facet::Resolved => super::props::leaf(self.cx, self.g, r, leaf)?,
                        Facet::Effective => super::props::effective(self.cx, self.g, r, leaf)?,
                        Facet::No => {
                            return Err(EvalError::new("D2104", format!("`{path}` cannot be read.")));
                        }
                    }
                }
                Class::Readout => {
                    if entry.ty.is_some_and(|t| t.starts_with('(')) {
                        return Err(EvalError::new("D2505", format!("`{path}` is read by calling it.")));
                    }
                    if let Some(value) = self.canvas_readout(entry.path) {
                        value
                    } else if is_global(entry.path) {
                        self.global_readout(entry.path, Some(r))?
                    } else if matches!(entry.path, "state.history.can-undo" | "state.history.can-redo") {
                        match super::history::readout(self.cx.w, r, Some(self.site)) {
                            Some(signal) => {
                                let bits = match self.read(signal)? {
                                    Value::Number(bits) => bits as u8,
                                    _ => 0,
                                };
                                Value::Boolean(
                                    bits & if entry.path.ends_with("can-redo") { 2 } else { 1 } != 0,
                                )
                            }
                            None => Value::Boolean(false),
                        }
                    } else {
                        super::props::readout(self.cx, self.g, r, entry.path)?
                    }
                }
                Class::Construct => match entry.path {
                    "identity.name" => {
                        let def = self.cx.w.thing(r).map(|t| t.def);
                        Value::text(def.and_then(|d| self.cx.w.program.def(d)).map_or("", |d| &d.name))
                    }
                    "structure.children" => {
                        let structure = self.cx.w.structure;
                        self.read(structure)?;
                        Value::list(self.cx.w.child_things(r).into_iter().map(Value::Thing).collect())
                    }
                    _ => return Err(EvalError::new("D2104", format!("`{path}` cannot be read."))),
                },
                _ => return Err(EvalError::new("D2104", format!("`{path}` cannot be read."))),
            };
            return Ok((value, used));
        }
        Err(EvalError::new("D2102", format!("`{}` is not a capability.", segments.join("."))))
    }

    fn readout_call(&mut self, thing: &Value, path: &str, args: &[Value]) -> EvalResult<Value> {
        let r = self.thing_ref(thing)?;
        let entry = schema::readout(path)
            .ok_or_else(|| EvalError::new("D2505", format!("`{path}` is not a parameterized readout.")))?;
        if entry.layout {
            let epoch = self.cx.w.layout_epoch;
            self.read(epoch)?;
        }
        // The canvas runs before layout: a parameterized readout is forced
        // or answered as without layout (08 §9.1 item 3).
        let identity = self.cx.w.thing(r).map(|t| t.identity.clone());
        if let Some(value) =
            self.cx.w.canvas.as_ref().zip(identity).and_then(|(c, identity)| c.forced(&identity, entry.path))
        {
            return Ok(value);
        }
        let epoch = match self.cx.w.readout_epochs.get(entry.path).copied() {
            Some(epoch) => epoch,
            None => {
                let epoch = self.g.cell(Value::Number(0.0));
                self.cx.w.readout_epochs.insert(entry.path, epoch);
                epoch
            }
        };
        self.read(epoch)?;
        let parents = super::Parents(self.cx.w);
        match self.cx.host.readout_call(r, path, args, &parents) {
            Some(result) => result,
            None if path == "geometry.space.convert" => Ok(args.first().cloned().unwrap_or(Value::None)),
            None => Ok(crate::syntax::parse_expr(entry.default).unwrap_or(Value::None)),
        }
    }

    fn state_of(&mut self, thing: &Value, name: &str) -> EvalResult<Value> {
        let r = self.thing_ref(thing)?;
        let site_file = self.cx.w.site_def(self.site).and_then(|d| self.cx.w.program.def(d)).map(|d| d.file);
        let t = self.cx.w.thing(r).ok_or_else(detached)?;
        let template = t.template.and_then(|d| self.cx.w.program.def(d));
        let (def, nodes, kind) = match template {
            Some(tdef) if Some(tdef.file) == site_file => (tdef.id, &t.template_decls, LayerKind::Template),
            _ => (t.def, &t.own, LayerKind::Own),
        };
        let layer = self.layer_of(def).ok_or_else(detached)?;
        let address = decl_node(layer, nodes, name, true, r, kind, t.copy)
            .ok_or_else(|| EvalError::new("D1102", format!("The thing declares no `${name}` here.")))?;
        let id = address.materialize(self.cx, self.g).ok_or_else(detached)?;
        match self.cx.w.requests.sources.reference(id) {
            Some(source) => Ok(Value::Source(source)),
            None => self.read(id),
        }
    }

    fn thing_parent(&mut self, thing: &Value) -> EvalResult<Value> {
        let r = self.thing_ref(thing)?;
        Ok(self.cx.w.thing(r).and_then(|t| t.parent).map_or(Value::None, Value::Thing))
    }

    fn types(&self) -> &dyn TypeEnv {
        let program = &self.cx.w.program;
        match self.cx.w.site_def(self.site) {
            Some(definition) => program.expression_types(definition),
            None => &program.types,
        }
    }

    fn convert(&self, value: Value, ty: &crate::types::Type) -> EvalResult<Value> {
        let program = &self.cx.w.program;
        let mut types = program.asset_types(self.cx.w.site_def(self.site));
        types.types = self.types();
        super::evaluate::convert(value, ty, &types)
    }

    fn statics(&self, node: &Node) -> Option<&NodeStatics> {
        self.cx.w.program.statics(node)
    }

    fn now(&mut self) -> EvalResult<f64> {
        Ok(self.cx.w.now())
    }

    fn now_step(&mut self, step: f64) -> EvalResult<f64> {
        if self.g.is_computing() {
            super::clocks::read(self.cx, self.g, step)
        } else {
            Ok(crate::eval::env::stepped_time(self.cx.w.now(), step))
        }
    }

    fn uid(&mut self) -> EvalResult<Value> {
        Ok(Value::text(&self.cx.w.rng.next_uid()))
    }

    fn check_value(&mut self, key: &str, source: &str) -> EvalResult<Value> {
        Ok(crate::check::check_value(key, source).to_value())
    }

    fn expand(&mut self, document: &Value, root: &str, scope: &Value) -> EvalResult<(Value, u64)> {
        // Missing `scope.environment` fields take this engine's environment
        // (08 §9.1 item 3). The call reads the readouts of the fields its
        // drawing read, each in its own cell, so it draws again when one of
        // them changes and never for a field the drawing does not read.
        let context = self.canvas_environment(None);
        let environment =
            context.as_ref().map(|c| c.values.clone()).or_else(|| self.cx.w.environment_values.clone());
        // A canvas keeps no drawings: its nodes hold what nested ones give.
        let mut drawings = std::mem::take(&mut self.cx.w.drawings);
        let keeps = self.cx.w.canvas.is_none();
        let opened = super::canvas::expand(
            document,
            root,
            scope,
            environment.as_ref(),
            keeps.then_some(&mut drawings),
        );
        self.cx.w.drawings = drawings;
        self.cx.w.fit_drawings(self.g);
        let (node, bytes, reads) = opened?;
        for path in reads {
            self.global_readout(path, None)?;
        }
        Ok((node, bytes))
    }

    fn examples(&mut self, document: &Value, root: &str) -> EvalResult<(Value, u64)> {
        super::canvas::examples(document, root)
    }

    fn run_command(
        &mut self,
        document: &Value,
        command: &Value,
        selection: Option<&Value>,
        page: Option<&Value>,
    ) -> EvalResult<(Value, u64)> {
        crate::editor::run_command(document, command, selection, page)
    }

    fn step(&mut self, cost: u64) -> EvalResult<()> {
        self.cx.w.step(cost)
    }
}

impl World {
    /// Charges VM steps to the innermost budget (07 §4.4).
    pub fn step(&mut self, cost: u64) -> EvalResult<()> {
        match self.budgets.last_mut() {
            Some(Budget::Evaluation(left)) => {
                if *left < cost {
                    *left = 0;
                    return Err(EvalError::new("R7201", "The evaluation step budget was exceeded."));
                }
                *left -= cost;
                Ok(())
            }
            Some(Budget::Task) | None => {
                let Some(task) = self.task.as_mut() else { return Ok(()) };
                task.steps = task.steps.saturating_add(cost);
                if task.steps > TASK_STEPS {
                    return Err(EvalError::new("R7201", "The task step budget was exceeded."));
                }
                Ok(())
            }
        }
    }
}
