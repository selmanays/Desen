//! Tests that need the runtime but no window; they run on libtest's worker
//! threads, so nothing here touches AppKit instances.

use super::ffi::{BOOL, Object};
use super::foundation::{NSArray, NSBundle, NSString, NSValue, current_locale, time_zone_name};
use super::objc::*;

#[test]
fn looks_up_classes_and_selectors() {
    assert!(ClassRef::get(c"NSObject").is_ok());
    assert!(ClassRef::get(c"NSApplication").is_ok(), "AppKit is loaded");
    assert!(ClassRef::get(c"CALayer").is_ok(), "QuartzCore is loaded");
    assert_eq!(ClassRef::get(c"NoSuchClass"), Err(Error::MissingClass(c"NoSuchClass")));
    assert_eq!(sel!(c"setTitle:").name(), "setTitle:");
    assert_eq!(sel!(c"setTitle:"), Sel::register(c"setTitle:"));
    assert_eq!(Sel::null().name(), "");
    let view = ClassRef::get(c"NSView").unwrap();
    assert!(view.instances_respond_to(sel!(c"displayLinkWithTarget:selector:")), "macOS 14 or later");
    assert!(!view.instances_respond_to(sel!(c"noSuchMethod:")));
}

#[test]
fn delegate_method_encodings_match_foundation() {
    // AppKit is loaded: it makes the download delegate's protocol known.
    assert_eq!(super::http::check_delegate(), Ok(()));
}

#[test]
fn tests_run_off_the_main_thread() {
    assert_eq!(MainThread::get().err(), Some(Error::NotMainThread));
}

#[test]
fn strings_round_trip() {
    // A leading U+FEFF and surrogate pairs survive; so does an interior NUL.
    for s in ["", "a\0b", "ğüş", "😀e\u{301}", "\u{FEFF}x", "𝄞\u{FEFF}", "日本語"] {
        let ns = NSString::new(s).unwrap();
        assert_eq!(ns.len_utf16(), s.encode_utf16().count(), "{s:?}");
        assert_eq!(ns.to_string_lossy(), s);
        assert!(ns.equals(&NSString::new(s).unwrap()));
    }
    assert_eq!(NSString::new("😀").unwrap().to_utf16(), [0xD83D, 0xDE00]);
    // A lone surrogate is kept by NSString and replaced on the way out.
    let lone = NSString::from_utf16(&[0x61, 0xD800]).unwrap();
    assert_eq!(lone.len_utf16(), 2);
    assert_eq!(lone.to_string_lossy(), "a\u{FFFD}");
    assert!(!NSString::new("a").unwrap().equals(&NSString::new("b").unwrap()));
}

#[test]
fn passes_and_returns_structs() {
    let rect = NSRect::new(1.5, -2.0, 300.0, 4e9);
    assert_eq!(NSValue::from_rect(rect).unwrap().rect(), rect);
}

#[test]
fn arrays_hold_objects() {
    let a = NSString::new("a").unwrap();
    let b = NSString::new("b").unwrap();
    let array = NSArray::of(&[a.as_object(), b.as_object()]).unwrap();
    assert_eq!(array.count(), 2);
    // SAFETY: the array's elements are live NSStrings.
    let first = unsafe { NSString::retained(array.first()) }.unwrap();
    assert_eq!(first.to_string_lossy(), "a");
    let empty = NSArray::of(&[]).unwrap();
    assert!(empty.first().is_null());
}

#[test]
fn reads_the_process_and_the_user() {
    // A test binary is not a bundle: no identifier, no resources.
    let bundle = NSBundle::main().unwrap();
    assert_eq!(bundle.identifier(), None);
    assert_eq!(bundle.resource("app", "dsnpkg"), None);
    let locale = current_locale().unwrap();
    assert!(locale.tag().is_some(), "{locale:?} makes a tag");
    assert!(time_zone_name().is_some_and(|z| !z.is_empty()));
}

#[test]
fn a_class_name_registers_once() {
    let nsobject = ClassRef::get(c"NSObject").unwrap();
    let first = ClassBuilder::new(c"DesenTestOnce", nsobject).unwrap().register();
    assert_eq!(ClassRef::get(c"DesenTestOnce"), Ok(first));
    assert_eq!(
        ClassBuilder::new(c"DesenTestOnce", nsobject).err(),
        Some(Error::ClassExists(c"DesenTestOnce"))
    );
    // An unregistered pair is disposed on drop, freeing the name.
    drop(ClassBuilder::new(c"DesenTestScratch", nsobject).unwrap());
    let again = ClassBuilder::new(c"DesenTestScratch", nsobject).unwrap();
    assert_eq!(again.name(), c"DesenTestScratch");
}

extern "C" fn twice(_this: *mut Object, _cmd: Sel, x: isize) -> isize {
    x * 2
}

extern "C" fn area(_this: *mut Object, _cmd: Sel, r: NSRect) -> f64 {
    r.size.width * r.size.height
}

extern "C" fn grow(_this: *mut Object, _cmd: Sel, r: NSRect, by: f64) -> NSRect {
    NSRect { origin: r.origin, size: NSSize { width: r.size.width + by, height: r.size.height + by } }
}

extern "C" fn same(this: *mut Object, _cmd: Sel, other: *mut Object) -> BOOL {
    to_bool(this == other)
}

extern "C" fn hash(_this: *mut Object, _cmd: Sel) -> usize {
    7
}

#[test]
fn defines_and_calls_methods_on_a_runtime_class() {
    let nsobject = ClassRef::get(c"NSObject").unwrap();
    let mut b = ClassBuilder::new(c"DesenTestMath", nsobject).unwrap();
    let methods = [
        method(c"twice:", twice as extern "C" fn(*mut Object, Sel, isize) -> isize),
        method(c"area:", area as extern "C" fn(*mut Object, Sel, NSRect) -> f64),
        method(c"grow:by:", grow as extern "C" fn(*mut Object, Sel, NSRect, f64) -> NSRect),
    ];
    for m in &methods {
        // SAFETY: the sends below use exactly these signatures.
        unsafe { b.add_method(m) }.unwrap();
    }
    let cls = b.register();
    // SAFETY: `+new` returns a +1 instance.
    let obj: Id<Object> = unsafe {
        let raw: *mut Object = send(cls.as_object(), sel!(c"new"), ());
        Id::from_owned(raw).unwrap()
    };
    let r = NSRect::new(1.0, 2.0, 3.0, 4.0);
    // SAFETY: each send uses the signature its method was added with;
    // `-respondsToSelector:` takes a SEL and returns BOOL.
    unsafe {
        assert_eq!(send::<_, isize>(obj.as_ptr(), sel!(c"twice:"), (21isize,)), 42);
        assert_eq!(send::<_, f64>(obj.as_ptr(), sel!(c"area:"), (r,)), 12.0);
        let g: NSRect = send(obj.as_ptr(), sel!(c"grow:by:"), (r, 1.0f64));
        assert_eq!(g.size, NSSize { width: 4.0, height: 5.0 });
        let responds: BOOL = send(obj.as_ptr(), sel!(c"respondsToSelector:"), (sel!(c"grow:by:"),));
        assert!(bool_of(responds));
    }
    let clone = obj.clone();
    assert_eq!(clone.as_ptr(), obj.as_ptr());
}

#[test]
fn overrides_match_the_inherited_encodings() {
    let nsobject = ClassRef::get(c"NSObject").unwrap();
    let overrides = [
        method(c"isEqual:", same as extern "C" fn(*mut Object, Sel, *mut Object) -> BOOL),
        method(c"hash", hash as extern "C" fn(*mut Object, Sel) -> usize),
    ];
    let mut b = ClassBuilder::new(c"DesenTestOverrides", nsobject).unwrap();
    for m in &overrides {
        let expected = inherited_method_types(nsobject, m.sel).unwrap();
        assert_eq!(m.types, strip_offsets(&expected), "{:?}", m.sel);
        // SAFETY: the encoding matches NSObject's, checked above.
        unsafe { b.add_method(m) }.unwrap();
    }
    let cls = b.register();
    // SAFETY: `+new` returns a +1 instance.
    let obj: Id<Object> = unsafe { Id::from_owned(send(cls.as_object(), sel!(c"new"), ())).unwrap() };
    // SAFETY: `-isEqual:` takes an object and returns BOOL.
    let equal: BOOL = unsafe { send(obj.as_ptr(), sel!(c"isEqual:"), (obj.as_ptr(),)) };
    assert!(bool_of(equal));
    // SAFETY: `-hash` returns NSUInteger.
    assert_eq!(unsafe { send::<_, usize>(obj.as_ptr(), sel!(c"hash"), ()) }, 7);
    assert_eq!(strip_offsets("v24@0:8@16"), "v@:@");
}

#[test]
fn ivars_have_offsets() {
    let nsobject = ClassRef::get(c"NSObject").unwrap();
    let mut b = ClassBuilder::new(c"DesenTestIvar", nsobject).unwrap();
    b.add_ivar::<*mut std::ffi::c_void>(c"slot").unwrap();
    assert_eq!(b.add_ivar::<*mut std::ffi::c_void>(c"slot"), Err(Error::AddIvar(c"slot")));
    let cls = b.register();
    assert!(ivar_offset(cls, c"slot").unwrap() >= 8, "after the isa pointer");
    assert_eq!(ivar_offset(cls, c"none"), Err(Error::MissingIvar(c"none")));
}

#[test]
fn pools_nest() {
    let outer = autoreleasepool(|| {
        let inner = autoreleasepool(|| NSArray::of(&[]).unwrap().count());
        inner + NSArray::of(&[]).unwrap().count()
    });
    assert_eq!(outer, 0);
}

#[test]
fn view_methods_match_appkit() {
    let (cls, offset) = super::view::view_class().unwrap();
    assert!(offset > 0);
    assert!(cls.conforms_to(c"NSWindowDelegate"));
    assert!(cls.conforms_to(c"NSDraggingSource"));
    assert!(cls.conforms_to(c"NSTextInputClient"));
    let nsview = ClassRef::get(c"NSView").unwrap();
    let mut own = Vec::new();
    for m in super::view::methods() {
        let inherited = inherited_method_types(nsview, m.sel);
        let delegate = protocol_method_types(c"NSWindowDelegate", m.sel, false);
        let client = protocol_method_types(c"NSTextInputClient", m.sel, true);
        let validation = protocol_method_types(c"NSMenuItemValidation", m.sel, true);
        let drag = protocol_method_types(c"NSDraggingSource", m.sel, true)
            .or_else(|| protocol_method_types(c"NSDraggingSource", m.sel, false));
        // The Edit actions are NSText's.
        let edit = inherited_method_types(ClassRef::get(c"NSText").unwrap(), m.sel);
        match inherited.or(delegate).or(client).or(validation).or(drag).or(edit) {
            Some(expected) => assert_eq!(m.types, strip_offsets(&expected), "{:?}", m.sel),
            None => own.push(m.sel.to_str().unwrap()),
        }
    }
    assert_eq!(
        own,
        [
            "desenFrame:",
            "desenTimer:",
            "desenSettingsChanged:",
            "desenWillTerminate:",
            "desenMenuSelectAll:",
            "desenShowEditMenu:"
        ],
        "every other method is AppKit's"
    );
}

#[test]
fn delegate_methods_match_appkit() {
    let cls = super::app::delegate_class().unwrap();
    assert!(cls.conforms_to(c"NSApplicationDelegate"));
    let methods = super::app::delegate_methods();
    assert_eq!(methods.len(), 2);
    for m in methods {
        let expected = protocol_method_types(c"NSApplicationDelegate", m.sel, false)
            .unwrap_or_else(|| panic!("{:?} is not an NSApplicationDelegate method", m.sel));
        assert_eq!(m.types, strip_offsets(&expected), "{:?}", m.sel);
    }
}

#[test]
fn application_methods_match_appkit() {
    let cls = super::app::application_class().unwrap();
    let nsapplication = ClassRef::get(c"NSApplication").unwrap();
    for m in super::app::application_methods() {
        let expected = inherited_method_types(nsapplication, m.sel).unwrap();
        assert_eq!(m.types, strip_offsets(&expected), "{:?}", m.sel);
        assert_eq!(inherited_method_types(cls, m.sel).map(|t| strip_offsets(&t)), Some(m.types.clone()));
    }
}

#[test]
fn the_view_answers_every_required_text_input_client_method() {
    let names: Vec<&str> = super::text::methods().iter().map(|m| m.sel.to_str().unwrap()).collect();
    for required in [
        "insertText:replacementRange:",
        "doCommandBySelector:",
        "setMarkedText:selectedRange:replacementRange:",
        "unmarkText",
        "selectedRange",
        "markedRange",
        "hasMarkedText",
        "attributedSubstringForProposedRange:actualRange:",
        "validAttributesForMarkedText",
        "firstRectForCharacterRange:actualRange:",
        "characterIndexForPoint:",
    ] {
        assert!(names.contains(&required), "{required}");
        let sel = std::ffi::CString::new(required).unwrap();
        let sel: &'static std::ffi::CStr = Box::leak(sel.into_boxed_c_str());
        assert!(protocol_method_types(c"NSTextInputClient", sel, true).is_some(), "{required} is required");
    }
}

#[test]
fn ranges_cross_as_ns_ranges() {
    use super::text::{NOT_FOUND, ns_range, range_of};
    use crate::text_input::Range16;
    assert_eq!(range_of(NSRange { location: 2, length: 3 }), Some(Range16::new(2, 5)));
    assert_eq!(range_of(NSRange { location: NOT_FOUND, length: 0 }), None);
    assert_eq!(ns_range(Some(Range16::new(4, 6))), NSRange { location: 4, length: 2 });
    assert_eq!(ns_range(None), NSRange { location: NOT_FOUND, length: 0 });
    assert_eq!(NOT_FOUND, 0x7FFF_FFFF_FFFF_FFFF, "NSNotFound is NSIntegerMax");
}
