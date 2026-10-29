//! Global readouts (schema/00 §10.9): `data.schema.*` and
//! `data.package.files` as values, and the environment readouts
//! `responsive.*`, `system.window.*`, `system.permissions.*` and
//! `system.clipboard.formats` from the shell's environment values
//! (07 §11–§12, §17).

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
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

#[cfg(test)]
thread_local! {
    static CATALOG_WORK: std::cell::Cell<(usize, usize, usize)> = const { std::cell::Cell::new((0, 0, 0)) };
}

fn record_key(text: &str) -> Rc<str> {
    #[cfg(test)]
    CATALOG_WORK.with(|count| {
        let (parses, keys, lists) = count.get();
        count.set((parses, keys + 1, lists));
    });
    Rc::from(text)
}

fn catalogue_list(items: Vec<Value>) -> Value {
    #[cfg(test)]
    if items.is_empty() {
        CATALOG_WORK.with(|count| {
            let (parses, keys, lists) = count.get();
            count.set((parses, keys, lists + 1));
        });
    }
    Value::list(items)
}

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(k, v)| (record_key(k), v)).collect::<Record>())
}

fn opt_text(text: Option<&str>) -> Value {
    text.map_or(Value::None, Value::text)
}

/// A schema path as a value: a `path`, or a bare name for a one-segment
/// path (05 §5.4).
pub fn path_value(path: &str) -> Value {
    if path.contains('.') { Value::path(path) } else { Value::symbol(path) }
}

/// A schema default or argument default written as source text.
fn constant(text: &str) -> Value {
    #[cfg(test)]
    CATALOG_WORK.with(|count| {
        let (parses, keys, lists) = count.get();
        count.set((parses + 1, keys, lists));
    });
    crate::syntax::parse_expr(text).unwrap_or(Value::None)
}

/// Values repeated within one finite schema catalogue construction.
#[derive(Default)]
struct CatalogValues {
    keys: BTreeMap<&'static str, Rc<str>>,
    constants: BTreeMap<&'static str, Value>,
    symbols: BTreeMap<&'static str, Value>,
    empty: Option<Value>,
}

struct SchemaValues<'a>(Option<&'a mut CatalogValues>);

impl SchemaValues<'_> {
    fn record(&mut self, fields: Vec<(&'static str, Value)>) -> Value {
        let Some(catalogue) = self.0.as_mut() else { return record(fields) };
        Value::record(
            fields
                .into_iter()
                .map(|(key, value)| {
                    let key = catalogue.keys.entry(key).or_insert_with(|| record_key(key)).clone();
                    (key, value)
                })
                .collect(),
        )
    }

    fn constant(&mut self, text: &'static str) -> Value {
        match self.0.as_mut() {
            Some(catalogue) => catalogue.constants.entry(text).or_insert_with(|| constant(text)).clone(),
            None => constant(text),
        }
    }

    fn symbol(&mut self, text: &'static str) -> Value {
        match self.0.as_mut() {
            Some(catalogue) => catalogue.symbols.entry(text).or_insert_with(|| Value::symbol(text)).clone(),
            None => Value::symbol(text),
        }
    }

    fn list(&mut self, items: Vec<Value>) -> Value {
        if items.is_empty()
            && let Some(catalogue) = self.0.as_mut()
        {
            catalogue.empty.get_or_insert_with(|| catalogue_list(Vec::new())).clone()
        } else {
            catalogue_list(items)
        }
    }

    fn texts(&mut self, items: &[&str]) -> Value {
        self.list(items.iter().map(|text| Value::text(text)).collect())
    }
}

/// One `desen::SchemaEntry` record (schema/00 §2), fields in the type's order.
pub fn schema_entry(entry: &SchemaEntry) -> Value {
    schema_entry_with(entry, &mut SchemaValues(None))
}

fn schema_entry_with(entry: &SchemaEntry, values: &mut SchemaValues<'_>) -> Value {
    let arguments = entry
        .arguments
        .iter()
        .map(|a| {
            let fields = vec![
                ("name", Value::text(a.name)),
                ("type", Value::text(a.ty)),
                ("default", if a.required { Value::None } else { values.constant(a.default) }),
                ("required", Value::Boolean(a.required)),
            ];
            values.record(fields)
        })
        .collect();
    let alternatives = entry.alternatives.iter().map(|symbol| values.symbol(symbol)).collect();
    let fields = vec![
        ("path", path_value(entry.path)),
        ("class", values.symbol(entry.class.as_str())),
        ("type", opt_text(entry.ty)),
        ("default", values.constant(entry.default)),
        ("static", Value::Boolean(entry.is_static)),
        ("bind", values.symbol(entry.bind.as_str())),
        ("shorthand", opt_text(entry.shorthand)),
        ("covers", values.list(entry.covers.iter().map(|p| path_value(p)).collect())),
        ("composite", values.texts(entry.composite)),
        ("activators", values.list(entry.activators.iter().map(|p| path_value(p)).collect())),
        ("alternatives", values.list(alternatives)),
        ("runtime", values.symbol(entry.runtime.as_str())),
        ("animatable", Value::Boolean(entry.animatable)),
        ("frame", Value::Boolean(entry.frame)),
        ("layout", Value::Boolean(entry.layout)),
        ("range", opt_text(entry.range)),
        ("key", opt_text(entry.key)),
        ("arguments", values.list(arguments)),
        ("payload", opt_text(entry.payload)),
        ("bubbles", Value::Boolean(entry.bubbles)),
        ("builtins", values.texts(entry.builtins)),
        ("activation", values.symbol(entry.activation.as_str())),
        ("conventions", values.texts(entry.conventions)),
        ("gesture", Value::Boolean(entry.gesture)),
        ("permission", entry.permission.map_or(Value::None, |symbol| values.symbol(symbol))),
        ("env", Value::Boolean(entry.env)),
        ("syntax", opt_text(entry.syntax)),
        ("options", Value::text(entry.options)),
        ("tokens", Value::Boolean(entry.tokens)),
        ("since", Value::text(entry.since)),
        ("order", Value::Number(f64::from(entry.order))),
        ("meaning", Value::text(entry.meaning)),
    ];
    values.record(fields)
}

/// `data.schema.entries`: every entry in ontology order.
pub fn schema_entries() -> Value {
    SCHEMA_ENTRIES.with(|entries| entries.get_or_init(build_schema_entries).clone())
}

fn build_schema_entries() -> Value {
    let mut catalogue = CatalogValues::default();
    let mut values = SchemaValues(Some(&mut catalogue));
    Value::list(schema::entries().iter().map(|entry| schema_entry_with(entry, &mut values)).collect())
}

/// `data.schema.diagnostics`: the diagnostic registry (10 §6).
pub fn schema_diagnostics() -> Value {
    SCHEMA_DIAGNOSTICS.with(|codes| codes.get_or_init(build_schema_diagnostics).clone())
}

fn build_schema_diagnostics() -> Value {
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

thread_local! {
    static SCHEMA_ENTRIES: OnceCell<Value> = const { OnceCell::new() };
    static SCHEMA_DIAGNOSTICS: OnceCell<Value> = const { OnceCell::new() };
    static READOUT_DEFAULTS: RefCell<BTreeMap<&'static str, Value>> = const { RefCell::new(BTreeMap::new()) };
}

/// Fixed engine schema values, shared without sharing their reactive cells.
pub(crate) fn readout_default(path: &str) -> Value {
    let Some(entry) = schema::readout(path) else { return Value::None };
    READOUT_DEFAULTS.with(|defaults| {
        defaults.borrow_mut().entry(entry.path).or_insert_with(|| constant(entry.default)).clone()
    })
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
    if let PackageFiles::Contents(contents) = files {
        *files = PackageFiles::Value(files_value(contents));
    }
    match files {
        PackageFiles::Value(value) => value.clone(),
        _ => Value::record(Record::new()),
    }
}

/// Exact host environment snapshot used when an embedded box changes.
/// This does not derive fields from a second default environment.
pub(crate) fn full_environment_update(env: &EnvironmentValues) -> EnvironmentUpdate {
    macro_rules! fields { ($($field:ident),*) => { EnvironmentUpdate { $($field: Some(env.$field.clone()),)* } }; }
    fields!(
        viewport,
        density,
        pointer,
        touch,
        hover,
        keyboard,
        modality,
        os,
        shell,
        color_scheme,
        locale,
        direction,
        time_zone,
        reduced_motion,
        reduced_transparency,
        contrast,
        text_scale,
        window_focused,
        fullscreen,
        multi_click,
        key_repeat,
        caret_blink,
        scroll_line,
        suspended,
        clipboard_formats,
        permissions
    )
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

/// The fields a partial `desen::Environment` record (05 §4) writes, as an
/// update over another environment: a missing or `none` field follows the
/// environment under it. A viewport is given for a box, which has no
/// safe-area of its own: its insets are 0 unless the record gives them
/// (08 §9.1 item 3). The record fits the type (a cast made it so).
pub fn environment_update(env: &Value) -> EnvironmentUpdate {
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
            _ => Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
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

/// Whether an environment readout of a drawing comes from the engine's
/// environment under `update` rather than from `update` itself: every
/// environment readout (`environment_readouts`) whose field the update
/// does not give.
pub fn from_engine(path: &str, update: &EnvironmentUpdate) -> bool {
    let given = match path {
        "responsive.viewport.width"
        | "responsive.viewport.height"
        | "responsive.viewport.safe-area"
        | "responsive.orientation" => update.viewport.is_some(),
        "responsive.density" => update.density.is_some(),
        "responsive.pointer" => update.pointer.is_some(),
        "responsive.input.touch" => update.touch.is_some(),
        "responsive.input.hover" => update.hover.is_some(),
        "responsive.input.keyboard" => update.keyboard.is_some(),
        "responsive.input.modality" => update.modality.is_some(),
        "responsive.platform.os" => update.os.is_some(),
        "responsive.platform.shell" => update.shell.is_some(),
        "responsive.preference.color-scheme" => update.color_scheme.is_some(),
        "responsive.preference.locale" => update.locale.is_some(),
        "responsive.preference.direction" => update.direction.is_some(),
        "responsive.preference.time-zone" => update.time_zone.is_some(),
        "responsive.preference.reduced-motion" => update.reduced_motion.is_some(),
        "responsive.preference.reduced-transparency" => update.reduced_transparency.is_some(),
        "responsive.preference.contrast" => update.contrast.is_some(),
        "responsive.preference.text-scale" => update.text_scale.is_some(),
        "system.window.focused" => update.window_focused.is_some(),
        "system.window.fullscreen" => update.fullscreen.is_some(),
        // `desen::Environment` has no field for these.
        "system.permissions.camera"
        | "system.permissions.microphone"
        | "system.permissions.notifications"
        | "system.clipboard.formats" => false,
        // Not an environment readout.
        _ => return false,
    };
    !given
}

#[cfg(test)]
mod tests {
    use super::*;

    fn original_record(fields: Vec<(&str, Value)>) -> Value {
        Value::record(fields.into_iter().map(|(key, value)| (Rc::from(key), value)).collect())
    }

    fn original_texts(items: &[&str]) -> Value {
        Value::list(items.iter().map(|text| Value::text(text)).collect())
    }

    fn original_schema_entry(entry: &SchemaEntry) -> Value {
        let arguments = entry
            .arguments
            .iter()
            .map(|a| {
                original_record(vec![
                    ("name", Value::text(a.name)),
                    ("type", Value::text(a.ty)),
                    (
                        "default",
                        if a.required {
                            Value::None
                        } else {
                            crate::syntax::parse_expr(a.default).unwrap_or(Value::None)
                        },
                    ),
                    ("required", Value::Boolean(a.required)),
                ])
            })
            .collect();
        original_record(vec![
            ("path", path_value(entry.path)),
            ("class", Value::symbol(entry.class.as_str())),
            ("type", opt_text(entry.ty)),
            ("default", crate::syntax::parse_expr(entry.default).unwrap_or(Value::None)),
            ("static", Value::Boolean(entry.is_static)),
            ("bind", Value::symbol(entry.bind.as_str())),
            ("shorthand", opt_text(entry.shorthand)),
            ("covers", Value::list(entry.covers.iter().map(|p| path_value(p)).collect())),
            ("composite", original_texts(entry.composite)),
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
            ("builtins", original_texts(entry.builtins)),
            ("activation", Value::symbol(entry.activation.as_str())),
            ("conventions", original_texts(entry.conventions)),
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

    #[test]
    fn schema_catalogue_shares_finite_construction_values() {
        const FIELDS: [&str; 32] = [
            "path",
            "class",
            "type",
            "default",
            "static",
            "bind",
            "shorthand",
            "covers",
            "composite",
            "activators",
            "alternatives",
            "runtime",
            "animatable",
            "frame",
            "layout",
            "range",
            "key",
            "arguments",
            "payload",
            "bubbles",
            "builtins",
            "activation",
            "conventions",
            "gesture",
            "permission",
            "env",
            "syntax",
            "options",
            "tokens",
            "since",
            "order",
            "meaning",
        ];
        let mut defaults = std::collections::BTreeSet::new();
        for entry in schema::entries() {
            defaults.insert(entry.default);
            defaults.extend(entry.arguments.iter().filter(|a| !a.required).map(|a| a.default));
        }
        CATALOG_WORK.with(|count| count.set((0, 0, 0)));
        // This is a fresh construction even when another test initialized
        // the thread's public catalogue already.
        let Value::List(actual) = build_schema_entries() else { panic!("schema list") };
        let work = CATALOG_WORK.with(|count| count.replace((0, 0, 0)));
        assert_eq!(actual.len(), schema::entries().len());
        let mut keys = std::collections::BTreeSet::new();
        for (entry, actual) in schema::entries().iter().zip(actual.iter()) {
            let reference = original_schema_entry(entry);
            assert_eq!(*actual, reference, "{}", entry.path);
            assert_eq!(schema_entry(entry), reference, "public entry {}", entry.path);
            let Value::Record(record) = actual else { panic!("schema entry") };
            assert_eq!(record.iter().map(|(key, _)| &**key).collect::<Vec<_>>(), FIELDS);
            keys.extend(FIELDS);
            for ((_, actual), (_, expected)) in record.iter().zip(match &reference {
                Value::Record(record) => record.iter(),
                _ => panic!("reference record"),
            }) {
                assert_eq!(std::mem::discriminant(actual), std::mem::discriminant(expected));
            }
            let Some(Value::List(arguments)) = record.get("arguments") else { panic!("arguments") };
            assert_eq!(arguments.len(), entry.arguments.len());
            for (argument, source) in arguments.iter().zip(entry.arguments) {
                let Value::Record(argument) = argument else { panic!("argument") };
                let fields = ["name", "type", "default", "required"];
                assert_eq!(argument.iter().map(|(key, _)| &**key).collect::<Vec<_>>(), fields);
                keys.extend(fields);
                assert_eq!(argument.get("required"), Some(&Value::Boolean(source.required)));
            }
        }
        // No value/order oracle depends on these bounds. The counters
        // record real parser calls, key Rc creation and empty-list creation.
        assert_eq!(work.0, defaults.len(), "schema default parser calls: {work:?}");
        assert_eq!(work.1, keys.len(), "schema field key allocations: {work:?}");
        assert_eq!(work.2, 1, "schema empty metadata list allocations: {work:?}");
    }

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

    /// Every environment readout comes from the engine under an empty
    /// update, and every one a `desen::Environment` field gives comes from
    /// an update that gives every field.
    #[test]
    fn from_engine_knows_every_environment_readout() {
        let env = default_environment();
        let full = EnvironmentUpdate {
            viewport: Some(env.viewport),
            density: Some(env.density),
            pointer: Some(env.pointer),
            touch: Some(env.touch),
            hover: Some(env.hover),
            keyboard: Some(env.keyboard),
            modality: Some(env.modality),
            os: Some(env.os),
            shell: Some(env.shell),
            color_scheme: Some(env.color_scheme),
            locale: Some(env.locale.clone()),
            direction: Some(env.direction),
            time_zone: Some(env.time_zone.clone()),
            reduced_motion: Some(env.reduced_motion),
            reduced_transparency: Some(env.reduced_transparency),
            contrast: Some(env.contrast),
            text_scale: Some(env.text_scale),
            window_focused: Some(env.window_focused),
            fullscreen: Some(env.fullscreen),
            ..EnvironmentUpdate::default()
        };
        for (path, _) in environment_readouts(&env) {
            assert!(from_engine(path, &EnvironmentUpdate::default()), "{path}");
            let field = path.starts_with("responsive.") || path.starts_with("system.window.");
            assert_eq!(from_engine(path, &full), !field, "{path}");
        }
        assert!(!from_engine("navigation.history", &EnvironmentUpdate::default()));
    }

    #[test]
    fn default_environment_readouts() {
        let readouts = environment_readouts(&default_environment());
        assert!(readouts.contains(&("responsive.preference.direction", Value::symbol("ltr"))));
        assert!(readouts.contains(&("responsive.viewport.width", Value::Number(1280.0))));
        for (path, _) in &readouts {
            assert!(schema::readout(path).is_some(), "{path}");
        }
    }
}
