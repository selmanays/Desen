//! Real item-end/failure notifications, owned for exactly one player item.
use super::super::{
    ffi,
    objc::{
        ClassBuilder, ClassRef, Error, Id, Sel, autoreleasepool, ivar_offset, method, sel, send, send_super,
    },
};
use super::seek::Lifetime;
use super::time::CMTime;
use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
type Obj = *mut ffi::Object;
const IVAR: &CStr = c"desenMediaEvents";
static CLASS: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();
#[derive(Default)]
pub(crate) struct Signals {
    pub lifetime: Arc<Lifetime>,
    pub ended: Mutex<Option<CMTime>>,
    pub failed: AtomicBool,
    #[cfg(feature = "native-tests")]
    pub end_receipts: std::sync::atomic::AtomicU64,
}
pub(crate) struct Events {
    object: Id<ffi::Object>,
    center: Id<ffi::Object>,
    pub signals: Arc<Signals>,
}
impl Events {
    pub(crate) fn new(item: Obj, lifetime: Arc<Lifetime>) -> Result<Self, Error> {
        let (class, offset) = class()?;
        // SAFETY: NSObject +new returns an owned object with zeroed ivars.
        let object: Id<ffi::Object> = unsafe { Id::from_owned(send(class.as_object(), sel!(c"new"), ())) }
            .ok_or(Error::Nil("media event observer"))?;
        let signals = Arc::new(Signals {
            lifetime,
            ended: Mutex::new(None),
            failed: AtomicBool::new(false),
            #[cfg(feature = "native-tests")]
            end_receipts: std::sync::atomic::AtomicU64::new(0),
        });
        // SAFETY: this new object's pointer ivar owns exactly this Box.
        unsafe {
            object
                .as_ptr()
                .byte_offset(offset)
                .cast::<*mut Arc<Signals>>()
                .write(Box::into_raw(Box::new(signals.clone())));
        }
        let center_class = ClassRef::get(c"NSNotificationCenter")?;
        // SAFETY: defaultCenter returns a live +0 Foundation object.
        let center: Id<ffi::Object> =
            unsafe { Id::retain(send(center_class.as_object(), sel!(c"defaultCenter"), ())) }
                .ok_or(Error::Nil("notification center"))?;
        // SAFETY: selector callbacks have one object argument. These are the
        // real AVPlayerItem notifications, scoped to the actual retained item.
        unsafe {
            send::<_, ()>(
                center.as_ptr(),
                sel!(c"addObserver:selector:name:object:"),
                (
                    object.as_ptr(),
                    sel!(c"desenMediaEnded:"),
                    ffi::AVPlayerItemDidPlayToEndTimeNotification,
                    item,
                ),
            );
            send::<_, ()>(
                center.as_ptr(),
                sel!(c"addObserver:selector:name:object:"),
                (
                    object.as_ptr(),
                    sel!(c"desenMediaFailed:"),
                    ffi::AVPlayerItemFailedToPlayToEndTimeNotification,
                    item,
                ),
            );
        }
        Ok(Self { object, center, signals })
    }
}
impl Drop for Events {
    fn drop(&mut self) {
        // SAFETY: both objects are live; removeObserver ends both item-scoped
        // registrations before the observer's owned reference can be released.
        unsafe {
            send::<_, ()>(self.center.as_ptr(), sel!(c"removeObserver:"), (self.object.as_ptr(),));
        }
    }
}
fn class() -> Result<(ClassRef, isize), Error> {
    CLASS
        .get_or_init(|| {
            let mut builder = ClassBuilder::new(c"DesenMediaEvents", ClassRef::get(c"NSObject")?)?;
            builder.add_ivar::<*mut c_void>(IVAR)?;
            for m in [
                method(c"dealloc", dealloc as extern "C" fn(Obj, Sel)),
                method(c"desenMediaEnded:", ended as extern "C" fn(Obj, Sel, Obj)),
                method(c"desenMediaFailed:", failed as extern "C" fn(Obj, Sel, Obj)),
            ] {
                // SAFETY: the IMP and declared NSObject/notification selector types match.
                unsafe {
                    builder.add_method(&m)?;
                }
            }
            let c = builder.register();
            Ok((c, ivar_offset(c, IVAR)?))
        })
        .clone()
}
fn signals(this: Obj) -> Option<Arc<Signals>> {
    let (_, offset) = class().ok()?;
    // SAFETY: the callback has a live registered observer with our Box ivar.
    let pointer = unsafe { this.byte_offset(offset).cast::<*mut Arc<Signals>>().read() };
    // SAFETY: this live observer owns the non-null Box<Arc<Signals>> for the callback; clone only increments the Arc
    // count and shared fields use mutex/atomics.
    (!pointer.is_null()).then(|| unsafe { (*pointer).clone() })
}
extern "C" fn ended(this: Obj, _: Sel, notification: Obj) {
    // Native notification delivery owns its caller thread and pool. Keep
    // the +0 object getter and its copied time inside this callback pool.
    autoreleasepool(|| {
        if let Some(signals) = signals(this)
            && !signals.lifetime.closed.load(Ordering::Acquire)
        {
            #[cfg(feature = "native-tests")]
            signals.end_receipts.fetch_add(1, Ordering::AcqRel);
            // SAFETY: this real notification is registered for the actual item;
            // its currentTime records the endpoint on the item's real timebase.
            let item: Obj = unsafe { send(notification, sel!(c"object"), ()) };
            if !item.is_null() {
                // SAFETY: notification.object was checked non-null and is the registered AVPlayerItem; currentTime returns
                // the exact repr(C) CMTime through the typed send ABI.
                let time: CMTime = unsafe { send(item, sel!(c"currentTime"), ()) };
                if let Ok(mut end) = signals.ended.lock() {
                    *end = Some(time);
                }
            }
        }
    });
}
extern "C" fn failed(this: Obj, _: Sel, _: Obj) {
    if let Some(signals) = signals(this)
        && !signals.lifetime.closed.load(Ordering::Acquire)
    {
        signals.failed.store(true, Ordering::Release);
    }
}
extern "C" fn dealloc(this: Obj, _: Sel) {
    if let Ok((_, offset)) = class() {
        // SAFETY: dealloc runs exactly once for the object's unique ivar Box.
        let pointer = unsafe { this.byte_offset(offset).cast::<*mut Arc<Signals>>().read() };
        if !pointer.is_null() {
            // SAFETY: the registered observer dealloc owns this one Box pointer from Events::new; it is not freed until
            // reconstructing it here, after callbacks stop retaining the receiver.
            unsafe {
                drop(Box::from_raw(pointer));
            }
        }
    }
    if let Ok(parent) = ClassRef::get(c"NSObject") {
        // SAFETY: continue the inherited deallocation exactly once.
        unsafe {
            send_super::<_, ()>(this, parent, sel!(c"dealloc"), ());
        }
    }
}

#[cfg(feature = "native-tests")]
impl Events {
    pub(crate) fn native_object(&self) -> Obj {
        self.object.as_ptr()
    }
}
