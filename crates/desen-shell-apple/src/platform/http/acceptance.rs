//! Cookie-bearing native responses are accepted only after the real secure
//! store acknowledges them. Holding Foundation's response completion keeps
//! body delivery stopped without another body buffer or a blocked UI thread.
use super::*;
use std::collections::btree_map::Entry;

#[derive(Clone, Copy)]
enum BlockKind {
    Head,
    Redirect,
}
struct CompletionBlock {
    pointer: *mut c_void,
    kind: BlockKind,
}
impl CompletionBlock {
    fn copied(completion: Completion, kind: BlockKind) -> Result<Self, Error> {
        // SAFETY: Foundation's callback supplies a live block. Copy retains
        // its real captures beyond the delegate callback's stack lifetime.
        let pointer = unsafe { ffi::_Block_copy(completion.0) };
        if pointer.is_null() {
            return Err(Error::Nil("native response completion"));
        }
        Ok(Self { pointer, kind })
    }
    fn response(&mut self, allowed: bool) {
        if self.pointer.is_null() {
            return;
        }
        let pointer = std::mem::replace(&mut self.pointer, std::ptr::null_mut());
        // SAFETY: this block was received with the response-disposition ABI.
        unsafe {
            let block = pointer.cast::<Block<extern "C" fn(*const c_void, usize)>>();
            ((*block).invoke)(pointer, usize::from(allowed));
            ffi::_Block_release(pointer);
        }
    }
    fn redirect(&mut self, request: Obj) {
        if self.pointer.is_null() {
            return;
        }
        let pointer = std::mem::replace(&mut self.pointer, std::ptr::null_mut());
        // SAFETY: redirect completion has an object argument, not NSUInteger.
        unsafe {
            let block = pointer.cast::<Block<extern "C" fn(*const c_void, Obj)>>();
            ((*block).invoke)(pointer, request);
            ffi::_Block_release(pointer);
        }
    }
}
impl Drop for CompletionBlock {
    fn drop(&mut self) {
        match self.kind {
            BlockKind::Head => self.response(false),
            BlockKind::Redirect => self.redirect(nil()),
        }
    }
}
enum Kind {
    Head { completion: CompletionBlock, status: u16, headers: Vec<Header> },
    Redirect { completion: CompletionBlock, request: Id<Object> },
    Socket { task: Id<NSURLSessionTask>, status: u16, headers: Vec<Header> },
    Terminal { part: ResponsePart },
}
pub(super) struct Pending {
    ticket: TaskTicket,
    jar: Arc<cookies::Jar>,
    receipt: cookies::Receipt,
    kind: Kind,
}
// SAFETY: retained objects are Foundation's sendable network objects and
// immutable completion blocks. Mutable reply state stays behind its mutex;
// all completion invocation/destruction happens after releasing that mutex.
unsafe impl Send for Pending {}

enum Capture {
    NotCookie,
    Stale,
    Owner(TaskTicket, Arc<cookies::Jar>),
}
fn capture(state: &Arc<Mutex<Replies>>, task: usize) -> Capture {
    let Ok(mut shared) = state.lock() else { return Capture::Stale };
    if shared.closed || !shared.active.contains_key(&task) {
        return Capture::Stale;
    }
    if !shared.cookie_tasks.contains(&task) {
        return Capture::NotCookie;
    }
    let Some(jar) = shared.cookie_jar.clone() else { return Capture::Stale };
    let Some(ticket) = shared.ticket(task) else { return Capture::Stale };
    Capture::Owner(ticket, jar)
}
fn install(state: &Arc<Mutex<Replies>>, pending: Pending) {
    let mut pending = Some(pending);
    if let Ok(mut shared) = state.lock() {
        let Some(candidate) = pending.as_ref() else { return };
        if !shared.closed
            && shared.matches(&candidate.ticket)
            && shared.cookie_jar.as_ref().is_some_and(|jar| Arc::ptr_eq(jar, &candidate.jar))
        {
            let task = candidate.ticket.task;
            let duplicate = match shared.cookie_gates.entry(task) {
                Entry::Occupied(_) => true,
                Entry::Vacant(entry) => {
                    if let Some(candidate) = pending.take() {
                        entry.insert(candidate);
                    }
                    false
                }
            };
            if duplicate {
                shared.terminal(task, ResponsePart::Error { reason: NetworkFailure::Network });
            }
        }
    }
    // A rejected/stale completion is canceled outside the shared lock.
    drop(pending);
}
fn fail(state: &Arc<Mutex<Replies>>, task: usize) {
    if let Ok(mut shared) = state.lock()
        && !shared.closed
    {
        shared.terminal(task, ResponsePart::Error { reason: NetworkFailure::Network });
    }
}

/// True means this function owns/canceled the callback's completion.
pub(super) fn head(this: Obj, task: Obj, response: Obj, completion: Completion) -> bool {
    let Some(state) = super::shared(this) else { return false };
    let task_id = super::task_id(task);
    let (ticket, jar) = match capture(&state, task_id) {
        Capture::Owner(ticket, jar) => (ticket, jar),
        Capture::NotCookie => return false,
        Capture::Stale => {
            fail(&state, task_id);
            return false;
        }
    };
    let completion = match CompletionBlock::copied(completion, BlockKind::Head) {
        Ok(completion) => completion,
        Err(_) => {
            fail(&state, task_id);
            return false;
        }
    };
    let bounded = state.lock().is_ok_and(|shared| !shared.streams.contains(&task_id));
    let prepared =
        response_head(response, bounded).ok_or(Error::Unavailable("native HTTP response")).and_then(
            |(status, headers)| jar.accept_response(response).map(|receipt| (status, headers, receipt)),
        );
    match prepared {
        Ok((status, headers, receipt)) => install(
            &state,
            Pending { ticket, jar, receipt, kind: Kind::Head { completion, status, headers } },
        ),
        Err(_) => {
            fail(&state, task_id);
            drop(completion);
        }
    }
    true
}
pub(super) fn redirect(this: Obj, task: Obj, response: Obj, request: Obj, completion: Completion) -> bool {
    let Some(state) = super::shared(this) else { return false };
    let task_id = super::task_id(task);
    let (ticket, jar) = match capture(&state, task_id) {
        Capture::Owner(ticket, jar) => (ticket, jar),
        Capture::NotCookie => return false,
        Capture::Stale => {
            fail(&state, task_id);
            return false;
        }
    };
    let completion = match CompletionBlock::copied(completion, BlockKind::Redirect) {
        Ok(completion) => completion,
        Err(_) => {
            fail(&state, task_id);
            return false;
        }
    };
    let prepared = if same_origin(task, request) {
        // SAFETY: Foundation's proposed immutable request is copied to an
        // owned mutable request. Cookie headers are regenerated for its URL.
        let raw: Obj = unsafe { send(request, sel!(c"mutableCopy"), ()) };
        // SAFETY: mutableCopy returns nil or an owned +1 request.
        let request = unsafe { Id::<Object>::from_owned(raw) }.ok_or(Error::Nil("native redirect request"));
        request.and_then(|request| jar.accept_response(response).map(|receipt| (request, receipt)))
    } else {
        Err(Error::Unavailable("native redirect origin"))
    };
    match prepared {
        Ok((request, receipt)) => {
            install(&state, Pending { ticket, jar, receipt, kind: Kind::Redirect { completion, request } })
        }
        Err(_) => {
            fail(&state, task_id);
            drop(completion);
        }
    }
    true
}
pub(super) fn socket_open(this: Obj, task: Obj, response: Obj) -> bool {
    let Some(state) = super::shared(this) else { return false };
    let task_id = super::task_id(task);
    let (ticket, jar) = match capture(&state, task_id) {
        Capture::Owner(ticket, jar) => (ticket, jar),
        Capture::NotCookie => return false,
        Capture::Stale => {
            fail(&state, task_id);
            return false;
        }
    };
    let prepared = response_head(response, false)
        .filter(|(status, _)| *status == 101)
        .ok_or(Error::Unavailable("native WebSocket response"))
        .and_then(|(status, headers)| {
            jar.accept_response(response).map(|receipt| (status, headers, receipt))
        });
    // SAFETY: Foundation's callback supplies a live network task.
    let retained = unsafe { Id::<NSURLSessionTask>::retain(task.cast()) };
    match (prepared, retained) {
        (Ok((status, headers, receipt)), Some(task)) => {
            install(&state, Pending { ticket, jar, receipt, kind: Kind::Socket { task, status, headers } })
        }
        _ => fail(&state, task_id),
    }
    true
}
/// A failed WebSocket handshake can still carry an actual HTTP response.
/// It receives the same cookie acceptance barrier before its terminal error.
pub(super) fn terminal(this: Obj, task: Obj, part: ResponsePart) -> bool {
    let Some(state) = super::shared(this) else { return false };
    let task_id = super::task_id(task);
    let (ticket, jar) = match capture(&state, task_id) {
        Capture::Owner(ticket, jar) => (ticket, jar),
        Capture::NotCookie => return false,
        Capture::Stale => {
            fail(&state, task_id);
            return false;
        }
    };
    let needed = state.lock().is_ok_and(|shared| {
        !shared.cookie_gates.contains_key(&task_id)
            && shared.active.get(&task_id).is_some_and(|active| !active.headed)
    });
    if !needed {
        return false;
    }
    // SAFETY: response is a getter of this actual NSURLSessionTask.
    let response: Obj = unsafe { send(task, sel!(c"response"), ()) };
    if response.is_null() {
        return false;
    }
    match jar.accept_response(response) {
        Ok(receipt) => install(&state, Pending { ticket, jar, receipt, kind: Kind::Terminal { part } }),
        Err(_) => fail(&state, task_id),
    }
    true
}

pub(super) fn pump(client: &mut HttpClient) {
    let mut release = Vec::new();
    let retired = if let Ok(mut shared) = client.shared.lock() {
        let tasks = shared.cookie_gates.keys().copied().collect::<Vec<_>>();
        for task in tasks {
            let Some(pending) = shared.cookie_gates.get(&task) else { continue };
            let live = !shared.closed
                && shared.matches(&pending.ticket)
                && shared.cookie_jar.as_ref().is_some_and(|jar| Arc::ptr_eq(jar, &pending.jar));
            let expired = shared.active.get(&task).is_some_and(|active| Instant::now() >= active.deadline);
            let receipt = pending.receipt.status();
            if !live || expired {
                if live {
                    shared.terminal(task, ResponsePart::Error { reason: NetworkFailure::Timeout });
                } else {
                    shared.retire_cookie_gate(task);
                }
            } else {
                match receipt {
                    cookies::ReceiptStatus::Pending => {}
                    cookies::ReceiptStatus::Failed(_) => {
                        client.cookie_errors.push(Error::Unavailable("native cookie persistence"));
                        shared.terminal(task, ResponsePart::Error { reason: NetworkFailure::Network });
                    }
                    cookies::ReceiptStatus::Durable => {
                        if let Some(pending) = shared.cookie_gates.remove(&task) {
                            release.push(pending);
                        }
                    }
                }
            }
        }
        std::mem::take(&mut shared.retired_cookie_gates)
    } else {
        Vec::new()
    };
    drop(retired);
    for pending in release {
        let current = client.shared.lock().is_ok_and(|shared| {
            !shared.closed
                && shared.matches(&pending.ticket)
                && shared.cookie_jar.as_ref().is_some_and(|jar| Arc::ptr_eq(jar, &pending.jar))
        });
        if !current {
            continue;
        }
        match pending.kind {
            Kind::Head { mut completion, status, headers } => {
                let accepted = publish_head(&client.shared, &pending.ticket, status, headers);
                completion.response(accepted);
            }
            Kind::Redirect { mut completion, request } => {
                let prepared = pending.jar.apply_request(request.as_object());
                let current = client
                    .shared
                    .lock()
                    .is_ok_and(|shared| !shared.closed && shared.matches(&pending.ticket));
                match prepared {
                    Ok(true) if current => completion.redirect(request.as_object()),
                    Ok(false) if current => install(
                        &client.shared,
                        Pending {
                            ticket: pending.ticket,
                            jar: pending.jar,
                            receipt: pending.receipt,
                            kind: Kind::Redirect { completion, request },
                        },
                    ),
                    _ => client.reject(pending.ticket.request),
                }
            }
            Kind::Socket { task, status, headers } => {
                if !publish_head(&client.shared, &pending.ticket, status, headers) {
                    continue;
                }
                let initial = client
                    .shared
                    .lock()
                    .ok()
                    .and_then(|mut shared| shared.socket_initial.remove(&pending.ticket.task));
                if let Some(initial) = initial
                    && websocket::send_initial(
                        client.shared.clone(),
                        task.clone(),
                        pending.ticket.clone(),
                        initial,
                    )
                    .is_err()
                {
                    client.reject(pending.ticket.request);
                    continue;
                }
                websocket::receive(client.shared.clone(), task);
            }
            Kind::Terminal { part } => {
                if let Ok(mut shared) = client.shared.lock()
                    && !shared.closed
                    && shared.matches(&pending.ticket)
                {
                    shared.terminal(pending.ticket.task, part);
                }
            }
        }
    }
}
fn publish_head(state: &Arc<Mutex<Replies>>, ticket: &TaskTicket, status: u16, headers: Vec<Header>) -> bool {
    let Ok(mut shared) = state.lock() else { return false };
    if shared.closed || !shared.matches(ticket) {
        return false;
    }
    let Some(active) = shared.active.get_mut(&ticket.task) else { return false };
    if Instant::now() >= active.deadline {
        shared.terminal(ticket.task, ResponsePart::Error { reason: NetworkFailure::Timeout });
        return false;
    }
    active.headed = true;
    shared
        .messages
        .push_back(Response { request: ticket.request, part: ResponsePart::Head { status, headers } });
    true
}

#[cfg(test)]
mod tests;
