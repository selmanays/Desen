//! NSURLSessionWebSocketTask messages with one outstanding read and one
//! unread delivery per task. Each completion owns its actual task ticket.
use super::*;
use std::ffi::{c_char, c_void};
use std::sync::Arc;

struct Context {
    state: Arc<Mutex<Replies>>,
    ticket: TaskTicket,
    reading: Option<Arc<()>>,
    task: Id<NSURLSessionTask>,
}
// SAFETY: NSURLSessionTask is Foundation's sendable network task, never a
// UI object. The task is retained, only thread-safe task methods are read,
// and all Rust reply state is behind its mutex. No view/client is borrowed.
unsafe impl Send for Context {}
// SAFETY: the same immutable Foundation task and mutex-protected state
// may be observed by both the send and receive completion queues.
unsafe impl Sync for Context {}

#[repr(C)]
struct Descriptor {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(*mut Literal, *const Literal),
    dispose: unsafe extern "C" fn(*const Literal),
    signature: *const c_char,
}
#[repr(C)]
struct Literal {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: *const c_void,
    descriptor: *const Descriptor,
    context: *const Context,
}
#[repr(transparent)]
#[derive(Clone, Copy)]
struct Completion(*mut Literal);
// SAFETY: an Objective-C block pointer has @? encoding.
unsafe impl Encode for Completion {
    const ENCODING: &'static str = "@?";
}
// SAFETY: immutable descriptors point only to static functions/signatures.
unsafe impl Sync for Descriptor {}
static READ: Descriptor =
    Descriptor { reserved: 0, size: size_of::<Literal>(), copy, dispose, signature: c"v24@?0@8@16".as_ptr() };
static SENT: Descriptor =
    Descriptor { reserved: 0, size: size_of::<Literal>(), copy, dispose, signature: c"v16@?0@8".as_ptr() };
unsafe extern "C" fn copy(dst: *mut Literal, src: *const Literal) {
    // SAFETY: Block_copy has copied the literal; each heap copy owns one
    // additional strong reference until its matching dispose helper.
    unsafe {
        (*dst).context = (*src).context;
        Arc::increment_strong_count((*dst).context);
    }
}
unsafe extern "C" fn dispose(block: *const Literal) {
    // SAFETY: exactly one release per heap copy; the stack uses its own Arc.
    unsafe {
        Arc::decrement_strong_count((*block).context);
    }
}
fn with_block<R>(
    context: Arc<Context>,
    descriptor: &'static Descriptor,
    invoke: *const c_void,
    f: impl FnOnce(Completion) -> R,
) -> R {
    let mut literal = Literal {
        isa: std::ptr::addr_of!(super::super::ffi::_NSConcreteStackBlock).cast(),
        flags: (1 << 25) | (1 << 30),
        reserved: 0,
        invoke,
        descriptor,
        context: Arc::as_ptr(&context),
    };
    // The Arc remains alive across the synchronous call. Foundation copies
    // an escaping block using copy/dispose; cancellation also releases it.
    f(Completion(&mut literal))
}

pub(super) fn receive(state: Arc<Mutex<Replies>>, task: Id<NSURLSessionTask>) {
    let native = task_id(task.as_object());
    let ticket = {
        let Ok(mut replies) = state.lock() else { return };
        if replies.closed
            || !replies.sockets.contains(&native)
            || replies.socket_reads.contains_key(&native)
            || !replies.active.get(&native).is_some_and(|active| active.headed)
        {
            return;
        }
        let Some(ticket) = replies.ticket(native) else { return };
        let reading = Arc::new(());
        replies.socket_reads.insert(native, reading.clone());
        (ticket, reading)
    };
    let context = Arc::new(Context { state, ticket: ticket.0, reading: Some(ticket.1), task });
    let task = context.task.as_object();
    with_block(context, &READ, read as *const c_void, |completion| {
        // SAFETY: SDK NSURLSession.h declares void (^)(message,error).
        unsafe {
            send::<_, ()>(task, sel!(c"receiveMessageWithCompletionHandler:"), (completion,));
        }
    });
}

pub(super) fn send_initial(
    state: Arc<Mutex<Replies>>,
    task: Id<NSURLSessionTask>,
    ticket: TaskTicket,
    bytes: Vec<u8>,
) -> Result<(), Error> {
    let text =
        std::str::from_utf8(&bytes).map_err(|_| Error::Nil("the WebSocket initial message is not UTF-8"))?;
    let string = NSString::new(text)?;
    let class = ClassRef::get(c"NSURLSessionWebSocketMessage")?;
    // SAFETY: alloc/initWithString: creates an owned text message.
    let raw: Obj = unsafe { send(class.as_object(), sel!(c"alloc"), ()) };
    // SAFETY: initializes the unique alloc result with a live NSString.
    let raw: Obj = unsafe { send(raw, sel!(c"initWithString:"), (string.as_object(),)) };
    // SAFETY: init returned the owned message or nil.
    let message = unsafe { Id::<Object>::from_owned(raw) }.ok_or(Error::Nil("WebSocket initial message"))?;
    let context = Arc::new(Context { state, ticket, reading: None, task });
    let task = context.task.as_object();
    with_block(context, &SENT, sent as *const c_void, |completion| {
        // SAFETY: SDK declares void (^)(NSError *), distinct from READ.
        unsafe {
            send::<_, ()>(task, sel!(c"sendMessage:completionHandler:"), (message.as_object(), completion));
        }
    });
    Ok(())
}

fn live(replies: &Replies, context: &Context) -> bool {
    replies.matches(&context.ticket) && replies.sockets.contains(&context.ticket.task)
}
fn terminal(context: &Context, normal: bool) {
    if let Ok(mut replies) = context.state.lock()
        && !replies.closed
        && live(&replies, context)
    {
        replies.terminal(
            context.ticket.task,
            if normal { ResponsePart::End } else { ResponsePart::Error { reason: NetworkFailure::Network } },
        );
    }
}
unsafe extern "C" fn sent(block: *const Literal, error: Obj) {
    // SAFETY: Foundation invokes the live one-object block once.
    let context = unsafe { &*(*block).context };
    if !error.is_null() {
        terminal(context, false);
    }
}
unsafe extern "C" fn read(block: *const Literal, message: Obj, error: Obj) {
    // SAFETY: Foundation invokes the live two-object block once.
    let context = unsafe { &*(*block).context };
    let current = context.state.lock().is_ok_and(|replies| {
        !replies.closed
            && live(&replies, context)
            && context.reading.as_ref().is_some_and(|captured| {
                replies
                    .socket_reads
                    .get(&context.ticket.task)
                    .is_some_and(|current| Arc::ptr_eq(current, captured))
            })
    });
    if !current {
        return;
    }
    if !error.is_null() || message.is_null() {
        // A normal close may arrive at the pending receive before the close
        // delegate. Read its actual task code, rather than assuming EOF.
        // SAFETY: this context retains the actual sendable WebSocket task.
        let code: isize = unsafe { send(context.task.as_object(), sel!(c"closeCode"), ()) };
        terminal(context, code == 1000);
        return;
    }
    let bytes = message_bytes(message);
    let Ok(mut replies) = context.state.lock() else { return };
    if replies.closed
        || !live(&replies, context)
        || !context.reading.as_ref().is_some_and(|captured| {
            replies
                .socket_reads
                .get(&context.ticket.task)
                .is_some_and(|current| Arc::ptr_eq(current, captured))
        })
    {
        return;
    }
    replies.socket_reads.remove(&context.ticket.task);
    match bytes {
        Some(bytes) => {
            replies
                .messages
                .push_back(Response { request: context.ticket.request, part: ResponsePart::Chunk { bytes } });
            replies.socket_ready.insert(context.ticket.task);
        }
        None => {
            replies.terminal(context.ticket.task, ResponsePart::Error { reason: NetworkFailure::Network })
        }
    }
}

fn message_bytes(message: Obj) -> Option<Vec<u8>> {
    // SAFETY: Foundation supplied a live NSURLSessionWebSocketMessage;
    // type==0 is data, type==1 is string (NSURLSession.h). UTF-8 conversion
    // is exact; an unrepresentable NSString does not become lossy JSON.
    let kind: isize = unsafe { send(message, sel!(c"type"), ()) };
    let data: Obj = match kind {
        // SAFETY: the data getter returns live NSData for a data message.
        0 => unsafe { send(message, sel!(c"data"), ()) },
        1 => {
            // SAFETY: the string getter returns live NSString for text.
            let string: Obj = unsafe { send(message, sel!(c"string"), ()) };
            if string.is_null() {
                return None;
            }
            // SAFETY: UTF-8 NSStringEncoding is NSUInteger 4 in Foundation.
            unsafe { send(string, sel!(c"dataUsingEncoding:"), (4usize,)) }
        }
        _ => return None,
    };
    if data.is_null() {
        return None;
    }
    // SAFETY: data is the live NSData returned by the getter/conversion.
    let length: usize = unsafe { send(data, sel!(c"length"), ()) };
    if length > RESPONSE_LIMIT {
        return None;
    }
    if length == 0 {
        return Some(Vec::new());
    }
    // SAFETY: NSData bytes stays alive for this callback.
    let bytes: *const c_void = unsafe { send(data, sel!(c"bytes"), ()) };
    if bytes.is_null() {
        return None;
    }
    // SAFETY: NSData owns length initialized bytes for the callback.
    Some(unsafe { std::slice::from_raw_parts(bytes.cast::<u8>(), length) }.to_vec())
}
