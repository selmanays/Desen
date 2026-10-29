//! One private Foundation cookie jar per actual native app data root.
//! No global browser/default cookie storage and no core cookie Values.
use super::super::ffi::Object;
use super::super::objc::{ClassRef, Error, Id, Message, sel, send};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

pub(super) struct Jar {
    storage: Id<Object>,
}
// SAFETY: NSHTTPCookieStorage is Foundation's sendable cookie store,
// explicitly intended for NSURLSession delegate/transport queues, not UI.
unsafe impl Send for Jar {}
// SAFETY: Foundation owns synchronized cookie access; Jar is immutable
// after construction and never hands a mutable Rust borrow to a callback.
unsafe impl Sync for Jar {}
static JARS: OnceLock<Mutex<BTreeMap<PathBuf, Weak<Jar>>>> = OnceLock::new();
impl Jar {
    pub(super) fn for_root(root: &Path) -> Result<Arc<Self>, Error> {
        let root = std::path::absolute(root).map_err(|_| Error::Unavailable("native cookie owner"))?;
        let jars = JARS.get_or_init(Mutex::default);
        {
            let mut entries = jars.lock().map_err(|_| Error::Unavailable("native cookie registry"))?;
            entries.retain(|_, jar| jar.strong_count() != 0);
            if let Some(jar) = entries.get(&root).and_then(Weak::upgrade) {
                return Ok(jar);
            }
        }
        // Foundation supplies a private in-memory jar for an ephemeral
        // configuration. This never opens the user's shared cookie store.
        let class = ClassRef::get(c"NSURLSessionConfiguration")?;
        // SAFETY: getters return live autoreleased configuration/storage.
        let storage = unsafe {
            let configuration =
                send::<_, *mut Object>(class.as_object(), sel!(c"ephemeralSessionConfiguration"), ());
            send::<_, *mut Object>(configuration, sel!(c"HTTPCookieStorage"), ())
        };
        // SAFETY: retain the actual private store before its config expires.
        let storage = unsafe { Id::<Object>::retain(storage) }.ok_or(Error::Nil("private cookie storage"))?;
        let created = Arc::new(Self { storage });
        // A concurrent client may have installed the same real owner while
        // Foundation allocated ours. No Foundation call runs under this lock.
        let mut entries = jars.lock().map_err(|_| Error::Unavailable("native cookie registry"))?;
        let selected = match entries.get(&root).and_then(Weak::upgrade) {
            Some(existing) => existing,
            None => {
                entries.insert(root, Arc::downgrade(&created));
                created.clone()
            }
        };
        drop(entries);
        drop(created);
        Ok(selected)
    }
    pub(super) fn object(&self) -> *mut Object {
        self.storage.as_object()
    }
}
