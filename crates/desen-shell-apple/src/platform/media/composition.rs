//! AVFoundation builds the actual video composition asynchronously from
//! asset track geometry/timing. This preserves preferred transforms and
//! avoids guessed frame size, frame rate or synchronous main-thread loading.
use super::super::{
    block, ffi,
    objc::{ClassBuilder, ClassRef, Error, Id, Sel, bool_of, ivar_offset, method, sel, send, send_super},
};
use super::seek::Lifetime;
use std::ffi::{CStr, c_void};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
type Obj = *mut ffi::Object;
const IVAR: &CStr = c"desenVideoComposition";
static CLASS: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();
struct ImmutableComposition(Obj);
// SAFETY: AVVideoComposition is the immutable result of the SDK's Sendable
// completion. Only retain/release occurs off-main; all property use and
// attachment to a player item happens after the main-thread mailbox take.
unsafe impl Send for ImmutableComposition {}
impl Drop for ImmutableComposition {
    fn drop(&mut self) {
        // SAFETY: this mailbox owns the non-null +1 retained composition; Drop releases that receipt once without
        // accessing mutable composition properties.
        unsafe {
            ffi::objc_release(self.0);
        }
    }
}
struct State {
    lifetime: Arc<Lifetime>,
    result: Mutex<Option<Result<ImmutableComposition, Error>>>,
}
pub(crate) struct Request {
    _keeper: Id<ffi::Object>,
    state: Arc<State>,
}
impl Request {
    pub(crate) fn start(asset: Obj, lifetime: Arc<Lifetime>) -> Result<Self, Error> {
        let (class, offset) = class()?;
        // SAFETY: the registered NSObject subclass +new method has no arguments and returns a +1 object with zeroed,
        // pointer-aligned ivars; Id takes that owner.
        let keeper: Id<ffi::Object> = unsafe { Id::from_owned(send(class.as_object(), sel!(c"new"), ())) }
            .ok_or(Error::Nil("video composition owner"))?;
        let state = Arc::new(State { lifetime, result: Mutex::new(None) });
        // SAFETY: offset belongs to this registered class and addresses its pointer-sized ivar; the new live keeper
        // takes this Box<Arc<State>> until dealloc.
        unsafe {
            keeper
                .as_ptr()
                .byte_offset(offset)
                .cast::<*mut Arc<State>>()
                .write(Box::into_raw(Box::new(state.clone())));
        }
        let composition = ClassRef::get(c"AVVideoComposition")?;
        let selector = sel!(c"videoCompositionWithPropertiesOfAsset:completionHandler:");
        // SAFETY: query the actual class method before invoking a versioned
        // SDK API. Missing support is reported, never simulated or replaced
        // by fabricated track dimensions/timing.
        if !bool_of(unsafe {
            send::<_, ffi::BOOL>(composition.as_object(), sel!(c"respondsToSelector:"), (selector,))
        }) {
            return Err(Error::Unavailable("asynchronous video composition"));
        }
        // SAFETY: the retained keeper owns synchronized Arc state; the two-object completion block retains it for every
        // native copy, and the checked class selector accepts (AVAsset*, block) with void return.
        unsafe {
            block::with_completion(keeper.as_ptr(), 0, completed, |completion| {
                send::<_, ()>(composition.as_object(), selector, (asset, completion))
            });
        }
        Ok(Self { _keeper: keeper, state })
    }
    pub(crate) fn take(&self) -> Option<Result<Id<ffi::Object>, Error>> {
        let result = self.state.result.lock().ok()?.take()?;
        Some(result.and_then(|composition| {
            let pointer = composition.0;
            std::mem::forget(composition);
            // SAFETY: transfer the exact +1 receipt from the immutable
            // callback mailbox into the main-thread native owner.
            unsafe { Id::from_owned(pointer) }.ok_or(Error::Nil("retained video composition"))
        }))
    }
}
fn class() -> Result<(ClassRef, isize), Error> {
    CLASS
        .get_or_init(|| {
            let mut builder = ClassBuilder::new(c"DesenVideoComposition", ClassRef::get(c"NSObject")?)?;
            builder.add_ivar::<*mut c_void>(IVAR)?;
            // SAFETY: NSObject dealloc has ABI void(id, SEL); this extern C function matches and the class is
            // registered only after installing that method.
            unsafe {
                builder.add_method(&method(c"dealloc", dealloc as extern "C" fn(Obj, Sel)))?;
            }
            let c = builder.register();
            Ok((c, ivar_offset(c, IVAR)?))
        })
        .clone()
}
fn state(this: Obj) -> Option<Arc<State>> {
    let (_, offset) = class().ok()?;
    // SAFETY: the completion block retains this registered keeper; its class offset points to the initialized
    // Box<Arc<State>> ivar until dealloc.
    let raw = unsafe { this.byte_offset(offset).cast::<*mut Arc<State>>().read() };
    // SAFETY: a non-null ivar is the keeper-owned Box<Arc<State>>; cloning its Arc extends the synchronized state
    // beyond this callback without moving native mutable owners.
    (!raw.is_null()).then(|| unsafe { (*raw).clone() })
}
extern "C" fn completed(kept: Obj, _: usize, composition: Obj, error: Obj) {
    let Some(state) = state(kept) else { return };
    if state.lifetime.closed.load(Ordering::Acquire) {
        return;
    }
    let result = if !error.is_null() || composition.is_null() {
        Err(Error::Unavailable("native asset video composition failed"))
    } else {
        // SAFETY: completion arguments are live; retain the immutable result
        // before the framework's autorelease/callback lifetime ends.
        Ok(ImmutableComposition(unsafe { ffi::objc_retain(composition) }))
    };
    if let Ok(mut slot) = state.result.lock()
        && !state.lifetime.closed.load(Ordering::Acquire)
    {
        *slot = Some(result);
    }
}
extern "C" fn dealloc(this: Obj, _: Sel) {
    if let Ok((_, offset)) = class() {
        // SAFETY: this registered keeper is in its sole dealloc invocation; the offset addresses the same initialized
        // Box pointer written by Request::start.
        let raw = unsafe { this.byte_offset(offset).cast::<*mut Arc<State>>().read() };
        if !raw.is_null() {
            // SAFETY: this non-null pointer came from Box::into_raw once; dealloc reconstructs and drops that one Box
            // before the receiver storage is released.
            unsafe {
                drop(Box::from_raw(raw));
            }
        }
    }
    if let Ok(parent) = ClassRef::get(c"NSObject") {
        // SAFETY: NSObject is this registered subclass direct superclass; void dealloc is forwarded once after
        // releasing its own Box ivar.
        unsafe {
            send_super::<_, ()>(this, parent, sel!(c"dealloc"), ());
        }
    }
}

#[cfg(feature = "native-tests")]
impl Request {
    pub(crate) fn native_object(&self) -> Obj {
        self._keeper.as_ptr()
    }
}
