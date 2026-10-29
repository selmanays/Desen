//! App-owned native credential slots. Only this host module touches the
//! OS Keychain. Physical I/O runs off the UI thread; slot revisions and
//! cache invalidation are synchronous and shared by this app's clients.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

use desen_core::base::sha256::{sha256, to_hex};
use desen_frame::{CredentialHeader, CredentialValue, Header};

use super::ffi::{
    CFDataCreate, CFDataGetBytePtr, CFDataGetLength, CFDataGetTypeID, CFGetTypeID, CFRelease, Object,
    SecItemAdd, SecItemCopyMatching, SecItemDelete, SecItemUpdate, kCFBooleanTrue, kSecAttrAccessible,
    kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, kSecAttrAccount, kSecAttrService, kSecClass,
    kSecClassGenericPassword, kSecMatchLimit, kSecMatchLimitOne, kSecReturnData, kSecUseAuthenticationUI,
    kSecUseAuthenticationUIFail, kSecValueData,
};
use super::foundation::NSString;
use super::objc::{ClassRef, Id, Message, autoreleasepool, sel, send};

pub(super) const KEYCHAIN_DATA_LIMIT: usize = 16 * 1024 * 1024;
const LIMIT: usize = KEYCHAIN_DATA_LIMIT;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Namespace,
    Worker,
    Poisoned,
    Revision,
    Header,
    Status(i32),
    Data,
    BackendConflict,
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(status) => write!(f, "native credential storage failed ({status})"),
            _ => f.write_str("native credential storage is unavailable or the request was revoked"),
        }
    }
}

/// Derived from the actual owning data root, which the native launcher
/// already resolves per app/package. No account enumeration or guessed id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Namespace(String);
impl Namespace {
    pub fn for_data_root(root: &Path) -> Result<Self, Failure> {
        let root = std::path::absolute(root).map_err(|_| Failure::Namespace)?;
        Ok(Self(format!("desen.credentials.{}", to_hex(&sha256(root.as_os_str().as_encoded_bytes())))))
    }
}

#[derive(Clone, Default)]
struct Slot {
    revision: u64,
    loaded: bool,
    value: Option<CredentialValue>,
}
#[derive(Default)]
struct State {
    revision: u64,
    slots: BTreeMap<String, Slot>,
}
#[derive(Debug, Clone)]
pub struct Revision {
    pub slot: String,
    pub revision: u64,
}

pub struct Prepared {
    pub request: u64,
    pub ticket: Arc<AtomicBool>,
    pub revisions: Vec<Revision>,
    pub headers: Result<Vec<Header>, Failure>,
}
impl std::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedCredentials")
            .field("request", &self.request)
            .field("slots", &self.revisions.len())
            .field("ready", &self.headers.is_ok())
            .finish()
    }
}
pub enum Reply {
    Prepared(Prepared),
    Failure(Failure),
}

struct Count {
    client: Arc<AtomicUsize>,
    broker: Arc<Broker>,
}
impl Drop for Count {
    fn drop(&mut self) {
        self.client.fetch_sub(1, Ordering::AcqRel);
        self.broker.pending.fetch_sub(1, Ordering::AcqRel);
        retire(&self.broker);
    }
}
#[derive(Clone)]
struct Replies {
    send: mpsc::Sender<Reply>,
    unread: Arc<AtomicUsize>,
}
impl Replies {
    fn push(&self, reply: Reply) {
        self.unread.fetch_add(1, Ordering::AcqRel);
        if self.send.send(reply).is_err() {
            self.unread.fetch_sub(1, Ordering::AcqRel);
        }
    }
}
enum Job {
    Persist {
        slot: String,
        revision: u64,
        persist: bool,
        reply: Replies,
        _count: Count,
    },
    Prepare {
        request: u64,
        slots: Vec<CredentialHeader>,
        ticket: Arc<AtomicBool>,
        reply: Replies,
        _count: Count,
    },
}
/// A platform secret backend. Injection is a host boundary, never a
/// language Value or an app-specific credential implementation.
pub trait Backend: Send + 'static {
    fn identity(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Self>()
    }
    fn load(&mut self, service: &str, slot: &str) -> Result<Option<CredentialValue>, Failure>;
    fn store(&mut self, service: &str, slot: &str, value: &CredentialValue) -> Result<(), Failure>;
    fn clear(&mut self, service: &str, slot: &str) -> Result<(), Failure>;
}
struct Keychain;
impl Backend for Keychain {
    fn load(&mut self, service: &str, slot: &str) -> Result<Option<CredentialValue>, Failure> {
        keychain_load(service, slot)
    }
    fn store(&mut self, service: &str, slot: &str, value: &CredentialValue) -> Result<(), Failure> {
        keychain_store(service, slot, value)
    }
    fn clear(&mut self, service: &str, slot: &str) -> Result<(), Failure> {
        keychain_clear(service, slot)
    }
}
struct Broker {
    key: String,
    state: Arc<Mutex<State>>,
    send: mpsc::Sender<Job>,
    backend: std::any::TypeId,
    clients: AtomicUsize,
    pending: AtomicUsize,
}
static BROKERS: OnceLock<Mutex<BTreeMap<String, Arc<Broker>>>> = OnceLock::new();
fn retire(broker: &Arc<Broker>) {
    let Some(registry) = BROKERS.get() else {
        return;
    };
    let Ok(mut registry) = registry.lock() else {
        return;
    };
    if broker.clients.load(Ordering::Acquire) == 0
        && broker.pending.load(Ordering::Acquire) == 0
        && registry.get(&broker.key).is_some_and(|entry| Arc::ptr_eq(entry, broker))
    {
        registry.remove(&broker.key);
    }
}

pub struct Store {
    broker: Arc<Broker>,
    send: Replies,
    receive: mpsc::Receiver<Reply>,
    pending: Arc<AtomicUsize>,
}
impl Store {
    pub fn new(namespace: Namespace) -> Result<Self, Failure> {
        Self::with_backend(namespace, Box::new(Keychain))
    }
    pub fn with_backend(namespace: Namespace, backend: Box<dyn Backend>) -> Result<Self, Failure> {
        let key = namespace.0.clone();
        let identity = backend.identity();
        let mut brokers = BROKERS.get_or_init(Mutex::default).lock().map_err(|_| Failure::Poisoned)?;
        let broker = match brokers.get(&key).cloned() {
            Some(broker) if broker.backend == identity => broker,
            Some(_) => return Err(Failure::BackendConflict),
            None => {
                let state = Arc::new(Mutex::new(State::default()));
                let (send, jobs) = mpsc::channel();
                let worker_state = state.clone();
                std::thread::Builder::new()
                    .name("desen-keychain".into())
                    .spawn(move || worker(namespace, worker_state, jobs, backend))
                    .map_err(|_| Failure::Worker)?;
                let broker = Arc::new(Broker {
                    key: key.clone(),
                    state,
                    send,
                    backend: identity,
                    clients: AtomicUsize::new(0),
                    pending: AtomicUsize::new(0),
                });
                brokers.insert(key, broker.clone());
                broker
            }
        };
        broker.clients.fetch_add(1, Ordering::AcqRel);
        drop(brokers);
        let (send, receive) = mpsc::channel();
        let send = Replies { send, unread: Arc::new(AtomicUsize::new(0)) };
        Ok(Self { broker, send, receive, pending: Arc::new(AtomicUsize::new(0)) })
    }
    fn count(&self) -> Count {
        self.pending.fetch_add(1, Ordering::AcqRel);
        self.broker.pending.fetch_add(1, Ordering::AcqRel);
        Count { client: self.pending.clone(), broker: self.broker.clone() }
    }
    pub fn pending(&self) -> bool {
        self.pending.load(Ordering::Acquire) > 0 || self.send.unread.load(Ordering::Acquire) > 0
    }
    pub fn store(&self, slot: String, value: CredentialValue, persist: bool) -> Result<(), Failure> {
        let revision = {
            let mut state = self.broker.state.lock().map_err(|_| Failure::Poisoned)?;
            state.revision = state.revision.checked_add(1).ok_or(Failure::Revision)?;
            let revision = state.revision;
            state.slots.insert(slot.clone(), Slot { revision, loaded: true, value: Some(value) });
            revision
        };
        self.broker
            .send
            .send(Job::Persist { slot, revision, persist, reply: self.send.clone(), _count: self.count() })
            .map_err(|_| Failure::Worker)
    }
    pub fn clear(&self, slots: &[String]) -> Result<(), Failure> {
        let changed = {
            let mut state = self.broker.state.lock().map_err(|_| Failure::Poisoned)?;
            let mut changed = Vec::with_capacity(slots.len());
            for slot in slots {
                state.revision = state.revision.checked_add(1).ok_or(Failure::Revision)?;
                let revision = state.revision;
                state.slots.insert(slot.clone(), Slot { revision, loaded: true, value: None });
                changed.push((slot.clone(), revision));
            }
            changed
        };
        let mut result = Ok(());
        for (slot, revision) in changed {
            if self
                .broker
                .send
                .send(Job::Persist {
                    slot,
                    revision,
                    persist: false,
                    reply: self.send.clone(),
                    _count: self.count(),
                })
                .is_err()
            {
                result = Err(Failure::Worker);
            }
        }
        result
    }
    pub fn prepare(
        &self,
        request: u64,
        slots: Vec<CredentialHeader>,
        ticket: Arc<AtomicBool>,
    ) -> Result<(), Failure> {
        self.broker
            .send
            .send(Job::Prepare { request, slots, ticket, reply: self.send.clone(), _count: self.count() })
            .map_err(|_| Failure::Worker)
    }
    pub fn take(&self) -> Vec<Reply> {
        let replies = self.receive.try_iter().collect::<Vec<_>>();
        self.send.unread.fetch_sub(replies.len(), Ordering::AcqRel);
        replies
    }
    pub fn current(&self, revisions: &[Revision]) -> bool {
        self.broker.state.lock().is_ok_and(|state| {
            revisions.iter().all(|revision| {
                state
                    .slots
                    .get(&revision.slot)
                    .is_some_and(|slot| slot.loaded && slot.revision == revision.revision)
            })
        })
    }
}
impl Drop for Store {
    fn drop(&mut self) {
        self.broker.clients.fetch_sub(1, Ordering::AcqRel);
        retire(&self.broker);
    }
}

fn worker(
    namespace: Namespace,
    state: Arc<Mutex<State>>,
    jobs: mpsc::Receiver<Job>,
    mut backend: Box<dyn Backend>,
) {
    for job in jobs {
        autoreleasepool(|| match job {
            Job::Persist { slot, revision, persist, reply, _count } => {
                let value = state.lock().ok().and_then(|state| {
                    state
                        .slots
                        .get(&slot)
                        .filter(|entry| entry.revision == revision)
                        .map(|entry| entry.value.clone())
                });
                if let Some(value) = value {
                    let result = if persist {
                        match value {
                            Some(value) => backend.store(&namespace.0, &slot, &value),
                            None => backend.clear(&namespace.0, &slot),
                        }
                    } else {
                        backend.clear(&namespace.0, &slot)
                    };
                    if let Err(error) = result {
                        reply.push(Reply::Failure(error));
                    }
                }
            }
            Job::Prepare { request, slots, ticket, reply, _count } => {
                let prepared = prepare(&namespace, &state, &slots, &ticket, &mut *backend);
                if !ticket.load(Ordering::Acquire) {
                    let (revisions, headers) = match prepared {
                        Ok((revisions, headers)) => (revisions, Ok(headers)),
                        Err(error) => (Vec::new(), Err(error)),
                    };
                    reply.push(Reply::Prepared(Prepared { request, ticket, revisions, headers }));
                }
            }
        });
    }
}
fn prepare(
    namespace: &Namespace,
    state: &Mutex<State>,
    headers: &[CredentialHeader],
    ticket: &AtomicBool,
    backend: &mut dyn Backend,
) -> Result<(Vec<Revision>, Vec<Header>), Failure> {
    let mut revisions = Vec::new();
    let mut out = Vec::new();
    for header in headers {
        if ticket.load(Ordering::Acquire) {
            return Err(Failure::Revision);
        }
        let (revision, loaded) = {
            let mut state = state.lock().map_err(|_| Failure::Poisoned)?;
            let slot = state.slots.entry(header.slot.clone()).or_default();
            (slot.revision, slot.loaded)
        };
        if !loaded {
            let value = backend.load(&namespace.0, &header.slot)?;
            if ticket.load(Ordering::Acquire) {
                return Err(Failure::Revision);
            }
            let mut state = state.lock().map_err(|_| Failure::Poisoned)?;
            let slot = state.slots.entry(header.slot.clone()).or_default();
            if slot.revision != revision {
                return Err(Failure::Revision);
            }
            if !slot.loaded {
                slot.value = value;
                slot.loaded = true;
            }
        }
        let (revision, value) = {
            let state = state.lock().map_err(|_| Failure::Poisoned)?;
            let slot = state.slots.get(&header.slot).ok_or(Failure::Revision)?;
            (slot.revision, slot.value.clone())
        };
        revisions.push(Revision { slot: header.slot.clone(), revision });
        if let Some(value) = value {
            out.push(Header {
                name: header.header.clone(),
                value: format_header(&header.format, value.expose())?,
            });
        }
    }
    if out.iter().any(|header| {
        header.name.is_empty()
            || !header
                .name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
            || header.value.contains(['\r', '\n', '\0'])
    }) {
        return Err(Failure::Header);
    }
    Ok((revisions, out))
}
fn format_header(format: &str, value: &str) -> Result<String, Failure> {
    let count = format.matches("{value}").count();
    let length = format
        .len()
        .checked_sub(count * 7)
        .and_then(|length| count.checked_mul(value.len()).and_then(|values| length.checked_add(values)))
        .filter(|length| *length <= LIMIT)
        .ok_or(Failure::Header)?;
    let mut out = String::with_capacity(length);
    let mut parts = format.split("{value}");
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for part in parts {
        out.push_str(value);
        out.push_str(part);
    }
    Ok(out)
}

struct OwnedCF(*const c_void);
impl Drop for OwnedCF {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: this is the unique +1 result of a Create/Copy call.
            unsafe {
                CFRelease(self.0);
            }
        }
    }
}
fn query(service: &str, slot: &str) -> Result<Id<Object>, Failure> {
    let class = ClassRef::get(c"NSMutableDictionary").map_err(|_| Failure::Data)?;
    // SAFETY: dictionary returns a live +0 NSMutableDictionary; retain
    // owns it while NSString/CFString keys and values are installed.
    let raw: *mut Object = unsafe { send(class.as_object(), sel!(c"dictionary"), ()) };
    // SAFETY: raw is nil or the live +0 dictionary just returned.
    let dictionary = unsafe { Id::retain(raw) }.ok_or(Failure::Data)?;
    let service = NSString::new(service).map_err(|_| Failure::Data)?;
    let account = NSString::new(slot).map_err(|_| Failure::Data)?;
    // SAFETY: Security exports CFString keys/values, toll-free bridged
    // to Foundation. The dictionary retains each NSString argument.
    unsafe {
        set(&dictionary, kSecClass, kSecClassGenericPassword);
        set(&dictionary, kSecAttrService, service.as_object().cast());
        set(&dictionary, kSecAttrAccount, account.as_object().cast());
        set(&dictionary, kSecUseAuthenticationUI, kSecUseAuthenticationUIFail);
    }
    Ok(dictionary)
}
unsafe fn set(dictionary: &Id<Object>, key: *const c_void, value: *const c_void) {
    // SAFETY: caller supplies live CF/NSObject keys and values and a
    // mutable dictionary; setObject:forKey: retains them before return.
    unsafe {
        send::<_, ()>(
            dictionary.as_object(),
            sel!(c"setObject:forKey:"),
            (value.cast_mut().cast::<Object>(), key.cast_mut().cast::<Object>()),
        );
    }
}
fn keychain_load(service: &str, slot: &str) -> Result<Option<CredentialValue>, Failure> {
    keychain_load_bytes(service, slot)?
        .map(|bytes| {
            let value = std::str::from_utf8(&bytes).map_err(|_| Failure::Data)?;
            Ok(CredentialValue::new(value))
        })
        .transpose()
}
/// Opaque host data for other native Keychain owners; never a core Value.
pub(super) fn keychain_load_bytes(service: &str, slot: &str) -> Result<Option<Vec<u8>>, Failure> {
    let query = query(service, slot)?;
    // SAFETY: exported CFString/CFBoolean constants are live singleton objects.
    unsafe {
        set(&query, kSecReturnData, kCFBooleanTrue);
        set(&query, kSecMatchLimit, kSecMatchLimitOne);
    }
    let mut found = std::ptr::null();
    // SAFETY: query is a live CFDictionary; found is a valid out-pointer.
    let status = unsafe { SecItemCopyMatching(query.as_object().cast(), &mut found) };
    if status == -25300 {
        return Ok(None);
    }
    if status != 0 {
        return Err(Failure::Status(status));
    }
    let found = OwnedCF(found);
    // SAFETY: a successful Copy result owns a live CF object; inspect
    // its type before using CFData-specific getters.
    if found.0.is_null() || unsafe { CFGetTypeID(found.0) != CFDataGetTypeID() } {
        return Err(Failure::Data);
    }
    // SAFETY: the verified CFData remains owned through byte conversion.
    let length = unsafe { CFDataGetLength(found.0) };
    let length = usize::try_from(length).ok().filter(|length| *length <= LIMIT).ok_or(Failure::Data)?;
    // SAFETY: CFData exposes length initialized bytes while owned.
    let pointer = unsafe { CFDataGetBytePtr(found.0) };
    let bytes = if length == 0 {
        &[][..]
    } else {
        if pointer.is_null() {
            return Err(Failure::Data);
        }
        // SAFETY: the verified, owned CFData keeps these non-null bytes
        // initialized for the checked nonzero length throughout this borrow.
        unsafe { std::slice::from_raw_parts(pointer, length) }
    };
    Ok(Some(bytes.to_vec()))
}
fn keychain_store(service: &str, slot: &str, value: &CredentialValue) -> Result<(), Failure> {
    keychain_store_bytes(service, slot, value.expose().as_bytes())
}
pub(super) fn keychain_store_bytes(service: &str, slot: &str, bytes: &[u8]) -> Result<(), Failure> {
    if bytes.len() > KEYCHAIN_DATA_LIMIT {
        return Err(Failure::Data);
    }
    let query = query(service, slot)?;
    // SAFETY: CFDataCreate copies this initialized UTF-8 byte slice.
    let data = OwnedCF(unsafe { CFDataCreate(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize) });
    if data.0.is_null() {
        return Err(Failure::Data);
    }
    let attributes = ClassRef::get(c"NSMutableDictionary").map_err(|_| Failure::Data)?;
    // SAFETY: Foundation returns a live +0 dictionary, retained for the update.
    let raw: *mut Object = unsafe { send(attributes.as_object(), sel!(c"dictionary"), ()) };
    // SAFETY: raw is that live autoreleased dictionary or nil; retain
    // establishes this function's owner before the autorelease pool drains.
    let attributes = unsafe { Id::retain(raw) }.ok_or(Failure::Data)?;
    // SAFETY: the retained mutable dictionary, singleton key and owned
    // CFData all remain live; NSDictionary retains its inserted value.
    unsafe {
        set(&attributes, kSecValueData, data.0);
    }
    // SAFETY: both dictionaries own live CF-compatible attributes.
    let mut status = unsafe { SecItemUpdate(query.as_object().cast(), attributes.as_object().cast()) };
    // Only a missing item is added.
    if status == -25300 {
        // SAFETY: the mutable query and exported CF singleton keys/values
        // are live; it retains the owned data and accessibility attribute.
        unsafe {
            set(&query, kSecValueData, data.0);
            set(&query, kSecAttrAccessible, kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly);
        }
        // SAFETY: query owns all inserted CF-compatible attributes;
        // a null result pointer requests no returned item to release.
        status = unsafe { SecItemAdd(query.as_object().cast(), std::ptr::null_mut()) };
    }
    if status == 0 { Ok(()) } else { Err(Failure::Status(status)) }
}
fn keychain_clear(service: &str, slot: &str) -> Result<(), Failure> {
    let query = query(service, slot)?;
    // SAFETY: the live dictionary scopes deletion to this service/account.
    let status = unsafe { SecItemDelete(query.as_object().cast()) };
    if status == 0 || status == -25300 { Ok(()) } else { Err(Failure::Status(status)) }
}
