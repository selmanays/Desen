//! Native accessibility callbacks never hold a Tree/Driver borrow over SDK calls.
use super::super::ffi;
use super::super::foundation::NSString;
use super::*;
use desen_shell_apple::platform::semantics::{Consumer, Dispatch};

pub(super) fn install(view: Id_) -> Result<(), Error> {
    // SAFETY: actual allocated main-thread view, its state ivar is installed;
    // context is that same view and only our callback reads it while live.
    let consumer = unsafe { Consumer::create(view, view.cast(), dispatch as Dispatch) }?;
    let Some(state) = state_of(view) else { return Err(Error::Nil("native semantics view state")) };
    state.semantics.replace(consumer);
    Ok(())
}
pub(super) fn close(state: &ViewState) {
    let close = { state.semantics.borrow_mut().retire() };
    if let Some(close) = close {
        close.execute();
    }
}
pub(super) fn tick(
    state: &ViewState,
    diff: Option<desen_frame::SemanticsDiff>,
    density: f64,
    requests: &[ShellRequest],
) {
    let session = requests.iter().rev().find_map(|request| match request {
        ShellRequest::TextInput(s) => Some(s),
        _ => None,
    });
    let work = { state.semantics.borrow_mut().prepare(diff, density, session) };
    // No RefCell/Driver borrow survives an SDK call or notification.
    if let Some(work) = work
        && let Err(error) = work.execute()
    {
        report(&format!("native semantics: {error}"));
    }
}
unsafe fn native_string(value: *mut ffi::Object) -> Option<String> {
    if value.is_null() {
        return None;
    }
    // SAFETY: callback arguments are live NSString copies from this bridge's
    // immutable semantic snapshot, never arbitrary Rust C strings/objects.
    unsafe { NSString::retained(value) }.map(|s| s.to_string_lossy())
}
unsafe extern "C" fn dispatch(
    context: *mut std::ffi::c_void,
    token: u64,
    node: Id_,
    action: Id_,
    custom: Id_,
) -> ffi::BOOL {
    if MainThread::get().is_err() || context.is_null() {
        return ffi::NO;
    }
    let view: Id_ = context.cast();
    let Some(state) = state_of(view) else { return ffi::NO };
    if state.driver.is_closing() {
        return ffi::NO;
    }
    // SAFETY: same SDK bridge NSString arguments; convert before borrowing Tree.
    let (Some(node), Some(action)) = (unsafe { native_string(node) }, unsafe { native_string(action) })
    else {
        return ffi::NO;
    };
    // SAFETY: optional nil or actual custom identity from native element.
    let custom = unsafe { native_string(custom) };
    let input = {
        state
            .semantics
            .try_borrow_mut()
            .ok()
            .and_then(|mut tree| tree.input(token, &node, &action, custom.as_deref()))
    };
    let Some(input) = input else { return ffi::NO };
    state.deliver(Pending::Input(input));
    after_messages(state);
    // This BOOL admits the actual queued platform action, not an invented
    // Core consumed result or a successful scroll notification.
    ffi::YES
}
extern "C" fn roots(this: Id_, _: Sel) -> Id_ {
    let Some(state) = state_of(this) else { return nil() };
    let roots = { state.semantics.borrow().roots() };
    roots.map_or_else(nil, |roots| roots.get())
}
extern "C" fn not_element(_: Id_, _: Sel) -> ffi::BOOL {
    ffi::NO
}

extern "C" fn focused(this: Id_, _: Sel) -> Id_ {
    let Some(state) = state_of(this) else { return nil() };
    let owner = { state.semantics.borrow().roots() };
    owner.map_or_else(nil, |owner| owner.focused())
}
pub(super) fn methods() -> Vec<Method> {
    vec![
        method(c"accessibilityChildren", roots as extern "C" fn(Id_, Sel) -> Id_),
        method(c"accessibilityChildrenInNavigationOrder", roots as extern "C" fn(Id_, Sel) -> Id_),
        method(c"isAccessibilityElement", not_element as extern "C" fn(Id_, Sel) -> ffi::BOOL),
        method(c"accessibilityFocusedUIElement", focused as extern "C" fn(Id_, Sel) -> Id_),
    ]
}
