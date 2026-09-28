//! Global readouts (schema/00 §10.9): `data.schema.*` and
//! `data.package.files` as values, and the environment readouts
//! `responsive.*`, `system.window.*`, `system.permissions.*` and
//! `system.clipboard.formats` from the shell's environment values
//! (07 §11–§12, §17).

use std::rc::Rc;

use desen_frame::message::{
    ClipboardFormat, ColorScheme, Contrast, Direction, EnvironmentUpdate, EnvironmentValues, Insets,
    Modality, Os, Permission, Permissions, PointerKind, ShellKind, Viewport,
};

use super::world::PackageFiles;
use crate::diag::{self, Severity};
use crate::eval::package_map::files_value;
use crate::schema::{self, SchemaEntry};
use crate::syntax::document::Content;
use crate::value::{Record, Value};

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(k, v)| (Rc::from(k), v)).collect::<Record>())
}

fn opt_text(text: Option<&str>) -> Value {
    text.map_or(Value::None, Value::text)
}

fn texts(items: &[&str]) -> Value {
    Value::list(items.iter().map(|t| Value::text(t)).collect())
}

/// A schema path as a value: a `path`, or a bare name for a one-segment
/// path (05 §5.4).
pub fn path_value(path: &str) -> Value {
    if path.contains('.') { Value::path(path) } else { Value::symbol(path) }
}

/// A schema default or argument default written as source text.
fn constant(text: &str) -> Value {
    crate::syntax::parse_expr(text).unwrap_or(Value::None)
}

/// One `desen::SchemaEntry` record (schema/00 §2), fields in the type's order.
pub fn schema_entry(entry: &SchemaEntry) -> Value {
    let arguments = entry
        .arguments
        .iter()
        .map(|a| {
            record(vec![
                ("name", Value::text(a.name)),
                ("type", Value::text(a.ty)),
                ("default", if a.required { Value::None } else { constant(a.default) }),
                ("required", Value::Boolean(a.required)),
            ])
        })
        .collect();
    record(vec![
        ("path", path_value(entry.path)),
        ("class", Value::symbol(entry.class.as_str())),
        ("type", opt_text(entry.ty)),
        ("default", constant(entry.default)),
        ("static", Value::Boolean(entry.is_static)),
        ("bind", Value::symbol(entry.bind.as_str())),
        ("shorthand", opt_text(entry.shorthand)),
        ("covers", Value::list(entry.covers.iter().map(|p| path_value(p)).collect())),
        ("composite", texts(entry.composite)),
        ("activators", Value::list(entry.activators.iter().map(|p| path_value(p)).collect())),
        ("alternatives", Value::list(entry.alternatives.iter().map(|s| Value::symbol(s)).collect())),
        ("runtime", Value::symbol(entry.runtime.as_str())),
        ("animatable", Value::Boolean(entry.animatable)),
        ("frame", Value::Boolean(entry.frame)),
        ("layout", Value::Boolean(entry.layout)),
        ("range", opt_text(entry.range)),
        ("key", opt_text(entry.key)),
        ("arguments", Value::list(arguments)),
        ("payload", opt_text(entry.payload)),
        ("bubbles", Value::Boolean(entry.bubbles)),
        ("builtins", texts(entry.builtins)),
        ("activation", Value::symbol(entry.activation.as_str())),
        ("conventions", texts(entry.conventions)),
        ("gesture", Value::Boolean(entry.gesture)),
        ("permission", entry.permission.map_or(Value::None, Value::symbol)),
        ("env", Value::Boolean(entry.env)),
        ("syntax", opt_text(entry.syntax)),
        ("options", Value::text(entry.options)),
        ("tokens", Value::Boolean(entry.tokens)),
        ("since", Value::text(entry.since)),
        ("order", Value::Number(f64::from(entry.order))),
        ("meaning", Value::text(entry.meaning)),
    ])
}

/// `data.schema.entries`: every entry in ontology order.
pub fn schema_entries() -> Value {
    Value::list(schema::entries().iter().map(schema_entry).collect())
}

/// `data.schema.diagnostics`: the diagnostic registry (10 §6).
pub fn schema_diagnostics() -> Value {
    Value::list(
        diag::registry()
            .iter()
            .map(|info| {
                record(vec![
                    ("code", Value::text(info.code)),
                    (
                        "severity",
                        Value::symbol(match info.severity {
                            Severity::Error => "error",
                            Severity::Warning => "warning",
                        }),
                    ),
                    ("message", Value::text(info.meaning)),
                    ("since", Value::text("1.0")),
                ])
            })
            .collect(),
    )
}

/// `data.package.files` (schema/04): the running package's archive
/// entries as a `map<text | file>`, built on the first read.
pub(crate) fn package_files(files: &mut PackageFiles) -> Value {
    if let PackageFiles::Entries(entries) = files {
        let contents: Vec<(String, Content)> = std::mem::take(entries)
            .into_iter()
            .map(|(path, bytes)| {
                let content = Content::from_bytes(&path, bytes);
                (path, content)
            })
            .collect();
        *files = PackageFiles::Value(files_value(&contents));
    }
    match files {
        PackageFiles::Value(value) => value.clone(),
        _ => Value::record(Record::new()),
    }
}

/// DEFAULT_ENVIRONMENT (07 §17): the environment of headless runs.
pub fn default_environment() -> EnvironmentValues {
    EnvironmentValues {
        viewport: Viewport {
            width: 1280.0,
            height: 800.0,
            safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
        },
        density: 1.0,
        pointer: PointerKind::Fine,
        touch: false,
        hover: true,
        keyboard: true,
        modality: Modality::Pointer,
        os: Os::Linux,
        shell: ShellKind::Web,
        color_scheme: ColorScheme::Light,
        locale: "en".to_string(),
        direction: Direction::Ltr,
        time_zone: "UTC".to_string(),
        reduced_motion: false,
        reduced_transparency: false,
        contrast: Contrast::Standard,
        text_scale: 1.0,
        window_focused: true,
        fullscreen: false,
        multi_click: None,
        key_repeat: None,
        caret_blink: None,
        scroll_line: None,
        suspended: false,
        clipboard_formats: None,
        permissions: Permissions {
            camera: Permission::Prompt,
            microphone: Permission::Prompt,
            notifications: Permission::Prompt,
        },
    }
}

fn number(x: f64) -> Value {
    Value::number(x).unwrap_or(Value::Number(0.0))
}

fn pointer(kind: PointerKind) -> Value {
    Value::symbol(match kind {
        PointerKind::Coarse => "coarse",
        PointerKind::Fine => "fine",
        PointerKind::NoPointer => "no-pointer",
    })
}

fn modality(m: Modality) -> Value {
    Value::symbol(match m {
        Modality::Pointer => "pointer",
        Modality::Touch => "touch",
        Modality::Keyboard => "keyboard",
    })
}

fn os(os: Os) -> Value {
    Value::symbol(match os {
        Os::Macos => "macos",
        Os::Windows => "windows",
        Os::Linux => "linux",
        Os::Ios => "ios",
        Os::Android => "android",
        Os::Other => "other",
    })
}

/// The locale as a symbol: the BCP 47 tag with `_` read as `-`.
fn locale(tag: &str) -> Value {
    let tag = tag.trim().replace('_', "-");
    Value::symbol(if tag.is_empty() { "en" } else { &tag })
}

fn safe_area(insets: &Insets) -> Value {
    record(vec![
        ("top", number(insets.top)),
        ("right", number(insets.right)),
        ("bottom", number(insets.bottom)),
        ("left", number(insets.left)),
    ])
}

/// The environment readouts by path, from the shell's values (07 §11 item
/// 2.1, §12). `responsive.container.*` is per thing and comes from layout.
pub fn environment_readouts(env: &EnvironmentValues) -> Vec<(&'static str, Value)> {
    vec![
        ("responsive.viewport.width", number(env.viewport.width)),
        ("responsive.viewport.height", number(env.viewport.height)),
        ("responsive.viewport.safe-area", safe_area(&env.viewport.safe_area)),
        (
            "responsive.orientation",
            Value::symbol(if env.viewport.width > env.viewport.height { "landscape" } else { "portrait" }),
        ),
        ("responsive.density", number(env.density)),
        ("responsive.pointer", pointer(env.pointer)),
        ("responsive.input.touch", Value::Boolean(env.touch)),
        ("responsive.input.hover", Value::Boolean(env.hover)),
        ("responsive.input.keyboard", Value::Boolean(env.keyboard)),
        ("responsive.input.modality", modality(env.modality)),
        ("responsive.platform.os", os(env.os)),
        (
            "responsive.platform.shell",
            Value::symbol(match env.shell {
                ShellKind::Web => "web",
                ShellKind::Native => "native",
            }),
        ),
        (
            "responsive.preference.color-scheme",
            Value::symbol(match env.color_scheme {
                ColorScheme::Light => "light",
                ColorScheme::Dark => "dark",
            }),
        ),
        ("responsive.preference.locale", locale(&env.locale)),
        (
            "responsive.preference.direction",
            Value::symbol(match env.direction {
                Direction::Ltr => "ltr",
                Direction::Rtl => "rtl",
            }),
        ),
        ("responsive.preference.time-zone", Value::text(&env.time_zone)),
        ("responsive.preference.reduced-motion", Value::Boolean(env.reduced_motion)),
        ("responsive.preference.reduced-transparency", Value::Boolean(env.reduced_transparency)),
        (
            "responsive.preference.contrast",
            Value::symbol(match env.contrast {
                Contrast::Standard => "standard",
                Contrast::More => "more",
            }),
        ),
        ("responsive.preference.text-scale", number(env.text_scale)),
        ("system.window.focused", Value::Boolean(env.window_focused)),
        ("system.window.fullscreen", Value::Boolean(env.fullscreen)),
        ("system.permissions.camera", permission(env.permissions.camera)),
        ("system.permissions.microphone", permission(env.permissions.microphone)),
        ("system.permissions.notifications", permission(env.permissions.notifications)),
        (
            "system.clipboard.formats",
            env.clipboard_formats.as_ref().map_or(Value::None, |formats| {
                Value::list(
                    formats
                        .iter()
                        .map(|f| {
                            Value::symbol(match f {
                                ClipboardFormat::PlainText => "plain-text",
                                ClipboardFormat::Files => "files",
                                ClipboardFormat::Payload => "payload",
                            })
                        })
                        .collect(),
                )
            }),
        ),
    ]
}

fn permission(p: Permission) -> Value {
    Value::symbol(match p {
        Permission::Granted => "granted",
        Permission::Denied => "denied",
        Permission::Prompt => "prompt",
        Permission::Unsupported => "unsupported",
    })
}

/// `navigation.history` (schema/04): the destination stack, bottom first;
/// this runtime has the entry screen's one destination.
pub fn navigation_history(screen: &str) -> Value {
    Value::list(vec![record(vec![
        ("screen", Value::text(screen)),
        ("arguments", Value::record(Record::new())),
    ])])
}

/// The fields a partial `desen::Environment` record (05 §4) writes, as an
/// update over another environment: a missing or `none` field follows the
/// environment under it. The record fits the type (a cast made it so).
pub fn environment_update(env: &Value, under: &EnvironmentValues) -> EnvironmentUpdate {
    let field = |value: &Value, name: &str| -> Value {
        match value {
            Value::Record(r) => r.get(name).cloned().unwrap_or(Value::None),
            _ => Value::None,
        }
    };
    let number = |v: Value| match v {
        Value::Number(x) => Some(x),
        _ => None,
    };
    let boolean = |v: Value| match v {
        Value::Boolean(b) => Some(b),
        _ => None,
    };
    let symbol = |v: Value| match v {
        Value::Symbol(s) => Some(s),
        _ => None,
    };
    let mut out = EnvironmentUpdate::default();
    let viewport = field(env, "viewport");
    if let (Some(width), Some(height)) =
        (number(field(&viewport, "width")), number(field(&viewport, "height")))
    {
        let insets = field(&viewport, "safe-area");
        let safe_area = match insets {
            Value::Record(_) => Insets {
                top: number(field(&insets, "top")).unwrap_or(0.0),
                right: number(field(&insets, "right")).unwrap_or(0.0),
                bottom: number(field(&insets, "bottom")).unwrap_or(0.0),
                left: number(field(&insets, "left")).unwrap_or(0.0),
            },
            _ => under.viewport.safe_area,
        };
        out.viewport = Some(Viewport { width, height, safe_area });
    }
    out.density = number(field(env, "density"));
    out.pointer = symbol(field(env, "pointer")).and_then(|p| match &*p {
        "coarse" => Some(PointerKind::Coarse),
        "fine" => Some(PointerKind::Fine),
        "no-pointer" => Some(PointerKind::NoPointer),
        _ => None,
    });
    let input = field(env, "input");
    out.touch = boolean(field(&input, "touch"));
    out.hover = boolean(field(&input, "hover"));
    out.keyboard = boolean(field(&input, "keyboard"));
    out.modality = symbol(field(&input, "modality")).and_then(|m| match &*m {
        "pointer" => Some(Modality::Pointer),
        "touch" => Some(Modality::Touch),
        "keyboard" => Some(Modality::Keyboard),
        _ => None,
    });
    let platform = field(env, "platform");
    out.os = symbol(field(&platform, "os")).and_then(|os| match &*os {
        "macos" => Some(Os::Macos),
        "windows" => Some(Os::Windows),
        "linux" => Some(Os::Linux),
        "ios" => Some(Os::Ios),
        "android" => Some(Os::Android),
        "other" => Some(Os::Other),
        _ => None,
    });
    out.shell = symbol(field(&platform, "shell")).and_then(|s| match &*s {
        "web" => Some(ShellKind::Web),
        "native" => Some(ShellKind::Native),
        _ => None,
    });
    let preference = field(env, "preference");
    out.color_scheme = symbol(field(&preference, "color-scheme")).and_then(|c| match &*c {
        "light" => Some(ColorScheme::Light),
        "dark" => Some(ColorScheme::Dark),
        _ => None,
    });
    out.locale = symbol(field(&preference, "locale")).map(|l| l.to_string());
    out.direction = symbol(field(&preference, "direction")).and_then(|d| match &*d {
        "ltr" => Some(Direction::Ltr),
        "rtl" => Some(Direction::Rtl),
        _ => None,
    });
    out.time_zone = match field(&preference, "time-zone") {
        Value::Text(zone) => Some(zone.to_string()),
        _ => None,
    };
    out.reduced_motion = boolean(field(&preference, "reduced-motion"));
    out.reduced_transparency = boolean(field(&preference, "reduced-transparency"));
    out.contrast = symbol(field(&preference, "contrast")).and_then(|c| match &*c {
        "standard" => Some(Contrast::Standard),
        "more" => Some(Contrast::More),
        _ => None,
    });
    out.text_scale = number(field(&preference, "text-scale"));
    let window = field(env, "window");
    out.window_focused = boolean(field(&window, "focused"));
    out.fullscreen = boolean(field(&window, "fullscreen"));
    out
}

/// A `desen::Environment` record (05 §4) of the environment values.
pub fn environment_record(env: &EnvironmentValues) -> Value {
    let readouts = environment_readouts(env);
    let get =
        |path: &str| readouts.iter().find(|(p, _)| *p == path).map(|(_, v)| v.clone()).unwrap_or(Value::None);
    record(vec![
        (
            "viewport",
            record(vec![
                ("width", get("responsive.viewport.width")),
                ("height", get("responsive.viewport.height")),
                ("safe-area", get("responsive.viewport.safe-area")),
            ]),
        ),
        ("density", get("responsive.density")),
        ("pointer", get("responsive.pointer")),
        (
            "input",
            record(vec![
                ("touch", get("responsive.input.touch")),
                ("hover", get("responsive.input.hover")),
                ("keyboard", get("responsive.input.keyboard")),
                ("modality", get("responsive.input.modality")),
            ]),
        ),
        (
            "platform",
            record(vec![("os", get("responsive.platform.os")), ("shell", get("responsive.platform.shell"))]),
        ),
        (
            "preference",
            record(vec![
                ("color-scheme", get("responsive.preference.color-scheme")),
                ("locale", get("responsive.preference.locale")),
                ("direction", get("responsive.preference.direction")),
                ("time-zone", get("responsive.preference.time-zone")),
                ("reduced-motion", get("responsive.preference.reduced-motion")),
                ("reduced-transparency", get("responsive.preference.reduced-transparency")),
                ("contrast", get("responsive.preference.contrast")),
                ("text-scale", get("responsive.preference.text-scale")),
            ]),
        ),
        (
            "window",
            record(vec![
                ("focused", get("system.window.focused")),
                ("fullscreen", get("system.window.fullscreen")),
            ]),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_entries_carry_every_field() {
        let Value::List(entries) = schema_entries() else { panic!() };
        assert_eq!(entries.len(), schema::entries().len());
        let Value::Record(first) = &entries[0] else { panic!() };
        assert_eq!(first.len(), 32);
        assert_eq!(first.get("path"), Some(&Value::symbol("identity")));
        let key = schema::entries().iter().position(|e| e.path == "interaction.keyboard.key").unwrap();
        let Value::Record(key) = &entries[key] else { panic!() };
        assert_eq!(key.get("class"), Some(&Value::symbol("handler")));
        let Some(Value::List(arguments)) = key.get("arguments") else { panic!() };
        let Value::Record(phase) = arguments.last().unwrap() else { panic!() };
        assert_eq!(phase.get("default"), Some(&Value::symbol("press")));
        assert_eq!(phase.get("required"), Some(&Value::Boolean(false)));
        // Every written default reads back as a value.
        for entry in schema::entries() {
            if entry.default != "none" {
                assert!(
                    crate::syntax::parse_expr(entry.default).is_ok(),
                    "{}: {}",
                    entry.path,
                    entry.default
                );
            }
        }
    }

    #[test]
    fn default_environment_readouts() {
        let readouts = environment_readouts(&default_environment());
        assert!(readouts.contains(&("responsive.preference.direction", Value::symbol("ltr"))));
        assert!(readouts.contains(&("responsive.viewport.width", Value::Number(1280.0))));
        for (path, _) in &readouts {
            assert!(schema::readout(path).is_some(), "{path}");
        }
        let Value::Record(env) = environment_record(&default_environment()) else { panic!() };
        assert_eq!(env.len(), 7);
    }
}
