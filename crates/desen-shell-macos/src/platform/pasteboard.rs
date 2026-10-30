//! The clipboard (09 §4.4 item 6, §5.3): `NSPasteboard` for writing
//! plain text and for reading the plain text and the files a paste
//! carries, at the moment of the paste.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use desen_frame::PastedContent;

use super::ffi::{self, BOOL, Object};
use super::foundation::{NSArray, NSString};
use super::objc::{ClassRef, Error, Id, MainThread, Message, bool_of, nil, object_type, sel, send, to_bool};
use crate::files::Files;
use crate::runtime::report;

object_type!(NSPasteboard);

/// A pasteboard: the general one, or a private one a smoke run uses so it
/// never touches the user's clipboard.
pub struct Pasteboard {
    board: Id<NSPasteboard>,
    /// A private pasteboard, released from the system when dropped.
    private: bool,
}

impl Pasteboard {
    /// Retains the actual dragging pasteboard supplied by NSDraggingInfo.
    /// # Safety
    /// `raw` is nil or a live NSPasteboard from the current drag callback.
    pub unsafe fn from_drag(raw: *mut Object) -> Option<Self> {
        // SAFETY: the caller vouches for the live AppKit pasteboard.
        let board = unsafe { Id::retain(raw.cast()) }?;
        Some(Self { board, private: false })
    }

    /// Actual advertised transfer types; no file is opened to preview a drag.
    pub fn offered(&self) -> Vec<desen_frame::ClipboardFormat> {
        // SAFETY: -types returns a live NSArray of NSPasteboardType strings.
        let types: *mut Object = unsafe { send(self.board.as_object(), sel!(c"types"), ()) };
        if types.is_null() {
            return Vec::new();
        }
        let mut offered = Vec::new();
        // SAFETY: the NSArray and immutable AppKit type globals are live.
        unsafe {
            if bool_of(send::<_, BOOL>(types, sel!(c"containsObject:"), (ffi::NSPasteboardTypeFileURL,))) {
                offered.push(desen_frame::ClipboardFormat::Files);
            }
            if bool_of(send::<_, BOOL>(types, sel!(c"containsObject:"), (ffi::NSPasteboardTypeString,))) {
                offered.push(desen_frame::ClipboardFormat::PlainText);
            }
        }
        offered
    }

    /// The system clipboard.
    pub fn general(_mt: MainThread) -> Result<Pasteboard, Error> {
        let cls = ClassRef::get(c"NSPasteboard")?;
        // SAFETY: `+generalPasteboard` returns the +0 shared pasteboard.
        let ptr: *mut Object = unsafe { send(cls.as_object(), sel!(c"generalPasteboard"), ()) };
        // SAFETY: nil or live.
        let board =
            unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSPasteboard generalPasteboard]"))?;
        Ok(Pasteboard { board, private: false })
    }

    /// A new pasteboard of its own.
    pub fn private(_mt: MainThread) -> Result<Pasteboard, Error> {
        let cls = ClassRef::get(c"NSPasteboard")?;
        // SAFETY: `+pasteboardWithUniqueName` returns a +0 new pasteboard.
        let ptr: *mut Object = unsafe { send(cls.as_object(), sel!(c"pasteboardWithUniqueName"), ()) };
        // SAFETY: nil or live.
        let board = unsafe { Id::retain(ptr.cast()) }
            .ok_or(Error::Nil("+[NSPasteboard pasteboardWithUniqueName]"))?;
        Ok(Pasteboard { board, private: true })
    }

    /// `clipboard-write` (09 §5.3): the text replaces what the clipboard
    /// held. Returns whether it was written.
    pub fn write_text(&self, text: &str) -> bool {
        let Ok(string) = NSString::new(text) else { return false };
        // SAFETY: `-clearContents` returns NSInteger; `-setString:forType:`
        // takes (NSString *, NSPasteboardType) and returns BOOL;
        // `NSPasteboardTypeString` is an immutable global string.
        unsafe {
            send::<_, isize>(self.board.as_object(), sel!(c"clearContents"), ());
            bool_of(send::<_, BOOL>(
                self.board.as_object(),
                sel!(c"setString:forType:"),
                (string.as_object(), ffi::NSPasteboardTypeString),
            ))
        }
    }

    /// Puts files on the pasteboard, in place of what it held.
    pub fn write_files(&self, paths: &[&Path]) -> bool {
        let Ok(url_cls) = ClassRef::get(c"NSURL") else { return false };
        let mut urls = Vec::new();
        for path in paths {
            let Some(path) = path.to_str().and_then(|p| NSString::new(p).ok()) else { return false };
            // SAFETY: `+fileURLWithPath:` takes an NSString and returns a +0
            // NSURL, which the retain keeps until the array holds it.
            let url: *mut Object =
                unsafe { send(url_cls.as_object(), sel!(c"fileURLWithPath:"), (path.as_object(),)) };
            // SAFETY: nil or live.
            let Some(url) = (unsafe { Id::retain(url) }) else { return false };
            urls.push(url);
        }
        let pointers: Vec<*mut Object> = urls.iter().map(Id::as_ptr).collect();
        let Ok(array) = NSArray::of(&pointers) else { return false };
        // SAFETY: `-clearContents` returns NSInteger; `-writeObjects:` takes
        // an NSArray of objects that can be written (NSURLs) and returns
        // BOOL.
        unsafe {
            send::<_, isize>(self.board.as_object(), sel!(c"clearContents"), ());
            bool_of(send::<_, BOOL>(self.board.as_object(), sel!(c"writeObjects:"), (array.as_object(),)))
        }
    }

    /// The clipboard's plain text, if it has some.
    pub fn text(&self) -> Option<String> {
        // SAFETY: `-stringForType:` takes an NSPasteboardType and returns a
        // +0 NSString or nil.
        let ptr: *mut Object =
            unsafe { send(self.board.as_object(), sel!(c"stringForType:"), (ffi::NSPasteboardTypeString,)) };
        // SAFETY: nil or a live NSString.
        unsafe { NSString::retained(ptr) }.map(|s| s.to_string_lossy())
    }

    /// The paths of the files on the clipboard, in order.
    pub fn file_paths(&self) -> Vec<PathBuf> {
        let (Ok(url_cls), Ok(number_cls), Ok(dictionary_cls)) =
            (ClassRef::get(c"NSURL"), ClassRef::get(c"NSNumber"), ClassRef::get(c"NSDictionary"))
        else {
            return Vec::new();
        };
        let Ok(classes) = NSArray::of(&[url_cls.as_object()]) else { return Vec::new() };
        // SAFETY: `+numberWithBool:` takes BOOL and returns a +0 NSNumber;
        // `+dictionaryWithObject:forKey:` takes (id, id <NSCopying>) and
        // returns a +0 NSDictionary; `NSPasteboardURLReadingFileURLsOnlyKey`
        // is an immutable global string. `-readObjectsForClasses:options:`
        // takes (NSArray<Class> *, NSDictionary *) and returns a +0 NSArray
        // or nil, of NSURLs here; `-objectAtIndex:` returns +0 and `-path`
        // a +0 NSString or nil.
        unsafe {
            let yes: *mut Object = send(number_cls.as_object(), sel!(c"numberWithBool:"), (to_bool(true),));
            let options: *mut Object = send(
                dictionary_cls.as_object(),
                sel!(c"dictionaryWithObject:forKey:"),
                (yes, ffi::NSPasteboardURLReadingFileURLsOnlyKey),
            );
            let urls: *mut Object = send(
                self.board.as_object(),
                sel!(c"readObjectsForClasses:options:"),
                (classes.as_object(), options),
            );
            if urls.is_null() {
                return Vec::new();
            }
            let count: usize = send(urls, sel!(c"count"), ());
            (0..count)
                .filter_map(|i| {
                    let url: *mut Object = send(urls, sel!(c"objectAtIndex:"), (i,));
                    NSString::retained(send(url, sel!(c"path"), ()))
                })
                .map(|path| PathBuf::from(path.to_string_lossy()))
                .collect()
        }
    }

    /// What a paste carries (09 §4.4 item 6): the plain text and the files,
    /// each file given a reference in `files`. A file that cannot be read
    /// is reported and left out. `files` is borrowed only once the
    /// clipboard has been read, never across a message to it.
    pub fn content(&self, files: &RefCell<Files>) -> PastedContent {
        let text = self.text();
        let typed: Vec<(PathBuf, Option<String>)> = self
            .file_paths()
            .into_iter()
            .map(|path| {
                let mime = mime_type(&path);
                (path, mime)
            })
            .collect();
        let mut records = Vec::new();
        let mut files = files.borrow_mut();
        for (path, mime) in typed {
            match files.record(&path, mime) {
                Ok(file) => records.push(file),
                Err(problem) => report(&problem.0),
            }
        }
        PastedContent { text, files: records }
    }
}

impl Drop for Pasteboard {
    fn drop(&mut self) {
        if self.private {
            // SAFETY: `-releaseGlobally` takes nothing; the pasteboard is
            // ours and nothing uses it after this.
            unsafe { send::<_, ()>(self.board.as_object(), sel!(c"releaseGlobally"), ()) }
        }
    }
}

/// The MIME type of a file, from its extension (`UTType`, macOS 11).
pub fn mime_type(path: &Path) -> Option<String> {
    let extension = NSString::new(path.extension()?.to_str()?).ok()?;
    let cls = ClassRef::get(c"UTType").ok()?;
    // SAFETY: `+typeWithFilenameExtension:` takes an NSString and returns a
    // +0 UTType or nil; `-preferredMIMEType` returns a +0 NSString or nil.
    unsafe {
        let ty: *mut Object =
            send(cls.as_object(), sel!(c"typeWithFilenameExtension:"), (extension.as_object(),));
        if ty == nil() {
            return None;
        }
        NSString::retained(send(ty, sel!(c"preferredMIMEType"), ())).map(|s| s.to_string_lossy())
    }
}
