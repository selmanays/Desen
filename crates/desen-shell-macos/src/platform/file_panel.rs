//! Main-thread file choosers. The shell keeps the actual paths and gives
//! the engine opaque file references (09 §5.6).

use std::ffi::CStr;
use std::path::PathBuf;
use std::sync::OnceLock;

use super::ffi::{BOOL, Object};
use super::foundation::{NSArray, NSString};
use super::objc::{
    ClassBuilder, ClassRef, Error, Id, MainThread, Message, Sel, bool_of, ivar_offset, method, nil, sel,
    send, send_super, to_bool,
};
use super::pasteboard::mime_type;

const ACCEPT_IVAR: &CStr = c"desenFileAccept";
static DELEGATE: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();

/// `None` is the user's Cancel button, never a synthetic empty selection.
pub fn open(
    _mt: MainThread,
    multiple: bool,
    accept: &[String],
    ready: impl FnOnce(&Id<Object>),
) -> Result<Option<Vec<PathBuf>>, Error> {
    let panel = panel(c"NSOpenPanel", sel!(c"openPanel"))?;
    let (class, offset) = delegate_class()?;
    // SAFETY: our NSObject subclass's +new returns a +1 instance with a zero ivar.
    let delegate = unsafe { Id::<Object>::from_owned(send(class.as_object(), sel!(c"new"), ())) }
        .ok_or(Error::Nil("+[DesenFileAccept new]"))?;
    // SAFETY: the ivar belongs to this retained delegate until its dealloc.
    unsafe {
        delegate
            .as_ptr()
            .cast::<u8>()
            .offset(offset)
            .cast::<*mut Vec<String>>()
            .write(Box::into_raw(Box::new(accept.to_vec())));
    }
    // SAFETY: NSOpenPanel has these BOOL and delegate setters. The retained
    // delegate stays alive across runModal's nested main-thread run loop.
    unsafe {
        send::<_, ()>(panel.as_ptr(), sel!(c"setAllowsMultipleSelection:"), (to_bool(multiple),));
        send::<_, ()>(panel.as_ptr(), sel!(c"setCanChooseFiles:"), (to_bool(true),));
        send::<_, ()>(panel.as_ptr(), sel!(c"setCanChooseDirectories:"), (to_bool(false),));
        send::<_, ()>(panel.as_ptr(), sel!(c"setDelegate:"), (delegate.as_ptr(),));
    }
    ready(&panel);
    // SAFETY: main-thread modal panel's runModal returns NSModalResponse (NSInteger).
    let response: isize = unsafe { send(panel.as_ptr(), sel!(c"runModal"), ()) };
    // SAFETY: detach the non-owning delegate before its retained local drops.
    unsafe {
        send::<_, ()>(panel.as_ptr(), sel!(c"setDelegate:"), (nil(),));
    }
    if response != 1 {
        return Ok(None);
    }
    // SAFETY: NSOpenPanel's URLs array remains live with the retained panel.
    let urls =
        unsafe { Id::<NSArray>::retain(send::<_, *mut Object>(panel.as_ptr(), sel!(c"URLs"), ()).cast()) }
            .ok_or(Error::Nil("-[NSOpenPanel URLs]"))?;
    let paths = (0..urls.count())
        .map(|index| {
            // SAFETY: index is in the array of live NSURLs.
            let url = unsafe { send(urls.as_object(), sel!(c"objectAtIndex:"), (index,)) };
            path(url).ok_or(Error::Unavailable("selected file path"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(paths))
}

pub fn save(_mt: MainThread, name: &str, ready: impl FnOnce(&Id<Object>)) -> Result<Option<PathBuf>, Error> {
    let panel = panel(c"NSSavePanel", sel!(c"savePanel"))?;
    let name = NSString::new(name)?;
    // SAFETY: NSSavePanel declares this main-thread setter.
    unsafe {
        send::<_, ()>(panel.as_ptr(), sel!(c"setNameFieldStringValue:"), (name.as_object(),));
    }
    ready(&panel);
    // SAFETY: main-thread modal panel's runModal returns NSModalResponse (NSInteger).
    let response: isize = unsafe { send(panel.as_ptr(), sel!(c"runModal"), ()) };
    if response != 1 {
        return Ok(None);
    }
    // SAFETY: the accepted panel owns its live selected NSURL.
    let url = unsafe { send(panel.as_ptr(), sel!(c"URL"), ()) };
    path(url).map(Some).ok_or(Error::Unavailable("selected save path"))
}

/// Cancel the actual chooser after its registry borrow has ended.
pub fn cancel(panel: &Id<Object>) {
    // SAFETY: these retained main-thread NSOpenPanel/NSSavePanel instances declare cancel:.
    unsafe { send::<_, ()>(panel.as_ptr(), sel!(c"cancel:"), (nil(),)) };
}

fn panel(class: &'static CStr, selector: Sel) -> Result<Id<Object>, Error> {
    let class = ClassRef::get(class)?;
    // SAFETY: the named AppKit factory returns a +0 live panel or nil.
    unsafe { Id::retain(send(class.as_object(), selector, ())) }.ok_or(Error::Nil("file panel"))
}

fn path(url: *mut Object) -> Option<PathBuf> {
    // SAFETY: callers hold the NSURL; nil sends return nil.
    unsafe { NSString::retained(send(url, sel!(c"path"), ())) }
        .map(|text| PathBuf::from(text.to_string_lossy()))
}

fn delegate_class() -> Result<(ClassRef, isize), Error> {
    DELEGATE
        .get_or_init(|| {
            let mut class = ClassBuilder::new(c"DesenFileAccept", ClassRef::get(c"NSObject")?)?;
            class.add_ivar::<*mut Object>(ACCEPT_IVAR)?;
            class.add_protocol(c"NSOpenSavePanelDelegate")?;
            for method in [
                method(
                    c"panel:shouldEnableURL:",
                    enabled as extern "C" fn(*mut Object, Sel, *mut Object, *mut Object) -> BOOL,
                ),
                method(c"dealloc", dealloc as extern "C" fn(*mut Object, Sel)),
            ] {
                // SAFETY: IMP signatures match NSOpenSavePanelDelegate and NSObject.
                unsafe {
                    class.add_method(&method)?;
                }
            }
            let class = class.register();
            Ok((class, ivar_offset(class, ACCEPT_IVAR)?))
        })
        .clone()
}

extern "C" fn enabled(this: *mut Object, _sel: Sel, _panel: *mut Object, url: *mut Object) -> BOOL {
    let Some(Ok((_, offset))) = DELEGATE.get() else { return to_bool(false) };
    // SAFETY: this callback's retained delegate owns the boxed immutable list.
    let accept = unsafe { this.cast::<u8>().offset(*offset).cast::<*const Vec<String>>().read().as_ref() };
    let Some(accept) = accept else { return to_bool(false) };
    // SAFETY: callback's live NSURL declares this BOOL property.
    let file_url = bool_of(unsafe { send::<_, BOOL>(url, sel!(c"isFileURL"), ()) });
    let Some(path) = path(url).filter(|_| file_url) else { return to_bool(false) };
    // Directories remain navigable, but setCanChooseDirectories forbids choosing them.
    if path.is_dir() || accept.is_empty() {
        return to_bool(true);
    }
    let mime = mime_type(&path);
    to_bool(accept.iter().any(|filter| {
        if let Some(extension) = filter.strip_prefix('.') {
            path.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(extension))
        } else if let Some(prefix) = filter.strip_suffix("/*") {
            mime.as_deref()
                .and_then(|m| m.split_once('/'))
                .is_some_and(|(family, _)| family.eq_ignore_ascii_case(prefix))
        } else {
            mime.as_deref().is_some_and(|m| m.eq_ignore_ascii_case(filter))
        }
    }))
}

extern "C" fn dealloc(this: *mut Object, _sel: Sel) {
    if let Some(Ok((_, offset))) = DELEGATE.get() {
        // SAFETY: exclusively take and clear the box during the delegate's last call.
        unsafe {
            let slot = this.cast::<u8>().offset(*offset).cast::<*mut Vec<String>>();
            let pointer = slot.read();
            slot.write(std::ptr::null_mut());
            if !pointer.is_null() {
                drop(Box::from_raw(pointer));
            }
        }
    }
    if let Ok(class) = ClassRef::get(c"NSObject") {
        // SAFETY: NSObject is this class's direct superclass.
        unsafe {
            send_super::<_, ()>(this, class, sel!(c"dealloc"), ());
        }
    }
}
