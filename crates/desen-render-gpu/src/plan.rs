//! Pure GPU pass planning. The platform bridge owns devices, shaders,
//! texture allocation, command submission and completion fences.

use desen_frame::{
    Backdrop, Blend, Clip, Filter, Frame, ImagePart, Layer, Part, PartKind, Rect, Resource, Sampling, Size,
    Transform,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target(pub u32);

/// A local-space image vertex. The current layer transform remains a
/// projective 3x3 uniform; the bridge must interpolate UVs perspectively.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op<'f> {
    Upload(&'f Resource),
    BeginFrame {
        size: Size,
        damage: &'f [Rect],
        full: bool,
    },
    BeginLayer {
        id: u64,
        transform: Transform,
        target: Target,
        parent: Target,
        isolated: bool,
    },
    Backdrop {
        source: Target,
        target: Target,
        effect: Backdrop,
    },
    Draw {
        target: Target,
        part: &'f Part,
    },
    Image {
        target: Target,
        id: u64,
        resource: u64,
        vertices: [ImageVertex; 6],
        source: Rect,
        sampling: Sampling,
        addressing: desen_frame::ImageAddress,
    },
    Clip {
        target: Target,
        clip: Clip,
    },
    Filters {
        target: Target,
        filters: &'f [Filter],
    },
    Blur {
        target: Target,
        radius: f32,
    },
    AlphaMask {
        target: Target,
        mask: Target,
    },
    Opacity {
        target: Target,
        opacity: f32,
    },
    Composite {
        source: Target,
        target: Target,
        opacity: f32,
        blend: Blend,
    },
    EndLayer {
        id: u64,
        target: Target,
    },
    EndFrame,
    Release(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResourceKind {
    Glyph,
    Image(Size),
    Media(Size),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanError {
    DuplicateResource(u64),
    MissingResource(u64),
    WrongResourceKind(u64),
    InvalidImage(u64),
    NonFinite,
    TooManyTargets,
}

/// A complete submission, borrowed from exactly one immutable Frame.
/// Target 0 is the caller's presentation target. Other target numbers are
/// transient texture slots, never authored part/resource identities.
#[derive(Debug)]
pub struct Plan<'f> {
    pub ops: Vec<Op<'f>>,
    pub targets: u32,
    next_resources: BTreeMap<u64, ResourceKind>,
    size: Size,
}

#[derive(Debug, Default)]
pub struct Encoder {
    resources: BTreeMap<u64, ResourceKind>,
    size: Option<Size>,
}

impl Encoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn invalidate(&mut self) {
        self.size = None;
    }

    /// No state changes until the platform has submitted this plan.
    pub fn prepare<'f>(&self, frame: &'f Frame) -> Result<Plan<'f>, PlanError> {
        let mut resources = self.resources.clone();
        let mut ops = Vec::new();
        for resource in &frame.resources.add {
            let id = resource.id();
            if resources.contains_key(&id) {
                return Err(PlanError::DuplicateResource(id));
            }
            let kind = match resource {
                Resource::Glyph(_) => ResourceKind::Glyph,
                Resource::Image(image) => {
                    let bytes = (image.width as usize)
                        .checked_mul(image.height as usize)
                        .and_then(|n| n.checked_mul(4));
                    if image.width == 0 || image.height == 0 || bytes != Some(image.pixels.len()) {
                        return Err(PlanError::InvalidImage(id));
                    }
                    ResourceKind::Image(Size { width: image.width, height: image.height })
                }
                Resource::Media(media) => {
                    if media.width == 0 || media.height == 0 {
                        return Err(PlanError::InvalidImage(id));
                    }
                    ResourceKind::Media(Size { width: media.width, height: media.height })
                }
            };
            resources.insert(id, kind);
            ops.push(Op::Upload(resource));
        }
        ops.push(Op::BeginFrame {
            size: frame.size,
            damage: &frame.damage,
            full: self.size != Some(frame.size),
        });
        let mut next_target = 1u32;
        let mut steps = vec![Step::Enter { layer: &frame.root, parent: Target(0), mask: None }];
        while let Some(step) = steps.pop() {
            match step {
                Step::Enter { layer, parent, mask } => {
                    finite_layer(layer)?;
                    let isolated = mask.is_some()
                        || layer.opacity != 1.0
                        || layer.blend != Blend::Normal
                        || layer.blur > 0.0
                        || !layer.filters.is_empty()
                        || layer.clip.is_some()
                        || layer.mask.is_some()
                        || layer.backdrop.is_some();
                    let target = if let Some(mask) = mask {
                        mask
                    } else if isolated {
                        allocate(&mut next_target)?
                    } else {
                        parent
                    };
                    ops.push(Op::BeginLayer {
                        id: layer.id,
                        transform: layer.transform,
                        target,
                        parent,
                        isolated,
                    });
                    if let Some(effect) = layer.backdrop {
                        ops.push(Op::Backdrop { source: parent, target, effect });
                    }
                    steps.push(Step::AfterParts { layer, target, parent, isolated, mask });
                    for part in layer.parts.iter().rev() {
                        match &part.kind {
                            PartKind::Layer(child) => {
                                steps.push(Step::Enter { layer: child, parent: target, mask: None })
                            }
                            _ => steps.push(Step::Draw { part, target }),
                        }
                    }
                }
                Step::Draw { part, target } => match &part.kind {
                    PartKind::Image(image) => {
                        let size = match resources.get(&image.image) {
                            Some(ResourceKind::Image(size) | ResourceKind::Media(size)) => *size,
                            Some(ResourceKind::Glyph) => {
                                return Err(PlanError::WrongResourceKind(image.image));
                            }
                            None => return Err(PlanError::MissingResource(image.image)),
                        };
                        ops.push(Op::Image {
                            target,
                            id: part.id,
                            resource: image.image,
                            vertices: image_vertices(image, size)?,
                            source: image.source,
                            sampling: image.sampling,
                            addressing: image.addressing,
                        });
                    }
                    PartKind::Text(text) => {
                        for glyph in &text.glyphs {
                            match resources.get(&glyph.glyph) {
                                Some(ResourceKind::Glyph) => {}
                                Some(_) => return Err(PlanError::WrongResourceKind(glyph.glyph)),
                                None => return Err(PlanError::MissingResource(glyph.glyph)),
                            }
                        }
                        ops.push(Op::Draw { target, part });
                    }
                    _ => ops.push(Op::Draw { target, part }),
                },
                Step::AfterParts { layer, target, parent, isolated, mask } => {
                    // Spec 09 §3.2.11: clip -> filters -> blur -> mask ->
                    // opacity/blend. Mask rendering starts after blur.
                    if let Some(clip) = layer.clip {
                        ops.push(Op::Clip { target, clip });
                    }
                    if !layer.filters.is_empty() {
                        ops.push(Op::Filters { target, filters: &layer.filters });
                    }
                    if layer.blur > 0.0 {
                        ops.push(Op::Blur { target, radius: layer.blur });
                    }
                    steps.push(Step::Close { layer, target, parent, isolated, mask });
                    if let Some(alpha) = layer.mask.as_deref() {
                        let mask_target = allocate(&mut next_target)?;
                        // The mask is rendered in the layer's current space,
                        // into a detached target, never composited as color.
                        steps.push(Step::ApplyMask { target, mask: mask_target });
                        steps.push(Step::Enter { layer: alpha, parent: target, mask: Some(mask_target) });
                    }
                }
                Step::ApplyMask { target, mask } => ops.push(Op::AlphaMask { target, mask }),
                Step::Close { layer, target, parent, isolated, mask } => {
                    if mask.is_some() && layer.opacity != 1.0 {
                        ops.push(Op::Opacity { target, opacity: layer.opacity });
                    }
                    if isolated && mask.is_none() {
                        ops.push(Op::Composite {
                            source: target,
                            target: parent,
                            opacity: layer.opacity,
                            blend: layer.blend,
                        });
                    }
                    ops.push(Op::EndLayer { id: layer.id, target });
                }
            }
        }
        ops.push(Op::EndFrame);
        for id in &frame.resources.remove {
            resources.remove(id);
            ops.push(Op::Release(*id));
        }
        Ok(Plan { ops, targets: next_target, next_resources: resources, size: frame.size })
    }

    /// The platform bridge consumes commands synchronously and owns any
    /// copies needed until a native completion fence. Encoder state advances
    /// only after successful submission, so failures can retry all uploads.
    pub fn render<D: Device>(&mut self, frame: &Frame, device: &mut D) -> Result<(), RenderError<D::Error>> {
        let plan = self.prepare(frame).map_err(RenderError::Plan)?;
        device.submit(&plan).map_err(RenderError::Device)?;
        self.submitted(plan);
        Ok(())
    }

    /// Call only after successful device submission. Failed submissions may
    /// retry the same immutable Frame with all uploads still present.
    fn submitted(&mut self, plan: Plan<'_>) {
        self.resources = plan.next_resources;
        self.size = Some(plan.size);
    }
}

fn allocate(next: &mut u32) -> Result<Target, PlanError> {
    let target = Target(*next);
    *next = next.checked_add(1).ok_or(PlanError::TooManyTargets)?;
    Ok(target)
}

enum Step<'f> {
    Enter { layer: &'f Layer, parent: Target, mask: Option<Target> },
    Draw { part: &'f Part, target: Target },
    AfterParts { layer: &'f Layer, target: Target, parent: Target, isolated: bool, mask: Option<Target> },
    ApplyMask { target: Target, mask: Target },
    Close { layer: &'f Layer, target: Target, parent: Target, isolated: bool, mask: Option<Target> },
}

fn finite_rect(rect: Rect) -> bool {
    [rect.x, rect.y, rect.width, rect.height, rect.x + rect.width, rect.y + rect.height]
        .iter()
        .all(|n| n.is_finite())
}

fn finite_layer(layer: &Layer) -> Result<(), PlanError> {
    if !layer.transform.iter().all(|n| n.is_finite())
        || !layer.opacity.is_finite()
        || !layer.blur.is_finite()
        || layer.filters.iter().any(|f| !f.amount.is_finite())
        || layer.clip.is_some_and(|c| {
            !finite_rect(c.rect) || c.radii.iter().any(|r| !r.x.is_finite() || !r.y.is_finite())
        })
        || layer
            .backdrop
            .is_some_and(|b| !finite_rect(b.rect) || !b.blur.is_finite() || !b.saturation.is_finite())
    {
        return Err(PlanError::NonFinite);
    }
    Ok(())
}

pub fn image_vertices(image: &ImagePart, size: Size) -> Result<[ImageVertex; 6], PlanError> {
    if size.width == 0 || size.height == 0 || !finite_rect(image.source) || !finite_rect(image.dest) {
        return Err(PlanError::InvalidImage(image.image));
    }
    let s = image.source;
    let d = image.dest;
    let (w, h) = (size.width as f32, size.height as f32);
    let vertex = |x, y, u, v| ImageVertex { position: [x, y], uv: [u / w, v / h] };
    let a = vertex(d.x, d.y, s.x, s.y);
    let b = vertex(d.x + d.width, d.y, s.x + s.width, s.y);
    let c = vertex(d.x + d.width, d.y + d.height, s.x + s.width, s.y + s.height);
    let e = vertex(d.x, d.y + d.height, s.x, s.y + s.height);
    Ok([a, b, c, a, c, e])
}

/// Implemented in a native platform bridge, outside the safe renderer crate.
/// A successful submission promises to execute the full plan in order.
pub trait Device {
    type Error;
    fn submit(&mut self, plan: &Plan<'_>) -> Result<(), Self::Error>;
}

#[derive(Debug)]
pub enum RenderError<E> {
    Plan(PlanError),
    Device(E),
}
