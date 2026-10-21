//! The environment of a native window (09 §4.5): what the platform reads,
//! the full `EnvironmentValues` that `launch` carries, and the changed
//! fields a later `environment` message carries.

#![forbid(unsafe_code)]

use desen_frame::{
    ColorScheme, Contrast, Direction, EnvironmentUpdate, EnvironmentValues, KeyRepeat, Modality, Os,
    Permission, Permissions, PointerKind, ShellKind, Viewport,
};

/// The device's input and system as its platform reads them (09 §4.5
/// item 2): which pointer it has and whether it hovers, whether it has
/// touch and a keyboard. A platform whose devices change, such as a
/// phone that gets a keyboard or a pointer, reads them again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Device {
    pub os: Os,
    pub pointer: PointerKind,
    pub touch: bool,
    pub hover: bool,
    pub keyboard: bool,
    /// The modality `launch` carries: the input the device is used with
    /// first. After `launch` the core tracks it from the inputs (07 §12).
    pub modality: Modality,
}

/// What the shell reads from its platform at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Readings {
    pub device: Device,
    /// The view's size and safe area in points, which are logical px.
    pub viewport: Viewport,
    /// Device px per point: the window's or screen's scale.
    pub density: f64,
    pub color_scheme: ColorScheme,
    /// The formatting locale as a BCP 47 tag (09 §4.5 item 3): the
    /// Region setting's, the current `NSLocale`.
    pub locale: String,
    pub direction: Direction,
    /// An IANA name (`NSTimeZone.localTimeZone.name`).
    pub time_zone: String,
    /// The system's text size as a factor of the default: 1 where the
    /// platform has none.
    pub text_scale: f64,
    pub reduced_motion: bool,
    pub reduced_transparency: bool,
    pub contrast: Contrast,
    /// The window is the key window.
    pub window_focused: bool,
    pub fullscreen: bool,
    /// The window cannot be seen: minimized, in the background, covered
    /// or hidden. Like a hidden page in the web shell, that suspends the
    /// app (09 §4.5 item 5).
    pub suspended: bool,
}

impl Readings {
    /// The whole environment. The platform settings of 07 §17 are the
    /// session's ([`PlatformSettings`]); without them the engine uses its
    /// constants. A native shell asks for no permission, so each is
    /// `unsupported`.
    pub fn values(&self) -> EnvironmentValues {
        EnvironmentValues {
            viewport: self.viewport,
            density: self.density,
            pointer: self.device.pointer,
            touch: self.device.touch,
            hover: self.device.hover,
            keyboard: self.device.keyboard,
            modality: self.device.modality,
            os: self.device.os,
            shell: ShellKind::Native,
            color_scheme: self.color_scheme,
            locale: self.locale.clone(),
            direction: self.direction,
            time_zone: self.time_zone.clone(),
            reduced_motion: self.reduced_motion,
            reduced_transparency: self.reduced_transparency,
            contrast: self.contrast,
            text_scale: self.text_scale,
            window_focused: self.window_focused,
            fullscreen: self.fullscreen,
            multi_click: None,
            key_repeat: None,
            caret_blink: None,
            scroll_line: None,
            suspended: self.suspended,
            clipboard_formats: None,
            permissions: Permissions {
                camera: Permission::Unsupported,
                microphone: Permission::Unsupported,
                notifications: Permission::Unsupported,
            },
        }
    }
}

/// The user's settings of 07 §17 item 4 that a native platform has: on
/// macOS the double-click interval, key repeat and the caret's blink. A
/// setting the platform does not have stays `none` and the core uses its
/// constant: macOS has no line length for the wheel (WHEEL_LINE), iOS
/// none of these (09 §4.5 item 4).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlatformSettings {
    pub multi_click: Option<f64>,
    pub key_repeat: Option<KeyRepeat>,
    pub caret_blink: Option<f64>,
}

impl PlatformSettings {
    /// The settings from macOS's values: the double-click interval and the
    /// key repeat's delay and interval in seconds (`NSEvent`), and the
    /// caret's on and off periods in ms where the user set them
    /// (`NSTextInsertionPointBlinkPeriodOn`, `…Off`). A value that is not
    /// a positive number is no setting.
    pub fn from_macos(
        double_click_s: f64,
        repeat_delay_s: f64,
        repeat_interval_s: f64,
        blink_on_ms: Option<f64>,
        blink_off_ms: Option<f64>,
    ) -> PlatformSettings {
        let ms = |s: f64| Some(s * 1000.0).filter(|v| v.is_finite() && *v > 0.0);
        let key_repeat = match (ms(repeat_delay_s), ms(repeat_interval_s)) {
            (Some(delay), Some(interval)) => Some(KeyRepeat { delay, interval }),
            _ => None,
        };
        PlatformSettings {
            multi_click: ms(double_click_s),
            key_repeat,
            caret_blink: caret_blink(blink_on_ms, blink_off_ms),
        }
    }

    /// Puts the settings into `values`.
    pub fn apply(&self, values: &mut EnvironmentValues) {
        values.multi_click = self.multi_click;
        values.key_repeat = self.key_repeat;
        values.caret_blink = self.caret_blink;
    }
}

/// `caret-blink` from macOS's two periods. The spec has one phase for on
/// and off (07 §17 item 4); macOS has one of each. One set alone is the
/// phase; two keep the blink's cycle, their mean; no off period is a
/// caret that never blinks (0). Unset, the core uses CARET_BLINK.
pub fn caret_blink(on_ms: Option<f64>, off_ms: Option<f64>) -> Option<f64> {
    let valid = |v: Option<f64>| v.filter(|v| v.is_finite() && *v >= 0.0);
    match (valid(on_ms), valid(off_ms)) {
        (_, Some(0.0)) => Some(0.0),
        (Some(0.0), _) => None,
        (Some(on), Some(off)) => Some((on + off) / 2.0),
        (Some(phase), None) | (None, Some(phase)) => Some(phase),
        (None, None) => None,
    }
}

/// A locale's codes as `NSLocale` gives them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleCodes {
    /// `languageCode`: `tr`, `en`.
    pub language: String,
    /// `scriptCode`: `Latn`; none where the language's default applies.
    pub script: Option<String>,
    /// `countryCode`: `TR`, or a UN M.49 area such as `419`.
    pub region: Option<String>,
}

impl LocaleCodes {
    /// The BCP 47 tag `language[-Script][-REGION]`. A script or region of
    /// the wrong shape is left out; without a language (none, `und` or
    /// one of the wrong shape) there is no tag.
    pub fn tag(&self) -> Option<String> {
        let letters = |s: &str, lengths: &[usize]| {
            lengths.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic())
        };
        let language = self.language.to_ascii_lowercase();
        if !letters(&language, &[2, 3, 5, 6, 7, 8]) || language == "und" {
            return None;
        }
        let mut tag = language;
        if let Some(script) = self.script.as_deref().filter(|s| letters(s, &[4])) {
            tag.push('-');
            tag.push_str(&script[..1].to_ascii_uppercase());
            tag.push_str(&script[1..].to_ascii_lowercase());
        }
        let region = self
            .region
            .as_deref()
            .filter(|r| letters(r, &[2]) || (r.len() == 3 && r.bytes().all(|b| b.is_ascii_digit())));
        if let Some(region) = region {
            tag.push('-');
            tag.push_str(&region.to_ascii_uppercase());
        }
        Some(tag)
    }
}

/// The fields of `new` that differ from `old`, or `None` when nothing
/// changed. `modality` is left out: after `launch` the core tracks it from
/// the inputs (07 §12).
pub fn diff(old: &EnvironmentValues, new: &EnvironmentValues) -> Option<EnvironmentUpdate> {
    fn changed<T: PartialEq + Clone>(old: &T, new: &T) -> Option<T> {
        (old != new).then(|| new.clone())
    }
    let update = EnvironmentUpdate {
        viewport: changed(&old.viewport, &new.viewport),
        density: changed(&old.density, &new.density),
        pointer: changed(&old.pointer, &new.pointer),
        touch: changed(&old.touch, &new.touch),
        hover: changed(&old.hover, &new.hover),
        keyboard: changed(&old.keyboard, &new.keyboard),
        modality: None,
        os: changed(&old.os, &new.os),
        shell: changed(&old.shell, &new.shell),
        color_scheme: changed(&old.color_scheme, &new.color_scheme),
        locale: changed(&old.locale, &new.locale),
        direction: changed(&old.direction, &new.direction),
        time_zone: changed(&old.time_zone, &new.time_zone),
        reduced_motion: changed(&old.reduced_motion, &new.reduced_motion),
        reduced_transparency: changed(&old.reduced_transparency, &new.reduced_transparency),
        contrast: changed(&old.contrast, &new.contrast),
        text_scale: changed(&old.text_scale, &new.text_scale),
        window_focused: changed(&old.window_focused, &new.window_focused),
        fullscreen: changed(&old.fullscreen, &new.fullscreen),
        multi_click: changed(&old.multi_click, &new.multi_click),
        key_repeat: changed(&old.key_repeat, &new.key_repeat),
        caret_blink: changed(&old.caret_blink, &new.caret_blink),
        scroll_line: changed(&old.scroll_line, &new.scroll_line),
        suspended: changed(&old.suspended, &new.suspended),
        clipboard_formats: changed(&old.clipboard_formats, &new.clipboard_formats),
        permissions: changed(&old.permissions, &new.permissions),
    };
    (update != EnvironmentUpdate::default()).then_some(update)
}

#[cfg(test)]
mod tests {
    use desen_frame::Insets;

    use super::*;

    /// A phone as the iOS shell reads it: touch, no hover, no keyboard.
    const PHONE: Device = Device {
        os: Os::Ios,
        pointer: PointerKind::Coarse,
        touch: true,
        hover: false,
        keyboard: false,
        modality: Modality::Touch,
    };

    /// A desktop as the macOS shell reads it.
    const DESK: Device = Device {
        os: Os::Macos,
        pointer: PointerKind::Fine,
        touch: false,
        hover: true,
        keyboard: true,
        modality: Modality::Pointer,
    };

    fn readings() -> Readings {
        Readings {
            device: DESK,
            viewport: Viewport {
                width: 640.0,
                height: 400.0,
                safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
            },
            density: 2.0,
            color_scheme: ColorScheme::Dark,
            locale: "tr-TR".into(),
            direction: Direction::Ltr,
            time_zone: "Europe/Istanbul".into(),
            text_scale: 1.0,
            reduced_motion: true,
            reduced_transparency: false,
            contrast: Contrast::More,
            window_focused: false,
            fullscreen: false,
            suspended: false,
        }
    }

    #[test]
    fn readings_make_a_native_environment_of_the_device_read() {
        let values = readings().values();
        assert_eq!((values.os, values.shell), (Os::Macos, ShellKind::Native));
        assert_eq!((values.viewport.width, values.viewport.height, values.density), (640.0, 400.0, 2.0));
        assert_eq!(
            (values.pointer, values.touch, values.hover, values.keyboard),
            (PointerKind::Fine, false, true, true)
        );
        assert_eq!(values.modality, Modality::Pointer);
        assert_eq!((values.color_scheme, values.contrast), (ColorScheme::Dark, Contrast::More));
        assert_eq!((values.locale.as_str(), values.time_zone.as_str()), ("tr-TR", "Europe/Istanbul"));
        assert!(values.reduced_motion && !values.reduced_transparency && !values.window_focused);
        assert_eq!(values.text_scale, 1.0);
        assert_eq!(
            (values.multi_click, values.key_repeat, values.caret_blink, values.scroll_line),
            (None, None, None, None)
        );
        assert!(!values.suspended && values.clipboard_formats.is_none());
        assert_eq!(values.permissions.camera, Permission::Unsupported);
        let phone = Readings { device: PHONE, text_scale: 1.25, ..readings() }.values();
        assert_eq!((phone.os, phone.shell), (Os::Ios, ShellKind::Native));
        assert_eq!(
            (phone.pointer, phone.touch, phone.hover, phone.keyboard),
            (PointerKind::Coarse, true, false, false)
        );
        assert_eq!((phone.modality, phone.text_scale), (Modality::Touch, 1.25));
        let mut attached = PHONE;
        attached.keyboard = true;
        let update = diff(&phone, &Readings { device: attached, text_scale: 1.25, ..readings() }.values());
        assert_eq!(
            update,
            Some(EnvironmentUpdate { keyboard: Some(true), ..Default::default() }),
            "a keyboard attached later is one changed field"
        );
    }

    #[test]
    fn macos_settings_in_ms() {
        let settings = PlatformSettings::from_macos(0.5, 0.25, 0.03, None, None);
        assert_eq!(settings.multi_click, Some(500.0));
        assert_eq!(settings.key_repeat, Some(KeyRepeat { delay: 250.0, interval: 30.0 }));
        assert_eq!(settings.caret_blink, None, "unset: the core's CARET_BLINK");
        let none = PlatformSettings::from_macos(0.0, f64::NAN, 0.03, None, None);
        assert_eq!((none.multi_click, none.key_repeat), (None, None));
        let mut values = readings().values();
        let settings = PlatformSettings { caret_blink: Some(530.0), ..settings };
        settings.apply(&mut values);
        assert_eq!(
            (values.multi_click, values.key_repeat, values.caret_blink, values.scroll_line),
            (Some(500.0), settings.key_repeat, Some(530.0), None)
        );
    }

    #[test]
    fn the_caret_blinks_with_one_phase() {
        assert_eq!(caret_blink(None, None), None);
        assert_eq!(caret_blink(Some(500.0), Some(500.0)), Some(500.0));
        assert_eq!(caret_blink(Some(600.0), Some(400.0)), Some(500.0), "the cycle stays");
        assert_eq!(caret_blink(Some(700.0), None), Some(700.0));
        assert_eq!(caret_blink(None, Some(300.0)), Some(300.0));
        assert_eq!(caret_blink(Some(500.0), Some(0.0)), Some(0.0), "never off: a steady caret");
        assert_eq!(caret_blink(Some(0.0), Some(500.0)), None, "never on is no caret the spec has");
        assert_eq!(caret_blink(Some(-1.0), Some(f64::INFINITY)), None);
    }

    #[test]
    fn locale_codes_make_a_bcp47_tag() {
        let codes = |language: &str, script: Option<&str>, region: Option<&str>| LocaleCodes {
            language: language.into(),
            script: script.map(Into::into),
            region: region.map(Into::into),
        };
        let cases = [
            (codes("tr", None, Some("TR")), Some("tr-TR")),
            // English with the Region set to Turkey formats as Turkey does.
            (codes("en", None, Some("TR")), Some("en-TR")),
            (codes("sr", Some("Latn"), Some("RS")), Some("sr-Latn-RS")),
            (codes("ZH", Some("hant"), Some("tw")), Some("zh-Hant-TW")),
            (codes("es", None, Some("419")), Some("es-419")),
            (codes("en", None, None), Some("en")),
            (codes("fil", None, Some("PH")), Some("fil-PH")),
            (codes("en", Some("Lat"), Some("U1")), Some("en")),
            (codes("en", None, Some("4190")), Some("en")),
            (codes("und", None, Some("US")), None),
            (codes("", None, Some("US")), None),
            (codes("e1", None, None), None),
            (codes("en_US", None, None), None),
        ];
        for (codes, tag) in cases {
            assert_eq!(codes.tag().as_deref(), tag, "{codes:?}");
        }
    }

    #[test]
    fn nothing_changed_is_no_update() {
        let values = readings().values();
        assert_eq!(diff(&values, &values), None);
        let mut other = values.clone();
        other.modality = Modality::Keyboard;
        assert_eq!(diff(&values, &other), None, "the core owns the modality");
    }

    #[test]
    fn an_update_carries_only_what_changed() {
        let old = readings().values();
        let mut r = readings();
        r.viewport.width = 900.0;
        r.density = 1.0;
        let update = diff(&old, &r.values()).unwrap();
        assert_eq!(
            update,
            EnvironmentUpdate {
                viewport: Some(r.viewport),
                density: Some(1.0),
                ..EnvironmentUpdate::default()
            }
        );
        let mut r = readings();
        r.suspended = true;
        assert_eq!(
            diff(&old, &r.values()),
            Some(EnvironmentUpdate { suspended: Some(true), ..EnvironmentUpdate::default() })
        );
        let mut r = readings();
        r.fullscreen = true;
        r.window_focused = true;
        r.viewport.safe_area.top = 32.0;
        let update = diff(&old, &r.values()).unwrap();
        assert_eq!(update.fullscreen, Some(true));
        assert_eq!(update.window_focused, Some(true));
        assert_eq!(update.viewport.map(|v| v.safe_area.top), Some(32.0));
        assert_eq!(update.density, None);
        let mut new = old.clone();
        new.key_repeat = Some(KeyRepeat { delay: 250.0, interval: 30.0 });
        new.caret_blink = Some(530.0);
        let update = diff(&old, &new).unwrap();
        assert_eq!(update.key_repeat, Some(Some(KeyRepeat { delay: 250.0, interval: 30.0 })));
        assert_eq!(update.caret_blink, Some(Some(530.0)));
        assert_eq!(diff(&new, &old).unwrap().caret_blink, Some(None), "a setting that goes away");
    }
}
