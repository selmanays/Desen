//! Immutable native library code and namespace-relative binding relocation.
//! Only verified complete vendor content hashes enter the weak code cache.

use super::{
    Builder, Def, DefId, EventDecl, FileDef, FileId, FileKind, Layer, LeafSources, PropLine,
    VariableCollection,
};
use crate::base::bytes::Count;
use crate::base::hash::WordSet;
use crate::base::sha256::Digest;
use crate::check::{Context, Typing};
use crate::syntax::document::Package;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};
use std::rc::{Rc, Weak};

/// Unshared authored code builds without an Rc allocation; a cached library
/// freezes its finished property instructions once and clones only the Rc.
#[derive(Debug, Clone)]
pub enum CodeLines {
    Inline(Vec<PropLine>),
    Shared(Rc<Vec<PropLine>>),
}
impl Default for CodeLines {
    fn default() -> Self {
        Self::Inline(Vec::new())
    }
}
impl Deref for CodeLines {
    type Target = Vec<PropLine>;
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Inline(lines) => lines,
            Self::Shared(lines) => lines,
        }
    }
}
impl DerefMut for CodeLines {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Inline(lines) => lines,
            Self::Shared(lines) => Rc::make_mut(lines),
        }
    }
}
impl<'a> IntoIterator for &'a CodeLines {
    type Item = &'a PropLine;
    type IntoIter = std::slice::Iter<'a, PropLine>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl CodeLines {
    fn freeze(&mut self) {
        if let Self::Inline(lines) = self
            && !lines.is_empty()
        {
            *self = Self::Shared(Rc::new(std::mem::take(lines)));
        }
    }
    pub(super) fn heap_bytes(&self, seen: &mut WordSet<usize>, count: Count) -> usize {
        let head = match self {
            Self::Inline(lines) => lines.capacity() * std::mem::size_of::<PropLine>(),
            Self::Shared(lines) => match count.shared(
                Rc::as_ptr(lines) as usize,
                Rc::strong_count(lines),
                2 * std::mem::size_of::<usize>()
                    + std::mem::size_of::<Vec<PropLine>>()
                    + lines.capacity() * std::mem::size_of::<PropLine>(),
                seen,
            ) {
                Some(bytes) => bytes,
                None => return 0,
            },
        };
        head + self
            .iter()
            .map(|line| {
                super::text_bytes(&line.key, seen, count)
                    + line.value.bytes(seen, count)
                    + line.whole.capacity() * std::mem::size_of::<crate::schema::Leaf>()
                    + line.composite.capacity() * std::mem::size_of::<super::Target>()
            })
            .sum::<usize>()
    }
}

pub(super) type Origin = (Digest, u32);
type LeafKey = (u32, Option<Origin>);
#[derive(Debug)]
pub(super) struct Code {
    digest: Digest,
    files: Vec<FileDef>,
    defs: Vec<Def>,
    events: Vec<EventDecl>,
    pub variables: BTreeMap<Rc<str>, VariableCollection>,
    /// Facts belong to the exact Rc nodes the cached instructions execute.
    pub typing: Typing,
    pub expression_types: super::ProgramTypes,
    leaves: RefCell<BTreeMap<LeafKey, Rc<LeafSources>>>,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    engine: (u32, u32, u32),
    digest: Digest,
}
thread_local! { static CODE: RefCell<BTreeMap<Key, Weak<Code>>> = const { RefCell::new(BTreeMap::new()) }; }

pub(super) fn acquire(
    package: &Package,
    digest: Digest,
    context: &Context,
    expression_types: impl FnOnce() -> super::ProgramTypes,
) -> Rc<Code> {
    let key = Key { engine: crate::engine::load::ENGINE_VERSION, digest };
    if let Some(code) = CODE.with(|cache| cache.borrow().get(&key).and_then(Weak::upgrade)) {
        return code;
    }
    let mut builder = Builder {
        files: Vec::new(),
        defs: Vec::new(),
        events: Vec::new(),
        package: None,
        origins: Vec::new(),
    };
    for (name, tree) in package.templates() {
        if tree.root().is_some() {
            builder.file(&format!("templates/{name}.dsn"), FileKind::Template, tree);
        }
    }
    for def in &mut builder.defs {
        def.layer.props.freeze();
    }
    let code = Rc::new(Code {
        digest,
        files: builder.files,
        defs: builder.defs,
        events: builder.events,
        variables: super::variables(package),
        typing: crate::check::type_package_in(package, context),
        expression_types: expression_types(),
        leaves: RefCell::new(BTreeMap::new()),
    });
    CODE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|_, code| code.strong_count() > 0);
        cache.insert(key, Rc::downgrade(&code));
    });
    code
}

impl Code {
    /// Relocation affects binding identities/types/events, never shared code
    /// property instructions or the Rc nodes owned by their static facts.
    pub fn bind(&self, builder: &mut Builder, scope: &Rc<str>) -> Vec<(Rc<str>, DefId)> {
        let files = builder.files.len() as u32;
        let defs = builder.defs.len() as u32;
        let events = builder.events.len() as u32;
        let mut roots = Vec::new();
        for file in &self.files {
            let mut bound = file.clone();
            bound.path = Rc::from(format!("{}{}", super::folder(scope), file.path));
            bound.package = Some(scope.clone());
            bound.root = DefId(defs + file.root.0);
            if let Some(root) = self.defs.get(file.root.0 as usize) {
                roots.push((root.name.clone(), bound.root));
            }
            builder.files.push(bound);
        }
        for (index, def) in self.defs.iter().enumerate() {
            let mut bound = def.clone();
            bound.id = DefId(defs + def.id.0);
            bound.file = FileId(files + def.file.0);
            bound.parent = def.parent.map(|parent| DefId(defs + parent.0));
            for child in &mut bound.children {
                child.0 += defs;
            }
            for event in &mut bound.layer.events {
                event.0 += events;
            }
            super::types::qualify_layer(&mut bound.layer, scope);
            builder.defs.push(bound);
            builder.origins.push(Some((self.digest, index as u32)));
        }
        for event in &self.events {
            builder.events.push(EventDecl {
                def: DefId(defs + event.def.0),
                name: event.name.clone(),
                payload: event.payload.as_ref().map(|payload| super::types::qualify(payload, scope)),
            });
        }
        roots
    }

    pub fn sources(
        &self,
        definition: u32,
        template: Option<Origin>,
        own: &Layer,
        inherited: Option<&Layer>,
    ) -> LeafSources {
        let key = (definition, template);
        let found = self.leaves.borrow().get(&key).cloned();
        let tables = found.unwrap_or_else(|| {
            let tables = Rc::new(LeafSources::new(own, inherited));
            self.leaves.borrow_mut().insert(key, tables.clone());
            tables
        });
        LeafSources::shared(tables)
    }

    pub fn heap_bytes(code: &Rc<Self>, seen: &mut WordSet<usize>, count: Count) -> usize {
        let Some(mut total) = count.shared(
            Rc::as_ptr(code) as usize,
            Rc::strong_count(code),
            2 * std::mem::size_of::<usize>() + std::mem::size_of::<Self>(),
            seen,
        ) else {
            return 0;
        };
        total += code.files.capacity() * std::mem::size_of::<FileDef>()
            + code.defs.capacity() * std::mem::size_of::<Def>()
            + code.events.capacity() * std::mem::size_of::<EventDecl>();
        for file in &code.files {
            total += super::text_bytes(&file.path, seen, count)
                + super::optional_text_bytes(&file.package, seen, count);
        }
        for def in &code.defs {
            total += def.heap_bytes(seen, count);
        }
        for event in &code.events {
            total += super::text_bytes(&event.name, seen, count)
                + event.payload.as_ref().map_or(0, |ty| ty.heap_bytes(seen, count));
        }
        total += count.map(
            code.variables.len(),
            std::mem::size_of::<Rc<str>>(),
            std::mem::size_of::<VariableCollection>(),
        );
        for (name, collection) in &code.variables {
            total += super::text_bytes(name, seen, count) + collection.heap_bytes(seen, count);
        }
        total += code.typing.heap_bytes(seen, count) + code.expression_types.heap_bytes(seen, count);
        let leaves = code.leaves.borrow();
        total +=
            count.map(leaves.len(), std::mem::size_of::<LeafKey>(), std::mem::size_of::<Rc<LeafSources>>());
        for tables in leaves.values() {
            total += LeafSources::shared_bytes(tables, seen, count);
        }
        total
    }
}
