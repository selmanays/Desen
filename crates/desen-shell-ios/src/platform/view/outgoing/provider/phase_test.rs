//! Neutral real NSItemProvider observation; never a fabricated native session.
use super::super::super::super::foundation::{NSDate, NSRunLoop};
use super::*;
use std::time::{Duration, Instant};

type ResultSlot = Mutex<Option<(Option<Vec<u8>>, bool)>>;

#[repr(transparent)]
#[derive(Clone, Copy)]
struct Completion(*mut CompletionLiteral);
// SAFETY: loadDataRepresentation receives an Objective-C @? completion block.
unsafe impl Encode for Completion {
    const ENCODING: &'static str = "@?";
}
#[repr(C)]
struct CompletionDescriptor {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(*mut CompletionLiteral, *const CompletionLiteral),
    dispose: unsafe extern "C" fn(*const CompletionLiteral),
    signature: *const c_char,
}
// SAFETY: immutable function pointers and static C signature only.
unsafe impl Sync for CompletionDescriptor {}
#[repr(C)]
struct CompletionLiteral {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(*mut CompletionLiteral, Id_, Id_),
    descriptor: *const CompletionDescriptor,
    observed: *const ResultSlot,
}
static COMPLETION_DESCRIPTOR: CompletionDescriptor = CompletionDescriptor {
    reserved: 0,
    size: std::mem::size_of::<CompletionLiteral>(),
    copy: copy_completion,
    dispose: dispose_completion,
    signature: c"v24@?0@8@16".as_ptr(),
};
unsafe extern "C" fn copy_completion(dst: *mut CompletionLiteral, src: *const CompletionLiteral) {
    // SAFETY: every actual block heap copy retains this thread-safe result slot.
    unsafe {
        (*dst).observed = (*src).observed;
        Arc::increment_strong_count((*dst).observed);
    }
}
unsafe extern "C" fn dispose_completion(block: *const CompletionLiteral) {
    // SAFETY: balances only that runtime heap copy's retain.
    unsafe {
        drop(Arc::from_raw((*block).observed));
    }
}
unsafe extern "C" fn completed(block: *mut CompletionLiteral, data: Id_, error: Id_) {
    // SAFETY: actual completion's NSData remains live during this call; bytes
    // are copied into the result slot before the platform can release it.
    let bytes = unsafe {
        if data.is_null() {
            None
        } else {
            let length: usize = send(data, sel!(c"length"), ());
            let raw: *const c_void = send(data, sel!(c"bytes"), ());
            if length == 0 {
                Some(Vec::new())
            } else if raw.is_null() {
                None
            } else {
                Some(std::slice::from_raw_parts(raw.cast::<u8>(), length).to_vec())
            }
        }
    };
    // SAFETY: platform copied the completion block and owns its Arc capture.
    let slot = unsafe { &*(*block).observed };
    if let Ok(mut result) = slot.lock() {
        *result = Some((bytes, !error.is_null()));
    }
}

pub(crate) fn observe() -> Result<(Option<Vec<u8>>, bool, u8), String> {
    let phase = Arc::new(AtomicU8::new(0));
    let mut providers =
        items(Some("pending alpha βeta\0\u{feff}end".into()), Vec::new(), &Files::new(), phase.clone())
            .map_err(|error| error.to_string())?;
    if providers.len() != 1 {
        return Err("the actual text provider was not constructed".into());
    }
    let provider = providers.remove(0);
    let identifier = NSString::new("public.utf8-plain-text").map_err(|error| error.to_string())?;
    let observed = Arc::new(Mutex::new(None));
    let raw = Arc::into_raw(observed.clone());
    let mut literal = CompletionLiteral {
        isa: std::ptr::addr_of!(ffi::_NSConcreteStackBlock).cast(),
        flags: (1 << 25) | (1 << 30),
        reserved: 0,
        invoke: completed,
        descriptor: &COMPLETION_DESCRIPTOR,
        observed: raw,
    };
    // SAFETY: actual NSItemProvider's documented NSData/NSError callback;
    // Foundation copies this block, with no drag session or touch involved.
    let progress = unsafe {
        let progress: Id_ = send(
            provider.as_object(),
            sel!(c"loadDataRepresentationForTypeIdentifier:completionHandler:"),
            (identifier.as_object(), Completion(&mut literal)),
        );
        Id::<Object>::retain(progress)
    };
    // SAFETY: release only the temporary stack capture after the native call.
    unsafe {
        drop(Arc::from_raw(raw));
    }
    let run_loop = NSRunLoop::main().map_err(|error| error.to_string())?;
    let limit = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(result) = observed.lock().map_err(|_| "native result slot poisoned")?.take() {
            return Ok((result.0, result.1, phase.load(Ordering::Acquire)));
        }
        if Instant::now() >= limit {
            if let Some(progress) = progress {
                // SAFETY: actual NSProgress from the same native load call.
                unsafe {
                    send::<_, ()>(progress.as_object(), sel!(c"cancel"), ());
                }
            }
            return Err("the actual NSItemProvider callback did not complete within the bounded check".into());
        }
        let deadline = NSDate::from_now(0.01).map_err(|error| error.to_string())?;
        // SAFETY: existing main run loop, with a real bounded NSDate deadline.
        unsafe {
            send::<_, ()>(run_loop.as_object(), sel!(c"runUntilDate:"), (deadline.as_object(),));
        }
    }
}
