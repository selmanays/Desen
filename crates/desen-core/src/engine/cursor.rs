//! The effective cursor (schema/03 P3–P5).

use desen_frame::{
    Command, Cursor, CursorImage, FillRule, Frame, Layer, Paint, Part, PartKind, PathPart, Point, Rect,
    Resources, Rgba8, Size,
};

/// P5: a built-in vector for a cursor the shell cannot show natively.
pub(super) fn image(kind: Cursor, density: f64) -> Option<Box<CursorImage>> {
    if kind != Cursor::Rotate {
        return None;
    }
    let density = density as f32;
    let p = |x, y| Point { x, y };
    let mut root = Layer::plain(1);
    root.transform = [density, 0.0, 0.0, 0.0, density, 0.0, 0.0, 0.0, 1.0];
    // Filled outlines use the same vector on every renderer, without strokes.
    for (id, outer, inner, tip, base, half, color) in [
        (2, 9.5, 6.0, 17.0, 10.0, 4.0, Rgba8::new(255, 255, 255, 255)),
        (3, 8.5, 7.0, 15.0, 11.0, 2.0, Rgba8::new(0, 0, 0, 255)),
    ] {
        let a = outer * 0.552_284_8;
        let b = inner * 0.552_284_8;
        let commands = vec![
            Command::Move(p(12.0 + outer, 12.0)),
            Command::Cubic(p(12.0 + outer, 12.0 + a), p(12.0 + a, 12.0 + outer), p(12.0, 12.0 + outer)),
            Command::Cubic(p(12.0 - a, 12.0 + outer), p(12.0 - outer, 12.0 + a), p(12.0 - outer, 12.0)),
            Command::Cubic(p(12.0 - outer, 12.0 - a), p(12.0 - a, 12.0 - outer), p(12.0, 12.0 - outer)),
            Command::Line(p(12.0, 12.0 - inner)),
            Command::Cubic(p(12.0 - b, 12.0 - inner), p(12.0 - inner, 12.0 - b), p(12.0 - inner, 12.0)),
            Command::Cubic(p(12.0 - inner, 12.0 + b), p(12.0 - b, 12.0 + inner), p(12.0, 12.0 + inner)),
            Command::Cubic(p(12.0 + b, 12.0 + inner), p(12.0 + inner, 12.0 + b), p(12.0 + inner, 12.0)),
            Command::Close,
            Command::Move(p(tip, 4.0)),
            Command::Line(p(base, 4.0 + half)),
            Command::Line(p(base, 4.0 - half)),
            Command::Close,
        ];
        root.parts.push(Part {
            id,
            kind: PartKind::Path(PathPart {
                commands,
                fill_rule: FillRule::NonZero,
                fill: Some(Paint::Solid(color)),
                stroke: None,
            }),
        });
    }
    let side = (24.0 * density).ceil() as u32;
    Some(Box::new(CursorImage {
        frame: Frame {
            size: Size { width: side, height: side },
            root,
            resources: Resources::default(),
            damage: vec![Rect::new(0.0, 0.0, side as f32, side as f32)],
        },
        hotspot: p(12.0 * density, 12.0 * density),
    }))
}

/// What one thing contributes to cursor resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorFacts {
    /// The thing's resolved `interaction.cursor` (a written `auto` or the
    /// default is `Cursor::Auto`).
    pub written: Cursor,
    /// Non-empty text with `content.text.selection.enabled` true.
    pub selectable_text: bool,
    /// A text input whose `input.editable` is true.
    pub editable_input: bool,
    /// A screen root or the root of a layer opened with `open`.
    pub layer_root: bool,
}

/// Resolves `auto` along a thing's logical ancestors, the thing first (P4).
pub fn resolve(chain: impl IntoIterator<Item = CursorFacts>) -> Cursor {
    for facts in chain {
        if facts.written != Cursor::Auto {
            return facts.written;
        }
        if facts.selectable_text || facts.editable_input {
            return Cursor::IBeam;
        }
        if facts.layer_root {
            return Cursor::Default;
        }
    }
    Cursor::Default
}

/// The gesture in progress, when one decides the cursor (P3 item 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureCursor {
    /// A gesture with a fixed cursor (resize zone, rotate, scroll pan,
    /// reorder, text drag-selection, drag and drop).
    Fixed(Cursor),
    /// A move shows the capture target's resolved cursor.
    CaptureTarget,
}

/// P3: the first rule that applies wins. `capture_target` and `hit` are the
/// resolved cursors of the capture target and of the deepest hit thing.
pub fn effective(
    gesture: Option<GestureCursor>,
    capture_target: Option<Cursor>,
    zone: Option<Cursor>,
    space_pan_armed_over_scroller: bool,
    over_link: bool,
    hit: Option<Cursor>,
) -> Cursor {
    match gesture {
        Some(GestureCursor::Fixed(cursor)) => return cursor,
        Some(GestureCursor::CaptureTarget) => {
            if let Some(cursor) = capture_target {
                return cursor;
            }
        }
        None => {}
    }
    if let Some(cursor) = capture_target {
        return cursor;
    }
    if let Some(cursor) = zone {
        return cursor;
    }
    if space_pan_armed_over_scroller {
        return Cursor::Grab;
    }
    if over_link {
        return Cursor::Pointer;
    }
    hit.unwrap_or(Cursor::Default)
}

/// The `desen::Cursor` member for a symbol name.
pub fn from_symbol(name: &str) -> Option<Cursor> {
    Some(match name {
        "auto" => Cursor::Auto,
        "default" => Cursor::Default,
        "pointer" => Cursor::Pointer,
        "i-beam" => Cursor::IBeam,
        "vertical-i-beam" => Cursor::VerticalIBeam,
        "crosshair" => Cursor::Crosshair,
        "move" => Cursor::Move,
        "grab" => Cursor::Grab,
        "grabbing" => Cursor::Grabbing,
        "not-allowed" => Cursor::NotAllowed,
        "wait" => Cursor::Wait,
        "progress" => Cursor::Progress,
        "help" => Cursor::Help,
        "context-menu" => Cursor::ContextMenu,
        "copy" => Cursor::Copy,
        "alias" => Cursor::Alias,
        "zoom-in" => Cursor::ZoomIn,
        "zoom-out" => Cursor::ZoomOut,
        "resize-horizontal" => Cursor::ResizeHorizontal,
        "resize-vertical" => Cursor::ResizeVertical,
        "resize-diagonal-down" => Cursor::ResizeDiagonalDown,
        "resize-diagonal-up" => Cursor::ResizeDiagonalUp,
        "resize-column" => Cursor::ResizeColumn,
        "resize-row" => Cursor::ResizeRow,
        "rotate" => Cursor::Rotate,
        "hidden" => Cursor::Hidden,
        "custom" => Cursor::Custom,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(written: Cursor) -> CursorFacts {
        CursorFacts { written, selectable_text: false, editable_input: false, layer_root: false }
    }

    #[test]
    fn auto_takes_the_logical_parents_cursor() {
        assert_eq!(resolve([facts(Cursor::Auto), facts(Cursor::Pointer)]), Cursor::Pointer);
        assert_eq!(resolve([facts(Cursor::Crosshair), facts(Cursor::Pointer)]), Cursor::Crosshair);
        let root = CursorFacts { layer_root: true, ..facts(Cursor::Auto) };
        assert_eq!(resolve([facts(Cursor::Auto), root, facts(Cursor::Pointer)]), Cursor::Default);
        assert_eq!(resolve([]), Cursor::Default);
    }

    #[test]
    fn text_gives_an_i_beam() {
        let input = CursorFacts { editable_input: true, ..facts(Cursor::Auto) };
        assert_eq!(resolve([input, facts(Cursor::Pointer)]), Cursor::IBeam);
        let pointer_input = CursorFacts { editable_input: true, ..facts(Cursor::Pointer) };
        assert_eq!(resolve([pointer_input]), Cursor::Pointer);
    }

    #[test]
    fn gestures_and_captures_come_first() {
        let hit = Some(Cursor::Crosshair);
        assert_eq!(
            effective(Some(GestureCursor::Fixed(Cursor::Grabbing)), None, None, false, false, hit),
            Cursor::Grabbing
        );
        assert_eq!(effective(None, Some(Cursor::Pointer), None, false, false, hit), Cursor::Pointer);
        assert_eq!(effective(None, None, None, true, false, hit), Cursor::Grab);
        assert_eq!(effective(None, None, None, false, true, hit), Cursor::Pointer);
        assert_eq!(effective(None, None, None, false, false, hit), Cursor::Crosshair);
        assert_eq!(effective(None, None, None, false, false, None), Cursor::Default);
    }

    #[test]
    fn every_member_maps() {
        for name in ["auto", "i-beam", "resize-diagonal-up", "custom", "hidden"] {
            assert!(from_symbol(name).is_some(), "{name}");
        }
        assert_eq!(from_symbol("text"), None);
    }
}
