//! Local Gaussian taps projected through the actual receiving homography.
use crate::{BlurAxes, BlurAxis, BlurLayoutError, Gaussian, QuadParams};
use desen_frame::{Size, Transform};

#[derive(Debug, Clone, Copy)]
pub struct SampleDomain {
    pub origin: [i64; 2],
    pub size: Size,
}
impl SampleDomain {
    pub fn expanded(self, reach: [u32; 2]) -> Result<Self, BlurLayoutError> {
        let origin = [
            self.origin[0].checked_sub(i64::from(reach[0])).ok_or(BlurLayoutError::Range)?,
            self.origin[1].checked_sub(i64::from(reach[1])).ok_or(BlurLayoutError::Range)?,
        ];
        let width = self
            .size
            .width
            .checked_add(reach[0].checked_mul(2).ok_or(BlurLayoutError::Range)?)
            .ok_or(BlurLayoutError::Range)?;
        let height = self
            .size
            .height
            .checked_add(reach[1].checked_mul(2).ok_or(BlurLayoutError::Range)?)
            .ok_or(BlurLayoutError::Range)?;
        Ok(Self { origin, size: Size { width, height } })
    }
}

pub fn projective_gaussian_params(
    matrix: Transform,
    axis: BlurAxis,
    origin: [f32; 2],
) -> Result<QuadParams, BlurLayoutError> {
    if !matrix.iter().chain(origin.iter()).chain(axis.direction.iter()).all(|value| value.is_finite()) {
        return Err(BlurLayoutError::Invalid);
    }
    let kernel = Gaussian::new(axis.sigma).map_err(|_| BlurLayoutError::Range)?;
    Ok(QuadParams {
        inverse: crate::quad::inverse(matrix).map_err(|_| BlurLayoutError::Invalid)?,
        bounds: [matrix[0], matrix[1], matrix[2], 0.0],
        radius_x: [matrix[3], matrix[4], matrix[5], 0.0],
        radius_y: [matrix[6], matrix[7], matrix[8], 0.0],
        source: [axis.direction[0], axis.direction[1], 0.0, 0.0],
        color: [origin[0], origin[1], 0.0, 0.0],
        options: [kernel.radius(), 1, 0, 0],
        ..QuadParams::default()
    })
}
fn dot(row: [f32; 4], value: [f32; 3]) -> f32 {
    row[0] * value[0] + row[1] * value[1] + row[2] * value[2]
}
fn sample_point(
    params: QuadParams,
    pixel: [f32; 2],
    offset: f32,
) -> Result<Option<[f32; 2]>, BlurLayoutError> {
    let device_point = [pixel[0] + 0.5, pixel[1] + 0.5, 1.0];
    let inverse_w = dot(params.inverse[2], device_point);
    if !inverse_w.is_finite() {
        return Err(BlurLayoutError::Range);
    }
    if inverse_w <= 0.0 {
        return Ok(None);
    }
    let local = [
        dot(params.inverse[0], device_point) / inverse_w + params.source[0] * offset,
        dot(params.inverse[1], device_point) / inverse_w + params.source[1] * offset,
        1.0,
    ];
    if !local.iter().all(|value| value.is_finite()) {
        return Err(BlurLayoutError::Range);
    }
    let forward_w = dot(params.radius_y, local);
    if !forward_w.is_finite() {
        return Err(BlurLayoutError::Range);
    }
    if forward_w <= 0.0 {
        return Ok(None);
    }
    let point = [dot(params.bounds, local) / forward_w - 0.5, dot(params.radius_x, local) / forward_w - 0.5];
    if !point.iter().all(|value| value.is_finite()) {
        return Err(BlurLayoutError::Range);
    }
    Ok(Some(point))
}

// Pure reference for platform-independent preparation and exact small tests.
// Native execution resolves this same reach on the GPU using the very same
// shader sampling helper as convolution; no pixels are read by this planner.
pub fn projective_axis_reach(
    matrix: Transform,
    axis: BlurAxis,
    domain: SampleDomain,
) -> Result<[u32; 2], BlurLayoutError> {
    let params = projective_gaussian_params(matrix, axis, [0.0; 2])?;
    let mut reach = [0_u32; 2];
    for y in 0..domain.size.height {
        for x in 0..domain.size.width {
            let pixel = [domain.origin[0] as f32 + x as f32, domain.origin[1] as f32 + y as f32];
            for offset in -i64::from(params.options[0])..=i64::from(params.options[0]) {
                if let Some(point) = sample_point(params, pixel, offset as f32)? {
                    for coordinate in 0..2 {
                        let low = f64::from(point[coordinate].floor());
                        let base = f64::from(pixel[coordinate]);
                        // Include both real bilinear texels, also across the
                        // horizon. Behind-plane taps are transparent, not clamped.
                        let required = (low - base).abs().max((low + 1.0 - base).abs()).ceil();
                        if !required.is_finite() || required > f64::from(u32::MAX) {
                            return Err(BlurLayoutError::Range);
                        }
                        reach[coordinate] = reach[coordinate].max(required as u32);
                    }
                }
            }
        }
    }
    Ok(reach)
}

pub fn projective_reach(axes: BlurAxes, domain: SampleDomain) -> Result<[u32; 2], BlurLayoutError> {
    let matrix = axes.projective.ok_or(BlurLayoutError::Invalid)?;
    // Axis two reads the first pass. Its actual bilinear contributors must
    // be present before resolving the first axis's own source contributors.
    let second = projective_axis_reach(matrix, axes.axes[1], domain)?;
    let first = projective_axis_reach(matrix, axes.axes[0], domain.expanded(second)?)?;
    Ok([
        first[0].checked_add(second[0]).ok_or(BlurLayoutError::Range)?,
        first[1].checked_add(second[1]).ok_or(BlurLayoutError::Range)?,
    ])
}
