//! Shared renderer geometry; CPU-only raster/pixel execution stays here.
pub(crate) use desen_render_geometry::geom::Mat3;
pub use desen_render_geometry::geom::PixelRect;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplication_applies_right_operand_first() {
        let scale = Mat3::scale_translate(2.0, 2.0, 0.0, 0.0);
        let translate = Mat3::scale_translate(1.0, 1.0, 10.0, 0.0);
        assert_eq!(scale.mul(&translate).map(1.0, 1.0), [22.0, 2.0]);
        assert_eq!(translate.mul(&scale).map(1.0, 1.0), [12.0, 2.0]);
    }

    #[test]
    fn inverse_round_trips_projective_matrices() {
        let m = Mat3([1.0, 0.2, 3.0, -0.1, 0.9, 4.0, 0.001, 0.002, 1.0]);
        let inv = m.inverse().unwrap_or(Mat3::IDENTITY);
        let p = m.map_h(5.0, 7.0);
        let q = inv.map_h(p[0] / p[2], p[1] / p[2]);
        assert!((q[0] / q[2] - 5.0).abs() < 1e-9);
        assert!((q[1] / q[2] - 7.0).abs() < 1e-9);
        assert!(Mat3([0.0; 9]).inverse().is_none());
    }

    #[test]
    fn affine_matrices_are_normalized() {
        let m = Mat3::from_frame(&[2.0, 0.0, 4.0, 0.0, 2.0, 6.0, 0.0, 0.0, 2.0]);
        assert!(m.is_affine());
        assert_eq!(m.uniform_scale(), Some(1.0));
        assert_eq!(m.map(1.0, 1.0), [3.0, 4.0]);
    }

    #[test]
    fn outer_rect_covers_fractions() {
        assert_eq!(PixelRect::outer(0.5, 1.0, 2.25, 3.0), PixelRect::new(0, 1, 3, 3));
        assert!(PixelRect::outer(f64::NAN, 0.0, 1.0, 1.0).is_empty());
    }
}
