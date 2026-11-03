//! Pure Frame primitive preparation. Coverage, paint and compositing execute on GPU.
use crate::QuadParams;
use desen_frame::*;
use desen_render_geometry::{
    geom::{Mat3, PixelRect},
    path::{self, Flattener},
    raster::Edge,
    stroke,
};
use std::collections::BTreeMap;
use std::rc::Rc;
pub type Glyphs = BTreeMap<u64, Rc<GlyphResource>>;
pub fn validate_glyph(g: &GlyphResource) -> bool {
    finite(&g.commands)
        && g.color_layers.as_ref().is_none_or(|layers| layers.iter().all(|l| finite(&l.commands)))
}

#[derive(Debug, Clone, Copy)]
pub enum PrimitiveError {
    Invalid,
    Allocation,
    MissingGlyph(u64),
}
pub struct Primitive {
    pub params: QuadParams,
    /// Header uint4 bit-cast, three edge sets, then (position,color) gradient stops.
    pub data: Vec<[f32; 4]>,
    pub blur: f32,
    pub shadow: bool,
    pub border: bool,
}
fn finite(commands: &[Command]) -> bool {
    commands.iter().all(|c| match c {
        Command::Move(p) | Command::Line(p) => p.x.is_finite() && p.y.is_finite(),
        Command::Quad(a, b) => [a, b].iter().all(|p| p.x.is_finite() && p.y.is_finite()),
        Command::Conic(a, b, w) => {
            w.is_finite() && *w > 0.0 && [a, b].iter().all(|p| p.x.is_finite() && p.y.is_finite())
        }
        Command::Cubic(a, b, c) => [a, b, c].iter().all(|p| p.x.is_finite() && p.y.is_finite()),
        Command::Close => true,
    })
}
fn color(c: Rgba8) -> [f32; 4] {
    let a = f32::from(c.a) / 255.0;
    [f32::from(c.r) / 255.0 * a, f32::from(c.g) / 255.0 * a, f32::from(c.b) / 255.0 * a, a]
}
fn edges(commands: &[Command], matrix: &Mat3, bounds: PixelRect) -> Result<Vec<Edge>, PrimitiveError> {
    if !finite(commands) || !matrix.is_finite() {
        return Err(PrimitiveError::Invalid);
    }
    let mut f = Flattener::default();
    f.begin(matrix, bounds);
    f.commands(commands);
    if f.failed() {
        return Err(PrimitiveError::Invalid);
    }
    Ok(f.edges)
}
fn rect_edges(rect: [f64; 4], radii: [[f64; 2]; 4], m: &Mat3, bounds: PixelRect) -> Vec<Edge> {
    let mut f = Flattener::default();
    f.begin(m, bounds);
    if rect[0] < rect[2] && rect[1] < rect[3] {
        path::rounded_rect(&mut f, rect, &radii, false);
    }
    f.edges
}
fn make(
    sets: [Vec<Edge>; 3],
    rule: FillRule,
    paint: &Paint,
    m: Transform,
    blur: f32,
    shadow: bool,
    flags: u32,
) -> Result<Primitive, PrimitiveError> {
    let mut p = QuadParams {
        inverse: crate::quad::inverse(m).map_err(|_| PrimitiveError::Invalid)?,
        options: [u32::from(rule == FillRule::EvenOdd), flags, 0, 0],
        ..QuadParams::default()
    };
    let mut stops = Vec::new();
    match paint {
        Paint::Solid(c) => p.color = color(*c),
        Paint::Gradient(g) => {
            let mut previous = f32::NEG_INFINITY;
            for s in &g.stops {
                if !s.at.is_finite() {
                    return Err(PrimitiveError::Invalid);
                }
                let at = s.at.max(previous);
                previous = at;
                stops.push([at, 0.0, 0.0, 0.0]);
                stops.push(color(s.color));
            }
            match g.kind {
                GradientKind::Linear { from, to } => {
                    p.options[2] = 1;
                    p.bounds = [from.x, from.y, to.x, to.y];
                }
                GradientKind::Radial { center, radius } => {
                    p.options[2] = 2;
                    p.bounds = [center.x, center.y, radius, 0.0];
                }
                GradientKind::Angular { center, start } => {
                    p.options[2] = 3;
                    p.bounds = [center.x, center.y, start / 360.0, 0.0];
                }
            }
            if p.bounds.iter().any(|v| !v.is_finite()) {
                return Err(PrimitiveError::Invalid);
            }
        }
    }
    let counts = [sets[0].len(), sets[1].len(), sets[2].len(), stops.len() / 2]
        .map(|n| u32::try_from(n).map_err(|_| PrimitiveError::Allocation));
    let [Ok(a), Ok(b), Ok(c), Ok(d)] = counts else { return Err(PrimitiveError::Allocation) };
    let edge_count =
        sets.iter().try_fold(0usize, |n, set| n.checked_add(set.len())).ok_or(PrimitiveError::Allocation)?;
    let total = 1usize
        .checked_add(edge_count)
        .and_then(|n| n.checked_add(stops.len()))
        .ok_or(PrimitiveError::Allocation)?;
    let mut data = Vec::new();
    data.try_reserve_exact(total).map_err(|_| PrimitiveError::Allocation)?;
    data.push([a, b, c, d].map(f32::from_bits));
    for set in sets {
        data.extend(set.into_iter().map(|e| [e.x0, e.y0, e.x1, e.y1]));
    }
    data.extend(stops);
    Ok(Primitive { params: p, data, blur, shadow, border: false })
}
fn dashed(
    mut primitive: Primitive,
    commands: &[Command],
    stroke: &Stroke,
    matrix: &Mat3,
) -> Result<Primitive, PrimitiveError> {
    if let Some(dash) = stroke::Dash::new(commands, stroke, matrix).map_err(|_| PrimitiveError::Invalid)? {
        primitive.params.options[3] |= 2;
        primitive.data.extend(dash.buffer().map_err(|_| PrimitiveError::Allocation)?);
    }
    Ok(primitive)
}
fn wedge(side: usize, r: [f64; 4], widths: [f64; 4]) -> Vec<[f64; 2]> {
    let [x0, y0, x1, y1] = r;
    let margin = (x1 - x0).max(y1 - y0);
    let d = [[0.0, 1.0, -y0], [-1.0, 0.0, x1], [0.0, -1.0, y1], [1.0, 0.0, -x0]];
    let mut poly = vec![
        [x0 - margin, y0 - margin],
        [x1 + margin, y0 - margin],
        [x1 + margin, y1 + margin],
        [x0 - margin, y1 + margin],
    ];
    for j in 0..4 {
        if j == side || widths[j] == 0.0 {
            continue;
        }
        let f = [
            widths[j] * d[side][0] - widths[side] * d[j][0],
            widths[j] * d[side][1] - widths[side] * d[j][1],
            widths[j] * d[side][2] - widths[side] * d[j][2],
        ];
        let eval = |p: [f64; 2]| f[0] * p[0] + f[1] * p[1] + f[2];
        let mut next = Vec::new();
        for (a, b) in poly.iter().zip(poly.iter().cycle().skip(1)).take(poly.len()) {
            let (fa, fb) = (eval(*a), eval(*b));
            if fa <= 0.0 {
                next.push(*a);
            }
            if (fa <= 0.0) != (fb <= 0.0) {
                let t = fa / (fa - fb);
                next.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
            }
        }
        poly = next;
    }
    poly
}
fn rect(
    rect: &RectPart,
    m: Transform,
    bounds: PixelRect,
    out: &mut Vec<Primitive>,
) -> Result<(), PrimitiveError> {
    let r = rect.bounds;
    let b = [
        f64::from(r.x),
        f64::from(r.y),
        f64::from(r.x) + f64::from(r.width),
        f64::from(r.y) + f64::from(r.height),
    ];
    if b.iter().any(|v| !v.is_finite()) || rect.radii.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return Err(PrimitiveError::Invalid);
    }
    if r.width <= 0.0 || r.height <= 0.0 {
        return Ok(());
    }
    let matrix = Mat3::from_frame(&m);
    let radii = path::normalize_radii(
        f64::from(r.width),
        f64::from(r.height),
        rect.radii.map(|p| [f64::from(p.x), f64::from(p.y)]),
    );
    let original = rect_edges(b, radii, &matrix, bounds);
    let shadow = |s: &Shadow, out: &mut Vec<Primitive>| -> Result<(), PrimitiveError> {
        if ![s.x, s.y, s.blur, s.spread].iter().all(|v| v.is_finite()) || s.blur < 0.0 {
            return Err(PrimitiveError::Invalid);
        }
        let grow = f64::from(if s.inset { -s.spread } else { s.spread });
        let [x, y] = [f64::from(s.x), f64::from(s.y)];
        let b = [b[0] + x - grow, b[1] + y - grow, b[2] + x + grow, b[3] + y + grow];
        let radii = radii.map(|c| {
            if c[0] == 0.0 || c[1] == 0.0 { c } else { [(c[0] + grow).max(0.0), (c[1] + grow).max(0.0)] }
        });
        let radii = path::normalize_radii(b[2] - b[0], b[3] - b[1], radii);
        let shape = rect_edges(b, radii, &matrix, bounds);
        out.push(make(
            [shape, original.clone(), Vec::new()],
            FillRule::NonZero,
            &Paint::Solid(s.color),
            m,
            s.blur,
            true,
            if s.inset { 2 } else { 1 },
        )?);
        Ok(())
    };
    for s in rect.shadows.iter().rev().filter(|s| !s.inset) {
        shadow(s, out)?;
    }
    if let Some(fill) = &rect.fill {
        out.push(make(
            [original.clone(), Vec::new(), Vec::new()],
            FillRule::NonZero,
            fill,
            m,
            0.0,
            false,
            0,
        )?);
    }
    for s in rect.shadows.iter().rev().filter(|s| s.inset) {
        shadow(s, out)?;
    }
    let sides = [&rect.borders.top, &rect.borders.right, &rect.borders.bottom, &rect.borders.left];
    let widths = sides.map(|s| f64::from(s.width.max(0.0)));
    if sides.iter().any(|s| !s.width.is_finite()) {
        return Err(PrimitiveError::Invalid);
    }
    let [wt, wr, wb, wl] = widths;
    let inner = [b[0] + wl, b[1] + wt, b[2] - wr, b[3] - wb];
    let shrink = |r: [f64; 2], x: f64, y: f64| [(r[0] - x).max(0.0), (r[1] - y).max(0.0)];
    let inner_radii = path::normalize_radii(
        inner[2] - inner[0],
        inner[3] - inner[1],
        [
            shrink(radii[0], wl, wt),
            shrink(radii[1], wr, wt),
            shrink(radii[2], wr, wb),
            shrink(radii[3], wl, wb),
        ],
    );
    let mut band = Flattener::default();
    band.begin(&matrix, bounds);
    path::rounded_rect(&mut band, b, &radii, false);
    if inner[0] < inner[2] && inner[1] < inner[3] {
        path::rounded_rect(&mut band, inner, &inner_radii, true);
    }
    for i in 0..4 {
        if widths[i] == 0.0 {
            continue;
        }
        let mut wedge_shape = Flattener::default();
        wedge_shape.begin(&matrix, bounds);
        path::polygon(&mut wedge_shape, &wedge(i, b, widths));
        let mut pattern = Vec::new();
        if let Some(p) =
            desen_render_geometry::border::Pattern::new(sides[i].style, i, b, &radii, widths, &matrix)
        {
            let points = p.points();
            let mut commands = Vec::new();
            for (j, p) in points.iter().enumerate() {
                let p = Point { x: p[0] as f32, y: p[1] as f32 };
                commands.push(if j == 0 { Command::Move(p) } else { Command::Line(p) });
            }
            let width = sides[i].width;
            let dotted = sides[i].style == BorderStyle::Dotted;
            let stroke = Stroke {
                paint: sides[i].paint.clone(),
                width,
                cap: if dotted { LineCap::Round } else { LineCap::Butt },
                join: LineJoin::Round,
                miter: 4.0,
                dash: if dotted { vec![0.0, 2.0 * width] } else { vec![3.0 * width, 2.0 * width] },
                offset: 0.0,
            };
            let outline =
                stroke::outline(&commands, &stroke, &matrix).map_err(|_| PrimitiveError::Invalid)?;
            pattern = edges(&outline, &matrix, bounds)?;
        }
        let mut job = make(
            [band.edges.clone(), wedge_shape.edges, pattern],
            FillRule::NonZero,
            &sides[i].paint,
            m,
            0.0,
            false,
            0,
        )?;
        job.border = true;
        job.params.options[3] |= 1;
        if sides[i].style != BorderStyle::Solid {
            let p =
                desen_render_geometry::border::Pattern::new(sides[i].style, i, b, &radii, widths, &matrix)
                    .ok_or(PrimitiveError::Invalid)?;
            let commands: Vec<_> = p
                .points()
                .iter()
                .enumerate()
                .map(|(j, p)| {
                    let p = Point { x: p[0] as f32, y: p[1] as f32 };
                    if j == 0 { Command::Move(p) } else { Command::Line(p) }
                })
                .collect();
            let width = sides[i].width;
            let dotted = sides[i].style == BorderStyle::Dotted;
            let s = Stroke {
                paint: sides[i].paint.clone(),
                width,
                cap: if dotted { LineCap::Round } else { LineCap::Butt },
                join: LineJoin::Round,
                miter: 4.0,
                dash: if dotted { vec![0.0, 2.0 * width] } else { vec![3.0 * width, 2.0 * width] },
                offset: 0.0,
            };
            job = dashed(job, &commands, &s, &matrix)?;
        }
        out.push(job);
    }
    Ok(())
}
/// All five Frame parts keep their own ownership: Image and Layer stay in Plan.
pub fn prepare_primitive(
    part: &Part,
    transform: Transform,
    bounds: PixelRect,
    glyphs: &Glyphs,
) -> Result<Vec<Primitive>, PrimitiveError> {
    let mut out = Vec::new();
    let matrix = Mat3::from_frame(&transform);
    match &part.kind {
        PartKind::Rect(r) => rect(r, transform, bounds, &mut out)?,
        PartKind::Path(p) => {
            if let Some(fill) = &p.fill {
                out.push(make(
                    [edges(&p.commands, &matrix, bounds)?, Vec::new(), Vec::new()],
                    p.fill_rule,
                    fill,
                    transform,
                    0.0,
                    false,
                    0,
                )?);
            }
            if let Some(s) = &p.stroke {
                let commands =
                    stroke::outline(&p.commands, s, &matrix).map_err(|_| PrimitiveError::Invalid)?;
                out.push(dashed(
                    make(
                        [edges(&commands, &matrix, bounds)?, Vec::new(), Vec::new()],
                        FillRule::NonZero,
                        &s.paint,
                        transform,
                        0.0,
                        false,
                        0,
                    )?,
                    &p.commands,
                    s,
                    &matrix,
                )?);
            }
        }
        PartKind::Text(t) => {
            if !t.size.is_finite() || t.size < 0.0 {
                return Err(PrimitiveError::Invalid);
            }
            if t.size == 0.0 {
                return Ok(out);
            }
            for positioned in &t.glyphs {
                if !positioned.x.is_finite() || !positioned.y.is_finite() {
                    return Err(PrimitiveError::Invalid);
                }
                let g =
                    glyphs.get(&positioned.glyph).ok_or(PrimitiveError::MissingGlyph(positioned.glyph))?;
                let geometry = matrix.mul(&Mat3::scale_translate(
                    f64::from(t.size),
                    f64::from(t.size),
                    f64::from(positioned.x),
                    f64::from(positioned.y),
                ));
                if let Some(layers) = g.color_layers.as_ref().filter(|v| !v.is_empty()) {
                    for layer in layers {
                        let paint = match layer.color {
                            LayerColor::Foreground => t.paint.clone(),
                            LayerColor::Rgba(c) => Paint::Solid(c),
                        };
                        out.push(make(
                            [edges(&layer.commands, &geometry, bounds)?, Vec::new(), Vec::new()],
                            FillRule::NonZero,
                            &paint,
                            transform,
                            0.0,
                            false,
                            0,
                        )?);
                    }
                } else {
                    out.push(make(
                        [edges(&g.commands, &geometry, bounds)?, Vec::new(), Vec::new()],
                        FillRule::NonZero,
                        &t.paint,
                        transform,
                        0.0,
                        false,
                        0,
                    )?);
                }
            }
            // TX7: all glyph fill precedes the run's stroke, including overlaps.
            if let Some(text_stroke) = &t.stroke {
                let stroke = Stroke {
                    paint: text_stroke.paint.clone(),
                    width: text_stroke.width,
                    cap: LineCap::Butt,
                    join: LineJoin::Miter,
                    miter: 4.0,
                    dash: Vec::new(),
                    offset: 0.0,
                };
                for positioned in &t.glyphs {
                    let g = glyphs
                        .get(&positioned.glyph)
                        .ok_or(PrimitiveError::MissingGlyph(positioned.glyph))?;
                    if g.color_layers.as_ref().is_some_and(|layers| !layers.is_empty()) {
                        continue;
                    }
                    let geometry = matrix.mul(&Mat3::scale_translate(
                        1.0,
                        1.0,
                        f64::from(positioned.x),
                        f64::from(positioned.y),
                    ));
                    let sources = if g.commands.is_empty() {
                        g.color_layers
                            .as_ref()
                            .map(|v| v.iter().map(|l| l.commands.as_slice()).collect::<Vec<_>>())
                            .unwrap_or_default()
                    } else {
                        vec![g.commands.as_slice()]
                    };
                    for source in sources {
                        let commands = stroke::outline_scaled(source, &stroke, f64::from(t.size), &geometry)
                            .map_err(|_| PrimitiveError::Invalid)?;
                        out.push(make(
                            [edges(&commands, &geometry, bounds)?, Vec::new(), Vec::new()],
                            FillRule::NonZero,
                            &text_stroke.paint,
                            transform,
                            0.0,
                            false,
                            0,
                        )?);
                    }
                }
            }
        }
        PartKind::Image(_) | PartKind::Layer(_) => return Err(PrimitiveError::Invalid),
    }
    Ok(out)
}
