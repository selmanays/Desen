//! The pointer's cursor (09 §5.8, schema/03 P3–P5): the `Cursor` members
//! AppKit shows by itself, which `launch` lists, and what the shell shows
//! for a `cursor` request.
//!
//! macOS 15 added the zoom cursors, the column and row dividers and the
//! frame-resize cursors with their diagonals; before it the edges have
//! the left-right and up-down cursors and the rest are not there. AppKit
//! has no move, wait, progress, help or rotate cursor on any version.

#![forbid(unsafe_code)]

use desen_frame::Cursor;

/// A place on a frame's edge, for the frame-resize cursors (macOS 15,
/// `NSCursorFrameResizePosition`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    Right,
    Bottom,
    TopLeft,
    TopRight,
}

/// A cursor AppKit has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Native {
    Arrow,
    PointingHand,
    IBeam,
    IBeamVertical,
    Crosshair,
    OpenHand,
    ClosedHand,
    NotAllowed,
    ContextualMenu,
    DragCopy,
    DragLink,
    /// macOS 15.
    ZoomIn,
    /// macOS 15.
    ZoomOut,
    /// Before macOS 15, for a frame edge and a column divider.
    ResizeLeftRight,
    /// Before macOS 15, for a frame edge and a row divider.
    ResizeUpDown,
    /// macOS 15.
    FrameResize(Edge),
    /// macOS 15.
    ColumnResize,
    /// macOS 15.
    RowResize,
    /// No cursor: a blank image the shell makes.
    Hidden,
}

/// The cursor AppKit shows for `kind`, if it has one. `macos15` tells
/// whether the system has macOS 15's cursors.
pub fn native(kind: Cursor, macos15: bool) -> Option<Native> {
    use Native::*;
    Some(match kind {
        Cursor::Default => Arrow,
        Cursor::Pointer => PointingHand,
        Cursor::IBeam => IBeam,
        Cursor::VerticalIBeam => IBeamVertical,
        Cursor::Crosshair => Crosshair,
        Cursor::Grab => OpenHand,
        Cursor::Grabbing => ClosedHand,
        Cursor::NotAllowed => NotAllowed,
        Cursor::ContextMenu => ContextualMenu,
        Cursor::Copy => DragCopy,
        Cursor::Alias => DragLink,
        Cursor::Hidden => Hidden,
        Cursor::ZoomIn if macos15 => ZoomIn,
        Cursor::ZoomOut if macos15 => ZoomOut,
        Cursor::ResizeHorizontal if macos15 => FrameResize(Edge::Right),
        Cursor::ResizeVertical if macos15 => FrameResize(Edge::Bottom),
        Cursor::ResizeDiagonalDown if macos15 => FrameResize(Edge::TopLeft),
        Cursor::ResizeDiagonalUp if macos15 => FrameResize(Edge::TopRight),
        Cursor::ResizeColumn if macos15 => ColumnResize,
        Cursor::ResizeRow if macos15 => RowResize,
        Cursor::ResizeHorizontal | Cursor::ResizeColumn => ResizeLeftRight,
        Cursor::ResizeVertical | Cursor::ResizeRow => ResizeUpDown,
        Cursor::Auto
        | Cursor::Move
        | Cursor::Wait
        | Cursor::Progress
        | Cursor::Help
        | Cursor::ZoomIn
        | Cursor::ZoomOut
        | Cursor::ResizeDiagonalDown
        | Cursor::ResizeDiagonalUp
        | Cursor::Rotate
        | Cursor::Custom => return None,
    })
}

/// Every `Cursor` member.
pub const ALL: [Cursor; 27] = [
    Cursor::Auto,
    Cursor::Default,
    Cursor::Pointer,
    Cursor::IBeam,
    Cursor::VerticalIBeam,
    Cursor::Crosshair,
    Cursor::Move,
    Cursor::Grab,
    Cursor::Grabbing,
    Cursor::NotAllowed,
    Cursor::Wait,
    Cursor::Progress,
    Cursor::Help,
    Cursor::ContextMenu,
    Cursor::Copy,
    Cursor::Alias,
    Cursor::ZoomIn,
    Cursor::ZoomOut,
    Cursor::ResizeHorizontal,
    Cursor::ResizeVertical,
    Cursor::ResizeDiagonalDown,
    Cursor::ResizeDiagonalUp,
    Cursor::ResizeColumn,
    Cursor::ResizeRow,
    Cursor::Rotate,
    Cursor::Hidden,
    Cursor::Custom,
];

/// `launch.cursors` (09 §4.3 item 5): the members the shell shows by
/// itself. For every other member the core sends the image (09 §5.8).
/// `auto` is no cursor of its own: the effective cursor never is `auto`.
pub fn launch_cursors(macos15: bool) -> Vec<Cursor> {
    ALL.into_iter().filter(|&c| native(c, macos15).is_some()).collect()
}

/// What the shell shows for a `cursor` request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shown {
    Native(Native),
    /// The request's image, at its hotspot.
    Image,
    /// The arrow, in place of a cursor the shell has no picture of: a
    /// `custom` cursor without an image shows `default` (schema/03
    /// `interaction.cursor.custom.image`), and so does a member missing
    /// from `launch.cursors` that comes without its image.
    Arrow,
}

/// What the shell shows for a request of `kind` with or without an image.
pub fn shown(kind: Cursor, has_image: bool, macos15: bool) -> Shown {
    if has_image {
        return Shown::Image;
    }
    match native(kind, macos15) {
        Some(native) => Shown::Native(native),
        None => Shown::Arrow,
    }
}

/// A cursor image's size and hotspot in points: the core draws it at the
/// window's density, in device px (09 §5.8 item 2).
pub fn image_points(width: u32, height: u32, hotspot: (f32, f32), density: f64) -> ((f64, f64), (f64, f64)) {
    let density = if density.is_finite() && density > 0.0 { density } else { 1.0 };
    (
        (f64::from(width) / density, f64::from(height) / density),
        (f64::from(hotspot.0) / density, f64::from(hotspot.1) / density),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appkit_shows_its_own_cursors() {
        assert_eq!(native(Cursor::Default, false), Some(Native::Arrow));
        assert_eq!(native(Cursor::Pointer, false), Some(Native::PointingHand));
        assert_eq!(native(Cursor::IBeam, false), Some(Native::IBeam));
        assert_eq!(native(Cursor::Grab, false), Some(Native::OpenHand));
        assert_eq!(native(Cursor::Grabbing, false), Some(Native::ClosedHand));
        assert_eq!(native(Cursor::Copy, false), Some(Native::DragCopy));
        assert_eq!(native(Cursor::Alias, false), Some(Native::DragLink));
        assert_eq!(native(Cursor::Hidden, false), Some(Native::Hidden));
        // macOS 15's cursors.
        assert_eq!(native(Cursor::ZoomIn, true), Some(Native::ZoomIn));
        assert_eq!(native(Cursor::ZoomIn, false), None);
        assert_eq!(native(Cursor::ResizeDiagonalDown, true), Some(Native::FrameResize(Edge::TopLeft)));
        assert_eq!(native(Cursor::ResizeDiagonalUp, true), Some(Native::FrameResize(Edge::TopRight)));
        assert_eq!(native(Cursor::ResizeDiagonalDown, false), None);
        assert_eq!(native(Cursor::ResizeColumn, true), Some(Native::ColumnResize));
        assert_eq!(native(Cursor::ResizeColumn, false), Some(Native::ResizeLeftRight));
        assert_eq!(native(Cursor::ResizeHorizontal, false), Some(Native::ResizeLeftRight));
        assert_eq!(native(Cursor::ResizeRow, false), Some(Native::ResizeUpDown));
        // AppKit has none of these.
        for kind in
            [Cursor::Move, Cursor::Wait, Cursor::Progress, Cursor::Help, Cursor::Rotate, Cursor::Custom]
        {
            assert_eq!(native(kind, true), None, "{kind:?}");
        }
    }

    #[test]
    fn launch_lists_what_the_shell_shows_itself() {
        let today = launch_cursors(true);
        assert_eq!(today.len(), 20);
        assert!(!today.contains(&Cursor::Auto) && !today.contains(&Cursor::Custom));
        assert!(today.contains(&Cursor::Hidden) && today.contains(&Cursor::ZoomOut));
        let sonoma = launch_cursors(false);
        assert_eq!(sonoma.len(), 16);
        assert!(!sonoma.contains(&Cursor::ZoomIn) && !sonoma.contains(&Cursor::ResizeDiagonalUp));
        assert!(sonoma.contains(&Cursor::ResizeRow));
        // The order is the member order, as the core lists them.
        let order = |c: &Cursor| ALL.iter().position(|a| a == c).unwrap();
        assert!(today.windows(2).all(|w| order(&w[0]) < order(&w[1])));
    }

    #[test]
    fn requests_show_an_image_a_native_cursor_or_the_arrow() {
        assert_eq!(shown(Cursor::IBeam, false, true), Shown::Native(Native::IBeam));
        assert_eq!(shown(Cursor::Custom, true, true), Shown::Image);
        assert_eq!(shown(Cursor::Rotate, true, true), Shown::Image);
        // Without an image: custom shows default, and so does a member
        // the shell cannot show itself.
        assert_eq!(shown(Cursor::Custom, false, true), Shown::Arrow);
        assert_eq!(shown(Cursor::Wait, false, true), Shown::Arrow);
        assert_eq!(shown(Cursor::ZoomIn, false, false), Shown::Arrow);
        assert_eq!(shown(Cursor::Auto, false, true), Shown::Arrow);
    }

    #[test]
    fn an_image_is_sized_in_points() {
        assert_eq!(image_points(64, 32, (8.0, 4.0), 2.0), ((32.0, 16.0), (4.0, 2.0)));
        assert_eq!(image_points(16, 16, (0.0, 0.0), 1.0), ((16.0, 16.0), (0.0, 0.0)));
        assert_eq!(image_points(16, 16, (2.0, 2.0), 0.0), ((16.0, 16.0), (2.0, 2.0)), "a bad density is 1");
    }
}
