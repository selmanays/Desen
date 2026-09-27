//! Scrollbar geometry (spec schema/03 S12, 07 §17 SCROLLBAR).
//!
//! Paint draws the thumbs from this geometry; hit-testing in the runtime
//! uses the same function so the two never disagree.

use desen_frame::Rgba8;

use super::geom::Rect64;

/// SCROLLBAR: the bars sit this far inside the box.
pub const SCROLLBAR_INSET: f64 = 2.0;
/// SCROLLBAR: the shortest thumb.
pub const SCROLLBAR_MIN_THUMB: f64 = 20.0;
/// SCROLLBAR: the hit strip is the thickness plus this much.
pub const SCROLLBAR_HIT_EXTRA: f64 = 4.0;

/// The scrollbars of a scroller, or of a text input's own scrolling (I9).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scrollbars {
    /// `None` when the axis does not scroll, `pan.bounds` is `unbounded` or
    /// `visibility` is `hidden`.
    pub vertical: Option<ScrollbarAxis>,
    pub horizontal: Option<ScrollbarAxis>,
    /// `scroll.scrollbar.thickness`.
    pub thickness: f64,
    /// `scroll.scrollbar.color`, the thumb colour.
    pub color: Rgba8,
    /// The vertical bar is on the end side: the left when the effective
    /// `layout.direction` is `rtl`.
    pub vertical_on_left: bool,
}

/// One axis. `content`, `visible` and `offset` share a unit: for a scroller
/// the content size, the viewport length ÷ zoom and `scroll.offset`, all in
/// world px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarAxis {
    pub content: f64,
    pub visible: f64,
    pub offset: f64,
    /// How much of the thumb shows, 0..1: the runtime's SCROLLBAR fade for
    /// `auto`, 1 for `visible`.
    pub opacity: f64,
}

/// A bar in the node's local space (origin at its border box's top-left).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarGeometry {
    pub track: Rect64,
    pub thumb: Rect64,
    /// The hit strip: the track widened to thickness + SCROLLBAR_HIT_EXTRA.
    pub hit: Rect64,
}

/// The vertical and horizontal bars of a box of this size. A bar exists
/// while its axis has an extent above 0 (S12) and its track has room.
pub fn scrollbar_geometry(width: f64, height: f64, bars: &Scrollbars) -> [Option<ScrollbarGeometry>; 2] {
    let t = bars.thickness;
    if t.is_nan() || t <= 0.0 {
        return [None, None];
    }
    let scrolls = |axis: Option<ScrollbarAxis>| axis.filter(|a| a.content > a.visible);
    let vertical = scrolls(bars.vertical);
    let horizontal = scrolls(bars.horizontal);
    // Where both bars show, each track stops short of the other bar.
    let corner = t + SCROLLBAR_INSET;
    let half_extra = SCROLLBAR_HIT_EXTRA / 2.0;

    let v = vertical.and_then(|axis| {
        let x = if bars.vertical_on_left { SCROLLBAR_INSET } else { width - SCROLLBAR_INSET - t };
        let start = SCROLLBAR_INSET;
        let end = height - SCROLLBAR_INSET - if horizontal.is_some() { corner } else { 0.0 };
        let (thumb_start, thumb_len) = thumb(axis, start, end)?;
        Some(ScrollbarGeometry {
            track: Rect64::new(x, start, t, end - start),
            thumb: Rect64::new(x, thumb_start, t, thumb_len),
            hit: Rect64::new(x - half_extra, start, t + SCROLLBAR_HIT_EXTRA, end - start),
        })
    });
    let h = horizontal.and_then(|axis| {
        let y = height - SCROLLBAR_INSET - t;
        let left_reserve = if vertical.is_some() && bars.vertical_on_left { corner } else { 0.0 };
        let right_reserve = if vertical.is_some() && !bars.vertical_on_left { corner } else { 0.0 };
        let start = SCROLLBAR_INSET + left_reserve;
        let end = width - SCROLLBAR_INSET - right_reserve;
        let (thumb_start, thumb_len) = thumb(axis, start, end)?;
        Some(ScrollbarGeometry {
            track: Rect64::new(start, y, end - start, t),
            thumb: Rect64::new(thumb_start, y, thumb_len, t),
            hit: Rect64::new(start, y - half_extra, end - start, t + SCROLLBAR_HIT_EXTRA),
        })
    });
    [v, h]
}

/// The thumb's start and length along a track: viewport ÷ content × track,
/// at least the minimum, placed by offset ÷ extent.
fn thumb(axis: ScrollbarAxis, start: f64, end: f64) -> Option<(f64, f64)> {
    let track = end - start;
    if track.is_nan() || track <= 0.0 {
        return None;
    }
    let ratio = if axis.content > 0.0 { (axis.visible / axis.content).max(0.0) } else { 1.0 };
    let len = (ratio * track).max(SCROLLBAR_MIN_THUMB.min(track)).min(track);
    let extent = axis.content - axis.visible;
    let fraction = if extent > 0.0 { (axis.offset / extent).clamp(0.0, 1.0) } else { 0.0 };
    Some((start + fraction * (track - len), len))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(content: f64, visible: f64, offset: f64) -> Option<ScrollbarAxis> {
        Some(ScrollbarAxis { content, visible, offset, opacity: 1.0 })
    }

    fn bars(vertical: Option<ScrollbarAxis>, horizontal: Option<ScrollbarAxis>) -> Scrollbars {
        Scrollbars {
            vertical,
            horizontal,
            thickness: 6.0,
            color: Rgba8::new(0, 0, 0, 255),
            vertical_on_left: false,
        }
    }

    #[test]
    fn vertical_thumb_is_proportional_and_placed_by_offset() {
        // Track 2..198 (196 px); a quarter of the content is visible.
        let [v, h] = scrollbar_geometry(100.0, 200.0, &bars(axis(800.0, 200.0, 300.0), None));
        let v = v.unwrap();
        assert!(h.is_none());
        assert_eq!(v.track, Rect64::new(92.0, 2.0, 6.0, 196.0));
        assert_eq!(v.thumb.height, 49.0);
        assert_eq!(v.thumb.y, 2.0 + 0.5 * (196.0 - 49.0));
        assert_eq!(v.hit, Rect64::new(90.0, 2.0, 10.0, 196.0));
    }

    #[test]
    fn thumbs_have_a_minimum_length() {
        let [v, _] = scrollbar_geometry(100.0, 200.0, &bars(axis(100_000.0, 200.0, 0.0), None));
        assert_eq!(v.unwrap().thumb, Rect64::new(92.0, 2.0, 6.0, 20.0));
    }

    #[test]
    fn no_bar_without_an_extent() {
        let [v, h] = scrollbar_geometry(100.0, 200.0, &bars(axis(200.0, 200.0, 0.0), axis(50.0, 100.0, 0.0)));
        assert!(v.is_none() && h.is_none());
    }

    #[test]
    fn rtl_puts_the_vertical_bar_on_the_left_and_tracks_avoid_the_corner() {
        let mut b = bars(axis(400.0, 200.0, 0.0), axis(300.0, 100.0, 200.0));
        b.vertical_on_left = true;
        let [v, h] = scrollbar_geometry(100.0, 200.0, &b);
        let (v, h) = (v.unwrap(), h.unwrap());
        assert_eq!(v.track, Rect64::new(2.0, 2.0, 6.0, 188.0));
        assert_eq!(h.track, Rect64::new(10.0, 192.0, 88.0, 6.0));
        // Offset at the extent puts the thumb at the track's end.
        assert_eq!(h.thumb.right(), 98.0);
    }
}
