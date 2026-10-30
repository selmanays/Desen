//! Real device-pixel sampling dependencies and premultiplied Gaussian passes.
use super::{Renderer, Targets};
use crate::RenderError;
use crate::composite::Surface;
use crate::geom::{Mat3, PixelRect};
use crate::raster::Mask;
use desen_frame::{Layer, PartKind};
use desen_render_geometry::gaussian::Gaussian;

#[derive(Clone, Copy)]
pub(super) enum AxesError {
    Invalid,
    Resource,
}

/// All materialized CPU sampling surfaces use the existing renderer extent.
pub(super) fn surface_len(rect: PixelRect) -> Result<usize, ()> {
    if rect.is_empty() {
        return Ok(0);
    }
    let width = i64::from(rect.x1) - i64::from(rect.x0);
    let height = i64::from(rect.y1) - i64::from(rect.y0);
    if width > i64::from(crate::MAX_SIDE) || height > i64::from(crate::MAX_SIDE) {
        return Err(());
    }
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .filter(|n| *n <= isize::MAX as usize)
        .ok_or(())
}

fn kernel(sigma: f64) -> Result<Gaussian, AxesError> {
    let gaussian = Gaussian::new(sigma).map_err(|_| AxesError::Resource)?;
    // The separable weights are a one-row CPU sampling resource. Validate
    // its real representable extent before any projective tap discovery.
    let bytes = gaussian.byte_len().map_err(|_| AxesError::Resource)?;
    if bytes / std::mem::size_of::<f32>() > crate::MAX_SIDE as usize {
        return Err(AxesError::Resource);
    }
    Ok(gaussian)
}

type Pixel = [f32; 5];
#[derive(Debug, Default)]
pub(super) struct Scratch {
    intermediate: Vec<Pixel>,
    pub mask: Vec<f32>,
}
#[derive(Clone, Copy)]
pub(super) struct Axis {
    sigma: f64,
    direction: [f64; 2],
    projective: Option<(Mat3, Mat3)>,
}
#[derive(Clone, Copy)]
pub(super) struct Axes(pub [Axis; 2]);
impl Axes {
    pub fn new(radius: f32, m: Mat3) -> Result<Self, AxesError> {
        if !radius.is_finite() || radius < 0.0 || !m.is_finite() {
            return Err(AxesError::Invalid);
        }
        let mut axes = [Axis { sigma: 0.0, direction: [0.0; 2], projective: None }; 2];
        if !m.is_affine() {
            let inverse = m.inverse().ok_or(AxesError::Invalid)?;
            for (axis, direction) in axes.iter_mut().zip([[1.0, 0.0], [0.0, 1.0]]) {
                *axis = Axis { sigma: f64::from(radius) * 0.5, direction, projective: Some((m, inverse)) };
            }
        } else {
            let t = m.0;
            for (axis, vector) in
                axes.iter_mut().zip([[t[0] / t[8], t[3] / t[8]], [t[1] / t[8], t[4] / t[8]]])
            {
                let length = vector[0].hypot(vector[1]);
                axis.sigma = f64::from(radius) * 0.5 * length;
                axis.direction = if length == 0.0 { [0.0; 2] } else { vector.map(|value| value / length) };
            }
        }
        for axis in axes {
            kernel(axis.sigma)?;
        }
        Ok(Self(axes))
    }
    pub fn domain(self, output: PixelRect) -> Result<PixelRect, ()> {
        self.0[0].domain(self.0[1].domain(output)?)
    }
}
impl Axis {
    fn point(self, x: i32, y: i32, offset: i64) -> Result<Option<[f64; 2]>, ()> {
        if let Some((matrix, inverse)) = self.projective {
            let [x, y, w] = inverse.map_h(f64::from(x) + 0.5, f64::from(y) + 0.5);
            if !w.is_finite() {
                return Err(());
            }
            if w <= 0.0 {
                return Ok(None);
            }
            let [x, y, w] = matrix
                .map_h(x / w + self.direction[0] * offset as f64, y / w + self.direction[1] * offset as f64);
            if ![x, y, w].iter().all(|value| value.is_finite()) {
                return Err(());
            }
            if w <= 0.0 {
                return Ok(None);
            }
            let point = [x / w - 0.5, y / w - 0.5];
            if point.iter().all(|value| value.is_finite()) { Ok(Some(point)) } else { Err(()) }
        } else {
            Ok(Some([
                f64::from(x) + self.direction[0] * offset as f64,
                f64::from(y) + self.direction[1] * offset as f64,
            ]))
        }
    }
    fn domain(self, output: PixelRect) -> Result<PixelRect, ()> {
        if output.is_empty() || self.sigma == 0.0 {
            return Ok(output);
        }
        let radius = i64::from(Gaussian::new(self.sigma).map_err(|_| ())?.radius());
        if self.projective.is_none() {
            let reach = self.direction.map(|value| value.abs() * radius as f64);
            return checked_rect([
                f64::from(output.x0) - reach[0] - 1.0,
                f64::from(output.y0) - reach[1] - 1.0,
                f64::from(output.x1) + reach[0] + 1.0,
                f64::from(output.y1) + reach[1] + 1.0,
            ]);
        }
        let mut bounds = output;
        for y in output.y0..output.y1 {
            for x in output.x0..output.x1 {
                for offset in -radius..=radius {
                    if let Some([x, y]) = self.point(x, y, offset)? {
                        bounds = bounds.union(&checked_rect([
                            x.floor(),
                            y.floor(),
                            x.floor() + 2.0,
                            y.floor() + 2.0,
                        ])?);
                    }
                }
            }
        }
        checked_rect([f64::from(bounds.x0), f64::from(bounds.y0), f64::from(bounds.x1), f64::from(bounds.y1)])
    }
}
fn checked_rect(bounds: [f64; 4]) -> Result<PixelRect, ()> {
    if !bounds
        .iter()
        .all(|value| value.is_finite() && *value > f64::from(i32::MIN) && *value < f64::from(i32::MAX))
    {
        return Err(());
    }
    let rect = PixelRect::outer(bounds[0], bounds[1], bounds[2], bounds[3]);
    surface_len(rect)?;
    (rect.width() as usize)
        .checked_mul(rect.height() as usize)
        .and_then(|n| n.checked_mul(std::mem::size_of::<Pixel>()))
        .filter(|n| *n <= isize::MAX as usize)
        .ok_or(())?;
    Ok(rect)
}
fn resize<T: Clone>(values: &mut Vec<T>, length: usize, zero: T) -> Result<(), ()> {
    values.try_reserve(length.saturating_sub(values.len())).map_err(|_| ())?;
    values.clear();
    values.resize(length, zero);
    Ok(())
}
fn sample(rect: PixelRect, point: [f64; 2], mut at: impl FnMut(i32, i32) -> Pixel) -> Pixel {
    let [x, y] = point;
    let (ix, iy) = (x.floor(), y.floor());
    if ix < f64::from(i32::MIN)
        || iy < f64::from(i32::MIN)
        || ix >= f64::from(i32::MAX)
        || iy >= f64::from(i32::MAX)
    {
        return [0.0; 5];
    }
    let (ix, iy) = (ix as i32, iy as i32);
    let (fx, fy) = ((x - x.floor()) as f32, (y - y.floor()) as f32);
    let mut result = [0.0; 5];
    for (x, y, weight) in [
        (ix, iy, (1.0 - fx) * (1.0 - fy)),
        (ix + 1, iy, fx * (1.0 - fy)),
        (ix, iy + 1, (1.0 - fx) * fy),
        (ix + 1, iy + 1, fx * fy),
    ] {
        if x >= rect.x0 && x < rect.x1 && y >= rect.y0 && y < rect.y1 {
            for (out, value) in result.iter_mut().zip(at(x, y)) {
                *out += value * weight;
            }
        }
    }
    result
}
fn convolve(
    input: PixelRect,
    axes: Axes,
    output: PixelRect,
    intermediate: &mut Vec<Pixel>,
    mut read: impl FnMut(i32, i32) -> Pixel,
    mut write: impl FnMut(i32, i32, Pixel),
) -> Result<(), ()> {
    let middle = axes.0[1].domain(output)?;
    resize(intermediate, middle.area(), [0.0; 5])?;
    for (stage, (axis, area)) in [(axes.0[0], middle), (axes.0[1], output)].into_iter().enumerate() {
        let gaussian = Gaussian::new(axis.sigma).map_err(|_| ())?;
        let weights = gaussian.weights().map_err(|_| ())?;
        let radius = i64::from(gaussian.radius());
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let mut result = [0.0; 5];
                for (offset, weight) in (-radius..=radius).zip(&weights) {
                    if let Some(point) = axis.point(x, y, offset)? {
                        let value = if stage == 0 {
                            sample(input, point, &mut read)
                        } else {
                            sample(middle, point, |x, y| {
                                intermediate[(y - middle.y0) as usize * middle.width() as usize
                                    + (x - middle.x0) as usize]
                            })
                        };
                        for (out, value) in result.iter_mut().zip(value) {
                            *out += value * weight;
                        }
                    }
                }
                if stage == 0 {
                    intermediate
                        [(y - middle.y0) as usize * middle.width() as usize + (x - middle.x0) as usize] =
                        result;
                } else {
                    write(x, y, result);
                }
            }
        }
    }
    Ok(())
}
/// Earlier paint stages supply the complete finite dependency halo. It is
/// recomputed from this Frame, never sampled from later/previous frame paint.
pub(super) fn domain(root: &Layer, output: PixelRect) -> Result<Option<PixelRect>, ()> {
    let mut stages = Vec::new();
    let mut stack = vec![(root, Mat3::IDENTITY, false)];
    let mut effects = false;
    while let Some((layer, parent, end)) = stack.pop() {
        let matrix = if end { parent } else { parent.mul(&Mat3::from_frame(&layer.transform)) };
        if end {
            if layer.blur > 0.0 {
                match Axes::new(layer.blur, matrix) {
                    Ok(axes) => stages.push(axes),
                    Err(AxesError::Resource) => return Err(()),
                    Err(AxesError::Invalid) => {}
                }
            }
            continue;
        }
        effects |= layer.blur > 0.0 || layer.backdrop.is_some();
        if let Some(backdrop) = &layer.backdrop
            && backdrop.blur > 0.0
        {
            match Axes::new(backdrop.blur, matrix) {
                Ok(axes) => stages.push(axes),
                Err(AxesError::Resource) => return Err(()),
                Err(AxesError::Invalid) => {}
            }
        }
        if let Some(mask) = layer.mask.as_deref() {
            stack.push((mask, matrix, false));
        }
        stack.push((layer, matrix, true));
        for part in layer.parts.iter().rev() {
            if let PartKind::Layer(child) = &part.kind {
                stack.push((child, matrix, false));
            }
        }
    }
    if !effects {
        return Ok(None);
    }
    let mut rect = output;
    for axes in stages.into_iter().rev() {
        rect = axes.domain(rect)?;
    }
    Ok(Some(rect))
}
pub(super) fn blur_surface(surface: &mut Surface<'_>, axes: Axes, scratch: &mut Scratch) -> Result<(), ()> {
    if axes.0.iter().all(|axis| axis.sigma == 0.0) {
        return Ok(());
    }
    let rect = surface.rect;
    let mut source = Vec::new();
    source.try_reserve_exact(surface.data.len()).map_err(|_| ())?;
    source.extend_from_slice(surface.data);
    let extra = match surface.excess.as_deref() {
        Some(values) => {
            let mut copy = Vec::new();
            copy.try_reserve_exact(values.len()).map_err(|_| ())?;
            copy.extend_from_slice(values);
            Some(copy)
        }
        None => None,
    };
    convolve(
        rect,
        axes,
        rect,
        &mut scratch.intermediate,
        |x, y| {
            let i = (y - rect.y0) as usize * rect.width() as usize + (x - rect.x0) as usize;
            [
                f32::from(source[i * 4]),
                f32::from(source[i * 4 + 1]),
                f32::from(source[i * 4 + 2]),
                f32::from(source[i * 4 + 3]),
                extra.as_ref().map_or(0.0, |v| v[i]),
            ]
        },
        |x, y, value| {
            let i = (y - rect.y0) as usize * rect.width() as usize + (x - rect.x0) as usize;
            let alpha = value[3].round().clamp(0.0, 255.0) as u8;
            for (out, value) in surface.data[i * 4..i * 4 + 3].iter_mut().zip(value) {
                *out = (value.round().clamp(0.0, 255.0) as u8).min(alpha);
            }
            surface.data[i * 4 + 3] = alpha;
            if let Some(excess) = surface.excess.as_deref_mut() {
                excess[i] = value[4].clamp(0.0, 1.0);
            }
        },
    )
}
pub(super) fn blur_mask(mask: &Mask, axes: Axes, area: PixelRect, scratch: &mut Scratch) -> Result<(), ()> {
    resize(&mut scratch.mask, area.area(), 0.0)?;
    let output = &mut scratch.mask;
    convolve(
        mask.rect,
        axes,
        area,
        &mut scratch.intermediate,
        |x, y| [f32::from(mask.at(x, y)) / 255.0, 0.0, 0.0, 0.0, 0.0],
        |x, y, value| {
            output[(y - area.y0) as usize * area.width() as usize + (x - area.x0) as usize] =
                value[0].clamp(0.0, 1.0);
        },
    )
}
impl Renderer {
    pub(super) fn paint_backdrop(
        &mut self,
        layer: &Layer,
        matrix: Mat3,
        destination: usize,
        target: usize,
        area: PixelRect,
        targets: &mut Targets<'_>,
    ) -> Result<(), RenderError> {
        let Some(backdrop) = &layer.backdrop else { return Ok(()) };
        let Ok(axes) = Axes::new(backdrop.blur, matrix) else {
            self.skipped.insert(crate::Skipped::BACKDROP);
            return Ok(());
        };
        let Some(rect) = super::finite_rect(&backdrop.rect) else {
            self.skipped.insert(crate::Skipped::NON_FINITE);
            return Ok(());
        };
        if !backdrop.saturation.is_finite() || backdrop.saturation < 0.0 {
            self.skipped.insert(crate::Skipped::BACKDROP);
            return Ok(());
        }
        let domain = axes.domain(area).map_err(|()| RenderError::TooLarge)?;
        let mut pixels = self.take_surface(domain)?;
        // The target chain contains only actual open isolation owners. It
        // includes lower ancestors, never siblings painted later in the frame.
        let mut snapshot = Surface { data: &mut pixels, rect: domain, opaque: None, excess: None };
        for source in 0..=destination {
            if let Some(source) = targets.get(source) {
                crate::composite::composite_layer(
                    &mut snapshot,
                    &source,
                    domain,
                    None,
                    255,
                    desen_frame::Blend::Normal,
                );
            }
        }
        blur_surface(&mut snapshot, axes, &mut self.effects).map_err(|()| RenderError::TooLarge)?;
        let mut mask = self.take_mask();
        let radii =
            crate::path::normalize_radii(rect[2] - rect[0], rect[3] - rect[1], super::radii(&backdrop.radii));
        self.flattener.begin(&matrix, self.sample_rect);
        crate::path::rounded_rect(&mut self.flattener, rect, &radii, false);
        self.raster.fill(
            &self.flattener.edges,
            self.flattener.extent(),
            desen_frame::FillRule::NonZero,
            area,
            &mut mask,
        );
        if let Some(mut surface) = targets.get(target) {
            for y in area.y0..area.y1 {
                for x in area.x0..area.x1 {
                    let i = (y - area.y0) as usize * area.width() as usize + (x - area.x0) as usize;
                    let coverage = f32::from(mask.at(x, y)) / 255.0;
                    if coverage == 0.0 {
                        continue;
                    }
                    let source =
                        (y - domain.y0) as usize * domain.width() as usize + (x - domain.x0) as usize;
                    let alpha = f32::from(pixels[source * 4 + 3]);
                    let mut rgb = [
                        f32::from(pixels[source * 4]),
                        f32::from(pixels[source * 4 + 1]),
                        f32::from(pixels[source * 4 + 2]),
                    ];
                    if alpha > 0.0 {
                        let l = (rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722) / alpha;
                        for value in &mut rgb {
                            *value = (l + (*value / alpha - l) * backdrop.saturation.max(0.0))
                                .clamp(0.0, 1.0)
                                * alpha;
                        }
                    }
                    if let Some(pixel) = surface.pixel_mut(x, y) {
                        for (out, value) in pixel[..3].iter_mut().zip(rgb) {
                            *out = (value * coverage).round() as u8;
                        }
                        pixel[3] = (alpha * coverage).round() as u8;
                    }
                    if let Some(extra) = surface.excess.as_deref_mut() {
                        extra[i] = coverage * (1.0 - alpha / 255.0);
                    }
                }
            }
        }
        self.masks.push(mask);
        self.surfaces.push(pixels);
        Ok(())
    }
}
