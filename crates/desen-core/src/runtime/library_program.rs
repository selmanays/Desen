//! Immutable runtime code sharing. Only weak code references are global;
//! every Runtime still creates its own graph/world, counters and store.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use crate::base::sha256::{Digest, Sha256};
use crate::compile::{CompileError, Program};
use crate::syntax::document::Package;

thread_local! {
    static CODE: RefCell<BTreeMap<Digest, Weak<Program>>> = const { RefCell::new(BTreeMap::new()) };
}

fn field(hash: &mut Sha256, bytes: &[u8]) {
    hash.update(&(bytes.len() as u64).to_be_bytes());
    hash.update(bytes);
}

fn source(hash: &mut Sha256, package: &Package) -> Option<()> {
    let printed = crate::syntax::lines::print_package(package)?;
    for (path, text) in printed.files {
        field(hash, path.as_bytes());
        field(hash, text.as_bytes());
    }
    Some(())
}

/// Loaded archives use their verified full-source hash, including assets
/// and every nested vendor. Bare Package callers have no archive input;
/// their key uses the complete native canonical document plus dependencies.
/// An unprintable source is compiled normally and never shares a key.
fn key(
    package: &Package,
    dependencies: &[(String, Package)],
    archive: Option<Digest>,
    entry: Option<&str>,
) -> Option<Digest> {
    let mut hash = Sha256::new();
    field(&mut hash, b"desen-runtime-code");
    let (major, minor, patch) = crate::engine::load::ENGINE_VERSION;
    for part in [major, minor, patch] {
        hash.update(&part.to_be_bytes());
    }
    match archive {
        Some(archive) => {
            field(&mut hash, b"archive");
            hash.update(&archive);
        }
        None => {
            field(&mut hash, b"document");
            source(&mut hash, package)?;
            for (alias, package) in dependencies {
                field(&mut hash, alias.as_bytes());
                source(&mut hash, package)?;
            }
        }
    }
    match entry {
        Some(entry) => {
            hash.update(&[1]);
            field(&mut hash, entry.as_bytes());
        }
        None => hash.update(&[0]),
    }
    Some(hash.finish())
}

pub(crate) fn acquire(
    package: &Package,
    dependencies: &[(String, Package)],
    archive: Option<Digest>,
    entry: Option<&str>,
    compile: impl FnOnce() -> Result<Program, CompileError>,
) -> Result<Rc<Program>, CompileError> {
    let Some(key) = key(package, dependencies, archive, entry) else { return compile().map(Rc::new) };
    if let Some(program) = CODE.with(|code| {
        let mut code = code.borrow_mut();
        code.retain(|_, program| program.strong_count() != 0);
        code.get(&key).and_then(Weak::upgrade)
    }) {
        return Ok(program);
    }
    // Compilation may itself use native caches. Never hold this borrow
    // while native checking/lowering runs, or keep a failed compilation.
    let program = Rc::new(compile()?);
    CODE.with(|code| {
        code.borrow_mut().insert(key, Rc::downgrade(&program));
    });
    Ok(program)
}
