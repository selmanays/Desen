//! Pure parameters for the native Metal quad execution slice.
use desen_frame::{Clip, ImagePart, Paint, RectPart, Sampling, Transform};

#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Default)]
pub struct QuadParams {
    pub inverse: [[f32; 4]; 3],
    pub bounds: [f32; 4],
    pub source: [f32; 4],
    pub source_scale: [f32; 4],
    pub color: [f32; 4],
    pub radius_x: [f32; 4],
    pub radius_y: [f32; 4],
    pub size: [u32; 4],
    pub options: [u32; 4],
}
#[derive(Debug, Clone, Copy)]
pub enum QuadError {
    NonFinite,
    Unsupported,
    Singular,
}
pub fn multiply(a: Transform, b: Transform) -> Result<Transform, QuadError> {
    let mut m = [0.0f32; 9];
    for r in 0..3 {
        for c in 0..3 {
            m[r * 3 + c] = (f64::from(a[r * 3]) * f64::from(b[c])
                + f64::from(a[r * 3 + 1]) * f64::from(b[c + 3])
                + f64::from(a[r * 3 + 2]) * f64::from(b[c + 6])) as f32;
        }
    }
    if m.iter().all(|v| v.is_finite()) { Ok(m) } else { Err(QuadError::NonFinite) }
}
pub(crate) fn inverse(m: Transform) -> Result<[[f32; 4]; 3], QuadError> {
    let m = m.map(f64::from);
    let a = m[4] * m[8] - m[5] * m[7];
    let b = m[5] * m[6] - m[3] * m[8];
    let c = m[3] * m[7] - m[4] * m[6];
    let determinant = m[0] * a + m[1] * b + m[2] * c;
    if !determinant.is_finite() || determinant == 0.0 {
        return Err(QuadError::Singular);
    }
    let flat = [
        a,
        m[2] * m[7] - m[1] * m[8],
        m[1] * m[5] - m[2] * m[4],
        b,
        m[0] * m[8] - m[2] * m[6],
        m[2] * m[3] - m[0] * m[5],
        c,
        m[1] * m[6] - m[0] * m[7],
        m[0] * m[4] - m[1] * m[3],
    ]
    .map(|v| (v / determinant) as f32);
    if !flat.iter().all(|v| v.is_finite()) {
        return Err(QuadError::NonFinite);
    }
    Ok([[flat[0], flat[1], flat[2], 0.0], [flat[3], flat[4], flat[5], 0.0], [flat[6], flat[7], flat[8], 0.0]])
}
pub fn solid_quad(rect: &RectPart, transform: Transform) -> Result<Option<QuadParams>, QuadError> {
    if !rect.shadows.is_empty()
        || [&rect.borders.top, &rect.borders.right, &rect.borders.bottom, &rect.borders.left]
            .iter()
            .any(|b| b.width != 0.0)
    {
        return Err(QuadError::Unsupported);
    }
    let Some(fill) = &rect.fill else {
        return Ok(None);
    };
    let Paint::Solid(color) = fill else {
        return Err(QuadError::Unsupported);
    };
    let r = rect.bounds;
    let values = [r.x, r.y, r.width, r.height];
    if !values.iter().all(|v| v.is_finite())
        || rect.radii.iter().any(|r| !r.x.is_finite() || !r.y.is_finite())
    {
        return Err(QuadError::NonFinite);
    }
    if r.width <= 0.0 || r.height <= 0.0 || color.a == 0 {
        return Ok(None);
    }
    let mut params = clip_quad(&Clip { rect: r, radii: rect.radii }, transform)?;
    let a = f32::from(color.a) / 255.0;
    params.color =
        [f32::from(color.r) / 255.0 * a, f32::from(color.g) / 255.0 * a, f32::from(color.b) / 255.0 * a, a];
    Ok(Some(params))
}

pub fn image_quad(image: &ImagePart, transform: Transform) -> Result<Option<QuadParams>, QuadError> {
    let d = image.dest;
    let s = image.source;
    let bounds = [d.x, d.y, d.width, d.height];
    let source = [s.x, s.y, s.width, s.height];
    if !bounds.iter().chain(source.iter()).all(|v| v.is_finite()) {
        return Err(QuadError::NonFinite);
    }
    if d.width <= 0.0 || d.height <= 0.0 || s.width <= 0.0 || s.height <= 0.0 {
        return Ok(None);
    }
    Ok(Some(QuadParams {
        inverse: inverse(transform)?,
        bounds,
        source,
        // Preserve the real density ratio before Metal fast reciprocal math.
        source_scale: [
            (f64::from(s.width) / f64::from(d.width)) as f32,
            (f64::from(s.height) / f64::from(d.height)) as f32,
            0.0,
            0.0,
        ],
        options: [
            u32::from(image.sampling == Sampling::Pixelated),
            u32::from(image.addressing == desen_frame::ImageAddress::Repeat),
            0,
            0,
        ],
        ..QuadParams::default()
    }))
}

/// Layer clip geometry in its actual accumulated projective space.
/// Both solid quads and clips use the same CSS radius normalization.
pub fn clip_quad(clip: &Clip, transform: Transform) -> Result<QuadParams, QuadError> {
    let r = clip.rect;
    let bounds = [r.x, r.y, r.width, r.height];
    if !bounds.iter().all(|n| n.is_finite())
        || clip.radii.iter().any(|r| !r.x.is_finite() || !r.y.is_finite())
    {
        return Err(QuadError::NonFinite);
    }
    let mut x = clip.radii.map(|r| r.x.max(0.0));
    let mut y = clip.radii.map(|r| r.y.max(0.0));
    let mut factor = 1.0f32;
    for (side, sum) in
        [(r.width, x[0] + x[1]), (r.width, x[3] + x[2]), (r.height, y[0] + y[3]), (r.height, y[1] + y[2])]
    {
        if sum > 0.0 {
            factor = factor.min(side.max(0.0) / sum);
        }
    }
    for radius in x.iter_mut().chain(y.iter_mut()) {
        *radius *= factor;
    }
    Ok(QuadParams { inverse: inverse(transform)?, bounds, radius_x: x, radius_y: y, ..QuadParams::default() })
}
