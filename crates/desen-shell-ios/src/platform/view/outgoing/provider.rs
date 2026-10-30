//! Actual providers retain grants; data loads only after matching Core admission.
use super::super::super::objc::Encode;
use super::*;
use desen_frame::PartContent;
use desen_shell_native::files::{Files, GrantReader};
use std::ffi::{CString, c_char};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Mutex;

pub(super) fn parameters() -> Result<Id<Object>, Error> {
    // SAFETY: plain-init UIKit parameters; used only on the native UI actor.
    let parameters: Id<Object> =
        unsafe { super::super::super::foundation::new_object(c"UIDragPreviewParameters")? };
    let color = ClassRef::get(c"UIColor")?;
    let path = ClassRef::get(c"UIBezierPath")?;
    // SAFETY: explicit transparent transport background and empty shadow path
    // preserve the actual captured pixels, without UIKit's inferred decoration.
    unsafe {
        let clear: Id_ = send(color.as_object(), sel!(c"clearColor"), ());
        send::<_, ()>(parameters.as_object(), sel!(c"setBackgroundColor:"), (clear,));
        if !bool_of(send::<_, BOOL>(
            parameters.as_object(),
            sel!(c"respondsToSelector:"),
            (sel!(c"setShadowPath:"),),
        )) {
            return Err(Error::Unavailable("exact UIKit drag preview shadow control"));
        }
        let empty: Id_ = send(path.as_object(), sel!(c"bezierPath"), ());
        send::<_, ()>(parameters.as_object(), sel!(c"setShadowPath:"), (empty,));
    }
    Ok(parameters)
}
pub(super) fn items(
    text: Option<String>,
    files: Vec<DragFile>,
    registry: &Files,
    phase: Arc<AtomicU8>,
) -> Result<Vec<Id<Object>>, Error> {
    let mut providers = Vec::new();
    if let Some(text) = text {
        // SAFETY: plain NSItemProvider init stores only its metadata/loader.
        let provider: Id<Object> = unsafe { super::super::super::foundation::new_object(c"NSItemProvider")? };
        let identifier = NSString::new("public.utf8-plain-text")?;
        let supply = Arc::new(Supply {
            content: Content::Text(text),
            phase: phase.clone(),
            directories: Mutex::new(Vec::new()),
        });
        with_load(supply, |block| {
            // SAFETY: exact SDK NSData/NSError load handler; phase0 exposes
            // only the declared UTF8 type, never an eager NSString payload.
            unsafe {
                send::<_, ()>(
                    provider.as_object(),
                    sel!(c"registerDataRepresentationForTypeIdentifier:visibility:loadHandler:"),
                    (identifier.as_object(), 0isize, block),
                );
            }
        });
        providers.push(provider);
    }
    for file in files {
        let DragFile { name, mime_type, size, source } = file;
        if name.is_empty()
            || std::path::Path::new(&name).file_name().and_then(|v| v.to_str()) != Some(name.as_str())
        {
            return Err(Error::Unavailable("actual base drag filename"));
        }
        let reader = match source {
            PartContent::Bytes(bytes) if bytes.len() as u64 == size => GrantReader::from_bytes(bytes),
            PartContent::File(file)
                if file.name == name && file.mime_type == mime_type && file.size == size =>
            {
                registry.reader(&file).map_err(|_| Error::Unavailable("actual UIKit file grant"))?
            }
            _ => return Err(Error::Unavailable("matching UIKit file custody")),
        };
        let mime = NSString::new(&mime_type)?;
        let types = ClassRef::get(c"UTType")?;
        // SAFETY: installed UniformTypeIdentifiers public MIME mapping; no
        // invented generic type substitutes for an unavailable actual mapping.
        let identifier = unsafe {
            let ty: Id_ = send(types.as_object(), sel!(c"typeWithMIMEType:"), (mime.as_object(),));
            if ty.is_null() {
                return Err(Error::Unavailable("native MIME type mapping"));
            }
            NSString::retained(send::<_, Id_>(ty, sel!(c"identifier"), ()))
                .ok_or(Error::Nil("UTType.identifier"))?
        };
        // SAFETY: NSItemProvider's designated plain init.
        let provider: Id<Object> = unsafe { super::super::super::foundation::new_object(c"NSItemProvider")? };
        let label = NSString::new(&name)?;
        let supply = Arc::new(Supply {
            content: Content::File { reader, size, name },
            phase: phase.clone(),
            directories: Mutex::new(Vec::new()),
        });
        with_load(supply, |block| {
            // SAFETY: exact installed handler ABI; FileOptions0 means copy,
            // visibilityAll0 exposes only the actual prepared source file.
            unsafe {
                send::<_, ()>(provider.as_object(), sel!(c"setSuggestedName:"), (label.as_object(),));
                send::<_, ()>(
                    provider.as_object(),
                    sel!(c"registerFileRepresentationForTypeIdentifier:fileOptions:visibility:loadHandler:"),
                    (identifier.as_object(), 0isize, 0isize, block),
                );
            }
        });
        providers.push(provider);
    }
    Ok(providers)
}
enum Content {
    Text(String),
    File { reader: GrantReader, size: u64, name: String },
}
struct Supply {
    content: Content,
    phase: Arc<AtomicU8>,
    directories: Mutex<Vec<PathBuf>>,
}
impl Supply {
    fn admitted(&self) -> std::io::Result<()> {
        if matches!(self.phase.load(Ordering::Acquire), 1 | 2) {
            Ok(())
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "native drag has no actual Core start admission or was cancelled",
            ))
        }
    }
    fn data(&self) -> std::io::Result<Id<Object>> {
        self.admitted()?;
        let Content::Text(text) = &self.content else {
            return Err(std::io::Error::other("the provider is not a text representation"));
        };
        let class = ClassRef::get(c"NSData").map_err(|error| std::io::Error::other(error.to_string()))?;
        // SAFETY: NSData copies the actual immutable UTF8 bytes, including
        // embedded NUL and BOM, only after the shared Core admission gate.
        let result = unsafe {
            let raw: Id_ = send(
                class.as_object(),
                sel!(c"dataWithBytes:length:"),
                (text.as_bytes().as_ptr().cast::<c_void>(), text.len()),
            );
            Id::<Object>::retain(raw).ok_or_else(|| std::io::Error::other("text representation NSData"))
        };
        self.admitted()?;
        result
    }
    fn stage(&self) -> std::io::Result<Id<Object>> {
        self.admitted()?;
        let Content::File { reader, size, name } = &self.content else {
            return Err(std::io::Error::other("the provider is not a file representation"));
        };
        let seed = fresh_seed().map_err(|error| std::io::Error::other(error.to_string()))?;
        let directory = std::env::temp_dir().join(format!("desen-drag-{}-{seed:016x}", std::process::id()));
        use std::os::unix::{
            ffi::OsStrExt,
            fs::{DirBuilderExt, OpenOptionsExt},
        };
        std::fs::DirBuilder::new().mode(0o700).create(&directory)?;
        let path = directory.join(name);
        let result = (|| {
            let mut output =
                std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
            let limit = size.checked_add(1).ok_or_else(|| std::io::Error::other("file length overflow"))?;
            let copied = std::io::copy(&mut reader.clone().take(limit), &mut output)?;
            if copied != *size {
                return Err(std::io::Error::other("granted file changed"));
            }
            output.flush()?;
            output.sync_all()?;
            self.admitted()?;
            let value = CString::new(path.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
            let class = ClassRef::get(c"NSURL").map_err(|error| std::io::Error::other(error.to_string()))?;
            // SAFETY: exact NUL-terminated system-owned temporary file path;
            // NSURL copies it. Never a design-selected source/history path.
            let url = unsafe {
                let raw: Id_ = send(
                    class.as_object(),
                    sel!(c"fileURLWithFileSystemRepresentation:isDirectory:relativeToURL:"),
                    (value.as_ptr(), NO, nil()),
                );
                Id::<Object>::retain(raw).ok_or_else(|| std::io::Error::other("file representation URL"))?
            };
            Ok(url)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_dir(&directory);
        } else {
            match self.directories.lock() {
                Ok(mut paths) => paths.push(directory),
                Err(_) => {
                    let _ = std::fs::remove_file(&path);
                    let _ = std::fs::remove_dir(&directory);
                    return Err(std::io::Error::other("native file owner unavailable"));
                }
            }
        }
        result
    }
}
impl Drop for Supply {
    fn drop(&mut self) {
        if let Content::File { name, .. } = &self.content
            && let Ok(paths) = self.directories.get_mut()
        {
            for directory in paths {
                // Only the exclusive directory and actual base name this provider
                // created; no recursive deletion or user-selected destination.
                let _ = std::fs::remove_file(directory.join(name));
                let _ = std::fs::remove_dir(directory);
            }
        }
    }
}
#[repr(C)]
struct Header<T> {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: T,
}
#[derive(Clone, Copy)]
#[repr(transparent)]
struct FileCompletion(*const c_void);
// SAFETY: public NSItemProvider file completion is an Objective-C @? block.
unsafe impl Encode for FileCompletion {
    const ENCODING: &'static str = "@?";
}
#[derive(Clone, Copy)]
#[repr(transparent)]
struct Load(*mut Literal);
// SAFETY: registerFileRepresentation receives a returning Objective-C block.
unsafe impl Encode for Load {
    const ENCODING: &'static str = "@?";
}
#[repr(C)]
struct Descriptor {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(*mut Literal, *const Literal),
    dispose: unsafe extern "C" fn(*const Literal),
    signature: *const c_char,
}
// SAFETY: immutable static function pointers and a static C signature only.
unsafe impl Sync for Descriptor {}
#[repr(C)]
struct Literal {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(*mut Literal, FileCompletion) -> Id_,
    descriptor: *const Descriptor,
    supply: *const Supply,
}
static DESCRIPTOR: Descriptor = Descriptor {
    reserved: 0,
    size: std::mem::size_of::<Literal>(),
    copy: copy_load,
    dispose: dispose_load,
    signature: c"@16@?0@?8".as_ptr(),
};
unsafe extern "C" fn copy_load(dst: *mut Literal, src: *const Literal) {
    // SAFETY: block runtime just copied this live literal; each heap copy owns
    // one strong source grant reference, with no UIKit object on worker threads.
    unsafe {
        (*dst).supply = (*src).supply;
        Arc::increment_strong_count((*dst).supply);
    }
}
unsafe extern "C" fn dispose_load(block: *const Literal) {
    // SAFETY: balances that actual heap copy's source retain exactly once.
    unsafe {
        drop(Arc::from_raw((*block).supply));
    }
}
fn with_load(supply: Arc<Supply>, body: impl FnOnce(Load)) {
    let pointer = Arc::into_raw(supply);
    let mut literal = Literal {
        isa: std::ptr::addr_of!(ffi::_NSConcreteStackBlock).cast(),
        flags: (1 << 25) | (1 << 30),
        reserved: 0,
        invoke: load,
        descriptor: &DESCRIPTOR,
        supply: pointer,
    };
    body(Load(&mut literal));
    // SAFETY: stack capture ends now; NSItemProvider copied/retained its own block.
    unsafe {
        drop(Arc::from_raw(pointer));
    }
}
unsafe extern "C" fn load(block: *mut Literal, completion: FileCompletion) -> Id_ {
    autoreleasepool(|| {
        // SAFETY: provider owns this source capture for the entire callback.
        let supply = unsafe { &*(*block).supply };
        let text = matches!(&supply.content, Content::Text(_));
        let result = if text { supply.data() } else { supply.stage() };
        let result = result.and_then(|value| supply.admitted().map(|()| value));
        let error = if result.is_err() { native_error() } else { None };
        if !completion.0.is_null() {
            // SAFETY: each actual registration selects its SDK completion ABI:
            // text NSData/NSError or file NSURL/BOOL-coordinated/NSError.
            unsafe {
                let value = result.as_ref().map_or(nil(), |value| value.as_object());
                let error = error.as_ref().map_or(nil(), |error| error.as_object());
                if text {
                    let head = completion.0.cast::<Header<extern "C" fn(*const c_void, Id_, Id_)>>();
                    ((*head).invoke)(completion.0, value, error);
                } else {
                    let head = completion.0.cast::<Header<extern "C" fn(*const c_void, Id_, BOOL, Id_)>>();
                    ((*head).invoke)(completion.0, value, NO, error);
                }
            }
        }
        if let Err(error) = result {
            report(&format!("UIKit drag provider: {error}"));
        }
        nil()
    })
}
fn native_error() -> Option<Id<Object>> {
    let class = ClassRef::get(c"NSError").ok()?;
    let domain = NSString::new("NSItemProviderErrorDomain").ok()?;
    // SAFETY: SDK NSItemProviderItemUnavailableError=-1000 describes this refusal.
    unsafe {
        Id::<Object>::retain(send::<_, Id_>(
            class.as_object(),
            sel!(c"errorWithDomain:code:userInfo:"),
            (domain.as_object(), -1000isize, nil()),
        ))
    }
}

#[derive(Clone, Copy)]
#[repr(transparent)]
struct Preview(*mut PreviewLiteral);
// SAFETY: UIDragItem.previewProvider is an Objective-C block returning id.
unsafe impl Encode for Preview {
    const ENCODING: &'static str = "@?";
}
#[repr(C)]
struct PreviewDescriptor {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(*mut PreviewLiteral, *const PreviewLiteral),
    dispose: unsafe extern "C" fn(*const PreviewLiteral),
    signature: *const c_char,
}
// SAFETY: immutable static function pointers and static signature.
unsafe impl Sync for PreviewDescriptor {}
#[repr(C)]
struct PreviewLiteral {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(*mut PreviewLiteral) -> Id_,
    descriptor: *const PreviewDescriptor,
    kept: Id_,
}
static PREVIEW_DESCRIPTOR: PreviewDescriptor = PreviewDescriptor {
    reserved: 0,
    size: std::mem::size_of::<PreviewLiteral>(),
    copy: copy_preview,
    dispose: dispose_preview,
    signature: c"@8@?0".as_ptr(),
};
unsafe extern "C" fn copy_preview(dst: *mut PreviewLiteral, src: *const PreviewLiteral) {
    // SAFETY: heap block copy retains its actual UIDragPreview (or authored nil).
    unsafe {
        (*dst).kept = ffi::objc_retain((*src).kept);
    }
}
unsafe extern "C" fn dispose_preview(block: *const PreviewLiteral) {
    // SAFETY: balances heap copy; UIKit invokes/disposes this UI block on actor.
    unsafe {
        ffi::objc_release((*block).kept);
    }
}
unsafe extern "C" fn preview_value(block: *mut PreviewLiteral) -> Id_ {
    // SAFETY: actual retained preview, or authored hidden nil; return +0.
    unsafe {
        let kept = (*block).kept;
        if kept.is_null() {
            return nil();
        }
        let raw = ffi::objc_retain(kept);
        send(raw, sel!(c"autorelease"), ())
    }
}
pub(super) fn set_preview(item: &Id<Object>, view: Option<&Id<Object>>) -> Result<(), Error> {
    let preview = if let Some(view) = view {
        let class = ClassRef::get(c"UIDragPreview")?;
        let parameters = parameters()?;
        // SAFETY: designated preview initializer permits unmounted transport view.
        Some(unsafe {
            let raw: Id_ = send(class.as_object(), sel!(c"alloc"), ());
            let raw: Id_ =
                send(raw, sel!(c"initWithView:parameters:"), (view.as_object(), parameters.as_object()));
            Id::<Object>::from_owned(raw).ok_or(Error::Nil("actual UIDragPreview"))?
        })
    } else {
        None
    };
    let mut literal = PreviewLiteral {
        isa: std::ptr::addr_of!(ffi::_NSConcreteStackBlock).cast(),
        flags: (1 << 25) | (1 << 30),
        reserved: 0,
        invoke: preview_value,
        descriptor: &PREVIEW_DESCRIPTOR,
        kept: preview.as_ref().map_or(nil(), |preview| preview.as_object()),
    };
    // SAFETY: UIKit copies this exact return-id block; captured preview remains
    // live through the call and every heap block copy holds a retain.
    unsafe {
        send::<_, ()>(item.as_object(), sel!(c"setPreviewProvider:"), (Preview(&mut literal),));
    }
    Ok(())
}

#[cfg(feature = "native-tests")]
pub(super) mod phase_test;
