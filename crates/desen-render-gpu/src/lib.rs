//! Platform-independent Frame-to-GPU command generation.
#![forbid(unsafe_code)]
mod plan;
pub use plan::{Device, Encoder, ImageVertex, Op, Plan, PlanError, RenderError, Target, image_vertices};

mod quad;
pub use quad::{QuadError, QuadParams, clip_quad, image_quad, multiply, solid_quad};
pub const QUAD_METAL_SOURCE: &str = include_str!("quad.metal");

mod filters;
pub use filters::{FilterError, FilterMatrix, blend_code, filter_matrices};

mod gaussian;
pub use gaussian::{Gaussian, GaussianError};

mod blur_layout;
pub use blur_layout::{BlurAxes, BlurAxis, BlurLayout, BlurLayoutError};

mod projective;
pub use projective::{SampleDomain, projective_axis_reach, projective_gaussian_params, projective_reach};

mod primitive;
pub use desen_render_geometry::geom::PixelRect as PrimitiveBounds;
pub use primitive::{Glyphs, Primitive, PrimitiveError, prepare_primitive, validate_glyph};
