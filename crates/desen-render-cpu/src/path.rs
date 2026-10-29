//! Shared renderer geometry; CPU-only raster/pixel execution stays here.
pub(crate) use desen_render_geometry::path::*;

#[cfg(test)]
use crate::geom::{Mat3, PixelRect};
#[cfg(test)]
use desen_frame::Command;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{Mask, Rasterizer};
    use desen_frame::{FillRule, Point};

    fn frame() -> PixelRect {
        PixelRect::new(0, 0, 64, 64)
    }

    fn area(fl: &Flattener) -> f64 {
        let mut raster = Rasterizer::default();
        let mut mask = Mask::default();
        raster.fill(&fl.edges, fl.extent(), FillRule::NonZero, frame(), &mut mask);
        mask.data.iter().map(|c| f64::from(*c) / 255.0).sum()
    }

    #[test]
    fn circle_area_matches_within_tolerance() {
        let mut fl = Flattener::default();
        fl.begin(&Mat3::IDENTITY, frame());
        let r = normalize_radii(40.0, 40.0, [[20.0, 20.0]; 4]);
        rounded_rect(&mut fl, [10.0, 10.0, 50.0, 50.0], &r, false);
        // Chords lie inside the curve: at most the tolerance times the perimeter.
        let expected = std::f64::consts::PI * 400.0;
        let slack = TOLERANCE * std::f64::consts::PI * 40.0;
        let got = area(&fl);
        assert!(got <= expected + 0.05 && got >= expected - slack, "{got}");
    }

    #[test]
    fn quad_and_cubic_curves_flatten_within_tolerance() {
        // A parabola segment y = x²/32 from x = 0 to 32 closed by its chord.
        let mut fl = Flattener::default();
        fl.begin(&Mat3::IDENTITY, frame());
        fl.commands(&[
            Command::Move(Point { x: 0.0, y: 0.0 }),
            Command::Quad(Point { x: 16.0, y: 0.0 }, Point { x: 32.0, y: 32.0 }),
            Command::Close,
        ]);
        // Area between chord y = x and parabola: ∫ (x − x²/32) dx over 0..32.
        let expected = 32.0 * 32.0 / 2.0 - 32.0f64.powi(3) / 96.0;
        let got = area(&fl);
        assert!((got - expected).abs() < 3.0 * TOLERANCE * 32.0, "{got} vs {expected}");
        for e in &fl.edges {
            assert!(e.x0 >= 0.0 && e.x1 <= 64.0);
        }

        let mut cubic = Flattener::default();
        cubic.begin(&Mat3::IDENTITY, frame());
        cubic.commands(&[
            Command::Move(Point { x: 0.0, y: 0.0 }),
            Command::Cubic(
                Point { x: 16.0 / 3.0 * 2.0, y: 0.0 },
                Point { x: 32.0 - 32.0 / 3.0, y: 32.0 / 3.0 },
                Point { x: 32.0, y: 32.0 },
            ),
            Command::Close,
        ]);
        let got = area(&cubic);
        assert!((got - expected).abs() < 3.0 * TOLERANCE * 32.0, "{got} vs {expected}");
    }

    #[test]
    fn edges_left_of_bounds_project_onto_the_left_side() {
        let mut fl = Flattener::default();
        fl.begin(&Mat3::IDENTITY, frame());
        polygon(&mut fl, &[[-10.0, 0.0], [10.0, 0.0], [10.0, 10.0], [-10.0, 10.0]]);
        assert!((area(&fl) - 100.0).abs() < 1e-3);
    }

    #[test]
    fn edges_right_of_bounds_are_dropped_without_losing_coverage() {
        let mut fl = Flattener::default();
        fl.begin(&Mat3::IDENTITY, PixelRect::new(0, 0, 8, 8));
        polygon(&mut fl, &[[2.0, 2.0], [8.0, 2.0], [8.0, 6.0], [2.0, 6.0]]);
        assert_eq!(fl.edges.len(), 1);
        assert_eq!(fl.extent(), PixelRect::new(2, 2, 8, 6));
        assert!((area(&fl) - 24.0).abs() < 1e-3);

        fl.begin(&Mat3::IDENTITY, PixelRect::new(0, 0, 8, 8));
        polygon(&mut fl, &[[2.0, 2.0], [20.0, 2.0], [20.0, 6.0], [2.0, 6.0]]);
        assert!((area(&fl) - 24.0).abs() < 1e-3);
    }

    #[test]
    fn projective_contours_are_clipped_at_the_horizon() {
        let mut fl = Flattener::default();
        // w = 1 − x/20: the right half of this square is behind the viewer.
        let m = Mat3([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, -0.05, 0.0, 1.0]);
        fl.begin(&m, frame());
        polygon(&mut fl, &[[0.0, 0.0], [40.0, 0.0], [40.0, 10.0], [0.0, 10.0]]);
        assert!(!fl.edges.is_empty());
        assert!(fl.edges.iter().all(|e| e.x0.is_finite() && e.y0.is_finite()));
    }

    #[test]
    fn radii_scale_down_to_fit() {
        let r = normalize_radii(10.0, 100.0, [[10.0, 10.0], [10.0, 10.0], [0.0, 5.0], [-1.0, 3.0]]);
        assert_eq!(r[0], [5.0, 5.0]);
        assert_eq!(r[1], [5.0, 5.0]);
        assert_eq!(r[2], [0.0, 0.0]);
        assert_eq!(r[3], [0.0, 0.0]);
    }
}
