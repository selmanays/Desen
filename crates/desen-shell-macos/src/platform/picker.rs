//! Native file and directory selection (09 §5.3). The panel owns the
//! modal loop; callers hold no Rust borrow while it runs.

use std::path::PathBuf;

use super::ffi::Object;
use super::foundation::{NSArray, NSString};
use super::objc::{ClassRef, Error, Id, MainThread, Message, sel, send, to_bool};

/// `None` means the user dismissed the panel.
pub fn open(directory: bool, multiple: bool, accept: &[String]) -> Result<Option<Vec<PathBuf>>, Error> {
    let _main = MainThread::get()?;
    let class = ClassRef::get(c"NSOpenPanel")?;
    // SAFETY: `+openPanel` returns a +0 NSOpenPanel, retained for the
    // entire modal loop and all result reads below.
    let raw: *mut Object = unsafe { send(class.as_object(), sel!(c"openPanel"), ()) };
    // SAFETY: the returned object is nil or a live NSOpenPanel.
    let panel = unsafe { Id::<Object>::retain(raw) }.ok_or(Error::Nil("+[NSOpenPanel openPanel]"))?;
    // SAFETY: these NSOpenPanel setters each take one BOOL.
    unsafe {
        send::<_, ()>(panel.as_ptr(), sel!(c"setCanChooseFiles:"), (to_bool(!directory),));
        send::<_, ()>(panel.as_ptr(), sel!(c"setCanChooseDirectories:"), (to_bool(directory),));
        send::<_, ()>(panel.as_ptr(), sel!(c"setAllowsMultipleSelection:"), (to_bool(multiple),));
        send::<_, ()>(panel.as_ptr(), sel!(c"setResolvesAliases:"), (to_bool(false),));
        send::<_, ()>(panel.as_ptr(), sel!(c"setTreatsFilePackagesAsDirectories:"), (to_bool(true),));
    }
    let types = if directory { Vec::new() } else { accepted_types(accept)? };
    if !types.is_empty() {
        let values: Vec<_> = types.iter().map(Id::as_ptr).collect();
        let array = NSArray::of(&values)?;
        // SAFETY: `-setAllowedContentTypes:` takes an NSArray<UTType *>;
        // every object in `types` is a retained UTType.
        unsafe { send::<_, ()>(panel.as_ptr(), sel!(c"setAllowedContentTypes:"), (array.as_object(),)) };
    }
    // SAFETY: `-runModal` takes nothing, runs on the main thread and
    // returns NSModalResponse (NSInteger). 1 is NSModalResponseOK.
    let response: isize = unsafe { send(panel.as_ptr(), sel!(c"runModal"), ()) };
    if response != 1 {
        return Ok(None);
    }
    // SAFETY: `-URLs` returns a +0 NSArray<NSURL *> whose owner remains
    // live here. Array indexes are within its count, and NSURL.path is a
    // +0 NSString retained before it is copied into a PathBuf.
    unsafe {
        let urls: *mut Object = send(panel.as_ptr(), sel!(c"URLs"), ());
        let count: usize = send(urls, sel!(c"count"), ());
        let mut paths = Vec::with_capacity(count);
        for index in 0..count {
            let url: *mut Object = send(urls, sel!(c"objectAtIndex:"), (index,));
            let path = NSString::retained(send(url, sel!(c"path"), ())).ok_or(Error::Nil("-[NSURL path]"))?;
            paths.push(PathBuf::from(path.to_string_lossy()));
        }
        Ok(Some(paths))
    }
}

/// A user-chosen export path. The panel's overwrite confirmation is the
/// grant to replace an existing file at that location.
pub fn save(name: &str) -> Result<Option<PathBuf>, Error> {
    let _main = MainThread::get()?;
    let class = ClassRef::get(c"NSSavePanel")?;
    // SAFETY: +savePanel returns a live +0 NSSavePanel, retained for the
    // modal loop and its NSURL/NSString reads on the main thread.
    unsafe {
        let raw: *mut Object = send(class.as_object(), sel!(c"savePanel"), ());
        let panel = Id::<Object>::retain(raw).ok_or(Error::Nil("+[NSSavePanel savePanel]"))?;
        let name = NSString::new(name)?;
        send::<_, ()>(panel.as_ptr(), sel!(c"setNameFieldStringValue:"), (name.as_object(),));
        let response: isize = send(panel.as_ptr(), sel!(c"runModal"), ());
        if response != 1 {
            return Ok(None);
        }
        let url: *mut Object = send(panel.as_ptr(), sel!(c"URL"), ());
        let path = NSString::retained(send(url, sel!(c"path"), ())).ok_or(Error::Nil("-[NSURL path]"))?;
        Ok(Some(PathBuf::from(path.to_string_lossy())))
    }
}

fn accepted_types(accept: &[String]) -> Result<Vec<Id<Object>>, Error> {
    let class = ClassRef::get(c"UTType")?;
    let mut types = Vec::new();
    for value in accept {
        let (selector, tag) = if let Some(extension) = value.strip_prefix('.') {
            (sel!(c"typeWithFilenameExtension:"), extension)
        } else if value.ends_with("/*") {
            let identifier = match value.as_str() {
                "image/*" => "public.image",
                "audio/*" => "public.audio",
                "video/*" => "public.movie",
                "text/*" => "public.text",
                "application/*" => "public.data",
                _ => return Err(Error::Unavailable("the requested MIME wildcard")),
            };
            (sel!(c"typeWithIdentifier:"), identifier)
        } else {
            (sel!(c"typeWithMIMEType:"), value.as_str())
        };
        let tag = NSString::new(tag)?;
        // SAFETY: the selected UTType class method takes NSString and
        // returns a +0 UTType or nil for a type it does not recognize.
        let raw: *mut Object = unsafe { send(class.as_object(), selector, (tag.as_object(),)) };
        // SAFETY: nil or a live UTType, retained for the panel setter.
        let ty = unsafe { Id::retain(raw) }.ok_or(Error::Unavailable("the requested file type"))?;
        types.push(ty);
    }
    Ok(types)
}

/// Stops the save panel's nested run loop after its request is cancelled.
/// The caller tracks which request owns the currently open modal panel.
pub fn cancel_save() -> Result<(), Error> {
    let _main = MainThread::get()?;
    let class = ClassRef::get(c"NSApplication")?;
    // SAFETY: sharedApplication returns the live application; abortModal is
    // AppKit's no-argument method for stopping its current modal run loop.
    unsafe {
        let app: *mut Object = send(class.as_object(), sel!(c"sharedApplication"), ());
        send::<_, ()>(app, sel!(c"abortModal"), ());
    }
    Ok(())
}
