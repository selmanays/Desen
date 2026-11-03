//! SDK-backed native semantics custody. Pure Tree mutation is separated from
//! every Objective-C invocation because accessibility calls may reenter a view.
pub mod tree;
use super::{
    ffi,
    foundation::{NSArray, NSString},
    objc::{ClassRef, Error, Id, MainThread, Message, NSRect, sel, send},
};
use desen_frame::{AssistAction, InputKind, Politeness, SemanticsDiff, SemanticsNode};
use std::{cell::Cell, rc::Rc};
use tree::{Token, Tree};

pub type Dispatch = unsafe extern "C" fn(
    *mut std::ffi::c_void,
    u64,
    *mut ffi::Object,
    *mut ffi::Object,
    *mut ffi::Object,
) -> ffi::BOOL;
struct Native {
    raw: *mut std::ffi::c_void,
    closed: Cell<bool>,
}
impl Drop for Native {
    fn drop(&mut self) {
        // SAFETY: +1 ARC bridge handle, owned once by this shared Rust owner;
        // all users are main-thread-only and DAXRelease closes before release.
        unsafe { ffi::DAXRelease(self.raw) };
    }
}
#[derive(Default)]
pub struct Consumer {
    tree: Tree,
    native: Option<Rc<Native>>,
    target: Option<String>,
    cursor: Option<(Token, String)>,
    density: Option<f64>,
}
pub struct Prepared {
    native: Rc<Native>,
    density: f64,
    snapshots: Vec<(Token, SemanticsNode, Vec<String>)>,
    roots: Vec<String>,
    removed: Vec<String>,
    focus: Option<String>,
    focus_changed: bool,
    announcements: Vec<desen_frame::Announcement>,
    target: Option<String>,
}
impl Consumer {
    /// # Safety
    /// view/context remain valid until close and dispatch is the same live
    /// view's main-thread callback. No Rust borrow is retained by Objective-C.
    pub unsafe fn create(
        view: *mut ffi::Object,
        context: *mut std::ffi::c_void,
        dispatch: Dispatch,
    ) -> Result<Self, Error> {
        MainThread::get()?;
        // SAFETY: caller binds the actual view and stable context; ARC weak
        // view and explicit close fence every callback after retirement.
        let raw = unsafe { ffi::DAXCreate(view, context, dispatch) };
        if raw.is_null() {
            return Err(Error::Nil("DAXCreate"));
        }
        Ok(Self {
            tree: Tree::default(),
            native: Some(Rc::new(Native { raw, closed: Cell::new(false) })),
            target: None,
            cursor: None,
            density: None,
        })
    }
    /// Snapshot preparation performs no native calls and is safe inside the
    /// view's short RefCell borrow. Execute the returned work after it ends.
    pub fn prepare(
        &mut self,
        diff: Option<SemanticsDiff>,
        density: f64,
        session: Option<&desen_frame::TextInputSession>,
    ) -> Option<Prepared> {
        let mut target_changed = false;
        if let Some(session) = session {
            let target = if session.phase == desen_frame::TextInputPhase::Close {
                None
            } else {
                session.target.as_deref()
            };
            target_changed = self.target.as_deref() != target;
            if target_changed {
                self.target = target.map(str::to_owned);
            }
        }
        if diff.is_none() && !target_changed && self.density == Some(density) {
            return None;
        }
        self.density = Some(density);
        let native = self.native.as_ref()?.clone();
        if native.closed.get() {
            return None;
        }
        let changes = diff.map(|diff| self.tree.apply(diff)).unwrap_or_default();
        if self.cursor.as_ref().is_some_and(|(token, id)| self.tree.current(id, *token).is_none()) {
            self.cursor = None;
        }
        let snapshots = changes
            .upsert
            .iter()
            .filter_map(|id| {
                let entry = self.tree.get(id)?;
                Some((
                    entry.token,
                    entry.node.clone(),
                    self.tree.children(Some(id)).iter().map(|e| e.node.id.clone()).collect(),
                ))
            })
            .collect();
        Some(Prepared {
            native,
            density,
            snapshots,
            roots: self.tree.children(None).iter().map(|e| e.node.id.clone()).collect(),
            removed: changes.removed,
            focus: self.tree.focus().map(str::to_owned),
            focus_changed: changes.focus_changed,
            announcements: changes.announcements,
            target: self.target.clone(),
        })
    }
    pub fn input(&mut self, token: u64, id: &str, action: &str, custom: Option<&str>) -> Option<InputKind> {
        if self.native.as_ref()?.closed.get() {
            return None;
        }
        let token = Token(token);
        match action {
            "cursor-in" => {
                let input = self.tree.cursor(id, token)?;
                self.cursor = Some((token, id.to_owned()));
                Some(input)
            }
            "cursor-out" => {
                self.tree.current(id, token)?;
                if self.cursor.as_ref().is_none_or(|(current, node)| *current != token || node != id) {
                    return None;
                }
                self.cursor = None;
                Some(InputKind::AssistCursor(None))
            }
            _ => {
                let action = match action {
                    "activate" => AssistAction::Activate,
                    "focus" => AssistAction::Focus,
                    "increment" => AssistAction::Increment,
                    "decrement" => AssistAction::Decrement,
                    "dismiss" => AssistAction::Dismiss,
                    "scroll-forward" => AssistAction::ScrollForward,
                    "scroll-backward" => AssistAction::ScrollBackward,
                    "scroll-into-view" => AssistAction::ScrollIntoView,
                    "invoke" => AssistAction::Invoke(custom?.to_owned()),
                    _ => return None,
                };
                self.tree.assist(id, token, action).map(InputKind::Assist)
            }
        }
    }
    /// Pure fence first. Call native close with no Consumer/Driver borrow held.
    pub fn retire(&mut self) -> Option<Close> {
        self.tree.clear();
        self.target = None;
        self.cursor = None;
        self.density = None;
        let native = self.native.take()?;
        native.closed.set(true);
        Some(Close(native))
    }
    pub fn roots(&self) -> Option<Roots> {
        Some(Roots(self.native.as_ref()?.clone()))
    }
}
pub struct Close(Rc<Native>);
impl Close {
    pub fn execute(self) {
        // SAFETY: same live owner handle; all outstanding callbacks see closed.
        unsafe { ffi::DAXClose(self.0.raw) };
    }
}
pub struct Roots(Rc<Native>);
impl Roots {
    pub fn get(&self) -> *mut ffi::Object {
        if self.0.closed.get() {
            return std::ptr::null_mut();
        }
        // SAFETY: actual owner, main-thread getter. The +0 array survives the
        // caller's current native autorelease scope and retains its elements.
        unsafe { ffi::DAXRoots(self.0.raw) }
    }
    pub fn focused(&self) -> *mut ffi::Object {
        if self.0.closed.get() {
            return std::ptr::null_mut();
        }
        // SAFETY: retained live SDK owner; getter returns only the exact
        // Core keyboard focus projection, not an accessibility cursor fact.
        unsafe { ffi::DAXFocused(self.0.raw) }
    }
}
impl Prepared {
    pub fn execute(self) -> Result<(), Error> {
        MainThread::get()?;
        if self.native.closed.get() {
            return Ok(());
        }
        // SAFETY: owner handle is retained by this work item; no Rust caller
        // borrow survives execution. Density is the actual tick's value.
        unsafe { ffi::DAXSetDensity(self.native.raw, self.density) };
        for id in &self.removed {
            let id = NSString::new(id)?;
            // SAFETY: actual NSString and live owner; removal clears stale values.
            unsafe { ffi::DAXRemove(self.native.raw, id.as_object()) };
        }
        for (token, node, children) in &self.snapshots {
            let id = NSString::new(&node.id)?;
            let snapshot = snapshot(node, children)?;
            // SAFETY: immutable dictionary owns every value, retained by the SDK
            // element before this temporary bridge work is dropped.
            unsafe { ffi::DAXUpsert(self.native.raw, id.as_object(), token.0, snapshot.as_object()) };
        }
        let roots = strings(&self.roots)?;
        let focus = self.focus.as_deref().map(NSString::new).transpose()?;
        let target = self.target.as_deref().map(NSString::new).transpose()?;
        // SAFETY: arrays/optional strings are live for the call; helper copies
        // roots and holds the exact session target, never a caret-based guess.
        unsafe {
            ffi::DAXSetRootsAndFocus(
                self.native.raw,
                roots.as_object(),
                focus.as_ref().map_or(std::ptr::null_mut(), |s| s.as_object()),
            );
            ffi::DAXSetInputTarget(
                self.native.raw,
                target.as_ref().map_or(std::ptr::null_mut(), |s| s.as_object()),
            );
            ffi::DAXNotify(
                self.native.raw,
                super::objc::to_bool(!self.snapshots.is_empty() || !self.removed.is_empty()),
                super::objc::to_bool(self.focus_changed),
            );
        }
        for notice in &self.announcements {
            if notice.politeness == Politeness::Off {
                continue;
            }
            let text = NSString::new(&notice.text)?;
            // SAFETY: announcement preserves Core task order and actual priority;
            // the platform may reenter, but no Driver/Tree borrow is held.
            unsafe {
                ffi::DAXAnnounce(
                    self.native.raw,
                    text.as_object(),
                    super::objc::to_bool(notice.politeness == Politeness::Assertive),
                )
            };
        }
        Ok(())
    }
}
fn strings(values: &[String]) -> Result<Id<NSArray>, Error> {
    let values: Vec<_> = values.iter().map(|s| NSString::new(s)).collect::<Result<_, _>>()?;
    NSArray::of(&values.iter().map(|s| s.as_object()).collect::<Vec<_>>())
}
fn dict(values: Vec<(&str, Id<ffi::Object>)>) -> Result<Id<ffi::Object>, Error> {
    let keys: Vec<_> = values.iter().map(|(key, _)| NSString::new(key)).collect::<Result<_, _>>()?;
    let objects: Vec<_> = values.iter().map(|(_, value)| value.as_object()).collect();
    let key_objects: Vec<_> = keys.iter().map(|key| key.as_object()).collect();
    let class = ClassRef::get(c"NSDictionary")?;
    // SAFETY: keys and values are non-nil real Foundation objects. NSDictionary
    // copies keys and retains all values before returning the +0 result.
    let raw = unsafe {
        send(
            class.as_object(),
            sel!(c"dictionaryWithObjects:forKeys:count:"),
            (objects.as_ptr(), key_objects.as_ptr(), objects.len()),
        )
    };
    // SAFETY: nil or live +0 NSDictionary; retain once for this bridge value.
    unsafe { Id::retain(raw) }.ok_or(Error::Nil("NSDictionary projection"))
}
fn text(value: &str) -> Result<Id<ffi::Object>, Error> {
    let value = NSString::new(value)?;
    // SAFETY: actual live NSString; one independent retained generic owner.
    unsafe { Id::retain(value.as_object()) }.ok_or(Error::Nil("NSString projection"))
}
fn array(values: Vec<Id<ffi::Object>>) -> Result<Id<ffi::Object>, Error> {
    let values = NSArray::of(&values.iter().map(|v| v.as_object()).collect::<Vec<_>>())?;
    // SAFETY: actual live NSArray; retain once as generic Foundation object.
    unsafe { Id::retain(values.as_object()) }.ok_or(Error::Nil("NSArray projection"))
}
fn number(value: bool) -> Result<Id<ffi::Object>, Error> {
    let class = ClassRef::get(c"NSNumber")?;
    // SAFETY: NSNumber factory takes SDK BOOL and returns +0 non-nil NSNumber.
    let raw = unsafe { send(class.as_object(), sel!(c"numberWithBool:"), (super::objc::to_bool(value),)) };
    // SAFETY: nil or actual +0 NSNumber.
    unsafe { Id::retain(raw) }.ok_or(Error::Nil("NSNumber projection"))
}
fn snapshot(node: &SemanticsNode, children: &[String]) -> Result<Id<ffi::Object>, Error> {
    let mut values = vec![
        ("name", text(&node.name)?),
        ("role", text(&node.role)?),
        ("description", text(&node.description)?),
        ("protected", number(node.protected)?),
        ("children", array(children.iter().map(|id| text(id)).collect::<Result<_, _>>()?)?),
        ("actions", array(node.actions.iter().map(|a| text(a)).collect::<Result<_, _>>()?)?),
        (
            "states",
            dict(node.states.iter().map(|(k, v)| Ok((k.as_str(), text(v)?))).collect::<Result<_, Error>>()?)?,
        ),
        (
            "relations",
            dict(
                node.relations
                    .iter()
                    .map(|(k, ids)| {
                        Ok((k.as_str(), array(ids.iter().map(|id| text(id)).collect::<Result<_, _>>()?)?))
                    })
                    .collect::<Result<_, Error>>()?,
            )?,
        ),
        (
            "customActions",
            array(
                node.custom_actions
                    .iter()
                    .map(|a| dict(vec![("name", text(&a.name)?), ("label", text(&a.label)?)]))
                    .collect::<Result<_, _>>()?,
            )?,
        ),
        ("nameFromRelation", number(node.name_from_relation)?),
        ("descriptionFromRelation", number(node.description_from_relation)?),
    ];
    if let Some(live) = node.live {
        values.push((
            "live",
            dict(vec![
                (
                    "politeness",
                    text(match live.politeness {
                        Politeness::Off => "off",
                        Politeness::Polite => "polite",
                        Politeness::Assertive => "assertive",
                    })?,
                ),
                ("atomic", number(live.atomic)?),
                ("busy", number(live.busy)?),
            ])?,
        ));
    }
    if let Some(parent) = &node.parent {
        values.push(("parent", text(parent)?));
    }
    if !node.protected
        && let Some(value) = &node.value
    {
        values.push(("value", text(value)?));
    }
    let rect = NSRect::new(
        node.bounds.x.into(),
        node.bounds.y.into(),
        node.bounds.width.into(),
        node.bounds.height.into(),
    );
    let class = ClassRef::get(c"NSValue")?;
    #[cfg(target_os = "macos")]
    let selector = sel!(c"valueWithRect:");
    #[cfg(not(target_os = "macos"))]
    let selector = sel!(c"valueWithCGRect:");
    // SAFETY: NSRect is the same target CGFloat rectangle ABI; native wrapper
    // selects the actual SDK NSValue factory for AppKit vs UIKit.
    let raw = unsafe { send(class.as_object(), selector, (rect,)) };
    // SAFETY: factory returned nil or live +0 NSValue.
    let bounds = unsafe { Id::retain(raw) }.ok_or(Error::Nil("semantic bounds projection"))?;
    values.push(("bounds", bounds));
    dict(values)
}
