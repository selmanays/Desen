//! UIKit's genuine UIDragInteraction consumes only an actual prepared Core offer.
mod provider;
use super::*;
use desen_frame::{DragEffect, DragFile, PointerButton, PointerPhase};
use desen_shell::host::DragBitmap;
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

pub(super) struct Offer {
    pub id: u64,
    pub input: u64,
    pub pointer: u64,
    pub effect: DragEffect,
    pub text: Option<String>,
    pub files: Vec<DragFile>,
    pub image: Option<DragBitmap>,
    pub image_required: bool,
}
#[derive(Default)]
pub(super) struct Outgoing {
    press: Option<(u64, u64)>,
    prepared: Option<Offer>,
    active: Option<Active>,
}
struct Active {
    id: u64,
    session: Id<Object>,
    phase: Arc<AtomicU8>,
    items: Vec<Id<Object>>,
    preview: Option<Id<Object>>,
    target: Option<Id<Object>>,
    started: bool,
    terminal: bool,
    transferred: bool,
}
pub(super) fn supports(effect: DragEffect) -> bool {
    effect == DragEffect::Copy
}
impl Outgoing {
    pub(super) fn input(&mut self, id: u64, pointer: &desen_frame::PointerInput) {
        match (pointer.kind, pointer.button) {
            (PointerPhase::Down, Some(PointerButton::Primary)) => self.press = Some((id, pointer.pointer)),
            (PointerPhase::Up, Some(PointerButton::Primary)) | (PointerPhase::Cancel, _) => {
                self.press = None;
                if self.active.is_none() {
                    self.prepared = None;
                }
            }
            _ => {}
        }
    }
    pub(super) fn cancel(&mut self, id: u64) {
        if self.prepared.as_ref().is_some_and(|offer| offer.id == id) {
            self.prepared = None;
        }
        if self.active.as_ref().is_some_and(|active| active.id == id && !active.terminal)
            && let Some(active) = self.active.take()
        {
            active.phase.store(3, Ordering::Release);
        }
    }
    pub(super) fn clear(&mut self) {
        self.prepared = None;
        self.press = None;
        if let Some(active) = self.active.take()
            && !active.terminal
        {
            active.phase.store(3, Ordering::Release);
        }
    }
}

#[cfg(test)]
pub(super) fn check_close_custody() -> Result<(), Error> {
    for (terminal, initial, expected) in [(true, 2, 2), (false, 1, 3), (true, 3, 3)] {
        // SAFETY: clear only drops this opaque retained owner; the fixture
        // never messages it as a UIDragSession or claims a physical transfer.
        let session = unsafe { super::super::foundation::new_object(c"NSObject")? };
        let phase = Arc::new(AtomicU8::new(initial));
        let mut outgoing = Outgoing {
            active: Some(Active {
                id: 1,
                session,
                phase: phase.clone(),
                items: Vec::new(),
                preview: None,
                target: None,
                started: true,
                terminal,
                transferred: false,
            }),
            ..Outgoing::default()
        };
        outgoing.clear();
        assert!(outgoing.active.is_none());
        assert_eq!(phase.load(Ordering::Acquire), expected, "accepted transfer survives source close");
    }
    Ok(())
}
fn reply(state: &ViewState, id: u64, part: DataPart) {
    state.deliver(Pending::Data(DataReply { request: id, part }));
    after_messages(state);
}
fn refused(state: &ViewState, id: u64, message: &str) {
    reply(state, id, DataPart::Error { kind: DataErrorKind::Unsupported, message: message.into() });
}
fn enabled(state: &ViewState, value: bool) {
    let interaction = state.drag_bridge.borrow().clone();
    if let Some(interaction) = interaction {
        // SAFETY: actual main-thread UIDragInteraction; no RefCell borrow held.
        unsafe {
            send::<_, ()>(interaction.as_object(), sel!(c"setEnabled:"), (if value { YES } else { NO },));
        }
    }
}
pub(super) fn attach(this: Id_) -> Result<(), Error> {
    let state = state_of(this).ok_or(Error::Nil("drag view state"))?;
    let class = ClassRef::get(c"UIDragInteraction")?;
    // SAFETY: the live view implements the installed UIDragInteractionDelegate.
    let interaction = unsafe {
        let raw: Id_ = send(class.as_object(), sel!(c"alloc"), ());
        let raw: Id_ = send(raw, sel!(c"initWithDelegate:"), (this,));
        let interaction = Id::<Object>::from_owned(raw).ok_or(Error::Nil("UIDragInteraction"))?;
        send::<_, ()>(interaction.as_object(), sel!(c"setEnabled:"), (NO,));
        send::<_, ()>(interaction.as_object(), sel!(c"setAllowsSimultaneousRecognitionDuringLift:"), (YES,));
        send::<_, ()>(this, sel!(c"addInteraction:"), (interaction.as_object(),));
        interaction
    };
    *state.drag_bridge.borrow_mut() = Some(interaction);
    Ok(())
}
pub(super) fn refresh(state: &ViewState) {
    let enabled_now = {
        let outgoing = state.outgoing_drag.borrow();
        outgoing.prepared.is_some() || outgoing.active.is_some()
    };
    enabled(state, enabled_now);
}
pub(super) fn prepare(state: &ViewState, offer: Offer) {
    let id = offer.id;
    let current = {
        let outgoing = state.outgoing_drag.borrow();
        outgoing.active.is_none() && outgoing.press == Some((offer.input, offer.pointer))
    };
    if !supports(offer.effect) {
        refused(
            state,
            id,
            "UIKit cross-application drags are Copy only; authored Move/Link are not remapped",
        );
        return;
    }
    if !current || state.driver.is_closing() || state.touches.borrow().sole_pointer() != Some(offer.pointer) {
        refused(state, id, "UIKit drag offer is not the sole current primary pointer");
        return;
    }
    if offer.image_required && offer.image.is_none() {
        refused(state, id, "actual UIKit drag preview is unavailable");
        return;
    }
    if offer.text.is_none() && offer.files.is_empty() {
        refused(state, id, "no UIKit-exportable payload");
        return;
    }
    let previous = state.outgoing_drag.borrow_mut().prepared.replace(offer);
    if let Some(previous) = previous
        && previous.id != id
    {
        refused(state, previous.id, "UIKit drag offer was superseded");
    }
    // This does not synthesize a touch/lift. ClaimStart-only timing may be too
    // late for UIKit; early genuine eligibility remains a separate Core seam.
    enabled(state, true);
}
fn empty() -> Id_ {
    NSArray::of(&[])
        .map(|array| {
            // SAFETY: return a +0 object to UIKit, retaining past Rust wrapper Drop.
            unsafe {
                let raw: Id_ = send(array.as_object(), sel!(c"retain"), ());
                send(raw, sel!(c"autorelease"), ())
            }
        })
        .unwrap_or(nil())
}
pub(super) extern "C" fn items(this: Id_, _: Sel, _interaction: Id_, session: Id_) -> Id_ {
    let Some(state) = state_of(this) else { return empty() };
    let offer = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let Some(offer) = outgoing.prepared.take() else { return empty() };
        if outgoing.active.is_some()
            || outgoing.press != Some((offer.input, offer.pointer))
            || state.touches.borrow().sole_pointer() != Some(offer.pointer)
        {
            drop(outgoing);
            refused(state, offer.id, "stale UIKit drag press");
            return empty();
        }
        offer
    };
    let id = offer.id;
    let Some(density) =
        state.driver.with_session(|s| s.frame_density()).filter(|d| d.is_finite() && *d > 0.0)
    else {
        refused(state, id, "current UIKit raster density unavailable");
        return empty();
    };
    let phase = Arc::new(AtomicU8::new(0));
    let result = (|| -> Result<Active, Error> {
        // SAFETY: delegate callback supplies the live UIKit session/view.
        let position: NSPoint = unsafe { send(session, sel!(c"locationInView:"), (this,)) };
        let (preview, target) = preview(this, offer.image.as_ref(), density, position)?;
        let providers = provider::items(offer.text, offer.files, &state.files.borrow(), phase.clone())?;
        let mut items = Vec::new();
        for (index, item_provider) in providers.into_iter().enumerate() {
            let class = ClassRef::get(c"UIDragItem")?;
            // SAFETY: actual typed NSItemProvider; initializer retains it.
            let item = unsafe {
                let raw: Id_ = send(class.as_object(), sel!(c"alloc"), ());
                let raw: Id_ = send(raw, sel!(c"initWithItemProvider:"), (item_provider.as_object(),));
                Id::<Object>::from_owned(raw).ok_or(Error::Nil("UIDragItem"))?
            };
            provider::set_preview(&item, if index == 0 { preview.as_ref() } else { None })?;
            items.push(item);
        }
        if items.is_empty() {
            return Err(Error::Unavailable("native drag items"));
        }
        // SAFETY: live callback session kept through its actual terminal/transfer.
        let session = unsafe { Id::<Object>::retain(session) }.ok_or(Error::Nil("UIDragSession"))?;
        Ok(Active {
            id,
            session,
            phase,
            items,
            preview,
            target,
            started: false,
            terminal: false,
            transferred: false,
        })
    })();
    match result {
        Ok(active) => {
            let array = match NSArray::of(&active.items.iter().map(|i| i.as_object()).collect::<Vec<_>>()) {
                Ok(array) => array,
                Err(error) => {
                    refused(state, id, &error.to_string());
                    return empty();
                }
            };
            state.outgoing_drag.borrow_mut().active = Some(active);
            // SAFETY: same +0 array return convention as empty().
            unsafe {
                let raw: Id_ = send(array.as_object(), sel!(c"retain"), ());
                send(raw, sel!(c"autorelease"), ())
            }
        }
        Err(error) => {
            refused(state, id, &error.to_string());
            enabled(state, false);
            empty()
        }
    }
}
pub(super) extern "C" fn will_begin(this: Id_, _: Sel, _: Id_, session: Id_) {
    let Some(state) = state_of(this) else { return };
    let id = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let Some(active) = outgoing.active.as_mut() else { return };
        if active.session.as_object() != session || active.started {
            return;
        }
        active.started = true;
        active.phase.store(1, Ordering::Release);
        active.id
    };
    reply(state, id, DataPart::Update { value: ReplyValue::Bool(true) });
}
pub(super) extern "C" fn ended(this: Id_, _: Sel, _: Id_, session: Id_, operation: usize) {
    let Some(state) = state_of(this) else { return };
    let terminal = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let Some(active) = outgoing.active.as_mut() else { return };
        if active.session.as_object() != session || active.terminal {
            return;
        }
        active.terminal = true;
        // UIDropOperationCopy=2 is the sole representable outward effect.
        let accepted = active.started && operation == 2;
        active.phase.store(if accepted { 2 } else { 3 }, Ordering::Release);
        (active.id, accepted, active.started, active.transferred)
    };
    reply(
        state,
        terminal.0,
        if terminal.2 { DataPart::End { value: ReplyValue::Bool(terminal.1) } } else { DataPart::Cancelled },
    );
    if !terminal.1 || terminal.3 {
        retire_session(state, terminal.0, session);
    }
}
fn retire_session(state: &ViewState, id: u64, session: Id_) {
    {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        if !outgoing
            .active
            .as_ref()
            .is_some_and(|active| active.id == id && active.session.as_object() == session)
        {
            return;
        }
        if let Some(active) = outgoing.active.take() {
            active.phase.store(3, Ordering::Release);
        }
        // Transfer is not a physical pointer event. Up/Cancel owns press
        // retirement; an older transfer must not erase a newer real press.
    }
    refresh(state);
}
pub(super) extern "C" fn transferred(this: Id_, _: Sel, _: Id_, session: Id_) {
    let Some(state) = state_of(this) else { return };
    let terminal = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let Some(active) = outgoing.active.as_mut() else { return };
        if active.session.as_object() != session {
            return;
        }
        active.transferred = true;
        // SDK documents this after didEnd. Retaining the observed fact also
        // makes an early/reentrant notification unable to lose Core's End.
        active.terminal.then_some(active.id)
    };
    if let Some(id) = terminal {
        retire_session(state, id, session);
    }
}
pub(super) extern "C" fn no_move(_: Id_, _: Sel, _: Id_, _: Id_) -> BOOL {
    NO
}
pub(super) extern "C" fn external(_: Id_, _: Sel, _: Id_, _: Id_) -> BOOL {
    NO
}
pub(super) extern "C" fn full_size(_: Id_, _: Sel, _: Id_, _: Id_) -> BOOL {
    YES
}
pub(super) extern "C" fn lift_preview(this: Id_, _: Sel, _: Id_, item: Id_, session: Id_) -> Id_ {
    let Some(state) = state_of(this) else { return nil() };
    let outgoing = state.outgoing_drag.borrow();
    let Some(active) = outgoing.active.as_ref().filter(|a| {
        a.session.as_object() == session && a.items.first().is_some_and(|i| i.as_object() == item)
    }) else {
        return nil();
    };
    let (Some(view), Some(target)) = (&active.preview, &active.target) else { return nil() };
    let Ok(class) = ClassRef::get(c"UITargetedDragPreview") else { return nil() };
    let Ok(parameters) = provider::parameters() else { return nil() };
    // SAFETY: explicit target uses the actual source window; the preview view
    // need not be in a window per installed UITargetedPreview designated init.
    unsafe {
        let raw: Id_ = send(class.as_object(), sel!(c"alloc"), ());
        let raw: Id_ = send(
            raw,
            sel!(c"initWithView:parameters:target:"),
            (view.as_object(), parameters.as_object(), target.as_object()),
        );
        send(raw, sel!(c"autorelease"), ())
    }
}
type DragPreview = (Option<Id<Object>>, Option<Id<Object>>);

fn preview(
    this: Id_,
    image: Option<&DragBitmap>,
    density: f64,
    position: NSPoint,
) -> Result<DragPreview, Error> {
    let Some(image) = image else { return Ok((None, None)) };
    let bitmap = &image.bitmap;
    let length = (bitmap.width as usize).checked_mul(bitmap.height as usize).and_then(|n| n.checked_mul(4));
    if length != Some(bitmap.pixels.len()) || !image.hotspot.x.is_finite() || !image.hotspot.y.is_finite() {
        return Err(Error::Unavailable("actual drag bitmap"));
    }
    let cg = quartz::cg_image_of(&bitmap.pixels, bitmap.width as usize, bitmap.height as usize)?;
    let class = ClassRef::get(c"UIImage")?;
    // SAFETY: actual premultiplied image, real density, UIImageOrientationUp=0.
    let ui_image: Id_ = unsafe {
        send(
            class.as_object(),
            sel!(c"imageWithCGImage:scale:orientation:"),
            (cg.as_ptr().cast_mut().cast::<Object>(), density, 0isize),
        )
    };
    let class = ClassRef::get(c"UIImageView")?;
    // SAFETY: UIImageView owns the actual image; never added to the source tree.
    let view = unsafe {
        let raw: Id_ = send(class.as_object(), sel!(c"alloc"), ());
        let raw: Id_ = send(raw, sel!(c"initWithImage:"), (ui_image,));
        Id::<Object>::from_owned(raw).ok_or(Error::Nil("drag UIImageView"))?
    };
    let center = NSPoint {
        x: position.x + (f64::from(bitmap.width) / 2.0 - f64::from(image.hotspot.x)) / density,
        y: position.y + (f64::from(bitmap.height) / 2.0 - f64::from(image.hotspot.y)) / density,
    };
    let class = ClassRef::get(c"UIDragPreviewTarget")?;
    // SAFETY: actual delegate source view is the windowed container; center
    // is the same captured bitmap's position and hotspot in its point space.
    let target = unsafe {
        let raw: Id_ = send(class.as_object(), sel!(c"alloc"), ());
        let raw: Id_ = send(raw, sel!(c"initWithContainer:center:"), (this, center));
        Id::<Object>::from_owned(raw).ok_or(Error::Nil("UIDragPreviewTarget"))?
    };
    Ok((Some(view), Some(target)))
}
