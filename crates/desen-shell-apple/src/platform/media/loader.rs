//! AVAssetResourceLoader over the host's real immutable File grant.
//! Requests run on one native serial queue; bounded positioned reads never
//! materialize a whole local file or choose a user-supplied filesystem path.
use super::super::ffi::BOOL;
use super::super::{
    ffi,
    foundation::NSString,
    objc::{
        ClassBuilder, ClassRef, Error, Id, Message, Sel, bool_of, ivar_offset, method, protocol_method_types,
        sel, send, send_super, strip_offsets, to_bool,
    },
};
use super::seek::Lifetime;
use desen_shell_native::files::GrantReader;
use std::ffi::{CStr, c_void};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
type Obj = *mut ffi::Object;
const IVAR: &CStr = c"desenMediaGrant";
const CHUNK: usize = 64 * 1024;
static CLASS: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();
pub(crate) struct ValidatedSource {
    reader: GrantReader,
    start: u64,
    prefix: Vec<u8>,
    size: u64,
    mime: &'static str,
}
impl ValidatedSource {
    pub(crate) fn new(size: u64, reader: GrantReader) -> Result<Self, Error> {
        let admitted =
            desen_shell::media_admission::inspect(size, |offset, bytes| reader.read_at(offset, bytes))
                .map_err(|error| Error::Unavailable(error.0))?;
        let length = admitted
            .end
            .checked_sub(admitted.start)
            .filter(|_| admitted.end <= size)
            .ok_or(Error::Unavailable("invalid admitted media window"))?;
        let size = length
            .checked_add(admitted.prefix.len() as u64)
            .ok_or(Error::Unavailable("admitted media view overflow"))?;
        Ok(Self {
            reader,
            start: admitted.start,
            prefix: admitted.prefix,
            size,
            mime: admitted.format.mime_type(),
        })
    }
}
struct State {
    reader: GrantReader,
    start: u64,
    prefix: Vec<u8>,
    size: u64,
    mime: String,
    expected_url: String,
    lifetime: Arc<Lifetime>,
    failure: Mutex<Option<String>>,
}
pub(crate) struct LocalAsset {
    pub asset: Id<ffi::Object>,
    _delegate: Id<ffi::Object>,
    queue: *mut c_void,
    state: Arc<State>,
}
impl LocalAsset {
    pub(crate) fn new(id: u64, source: ValidatedSource, lifetime: Arc<Lifetime>) -> Result<Self, Error> {
        let ValidatedSource { reader, start, prefix, size, mime } = source;
        if size > i64::MAX as u64 {
            return Err(Error::Unavailable("media length exceeds AVFoundation's signed range"));
        }
        let (class, offset) = class()?;
        // SAFETY: +new returns an owned object with zeroed registered ivars.
        let delegate: Id<ffi::Object> = unsafe { Id::from_owned(send(class.as_object(), sel!(c"new"), ())) }
            .ok_or(Error::Nil("media grant delegate"))?;
        let state = Arc::new(State {
            reader,
            start,
            prefix,
            size,
            mime: mime.into(),
            expected_url: format!("desen-media://grant/{id}"),
            lifetime,
            failure: Mutex::new(None),
        });
        // SAFETY: the pointer ivar owns one Box until delegate dealloc.
        unsafe {
            delegate
                .as_ptr()
                .byte_offset(offset)
                .cast::<*mut Arc<State>>()
                .write(Box::into_raw(Box::new(state.clone())));
        }
        // SAFETY: NULL attr requests a serial queue. Its create owner is
        // released only after the asset's weak delegate has been detached.
        let queue = unsafe { ffi::dispatch_queue_create(c"desen.media.file".as_ptr(), std::ptr::null()) };
        if queue.is_null() {
            return Err(Error::Nil("media file queue"));
        }
        let result = (|| {
            let components_class = ClassRef::get(c"NSURLComponents")?;
            // SAFETY: NSURLComponents +new takes no arguments and returns a +1 object; Id owns it throughout the
            // setters and URL getter below.
            let components = unsafe {
                Id::<ffi::Object>::from_owned(send(components_class.as_object(), sel!(c"new"), ()))
            }
            .ok_or(Error::Nil("media grant URL components"))?;
            let scheme = NSString::new("desen-media")?;
            let host = NSString::new("grant")?;
            let path = NSString::new(&format!("/{id}"))?;
            // SAFETY: these setters copy actual source metadata. The custom
            // URL is an internal capability locator, never a package asset.
            unsafe {
                send::<_, ()>(components.as_ptr(), sel!(c"setScheme:"), (scheme.as_object(),));
                send::<_, ()>(components.as_ptr(), sel!(c"setHost:"), (host.as_object(),));
                send::<_, ()>(components.as_ptr(), sel!(c"setPath:"), (path.as_object(),));
            }
            // SAFETY: the retained NSURLComponents receiver implements URL with an object-pointer result; its
            // autoreleased NSURL remains live in the enclosing native pool through asset initialization.
            let url: Obj = unsafe { send(components.as_ptr(), sel!(c"URL"), ()) };
            if url.is_null() {
                return Err(Error::Nil("media grant URL"));
            }
            let asset_class = ClassRef::get(c"AVURLAsset")?;
            // SAFETY: AVURLAsset alloc returns a +1 allocated receiver for the matching initWithURL:options: call,
            // whose result is adopted below.
            let allocated: Obj = unsafe { send(asset_class.as_object(), sel!(c"alloc"), ()) };
            let options = super::asset_options()?;
            // SAFETY: allocated is an AVURLAsset alloc receipt; initWithURL:options: takes live NSURL/NSDictionary
            // pointers and returns the +1 initialized asset adopted by Id.
            let asset: Id<ffi::Object> = unsafe {
                Id::from_owned(send(allocated, sel!(c"initWithURL:options:"), (url, options.as_ptr())))
            }
            .ok_or(Error::Nil("AVURLAsset"))?;
            // SAFETY: the retained AVURLAsset implements resourceLoader with an AVAssetResourceLoader* +0 result; the
            // asset stays owned through delegate installation.
            let loader: Obj = unsafe { send(asset.as_ptr(), sel!(c"resourceLoader"), ()) };
            if loader.is_null() {
                return Err(Error::Nil("AVAssetResourceLoader"));
            }
            // SAFETY: delegate and dispatch queue are retained by this owner;
            // AVFoundation holds its delegate weakly, per the installed SDK.
            unsafe {
                send::<_, ()>(loader, sel!(c"setDelegate:queue:"), (delegate.as_ptr(), queue));
            }
            Ok(asset)
        })();
        match result {
            Ok(asset) => Ok(Self { asset, _delegate: delegate, queue, state }),
            Err(error) => {
                // SAFETY: queue owns the successful dispatch_queue_create receipt and has not escaped on this error
                // path; dispatch_release consumes that one create reference.
                unsafe {
                    ffi::dispatch_release(queue);
                }
                Err(error)
            }
        }
    }
    pub(crate) fn cancel(&self) {
        self.state.lifetime.closed.store(true, Ordering::Release);
        // SAFETY: the owned asset is still live; cancellation does not release it.
        unsafe {
            send::<_, ()>(self.asset.as_ptr(), sel!(c"cancelLoading"), ());
        }
    }
    pub(crate) fn failure(&self) -> Option<String> {
        self.state.failure.lock().ok()?.clone()
    }
}
impl Drop for LocalAsset {
    fn drop(&mut self) {
        self.state.lifetime.closed.store(true, Ordering::Release);
        // SAFETY: the live asset's loader is detached before queue/delegate
        // owners are released. Cancellation aborts any native pending reads.
        unsafe {
            let loader: Obj = send(self.asset.as_ptr(), sel!(c"resourceLoader"), ());
            send::<_, ()>(
                loader,
                sel!(c"setDelegate:queue:"),
                (std::ptr::null_mut::<ffi::Object>(), std::ptr::null_mut::<c_void>()),
            );
            send::<_, ()>(self.asset.as_ptr(), sel!(c"cancelLoading"), ());
            ffi::dispatch_release(self.queue);
        }
    }
}
fn class() -> Result<(ClassRef, isize), Error> {
    CLASS
        .get_or_init(|| {
            // SAFETY: the compiled SDK @protocol reference has loaded-image lifetime.
            if unsafe { ffi::desen_asset_resource_loader_protocol() }.is_null() {
                return Err(Error::MissingProtocol(c"AVAssetResourceLoaderDelegate"));
            }
            let mut builder = ClassBuilder::new(c"DesenMediaGrant", ClassRef::get(c"NSObject")?)?;
            builder.add_ivar::<*mut c_void>(IVAR)?;
            builder.add_protocol(c"AVAssetResourceLoaderDelegate")?;
            for m in [
                method(c"dealloc", dealloc as extern "C" fn(Obj, Sel)),
                method(
                    c"resourceLoader:shouldWaitForLoadingOfRequestedResource:",
                    load as extern "C" fn(Obj, Sel, Obj, Obj) -> BOOL,
                ),
            ] {
                // SAFETY: the declaration/IMP uses the installed protocol's exact BOOL signature.
                unsafe {
                    builder.add_method(&m)?;
                }
            }
            let c = builder.register();
            Ok((c, ivar_offset(c, IVAR)?))
        })
        .clone()
}
pub(crate) fn check_delegate() -> Result<(), String> {
    let (class, _) = class().map_err(|e| e.to_string())?;
    let selector = c"resourceLoader:shouldWaitForLoadingOfRequestedResource:";
    let actual = super::super::objc::inherited_method_types(class, selector)
        .ok_or("missing media resource loader method")?;
    let expected = protocol_method_types(c"AVAssetResourceLoaderDelegate", selector, false)
        .ok_or("missing installed media loader protocol metadata")?;
    if strip_offsets(&actual) != strip_offsets(&expected) {
        return Err(format!("media loader ABI {actual} != {expected}"));
    }
    Ok(())
}
fn state(this: Obj) -> Option<Arc<State>> {
    let (_, offset) = class().ok()?;
    // SAFETY: callback's live object owns a Box<Arc<State>> in this ivar.
    let raw = unsafe { this.byte_offset(offset).cast::<*mut Arc<State>>().read() };
    // SAFETY: the callback live delegate owns this non-null Box<Arc<State>> until dealloc; cloning the Arc preserves
    // the grant and synchronized failure mailbox after this callback.
    (!raw.is_null()).then(|| unsafe { (*raw).clone() })
}
fn cancelled(state: &State, request: Obj) -> bool {
    state.lifetime.closed.load(Ordering::Acquire)
        // SAFETY: request is the live AVAssetResourceLoadingRequest argument of its delegate callback; isCancelled
        // takes no arguments and returns the platform BOOL encoding.
        || bool_of(unsafe { send::<_, BOOL>(request, sel!(c"isCancelled"), ()) })
}
fn uti(state: &State) -> Result<Option<Id<ffi::Object>>, Error> {
    let class = ClassRef::get(c"UTType")?;
    let mut value: Obj = std::ptr::null_mut();
    if !state.mime.is_empty() {
        let mime = NSString::new(&state.mime)?;
        // SAFETY: UTType typeWithMIMEType: accepts the live NSString and returns a +0 UTType object, retained
        // indirectly by the current autorelease pool while queried below.
        value = unsafe { send(class.as_object(), sel!(c"typeWithMIMEType:"), (mime.as_object(),)) };
    }
    if value.is_null() {
        return Ok(None);
    }
    // SAFETY: value is a non-null UTType produced above; identifier returns a +0 NSString, which the next statement
    // retains before leaving this pool.
    let identifier: Obj = unsafe { send(value, sel!(c"identifier"), ()) };
    // SAFETY: identifier is nil or the live NSString returned by UTType; Id::retain obtains its own +1 before the
    // temporary UTType and native pool can end.
    Ok(unsafe { Id::retain(identifier) })
}
// True only when this synchronous callback actually completed the native
// request. A closed/cancelled owner must not leave AVFoundation waiting.
fn serve(state: &State, request: Obj) -> Result<bool, Error> {
    if cancelled(state, request) {
        return Ok(false);
    }
    // Never reinterpret another custom URL as this grant. AVFoundation's
    // ForbidAll policy remains an independent guard for native URL schemes.
    // SAFETY: request is the live SDK loading request; each nullable getter
    // is checked before its receiver is used, and NSString retains its result.
    let actual = unsafe {
        let native: Obj = send(request, sel!(c"request"), ());
        if native.is_null() {
            return Err(Error::Unavailable("missing media resource request"));
        }
        let url: Obj = send(native, sel!(c"URL"), ());
        if url.is_null() {
            return Err(Error::Unavailable("missing media resource URL"));
        }
        super::super::foundation::NSString::retained(send::<_, Obj>(url, sel!(c"absoluteString"), ()))
            .ok_or(Error::Unavailable("missing media resource URL text"))?
            .to_string_lossy()
    };
    if actual != state.expected_url {
        return Err(Error::Unavailable("foreign media resource URL"));
    }
    // The small canonical prefix is still owned by this actual source. Even
    // metadata-only decoder queries must recheck the original grant lifetime.
    state
        .reader
        .read_at(state.start, &mut [])
        .map_err(|_| Error::Unavailable("media source grant changed or became unavailable"))?;
    // SAFETY: the live AVAssetResourceLoadingRequest implements contentInformationRequest with a nullable object
    // result; it is only messaged after the non-null check below.
    let info: Obj = unsafe { send(request, sel!(c"contentInformationRequest"), ()) };
    if !info.is_null() {
        let content_type = uti(state)?;
        // SAFETY: real grant length and positioned-read capability; no
        // unavailable byte source is described as an empty file.
        unsafe {
            send::<_, ()>(info, sel!(c"setContentLength:"), (state.size as i64,));
            send::<_, ()>(info, sel!(c"setByteRangeAccessSupported:"), (to_bool(true),));
            if let Some(content_type) = content_type {
                send::<_, ()>(info, sel!(c"setContentType:"), (content_type.as_ptr(),));
            }
        }
    }
    // SAFETY: the live loading request implements dataRequest with a nullable AVAssetResourceLoadingDataRequest*
    // result; the request keeps it valid throughout this callback.
    let data: Obj = unsafe { send(request, sel!(c"dataRequest"), ()) };
    if !data.is_null() {
        // SAFETY: non-null data is the loading request owned AVAssetResourceLoadingDataRequest; requestedOffset returns
        // the SDK long long, represented by i64.
        let requested: i64 = unsafe { send(data, sel!(c"requestedOffset"), ()) };
        // SAFETY: the same live data request currentOffset getter returns SDK long long/i64; its value is validated
        // before any grant read.
        let current: i64 = unsafe { send(data, sel!(c"currentOffset"), ()) };
        // SAFETY: the live data request requestedLength getter returns NSInteger/isize on the supported 64-bit Apple
        // ABI; negative ranges are rejected below.
        let length: isize = unsafe { send(data, sel!(c"requestedLength"), ()) };
        // SAFETY: the live data request requestsAllDataToEndOfResource getter takes no arguments and returns the exact
        // platform BOOL.
        let all = bool_of(unsafe { send::<_, BOOL>(data, sel!(c"requestsAllDataToEndOfResource"), ()) });
        if requested < 0 || current < 0 || length < 0 {
            return Err(Error::Nil("invalid media byte range"));
        }
        let mut at = (requested.max(current)) as u64;
        let end = if all {
            state.size
        } else {
            (requested as u64)
                .checked_add(length as u64)
                .ok_or(Error::Nil("media byte range overflow"))?
                .min(state.size)
        };
        if at > state.size || at > end {
            return Err(Error::Nil("media byte range exceeds grant"));
        }
        let mut bytes = [0u8; CHUNK];
        let data_class = ClassRef::get(c"NSData")?;
        while at < end {
            if cancelled(state, request) {
                return Ok(false);
            }
            let wanted = (end - at).min(bytes.len() as u64) as usize;
            let prefix_len = state.prefix.len() as u64;
            let count = if at < prefix_len {
                let count = wanted.min((prefix_len - at) as usize);
                bytes[..count].copy_from_slice(&state.prefix[at as usize..at as usize + count]);
                count
            } else {
                state
                    .reader
                    .read_at(
                        state
                            .start
                            .checked_add(at - prefix_len)
                            .ok_or(Error::Unavailable("media source window overflow"))?,
                        &mut bytes[..wanted],
                    )
                    .map_err(|_| Error::Nil("media source grant changed or became unavailable"))?
            };
            if count == 0 {
                return Err(Error::Nil("media source ended before its actual grant length"));
            }
            // SAFETY: NSData copies exactly the initialized chunk; the
            // response API consumes that live data before this pool drains.
            super::super::objc::autoreleasepool(|| {
                // SAFETY: dataWithBytes:length: copies count initialized bytes from this bounded read buffer into an
                // autoreleased NSData; its usize length and pointer ABI match.
                let chunk: Obj = unsafe {
                    send(
                        data_class.as_object(),
                        sel!(c"dataWithBytes:length:"),
                        (bytes.as_ptr().cast::<c_void>(), count),
                    )
                };
                if chunk.is_null() {
                    return Err(Error::Nil("media byte NSData"));
                }
                // SAFETY: data is the live loading data request and chunk is non-null NSData owned by this pool;
                // respondWithData: consumes/copies its bytes before the pool and stack chunk end.
                unsafe {
                    send::<_, ()>(data, sel!(c"respondWithData:"), (chunk,));
                }
                Ok(())
            })?;
            at += count as u64;
        }
    }
    if cancelled(state, request) {
        return Ok(false);
    }
    // SAFETY: request is still the live, uncancelled loading request;
    // finishLoading has void return and no arguments. All requested bytes
    // have been served, so the delegate can now report completion.
    unsafe {
        send::<_, ()>(request, sel!(c"finishLoading"), ());
    }
    Ok(true)
}
extern "C" fn load(this: Obj, _: Sel, _: Obj, request: Obj) -> BOOL {
    let Some(state) = state(this) else { return to_bool(false) };
    super::super::objc::autoreleasepool(|| {
        let error = match serve(&state, request) {
            Ok(finished) => return to_bool(finished),
            Err(error) => error,
        };
        if let Ok(mut failure) = state.failure.lock() {
            *failure = Some(error.to_string());
        }
        if cancelled(&state, request) {
            return to_bool(false);
        }
        let Ok(domain) = NSString::new("NSCocoaErrorDomain") else { return to_bool(false) };
        let Ok(class) = ClassRef::get(c"NSError") else { return to_bool(false) };
        // SAFETY: NSFileReadUnknownError=256 represents this actual
        // failed grant read. No successful data or zero fill is made.
        let error: Obj = unsafe {
            send(
                class.as_object(),
                sel!(c"errorWithDomain:code:userInfo:"),
                (domain.as_object(), 256isize, std::ptr::null_mut::<ffi::Object>()),
            )
        };
        if error.is_null() {
            return to_bool(false);
        }
        // SAFETY: the live, uncancelled request accepts the non-null NSError from this same autorelease pool;
        // finishLoadingWithError: has one object argument and void return.
        unsafe {
            send::<_, ()>(request, sel!(c"finishLoadingWithError:"), (error,));
        }
        to_bool(true)
    })
}
extern "C" fn dealloc(this: Obj, _: Sel) {
    if let Ok((_, offset)) = class() {
        // SAFETY: this registered delegate is in dealloc, and its class offset addresses the Box<Arc<State>> pointer
        // initialized exactly once at construction.
        let raw = unsafe { this.byte_offset(offset).cast::<*mut Arc<State>>().read() };
        if !raw.is_null() {
            // SAFETY: raw is the non-null unique Box pointer installed by LocalAsset::new; reconstruct it once while
            // this delegate receiver still owns its ivar storage.
            unsafe {
                drop(Box::from_raw(raw));
            }
        }
    }
    if let Ok(parent) = ClassRef::get(c"NSObject") {
        // SAFETY: the delegate direct superclass is NSObject; invoke its void dealloc once after dropping this subclass
        // Box owner.
        unsafe {
            send_super::<_, ()>(this, parent, sel!(c"dealloc"), ());
        }
    }
}

#[cfg(feature = "native-tests")]
impl LocalAsset {
    pub(crate) fn native_delegate(&self) -> Obj {
        self._delegate.as_ptr()
    }
}
