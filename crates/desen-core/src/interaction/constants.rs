//! The engine constants of spec 07 §17 that the interaction components use.
//!
//! Times are milliseconds, lengths logical px unless a name says otherwise.
//! MULTI_CLICK's time, CARET_BLINK and WHEEL_LINE are fallbacks for the
//! platform settings of 07 §17 item 4; `effective_*` picks the setting.

/// SLOP for mouse and pen, in screen (device) px.
pub const SLOP_MOUSE_SCREEN_PX: f32 = 3.0;
/// SLOP for touch, in screen (device) px.
pub const SLOP_TOUCH_SCREEN_PX: f32 = 10.0;
/// A pending touch caret drag tolerates this movement in logical viewport px.
pub const SLOP_TEXT_CARET_VIEWPORT_PX: f32 = 10.0;
/// ROTATE_START: accumulated two-contact angle before rotation starts.
pub const ROTATE_START_DEG: f64 = 5.0;
/// ROTATE_SHIFT_SNAP: angular step when Shift enables snapping.
pub const ROTATE_SHIFT_SNAP_DEG: f64 = 15.0;
/// MULTI_CLICK: the longest gap between a press and the previous one that
/// still counts toward the click count; fallback of `multi-click`.
pub const MULTI_CLICK_MS: f64 = 500.0;
/// Successive touch presses stay in one tap count within this viewport distance.
pub const MULTI_TAP_TOUCH_VIEWPORT_PX: f32 = 22.0;
/// LONG_PRESS: a stationary touch contact held within SLOP.
pub const LONG_PRESS_MS: f64 = 500.0;
/// TOUCH_SELECTION_HANDLE: visible diameter in logical viewport px.
pub const TOUCH_SELECTION_HANDLE_VIEWPORT_PX: f64 = 12.0;
/// TOUCH_SELECTION_TARGET: finger target diameter, independent of density and content zoom.
pub const TOUCH_SELECTION_TARGET_VIEWPORT_PX: f64 = 44.0;
/// CARET_BLINK: one on or off phase; fallback of `caret-blink`.
pub const CARET_BLINK_MS: f64 = 500.0;
/// TYPEAHEAD_RESET: idle time after which a scope's search buffer clears.
pub const TYPEAHEAD_RESET_MS: f64 = 500.0;
/// WHEEL_LINE: px per wheel line; fallback of `scroll-line`.
pub const WHEEL_LINE_PX: f64 = 40.0;
/// WHEEL_SEQUENCE_GAP: a longer gap between wheel inputs starts a new sequence.
pub const WHEEL_SEQUENCE_GAP_MS: f64 = 150.0;
/// WHEEL_ZOOM: each wheel input multiplies the zoom by 2^(−wheel.y ÷ this).
pub const WHEEL_ZOOM_DIVISOR: f64 = 100.0;
/// SCROLL_KEY_STEP: px per arrow key.
pub const SCROLL_KEY_STEP_PX: f64 = 40.0;
/// MOVE_KEY_STEP: the offset reported by an arrow key.
pub const MOVE_KEY_STEP_PX: f64 = 1.0;
/// MOVE_KEY_STEP_SHIFT: the offset reported by shift+arrow.
pub const MOVE_KEY_STEP_SHIFT_PX: f64 = 10.0;
/// SCROLL_PAGE: the fraction of the viewport length a page key scrolls.
pub const SCROLL_PAGE_FRACTION: f64 = 0.9;
/// SCROLLBAR: inset from the scroller's edges.
pub const SCROLLBAR_INSET_PX: f64 = 2.0;
/// SCROLLBAR: the hit strip is the thickness plus this.
pub const SCROLLBAR_HIT_EXTRA_PX: f64 = 4.0;
/// SCROLLBAR: the smallest thumb length.
pub const SCROLLBAR_MIN_THUMB_PX: f64 = 20.0;
/// SCROLLBAR: how long an `auto` scrollbar stays visible after activity.
pub const SCROLLBAR_VISIBLE_MS: f64 = 1000.0;
/// SCROLLBAR: how long the fade-out takes.
pub const SCROLLBAR_FADE_MS: f64 = 200.0;
/// TYPING_MERGE: consecutive typing within this gap is one undo step.
pub const TYPING_MERGE_MS: f64 = 1000.0;
/// HISTORY_STEPS (07 §16): the most steps an undo stack keeps.
pub const HISTORY_STEPS: usize = 100;

/// The multi-click interval: the platform's `multi-click` setting, else
/// MULTI_CLICK. A non-finite or negative setting counts as absent.
pub fn effective_multi_click(setting: Option<f64>) -> f64 {
    match setting {
        Some(ms) if ms.is_finite() && ms >= 0.0 => ms,
        _ => MULTI_CLICK_MS,
    }
}

/// The caret blink phase: the platform's `caret-blink` setting, else
/// CARET_BLINK. `0` means a steady caret.
pub fn effective_caret_blink(setting: Option<f64>) -> f64 {
    match setting {
        Some(ms) if ms.is_finite() && ms >= 0.0 => ms,
        _ => CARET_BLINK_MS,
    }
}

/// The wheel line length: the platform's `scroll-line` setting, else
/// WHEEL_LINE.
pub fn effective_wheel_line(setting: Option<f64>) -> f64 {
    match setting {
        Some(px) if px.is_finite() && px > 0.0 => px,
        _ => WHEEL_LINE_PX,
    }
}

/// SWIPE: physical screen distance, directional dominance, and release speed.
pub const SWIPE_DISTANCE_SCREEN_PX: f64 = 30.0;
pub const SWIPE_DOMINANCE: f64 = 2.0;
pub const SWIPE_SPEED_SCREEN_PX_PER_SECOND: f64 = 300.0;
/// MOMENTUM: decay per millisecond and the terminal logical-pixel speed.
pub const MOMENTUM_DECAY_PER_MS: f64 = 0.998;
pub const MOMENTUM_STOP_PX_PER_SECOND: f64 = 10.0;

/// OVERSCROLL_BOUNCE: half movement, quarter viewport, 300ms ease-out.
pub const OVERSCROLL_RESISTANCE: f64 = 0.5;
pub const OVERSCROLL_VIEWPORT_FRACTION: f64 = 0.25;
pub const OVERSCROLL_RETURN_MS: f64 = 300.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_override_fallbacks() {
        assert_eq!(effective_multi_click(Some(300.0)), 300.0);
        assert_eq!(effective_multi_click(None), MULTI_CLICK_MS);
        assert_eq!(effective_multi_click(Some(f64::NAN)), MULTI_CLICK_MS);
        assert_eq!(effective_caret_blink(Some(0.0)), 0.0);
        assert_eq!(effective_caret_blink(Some(-1.0)), CARET_BLINK_MS);
        assert_eq!(effective_wheel_line(Some(20.0)), 20.0);
        assert_eq!(effective_wheel_line(Some(0.0)), WHEEL_LINE_PX);
        assert_eq!(effective_wheel_line(None), WHEEL_LINE_PX);
    }
}
