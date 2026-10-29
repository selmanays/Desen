//! The package SVG subset: one immutable document for native paint and fit.
use super::vectors::{Geometry, Vector};
use super::{IDENTITY, Matrix, Paint, Point64, Rect64};
use crate::base::memory::{Allocation, Memory};
use crate::value::FileRef;
use desen_frame::{FillRule, LineCap, LineJoin, Rgba8};
use std::collections::BTreeMap;
use std::rc::Rc;

const NAMESPACE: &str = "http://www.w3.org/2000/svg";
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Ink {
    None,
    Current,
    Color(Rgba8),
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Style {
    pub fill: Ink,
    pub fill_alpha: f64,
    pub stroke: Ink,
    pub stroke_alpha: f64,
    pub width: f64,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter: f64,
    pub dash: Rc<[f64]>,
    pub offset: f64,
    pub winding: FillRule,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            fill: Ink::Color(Rgba8::new(0, 0, 0, 255)),
            fill_alpha: 1.0,
            stroke: Ink::None,
            stroke_alpha: 1.0,
            width: 1.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter: 4.0,
            dash: Rc::from([]),
            offset: 0.0,
            winding: FillRule::NonZero,
        }
    }
}
#[derive(Debug)]
pub(crate) struct Element {
    pub depth: usize,
    pub matrix: Matrix,
    pub opacity: f64,
    pub clip: Option<Rect64>,
    pub geometry: Option<Rc<Geometry>>,
    pub style: Style,
}
#[derive(Debug)]
pub struct Document {
    pub(crate) source: FileRef,
    pub(crate) view_box: Rect64,
    pub(crate) elements: Vec<Element>,
    _allocation: Allocation,
}
#[derive(Debug, Clone)]
pub(crate) struct SourcePaint {
    pub document: Rc<Document>,
    pub content: Rect64,
    pub current: Paint,
    pub stroke_width: Option<f64>,
}
impl PartialEq for SourcePaint {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.document, &other.document)
            && self.content == other.content
            && self.current == other.current
            && self.stroke_width == other.stroke_width
    }
}
impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        FileRef::ptr_eq(&self.source, &other.source)
    }
}
impl SourcePaint {
    pub(crate) fn matrix(&self) -> Matrix {
        let v = self.document.view_box;
        let scale = (self.content.width / v.width).min(self.content.height / v.height);
        [
            scale,
            0.0,
            self.content.x + (self.content.width - v.width * scale) / 2.0 - v.x * scale,
            0.0,
            scale,
            self.content.y + (self.content.height - v.height * scale) / 2.0 - v.y * scale,
            0.0,
            0.0,
            1.0,
        ]
    }
    pub(crate) fn path(&self, e: &Element) -> Option<Vector> {
        let geometry = e.geometry.clone()?;
        let bounds = geometry.bounds.unwrap_or_default();
        let ink = |ink: Ink, alpha: f64| match ink {
            Ink::None => None,
            Ink::Color(mut color) => {
                color.a = (f64::from(color.a) * alpha).round() as u8;
                Some(Paint::Solid(color))
            }
            Ink::Current => Some(alpha_paint(
                offset_paint(
                    self.current.clone(),
                    Point64::new(self.document.view_box.x - bounds.x, self.document.view_box.y - bounds.y),
                ),
                alpha,
            )),
        };
        Some(Vector {
            geometry,
            origin: Point64::default(),
            fill: ink(e.style.fill, e.style.fill_alpha),
            stroke: ink(e.style.stroke, e.style.stroke_alpha).and_then(|paint| {
                let width = self.stroke_width.unwrap_or(e.style.width);
                (width > 0.0).then(|| super::vectors::Stroke {
                    paint,
                    width,
                    cap: e.style.cap,
                    join: e.style.join,
                    dash: e.style.dash.to_vec(),
                    miter: e.style.miter,
                    offset: e.style.offset,
                })
            }),
            winding: e.style.winding,
        })
    }
    #[cfg(test)]
    pub(crate) fn heap_bytes(&self) -> usize {
        match &self.current {
            Paint::Solid(_) => 0,
            Paint::Gradient(g) => {
                std::mem::size_of_val(&**g) + g.stops.capacity() * std::mem::size_of::<super::GradientStop>()
            }
        }
        // Document/geometry allocations are owned once by the source Catalog Memory ledger.
    }
}
fn offset_paint(mut paint: Paint, by: Point64) -> Paint {
    if let Paint::Gradient(g) = &mut paint {
        match &mut g.kind {
            super::GradientKind::Linear { from, to } => {
                *from = from.offset(by);
                *to = to.offset(by);
            }
            super::GradientKind::Radial { center, .. } | super::GradientKind::Angular { center, .. } => {
                *center = center.offset(by)
            }
        }
    }
    paint
}
fn alpha_paint(mut paint: Paint, alpha: f64) -> Paint {
    let apply = |c: &mut Rgba8| c.a = (f64::from(c.a) * alpha).round() as u8;
    match &mut paint {
        Paint::Solid(c) => apply(c),
        Paint::Gradient(g) => {
            for s in &mut g.stops {
                apply(&mut s.color)
            }
        }
    }
    paint
}
fn fail(what: &str) -> String {
    format!("SVG {what}; flatten or convert this construct in the exporting tool")
}
fn xml_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}
fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r') || (c >= '\u{20}' && c != '\u{fffe}' && c != '\u{ffff}')
}
fn entities(raw: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let end = rest.find(';').ok_or_else(|| fail("unterminated entity"))?;
        let entity = &rest[..end];
        let value = match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let (digits, radix) = if let Some(s) = entity.strip_prefix("#x") {
                    (s, 16)
                } else if let Some(s) = entity.strip_prefix('#') {
                    (s, 10)
                } else {
                    return Err(fail("entity declaration/reference"));
                };
                u32::from_str_radix(digits, radix)
                    .ok()
                    .and_then(char::from_u32)
                    .filter(|c| xml_char(*c))
                    .ok_or_else(|| fail("invalid character reference"))?
            }
        };
        out.push(value);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    if !out.chars().all(xml_char) {
        return Err(fail("invalid XML character"));
    }
    Ok(out)
}
struct Tag {
    name: String,
    attrs: BTreeMap<String, String>,
    close: bool,
    empty: bool,
}
fn tag(raw: &str) -> Result<Tag, String> {
    let mut s = raw.trim_matches(xml_space);
    let close = s.starts_with('/');
    if close {
        s = s[1..].trim_start_matches(xml_space)
    }
    let empty = s.ends_with('/');
    if empty {
        s = s[..s.len() - 1].trim_end_matches(xml_space)
    }
    let at = s.find(xml_space).unwrap_or(s.len());
    let name = s[..at].to_owned();
    s = &s[at..];
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_:-.".contains(&b)) {
        return Err(fail("element name"));
    }
    let mut attrs = BTreeMap::new();
    while !s.trim_start_matches(xml_space).is_empty() {
        s = s.trim_start_matches(xml_space);
        let eq = s.find('=').ok_or_else(|| fail("attribute assignment"))?;
        let key = s[..eq].trim_matches(xml_space);
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b"_:-.".contains(&b)) {
            return Err(fail("attribute name"));
        }
        s = s[eq + 1..].trim_start_matches(xml_space);
        let quote = s
            .as_bytes()
            .first()
            .copied()
            .filter(|b| matches!(b, b'\'' | b'"'))
            .ok_or_else(|| fail("quoted attribute"))?;
        s = &s[1..];
        let end = s.find(char::from(quote)).ok_or_else(|| fail("attribute quote"))?;
        if s[..end].contains('<') {
            return Err(fail("unescaped attribute character"));
        }
        if attrs.insert(key.to_owned(), entities(&s[..end])?).is_some() {
            return Err(fail("duplicate attribute"));
        }
        s = &s[end + 1..];
        if !s.is_empty() && !s.starts_with(xml_space) {
            return Err(fail("attribute separator"));
        }
    }
    if close && (!attrs.is_empty() || empty) {
        return Err(fail("closing element"));
    }
    Ok(Tag { name, attrs, close, empty })
}
fn scalar(s: &str) -> Result<f64, String> {
    s.trim().parse::<f64>().ok().filter(|n| n.is_finite()).ok_or_else(|| fail("non-finite or invalid number"))
}
fn length(s: &str) -> Result<f64, String> {
    scalar(s.trim().strip_suffix("px").unwrap_or(s.trim()))
}
fn numbers(s: &str) -> Result<Vec<f64>, String> {
    number_list(s, false)
}
fn number_list(s: &str, px: bool) -> Result<Vec<f64>, String> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        while bytes.get(i).is_some_and(|b| b.is_ascii_whitespace() || *b == b',') {
            i += 1
        }
        if i == bytes.len() {
            break;
        }
        let start = i;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            i += 1
        }
        let mut digits = 0;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
            digits += 1
        }
        if bytes.get(i) == Some(&b'.') {
            i += 1;
            while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
                digits += 1
            }
        }
        if digits == 0 {
            return Err(fail("numeric list"));
        }
        if matches!(bytes.get(i), Some(b'e' | b'E')) {
            i += 1;
            if matches!(bytes.get(i), Some(b'+' | b'-')) {
                i += 1
            }
            let first = i;
            while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1
            }
            if i == first {
                return Err(fail("numeric exponent"));
            }
        }
        out.push(scalar(&s[start..i])?);
        if px && s[i..].starts_with("px") {
            i += 2;
        }
        if bytes
            .get(i)
            .is_some_and(|b| !b.is_ascii_whitespace() && *b != b',' && *b != b'+' && *b != b'-' && *b != b'.')
        {
            return Err(fail("numeric separator"));
        }
    }
    Ok(out)
}
fn color(s: &str) -> Result<Ink, String> {
    match s.trim() {
        "none" => return Ok(Ink::None),
        "currentColor" => return Ok(Ink::Current),
        _ => {}
    }
    let s = s.trim().strip_prefix('#').ok_or_else(|| fail("paint"))?;
    if ![3, 4, 6, 8].contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(fail("hex paint"));
    }
    let number = u32::from_str_radix(s, 16).map_err(|_| fail("hex paint"))?;
    let c = match s.len() {
        3 => Rgba8::new(
            ((number >> 8) & 15) as u8 * 17,
            ((number >> 4) & 15) as u8 * 17,
            (number & 15) as u8 * 17,
            255,
        ),
        4 => Rgba8::new(
            ((number >> 12) & 15) as u8 * 17,
            ((number >> 8) & 15) as u8 * 17,
            ((number >> 4) & 15) as u8 * 17,
            (number & 15) as u8 * 17,
        ),
        6 => Rgba8::new((number >> 16) as u8, (number >> 8) as u8, number as u8, 255),
        _ => Rgba8::new((number >> 24) as u8, (number >> 16) as u8, (number >> 8) as u8, number as u8),
    };
    Ok(Ink::Color(c))
}
fn transform(mut s: &str) -> Result<Matrix, String> {
    let mut matrix = IDENTITY;
    while !s.trim().is_empty() {
        s = s.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
        if s.is_empty() {
            break;
        }
        let open = s.find('(').ok_or_else(|| fail("transform function"))?;
        let name = s[..open].trim();
        let end = s[open + 1..].find(')').ok_or_else(|| fail("transform closing parenthesis"))? + open + 1;
        let v = numbers(&s[open + 1..end])?;
        let next = match (name, v.as_slice()) {
            ("matrix", [a, b, c, d, e, f]) => [*a, *c, *e, *b, *d, *f, 0.0, 0.0, 1.0],
            ("translate", [x]) => [1.0, 0.0, *x, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            ("translate", [x, y]) => [1.0, 0.0, *x, 0.0, 1.0, *y, 0.0, 0.0, 1.0],
            ("scale", [x]) => [*x, 0.0, 0.0, 0.0, *x, 0.0, 0.0, 0.0, 1.0],
            ("scale", [x, y]) => [*x, 0.0, 0.0, 0.0, *y, 0.0, 0.0, 0.0, 1.0],
            ("rotate", [a]) | ("rotate", [a, _, _]) => {
                let (sin, cos) = a.to_radians().sin_cos();
                let (x, y) = if v.len() == 3 { (v[1], v[2]) } else { (0.0, 0.0) };
                [cos, -sin, x - cos * x + sin * y, sin, cos, y - sin * x - cos * y, 0.0, 0.0, 1.0]
            }
            ("skewX", [a]) => [1.0, a.to_radians().tan(), 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            ("skewY", [a]) => [1.0, 0.0, 0.0, a.to_radians().tan(), 1.0, 0.0, 0.0, 0.0, 1.0],
            _ => return Err(fail("transform arity/name")),
        };
        matrix = super::geom::multiply(&matrix, &next);
        if !matrix.iter().all(|n| n.is_finite()) {
            return Err(fail("transform overflow"));
        }
        s = &s[end + 1..];
    }
    Ok(matrix)
}
fn presentation(attrs: &BTreeMap<String, String>, mut style: Style) -> Result<Style, String> {
    for (k, v) in attrs {
        match k.as_str() {
            "fill" => style.fill = color(v)?,
            "stroke" => style.stroke = color(v)?,
            "fill-opacity" => style.fill_alpha = scalar(v)?.clamp(0.0, 1.0),
            "stroke-opacity" => style.stroke_alpha = scalar(v)?.clamp(0.0, 1.0),
            "stroke-width" => {
                style.width = length(v)?;
                if style.width < 0.0 {
                    return Err(fail("negative stroke width"));
                }
            }
            "stroke-linecap" => {
                style.cap = match v.as_str() {
                    "butt" => LineCap::Butt,
                    "round" => LineCap::Round,
                    "square" => LineCap::Square,
                    _ => return Err(fail("stroke-linecap")),
                }
            }
            "stroke-linejoin" => {
                style.join = match v.as_str() {
                    "miter" => LineJoin::Miter,
                    "round" => LineJoin::Round,
                    "bevel" => LineJoin::Bevel,
                    _ => return Err(fail("stroke-linejoin")),
                }
            }
            "stroke-miterlimit" => {
                style.miter = scalar(v)?;
                if style.miter < 1.0 {
                    return Err(fail("stroke-miterlimit"));
                }
            }
            "stroke-dasharray" => {
                style.dash = Rc::from(if v == "none" { Vec::new() } else { number_list(v, true)? });
                if style.dash.iter().any(|v| *v < 0.0) {
                    return Err(fail("negative stroke dash"));
                }
            }
            "stroke-dashoffset" => style.offset = length(v)?,
            "fill-rule" => {
                style.winding = match v.as_str() {
                    "nonzero" => FillRule::NonZero,
                    "evenodd" => FillRule::EvenOdd,
                    _ => return Err(fail("fill-rule")),
                }
            }
            _ => {}
        }
    }
    Ok(style)
}
fn geometry(name: &str, a: &BTreeMap<String, String>) -> Result<Option<Rc<Geometry>>, String> {
    let number = |key: &str, default: f64| a.get(key).map_or(Ok(default), |s| length(s));
    let nonnegative = |key: &str, default: f64| {
        let n = number(key, default)?;
        if n < 0.0 { Err(fail("negative geometry size")) } else { Ok(n) }
    };
    let path = match name {
        "svg" | "g" => return Ok(None),
        "path" => a.get("d").cloned().unwrap_or_default(),
        "rect" => {
            let (x, y, w, h) = (
                number("x", 0.0)?,
                number("y", 0.0)?,
                nonnegative("width", 0.0)?,
                nonnegative("height", 0.0)?,
            );
            if w == 0.0 || h == 0.0 {
                return Ok(None);
            }
            let raw_rx = nonnegative("rx", if a.contains_key("ry") { nonnegative("ry", 0.0)? } else { 0.0 })?;
            let raw_ry = nonnegative("ry", raw_rx)?;
            let rx = raw_rx.min(w / 2.0);
            let ry = raw_ry.min(h / 2.0);
            if rx == 0.0 || ry == 0.0 {
                format!("M{x} {y}h{w}v{h}h{}Z", -w)
            } else {
                format!(
                    "M{} {y}H{}A{rx} {ry} 0 0 1 {} {}V{}A{rx} {ry} 0 0 1 {} {}H{}A{rx} {ry} 0 0 1 {x} {}V{}A{rx} {ry} 0 0 1 {} {y}Z",
                    x + rx,
                    x + w - rx,
                    x + w,
                    y + ry,
                    y + h - ry,
                    x + w - rx,
                    y + h,
                    x + rx,
                    y + h - ry,
                    y + ry,
                    x + rx
                )
            }
        }
        "circle" | "ellipse" => {
            let (cx, cy) = (number("cx", 0.0)?, number("cy", 0.0)?);
            let (rx, ry) = if name == "circle" {
                let r = nonnegative("r", 0.0)?;
                (r, r)
            } else {
                (nonnegative("rx", 0.0)?, nonnegative("ry", 0.0)?)
            };
            if rx == 0.0 || ry == 0.0 {
                return Ok(None);
            }
            format!("M{} {cy}A{rx} {ry} 0 1 0 {} {cy}A{rx} {ry} 0 1 0 {} {cy}Z", cx + rx, cx - rx, cx + rx)
        }
        "line" => format!(
            "M{} {}L{} {}",
            number("x1", 0.0)?,
            number("y1", 0.0)?,
            number("x2", 0.0)?,
            number("y2", 0.0)?
        ),
        "polyline" | "polygon" => {
            let v = numbers(a.get("points").map_or("", String::as_str))?;
            if v.len() % 2 != 0 {
                return Err(fail("odd points list"));
            }
            if v.is_empty() {
                return Ok(None);
            }
            let mut s = format!("M{} {}", v[0], v[1]);
            for p in v[2..].chunks_exact(2) {
                s.push_str(&format!("L{} {}", p[0], p[1]));
            }
            if name == "polygon" {
                s.push('Z')
            }
            s
        }
        _ => return Err(fail("unsupported element")),
    };
    if path.is_empty() {
        return Ok(None);
    }
    let shape = Geometry::read(Rc::from(path), None);
    if !shape.valid {
        return Err(fail("invalid path data"));
    }
    Ok(Some(shape))
}
fn permitted(name: &str, key: &str, root: bool) -> bool {
    if matches!(
        key,
        "fill"
            | "fill-opacity"
            | "fill-rule"
            | "stroke"
            | "stroke-width"
            | "stroke-opacity"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "stroke-miterlimit"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "opacity"
            | "transform"
            | "id"
    ) {
        return true;
    }
    if key == "xmlns" || key.starts_with("xmlns:") {
        return true;
    }
    match name {
        "svg" => (root && key == "viewBox") || matches!(key, "x" | "y" | "width" | "height"),
        "g" => false,
        "path" => key == "d",
        "rect" => matches!(key, "x" | "y" | "width" | "height" | "rx" | "ry"),
        "circle" => matches!(key, "cx" | "cy" | "r"),
        "ellipse" => matches!(key, "cx" | "cy" | "rx" | "ry"),
        "line" => matches!(key, "x1" | "y1" | "x2" | "y2"),
        "polyline" | "polygon" => key == "points",
        _ => false,
    }
}
impl Document {
    pub(crate) fn read(source: FileRef, memory: &Memory) -> Result<Rc<Self>, String> {
        let bytes = source.bytes().ok_or_else(|| fail("missing source bytes"))?;
        let mut xml = std::str::from_utf8(bytes)
            .map_err(|_| fail("non-UTF8 source"))?
            .strip_prefix('\u{feff}')
            .unwrap_or(std::str::from_utf8(bytes).map_err(|_| fail("non-UTF8 source"))?);
        if !xml.chars().all(xml_char) {
            return Err(fail("invalid XML character"));
        }
        let mut declaration_allowed = true;
        let mut stack = Vec::<(String, Style, BTreeMap<String, String>, Rect64)>::new();
        let mut elements = Vec::new();
        let mut view_box = None;
        let mut root_closed = false;
        let mut path_bytes = 0usize;
        while !xml.is_empty() {
            let open = xml.find('<').unwrap_or(xml.len());
            if !xml[..open].chars().all(xml_space) {
                return Err(fail("text content"));
            }
            xml = &xml[open..];
            if xml.is_empty() {
                break;
            }
            if xml.starts_with("<!--") {
                declaration_allowed = false;
                let end = xml.find("-->").ok_or_else(|| fail("unterminated comment"))?;
                if xml[4..end].contains("--") {
                    return Err(fail("invalid comment"));
                }
                xml = &xml[end + 3..];
                continue;
            }
            if xml.starts_with("<?xml ") && declaration_allowed && elements.is_empty() && stack.is_empty() {
                let end = xml.find("?>").ok_or_else(|| fail("XML declaration"))?;
                let declaration = tag(&xml[2..end])?;
                if declaration.attrs.get("version").is_none_or(|v| v != "1.0")
                    || declaration
                        .attrs
                        .keys()
                        .any(|k| !matches!(k.as_str(), "version" | "encoding" | "standalone"))
                    || declaration.attrs.get("encoding").is_some_and(|e| !e.eq_ignore_ascii_case("UTF-8"))
                    || declaration
                        .attrs
                        .get("standalone")
                        .is_some_and(|e| !matches!(e.as_str(), "yes" | "no"))
                {
                    return Err(fail("XML declaration"));
                }
                declaration_allowed = false;
                xml = &xml[end + 2..];
                continue;
            }
            declaration_allowed = false;
            if xml.starts_with("<!") || xml.starts_with("<?") {
                return Err(fail("DOCTYPE, CDATA, or processing instruction"));
            }
            let mut quote = None;
            let mut end = None;
            for (i, b) in xml.as_bytes().iter().copied().enumerate().skip(1) {
                match (quote, b) {
                    (Some(q), b) if q == b => quote = None,
                    (None, b'\'' | b'"') => quote = Some(b),
                    (None, b'>') => {
                        end = Some(i);
                        break;
                    }
                    _ => {}
                }
            }
            let end = end.ok_or_else(|| fail("unterminated element"))?;
            let t = tag(&xml[1..end])?;
            xml = &xml[end + 1..];
            if t.close {
                let Some((name, _, _, _)) = stack.pop() else {
                    return Err(fail("unmatched closing element"));
                };
                if name != t.name {
                    return Err(fail("mismatched closing element"));
                }
                if stack.is_empty() {
                    root_closed = true
                }
                continue;
            }
            if root_closed {
                return Err(fail("multiple roots"));
            }
            if elements.len() >= 10_000 || stack.len() >= 32 {
                return Err(fail("element or depth limit"));
            }
            let root = elements.is_empty();
            let mut ns = stack.last().map_or_else(BTreeMap::new, |(_, _, ns, _)| ns.clone());
            for (k, v) in &t.attrs {
                if k == "xmlns" || k.starts_with("xmlns:") {
                    if v != NAMESPACE {
                        return Err(fail("foreign namespace"));
                    }
                    let prefix = k.strip_prefix("xmlns:").unwrap_or("");
                    if !prefix.is_empty()
                        && (matches!(prefix, "xml" | "xmlns")
                            || !prefix.as_bytes()[0].is_ascii_alphabetic() && prefix.as_bytes()[0] != b'_'
                            || !prefix.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)))
                    {
                        return Err(fail("namespace prefix"));
                    }
                    ns.insert(prefix.to_owned(), v.clone());
                }
            }
            let (prefix, name) = t.name.split_once(':').unwrap_or(("", t.name.as_str()));
            if ns.get(prefix).is_none_or(|s| s != NAMESPACE) {
                return Err(fail("SVG namespace"));
            }
            if root && name != "svg" {
                return Err(fail("root must be svg"));
            }
            if !matches!(
                name,
                "svg" | "g" | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
            ) {
                return Err(fail(&format!("element {name}")));
            }
            if !root && stack.last().is_none() {
                return Err(fail("multiple roots"));
            }
            if !root
                && stack
                    .last()
                    .is_some_and(|(name, _, _, _)| !matches!(name.rsplit(':').next(), Some("svg" | "g")))
            {
                return Err(fail("shape children"));
            }
            for (k, v) in &t.attrs {
                if !permitted(name, k, root) {
                    return Err(fail(&format!("attribute {k} on {name}")));
                }
                if k == "d" {
                    path_bytes = path_bytes.checked_add(v.len()).ok_or_else(|| fail("path limit"))?;
                    if path_bytes > 1024 * 1024 {
                        return Err(fail("path data limit"));
                    }
                }
            }
            if root {
                let v = numbers(t.attrs.get("viewBox").ok_or_else(|| fail("required viewBox"))?)?;
                if v.len() != 4 || v[2] <= 0.0 || v[3] <= 0.0 {
                    return Err(fail("positive viewBox"));
                }
                view_box = Some(Rect64::new(v[0], v[1], v[2], v[3]));
                for k in ["width", "height"] {
                    if let Some(v) = t.attrs.get(k)
                        && length(v)? < 0.0
                    {
                        return Err(fail("root size"));
                    }
                }
            }
            let style =
                presentation(&t.attrs, stack.last().map_or_else(Style::default, |(_, s, _, _)| s.clone()))?;
            let mut matrix = t.attrs.get("transform").map_or(Ok(IDENTITY), |s| transform(s))?;
            let mut viewport = stack.last().map_or_else(|| view_box.unwrap_or_default(), |(_, _, _, v)| *v);
            let clip = if name == "svg" && !root {
                let value = |key: &str, default: f64| t.attrs.get(key).map_or(Ok(default), |v| length(v));
                let x = value("x", 0.0)?;
                let y = value("y", 0.0)?;
                let width = value("width", viewport.width)?;
                let height = value("height", viewport.height)?;
                if width < 0.0 || height < 0.0 {
                    return Err(fail("negative nested viewport"));
                }
                viewport = Rect64::new(0.0, 0.0, width, height);
                matrix = super::geom::multiply(&matrix, &super::geom::translation(Point64::new(x, y)));
                Some(viewport)
            } else {
                None
            };
            let opacity = t.attrs.get("opacity").map_or(Ok(1.0), |s| scalar(s))?.clamp(0.0, 1.0);
            let geometry = geometry(name, &t.attrs)?;
            elements.push(Element {
                depth: stack.len(),
                matrix,
                opacity,
                clip,
                geometry,
                style: style.clone(),
            });
            if t.empty {
                if root {
                    root_closed = true
                }
            } else {
                stack.push((t.name, style, ns, viewport))
            }
        }
        if !stack.is_empty() || !root_closed {
            return Err(fail("unclosed root"));
        }
        let view_box = view_box.ok_or_else(|| fail("required root"))?;
        let mut held = 2 * std::mem::size_of::<usize>()
            + std::mem::size_of::<Self>()
            + elements.capacity() * std::mem::size_of::<Element>();
        let mut dash_owners = std::collections::BTreeSet::new();
        for e in &elements {
            if dash_owners.insert(e.style.dash.as_ptr() as usize) {
                held += 2 * std::mem::size_of::<usize>() + e.style.dash.len() * std::mem::size_of::<f64>();
            }
            if let Some(g) = &e.geometry {
                held += g.owned_bytes();
            }
        }
        let source_upper =
            crate::value::Value::File(source.clone()).heap_bytes(&mut crate::base::hash::WordSet::default());
        Ok(Rc::new(Self {
            source,
            view_box,
            elements,
            _allocation: memory.own_bounds(held, held.saturating_add(source_upper)),
        }))
    }
}
