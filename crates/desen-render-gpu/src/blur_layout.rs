//! Sampling dependencies for affine Gaussian layers and actual backdrop reads.
//! Target storage includes actual off-viewport contributors; its visible
//! crop remains the Frame's physical pixel extent. No authored size changes.
use crate::{Gaussian, Op, Plan, SampleDomain, multiply};
use desen_frame::{Size, Transform};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlurLayoutError {
    Invalid,
    Projective,
    Backdrop,
    Range,
    Allocation,
}

#[derive(Debug, Clone, Copy)]
pub struct BlurAxis {
    pub sigma: f64,
    pub direction: [f32; 2],
}
#[derive(Debug, Clone, Copy)]
pub struct BlurAxes {
    pub axes: [BlurAxis; 2],
    pub margin: [u32; 2],
    pub projective: Option<Transform>,
}

impl BlurAxes {
    pub fn new(radius: f32, matrix: Transform) -> Result<Self, BlurLayoutError> {
        if !radius.is_finite() || radius < 0.0 || !matrix.iter().all(|v| v.is_finite()) {
            return Err(BlurLayoutError::Invalid);
        }
        if radius == 0.0 {
            return Ok(Self {
                axes: [BlurAxis { sigma: 0.0, direction: [0.0; 2] }; 2],
                margin: [0; 2],
                projective: None,
            });
        }
        // An affine map has constant Gaussian axes. A true projective map
        // needs its local sampling domain, not an invented global scale.
        if matrix[6] != 0.0 || matrix[7] != 0.0 {
            crate::quad::inverse(matrix).map_err(|_| BlurLayoutError::Invalid)?;
            let sigma = f64::from(radius) * 0.5;
            Gaussian::new(sigma).map_err(|_| BlurLayoutError::Range)?;
            return Ok(Self {
                axes: [BlurAxis { sigma, direction: [1.0, 0.0] }, BlurAxis { sigma, direction: [0.0, 1.0] }],
                margin: [0; 2],
                projective: Some(matrix),
            });
        }
        if matrix[8] == 0.0 {
            return Err(BlurLayoutError::Invalid);
        }
        let w = f64::from(matrix[8]);
        let vectors = [
            [f64::from(matrix[0]) / w, f64::from(matrix[3]) / w],
            [f64::from(matrix[1]) / w, f64::from(matrix[4]) / w],
        ];
        let mut axes = [BlurAxis { sigma: 0.0, direction: [0.0; 2] }; 2];
        let mut support = [0.0_f64; 2];
        let mut interpolation = [0_u32; 2];
        for (index, vector) in vectors.into_iter().enumerate() {
            let length = vector[0].hypot(vector[1]);
            if !length.is_finite() {
                return Err(BlurLayoutError::Range);
            }
            let sigma = f64::from(radius) * 0.5 * length;
            let kernel = Gaussian::new(sigma).map_err(|_| BlurLayoutError::Range)?;
            let direction = if length == 0.0 {
                [0.0; 2]
            } else {
                [(vector[0] / length) as f32, (vector[1] / length) as f32]
            };
            for component in 0..2 {
                support[component] += f64::from(kernel.radius()) * f64::from(direction[component]).abs();
                // Each non-axis-aligned interpolation can read one extra
                // source texel along this component. Count those real taps.
                if kernel.radius() > 0 && direction[component] != 0.0 && direction[component].abs() != 1.0 {
                    interpolation[component] += 1;
                }
            }
            axes[index] = BlurAxis { sigma, direction };
        }
        let mut margin = [0_u32; 2];
        for component in 0..2 {
            let value = support[component].ceil();
            if !value.is_finite() || value > f64::from(u32::MAX) {
                return Err(BlurLayoutError::Range);
            }
            margin[component] =
                (value as u32).checked_add(interpolation[component]).ok_or(BlurLayoutError::Range)?;
        }
        Ok(Self { axes, margin, projective: None })
    }
}

#[derive(Debug)]
pub struct BlurLayout {
    pub visible: Size,
    pub storage: Size,
    pub origin: [u32; 2],
    pub kernels: BTreeMap<usize, BlurAxes>,
}

impl BlurLayout {
    pub fn prepare(plan: &Plan<'_>) -> Result<Self, BlurLayoutError> {
        Self::prepare_with(plan, crate::projective_reach)
    }
    pub fn prepare_with<E: From<BlurLayoutError>>(
        plan: &Plan<'_>,
        mut projective: impl FnMut(BlurAxes, SampleDomain) -> Result<[u32; 2], E>,
    ) -> Result<Self, E> {
        let visible = plan
            .ops
            .iter()
            .find_map(|op| match op {
                Op::BeginFrame { size, .. } => Some(*size),
                _ => None,
            })
            .ok_or(BlurLayoutError::Invalid)?;
        let mut stack = vec![[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]];
        let mut kernels = BTreeMap::new();
        for (index, op) in plan.ops.iter().enumerate() {
            match op {
                Op::BeginLayer { transform, .. } => {
                    let parent = *stack.last().ok_or(BlurLayoutError::Invalid)?;
                    stack.push(multiply(parent, *transform).map_err(|_| BlurLayoutError::Invalid)?);
                }
                Op::EndLayer { .. } => {
                    if stack.len() <= 1 {
                        return Err(BlurLayoutError::Invalid.into());
                    }
                    stack.pop();
                }
                Op::Blur { radius, .. } => {
                    kernels.insert(
                        index,
                        BlurAxes::new(*radius, *stack.last().ok_or(BlurLayoutError::Invalid)?)?,
                    );
                }
                Op::Backdrop { effect, .. } => {
                    kernels.insert(
                        index,
                        BlurAxes::new(effect.blur, *stack.last().ok_or(BlurLayoutError::Invalid)?)?,
                    );
                }
                Op::Draw { part, .. } => {
                    if let desen_frame::PartKind::Rect(rect) = &part.kind {
                        let radius = rect.shadows.iter().map(|s| s.blur).fold(0.0f32, f32::max);
                        if radius > 0.0 {
                            kernels.insert(
                                index,
                                BlurAxes::new(radius, *stack.last().ok_or(BlurLayoutError::Invalid)?)?,
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        if stack.len() != 1 {
            return Err(BlurLayoutError::Invalid.into());
        }
        let count = usize::try_from(plan.targets).map_err(|_| BlurLayoutError::Range)?;
        if count == 0 {
            return Err(BlurLayoutError::Invalid.into());
        }
        let mut need = Vec::new();
        need.try_reserve_exact(count).map_err(|_| BlurLayoutError::Allocation)?;
        need.resize(count, [0_u32; 2]);
        let mut origin = [0_u32; 2];
        // Reverse dataflow follows the actual operations. Sibling blurs do
        // not add their radii; only consecutive sampling dependencies do.
        for (index, op) in plan.ops.iter().enumerate().rev() {
            match op {
                Op::Blur { target, .. } => {
                    let required = need.get_mut(target.0 as usize).ok_or(BlurLayoutError::Invalid)?;
                    let kernel = kernels.get_mut(&index).ok_or(BlurLayoutError::Invalid)?;
                    if kernel.projective.is_some() {
                        kernel.margin = projective(
                            *kernel,
                            SampleDomain { origin: [0; 2], size: visible }.expanded(*required)?,
                        )?;
                    }
                    let margin = kernel.margin;
                    for axis in 0..2 {
                        required[axis] =
                            required[axis].checked_add(margin[axis]).ok_or(BlurLayoutError::Range)?;
                        origin[axis] = origin[axis].max(required[axis]);
                    }
                }
                Op::Backdrop { source, target, .. } => {
                    let required = *need.get(target.0 as usize).ok_or(BlurLayoutError::Invalid)?;
                    let kernel = kernels.get_mut(&index).ok_or(BlurLayoutError::Invalid)?;
                    if kernel.projective.is_some() {
                        kernel.margin = projective(
                            *kernel,
                            SampleDomain { origin: [0; 2], size: visible }.expanded(required)?,
                        )?;
                    }
                    let margin = kernel.margin;
                    let source = need.get_mut(source.0 as usize).ok_or(BlurLayoutError::Invalid)?;
                    for axis in 0..2 {
                        let sampled =
                            required[axis].checked_add(margin[axis]).ok_or(BlurLayoutError::Range)?;
                        source[axis] = source[axis].max(sampled);
                        origin[axis] = origin[axis].max(source[axis]);
                    }
                }
                Op::Draw { target, .. } if kernels.contains_key(&index) => {
                    let required = *need.get(target.0 as usize).ok_or(BlurLayoutError::Invalid)?;
                    let kernel = kernels.get_mut(&index).ok_or(BlurLayoutError::Invalid)?;
                    if kernel.projective.is_some() {
                        kernel.margin = projective(
                            *kernel,
                            SampleDomain { origin: [0; 2], size: visible }.expanded(required)?,
                        )?;
                    }
                    for axis in 0..2 {
                        origin[axis] = origin[axis].max(
                            required[axis].checked_add(kernel.margin[axis]).ok_or(BlurLayoutError::Range)?,
                        );
                    }
                }
                Op::Composite { source, target, .. } => {
                    let required = *need.get(target.0 as usize).ok_or(BlurLayoutError::Invalid)?;
                    let source = need.get_mut(source.0 as usize).ok_or(BlurLayoutError::Invalid)?;
                    for axis in 0..2 {
                        source[axis] = source[axis].max(required[axis]);
                        origin[axis] = origin[axis].max(source[axis]);
                    }
                }
                Op::AlphaMask { target, mask } => {
                    let required = *need.get(target.0 as usize).ok_or(BlurLayoutError::Invalid)?;
                    let mask = need.get_mut(mask.0 as usize).ok_or(BlurLayoutError::Invalid)?;
                    for axis in 0..2 {
                        mask[axis] = mask[axis].max(required[axis]);
                        origin[axis] = origin[axis].max(mask[axis]);
                    }
                }
                _ => {}
            }
        }
        let width = origin[0]
            .checked_mul(2)
            .and_then(|padding| visible.width.checked_add(padding))
            .ok_or(BlurLayoutError::Range)?;
        let height = origin[1]
            .checked_mul(2)
            .and_then(|padding| visible.height.checked_add(padding))
            .ok_or(BlurLayoutError::Range)?;
        Ok(Self { visible, storage: Size { width, height }, origin, kernels })
    }

    pub fn transform(&self, matrix: Transform) -> Result<Transform, BlurLayoutError> {
        multiply([1.0, 0.0, self.origin[0] as f32, 0.0, 1.0, self.origin[1] as f32, 0.0, 0.0, 1.0], matrix)
            .map_err(|_| BlurLayoutError::Range)
    }
}

#[cfg(test)]
mod backdrop_tests {
    use super::*;
    use crate::Encoder;
    use desen_frame::{Backdrop, Frame, Layer, Part, PartKind, Rect, Resources};

    #[test]
    fn sequential_backdrops_follow_the_real_parent_sampling_dependency() -> Result<(), &'static str> {
        let mut root = Layer::plain(1);
        for id in [2, 3] {
            let mut child = Layer::plain(id);
            child.backdrop = Some(Backdrop {
                rect: Rect::new(0.0, 0.0, 4.0, 4.0),
                radii: desen_frame::NO_RADII,
                blur: 2.0,
                saturation: 1.0,
            });
            root.parts.push(Part { id: id + 10, kind: PartKind::Layer(Box::new(child)) });
        }
        let frame = Frame {
            size: Size { width: 4, height: 4 },
            root,
            resources: Resources::default(),
            damage: vec![],
        };
        let plan = Encoder::new().prepare(&frame).map_err(|_| "native frame plan")?;
        let layout = BlurLayout::prepare(&plan).map_err(|_| "real backdrop sampling must be supported")?;
        assert_eq!(
            layout.origin,
            [6, 6],
            "the second backdrop samples the already composited first backdrop"
        );
        assert_eq!(layout.storage, Size { width: 16, height: 16 });
        assert_eq!(layout.kernels.len(), 2);
        Ok(())
    }

    #[test]
    fn zero_radius_backdrop_keeps_a_projective_shape_without_invented_gaussian_axes()
    -> Result<(), &'static str> {
        let matrix = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.125, 0.0, 1.0];
        let axes = BlurAxes::new(0.0, matrix)
            .map_err(|_| "a zero-radius backdrop has no spatial sampling dependency")?;
        assert_eq!(axes.margin, [0, 0]);
        assert!(axes.axes.iter().all(|axis| axis.sigma == 0.0));
        assert_eq!(matrix[6], 0.125, "the original homography is not replaced with an affine one");
        Ok(())
    }
}

#[cfg(test)]
mod projective_tests {
    use super::*;
    use crate::Encoder;
    use desen_frame::*;
    fn frame(backdrop: bool, g: f32) -> Frame {
        let mut child = Layer::plain(801);
        child.transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, g, 0.0, 1.0];
        if backdrop {
            child.backdrop = Some(Backdrop {
                rect: Rect::new(0.0, 0.0, 8.0, 8.0),
                radii: NO_RADII,
                blur: 2.0,
                saturation: 1.0,
            });
        } else {
            child.blur = 2.0;
        }
        let mut root = Layer::plain(800);
        root.parts.push(Part { id: 802, kind: PartKind::Layer(Box::new(child)) });
        Frame { size: Size { width: 4, height: 4 }, root, resources: Resources::default(), damage: vec![] }
    }
    #[test]
    fn projective_gaussian_resolves_the_real_nonlocal_source_domain() {
        let source = frame(false, 0.125);
        let encoder = Encoder::new();
        let plan = encoder.prepare(&source).expect("valid projective Frame");
        let layout =
            BlurLayout::prepare(&plan).expect("resolve local Gaussian sources through real homography");
        assert_eq!(layout.visible, source.size);
        assert!(layout.origin[0] > 0 && layout.origin[1] > 0);
        assert_eq!(layout.storage.width, source.size.width + layout.origin[0] * 2);
        assert_eq!(layout.storage.height, source.size.height + layout.origin[1] * 2);
        let kernel = layout.kernels.values().next().expect("actual layer blur");
        assert_eq!(kernel.axes[0].sigma, 1.0);
        assert_eq!(kernel.axes[1].sigma, 1.0);
        assert!(kernel.margin[0] > 3, "a real local tap reaches farther than the guessed identity scale");
    }
    #[test]
    fn projective_backdrop_horizon_keeps_only_real_front_plane_sources() {
        let source = frame(true, 0.5);
        let encoder = Encoder::new();
        let plan = encoder.prepare(&source).expect("valid horizon-crossing Frame");
        let layout = BlurLayout::prepare(&plan)
            .expect("clip discrete taps at their actual receiving/forward horizons");
        assert_eq!(layout.visible, source.size);
        assert!(
            layout.kernels.values().all(|kernel| kernel.axes[0].sigma == 1.0 && kernel.axes[1].sigma == 1.0)
        );
        assert!(layout.storage.width > source.size.width);
        assert!(layout.storage.height > source.size.height);
    }
}
