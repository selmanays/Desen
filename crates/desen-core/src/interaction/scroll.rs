//! Scrolling: wheel routing, latching and zoom (schema/03 S6, S8), scroll
//! keys (S9) and scrollbars (S12). Revealing a focused thing (06 §7.8) is
//! computed by the layout that applies it (`layout::Layout::reveal`).
//!
//! Offsets are world px (content px before zoom, S2); wheel and key
//! amounts are viewport px and divide by the zoom. Like layout, the model
//! computes in f64 logical px and never rounds (schema/01 L14): only the
//! positions and deltas that arrive in messages are f32. Snapping (S11),
//! momentum and overscroll bounce are not modelled here.

use desen_frame::{GesturePhase, KeyInput, KeyPhase, WheelInput, WheelUnit};

use super::constants::{
    SCROLL_KEY_STEP_PX, SCROLL_PAGE_FRACTION, SCROLLBAR_FADE_MS, SCROLLBAR_HIT_EXTRA_PX, SCROLLBAR_INSET_PX,
    SCROLLBAR_MIN_THUMB_PX, SCROLLBAR_VISIBLE_MS, WHEEL_SEQUENCE_GAP_MS, WHEEL_ZOOM_DIVISOR,
    effective_wheel_line,
};
use crate::layout::{Point, Rect};

/// `scroll.axis`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScrollAxis {
    Horizontal,
    Vertical,
    Both,
}

impl ScrollAxis {
    pub fn horizontal(self) -> bool {
        matches!(self, ScrollAxis::Horizontal | ScrollAxis::Both)
    }

    pub fn vertical(self) -> bool {
        matches!(self, ScrollAxis::Vertical | ScrollAxis::Both)
    }
}

/// A scroller as the runtime holds it after layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scroller {
    pub axis: ScrollAxis,
    /// The scroller's box (the viewport, S2) in viewport space.
    pub viewport: Rect,
    /// The content size (S3) in world px.
    pub content: Point,
    pub offset: Point,
    pub zoom: f64,
    pub zoom_min: f64,
    pub zoom_max: f64,
    /// `scroll.zoom.origin: center` (else `pointer`).
    pub zoom_origin_center: bool,
    /// `scroll.pan.bounds: unbounded`.
    pub unbounded: bool,
    /// `scroll.overscroll.chain`.
    pub chain: bool,
    /// `scroll.offset` follows an expression that is not an lvalue (S4).
    pub offset_one_way: bool,
    /// `scroll.zoom.value` follows an expression that is not an lvalue.
    pub zoom_one_way: bool,
    /// The effective `layout.direction` is `rtl`.
    pub rtl: bool,
}

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() { value } else { fallback }
}

impl Scroller {
    /// The effective zoom range: a bound that is not positive counts as 1
    /// and a `max` below `min` as `min` (schema/03 rows).
    pub fn zoom_range(&self) -> (f64, f64) {
        let min = if self.zoom_min.is_finite() && self.zoom_min > 0.0 { self.zoom_min } else { 1.0 };
        let max = if self.zoom_max.is_finite() && self.zoom_max > 0.0 { self.zoom_max } else { 1.0 };
        (min, max.max(min))
    }

    /// The zoom in use, clamped to the range.
    pub fn effective_zoom(&self) -> f64 {
        let (min, max) = self.zoom_range();
        finite_or(self.zoom, 1.0).clamp(min, max)
    }

    /// Whether the user may zoom (C15): `max > min`.
    pub fn zoomable(&self) -> bool {
        let (min, max) = self.zoom_range();
        max > min
    }

    /// `scroll.extent` at `zoom` (S3).
    pub fn extent_at(&self, zoom: f64) -> Point {
        let axis_extent = |scrolls: bool, content: f64, viewport: f64| {
            if scrolls { (finite_or(content, 0.0) - finite_or(viewport, 0.0) / zoom).max(0.0) } else { 0.0 }
        };
        Point {
            x: axis_extent(self.axis.horizontal(), self.content.x, self.viewport.width),
            y: axis_extent(self.axis.vertical(), self.content.y, self.viewport.height),
        }
    }

    /// `scroll.extent`.
    pub fn extent(&self) -> Point {
        self.extent_at(self.effective_zoom())
    }

    /// Clamps an offset at `zoom` (S4): `0..extent` on scrolled axes unless
    /// unbounded, 0 on the others.
    pub fn clamp_offset_at(&self, offset: Point, zoom: f64) -> Point {
        let extent = self.extent_at(zoom);
        let axis = |scrolls: bool, value: f64, extent: f64| {
            let value = finite_or(value, 0.0);
            match (scrolls, self.unbounded) {
                (false, _) => 0.0,
                (true, true) => value,
                (true, false) => value.clamp(0.0, extent),
            }
        };
        Point {
            x: axis(self.axis.horizontal(), offset.x, extent.x),
            y: axis(self.axis.vertical(), offset.y, extent.y),
        }
    }

    pub fn clamp_offset(&self, offset: Point) -> Point {
        self.clamp_offset_at(offset, self.effective_zoom())
    }

    /// The offset after scrolling by `delta` viewport px.
    pub fn scrolled_by(&self, delta: Point) -> Point {
        let zoom = self.effective_zoom();
        let offset = Point { x: self.offset.x + delta.x / zoom, y: self.offset.y + delta.y / zoom };
        self.clamp_offset_at(offset, zoom)
    }

    /// Whether scrolling by `delta` would move the offset.
    pub fn can_move(&self, delta: Point) -> bool {
        !self.offset_one_way && self.scrolled_by(delta) != self.clamp_offset(self.offset)
    }

    /// Zooms to `zoom` keeping the world point under viewport point `p`
    /// (relative to the viewport's top-left) fixed (S6). Returns the
    /// clamped zoom and the offset.
    pub fn zoom_about(&self, zoom: f64, p: Point) -> (f64, Point) {
        let (min, max) = self.zoom_range();
        let old = self.effective_zoom();
        let new = finite_or(zoom, old).clamp(min, max);
        let world = Point { x: self.offset.x + p.x / old, y: self.offset.y + p.y / old };
        let offset = Point { x: world.x - p.x / new, y: world.y - p.y / new };
        (new, self.clamp_offset_at(offset, new))
    }

    fn primary_vertical(&self) -> bool {
        self.axis.vertical()
    }
}

/// 2^x with only basic arithmetic, so every platform gets the same bits.
fn exp2(x: f64) -> f64 {
    if x.is_nan() {
        return 1.0;
    }
    let x = x.clamp(-1000.0, 1000.0);
    let whole = x.floor();
    let y = (x - whole) * std::f64::consts::LN_2;
    let mut term = 1.0;
    let mut sum = 1.0;
    for k in 1..=24 {
        term = term * y / f64::from(k);
        sum += term;
    }
    let exponent = (whole as i64 + 1023).clamp(1, 2046) as u64;
    sum * f64::from_bits(exponent << 52)
}

/// What the runtime asks about the scrollers around a thing.
pub trait ScrollTree {
    type Id: Copy + PartialEq;
    fn parent(&self, id: Self::Id) -> Option<Self::Id>;
    /// The thing's scroller state when it is a scroller. A text input
    /// reports its own text scrolling (I9).
    fn scroller(&self, id: Self::Id) -> Option<Scroller>;
}

/// The wheel delta in px (09 §4.4 item 3): lines use the `scroll-line`
/// setting or WHEEL_LINE, pages the viewport length (WHEEL_PAGE).
pub fn wheel_delta_px(input: &WheelInput, scroll_line: Option<f64>, page: Point) -> Point {
    let (x, y) = (finite_or(f64::from(input.delta.x), 0.0), finite_or(f64::from(input.delta.y), 0.0));
    match input.unit {
        WheelUnit::Px => Point { x, y },
        WheelUnit::Line => {
            let line = effective_wheel_line(scroll_line);
            Point { x: x * line, y: y * line }
        }
        WheelUnit::Page => Point { x: x * page.x, y: y * page.y },
    }
}

/// The built-in effect of one wheel input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WheelOutcome<I> {
    /// Set the scroller's offset. The offset may be unchanged when the
    /// latched scroller cannot use the delta; the input is still consumed.
    Scroll { scroller: I, offset: Point },
    /// Set the scroller's zoom and offset.
    Zoom { scroller: I, zoom: f64, offset: Point },
    /// No built-in work: no scroller or zoom target, or the input was
    /// prevented.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Latch<I> {
    /// Not chosen yet: every input so far was prevented.
    Pending,
    Scroll(I),
    Zoom(I),
    /// The first input found no target; the sequence does nothing.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct WheelSequence<I> {
    last_t: f64,
    phased: bool,
    ended: bool,
    momentum: bool,
    latch: Latch<I>,
}

/// Wheel sequences, scroller selection and latching (schema/03 S8).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WheelRouter<I> {
    sequence: Option<WheelSequence<I>>,
}

impl<I: Copy + PartialEq> WheelRouter<I> {
    pub fn new() -> Self {
        WheelRouter { sequence: None }
    }

    /// Ends the running sequence: the window lost system focus.
    pub fn end(&mut self) {
        self.sequence = None;
    }

    /// The latched scroller of the running sequence.
    pub fn latched(&self) -> Option<I> {
        match self.sequence?.latch {
            Latch::Scroll(id) | Latch::Zoom(id) => Some(id),
            Latch::Pending | Latch::Nothing => None,
        }
    }

    /// The scroller in an ongoing wheel sequence. Phased gestures wait
    /// for their end; unphased and momentum packets use the same gap as
    /// wheel routing. Momentum can follow an already ended touch phase.
    pub fn active(&self, t: f64) -> Option<I> {
        let seq = self.sequence?;
        if seq.ended && !seq.momentum {
            return None;
        }
        let ongoing =
            if seq.momentum || !seq.phased { t < seq.last_t + WHEEL_SEQUENCE_GAP_MS } else { !seq.ended };
        ongoing.then(|| self.latched()).flatten()
    }

    /// The real native momentum packets of the still-running wheel sequence.
    pub fn momentum(&self, t: f64) -> Option<I> {
        self.sequence.filter(|sequence| sequence.momentum)?;
        self.active(t)
    }

    /// The existing wheel sequence's next activity boundary.
    pub fn activity_due(&self, t: f64) -> Option<f64> {
        let seq = self.sequence?;
        if self.active(t).is_some() && (seq.momentum || !seq.phased) {
            Some(seq.last_t + WHEEL_SEQUENCE_GAP_MS)
        } else {
            None
        }
    }

    fn starts_sequence(&self, input: &WheelInput, t: f64) -> bool {
        let Some(seq) = self.sequence else { return true };
        if input.momentum {
            return false;
        }
        match input.phase {
            Some(GesturePhase::Begin) => true,
            Some(_) => seq.ended || !seq.phased,
            None => seq.phased || t - seq.last_t > WHEEL_SEQUENCE_GAP_MS || t < seq.last_t,
        }
    }

    /// Routes one wheel input after its dispatch. `hit` is the thing the
    /// wheel event targeted; `prevented` whether a handler ran `prevent`.
    pub fn wheel<T: ScrollTree<Id = I>>(
        &mut self,
        input: &WheelInput,
        t: f64,
        hit: Option<I>,
        tree: &T,
        scroll_line: Option<f64>,
        prevented: bool,
    ) -> WheelOutcome<I> {
        if input.phase == Some(GesturePhase::Cancel) {
            self.sequence = None;
            return WheelOutcome::Nothing;
        }
        if self.starts_sequence(input, t) {
            self.sequence = Some(WheelSequence {
                last_t: t,
                phased: input.phase.is_some(),
                ended: false,
                momentum: input.momentum,
                latch: Latch::Pending,
            });
        }
        let Some(seq) = self.sequence.as_mut() else { return WheelOutcome::Nothing };
        seq.last_t = t;
        seq.momentum = input.momentum && input.phase != Some(GesturePhase::End);
        if input.phase == Some(GesturePhase::End) {
            seq.ended = true;
        }
        if prevented {
            return WheelOutcome::Nothing;
        }
        if seq.latch == Latch::Pending {
            // Only the direction matters for selection; a page counts as 1.
            let direction = wheel_delta_px(input, scroll_line, Point { x: 1.0, y: 1.0 });
            seq.latch = select(input, direction, hit, tree);
        }
        match seq.latch {
            Latch::Pending | Latch::Nothing => WheelOutcome::Nothing,
            Latch::Scroll(id) => {
                let Some(scroller) = tree.scroller(id) else { return WheelOutcome::Nothing };
                let page = Point { x: scroller.viewport.width, y: scroller.viewport.height };
                let delta = shifted(input, wheel_delta_px(input, scroll_line, page));
                let offset =
                    if scroller.offset_one_way { scroller.offset } else { scroller.scrolled_by(delta) };
                WheelOutcome::Scroll { scroller: id, offset }
            }
            Latch::Zoom(id) => {
                let Some(scroller) = tree.scroller(id) else { return WheelOutcome::Nothing };
                let page = Point { x: scroller.viewport.width, y: scroller.viewport.height };
                let delta = wheel_delta_px(input, scroll_line, page);
                let factor = exp2(-delta.y / WHEEL_ZOOM_DIVISOR);
                let p = zoom_origin(&scroller, input.position);
                let (zoom, offset) = scroller.zoom_about(scroller.effective_zoom() * factor, p);
                WheelOutcome::Zoom { scroller: id, zoom, offset }
            }
        }
    }
}

/// Shift turns a purely vertical wheel horizontal (S8 item 3).
fn shifted(input: &WheelInput, delta: Point) -> Point {
    if input.modifiers.shift && delta.x == 0.0 { Point { x: delta.y, y: 0.0 } } else { delta }
}

fn select<T: ScrollTree>(input: &WheelInput, raw: Point, hit: Option<T::Id>, tree: &T) -> Latch<T::Id> {
    if input.modifiers.ctrl || input.modifiers.cmd {
        return zoom_target(hit, tree).map_or(Latch::Nothing, Latch::Zoom);
    }
    pan_target(shifted(input, raw), hit, tree).map_or(Latch::Nothing, Latch::Scroll)
}

/// The scroller that takes a scroll in `direction` from `hit`: the
/// innermost one that can move that way or does not chain (S8). A touch
/// scroll pan takes the scroller the wheel would (06 §5.6 item 2).
pub fn pan_target<T: ScrollTree>(direction: Point, hit: Option<T::Id>, tree: &T) -> Option<T::Id> {
    let mut at = hit;
    while let Some(id) = at {
        if let Some(scroller) = tree.scroller(id)
            && (scroller.can_move(direction) || !scroller.chain)
        {
            return Some(id);
        }
        at = tree.parent(id);
    }
    None
}

/// The innermost ancestor-or-self of `hit` whose zoom the user may change
/// (C15): pinch and ctrl or cmd with the wheel zoom it.
fn zoom_target<T: ScrollTree>(hit: Option<T::Id>, tree: &T) -> Option<T::Id> {
    let mut at = hit;
    while let Some(id) = at {
        if tree.scroller(id).is_some_and(|s| s.zoomable() && !s.zoom_one_way) {
            return Some(id);
        }
        at = tree.parent(id);
    }
    None
}

/// The viewport point a gesture zoom keeps fixed (S6): the pointer or pinch
/// centre, or the viewport's centre with `scroll.zoom.origin: center`.
fn zoom_origin(scroller: &Scroller, position: desen_frame::Point) -> Point {
    if scroller.zoom_origin_center {
        Point { x: scroller.viewport.width / 2.0, y: scroller.viewport.height / 2.0 }
    } else {
        Point {
            x: f64::from(position.x) - scroller.viewport.x,
            y: f64::from(position.y) - scroller.viewport.y,
        }
    }
}

/// The built-in effect of one pinch input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinchOutcome<I> {
    /// Set the scroller's zoom and offset.
    Zoom { scroller: I, zoom: f64, offset: Point },
    /// No built-in work: no pinch began, nothing under it zooms, or the
    /// input was prevented.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PinchLatch<I> {
    /// The thing the pinch's events go to (06 §5.10 item 2).
    target: Option<I>,
    /// The scroller it zooms and that scroller's zoom at the begin.
    scroller: Option<(I, f64)>,
}

/// A trackpad pinch (06 §5.10 item 2, C15, S6). Its begin latches the
/// thing under its centre as the events' target and that thing's innermost
/// zoomable ancestor-or-self; `scale` accumulates since the begin, where it
/// is 1, so every input zooms to the begin's zoom times `scale`. The end
/// releases the latch.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PinchRouter<I> {
    latch: Option<PinchLatch<I>>,
}

impl<I: Copy + PartialEq> PinchRouter<I> {
    pub fn new() -> Self {
        PinchRouter { latch: None }
    }

    /// A pinch begins at `target`, the thing under its centre.
    pub fn begin<T: ScrollTree<Id = I>>(&mut self, target: Option<I>, tree: &T) {
        let scroller =
            zoom_target(target, tree).and_then(|id| tree.scroller(id).map(|s| (id, s.effective_zoom())));
        self.latch = Some(PinchLatch { target, scroller });
    }

    /// The running pinch's target.
    pub fn target(&self) -> Option<I> {
        self.latch.and_then(|latch| latch.target)
    }

    /// The scroller owned by the ongoing pinch.
    pub fn scroller(&self) -> Option<I> {
        self.latch.and_then(|latch| latch.scroller.map(|(id, _)| id))
    }

    /// Ends the running pinch: the window lost system focus.
    pub fn end(&mut self) {
        self.latch = None;
    }

    /// Runs the zoom built-in for one input of the running pinch after its
    /// dispatch; `prevented` whether a handler ran `prevent`. An `end`
    /// input releases the latch.
    pub fn pinch<T: ScrollTree<Id = I>>(
        &mut self,
        phase: GesturePhase,
        scale: f64,
        position: desen_frame::Point,
        tree: &T,
        prevented: bool,
    ) -> PinchOutcome<I> {
        if phase == GesturePhase::Cancel {
            self.latch = None;
            return PinchOutcome::Nothing;
        }
        let Some(latch) = self.latch else { return PinchOutcome::Nothing };
        if phase == GesturePhase::End {
            self.latch = None;
        }
        if prevented || !(scale.is_finite() && scale > 0.0) {
            return PinchOutcome::Nothing;
        }
        let Some((id, start)) = latch.scroller else { return PinchOutcome::Nothing };
        let Some(scroller) = tree.scroller(id) else { return PinchOutcome::Nothing };
        let (zoom, offset) = scroller.zoom_about(start * scale, zoom_origin(&scroller, position));
        PinchOutcome::Zoom { scroller: id, zoom, offset }
    }
}

/// A scroll key of S9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScrollKey {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
}

/// The scroll key a press is: arrows, PageUp, PageDown, Home and End
/// without modifiers; Space as PageDown and shift+Space as PageUp.
pub fn scroll_key(input: &KeyInput) -> Option<ScrollKey> {
    let m = input.modifiers;
    if input.kind != KeyPhase::Down || m.ctrl || m.cmd || m.alt {
        return None;
    }
    let key = match (input.key.as_str(), m.shift) {
        ("Space", true) => ScrollKey::PageUp,
        ("Space", false) => ScrollKey::PageDown,
        (_, true) => return None,
        ("ArrowUp", _) => ScrollKey::Up,
        ("ArrowDown", _) => ScrollKey::Down,
        ("ArrowLeft", _) => ScrollKey::Left,
        ("ArrowRight", _) => ScrollKey::Right,
        ("PageUp", _) => ScrollKey::PageUp,
        ("PageDown", _) => ScrollKey::PageDown,
        ("Home", _) => ScrollKey::Home,
        ("End", _) => ScrollKey::End,
        _ => return None,
    };
    Some(key)
}

/// The offset a scroll key gives one scroller (S9 amounts).
pub fn scroll_key_offset(scroller: &Scroller, key: ScrollKey) -> Point {
    let zoom = scroller.effective_zoom();
    let vertical = scroller.primary_vertical();
    let page =
        SCROLL_PAGE_FRACTION * if vertical { scroller.viewport.height } else { scroller.viewport.width };
    // Toward the end of the primary axis; horizontal end is logical.
    let forward = |amount: f64| {
        if vertical {
            Point { x: 0.0, y: amount }
        } else if scroller.rtl {
            Point { x: -amount, y: 0.0 }
        } else {
            Point { x: amount, y: 0.0 }
        }
    };
    let delta = match key {
        ScrollKey::Up => Point { x: 0.0, y: -SCROLL_KEY_STEP_PX },
        ScrollKey::Down => Point { x: 0.0, y: SCROLL_KEY_STEP_PX },
        ScrollKey::Left => Point { x: -SCROLL_KEY_STEP_PX, y: 0.0 },
        ScrollKey::Right => Point { x: SCROLL_KEY_STEP_PX, y: 0.0 },
        ScrollKey::PageUp => forward(-page),
        ScrollKey::PageDown => forward(page),
        ScrollKey::Home | ScrollKey::End => {
            let extent = scroller.extent_at(zoom);
            let to_end = key == ScrollKey::End;
            let mut offset = scroller.offset;
            if vertical {
                offset.y = if to_end { extent.y } else { 0.0 };
            } else {
                offset.x = if to_end != scroller.rtl { extent.x } else { 0.0 };
            }
            return scroller.clamp_offset_at(offset, zoom);
        }
    };
    scroller.scrolled_by(delta)
}

/// The scroller a scroll key moves and its new offset (S9): the innermost
/// scroller from `start` (the focused thing, or the thing under the
/// pointer's last position) that moves; a scroller that cannot move ends
/// the search when its `chain` is false. `None`: the key is not consumed.
pub fn scroll_key_target<T: ScrollTree>(tree: &T, start: T::Id, key: ScrollKey) -> Option<(T::Id, Point)> {
    let mut at = Some(start);
    while let Some(id) = at {
        if let Some(scroller) = tree.scroller(id) {
            if !scroller.offset_one_way {
                let offset = scroll_key_offset(&scroller, key);
                if offset != scroller.clamp_offset(scroller.offset) {
                    return Some((id, offset));
                }
            }
            if !scroller.chain {
                return None;
            }
        }
        at = tree.parent(id);
    }
    None
}

/// One scrollbar's geometry in the scroller's local px (S12).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarGeometry {
    pub track: Rect,
    pub thumb: Rect,
    /// The hit strip: the bar widened by SCROLLBAR's extra, centered.
    pub hit: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Scrollbars {
    pub vertical: Option<ScrollbarGeometry>,
    pub horizontal: Option<ScrollbarGeometry>,
}

/// The scrollbars a scroller has (S12 presence and geometry). The vertical
/// bar is on the end side (left in `rtl`), the horizontal at the bottom;
/// when both exist each track stops short of the other bar.
pub fn scrollbars(scroller: &Scroller, thickness: f64) -> Scrollbars {
    let thickness = finite_or(thickness, 0.0).max(0.0);
    let zoom = scroller.effective_zoom();
    let extent = scroller.extent_at(zoom);
    let has_v = scroller.axis.vertical() && extent.y > 0.0 && !scroller.unbounded;
    let has_h = scroller.axis.horizontal() && extent.x > 0.0 && !scroller.unbounded;
    let (w, h) = (scroller.viewport.width, scroller.viewport.height);
    let inset = SCROLLBAR_INSET_PX;
    let half = SCROLLBAR_HIT_EXTRA_PX / 2.0;
    let mut bars = Scrollbars::default();
    if has_v {
        let x = if scroller.rtl { inset } else { w - inset - thickness };
        let reserve = if has_h { thickness + inset } else { 0.0 };
        let track = Rect::new(x, inset, thickness, (h - 2.0 * inset - reserve).max(0.0));
        let (pos, len) = thumb_span(track.height, h / zoom, scroller.content.y, scroller.offset.y, extent.y);
        bars.vertical = Some(ScrollbarGeometry {
            track,
            thumb: Rect::new(x, track.y + pos, thickness, len),
            hit: Rect::new(x - half, track.y, thickness + 2.0 * half, track.height),
        });
    }
    if has_h {
        let reserve = if has_v { thickness + inset } else { 0.0 };
        let start = if scroller.rtl { inset + reserve } else { inset };
        let y = h - inset - thickness;
        let track = Rect::new(start, y, (w - 2.0 * inset - reserve).max(0.0), thickness);
        let (pos, len) = thumb_span(track.width, w / zoom, scroller.content.x, scroller.offset.x, extent.x);
        bars.horizontal = Some(ScrollbarGeometry {
            track,
            thumb: Rect::new(track.x + pos, y, len, thickness),
            hit: Rect::new(track.x, y - half, track.width, thickness + 2.0 * half),
        });
    }
    bars
}

/// The thumb's start within the track and its length.
fn thumb_span(track: f64, visible: f64, content: f64, offset: f64, extent: f64) -> (f64, f64) {
    let fraction = if content > 0.0 { (visible / content).clamp(0.0, 1.0) } else { 1.0 };
    let len = (track * fraction).max(SCROLLBAR_MIN_THUMB_PX).min(track);
    let travel = track - len;
    let pos = if extent > 0.0 { travel * (offset / extent).clamp(0.0, 1.0) } else { 0.0 };
    (pos, len)
}

/// The offset for a thumb dragged by `drag` px along its axis from where
/// it was at `start_offset` (S12: proportional).
pub fn thumb_drag_offset(
    scroller: &Scroller,
    vertical: bool,
    start_offset: Point,
    drag: f64,
    thickness: f64,
) -> Point {
    let bars = scrollbars(scroller, thickness);
    let bar = if vertical { bars.vertical } else { bars.horizontal };
    let Some(bar) = bar else { return scroller.offset };
    let extent = scroller.extent();
    let (track, thumb) =
        if vertical { (bar.track.height, bar.thumb.height) } else { (bar.track.width, bar.thumb.width) };
    let travel = track - thumb;
    if travel <= 0.0 {
        return scroller.offset;
    }
    let mut offset = start_offset;
    if vertical {
        offset.y += drag * extent.y / travel;
    } else {
        offset.x += drag * extent.x / travel;
    }
    scroller.clamp_offset(offset)
}

/// A track press pages once toward the pointer (S12). `at` is the press
/// position along the bar's axis in the scroller's local px.
pub fn track_press_offset(scroller: &Scroller, vertical: bool, at: f64, thickness: f64) -> Point {
    let bars = scrollbars(scroller, thickness);
    let bar = if vertical { bars.vertical } else { bars.horizontal };
    let Some(bar) = bar else { return scroller.offset };
    let (thumb_start, thumb_len) =
        if vertical { (bar.thumb.y, bar.thumb.height) } else { (bar.thumb.x, bar.thumb.width) };
    let page =
        SCROLL_PAGE_FRACTION * if vertical { scroller.viewport.height } else { scroller.viewport.width };
    let sign = if at < thumb_start {
        -1.0
    } else if at > thumb_start + thumb_len {
        1.0
    } else {
        return scroller.offset;
    };
    let delta = if vertical { Point { x: 0.0, y: sign * page } } else { Point { x: sign * page, y: 0.0 } };
    scroller.scrolled_by(delta)
}

/// The fade of an `auto` scrollbar (S12, SCROLLBAR): shown during scroll
/// and while the pointer is over its hit strip, then visible for
/// SCROLLBAR's time and faded out linearly.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollbarFade {
    last_activity: Option<f64>,
    hovered: bool,
}

impl ScrollbarFade {
    pub fn new() -> Self {
        ScrollbarFade::default()
    }

    /// The scroller scrolled at `t`.
    pub fn activity(&mut self, t: f64) {
        self.last_activity = Some(t);
    }

    /// The pointer entered or left the hit strip at `t`.
    pub fn set_hovered(&mut self, hovered: bool, t: f64) {
        if self.hovered && !hovered {
            self.last_activity = Some(t);
        }
        self.hovered = hovered;
    }

    /// The opacity at `t`, 0..1.
    pub fn opacity(&self, t: f64) -> f64 {
        if self.hovered {
            return 1.0;
        }
        let Some(last) = self.last_activity else { return 0.0 };
        let since = t - last;
        if since <= SCROLLBAR_VISIBLE_MS {
            1.0
        } else if since < SCROLLBAR_VISIBLE_MS + SCROLLBAR_FADE_MS {
            1.0 - (since - SCROLLBAR_VISIBLE_MS) / SCROLLBAR_FADE_MS
        } else {
            0.0
        }
    }

    /// When the fade next needs the runtime: the fade's start while fully
    /// shown, `t` itself while fading (ask for vsync), `None` otherwise.
    pub fn next_due(&self, t: f64) -> Option<f64> {
        if self.hovered {
            return None;
        }
        let last = self.last_activity?;
        let fade_start = last + SCROLLBAR_VISIBLE_MS;
        if t < fade_start {
            Some(fade_start)
        } else if t < fade_start + SCROLLBAR_FADE_MS {
            Some(t)
        } else {
            None
        }
    }
}

#[cfg(test)]
impl<I: Copy + PartialEq> WheelRouter<I> {
    pub(crate) fn oracle_snapshot(
        &self,
        thing: &mut impl FnMut(I) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::{boolean, optional, real, record, text};
        optional(self.sequence.as_ref(), |s| {
            record([
                ("last-time", real(s.last_t)),
                ("phased", boolean(s.phased)),
                ("ended", boolean(s.ended)),
                ("momentum", boolean(s.momentum)),
                (
                    "latch",
                    match s.latch {
                        Latch::Pending => text("pending"),
                        Latch::Nothing => text("nothing"),
                        Latch::Scroll(t) => record([("scroll", thing(t))]),
                        Latch::Zoom(t) => record([("zoom", thing(t))]),
                    },
                ),
            ])
        })
    }
}
#[cfg(test)]
impl<I: Copy + PartialEq> PinchRouter<I> {
    pub(crate) fn oracle_snapshot(
        &self,
        thing: &mut impl FnMut(I) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::{optional, real, record};
        optional(self.latch.as_ref(), |s| {
            record([
                ("target", optional(s.target, &mut *thing)),
                ("scroller", optional(s.scroller, |(t, z)| record([("thing", thing(t)), ("zoom", real(z))]))),
            ])
        })
    }
}

#[cfg(test)]
mod tests {
    use desen_frame::{Modifiers, WheelSource};

    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn vertical(content: f64, viewport: f64) -> Scroller {
        Scroller {
            axis: ScrollAxis::Vertical,
            viewport: Rect::new(0.0, 0.0, 100.0, viewport),
            content: p(100.0, content),
            offset: p(0.0, 0.0),
            zoom: 1.0,
            zoom_min: 1.0,
            zoom_max: 1.0,
            zoom_origin_center: false,
            unbounded: false,
            chain: true,
            offset_one_way: false,
            zoom_one_way: false,
            rtl: false,
        }
    }

    fn wheel(y: f32) -> WheelInput {
        WheelInput {
            position: desen_frame::Point { x: 10.0, y: 10.0 },
            delta: desen_frame::Point { x: 0.0, y },
            unit: WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: WheelSource::Mouse,
            phase: None,
            momentum: false,
        }
    }

    /// 0 outer scroller; 1 inner scroller (in 0); 2 row (in 1).
    struct Tree {
        scrollers: Vec<Option<Scroller>>,
    }

    impl ScrollTree for Tree {
        type Id = u32;
        fn parent(&self, id: u32) -> Option<u32> {
            id.checked_sub(1)
        }
        fn scroller(&self, id: u32) -> Option<Scroller> {
            self.scrollers.get(id as usize).copied().flatten()
        }
    }

    fn nested() -> Tree {
        Tree { scrollers: vec![Some(vertical(1000.0, 200.0)), Some(vertical(400.0, 100.0)), None] }
    }

    #[test]
    fn deterministic_exp2() {
        assert_eq!(exp2(0.0), 1.0);
        assert_eq!(exp2(1.0), 2.0);
        assert_eq!(exp2(-1.0), 0.5);
        assert_eq!(exp2(10.0), 1024.0);
        assert!((exp2(0.5) - std::f64::consts::SQRT_2).abs() < 1e-15);
        assert!((exp2(-0.4) - 0.757_858_283_255_198_9).abs() < 1e-15);
        assert_eq!(exp2(f64::NAN), 1.0);
        assert!(exp2(1e9).is_finite() && exp2(-1e9) >= 0.0);
    }

    #[test]
    fn wheel_units_convert_to_px() {
        let mut input = wheel(3.0);
        input.unit = WheelUnit::Line;
        assert_eq!(wheel_delta_px(&input, None, p(0.0, 0.0)), p(0.0, 120.0));
        assert_eq!(wheel_delta_px(&input, Some(16.0), p(0.0, 0.0)), p(0.0, 48.0));
        input.unit = WheelUnit::Page;
        assert_eq!(wheel_delta_px(&input, None, p(50.0, 200.0)), p(0.0, 600.0));
        input.delta.y = f32::NAN;
        assert_eq!(wheel_delta_px(&input, None, p(50.0, 200.0)), p(0.0, 0.0));
    }

    #[test]
    fn extent_and_clamping() {
        let mut s = vertical(1000.0, 200.0);
        assert_eq!(s.extent(), p(0.0, 800.0));
        assert_eq!(s.clamp_offset(p(30.0, -5.0)), p(0.0, 0.0));
        assert_eq!(s.clamp_offset(p(0.0, 900.0)), p(0.0, 800.0));
        s.zoom = 2.0;
        s.zoom_max = 4.0;
        assert_eq!(s.extent(), p(0.0, 900.0));
        s.unbounded = true;
        assert_eq!(s.clamp_offset(p(7.0, -50.0)), p(0.0, -50.0));
        s.zoom_min = -1.0;
        s.zoom_max = 0.5;
        assert_eq!(s.zoom_range(), (1.0, 1.0));
        assert!(!s.zoomable());
    }

    #[test]
    fn far_offsets_and_zoom_steps_are_not_rounded() {
        // An unbounded canvas 2e7 px from its origin, where f32 steps by 2.
        let mut canvas = vertical(1000.0, 200.0);
        canvas.axis = ScrollAxis::Both;
        canvas.unbounded = true;
        canvas.zoom_min = 0.1;
        canvas.zoom_max = 8.0;
        canvas.offset = p(20_000_000.0, 0.0);
        assert!(canvas.can_move(p(1.0, 0.0)));
        assert_eq!(canvas.scrolled_by(p(1.0, 0.0)), p(20_000_001.0, 0.0));
        let tree = Tree { scrollers: vec![Some(canvas)] };
        let mut input = wheel(0.0);
        input.delta.x = 1.0;
        let mut router = WheelRouter::new();
        assert_eq!(
            router.wheel(&input, 0.0, Some(0), &tree, None, false),
            WheelOutcome::Scroll { scroller: 0, offset: p(20_000_001.0, 0.0) }
        );
        // A zoom step reads back as the number it is.
        let (zoom, offset) = canvas.zoom_about(1.1, p(100.0, 0.0));
        assert_eq!(zoom, 1.1);
        assert_eq!(offset, p(20_000_100.0 - 100.0 / 1.1, 0.0));
    }

    #[test]
    fn wheel_selects_the_first_scroller_that_moves() {
        let tree = nested();
        let mut router = WheelRouter::new();
        let out = router.wheel(&wheel(30.0), 0.0, Some(2), &tree, None, false);
        assert_eq!(out, WheelOutcome::Scroll { scroller: 1, offset: p(0.0, 30.0) });
        let mut tree = nested();
        if let Some(inner) = tree.scrollers[1].as_mut() {
            inner.offset.y = 300.0;
        }
        let mut router = WheelRouter::new();
        let out = router.wheel(&wheel(30.0), 0.0, Some(2), &tree, None, false);
        assert_eq!(out, WheelOutcome::Scroll { scroller: 0, offset: p(0.0, 30.0) });
        // Latched: the sequence stays on the outer scroller.
        if let Some(inner) = tree.scrollers[1].as_mut() {
            inner.offset.y = 0.0;
        }
        let out = router.wheel(&wheel(30.0), 100.0, Some(2), &tree, None, false);
        assert_eq!(out, WheelOutcome::Scroll { scroller: 0, offset: p(0.0, 30.0) });
        assert_eq!(router.latched(), Some(0));
        // A gap past WHEEL_SEQUENCE_GAP starts a new sequence.
        let out = router.wheel(&wheel(30.0), 251.0, Some(2), &tree, None, false);
        assert_eq!(out, WheelOutcome::Scroll { scroller: 1, offset: p(0.0, 30.0) });
    }

    #[test]
    fn chain_false_swallows_and_no_scroller_is_nothing() {
        let mut tree = nested();
        if let Some(inner) = tree.scrollers[1].as_mut() {
            inner.chain = false;
        }
        let mut router = WheelRouter::new();
        let out = router.wheel(&wheel(-30.0), 0.0, Some(2), &tree, None, false);
        assert_eq!(out, WheelOutcome::Scroll { scroller: 1, offset: p(0.0, 0.0) });
        let tree = Tree { scrollers: vec![None, None, None] };
        let mut router = WheelRouter::new();
        assert_eq!(router.wheel(&wheel(30.0), 0.0, Some(2), &tree, None, false), WheelOutcome::Nothing);
        assert_eq!(router.wheel(&wheel(30.0), 0.0, None, &tree, None, false), WheelOutcome::Nothing);
    }

    #[test]
    fn one_way_offsets_cannot_move() {
        let mut tree = nested();
        if let Some(inner) = tree.scrollers[1].as_mut() {
            inner.offset_one_way = true;
        }
        let mut router = WheelRouter::new();
        let out = router.wheel(&wheel(30.0), 0.0, Some(2), &tree, None, false);
        assert_eq!(out, WheelOutcome::Scroll { scroller: 0, offset: p(0.0, 30.0) });
    }

    #[test]
    fn shift_turns_vertical_wheels_horizontal() {
        let mut s = vertical(100.0, 100.0);
        s.axis = ScrollAxis::Horizontal;
        s.content = p(500.0, 100.0);
        let tree = Tree { scrollers: vec![Some(s)] };
        let mut input = wheel(25.0);
        input.modifiers.shift = true;
        let mut router = WheelRouter::new();
        assert_eq!(
            router.wheel(&input, 0.0, Some(0), &tree, None, false),
            WheelOutcome::Scroll { scroller: 0, offset: p(25.0, 0.0) }
        );
    }

    #[test]
    fn prevented_inputs_defer_the_selection() {
        let tree = nested();
        let mut router = WheelRouter::new();
        assert_eq!(router.wheel(&wheel(30.0), 0.0, Some(2), &tree, None, true), WheelOutcome::Nothing);
        assert_eq!(router.latched(), None);
        let out = router.wheel(&wheel(30.0), 50.0, Some(2), &tree, None, false);
        assert_eq!(out, WheelOutcome::Scroll { scroller: 1, offset: p(0.0, 30.0) });
    }

    #[test]
    fn trackpad_phases_and_momentum_keep_the_sequence() {
        let mut tree = nested();
        let mut router = WheelRouter::new();
        let mut input = wheel(30.0);
        input.source = WheelSource::Trackpad;
        input.phase = Some(GesturePhase::Begin);
        assert!(matches!(
            router.wheel(&input, 0.0, Some(2), &tree, None, false),
            WheelOutcome::Scroll { scroller: 1, .. }
        ));
        if let Some(inner) = tree.scrollers[1].as_mut() {
            inner.offset.y = 300.0;
        }
        input.phase = Some(GesturePhase::Change);
        let out = router.wheel(&input, 500.0, Some(2), &tree, None, false);
        assert_eq!(out, WheelOutcome::Scroll { scroller: 1, offset: p(0.0, 300.0) });
        input.phase = Some(GesturePhase::End);
        router.wheel(&input, 510.0, Some(2), &tree, None, false);
        input.phase = None;
        input.momentum = true;
        let out = router.wheel(&input, 900.0, Some(2), &tree, None, false);
        assert_eq!(out, WheelOutcome::Scroll { scroller: 1, offset: p(0.0, 300.0) });
        input.phase = Some(GesturePhase::Begin);
        input.momentum = false;
        let out = router.wheel(&input, 910.0, Some(2), &tree, None, false);
        assert_eq!(out, WheelOutcome::Scroll { scroller: 0, offset: p(0.0, 30.0) });
        router.end();
        assert_eq!(router.latched(), None);
    }

    #[test]
    fn ctrl_wheel_zooms_about_the_pointer() {
        let mut canvas = vertical(1000.0, 200.0);
        canvas.axis = ScrollAxis::Both;
        canvas.content = p(1000.0, 1000.0);
        canvas.viewport = Rect::new(100.0, 50.0, 200.0, 200.0);
        canvas.zoom_min = 0.25;
        canvas.zoom_max = 8.0;
        canvas.offset = p(100.0, 100.0);
        let tree = Tree { scrollers: vec![Some(canvas), None, None] };
        let mut input = wheel(-100.0);
        input.modifiers.ctrl = true;
        input.position = desen_frame::Point { x: 150.0, y: 100.0 };
        let mut router = WheelRouter::new();
        let out = router.wheel(&input, 0.0, Some(2), &tree, None, false);
        // The world point under the pointer (150, 150) stays put at zoom 2.
        assert_eq!(out, WheelOutcome::Zoom { scroller: 0, zoom: 2.0, offset: p(125.0, 125.0) });
        input.delta.y = 1e6;
        let WheelOutcome::Zoom { zoom, .. } = router.wheel(&input, 10.0, Some(2), &tree, None, false) else {
            panic!("expected a zoom");
        };
        assert_eq!(zoom, 0.25);
        let plain = Tree { scrollers: vec![Some(vertical(1000.0, 200.0))] };
        let mut router = WheelRouter::new();
        assert_eq!(router.wheel(&input, 0.0, Some(0), &plain, None, false), WheelOutcome::Nothing);
    }

    /// A 200 × 200 canvas at (100, 50) zoomable 0.25..8, scrolled to
    /// (100, 100), as scroller 0 of a tree whose thing 2 is inside it.
    fn canvas_tree() -> Tree {
        let mut canvas = vertical(1000.0, 200.0);
        canvas.axis = ScrollAxis::Both;
        canvas.content = p(1000.0, 1000.0);
        canvas.viewport = Rect::new(100.0, 50.0, 200.0, 200.0);
        canvas.zoom_min = 0.25;
        canvas.zoom_max = 8.0;
        canvas.offset = p(100.0, 100.0);
        Tree { scrollers: vec![Some(canvas), None, None] }
    }

    fn at(x: f32, y: f32) -> desen_frame::Point {
        desen_frame::Point { x, y }
    }

    #[test]
    fn a_pinch_zooms_from_its_start_about_its_centre() {
        let tree = canvas_tree();
        let mut router = PinchRouter::new();
        router.begin(Some(2), &tree);
        assert_eq!(router.target(), Some(2));
        let centre = at(150.0, 100.0);
        // The begin (scale 1) keeps the zoom; the world point under the
        // centre (150, 150) stays put at every scale.
        let out = router.pinch(GesturePhase::Begin, 1.0, centre, &tree, false);
        assert_eq!(out, PinchOutcome::Zoom { scroller: 0, zoom: 1.0, offset: p(100.0, 100.0) });
        let out = router.pinch(GesturePhase::Change, 2.0, centre, &tree, false);
        assert_eq!(out, PinchOutcome::Zoom { scroller: 0, zoom: 2.0, offset: p(125.0, 125.0) });
        // `scale` is since the begin, not since the last input: the tree
        // still reports zoom 1, and 4 is 4 × the start.
        let out = router.pinch(GesturePhase::Change, 4.0, centre, &tree, false);
        assert_eq!(out, PinchOutcome::Zoom { scroller: 0, zoom: 4.0, offset: p(137.5, 137.5) });
        let out = router.pinch(GesturePhase::Change, 100.0, centre, &tree, false);
        assert!(matches!(out, PinchOutcome::Zoom { zoom: 8.0, .. }), "clamped to max: {out:?}");
        let out = router.pinch(GesturePhase::End, 0.5, centre, &tree, false);
        assert!(matches!(out, PinchOutcome::Zoom { zoom: 0.5, .. }), "the end applies its scale: {out:?}");
        assert_eq!(router.target(), None, "and releases the latch");
        assert_eq!(router.pinch(GesturePhase::Change, 2.0, centre, &tree, false), PinchOutcome::Nothing);
    }

    #[test]
    fn a_pinch_needs_a_begin_a_zoomable_scroller_and_no_prevent() {
        let tree = canvas_tree();
        let mut router = PinchRouter::new();
        let centre = at(150.0, 100.0);
        assert_eq!(router.pinch(GesturePhase::Change, 2.0, centre, &tree, false), PinchOutcome::Nothing);
        router.begin(Some(2), &tree);
        assert_eq!(router.pinch(GesturePhase::Change, 2.0, centre, &tree, true), PinchOutcome::Nothing);
        assert_eq!(router.pinch(GesturePhase::Change, 0.0, centre, &tree, false), PinchOutcome::Nothing);
        assert_eq!(router.pinch(GesturePhase::Change, f64::NAN, centre, &tree, false), PinchOutcome::Nothing);
        // A prevented input leaves the latch: the next one zooms.
        assert!(matches!(
            router.pinch(GesturePhase::Change, 2.0, centre, &tree, false),
            PinchOutcome::Zoom { scroller: 0, .. }
        ));
        router.end();
        assert_eq!(router.target(), None);
        // A scroller whose zoom range is empty, or whose zoom follows a
        // one-way expression, is not a pinch target; the target stays.
        let mut plain = canvas_tree();
        plain.scrollers[0] = Some(vertical(1000.0, 200.0));
        router.begin(Some(2), &plain);
        assert_eq!(router.target(), Some(2));
        assert_eq!(router.pinch(GesturePhase::Change, 2.0, centre, &plain, false), PinchOutcome::Nothing);
        let mut one_way = canvas_tree();
        if let Some(s) = one_way.scrollers[0].as_mut() {
            s.zoom_one_way = true;
        }
        router.begin(Some(2), &one_way);
        assert_eq!(router.pinch(GesturePhase::Change, 2.0, centre, &one_way, false), PinchOutcome::Nothing);
    }

    #[test]
    fn a_pinch_with_a_centre_origin_zooms_about_the_viewport_centre() {
        let mut tree = canvas_tree();
        if let Some(s) = tree.scrollers[0].as_mut() {
            s.zoom_origin_center = true;
        }
        let mut router = PinchRouter::new();
        router.begin(Some(2), &tree);
        let out = router.pinch(GesturePhase::Change, 2.0, at(110.0, 60.0), &tree, false);
        // The viewport centre (100, 100) shows world (200, 200) before and after.
        assert_eq!(out, PinchOutcome::Zoom { scroller: 0, zoom: 2.0, offset: p(150.0, 150.0) });
    }

    #[test]
    fn zoom_about_the_center() {
        let mut s = vertical(1000.0, 200.0);
        s.axis = ScrollAxis::Both;
        s.content = p(1000.0, 1000.0);
        s.viewport = Rect::new(0.0, 0.0, 200.0, 200.0);
        s.zoom_max = 4.0;
        s.zoom_origin_center = true;
        let tree = Tree { scrollers: vec![Some(s)] };
        let mut input = wheel(-100.0);
        input.modifiers.cmd = true;
        let mut router = WheelRouter::new();
        let out = router.wheel(&input, 0.0, Some(0), &tree, None, false);
        assert_eq!(out, WheelOutcome::Zoom { scroller: 0, zoom: 2.0, offset: p(50.0, 50.0) });
    }

    fn key(name: &str, shift: bool) -> KeyInput {
        KeyInput {
            kind: KeyPhase::Down,
            key: name.to_string(),
            physical: name.to_string(),
            text: None,
            repeat: false,
            modifiers: Modifiers { shift, ..Modifiers::default() },
            clipboard: None,
        }
    }

    #[test]
    fn scroll_keys_and_amounts() {
        assert_eq!(scroll_key(&key("Space", false)), Some(ScrollKey::PageDown));
        assert_eq!(scroll_key(&key("Space", true)), Some(ScrollKey::PageUp));
        assert_eq!(scroll_key(&key("ArrowUp", true)), None);
        assert_eq!(scroll_key(&key("Home", false)), Some(ScrollKey::Home));
        assert_eq!(scroll_key(&key("a", false)), None);
        let mut ctrl_end = key("End", false);
        ctrl_end.modifiers.ctrl = true;
        assert_eq!(scroll_key(&ctrl_end), None);

        let s = vertical(1000.0, 200.0);
        assert_eq!(scroll_key_offset(&s, ScrollKey::Down), p(0.0, 40.0));
        assert_eq!(scroll_key_offset(&s, ScrollKey::PageDown), p(0.0, 180.0));
        assert_eq!(scroll_key_offset(&s, ScrollKey::End), p(0.0, 800.0));
        assert_eq!(scroll_key_offset(&s, ScrollKey::Right), p(0.0, 0.0));
        let mut h = s;
        h.axis = ScrollAxis::Horizontal;
        h.content = p(1000.0, 200.0);
        h.viewport = Rect::new(0.0, 0.0, 200.0, 200.0);
        h.rtl = true;
        h.offset = p(800.0, 0.0);
        assert_eq!(scroll_key_offset(&h, ScrollKey::PageDown), p(620.0, 0.0));
        assert_eq!(scroll_key_offset(&h, ScrollKey::End), p(0.0, 0.0));
        assert_eq!(scroll_key_offset(&h, ScrollKey::Home), p(800.0, 0.0));
        assert_eq!(scroll_key_offset(&h, ScrollKey::Left), p(760.0, 0.0));
    }

    #[test]
    fn scroll_keys_chain_outward() {
        let mut tree = nested();
        assert_eq!(scroll_key_target(&tree, 2, ScrollKey::Down), Some((1, p(0.0, 40.0))));
        assert_eq!(scroll_key_target(&tree, 2, ScrollKey::Up), None);
        if let Some(inner) = tree.scrollers[1].as_mut() {
            inner.offset.y = 300.0;
        }
        assert_eq!(scroll_key_target(&tree, 2, ScrollKey::Down), Some((0, p(0.0, 40.0))));
        if let Some(inner) = tree.scrollers[1].as_mut() {
            inner.chain = false;
        }
        assert_eq!(scroll_key_target(&tree, 2, ScrollKey::Down), None);
    }

    #[test]
    fn scrollbar_geometry() {
        let mut s = vertical(1000.0, 200.0);
        s.offset.y = 400.0;
        let bars = scrollbars(&s, 6.0);
        assert!(bars.horizontal.is_none());
        let v = bars.vertical.unwrap();
        assert_eq!(v.track, Rect::new(92.0, 2.0, 6.0, 196.0));
        assert_eq!(v.thumb.height, 196.0 * 0.2);
        assert_eq!(v.thumb.y, 2.0 + (196.0 - 39.2) * 0.5);
        assert_eq!(v.hit, Rect::new(90.0, 2.0, 10.0, 196.0));
        s.rtl = true;
        assert_eq!(scrollbars(&s, 6.0).vertical.unwrap().track.x, 2.0);
        s.content.y = 100_000.0;
        assert_eq!(scrollbars(&s, 6.0).vertical.unwrap().thumb.height, 20.0);
        s.unbounded = true;
        assert_eq!(scrollbars(&s, 6.0), Scrollbars::default());
        let mut both = vertical(1000.0, 200.0);
        both.axis = ScrollAxis::Both;
        both.content = p(400.0, 1000.0);
        both.viewport = Rect::new(0.0, 0.0, 200.0, 200.0);
        let bars = scrollbars(&both, 6.0);
        assert_eq!(bars.vertical.unwrap().track.height, 188.0);
        assert_eq!(bars.horizontal.unwrap().track, Rect::new(2.0, 192.0, 188.0, 6.0));
        let short = vertical(100.0, 200.0);
        assert!(scrollbars(&short, 6.0).vertical.is_none());
    }

    #[test]
    fn thumb_drag_and_track_press() {
        let s = vertical(1000.0, 200.0);
        let travel = 196.0 - 39.2;
        let offset = thumb_drag_offset(&s, true, p(0.0, 0.0), travel / 2.0, 6.0);
        assert!((offset.y - 400.0).abs() < 1e-3);
        assert_eq!(thumb_drag_offset(&s, true, p(0.0, 0.0), 1e6, 6.0), p(0.0, 800.0));
        assert_eq!(thumb_drag_offset(&s, false, p(0.0, 0.0), 10.0, 6.0), s.offset);
        assert_eq!(track_press_offset(&s, true, 150.0, 6.0), p(0.0, 180.0));
        assert_eq!(track_press_offset(&s, true, 10.0, 6.0), p(0.0, 0.0));
        let mut down = s;
        down.offset.y = 800.0;
        assert_eq!(track_press_offset(&down, true, 10.0, 6.0), p(0.0, 620.0));
    }

    #[test]
    fn scrollbar_fade() {
        let mut fade = ScrollbarFade::new();
        assert_eq!(fade.opacity(0.0), 0.0);
        assert_eq!(fade.next_due(0.0), None);
        fade.activity(100.0);
        assert_eq!(fade.opacity(1100.0), 1.0);
        assert_eq!(fade.next_due(500.0), Some(1100.0));
        assert_eq!(fade.opacity(1200.0), 0.5);
        assert_eq!(fade.next_due(1200.0), Some(1200.0));
        assert_eq!(fade.opacity(1300.0), 0.0);
        assert_eq!(fade.next_due(1300.0), None);
        fade.set_hovered(true, 2000.0);
        assert_eq!(fade.opacity(5000.0), 1.0);
        assert_eq!(fade.next_due(5000.0), None);
        fade.set_hovered(false, 5000.0);
        assert_eq!(fade.opacity(5500.0), 1.0);
    }

    #[test]
    fn pinch_cancel_releases_ownership_without_applying_a_terminal_delta_even_when_prevented() {
        let tree = canvas_tree();
        let centre = at(150.0, 100.0);
        for prevented in [false, true] {
            let mut router = PinchRouter::new();
            router.begin(Some(2), &tree);
            assert!(matches!(
                router.pinch(GesturePhase::Change, 2.0, centre, &tree, false),
                PinchOutcome::Zoom { .. }
            ));
            assert_eq!(
                router.pinch(GesturePhase::Cancel, 100.0, centre, &tree, prevented),
                PinchOutcome::Nothing
            );
            assert_eq!(router.target(), None);
            assert_eq!(router.pinch(GesturePhase::Change, 3.0, centre, &tree, false), PinchOutcome::Nothing);
        }
    }
}
