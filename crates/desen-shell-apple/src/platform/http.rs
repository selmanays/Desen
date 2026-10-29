//! NSURLSession transport for unary and streaming HTTP, image bytes and file downloads.
//! Foundation does network I/O; delegates never borrow the view/session.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::{CStr, c_void};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use desen_frame::{
    Header, HttpBody, HttpMethod, HttpRequest, HttpStream, NetworkFailure, Response, ResponsePart,
};

use super::ffi::{self, BOOL, Object};
use super::foundation::NSString;
use super::objc::{
    ClassBuilder, ClassRef, Encode, Error, Id, Message, Method, Sel, bool_of, ivar_offset, method, nil,
    object_type, protocol_method_types, sel, send, send_super, strip_offsets, to_bool,
};

mod acceptance;
mod cookies;
mod websocket;

object_type!(NSURLSession, NSURLSessionTask, DesenHttpDelegate);
const RESPONSE_LIMIT: usize = 16 * 1024 * 1024;
const STATE_IVAR: &CStr = c"desenHttpState";
static DELEGATE: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();
type Obj = *mut Object;

#[derive(Debug)]
struct InFlight {
    request: u64,
    deadline: Option<Instant>,
    headed: bool,
    bytes: usize,
    download: bool,
}
impl InFlight {
    fn expired(&self, now: Instant) -> bool {
        self.deadline.is_some_and(|deadline| now >= deadline)
    }
    fn accept_chunk(&mut self, length: usize) -> bool {
        self.bytes = self.bytes.saturating_add(length);
        self.headed && self.bytes <= RESPONSE_LIMIT
    }
}
#[derive(Debug)]
pub enum DownloadPart {
    Progress(f64),
    File(PathBuf),
    Error(NetworkFailure),
}
#[derive(Debug)]
pub struct DownloadReply {
    pub request: u64,
    pub part: DownloadPart,
}
#[derive(Debug, Clone)]
struct TaskTicket {
    task: usize,
    request: u64,
    generation: Arc<()>,
}

#[derive(Debug)]
struct Pause {
    ticket: TaskTicket,
    state: PauseState,
}
#[derive(Debug, Clone, Copy)]
enum PauseState {
    AwaitingSuspend { consumed: bool },
    Suspended,
}

struct BodyOffer {
    ticket: TaskTicket,
    generation: Arc<()>,
    plan: super::multipart::Plan,
    failed: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct Replies {
    active: BTreeMap<usize, InFlight>,
    generations: BTreeMap<usize, Arc<()>>,
    messages: VecDeque<Response>,
    downloads: VecDeque<DownloadReply>,
    closed: bool,
    // Retained by delegate reply ownership through final callback/close.
    cookie_jar: Option<Arc<cookies::Jar>>,
    cookie_tasks: BTreeSet<usize>,
    cookie_gates: BTreeMap<usize, acceptance::Pending>,
    retired_cookie_gates: Vec<acceptance::Pending>,
    /// Foundation task ids whose HTTP body is an SSE or NDJSON stream.
    streams: BTreeSet<usize>,
    images: BTreeSet<usize>,
    sockets: BTreeSet<usize>,
    socket_initial: BTreeMap<usize, Vec<u8>>,
    socket_reads: BTreeMap<usize, Arc<()>>,
    socket_ready: BTreeSet<usize>,
    /// At most one unread NSData delivery per stream. The delegate
    /// suspends that task; take() resumes it only after draining delivery.
    paused: BTreeMap<usize, Pause>,
    body_plans: BTreeMap<usize, super::multipart::Plan>,
    body_generations: BTreeMap<usize, Arc<()>>,
    body_streams: BTreeMap<usize, Vec<super::multipart::Upload>>,
    retired_streams: Vec<super::multipart::Upload>,
}
impl Replies {
    fn ticket(&mut self, task: usize) -> Option<TaskTicket> {
        let request = self.active.get(&task)?.request;
        let generation = self.generations.entry(task).or_insert_with(|| Arc::new(())).clone();
        Some(TaskTicket { task, request, generation })
    }
    fn matches(&self, ticket: &TaskTicket) -> bool {
        self.active.get(&ticket.task).is_some_and(|active| active.request == ticket.request)
            && self
                .generations
                .get(&ticket.task)
                .is_some_and(|generation| Arc::ptr_eq(generation, &ticket.generation))
    }

    fn begin_pause(&mut self, task: usize) -> Option<TaskTicket> {
        if self.paused.contains_key(&task) {
            return None;
        }
        let ticket = self.ticket(task)?;
        self.paused.insert(
            task,
            Pause { ticket: ticket.clone(), state: PauseState::AwaitingSuspend { consumed: false } },
        );
        Some(ticket)
    }
    /// Consumption can acknowledge bytes before suspend returns, but
    /// cannot physically resume that task before its suspend acknowledgement.
    fn consume_paused(&mut self) -> Vec<TaskTicket> {
        let tasks = self.paused.keys().copied().collect::<Vec<_>>();
        let mut resume = Vec::new();
        for task in tasks {
            let suspended = match self.paused.get_mut(&task) {
                Some(Pause { state: PauseState::AwaitingSuspend { consumed }, .. }) => {
                    *consumed = true;
                    false
                }
                Some(Pause { state: PauseState::Suspended, .. }) => true,
                None => false,
            };
            if suspended
                && let Some(pause) = self.paused.remove(&task)
                && self.matches(&pause.ticket)
            {
                resume.push(pause.ticket);
            }
        }
        resume
    }
    fn suspended(&mut self, ticket: &TaskTicket) -> bool {
        if !self.matches(ticket) {
            return false;
        }
        let Some(pause) = self.paused.get_mut(&ticket.task) else { return false };
        if !Arc::ptr_eq(&pause.ticket.generation, &ticket.generation) {
            return false;
        }
        match pause.state {
            PauseState::AwaitingSuspend { consumed: true } => {
                self.paused.remove(&ticket.task);
                true
            }
            PauseState::AwaitingSuspend { consumed: false } => {
                pause.state = PauseState::Suspended;
                false
            }
            PauseState::Suspended => false,
        }
    }
    fn matches_body(&self, ticket: &TaskTicket, generation: &Arc<()>) -> bool {
        self.matches(ticket)
            && self.body_generations.get(&ticket.task).is_some_and(|current| Arc::ptr_eq(current, generation))
    }
    fn retire_socket(&mut self, task: usize) {
        self.sockets.remove(&task);
        self.socket_initial.remove(&task);
        self.socket_reads.remove(&task);
        self.socket_ready.remove(&task);
    }
    fn retire_body(&mut self, task: usize) {
        self.body_generations.remove(&task);
        self.body_plans.remove(&task);
        if let Some(streams) = self.body_streams.remove(&task) {
            self.retired_streams.extend(streams);
        }
    }
    fn body_failed(&mut self, ticket: &TaskTicket, generation: &Arc<()>) {
        if !self.matches_body(ticket, generation) {
            return;
        }
        self.messages.retain(|response| response.request != ticket.request);
        self.terminal(ticket.task, ResponsePart::Error { reason: NetworkFailure::Network });
    }
    fn retire_cookie_gate(&mut self, task: usize) {
        if let Some(gate) = self.cookie_gates.remove(&task) {
            self.retired_cookie_gates.push(gate);
        }
    }
    fn terminal(&mut self, task: usize, part: ResponsePart) {
        self.retire_cookie_gate(task);
        self.cookie_tasks.remove(&task);
        if let Some(active) = self.active.remove(&task) {
            self.generations.remove(&task);
            self.retire_socket(task);
            self.retire_body(task);
            self.streams.remove(&task);
            self.images.remove(&task);
            self.paused.remove(&task);
            if active.download {
                let reason = match part {
                    ResponsePart::Error { reason } => reason,
                    _ => NetworkFailure::Network,
                };
                self.downloads
                    .push_back(DownloadReply { request: active.request, part: DownloadPart::Error(reason) });
            } else {
                self.messages.push_back(Response { request: active.request, part });
            }
        }
    }
    fn cancel(&mut self, request: u64) {
        let tasks = self
            .active
            .iter()
            .filter_map(|(task, active)| (active.request == request).then_some(*task))
            .collect::<Vec<_>>();
        for task in tasks {
            self.retire_cookie_gate(task);
            self.cookie_tasks.remove(&task);
            self.retire_socket(task);
            self.generations.remove(&task);
            self.paused.remove(&task);
            self.streams.remove(&task);
            self.images.remove(&task);
            self.retire_body(task);
        }
        self.active.retain(|_, active| active.request != request);
        self.messages.retain(|message| message.request != request);
        self.downloads.retain(|reply| {
            if reply.request != request {
                return true;
            }
            if let DownloadPart::File(path) = &reply.part {
                let _ = std::fs::remove_file(path);
            }
            false
        });
    }
    fn expire(&mut self, now: Instant) -> Vec<u64> {
        let expired: Vec<_> = self
            .active
            .iter()
            .filter(|(_, active)| !active.download && !active.headed && active.expired(now))
            .map(|(task, active)| (*task, active.request))
            .collect();
        for (task, _) in &expired {
            self.terminal(*task, ResponsePart::Error { reason: NetworkFailure::Timeout });
        }
        expired.into_iter().map(|(_, request)| request).collect()
    }
}

/// One package's in-flight tasks and private cookie/session state.
#[derive(Default)]
pub struct HttpClient {
    session: Option<Id<NSURLSession>>,
    delegate: Option<Id<DesenHttpDelegate>>,
    shared: Arc<Mutex<Replies>>,
    tasks: BTreeMap<u64, Id<NSURLSessionTask>>,
    credentials: Option<super::credentials::Store>,
    owner: Option<super::credentials::Namespace>,
    credential_errors: Vec<super::credentials::Failure>,
    deferred: BTreeMap<u64, Deferred>,
    cookie_deferred: BTreeMap<u64, CookieDeferred>,
    cookie_errors: Vec<Error>,
    authorized: BTreeMap<u64, Vec<super::credentials::Revision>>,
}
enum Start {
    Started,
    WaitCookies,
}
struct CookieDeferred {
    request: HttpRequest,
    body: Option<super::multipart::Plan>,
    deadline: Instant,
}
struct Deferred {
    request: HttpRequest,
    deadline: Instant,
    body: Option<super::multipart::Plan>,
    ticket: Arc<std::sync::atomic::AtomicBool>,
}

/// Closes the client in `cell` for good, calling Foundation once the
/// borrow has ended. False while the cell is borrowed: then nothing is
/// closed, and the caller reports that as a failure.
pub fn close_cell(cell: &RefCell<HttpClient>) -> bool {
    let Ok(mut client) = cell.try_borrow_mut() else { return false };
    let closing = client.close();
    drop(client);
    drop(closing);
    true
}

/// What a closed client still holds in Foundation: its session, delegate
/// and tasks. Dropped with no borrow of the client and no lock held, it
/// invalidates the session, which cancels the tasks, and releases them all.
#[must_use = "drop it once no borrow of the client is held"]
pub struct Closing {
    session: Option<Id<NSURLSession>>,
    _delegate: Option<Id<DesenHttpDelegate>>,
    _tasks: BTreeMap<u64, Id<NSURLSessionTask>>,
    _streams: Vec<super::multipart::Upload>,
    _cookie_gates: Vec<acceptance::Pending>,
}

impl Drop for Closing {
    fn drop(&mut self) {
        if let Some(session) = &self.session {
            // SAFETY: invalidates this session and cancels its tasks. Delegate
            // owns its Arc until Foundation releases it; it never calls the view.
            unsafe {
                send::<_, ()>(session.as_object(), sel!(c"invalidateAndCancel"), ());
            }
        }
    }
}

impl HttpClient {
    /// Cookie and credential configuration belongs to one actual app
    /// owner. Publish it only after construction succeeds, before a session
    /// can start; clear/store rotate values without reconfiguring ownership.
    fn check_owner(&self, namespace: &super::credentials::Namespace) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        if self.session.is_some()
            || !self.tasks.is_empty()
            || !self.deferred.is_empty()
            || !self.cookie_deferred.is_empty()
        {
            return Err(Error::Nil("HTTP owner cannot change after session creation"));
        }
        if self.owner.as_ref().is_some_and(|owner| owner != namespace) {
            return Err(Error::Nil("cookie and credential owners must be the same app"));
        }
        Ok(())
    }
    pub fn configure_credentials(&mut self, namespace: super::credentials::Namespace) -> Result<(), Error> {
        self.check_owner(&namespace)?;
        let store = super::credentials::Store::new(namespace.clone())
            .map_err(|_| Error::Unavailable("native credential worker"))?;
        self.credentials = Some(store);
        self.owner = Some(namespace);
        Ok(())
    }
    /// Sets the actual app owner before a session or request can start.
    /// Overlapping clients/relaunches share that owner's jar; another app
    /// root has a different private store. No credential backend is read.
    pub fn configure_cookies(&mut self, root: &std::path::Path) -> Result<(), Error> {
        let owner = super::credentials::Namespace::for_data_root(root)
            .map_err(|_| Error::Unavailable("native cookie owner"))?;
        self.check_owner(&owner)?;
        let jar = cookies::Jar::for_root(root)?;
        self.shared.lock().map_err(|_| Error::Unavailable("native cookie owner"))?.cookie_jar = Some(jar);
        self.owner = Some(owner);
        Ok(())
    }
    pub fn configure_credential_backend(
        &mut self,
        namespace: super::credentials::Namespace,
        backend: Box<dyn super::credentials::Backend>,
    ) -> Result<(), Error> {
        self.check_owner(&namespace)?;
        let store = super::credentials::Store::with_backend(namespace.clone(), backend)
            .map_err(|_| Error::Unavailable("native credential worker"))?;
        self.credentials = Some(store);
        self.owner = Some(namespace);
        Ok(())
    }
    /// Ends the client for good, once: no reply is kept or delivered, a
    /// queued downloaded file is removed, a late Foundation callback finds
    /// it closed, and nothing starts again. What Foundation still holds is
    /// returned, to be dropped once no borrow of the client is held.
    #[must_use = "drop it once no borrow of the client is held"]
    pub fn close(&mut self) -> Closing {
        for (_, deferred) in std::mem::take(&mut self.deferred) {
            deferred.ticket.store(true, std::sync::atomic::Ordering::Release);
        }
        self.cookie_deferred.clear();
        self.cookie_errors.clear();
        self.authorized.clear();
        self.credentials.take();
        self.credential_errors.clear();
        let mut streams = Vec::new();
        let mut cookie_gates = Vec::new();
        if let Ok(mut shared) = self.shared.lock() {
            shared.closed = true;
            cookie_gates.extend(std::mem::take(&mut shared.cookie_gates).into_values());
            cookie_gates.append(&mut shared.retired_cookie_gates);
            shared.cookie_tasks.clear();
            shared.body_plans.clear();
            shared.body_generations.clear();
            let held = std::mem::take(&mut shared.body_streams);
            streams.extend(held.into_values().flatten());
            streams.append(&mut shared.retired_streams);
            shared.active.clear();
            shared.generations.clear();
            shared.streams.clear();
            shared.sockets.clear();
            shared.socket_initial.clear();
            shared.socket_reads.clear();
            shared.socket_ready.clear();
            shared.paused.clear();
            shared.messages.clear();
            for reply in shared.downloads.drain(..) {
                if let DownloadPart::File(path) = reply.part {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        Closing {
            session: self.session.take(),
            _delegate: self.delegate.take(),
            _tasks: std::mem::take(&mut self.tasks),
            _streams: streams,
            _cookie_gates: cookie_gates,
        }
    }
    /// Whether the client was closed (or its replies can no longer be read).
    fn closed(&self) -> bool {
        self.shared.lock().map_or(true, |shared| shared.closed)
    }
    /// Starts `request`. A request that cannot start is answered with a
    /// network error, and the error is returned for the shell to report; a
    /// closed client answers nothing and starts nothing.
    pub fn send(&mut self, mut request: HttpRequest) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        let prepared = match request.body.take() {
            Some(HttpBody::Multipart(parts)) => {
                match super::multipart::Plan::new(parts, &desen_shell_native::files::Files::new()) {
                    Ok(plan) => Some(plan),
                    Err(error) => {
                        self.reject(request.id);
                        return Err(error);
                    }
                }
            }
            body => {
                request.body = body;
                None
            }
        };
        self.send_prepared(request, prepared)
    }
    /// A host resolves file references before entering Foundation; no
    /// Files RefCell borrow is kept across an Objective-C send.
    pub fn send_prepared(
        &mut self,
        request: HttpRequest,
        body: Option<super::multipart::Plan>,
    ) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        let id = request.id;
        self.cancel(id);
        let deadline = Instant::now() + Duration::from_millis(u64::from(request.timeout));
        if request.cookies {
            let readiness = self
                .shared
                .lock()
                .map_err(|_| Error::Unavailable("native cookie owner"))?
                .cookie_jar
                .as_ref()
                .ok_or(Error::Unavailable("native cookie owner"))
                .and_then(|jar| jar.prepare());
            match readiness {
                Ok(false) => {
                    self.cookie_deferred.insert(id, CookieDeferred { request, body, deadline });
                    return Ok(());
                }
                Err(error) => {
                    self.reject(id);
                    return Err(error);
                }
                Ok(true) => {}
            }
        }
        self.send_ready(request, body, deadline)
    }
    fn send_ready(
        &mut self,
        request: HttpRequest,
        body: Option<super::multipart::Plan>,
        deadline: Instant,
    ) -> Result<(), Error> {
        let id = request.id;
        if Instant::now() >= deadline {
            self.cancel(id);
            if let Ok(mut shared) = self.shared.lock() {
                shared.messages.push_back(Response {
                    request: id,
                    part: ResponsePart::Error { reason: NetworkFailure::Timeout },
                });
            }
            return Ok(());
        }
        if !request.credentials.is_empty() && request.stream != Some(HttpStream::WebSocket) {
            let ticket = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let result = self
                .credentials
                .as_ref()
                .ok_or(super::credentials::Failure::Namespace)
                .and_then(|store| store.prepare(id, request.credentials.clone(), ticket.clone()));
            if let Err(error) = result {
                self.credential_errors.push(error);
                self.reject(id);
                return Err(Error::Unavailable("native credential preparation"));
            }
            self.deferred.insert(id, Deferred { request, body, ticket, deadline });
            return Ok(());
        }
        match self.start(&request, false, body.as_ref(), Some(deadline), false) {
            Ok(Start::Started) => Ok(()),
            Ok(Start::WaitCookies) => {
                self.cookie_deferred.insert(id, CookieDeferred { request, body, deadline });
                Ok(())
            }
            Err(error) => {
                self.reject(id);
                Err(error)
            }
        }
    }
    pub fn reject(&mut self, id: u64) {
        if self.closed() {
            return;
        }
        self.cancel(id);
        if let Ok(mut shared) = self.shared.lock() {
            shared.messages.push_back(Response {
                request: id,
                part: ResponsePart::Error { reason: NetworkFailure::Network },
            });
        }
    }
    pub fn store_credential(
        &mut self,
        slot: String,
        value: desen_frame::CredentialValue,
        persist: bool,
    ) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        let result = self
            .credentials
            .as_ref()
            .ok_or(super::credentials::Failure::Namespace)
            .and_then(|store| store.store(slot, value, persist));
        if let Err(error) = result {
            self.credential_errors.push(error);
            return Err(Error::Unavailable("native credential store"));
        }
        self.revoke_credentials();
        Ok(())
    }
    pub fn clear_credentials(&mut self, slots: &[String]) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        let result = self
            .credentials
            .as_ref()
            .ok_or(super::credentials::Failure::Namespace)
            .and_then(|store| store.clear(slots));
        if let Err(error) = result {
            self.credential_errors.push(error);
            return Err(Error::Unavailable("native credential clear"));
        }
        self.revoke_credentials();
        Ok(())
    }
    pub fn take_cookie_errors(&mut self) -> Vec<Error> {
        std::mem::take(&mut self.cookie_errors)
    }
    fn poll_cookies(&mut self) {
        if self.cookie_deferred.is_empty() {
            return;
        }
        let readiness =
            self.shared.lock().map_err(|_| Error::Unavailable("native cookie owner")).and_then(|shared| {
                shared
                    .cookie_jar
                    .as_ref()
                    .ok_or(Error::Unavailable("native cookie owner"))
                    .and_then(|jar| jar.ready())
            });
        let now = Instant::now();
        for (id, mut pending) in std::mem::take(&mut self.cookie_deferred) {
            if now >= pending.deadline {
                self.cancel(id);
                if let Ok(mut shared) = self.shared.lock() {
                    shared.messages.push_back(Response {
                        request: id,
                        part: ResponsePart::Error { reason: NetworkFailure::Timeout },
                    });
                }
                continue;
            }
            match &readiness {
                Ok(false) => {
                    self.cookie_deferred.insert(id, pending);
                }
                Err(error) => {
                    self.cookie_errors.push(error.clone());
                    self.reject(id);
                }
                Ok(true) => {
                    // Keep cold-load time inside the request's original
                    // deadline rather than granting a fresh timeout.
                    let remaining = pending.deadline.saturating_duration_since(now).as_millis();
                    pending.request.timeout = u32::try_from(remaining).unwrap_or(u32::MAX);
                    if let Err(error) = self.send_ready(pending.request, pending.body, pending.deadline) {
                        self.cookie_errors.push(error);
                        self.reject(id);
                    }
                }
            }
        }
    }
    pub fn take_credential_errors(&mut self) -> Vec<super::credentials::Failure> {
        std::mem::take(&mut self.credential_errors)
    }
    fn revoke_credentials(&mut self) {
        let rejected = self
            .authorized
            .iter()
            .filter_map(|(request, revisions)| {
                (!self.credentials.as_ref().is_some_and(|store| store.current(revisions))).then_some(*request)
            })
            .collect::<Vec<_>>();
        for request in rejected {
            self.reject(request);
        }
    }
    fn poll_credentials(&mut self) {
        self.revoke_credentials();
        let replies = self.credentials.as_ref().map_or_else(Vec::new, |store| store.take());
        for reply in replies {
            match reply {
                super::credentials::Reply::Failure(error) => self.credential_errors.push(error),
                super::credentials::Reply::Prepared(prepared) => {
                    let current = self
                        .deferred
                        .get(&prepared.request)
                        .is_some_and(|pending| Arc::ptr_eq(&pending.ticket, &prepared.ticket));
                    if !current || prepared.ticket.load(std::sync::atomic::Ordering::Acquire) {
                        continue;
                    }
                    let Some(mut pending) = self.deferred.remove(&prepared.request) else {
                        continue;
                    };
                    let valid =
                        self.credentials.as_ref().is_some_and(|store| store.current(&prepared.revisions));
                    match prepared.headers {
                        Ok(headers) if valid => {
                            pending.request.headers.extend(headers);
                            pending.request.credentials.clear();
                            if self.send_ready(pending.request, pending.body, pending.deadline).is_ok() {
                                self.authorized.insert(prepared.request, prepared.revisions);
                            } else {
                                self.reject(prepared.request);
                            }
                        }
                        Err(error) => {
                            self.credential_errors.push(error);
                            self.reject(prepared.request);
                        }
                        _ => self.reject(prepared.request),
                    }
                    pending.ticket.store(true, std::sync::atomic::Ordering::Release);
                }
            }
        }
    }
    /// A credential-free download. Foundation streams to disk; its file
    /// bypasses the core's bounded unary-response buffers. A download that
    /// cannot start is answered with a network error; a closed client
    /// answers nothing, starts nothing and says so.
    pub fn download(&mut self, id: u64, url: String) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        self.cancel(id);
        let request = HttpRequest {
            id,
            method: HttpMethod::Get,
            url,
            headers: Vec::new(),
            body: None,
            credentials: Vec::new(),
            cookies: false,
            timeout: 0,
            stream: None,
        };
        if !matches!(self.start(&request, true, None, None, false), Ok(Start::Started))
            && let Ok(mut shared) = self.shared.lock()
        {
            shared
                .downloads
                .push_back(DownloadReply { request: id, part: DownloadPart::Error(NetworkFailure::Network) });
        }
        Ok(())
    }
    /// Image bytes use the same retained native task and bounded response owner.
    pub fn send_image(&mut self, id: u64, url: String) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        self.cancel(id);
        let request = HttpRequest {
            id,
            method: HttpMethod::Get,
            url,
            headers: Vec::new(),
            body: None,
            credentials: Vec::new(),
            cookies: false,
            timeout: 0,
            stream: None,
        };
        match self.start(&request, false, None, None, true) {
            Ok(Start::Started) => Ok(()),
            Ok(Start::WaitCookies) => unreachable!("image requests have no cookie owner"),
            Err(error) => {
                self.reject(id);
                Err(error)
            }
        }
    }
    fn start(
        &mut self,
        request: &HttpRequest,
        download: bool,
        body: Option<&super::multipart::Plan>,
        deadline: Option<Instant>,
        image: bool,
    ) -> Result<Start, Error> {
        let socket = request.stream == Some(HttpStream::WebSocket);
        if socket {
            if download
                || body.is_some()
                || request.method != HttpMethod::Get
                || matches!(request.body, Some(HttpBody::Multipart(_)))
            {
                return Err(Error::Nil("a WebSocket uses GET and one JSON initial message"));
            }
            ClassRef::get(c"NSURLSessionWebSocketTask")?;
        }
        if body.is_some() && request.body.is_some() {
            return Err(Error::Nil("a request cannot have two HTTP bodies"));
        }
        if !socket && !request.credentials.is_empty() {
            return Err(Error::Nil("native HTTP credential slots are unavailable; no secret was sent"));
        }
        if matches!(&request.body, Some(HttpBody::Bytes(bytes)) if bytes.len() > RESPONSE_LIMIT) {
            return Err(Error::Nil("HTTP body exceeds the response limit"));
        }
        self.ensure_session()?;
        let url = if image {
            checked_image_url(&request.url)?
        } else if socket {
            websocket_url(&request.url)?
        } else {
            checked_url(&request.url)?
        };
        let request_cls = ClassRef::get(c"NSMutableURLRequest")?;
        // SAFETY: requestWithURL returns a live autoreleased NSMutableURLRequest.
        let raw: Obj = unsafe { send(request_cls.as_object(), sel!(c"requestWithURL:"), (url.as_object(),)) };
        // SAFETY: raw is nil or a live +0 request.
        let configured = unsafe { Id::<Object>::retain(raw) }.ok_or(Error::Nil("NSMutableURLRequest"))?;
        let method = NSString::new(match request.method {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
        })?;
        // SAFETY: these Foundation setters have respectively NSString, double,
        // BOOL and NSUInteger arguments. Our own deadline applies until Head.
        unsafe {
            send::<_, ()>(configured.as_object(), sel!(c"setHTTPMethod:"), (method.as_object(),));
            send::<_, ()>(configured.as_object(), sel!(c"setTimeoutInterval:"), (f64::INFINITY,));
            send::<_, ()>(configured.as_object(), sel!(c"setHTTPShouldHandleCookies:"), (to_bool(false),));
            send::<_, ()>(configured.as_object(), sel!(c"setCachePolicy:"), (1usize,));
        }
        for header in request.headers.iter().filter(|_| !socket) {
            let name = NSString::new(&header.name)?;
            let value = NSString::new(&header.value)?;
            // SAFETY: addValue:forHTTPHeaderField: copies two NSStrings.
            unsafe {
                send::<_, ()>(
                    configured.as_object(),
                    sel!(c"addValue:forHTTPHeaderField:"),
                    (value.as_object(), name.as_object()),
                );
            }
        }
        if request.cookies {
            let jar = self
                .shared
                .lock()
                .map_err(|_| Error::Unavailable("native cookie owner"))?
                .cookie_jar
                .clone()
                .ok_or(Error::Unavailable("native cookie owner"))?;
            if !jar.apply_request(configured.as_object())? {
                return Ok(Start::WaitCookies);
            }
        }
        if let Some(HttpBody::Bytes(bytes)) = &request.body
            && !socket
        {
            let data_cls = ClassRef::get(c"NSData")?;
            // SAFETY: NSData copies bytes.len() bytes before returning +0.
            let data: Obj = unsafe {
                send(
                    data_cls.as_object(),
                    sel!(c"dataWithBytes:length:"),
                    (bytes.as_ptr().cast::<c_void>(), bytes.len()),
                )
            };
            // SAFETY: setHTTPBody: retains the NSData, which is live in this pool.
            unsafe {
                send::<_, ()>(configured.as_object(), sel!(c"setHTTPBody:"), (data,));
            }
        }
        if let Some(body) = body {
            let content_type = NSString::new(body.content_type())?;
            let length = NSString::new(&body.length().to_string())?;
            let content_type_name = NSString::new("Content-Type")?;
            let length_name = NSString::new("Content-Length")?;
            // SAFETY: setters copy the real multipart metadata. Foundation
            // asks needNewBodyStream for initial and replacement streams.
            unsafe {
                send::<_, ()>(
                    configured.as_object(),
                    sel!(c"setValue:forHTTPHeaderField:"),
                    (content_type.as_object(), content_type_name.as_object()),
                );
                send::<_, ()>(
                    configured.as_object(),
                    sel!(c"setValue:forHTTPHeaderField:"),
                    (length.as_object(), length_name.as_object()),
                );
            }
        }
        let Some(session) = &self.session else {
            return Err(Error::Nil("NSURLSession"));
        };
        let selector = if socket {
            sel!(c"webSocketTaskWithRequest:")
        } else if download {
            sel!(c"downloadTaskWithRequest:")
        } else if body.is_some() {
            sel!(c"uploadTaskWithStreamedRequest:")
        } else {
            sel!(c"dataTaskWithRequest:")
        };
        // SAFETY: dataTaskWithRequest/downloadTaskWithRequest return a live
        // autoreleased task of this session for the configured NSURLRequest.
        let raw: Obj = unsafe { send(session.as_object(), selector, (configured.as_object(),)) };
        // SAFETY: raw is nil or a live task, retained for cancellation.
        let task = unsafe { Id::<NSURLSessionTask>::retain(raw.cast()) }
            .ok_or(Error::Nil("NSURLSessionDataTask"))?;
        // SAFETY: taskIdentifier is NSUInteger.
        let task_id: usize = unsafe { send(task.as_object(), sel!(c"taskIdentifier"), ()) };
        if socket {
            // SAFETY: this is the actual NSURLSessionWebSocketTask. The
            // platform bounds the complete logical message before callback.
            unsafe {
                send::<_, ()>(task.as_object(), sel!(c"setMaximumMessageSize:"), (RESPONSE_LIMIT as isize,));
            }
        }
        if let Ok(mut shared) = self.shared.lock() {
            if request.cookies {
                shared.cookie_tasks.insert(task_id);
            }
            if matches!(request.stream, Some(HttpStream::Sse | HttpStream::Ndjson)) {
                shared.streams.insert(task_id);
            }
            if let Some(body) = body {
                shared.body_plans.insert(task_id, body.clone());
            }
            if socket {
                shared.sockets.insert(task_id);
                if let Some(HttpBody::Bytes(bytes)) = &request.body {
                    shared.socket_initial.insert(task_id, bytes.clone());
                }
            }
            if image {
                shared.images.insert(task_id);
            }
            shared.generations.insert(task_id, Arc::new(()));
            shared.active.insert(
                task_id,
                InFlight { request: request.id, deadline, headed: false, bytes: 0, download },
            );
        }
        self.tasks.insert(request.id, task.clone());
        // SAFETY: resume starts the suspended data task, doing I/O off-thread.
        unsafe {
            send::<_, ()>(task.as_object(), sel!(c"resume"), ());
        }
        Ok(Start::Started)
    }
    fn ensure_session(&mut self) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        if self.session.is_some() {
            return Ok(());
        }
        let (class, offset) = delegate_class()?;
        // SAFETY: +new returns a +1 delegate with a zero-initialized pointer ivar.
        let raw: Obj = unsafe { send(class.as_object(), sel!(c"new"), ()) };
        // SAFETY: nil or owned +1.
        let delegate =
            unsafe { Id::<DesenHttpDelegate>::from_owned(raw.cast()) }.ok_or(Error::Nil("HTTP delegate"))?;
        let pointer = Box::into_raw(Box::new(self.shared.clone()));
        // SAFETY: registered ivar has pointer layout/alignment; the delegate owns
        // this Box until dealloc, including any callbacks after client drop.
        unsafe {
            raw.byte_offset(offset).cast::<*mut Arc<Mutex<Replies>>>().write(pointer);
        }
        let cookie_jar =
            self.shared.lock().map_err(|_| Error::Unavailable("native cookie owner"))?.cookie_jar.clone();
        let config_cls = ClassRef::get(c"NSURLSessionConfiguration")?;
        let session_cls = ClassRef::get(c"NSURLSession")?;
        // SAFETY: getters return live autoreleased Foundation objects; setters
        // take doubles or objects. Only an explicit app owner can replace
        // its private ephemeral cookie storage.
        let configuration: Obj = unsafe {
            let configuration = send(config_cls.as_object(), sel!(c"ephemeralSessionConfiguration"), ());
            if let Some(jar) = &cookie_jar {
                send::<_, ()>(configuration, sel!(c"setHTTPCookieStorage:"), (jar.object(),));
            }
            send::<_, ()>(configuration, sel!(c"setHTTPShouldSetCookies:"), (to_bool(false),));
            send::<_, ()>(configuration, sel!(c"setURLCache:"), (nil(),));
            send::<_, ()>(configuration, sel!(c"setURLCredentialStorage:"), (nil(),));
            send::<_, ()>(configuration, sel!(c"setTimeoutIntervalForRequest:"), (f64::INFINITY,));
            send::<_, ()>(configuration, sel!(c"setTimeoutIntervalForResource:"), (f64::INFINITY,));
            configuration
        };
        // SAFETY: sessionWithConfiguration:delegate:delegateQueue: retains its
        // configuration/delegate. nil queue selects Foundation's serial queue.
        let raw: Obj = unsafe {
            send(
                session_cls.as_object(),
                sel!(c"sessionWithConfiguration:delegate:delegateQueue:"),
                (configuration, delegate.as_object(), nil()),
            )
        };
        // SAFETY: raw is a live +0 NSURLSession or nil.
        self.session = unsafe { Id::<NSURLSession>::retain(raw.cast()) };
        if self.session.is_none() {
            return Err(Error::Nil("NSURLSession"));
        }
        self.delegate = Some(delegate);
        Ok(())
    }
    pub fn cancel(&mut self, request: u64) {
        self.cookie_deferred.remove(&request);
        if let Some(deferred) = self.deferred.remove(&request) {
            deferred.ticket.store(true, std::sync::atomic::Ordering::Release);
        }
        self.authorized.remove(&request);
        if let Ok(mut shared) = self.shared.lock() {
            shared.cancel(request);
        }
        let retired = self
            .shared
            .lock()
            .map(|mut shared| std::mem::take(&mut shared.retired_streams))
            .unwrap_or_default();
        if let Some(task) = self.tasks.remove(&request) {
            // SAFETY: cancel is a no-argument NSURLSessionTask method.
            unsafe {
                send::<_, ()>(task.as_object(), sel!(c"cancel"), ());
            }
        }
        drop(retired);
        let gates = self
            .shared
            .lock()
            .map(|mut shared| std::mem::take(&mut shared.retired_cookie_gates))
            .unwrap_or_default();
        drop(gates);
    }
    pub fn pending(&self) -> bool {
        if !self.deferred.is_empty()
            || !self.cookie_deferred.is_empty()
            || !self.cookie_errors.is_empty()
            || !self.credential_errors.is_empty()
            || self.credentials.as_ref().is_some_and(|store| store.pending())
        {
            return true;
        }
        self.shared.lock().is_ok_and(|shared| {
            !shared.active.is_empty()
                || !shared.cookie_gates.is_empty()
                || !shared.retired_cookie_gates.is_empty()
                || !shared.messages.is_empty()
                || !shared.downloads.is_empty()
        })
    }
    pub fn take(&mut self) -> Vec<Response> {
        self.poll_cookies();
        self.poll_credentials();
        acceptance::pump(self);
        let (expired, messages, resume, sockets, retired) = self
            .shared
            .lock()
            .map(|mut shared| {
                let expired = shared.expire(Instant::now());
                let messages = shared.messages.drain(..).collect::<Vec<_>>();
                let resume = shared.consume_paused();
                let ready = std::mem::take(&mut shared.socket_ready);
                let sockets = ready.into_iter().filter_map(|task| shared.ticket(task)).collect::<Vec<_>>();
                let retired = std::mem::take(&mut shared.retired_streams);
                (expired, messages, resume, sockets, retired)
            })
            .unwrap_or_default();
        drop(retired);
        for request in expired {
            if let Some(task) = self.tasks.remove(&request) {
                // SAFETY: this retained task belongs to this client.
                unsafe {
                    send::<_, ()>(task.as_object(), sel!(c"cancel"), ());
                }
            }
        }
        for ticket in resume {
            if let Some(task) = self.tasks.get(&ticket.request) {
                // The mutable client borrow keeps this mapping fixed. A
                // native task id and actual lifetime ticket both must match.
                let native = task_id(task.as_object());
                let current =
                    native == ticket.task && self.shared.lock().is_ok_and(|shared| shared.matches(&ticket));
                if current {
                    // SAFETY: this retained task's matching suspend was
                    // acknowledged before consume_paused returned its ticket.
                    unsafe {
                        send::<_, ()>(task.as_object(), sel!(c"resume"), ());
                    }
                }
            }
        }
        for ticket in sockets {
            if let Some(task) = self.tasks.get(&ticket.request) {
                let current = task_id(task.as_object()) == ticket.task
                    && self.shared.lock().is_ok_and(|state| state.matches(&ticket));
                if current {
                    websocket::receive(self.shared.clone(), task.clone());
                }
            }
        }
        for response in &messages {
            if matches!(response.part, ResponsePart::End | ResponsePart::Error { .. }) {
                self.authorized.remove(&response.request);
                if let Some(task) = self.tasks.remove(&response.request)
                    && matches!(response.part, ResponsePart::Error { .. })
                {
                    // SAFETY: an upload producer or transport can fail
                    // before Foundation reports its own completion.
                    unsafe {
                        send::<_, ()>(task.as_object(), sel!(c"cancel"), ());
                    }
                }
            }
        }
        messages
    }
    pub fn take_downloads(&mut self) -> Vec<DownloadReply> {
        let replies = self
            .shared
            .lock()
            .map(|mut shared| shared.downloads.drain(..).collect::<Vec<_>>())
            .unwrap_or_default();
        for reply in &replies {
            if !matches!(reply.part, DownloadPart::Progress(_)) {
                self.tasks.remove(&reply.request);
            }
        }
        replies
    }
}
impl Drop for HttpClient {
    fn drop(&mut self) {
        drop(self.close());
    }
}

/// A started request as Foundation holds it, for the development checks.
#[cfg(feature = "native-tests")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Started {
    pub request: u64,
    /// Its answer is still waited for.
    pub active: bool,
    /// Its task's `NSURLSessionTaskState`: 0 is running.
    pub state: isize,
    /// The bytes its task received.
    pub received: i64,
}

#[cfg(feature = "native-tests")]
impl HttpClient {
    /// Every started request's task; Foundation is asked with no lock held.
    pub fn started(&self) -> Vec<Started> {
        let active: Vec<u64> =
            self.shared.lock().map(|s| s.active.values().map(|a| a.request).collect()).unwrap_or_default();
        self.tasks
            .iter()
            .map(|(&request, task)| {
                // SAFETY: `-state` returns NSInteger and
                // `-countOfBytesReceived` int64_t, on a live task.
                let (state, received) = unsafe {
                    (
                        send(task.as_object(), sel!(c"state"), ()),
                        send(task.as_object(), sel!(c"countOfBytesReceived"), ()),
                    )
                };
                Started { request, active: active.contains(&request), state, received }
            })
            .collect()
    }

    /// The session's delegate, which Foundation releases once an
    /// invalidated session has sent its last message: for a weak mark.
    pub fn delegate(&self) -> Option<*mut Object> {
        self.delegate.as_ref().map(|d| d.as_object())
    }
}

pub fn downloadable_url(source: &str) -> bool {
    checked_url(source).is_ok()
}

fn checked_url(source: &str) -> Result<Id<Object>, Error> {
    let url_cls = ClassRef::get(c"NSURL")?;
    let string = NSString::new(source)?;
    // SAFETY: URLWithString: returns a +0 NSURL or nil.
    let raw: Obj = unsafe { send(url_cls.as_object(), sel!(c"URLWithString:"), (string.as_object(),)) };
    // SAFETY: nil or a live NSURL.
    let url = unsafe { Id::<Object>::retain(raw) }.ok_or(Error::Nil("HTTP URL"))?;
    let property = |selector| {
        // SAFETY: NSURL's scheme/host/user/password getters return NSString/nil.
        unsafe { NSString::retained(send::<_, Obj>(url.as_object(), selector, ())) }
            .map(|s| s.to_string_lossy())
    };
    let scheme = property(sel!(c"scheme")).map(|scheme| scheme.to_ascii_lowercase());
    let host = property(sel!(c"host")).map(|host| host.to_ascii_lowercase());
    let local = matches!(host.as_deref(), Some("localhost" | "127.0.0.1" | "::1" | "[::1]"));
    if !(scheme.as_deref() == Some("https") || scheme.as_deref() == Some("http") && local)
        || host.as_ref().is_none_or(String::is_empty)
        || property(sel!(c"user")).is_some()
        || property(sel!(c"password")).is_some()
    {
        return Err(Error::Nil("HTTP requires HTTPS or loopback, without embedded credentials"));
    }
    Ok(url)
}

fn checked_image_url(source: &str) -> Result<Id<Object>, Error> {
    let url = checked_url(source)?;
    // SAFETY: NSURL.scheme returns a live NSString or nil.
    let scheme = unsafe { NSString::retained(send::<_, Obj>(url.as_object(), sel!(c"scheme"), ())) };
    if !scheme.is_some_and(|scheme| scheme.to_string_lossy().eq_ignore_ascii_case("https")) {
        return Err(Error::Nil("remote media requires HTTPS"));
    }
    Ok(url)
}

fn websocket_url(source: &str) -> Result<Id<Object>, Error> {
    // Validate the real HTTP binding URL before its protocol scheme changes.
    let _validated = checked_url(source)?;
    let colon = source.find(':').ok_or(Error::Nil("WebSocket URL scheme"))?;
    let scheme = if source[..colon].eq_ignore_ascii_case("https") { "wss" } else { "ws" };
    let value = NSString::new(&format!("{scheme}{}", &source[colon..]))?;
    let class = ClassRef::get(c"NSURL")?;
    // SAFETY: URLWithString returns a live +0 URL or nil.
    let raw: Obj = unsafe { send(class.as_object(), sel!(c"URLWithString:"), (value.as_object(),)) };
    // SAFETY: retain the live +0 URL returned above.
    unsafe { Id::<Object>::retain(raw) }.ok_or(Error::Nil("WebSocket URL"))
}

/// Clang's Apple block ABI header; the Foundation completion block remains
/// live for the duration of the delegate callback and is invoked once there.
#[repr(C)]
struct Block<T> {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: T,
}
#[derive(Clone, Copy)]
#[repr(transparent)]
struct Completion(*const c_void);
// SAFETY: Foundation uses the Objective-C block pointer encoding @?.
unsafe impl Encode for Completion {
    const ENCODING: &'static str = "@?";
}

fn delegate_class() -> Result<(ClassRef, isize), Error> {
    DELEGATE.get_or_init(register).clone()
}

/// Checks the delegate class every session gets against Foundation's
/// protocols: it adopts them, and each method has the encoding its
/// protocol declares. SDK protocol references live with this Foundation
/// bridge, independently of incidental AppKit/UIKit protocol references.
pub fn check_delegate() -> Result<(), String> {
    let (class, _) = delegate_class().map_err(|error| error.to_string())?;
    const PROTOCOLS: [&CStr; 4] = [
        c"NSURLSessionDataDelegate",
        c"NSURLSessionTaskDelegate",
        c"NSURLSessionDownloadDelegate",
        c"NSURLSessionWebSocketDelegate",
    ];
    if let Some(missing) = PROTOCOLS.iter().find(|protocol| !class.conforms_to(protocol)) {
        return Err(format!("the delegate does not adopt {missing:?}"));
    }
    for method in methods().into_iter().filter(|method| method.sel != c"dealloc") {
        let expected = PROTOCOLS
            .iter()
            .flat_map(|protocol| [(protocol, false), (protocol, true)])
            .find_map(|(protocol, required)| protocol_method_types(protocol, method.sel, required))
            .ok_or_else(|| format!("no protocol declares {:?}", method.sel))?;
        if method.types != strip_offsets(&expected) {
            return Err(format!("{:?} is {} where its protocol has {expected}", method.sel, method.types));
        }
    }
    Ok(())
}

fn methods() -> Vec<Method> {
    vec![
        method(c"dealloc", dealloc as extern "C" fn(Obj, Sel)),
        method(
            c"URLSession:webSocketTask:didOpenWithProtocol:",
            socket_open as extern "C" fn(Obj, Sel, Obj, Obj, Obj),
        ),
        method(
            c"URLSession:webSocketTask:didCloseWithCode:reason:",
            socket_closed as extern "C" fn(Obj, Sel, Obj, Obj, isize, Obj),
        ),
        method(
            c"URLSession:dataTask:didReceiveResponse:completionHandler:",
            head as extern "C" fn(Obj, Sel, Obj, Obj, Obj, Completion),
        ),
        method(c"URLSession:dataTask:didReceiveData:", chunk as extern "C" fn(Obj, Sel, Obj, Obj, Obj)),
        method(
            c"URLSession:downloadTask:didWriteData:totalBytesWritten:totalBytesExpectedToWrite:",
            download_progress as extern "C" fn(Obj, Sel, Obj, Obj, i64, i64, i64),
        ),
        method(
            c"URLSession:downloadTask:didFinishDownloadingToURL:",
            download_finished as extern "C" fn(Obj, Sel, Obj, Obj, Obj),
        ),
        method(
            c"URLSession:task:needNewBodyStream:",
            need_body_stream as extern "C" fn(Obj, Sel, Obj, Obj, Completion),
        ),
        method(
            c"URLSession:task:didSendBodyData:totalBytesSent:totalBytesExpectedToSend:",
            upload_progress as extern "C" fn(Obj, Sel, Obj, Obj, i64, i64, i64),
        ),
        method(c"URLSession:task:didCompleteWithError:", complete as extern "C" fn(Obj, Sel, Obj, Obj, Obj)),
        method(
            c"URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:",
            redirect as extern "C" fn(Obj, Sel, Obj, Obj, Obj, Obj, Completion),
        ),
        method(
            c"URLSession:task:didReceiveChallenge:completionHandler:",
            challenge as extern "C" fn(Obj, Sel, Obj, Obj, Obj, Completion),
        ),
    ]
}
fn register() -> Result<(ClassRef, isize), Error> {
    // SAFETY: these owner-built C getters return only Foundation SDK protocol
    // objects with image lifetime. Calling them anchors the actual metadata.
    let protocols = unsafe {
        [
            (c"NSURLSessionDataDelegate", ffi::desen_url_session_data_protocol()),
            (c"NSURLSessionDownloadDelegate", ffi::desen_url_session_download_protocol()),
            (c"NSURLSessionWebSocketDelegate", ffi::desen_url_session_websocket_protocol()),
        ]
    };
    for (name, protocol) in protocols {
        if protocol.is_null() {
            return Err(Error::MissingProtocol(name));
        }
    }
    let mut builder = ClassBuilder::new(c"DesenHttpDelegate", ClassRef::get(c"NSObject")?)?;
    builder.add_ivar::<*mut c_void>(STATE_IVAR)?;
    // DataDelegate inherits TaskDelegate; adding its parent again is rejected
    // by class_addProtocol because the class already conforms to it.
    builder.add_protocol(c"NSURLSessionDataDelegate")?;
    // The compiled SDK references above provide real protocol metadata even
    // when no incidental UI-framework image referred to these delegates.
    builder.add_protocol(c"NSURLSessionDownloadDelegate")?;
    builder.add_protocol(c"NSURLSessionWebSocketDelegate")?;
    for method in methods() {
        // SAFETY: IMP signatures match Foundation's delegate declarations;
        // runtime protocol encodings are checked by the test below.
        unsafe {
            builder.add_method(&method)?;
        }
    }
    let class = builder.register();
    Ok((class, ivar_offset(class, STATE_IVAR)?))
}
fn shared(this: Obj) -> Option<Arc<Mutex<Replies>>> {
    let (_, offset) = delegate_class().ok()?;
    // SAFETY: callbacks run only while the delegate is live. Its pointer ivar
    // is initialized before the session gets it and freed only in dealloc.
    let raw = unsafe { this.byte_offset(offset).cast::<*mut Arc<Mutex<Replies>>>().read() };
    if raw.is_null() {
        None
    } else {
        // SAFETY: live owned Box of Arc; cloning retains it through this call.
        Some(unsafe { (*raw).clone() })
    }
}
fn task_id(task: Obj) -> usize {
    // SAFETY: the delegate receives a live NSURLSessionTask.
    unsafe { send(task, sel!(c"taskIdentifier"), ()) }
}
extern "C" fn dealloc(this: Obj, _: Sel) {
    if let Ok((_, offset)) = delegate_class() {
        // SAFETY: delegate owns exactly one Box; dealloc runs once and no
        // callbacks can access this object afterwards.
        let raw = unsafe { this.byte_offset(offset).cast::<*mut Arc<Mutex<Replies>>>().read() };
        if !raw.is_null() {
            // SAFETY: restores the unique Box allocated by ensure_session.
            unsafe {
                drop(Box::from_raw(raw));
            }
        }
    }
    if let Ok(parent) = ClassRef::get(c"NSObject") {
        // SAFETY: continuing deallocation once in the superclass.
        unsafe {
            send_super::<_, ()>(this, parent, sel!(c"dealloc"), ());
        }
    }
}
extern "C" fn socket_open(this: Obj, _: Sel, _: Obj, task: Obj, _: Obj) {
    let Some(state) = shared(this) else { return };
    let native = task_id(task);
    // SAFETY: Foundation supplies a live opened WebSocket task; response
    // and its headers are read before acquiring the Rust reply mutex.
    let response: Obj = unsafe { send(task, sel!(c"response"), ()) };
    if acceptance::socket_open(this, task, response) {
        return;
    }
    let header = response_head(response, false);
    let opened = {
        let Ok(mut replies) = state.lock() else { return };
        if replies.closed || !replies.sockets.contains(&native) {
            return;
        }
        if replies.active.get(&native).is_some_and(|active| active.expired(Instant::now())) {
            replies.terminal(native, ResponsePart::Error { reason: NetworkFailure::Timeout });
            return;
        }
        let Some((status, headers)) = header.filter(|(status, _)| *status == 101) else {
            replies.terminal(native, ResponsePart::Error { reason: NetworkFailure::Network });
            return;
        };
        let Some(ticket) = replies.ticket(native) else { return };
        if let Some(active) = replies.active.get_mut(&native) {
            active.headed = true;
        }
        replies
            .messages
            .push_back(Response { request: ticket.request, part: ResponsePart::Head { status, headers } });
        let initial = replies.socket_initial.remove(&native);
        (ticket, initial)
    };
    // SAFETY: retain the callback's real live task for asynchronous blocks.
    let Some(task) = (unsafe { Id::<NSURLSessionTask>::retain(task.cast()) }) else { return };
    if let Some(initial) = opened.1
        && websocket::send_initial(state.clone(), task.clone(), opened.0.clone(), initial).is_err()
    {
        if let Ok(mut replies) = state.lock()
            && replies.matches(&opened.0)
        {
            replies.terminal(native, ResponsePart::Error { reason: NetworkFailure::Network });
        }
        return;
    }
    websocket::receive(state, task);
}
extern "C" fn socket_closed(this: Obj, _: Sel, _: Obj, task: Obj, code: isize, _: Obj) {
    let Some(state) = shared(this) else { return };
    let native = task_id(task);
    if let Ok(mut replies) = state.lock()
        && !replies.closed
        && replies.sockets.contains(&native)
    {
        let normal = code == 1000 && replies.active.get(&native).is_some_and(|active| active.headed);
        replies.terminal(
            native,
            if normal { ResponsePart::End } else { ResponsePart::Error { reason: NetworkFailure::Network } },
        );
    }
}

extern "C" fn head(this: Obj, _: Sel, _: Obj, task: Obj, response: Obj, completion: Completion) {
    if acceptance::head(this, task, response, completion) {
        return;
    }
    let mut accepted = false;
    if let Some(shared) = shared(this)
        && let Ok(mut shared) = shared.lock()
    {
        let id = task_id(task);
        if shared.active.get(&id).is_some_and(|active| active.expired(Instant::now())) {
            shared.terminal(id, ResponsePart::Error { reason: NetworkFailure::Timeout });
        } else if !shared.closed && shared.active.contains_key(&id) {
            match response_head(response, !shared.streams.contains(&id) && !shared.images.contains(&id)) {
                Some((status, headers)) => {
                    if let Some(active) = shared.active.get_mut(&id) {
                        active.headed = true;
                        let request = active.request;
                        shared
                            .messages
                            .push_back(Response { request, part: ResponsePart::Head { status, headers } });
                        accepted = true;
                    }
                }
                None => shared.terminal(id, ResponsePart::Error { reason: NetworkFailure::Network }),
            }
        }
    }
    // SAFETY: Foundation provided this non-null completion block with a
    // NSUInteger NSURLSessionResponseDisposition argument; invoke exactly once.
    unsafe {
        let block = completion.0.cast::<Block<extern "C" fn(*const c_void, usize)>>();
        ((*block).invoke)(completion.0, usize::from(accepted));
    }
}
fn response_head(response: Obj, bounded_body: bool) -> Option<(u16, Vec<Header>)> {
    let class = ClassRef::get(c"NSHTTPURLResponse").ok()?;
    // SAFETY: response is live; isKindOfClass takes Class and returns BOOL.
    if !bool_of(unsafe { send::<_, BOOL>(response, sel!(c"isKindOfClass:"), (class.as_ptr(),)) }) {
        return None;
    }
    // SAFETY: verified NSHTTPURLResponse getter signatures.
    let (status, length, fields): (isize, i64, Obj) = unsafe {
        (
            send(response, sel!(c"statusCode"), ()),
            send(response, sel!(c"expectedContentLength"), ()),
            send(response, sel!(c"allHeaderFields"), ()),
        )
    };
    if bounded_body && length > RESPONSE_LIMIT as i64 {
        return None;
    }
    // SAFETY: NSDictionary allKeys returns NSArray, whose count/index getters
    // are used within its live autorelease pool with indices less than count.
    let keys: Obj = unsafe { send(fields, sel!(c"allKeys"), ()) };
    // SAFETY: keys is the live NSArray just returned by NSDictionary.
    let count: usize = unsafe { send(keys, sel!(c"count"), ()) };
    let mut headers = Vec::with_capacity(count.min(1024));
    let mut bytes = 0usize;
    for index in 0..count {
        // SAFETY: keys are NSStrings in the HTTP header dictionary. Values are
        // converted by description to NSString, both retained for conversion.
        let (name, value) = unsafe {
            let name: Obj = send(keys, sel!(c"objectAtIndex:"), (index,));
            let value: Obj = send(fields, sel!(c"objectForKey:"), (name,));
            (NSString::retained(name)?, NSString::retained(send::<_, Obj>(value, sel!(c"description"), ()))?)
        };
        let header = Header { name: name.to_string_lossy(), value: value.to_string_lossy() };
        bytes = bytes.checked_add(header.name.len() + header.value.len())?;
        if bytes > RESPONSE_LIMIT {
            return None;
        }
        // Native cookie storage consumes the original NSHTTPURLResponse;
        // cookie values, including HttpOnly ones, never enter frame/core.
        if header.name.eq_ignore_ascii_case("set-cookie") || header.name.eq_ignore_ascii_case("set-cookie2") {
            continue;
        }
        headers.push(header);
    }
    Some((u16::try_from(status).ok()?, headers))
}
extern "C" fn chunk(this: Obj, _: Sel, _: Obj, task: Obj, data: Obj) {
    let Some(state) = shared(this) else { return };
    let Ok(mut shared) = state.lock() else { return };
    let id = task_id(task);
    if shared.closed || !shared.active.contains_key(&id) {
        return;
    }
    // SAFETY: didReceiveData supplies a live NSData, whose getters expose
    // its bytes for the duration of this callback.
    let length: usize = unsafe { send(data, sel!(c"length"), ()) };
    let streaming = shared.streams.contains(&id);
    let image = shared.images.contains(&id);
    let Some(active) = shared.active.get_mut(&id) else { return };
    let remaining = RESPONSE_LIMIT.saturating_sub(active.bytes);
    let overflow = image && active.headed && length > remaining;
    let accepted =
        if streaming { active.headed && length <= RESPONSE_LIMIT } else { active.accept_chunk(length) };
    // Core observes the actual byte that crosses its response bound; no
    // unbounded NSData copy is needed to report the real limit failure.
    let forward = if accepted {
        length
    } else if overflow {
        length.min(remaining + 1)
    } else {
        0
    };
    if accepted || forward != 0 {
        let bytes = if forward == 0 {
            Vec::new()
        } else {
            // SAFETY: NSData owns at least forward initialized bytes.
            let pointer: *const c_void = unsafe { send(data, sel!(c"bytes"), ()) };
            // SAFETY: forward is positive and bounded by this live NSData length; its bytes remain initialized and
            // borrowed only until this owned Vec copy completes.
            unsafe { std::slice::from_raw_parts(pointer.cast::<u8>(), forward) }.to_vec()
        };
        if let Some(active) = shared.active.get(&id) {
            let request = active.request;
            shared.messages.push_back(Response { request, part: ResponsePart::Chunk { bytes } });
        }
    }
    if !accepted {
        shared.terminal(id, ResponsePart::Error { reason: NetworkFailure::Network });
        drop(shared);
        // SAFETY: cancel the real callback task after releasing the mutex.
        unsafe {
            send::<_, ()>(task, sel!(c"cancel"), ());
        }
        return;
    }
    let ticket = if streaming || image { shared.begin_pause(id) } else { None };
    drop(shared);
    if let Some(ticket) = ticket {
        // SAFETY: the callback owns a live Foundation task throughout
        // this call. No reply mutex is held across a Foundation message.
        unsafe {
            send::<_, ()>(task, sel!(c"suspend"), ());
        }
        let Some(state) = self::shared(this) else { return };
        let resume = state.lock().is_ok_and(|mut shared| shared.suspended(&ticket));
        if resume {
            // SAFETY: consumption raced ahead of suspend; this is the
            // exact callback task, after its matching acknowledgement.
            unsafe {
                send::<_, ()>(task, sel!(c"resume"), ());
            }
        }
    }
}
extern "C" fn download_progress(this: Obj, _: Sel, _: Obj, task: Obj, _: i64, written: i64, expected: i64) {
    let Some(shared) = shared(this) else { return };
    let Ok(mut shared) = shared.lock() else { return };
    let id = task_id(task);
    if shared.closed {
        return;
    }
    let Some(active) = shared.active.get_mut(&id).filter(|active| active.download) else { return };
    active.headed = true;
    if written < 0 || expected <= 0 {
        return;
    }
    let request = active.request;
    let progress = (written as f64 / expected as f64).clamp(0.0, 1.0);
    shared
        .downloads
        .retain(|reply| reply.request != request || !matches!(reply.part, DownloadPart::Progress(_)));
    shared.downloads.push_back(DownloadReply { request, part: DownloadPart::Progress(progress) });
}
extern "C" fn download_finished(this: Obj, _: Sel, _: Obj, task: Obj, location: Obj) {
    let Some(shared) = shared(this) else { return };
    let id = task_id(task);
    let live = shared
        .lock()
        .is_ok_and(|shared| !shared.closed && shared.active.get(&id).is_some_and(|active| active.download));
    if !live {
        return;
    }
    // SAFETY: Foundation supplies a download task and a live file NSURL; the
    // response status and path getters have their Foundation signatures.
    let (status, path) = unsafe {
        let response: Obj = send(task, sel!(c"response"), ());
        let status: isize = send(response, sel!(c"statusCode"), ());
        let path = NSString::retained(send::<_, Obj>(location, sel!(c"path"), ()))
            .map(|path| PathBuf::from(path.to_string_lossy()));
        (status, path)
    };
    let retained = path.and_then(|path| {
        if !(200..300).contains(&status) {
            return None;
        }
        let file = path.file_name()?.to_string_lossy();
        let retained = path.with_file_name(format!("{file}.desen-{}-{id}", std::process::id()));
        // Foundation removes its file after this callback. Move it beside that
        // file before returning; the save worker copies to the granted folder.
        std::fs::rename(path, &retained).ok()?;
        Some(retained)
    });
    if let Ok(mut shared) = shared.lock() {
        if let Some(path) = retained {
            if !shared.closed
                && let Some(active) = shared.active.remove(&id)
            {
                shared
                    .downloads
                    .push_back(DownloadReply { request: active.request, part: DownloadPart::File(path) });
            } else {
                let _ = std::fs::remove_file(path);
            }
        } else {
            shared.terminal(id, ResponsePart::Error { reason: NetworkFailure::Network });
        }
    } else if let Some(path) = retained {
        let _ = std::fs::remove_file(path);
    }
}
fn body_offer(state: Arc<Mutex<Replies>>, task: usize) -> Option<BodyOffer> {
    let (ticket, generation, plan, retired) = {
        let mut shared = state.lock().ok()?;
        if shared.closed {
            return None;
        }
        let ticket = shared.ticket(task)?;
        let plan = shared.body_plans.get(&task)?.clone();
        // Body replay is a new producer lifetime inside the same native
        // task lifetime. Invalidate the old failure/acceptance capability
        // before its pipe can close or its worker can report an error.
        let generation = Arc::new(());
        shared.body_generations.insert(task, generation.clone());
        let retired = shared.body_streams.remove(&task);
        (ticket, generation, plan, retired)
    };
    // CFReadStreamClose can unblock the old producer and invoke its
    // failure channel. Never close a pipe while holding the reply mutex.
    // Upload::drop marks cancellation first and never joins its worker.
    drop(retired);
    let captured = ticket.clone();
    let captured_generation = generation.clone();
    let failed = Arc::new(move || {
        if let Ok(mut state) = state.lock()
            && !state.closed
        {
            state.body_failed(&captured, &captured_generation);
        }
    });
    Some(BodyOffer { ticket, generation, plan, failed })
}

extern "C" fn need_body_stream(this: Obj, _: Sel, _: Obj, task: Obj, completion: Completion) {
    let state = shared(this);
    let id = task_id(task);
    let offer = state.as_ref().and_then(|state| body_offer(state.clone(), id));
    let mut input = None;
    if let (Some(state), Some(offer)) = (state, offer) {
        match offer.plan.start(offer.failed.clone()) {
            Ok(upload) => {
                // SAFETY: retain the live body stream locally across the
                // completion even if the UI concurrently retires its owner.
                input = unsafe { Id::<Object>::retain(upload.input()) };
                let mut upload = Some(upload);
                let accepted = state.lock().is_ok_and(|mut state| {
                    if state.closed || !state.matches_body(&offer.ticket, &offer.generation) {
                        return false;
                    }
                    if let Some(upload) = upload.take() {
                        state.body_streams.entry(id).or_default().push(upload);
                    }
                    true
                });
                if !accepted {
                    input = None;
                }
                drop(upload);
            }
            Err(_) => (offer.failed)(),
        }
    }
    // SAFETY: Foundation supplied void (^)(NSInputStream *). It retains
    // the accepted stream before returning; nil means no body available.
    unsafe {
        let block = completion.0.cast::<Block<extern "C" fn(*const c_void, Obj)>>();
        ((*block).invoke)(completion.0, input.as_ref().map_or(nil(), Id::as_ptr));
    }
}
extern "C" fn upload_progress(this: Obj, _: Sel, _: Obj, task: Obj, _: i64, written: i64, expected: i64) {
    if written < 0 || expected <= 0 {
        return;
    }
    let Some(state) = shared(this) else {
        return;
    };
    let Ok(mut state) = state.lock() else {
        return;
    };
    if state.closed {
        return;
    }
    let Some(active) = state.active.get(&task_id(task)) else {
        return;
    };
    let request = active.request;
    let value = (written as f64 / expected as f64).clamp(0.0, 1.0);
    state.messages.retain(|message| {
        message.request != request || !matches!(message.part, ResponsePart::Progress { .. })
    });
    state.messages.push_back(Response { request, part: ResponsePart::Progress { value } });
}

extern "C" fn complete(this: Obj, _: Sel, _: Obj, task: Obj, error: Obj) {
    let Some(shared) = shared(this) else { return };
    let native = task_id(task);
    let (socket, headed) = shared
        .lock()
        .map(|replies| {
            (
                replies.sockets.contains(&native),
                replies.active.get(&native).is_some_and(|active| active.headed),
            )
        })
        .unwrap_or_default();
    let part = if socket {
        // SAFETY: actual Foundation WebSocket task getter, outside reply lock.
        let code: isize = unsafe { send(task, sel!(c"closeCode"), ()) };
        if code == 1000 && headed {
            ResponsePart::End
        } else {
            ResponsePart::Error { reason: NetworkFailure::Network }
        }
    } else if error.is_null() {
        ResponsePart::End
    } else {
        // SAFETY: non-null Foundation NSError code getter.
        let code: isize = unsafe { send(error, sel!(c"code"), ()) };
        ResponsePart::Error {
            reason: if code == -1001 && !headed { NetworkFailure::Timeout } else { NetworkFailure::Network },
        }
    };
    let part = if !headed && matches!(part, ResponsePart::End) {
        ResponsePart::Error { reason: NetworkFailure::Network }
    } else {
        part
    };
    // Failed pre-head HTTP handshakes can contain cookies too. An already
    // accepted Head carries its own receipt; End does not parse it again.
    if !headed && acceptance::terminal(this, task, part.clone()) {
        return;
    }
    if let Ok(mut replies) = shared.lock()
        && !replies.closed
    {
        replies.terminal(native, part);
    }
}
fn same_origin(task: Obj, request: Obj) -> bool {
    // SAFETY: Foundation supplies live task/request objects; URL, scheme, host
    // and port are their declared object getters. NSNumber unsignedIntegerValue
    // is used only for non-null ports.
    unsafe {
        let original: Obj = send(task, sel!(c"originalRequest"), ());
        let left: Obj = send(original, sel!(c"URL"), ());
        let right: Obj = send(request, sel!(c"URL"), ());
        let origin = |url: Obj| -> Option<(String, String, usize)> {
            let scheme = NSString::retained(send::<_, Obj>(url, sel!(c"scheme"), ()))?
                .to_string_lossy()
                .to_ascii_lowercase();
            let scheme = match scheme.as_str() {
                "wss" => "https".to_string(),
                "ws" => "http".to_string(),
                _ => scheme,
            };
            let host = NSString::retained(send::<_, Obj>(url, sel!(c"host"), ()))?.to_string_lossy();
            let port: Obj = send(url, sel!(c"port"), ());
            let port = if port.is_null() {
                if scheme == "https" { 443 } else { 80 }
            } else {
                send(port, sel!(c"unsignedIntegerValue"), ())
            };
            Some((scheme, host.to_ascii_lowercase(), port))
        };
        let source = origin(left);
        source.is_some() && source == origin(right)
    }
}
extern "C" fn redirect(
    this: Obj,
    _: Sel,
    _: Obj,
    task: Obj,
    response: Obj,
    request: Obj,
    completion: Completion,
) {
    if acceptance::redirect(this, task, response, request, completion) {
        return;
    }
    let live = shared(this).is_some_and(|shared| {
        shared.lock().is_ok_and(|shared| {
            !shared.closed
                && shared
                    .active
                    .get(&task_id(task))
                    .is_some_and(|active| !active.download && !shared.images.contains(&task_id(task)))
        })
    });
    let allowed = live && same_origin(task, request);
    // Binding requests keep redirects inside their explicit origin. Downloads
    // reject redirects, so no redirected request can add cookies or a referrer.
    if !allowed
        && let Some(shared) = shared(this)
        && let Ok(mut shared) = shared.lock()
    {
        shared.terminal(task_id(task), ResponsePart::Error { reason: NetworkFailure::Network });
    }
    // SAFETY: Foundation redirect completion takes nullable NSURLRequest and
    // retains the accepted request before this callback returns.
    unsafe {
        let block = completion.0.cast::<Block<extern "C" fn(*const c_void, Obj)>>();
        ((*block).invoke)(completion.0, if allowed { request } else { nil() });
    }
}

extern "C" fn challenge(_: Obj, _: Sel, _: Obj, _: Obj, challenge: Obj, completion: Completion) {
    // SAFETY: challenge.protectionSpace.authenticationMethod are NSString getters.
    let method = unsafe {
        let space: Obj = send(challenge, sel!(c"protectionSpace"), ());
        NSString::retained(send::<_, Obj>(space, sel!(c"authenticationMethod"), ()))
    }
    .map(|value| value.to_string_lossy());
    let disposition =
        if method.as_deref() == Some("NSURLAuthenticationMethodServerTrust") { 1usize } else { 2usize };
    // SAFETY: Foundation authentication completion takes disposition and
    // nullable NSURLCredential. Default trust handling preserves native TLS.
    unsafe {
        let block = completion.0.cast::<Block<extern "C" fn(*const c_void, usize, Obj)>>();
        ((*block).invoke)(completion.0, disposition, nil());
    }
}

#[cfg(test)]
mod tests {
    use super::super::objc::autoreleasepool;
    use super::*;

    #[test]
    fn only_head_wait_expires_and_cancel_removes_queued_and_late_replies() {
        let now = Instant::now();
        let mut replies = Replies::default();
        replies.active.insert(
            1,
            InFlight { request: 10, deadline: Some(now), headed: false, bytes: 0, download: false },
        );
        replies.active.insert(
            2,
            InFlight { request: 20, deadline: Some(now), headed: true, bytes: 0, download: false },
        );
        assert_eq!(replies.expire(now), [10]);
        assert!(replies.active.contains_key(&2), "a response body has no deadline");
        replies.cancel(10);
        replies.terminal(1, ResponsePart::End);
        assert!(replies.messages.is_empty(), "cancelled request has no late terminal message");
        replies.terminal(2, ResponsePart::End);
        assert_eq!(replies.messages.len(), 1);
    }
    #[test]
    fn response_byte_budget_counts_all_chunks_and_rejects_before_head() {
        let mut active =
            InFlight { request: 1, deadline: Some(Instant::now()), headed: false, bytes: 0, download: false };
        assert!(!active.accept_chunk(1));
        active.headed = true;
        assert!(active.accept_chunk(RESPONSE_LIMIT - 1));
        assert!(!active.accept_chunk(1), "separately small chunks cannot exceed the total byte budget");
        assert!(!active.accept_chunk(usize::MAX), "byte counting cannot wrap around");
    }
    #[test]
    fn downloads_follow_the_transport_policy_and_cancellation_releases_retained_files() {
        autoreleasepool(|| {
            for url in [
                "http://example.com/file",
                "http://localhost.evil/file",
                "http://127.0.0.1.evil/file",
                "file:///tmp/file",
                "https://user@example.com/file",
                "http://user@127.0.0.1/file",
                "http://@127.0.0.1/file",
            ] {
                assert!(!downloadable_url(url));
            }
            for url in [
                "https://example.com/file.zip",
                "http://127.0.0.1:8000/file",
                "http://localhost:8000/file",
                "http://[::1]:8000/file",
            ] {
                assert!(downloadable_url(url));
            }
        });
        let path = std::env::temp_dir().join(format!("desen-cancel-download-{}", std::process::id()));
        std::fs::write(&path, b"bytes").unwrap();
        let mut replies = Replies::default();
        replies.downloads.push_back(DownloadReply { request: 7, part: DownloadPart::File(path.clone()) });
        replies.cancel(7);
        assert!(replies.downloads.is_empty());
        assert!(!path.exists());
    }
    #[test]
    #[ignore = "requires the existing port-8000 server and DESEN_HTTP_TEST_URL"]
    fn native_http_reads_the_existing_local_server_off_thread() {
        let url = std::env::var("DESEN_HTTP_TEST_URL").expect("the existing server URL");
        autoreleasepool(|| {
            let mut client = HttpClient::default();
            let _ = client.send(HttpRequest {
                id: 900,
                method: HttpMethod::Get,
                url,
                headers: Vec::new(),
                body: None,
                credentials: Vec::new(),
                cookies: false,
                stream: None,
                timeout: 2000,
            });
            let until = Instant::now() + Duration::from_secs(5);
            let mut responses = Vec::new();
            while client.pending() && Instant::now() < until {
                responses.extend(client.take());
                std::thread::sleep(Duration::from_millis(5));
            }
            responses.extend(client.take());
            assert!(
                responses
                    .iter()
                    .any(|response| matches!(response.part, ResponsePart::Head { status: 200, .. })),
                "{responses:?}"
            );
            assert!(
                responses.iter().any(
                    |response| matches!(&response.part, ResponsePart::Chunk { bytes } if !bytes.is_empty())
                ),
                "{responses:?}"
            );
            assert!(responses.iter().any(|response| response.part == ResponsePart::End), "{responses:?}");
            assert!(!client.pending());
        });
    }

    #[test]
    fn a_closed_client_keeps_nothing_and_starts_nothing() {
        let path = std::env::temp_dir().join(format!("desen-closed-download-{}", std::process::id()));
        std::fs::write(&path, b"bytes").unwrap();
        let mut client = HttpClient::default();
        {
            let mut shared = client.shared.lock().unwrap();
            shared.messages.push_back(Response { request: 1, part: ResponsePart::End });
            shared.downloads.push_back(DownloadReply { request: 2, part: DownloadPart::File(path.clone()) });
            shared.active.insert(
                3,
                InFlight {
                    request: 3,
                    deadline: Some(Instant::now()),
                    headed: true,
                    bytes: 0,
                    download: false,
                },
            );
        }
        drop(client.close());
        assert!(!client.pending(), "no reply, download or task is kept");
        assert!(client.take().is_empty() && client.take_downloads().is_empty());
        assert!(!path.exists(), "a queued downloaded file is removed");
        autoreleasepool(|| {
            let request = HttpRequest {
                id: 4,
                method: HttpMethod::Get,
                url: "http://127.0.0.1:8000/closed".into(),
                headers: Vec::new(),
                body: None,
                credentials: Vec::new(),
                cookies: false,
                stream: None,
                timeout: 0,
            };
            assert!(matches!(client.send(request), Err(Error::Closed(_))));
            assert!(matches!(client.download(5, "https://example.com/file".into()), Err(Error::Closed(_))));
            assert!(matches!(client.ensure_session(), Err(Error::Closed(_))));
        });
        assert!(client.session.is_none() && client.tasks.is_empty(), "nothing started again");
        assert!(!client.pending(), "a refused request queues no error reply");
        drop(client.close());
        assert!(client.shared.lock().unwrap().closed, "a second close keeps it closed");
    }

    #[test]
    fn urls_use_native_https_and_only_loopback_plain_http() {
        autoreleasepool(|| {
            assert!(checked_url("https://example.com/path").is_ok());
            assert!(checked_url("http://127.0.0.1:8000/path").is_ok());
            assert!(checked_url("http://example.com/path").is_err());
            assert!(checked_url("https://user:secret@example.com/path").is_err());
        });
    }
    #[test]
    fn native_http_stream_request_starts_and_cancel_drops_every_queued_part() {
        autoreleasepool(|| {
            for stream in [desen_frame::HttpStream::Sse, desen_frame::HttpStream::Ndjson] {
                let mut client = HttpClient::default();
                let request = HttpRequest {
                    id: 701,
                    method: HttpMethod::Get,
                    url: "http://127.0.0.1:8000/".into(),
                    headers: Vec::new(),
                    body: None,
                    credentials: Vec::new(),
                    cookies: false,
                    stream: Some(stream),
                    timeout: 2000,
                };
                let started = client.send(request);
                assert!(started.is_ok(), "native stream capability must reach NSURLSession: {started:?}");
                assert!(client.pending());
                assert_eq!(client.tasks.len(), 1);
                client.cancel(701);
                assert!(!client.pending());
                assert!(client.take().is_empty(), "cancelled stream cannot deliver a stale response");
                drop(client.close());
            }
        });
    }

    #[test]
    fn native_http_multipart_bytes_reach_a_streamed_upload_task() {
        autoreleasepool(|| {
            let mut client = HttpClient::default();
            let request = HttpRequest {
                id: 702,
                method: HttpMethod::Post,
                url: "http://127.0.0.1:8000/".into(),
                headers: Vec::new(),
                body: Some(HttpBody::Multipart(vec![desen_frame::BodyPart {
                    name: "meta".into(),
                    filename: None,
                    mime_type: "application/json".into(),
                    content: desen_frame::PartContent::Bytes(b"{}".to_vec()),
                }])),
                credentials: Vec::new(),
                cookies: false,
                stream: None,
                timeout: 2000,
            };
            let started = client.send(request);
            assert!(
                started.is_ok(),
                "multipart must reach the real streamed NSURLSession upload: {started:?}"
            );
            assert_eq!(client.tasks.len(), 1);
            client.cancel(702);
            assert!(client.take().is_empty());
            assert!(!client.pending());
            drop(client.close());
        });
    }
    #[test]
    fn native_credential_prepare_is_accepted_without_keychain_access() {
        struct Memory;
        impl super::super::credentials::Backend for Memory {
            fn load(
                &mut self,
                _: &str,
                _: &str,
            ) -> Result<Option<desen_frame::CredentialValue>, super::super::credentials::Failure>
            {
                Ok(Some(desen_frame::CredentialValue::new("synthetic-only")))
            }
            fn store(
                &mut self,
                _: &str,
                _: &str,
                _: &desen_frame::CredentialValue,
            ) -> Result<(), super::super::credentials::Failure> {
                Ok(())
            }
            fn clear(&mut self, _: &str, _: &str) -> Result<(), super::super::credentials::Failure> {
                Ok(())
            }
        }
        autoreleasepool(|| {
            let data =
                std::env::temp_dir().join(format!("desen-credential-host-test-{}", std::process::id()));
            let namespace = super::super::credentials::Namespace::for_data_root(&data).unwrap();
            let mut client = HttpClient::default();
            client.configure_credential_backend(namespace, Box::new(Memory)).unwrap();
            let request = HttpRequest {
                id: 703,
                method: HttpMethod::Get,
                url: "http://127.0.0.1:8000/".into(),
                headers: Vec::new(),
                body: None,
                credentials: vec![desen_frame::CredentialHeader {
                    slot: "token".into(),
                    header: "Authorization".into(),
                    format: "Bearer {value}".into(),
                }],
                cookies: false,
                stream: None,
                timeout: 2000,
            };
            let accepted = client.send(request);
            assert!(accepted.is_ok(), "native credential preparation must be accepted: {accepted:?}");
            assert!(client.pending());
            client.cancel(703);
            let _ = client.take();
            assert!(client.tasks.is_empty());
            drop(client.close());
        });
    }
    #[test]
    fn native_credential_clear_during_cold_read_cannot_restore_old_value() {
        struct Gate {
            state: Arc<(Mutex<(bool, bool)>, std::sync::Condvar)>,
        }
        impl super::super::credentials::Backend for Gate {
            fn load(
                &mut self,
                _: &str,
                _: &str,
            ) -> Result<Option<desen_frame::CredentialValue>, super::super::credentials::Failure>
            {
                let (lock, wake) = &*self.state;
                let mut state = lock.lock().unwrap();
                state.0 = true;
                wake.notify_all();
                while !state.1 {
                    state = wake.wait(state).unwrap();
                }
                Ok(Some(desen_frame::CredentialValue::new("old-synthetic-value")))
            }
            fn store(
                &mut self,
                _: &str,
                _: &str,
                _: &desen_frame::CredentialValue,
            ) -> Result<(), super::super::credentials::Failure> {
                Ok(())
            }
            fn clear(&mut self, _: &str, _: &str) -> Result<(), super::super::credentials::Failure> {
                Ok(())
            }
        }
        autoreleasepool(|| {
            let gate = Arc::new((Mutex::new((false, false)), std::sync::Condvar::new()));
            let data =
                std::env::temp_dir().join(format!("desen-credential-race-test-{}", std::process::id()));
            let namespace = super::super::credentials::Namespace::for_data_root(&data).unwrap();
            let mut client = HttpClient::default();
            client.configure_credential_backend(namespace, Box::new(Gate { state: gate.clone() })).unwrap();
            let request = HttpRequest {
                id: 704,
                method: HttpMethod::Get,
                url: "http://127.0.0.1:8000/".into(),
                headers: Vec::new(),
                body: None,
                credentials: vec![desen_frame::CredentialHeader {
                    slot: "token".into(),
                    header: "Authorization".into(),
                    format: "Bearer {value}".into(),
                }],
                cookies: false,
                stream: None,
                timeout: 2000,
            };
            let accepted = client.send(request);
            assert!(accepted.is_ok(), "native preparation capability: {accepted:?}");
            let (lock, wake) = &*gate;
            let state = lock.lock().unwrap();
            let (state, _) =
                wake.wait_timeout_while(state, Duration::from_secs(5), |state| !state.0).unwrap();
            assert!(state.0, "synthetic backend load did not start");
            drop(state);
            client.credentials.as_ref().unwrap().clear(&["token".to_string()]).unwrap();
            {
                let mut state = lock.lock().unwrap();
                state.1 = true;
                wake.notify_all();
            }
            let until = Instant::now() + Duration::from_secs(5);
            let mut prepared = None;
            while Instant::now() < until {
                for reply in client.credentials.as_ref().unwrap().take() {
                    if let super::super::credentials::Reply::Prepared(value) = reply {
                        prepared = Some(value);
                    }
                }
                if prepared.is_some() {
                    break;
                }
                std::thread::yield_now();
            }
            let Some(prepared) = prepared else { panic!("synthetic credential worker reply missing") };
            assert_eq!(
                prepared.headers.unwrap_err(),
                super::super::credentials::Failure::Revision,
                "clear must invalidate the actual in-flight cold read"
            );
            assert!(client.tasks.is_empty(), "no request was handed to Foundation");
            client.cancel(704);
            drop(client.close());
        });
    }
    // These tests use a Foundation protocol fixture, not a network task.
    // The suspend method deliberately lets the UI consume first, reproducing
    // the old mutex-release/suspend race on one deterministic thread.
    std::thread_local! {
        static PAUSE_CLIENT: std::cell::Cell<*mut HttpClient> = const { std::cell::Cell::new(std::ptr::null_mut()) };
        static PAUSE_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        static PAUSE_DRAINED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
    extern "C" fn fixture_task_id(_: Obj, _: Sel) -> usize {
        1701
    }
    extern "C" fn fixture_suspend(_: Obj, _: Sel) {
        let client = PAUSE_CLIENT.with(std::cell::Cell::get);
        if !client.is_null() {
            // SAFETY: the fixture installs this stack client only across the
            // synchronous chunk call; no Rust client borrow crosses it.
            let taken = unsafe { (&mut *client).take() };
            PAUSE_DRAINED.with(|drained| drained.set(drained.get() + taken.len()));
        }
        PAUSE_DEPTH.with(|depth| depth.set(depth.get() + 1));
    }
    extern "C" fn fixture_resume(_: Obj, _: Sel) {
        PAUSE_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
    }
    extern "C" fn fixture_cancel(_: Obj, _: Sel) {
        PAUSE_DEPTH.with(|depth| depth.set(0));
    }
    fn fixture_task() -> Id<NSURLSessionTask> {
        static CLASS: OnceLock<Result<ClassRef, Error>> = OnceLock::new();
        let class = CLASS
            .get_or_init(|| {
                let mut builder =
                    ClassBuilder::new(c"DesenA4PauseProtocolTask", ClassRef::get(c"NSObject")?)?;
                for method in [
                    method(c"taskIdentifier", fixture_task_id as extern "C" fn(Obj, Sel) -> usize),
                    method(c"suspend", fixture_suspend as extern "C" fn(Obj, Sel)),
                    method(c"resume", fixture_resume as extern "C" fn(Obj, Sel)),
                    method(c"cancel", fixture_cancel as extern "C" fn(Obj, Sel)),
                ] {
                    // SAFETY: fixture methods have exactly the registered ABI;
                    // NSObject owns this no-ivar object's allocation/deallocation.
                    unsafe {
                        builder.add_method(&method)?;
                    }
                }
                Ok(builder.register())
            })
            .as_ref()
            .unwrap();
        // SAFETY: +new returns a +1 live fixture object implementing every
        // NSURLSessionTask message this protocol test uses.
        let raw: Obj = unsafe { send(class.as_object(), sel!(c"new"), ()) };
        // SAFETY: raw is the fixture allocation returned at +1 above.
        unsafe { Id::<NSURLSessionTask>::from_owned(raw.cast()) }.unwrap()
    }

    #[test]
    fn stream_consumption_before_suspend_returns_cannot_leave_a_late_pause() {
        autoreleasepool(|| {
            let mut client = HttpClient::default();
            client.ensure_session().unwrap();
            let task = fixture_task();
            let native = task_id(task.as_object());
            client.tasks.insert(701, task.clone());
            {
                let mut replies = client.shared.lock().unwrap();
                replies.active.insert(
                    native,
                    InFlight {
                        request: 701,
                        deadline: Some(Instant::now()),
                        headed: true,
                        bytes: 0,
                        download: false,
                    },
                );
                replies.streams.insert(native);
            }
            let delegate = client.delegate.as_ref().unwrap().as_object();
            let data_class = ClassRef::get(c"NSData").unwrap();
            let bytes = b"{}";
            // SAFETY: NSData copies these initialized bytes during the call.
            let data: Obj = unsafe {
                send(
                    data_class.as_object(),
                    sel!(c"dataWithBytes:length:"),
                    (bytes.as_ptr().cast::<c_void>(), bytes.len()),
                )
            };
            PAUSE_DEPTH.with(|depth| depth.set(0));
            PAUSE_DRAINED.with(|drained| drained.set(0));
            PAUSE_CLIENT.with(|slot| slot.set(&mut client));
            chunk(delegate, sel!(c"URLSession:dataTask:didReceiveData:"), nil(), task.as_object(), data);
            PAUSE_CLIENT.with(|slot| slot.set(std::ptr::null_mut()));
            assert_eq!(
                PAUSE_DRAINED.with(std::cell::Cell::get),
                1,
                "the host actually consumed the queued response while suspend was in progress"
            );
            assert_eq!(
                PAUSE_DEPTH.with(std::cell::Cell::get),
                0,
                "every physical suspend must be followed by its matching post-ack resume"
            );
            assert!(client.shared.lock().unwrap().active.contains_key(&native));
            assert!(client.take().is_empty());
            drop(client.close());
        });
    }

    #[test]
    fn old_multipart_failure_cannot_complete_a_reused_request_or_task_generation() {
        // First use a different real native identifier, then reuse the same
        // identifier: both cases must reject the old captured lifetime.
        for next_native in [1702, 1701] {
            let state = Arc::new(Mutex::new(Replies::default()));
            let plan =
                super::super::multipart::Plan::new(Vec::new(), &desen_shell_native::files::Files::default())
                    .unwrap();
            {
                let mut replies = state.lock().unwrap();
                replies.active.insert(
                    1701,
                    InFlight {
                        request: 701,
                        deadline: Some(Instant::now()),
                        headed: true,
                        bytes: 0,
                        download: false,
                    },
                );
                replies.body_plans.insert(1701, plan.clone());
            }
            let old = body_offer(state.clone(), 1701).unwrap();
            state.lock().unwrap().cancel(701);
            {
                let mut replies = state.lock().unwrap();
                replies.active.insert(
                    next_native,
                    InFlight {
                        request: 701,
                        deadline: Some(Instant::now()),
                        headed: true,
                        bytes: 0,
                        download: false,
                    },
                );
                replies.body_plans.insert(next_native, plan.clone());
            }
            let current = body_offer(state.clone(), next_native).unwrap();
            assert!(!Arc::ptr_eq(&old.ticket.generation, &current.ticket.generation));
            (old.failed)();
            {
                let replies = state.lock().unwrap();
                assert!(
                    replies.active.contains_key(&next_native),
                    "the old producer cannot fail the replacement request"
                );
                assert!(
                    replies.messages.is_empty(),
                    "no terminal reply may be attributed to the replacement"
                );
            }
            // The current producer still owns its actual failure channel.
            (current.failed)();
            let replies = state.lock().unwrap();
            assert!(!replies.active.contains_key(&next_native));
            assert!(matches!(
                replies.messages.front(),
                Some(Response { request: 701, part: ResponsePart::Error { .. } })
            ));
        }
    }

    #[test]
    fn replayed_multipart_body_retires_the_previous_producer_without_cancelling_the_task() {
        let state = Arc::new(Mutex::new(Replies::default()));
        let plan =
            super::super::multipart::Plan::new(Vec::new(), &desen_shell_native::files::Files::default())
                .unwrap();
        {
            let mut replies = state.lock().unwrap();
            replies.active.insert(
                1701,
                InFlight {
                    request: 701,
                    deadline: Some(Instant::now()),
                    headed: true,
                    bytes: 0,
                    download: false,
                },
            );
            replies.body_plans.insert(1701, plan);
        }
        let old = body_offer(state.clone(), 1701).unwrap();
        // A redirect/auth replay asks for another body on this same task;
        // neither request cancellation nor task replacement occurs.
        let current = body_offer(state.clone(), 1701).unwrap();
        assert!(
            Arc::ptr_eq(&old.ticket.generation, &current.ticket.generation),
            "replay preserves the actual native task lifetime"
        );
        (old.failed)();
        {
            let replies = state.lock().unwrap();
            assert!(
                replies.active.contains_key(&1701),
                "a retired body producer cannot fail the current replay"
            );
            assert!(
                replies.messages.is_empty(),
                "the old pipe failure cannot become this request's terminal reply"
            );
        }
        (current.failed)();
        let replies = state.lock().unwrap();
        assert!(
            !replies.active.contains_key(&1701),
            "the current body producer still owns the failure channel"
        );
        assert!(matches!(
            replies.messages.front(),
            Some(Response { request: 701, part: ResponsePart::Error { .. } })
        ));
    }

    std::thread_local! {
        static SOCKET_BLOCKS: RefCell<Vec<Id<Object>>> = const { RefCell::new(Vec::new()) };
        static SOCKET_RESPONSE: RefCell<Option<Id<Object>>> = const { RefCell::new(None) };
    }
    extern "C" fn socket_fixture_id(_: Obj, _: Sel) -> usize {
        1801
    }
    extern "C" fn socket_fixture_response(_: Obj, _: Sel) -> Obj {
        SOCKET_RESPONSE.with(|response| response.borrow().as_ref().map_or(nil(), Id::as_ptr))
    }
    extern "C" fn socket_fixture_receive(_: Obj, _: Sel, completion: Completion) {
        // SAFETY: Foundation-style escaping completion; -copy uses the
        // literal's actual copy helper and owns a +1 heap block.
        let copied: Obj = unsafe { send(completion.0.cast_mut().cast::<Object>(), sel!(c"copy"), ()) };
        // SAFETY: copy returned its owned block (or nil).
        let copied = unsafe { Id::<Object>::from_owned(copied) }.unwrap();
        SOCKET_BLOCKS.with(|blocks| blocks.borrow_mut().push(copied));
    }
    extern "C" fn socket_fixture_close_code(_: Obj, _: Sel) -> isize {
        0
    }
    extern "C" fn socket_fixture_cancel(_: Obj, _: Sel) {}
    fn socket_fixture() -> Id<NSURLSessionTask> {
        static CLASS: OnceLock<Result<ClassRef, Error>> = OnceLock::new();
        let class = CLASS
            .get_or_init(|| {
                let mut builder =
                    ClassBuilder::new(c"DesenA4WebSocketProtocolTask", ClassRef::get(c"NSObject")?)?;
                for entry in [
                    method(c"taskIdentifier", socket_fixture_id as extern "C" fn(Obj, Sel) -> usize),
                    method(c"response", socket_fixture_response as extern "C" fn(Obj, Sel) -> Obj),
                    method(
                        c"receiveMessageWithCompletionHandler:",
                        socket_fixture_receive as extern "C" fn(Obj, Sel, Completion),
                    ),
                    method(c"closeCode", socket_fixture_close_code as extern "C" fn(Obj, Sel) -> isize),
                    method(c"cancel", socket_fixture_cancel as extern "C" fn(Obj, Sel)),
                ] {
                    // SAFETY: exact registered ABI, NSObject owns the no-ivar object.
                    unsafe {
                        builder.add_method(&entry)?;
                    }
                }
                Ok(builder.register())
            })
            .as_ref()
            .unwrap();
        // SAFETY: NSObject +new returns the unique owned fixture allocation.
        let raw: Obj = unsafe { send(class.as_object(), sel!(c"new"), ()) };
        // SAFETY: cast only changes the Rust view of this protocol fixture.
        unsafe { Id::<NSURLSessionTask>::from_owned(raw.cast()) }.unwrap()
    }
    fn socket_fixture_message(bytes: &[u8]) -> Id<Object> {
        let data = ClassRef::get(c"NSData").unwrap();
        // SAFETY: NSData copies the initialized fixture bytes.
        let data: Obj = unsafe {
            send(
                data.as_object(),
                sel!(c"dataWithBytes:length:"),
                (bytes.as_ptr().cast::<c_void>(), bytes.len()),
            )
        };
        let message = ClassRef::get(c"NSURLSessionWebSocketMessage").unwrap();
        // SAFETY: alloc creates the unique +1 message allocation.
        let raw: Obj = unsafe { send(message.as_object(), sel!(c"alloc"), ()) };
        // SAFETY: designated initializer copies/retains the live NSData.
        let raw: Obj = unsafe { send(raw, sel!(c"initWithData:"), (data,)) };
        // SAFETY: init returned an owned message or nil.
        unsafe { Id::<Object>::from_owned(raw) }.unwrap()
    }
    fn call_socket_fixture_block(index: usize, message: Obj) {
        let kept = SOCKET_BLOCKS.with(|blocks| blocks.borrow()[index].clone());
        // SAFETY: this is the real copied v24@?0@8@16 receive block; the
        // header matches Clang's ABI and both arguments are live or nil.
        unsafe {
            let raw = kept.as_ptr().cast::<c_void>();
            let block = raw.cast::<Block<unsafe extern "C" fn(*const c_void, Obj, Obj)>>();
            ((*block).invoke)(raw, message, nil());
        }
    }

    #[test]
    fn native_websocket_reads_one_message_until_host_consumption_and_ignores_retired_callbacks() {
        autoreleasepool(|| {
            SOCKET_BLOCKS.with(|blocks| blocks.borrow_mut().clear());
            let url = checked_url("https://api.example.test/events").unwrap();
            let class = ClassRef::get(c"NSHTTPURLResponse").unwrap();
            // SAFETY: alloc creates an owned response allocation.
            let raw: Obj = unsafe { send(class.as_object(), sel!(c"alloc"), ()) };
            // SAFETY: exact Foundation initializer signature; real handshake
            // metadata in the fixture, with no network task or URL request.
            let raw: Obj = unsafe {
                send(
                    raw,
                    sel!(c"initWithURL:statusCode:HTTPVersion:headerFields:"),
                    (url.as_object(), 101isize, nil(), nil()),
                )
            };
            SOCKET_RESPONSE.with(|response| {
                // SAFETY: init returned this fixture's +1 HTTP response;
                // the thread-local Id takes that owner through the callback.
                *response.borrow_mut() = unsafe { Id::<Object>::from_owned(raw) };
            });
            let mut client = HttpClient::default();
            client.ensure_session().unwrap();
            let task = socket_fixture();
            client.tasks.insert(801, task.clone());
            {
                let mut replies = client.shared.lock().unwrap();
                replies.active.insert(
                    1801,
                    InFlight {
                        request: 801,
                        deadline: Some(Instant::now() + Duration::from_secs(30)),
                        headed: false,
                        bytes: 0,
                        download: false,
                    },
                );
                replies.sockets.insert(1801);
            }
            let delegate = client.delegate.as_ref().unwrap().as_object();
            socket_open(
                delegate,
                sel!(c"URLSession:webSocketTask:didOpenWithProtocol:"),
                nil(),
                task.as_object(),
                nil(),
            );
            assert_eq!(
                SOCKET_BLOCKS.with(|blocks| blocks.borrow().len()),
                1,
                "an actual successful open starts the first receive"
            );
            let message = socket_fixture_message(b"{\"value\":1}");
            call_socket_fixture_block(0, message.as_object());
            assert_eq!(
                SOCKET_BLOCKS.with(|blocks| blocks.borrow().len()),
                1,
                "one unread message blocks the next receive"
            );
            let parts = client.take();
            assert!(
                matches!(parts.as_slice(), [Response { request: 801, part: ResponsePart::Head { status: 101, .. } }, Response { request: 801, part: ResponsePart::Chunk { bytes } }] if bytes == b"{\"value\":1}")
            );
            assert_eq!(
                SOCKET_BLOCKS.with(|blocks| blocks.borrow().len()),
                2,
                "host consumption rearms one actual receive"
            );
            call_socket_fixture_block(0, message.as_object());
            assert!(
                client.shared.lock().unwrap().messages.is_empty(),
                "an old read generation cannot deliver into the current read"
            );
            client.cancel(801);
            call_socket_fixture_block(1, message.as_object());
            assert!(client.take().is_empty(), "cancel retires queued and late receive capabilities");
            let count = SOCKET_BLOCKS.with(|blocks| blocks.borrow().len());
            websocket::receive(client.shared.clone(), task.clone());
            assert_eq!(
                SOCKET_BLOCKS.with(|blocks| blocks.borrow().len()),
                count,
                "a retired task cannot start another receive"
            );
            drop(client.close());
            SOCKET_BLOCKS.with(|blocks| blocks.borrow_mut().clear());
            SOCKET_RESPONSE.with(|response| response.borrow_mut().take());
        });
    }

    fn configured_cookie_storage(client: &mut HttpClient) -> Id<Object> {
        client.ensure_session().unwrap();
        let session = client.session.as_ref().unwrap();
        // SAFETY: Foundation session/configuration object getters, no I/O.
        let storage: Obj = unsafe {
            let configuration: Obj = send(session.as_object(), sel!(c"configuration"), ());
            send(configuration, sel!(c"HTTPCookieStorage"), ())
        };
        // SAFETY: retain the actual live configuration store through fixture use.
        unsafe { Id::<Object>::retain(storage) }.unwrap()
    }
    fn cookie_value(storage: &Id<Object>, url: &Id<Object>) -> Option<String> {
        // SAFETY: NSHTTPCookieStorage filters its real jar for this NSURL.
        let cookies: Obj = unsafe { send(storage.as_object(), sel!(c"cookiesForURL:"), (url.as_object(),)) };
        // SAFETY: returned cookies is NSArray or nil.
        let count: usize = unsafe { send(cookies, sel!(c"count"), ()) };
        if count == 0 {
            return None;
        }
        // SAFETY: index0 exists; NSHTTPCookie's value getter is NSString.
        unsafe {
            let cookie: Obj = send(cookies, sel!(c"objectAtIndex:"), (0usize,));
            NSString::retained(send::<_, Obj>(cookie, sel!(c"value"), ()))
                .map(|value| value.to_string_lossy())
        }
    }

    struct CookieMemory;
    impl cookies::Backend for CookieMemory {
        fn load(&mut self, _: &str) -> Result<Option<Vec<u8>>, Error> {
            Ok(None)
        }
        fn store(&mut self, _: &str, _: &[u8]) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    fn native_cookie_jar_is_shared_by_actual_app_owner_and_isolated_from_another_app() {
        autoreleasepool(|| {
            // The roots are explicit fixture owner inputs, never actual app
            // data or guessed package identities. No directory is created.
            let root = std::env::temp_dir().join(format!("desen-cookie-owner-{}", std::process::id()));
            let other_root = root.join("other-owner");
            // The real owner registry and Foundation jar are exercised;
            // this sharing test never reads or writes the user's Keychain.
            cookies::Jar::fixture_owner(&root, Box::new(CookieMemory)).unwrap();
            cookies::Jar::fixture_owner(&other_root, Box::new(CookieMemory)).unwrap();
            let mut first = HttpClient::default();
            first.configure_cookies(&root).unwrap();
            let mut second = HttpClient::default();
            second.configure_cookies(&root).unwrap();
            let mut other = HttpClient::default();
            other.configure_cookies(&other_root).unwrap();
            let one = configured_cookie_storage(&mut first);
            let two = configured_cookie_storage(&mut second);
            let separate = configured_cookie_storage(&mut other);
            let url = checked_url("https://api.example.test/cookie-proof").unwrap();
            let value = NSString::new("desen_fixture=shared; Path=/; Secure; HttpOnly").unwrap();
            let key = NSString::new("Set-Cookie").unwrap();
            let dictionary = ClassRef::get(c"NSDictionary").unwrap();
            // SAFETY: dictionary retains the live NSString header/value.
            let headers: Obj = unsafe {
                send(
                    dictionary.as_object(),
                    sel!(c"dictionaryWithObject:forKey:"),
                    (value.as_object(), key.as_object()),
                )
            };
            let class = ClassRef::get(c"NSHTTPCookie").unwrap();
            // SAFETY: Foundation parses a real Set-Cookie header for this URL.
            let cookies: Obj = unsafe {
                send(
                    class.as_object(),
                    sel!(c"cookiesWithResponseHeaderFields:forURL:"),
                    (headers, url.as_object()),
                )
            };
            // SAFETY: writes only this actual private ephemeral Foundation jar.
            unsafe {
                send::<_, ()>(
                    one.as_object(),
                    sel!(c"setCookies:forURL:mainDocumentURL:"),
                    (cookies, url.as_object(), url.as_object()),
                );
            }
            assert_eq!(
                cookie_value(&one, &url),
                Some("shared".to_string()),
                "the source fixture really stored its cookie"
            );
            assert_eq!(
                cookie_value(&two, &url),
                Some("shared".to_string()),
                "another client of this actual app owner must read the same cookie"
            );
            assert_eq!(cookie_value(&separate, &url), None, "another app's data root never shares that jar");
            drop(first.close());
            drop(first);
            let mut reopened = HttpClient::default();
            reopened.configure_cookies(&root).unwrap();
            let again = configured_cookie_storage(&mut reopened);
            assert_eq!(
                cookie_value(&again, &url),
                Some("shared".to_string()),
                "an overlapping relaunch keeps the app-owned jar, rather than a per-client cache"
            );
            assert!(
                second.configure_cookies(&other_root).is_err(),
                "an already created session cannot change its cookie owner"
            );
            drop(reopened.close());
            drop(second.close());
            drop(other.close());
        });
    }

    struct OwnerMemory;
    impl super::super::credentials::Backend for OwnerMemory {
        fn load(
            &mut self,
            _: &str,
            _: &str,
        ) -> Result<Option<desen_frame::CredentialValue>, super::super::credentials::Failure> {
            Ok(None)
        }
        fn store(
            &mut self,
            _: &str,
            _: &str,
            _: &desen_frame::CredentialValue,
        ) -> Result<(), super::super::credentials::Failure> {
            Ok(())
        }
        fn clear(&mut self, _: &str, _: &str) -> Result<(), super::super::credentials::Failure> {
            Ok(())
        }
    }
    fn owner_fixture_root(name: &str) -> std::path::PathBuf {
        // Explicit owner input only; the fixture never creates this directory.
        std::env::temp_dir().join(format!("desen-owner-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_live_native_session_cannot_change_credential_owner_while_keeping_its_cookie_jar() {
        autoreleasepool(|| {
            let a = owner_fixture_root("live-a");
            let b = owner_fixture_root("live-b");
            let namespace_a = super::super::credentials::Namespace::for_data_root(&a).unwrap();
            let namespace_b = super::super::credentials::Namespace::for_data_root(&b).unwrap();
            let mut client = HttpClient::default();
            client.configure_cookies(&a).unwrap();
            client.configure_credential_backend(namespace_a.clone(), Box::new(OwnerMemory)).unwrap();
            let jar = configured_cookie_storage(&mut client);
            assert!(client.session.is_some());
            assert!(
                client.tasks.is_empty() && client.deferred.is_empty(),
                "the actual session is idle, the old active-request guard cannot protect this case"
            );
            let result = client.configure_credential_backend(namespace_b.clone(), Box::new(OwnerMemory));
            assert!(
                result.is_err(),
                "the same live A cookie session cannot be rebound to credential owner B just because its task maps are empty"
            );
            // This path must reject before constructing an OS backend. On the
            // old prefix the preceding assertion fails first, so neither run
            // queues a Keychain job or reads/stores any credential.
            assert!(client.configure_credentials(namespace_b).is_err());
            assert!(
                client.configure_credentials(namespace_a).is_err(),
                "session configuration freezes even when the requested name repeats"
            );
            assert!(client.configure_cookies(&b).is_err());
            let current = configured_cookie_storage(&mut client);
            assert_eq!(
                jar.as_ptr(),
                current.as_ptr(),
                "rejection keeps the actual configured cookie storage"
            );
            drop(client.close());
        });
    }

    #[test]
    fn cookie_and_credential_owners_must_match_in_both_configuration_orders_before_a_session() {
        autoreleasepool(|| {
            for cookie_first in [true, false] {
                let suffix = if cookie_first { "cookie-first" } else { "credential-first" };
                let a = owner_fixture_root(&format!("{suffix}-a"));
                let b = owner_fixture_root(&format!("{suffix}-b"));
                let namespace_a = super::super::credentials::Namespace::for_data_root(&a).unwrap();
                let namespace_b = super::super::credentials::Namespace::for_data_root(&b).unwrap();
                let mut client = HttpClient::default();
                if cookie_first {
                    client.configure_cookies(&a).unwrap();
                    assert!(
                        client.configure_credential_backend(namespace_b, Box::new(OwnerMemory)).is_err(),
                        "pre-session cookie owner A cannot be combined with credential owner B"
                    );
                    client.configure_credential_backend(namespace_a, Box::new(OwnerMemory)).unwrap();
                } else {
                    client.configure_credential_backend(namespace_a, Box::new(OwnerMemory)).unwrap();
                    assert!(
                        client.configure_cookies(&b).is_err(),
                        "the inverse setup order must use the same actual owner invariant"
                    );
                    client.configure_cookies(&a).unwrap();
                }
                configured_cookie_storage(&mut client);
                assert!(
                    client.session.is_some(),
                    "rejected mismatches do not prevent valid same-owner setup"
                );
                drop(client.close());
            }
        });
    }
}

#[cfg(test)]
mod cookie_privacy_tests {
    use super::*;
    use crate::platform::objc::autoreleasepool;

    fn assert_host_only_header(private_name: &str) {
        autoreleasepool(|| {
            let url = checked_url("https://api.example.test/private-cookie-response").unwrap();
            let dictionary = ClassRef::get(c"NSMutableDictionary").unwrap();
            let response_class = ClassRef::get(c"NSHTTPURLResponse").unwrap();
            // SAFETY: Foundation creates a fixture-only mutable header dictionary.
            let fields: Obj = unsafe { send(dictionary.as_object(), sel!(c"dictionary"), ()) };
            for (name, value) in [
                ("Content-Type", "application/json"),
                ("X-Request-Id", "fixture-visible"),
                (private_name, "fixture_cookie=host-only; Path=/; Secure; HttpOnly"),
            ] {
                let name = NSString::new(name).unwrap();
                let value = NSString::new(value).unwrap();
                // SAFETY: the dictionary retains both real NSString arguments.
                unsafe {
                    send::<_, ()>(fields, sel!(c"setObject:forKey:"), (value.as_object(), name.as_object()));
                }
            }
            let version = NSString::new("HTTP/1.1").unwrap();
            // SAFETY: the documented Foundation initializer creates a real
            // HTTP response. It opens no network connection or URL session.
            let raw: Obj = unsafe {
                let allocated: Obj = send(response_class.as_object(), sel!(c"alloc"), ());
                send(
                    allocated,
                    sel!(c"initWithURL:statusCode:HTTPVersion:headerFields:"),
                    (url.as_object(), 200isize, version.as_object(), fields),
                )
            };
            // SAFETY: init returns an owned +1 response or nil.
            let response = unsafe { Id::<Object>::from_owned(raw) }.unwrap();
            let (status, visible) = response_head(response.as_object(), true).unwrap();
            assert_eq!(status, 200);
            assert!(
                visible.iter().any(|header| header.name.eq_ignore_ascii_case("content-type")
                    && header.value == "application/json"),
                "ordinary content metadata stays visible"
            );
            assert!(
                visible.iter().any(|header| header.name.eq_ignore_ascii_case("x-request-id")
                    && header.value == "fixture-visible"),
                "ordinary application headers stay visible"
            );
            assert!(
                !visible.iter().any(|header| header.name.eq_ignore_ascii_case(private_name)),
                "native cookie values must remain host-only"
            );
            // Filtering the frame response must not delete the actual host
            // NSHTTPURLResponse header required by Foundation cookie storage.
            let key = NSString::new(private_name).unwrap();
            // SAFETY: fields is the live native header dictionary above;
            // objectForKey: borrows a value retained by that dictionary.
            let present: Obj = unsafe { send(fields, sel!(c"objectForKey:"), (key.as_object(),)) };
            assert!(!present.is_null(), "the original native cookie header stays available to the host");
        });
    }
    #[test]
    fn native_set_cookie_response_header_stays_host_only() {
        assert_host_only_header("sEt-CoOkIe");
    }
    #[test]
    fn native_set_cookie2_response_header_stays_host_only() {
        assert_host_only_header("sEt-CoOkIe2");
    }
}
