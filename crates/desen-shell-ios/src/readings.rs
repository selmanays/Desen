//! UIKit's raw readings as the core's environment values (09 §4.5): the
//! trait collection's enums, the device's input, and the viewport the
//! view has once the on-screen keyboard takes its part.

#![forbid(unsafe_code)]

use desen_frame::{ColorScheme, Contrast, Direction, Insets, Modality, Os, PointerKind, Viewport};
use desen_shell_native::environment::Device;

/// `UIUserInterfaceStyle`: 2 is dark; light and unspecified are light.
pub fn color_scheme(style: isize) -> ColorScheme {
    if style == 2 { ColorScheme::Dark } else { ColorScheme::Light }
}

/// `UIAccessibilityContrast`: 1 is high.
pub fn contrast(raw: isize) -> Contrast {
    if raw == 1 { Contrast::More } else { Contrast::Standard }
}

/// `UIUserInterfaceLayoutDirection`: 1 is right to left.
pub fn direction(raw: isize) -> Direction {
    if raw == 1 { Direction::Rtl } else { Direction::Ltr }
}

/// The device as UIKit and the game controller framework read it. A
/// phone or tablet is touched; an iPhone app running on a Mac is not, and
/// its system is macOS (`responsive.platform.os` is the real one). A
/// mouse or trackpad that is attached gives a fine pointer that hovers;
/// an attached hardware keyboard is the keyboard. Touch is the modality a
/// touched device is used with first.
pub fn device(on_mac: bool, mouse: bool, keyboard: bool) -> Device {
    let fine = mouse || on_mac;
    Device {
        os: if on_mac { Os::Macos } else { Os::Ios },
        pointer: if fine { PointerKind::Fine } else { PointerKind::Coarse },
        touch: !on_mac,
        hover: fine,
        keyboard: keyboard || on_mac,
        modality: if on_mac { Modality::Pointer } else { Modality::Touch },
    }
}

/// The view's `bounds` size and `safeAreaInsets` in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewGeometry {
    pub width: f64,
    pub height: f64,
    pub safe_area: Insets,
}

/// The viewport (schema/05 `responsive.viewport`): the view without what
/// the on-screen keyboard covers of its bottom, `keyboard_overlap` points.
/// The bottom inset is the part of that viewport system UI still covers:
/// what the keyboard hides of it is outside the viewport.
pub fn viewport(view: ViewGeometry, keyboard_overlap: f64) -> Viewport {
    let overlap = if keyboard_overlap.is_finite() { keyboard_overlap.clamp(0.0, view.height) } else { 0.0 };
    Viewport {
        width: view.width,
        height: view.height - overlap,
        safe_area: Insets { bottom: (view.safe_area.bottom - overlap).max(0.0), ..view.safe_area },
    }
}

/// How much of the view, `view_top` to `view_bottom` in one coordinate
/// space, a keyboard frame `keyboard_top`…`keyboard_bottom` in the same
/// space covers from below. A keyboard off screen or undocked above the
/// view's bottom covers nothing of it.
pub fn keyboard_overlap(view_top: f64, view_bottom: f64, keyboard_top: f64, keyboard_bottom: f64) -> f64 {
    if keyboard_bottom < view_bottom || keyboard_top >= view_bottom {
        return 0.0;
    }
    (view_bottom - keyboard_top.max(view_top)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: ViewGeometry = ViewGeometry {
        width: 390.0,
        height: 844.0,
        safe_area: Insets { top: 47.0, right: 0.0, bottom: 34.0, left: 0.0 },
    };

    #[test]
    fn traits_map_as_uikit_defines_them() {
        assert_eq!(
            (color_scheme(0), color_scheme(1), color_scheme(2)),
            (ColorScheme::Light, ColorScheme::Light, ColorScheme::Dark)
        );
        assert_eq!(
            (contrast(-1), contrast(0), contrast(1)),
            (Contrast::Standard, Contrast::Standard, Contrast::More)
        );
        assert_eq!((direction(0), direction(1)), (Direction::Ltr, Direction::Rtl));
    }

    #[test]
    fn a_phone_is_touched_and_gains_what_is_attached() {
        let phone = device(false, false, false);
        assert_eq!(
            (phone.os, phone.pointer, phone.touch, phone.hover, phone.keyboard),
            (Os::Ios, PointerKind::Coarse, true, false, false)
        );
        assert_eq!(phone.modality, Modality::Touch);
        let attached = device(false, true, true);
        assert_eq!(
            (attached.pointer, attached.hover, attached.keyboard, attached.touch),
            (PointerKind::Fine, true, true, true)
        );
        let mac = device(true, false, false);
        assert_eq!(mac.os, Os::Macos, "an iPhone app on a Mac runs on macOS");
        assert_eq!(attached.os, Os::Ios);
        assert_eq!(
            (mac.pointer, mac.touch, mac.hover, mac.keyboard, mac.modality),
            (PointerKind::Fine, false, true, true, Modality::Pointer)
        );
    }

    #[test]
    fn the_keyboard_is_outside_the_viewport() {
        assert_eq!(
            viewport(PHONE, 0.0),
            Viewport { width: 390.0, height: 844.0, safe_area: PHONE.safe_area }
        );
        let typing = viewport(PHONE, 336.0);
        assert_eq!((typing.width, typing.height), (390.0, 508.0));
        assert_eq!(
            typing.safe_area,
            Insets { top: 47.0, right: 0.0, bottom: 0.0, left: 0.0 },
            "the home indicator is under the keyboard"
        );
        assert_eq!(viewport(PHONE, 20.0).safe_area.bottom, 14.0);
        assert_eq!(viewport(PHONE, f64::NAN), viewport(PHONE, 0.0));
        assert_eq!(viewport(PHONE, 2000.0).height, 0.0);
    }

    #[test]
    fn a_keyboard_covers_the_bottom_it_reaches() {
        assert_eq!(keyboard_overlap(0.0, 844.0, 508.0, 844.0), 336.0);
        assert_eq!(keyboard_overlap(0.0, 844.0, 844.0, 1180.0), 0.0, "hidden below the screen");
        assert_eq!(keyboard_overlap(0.0, 844.0, 300.0, 600.0), 0.0, "floating above the bottom");
        assert_eq!(keyboard_overlap(100.0, 844.0, 0.0, 844.0), 744.0);
    }
}
