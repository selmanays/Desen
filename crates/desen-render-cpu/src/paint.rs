//! Shared pure renderer paint data and geometry.
pub(crate) use desen_render_geometry::paint::*;

#[cfg(test)]
use crate::geom::Mat3;
#[cfg(test)]
use desen_frame::{Gradient, GradientKind, GradientStop, Paint, Rgba8};

#[cfg(test)]
mod tests {
    use super::*;
    use desen_frame::Point;

    #[test]
    fn div255_rounds_exactly() {
        for v in 0..=(255 * 255) {
            let expected = ((f64::from(v) / 255.0) + 0.5).floor() as u32;
            assert_eq!(div255(v), expected, "{v}");
        }
    }

    fn stops() -> Vec<GradientStop> {
        vec![
            GradientStop { at: 0.0, color: Rgba8::new(255, 0, 0, 255) },
            GradientStop { at: 1.0, color: Rgba8::new(0, 0, 255, 255) },
        ]
    }

    #[test]
    fn linear_gradient_interpolates_and_extends() {
        let paint = Paint::Gradient(Gradient {
            stops: stops(),
            kind: GradientKind::Linear { from: Point { x: 0.0, y: 0.0 }, to: Point { x: 10.0, y: 0.0 } },
        });
        let shader = Shader::new(&paint, &Mat3::IDENTITY).unwrap();
        assert_eq!(shader.at(-5, 0), [255, 0, 0, 255]);
        assert_eq!(shader.at(20, 3), [0, 0, 255, 255]);
        // Pixel 4's centre is t = 0.45.
        assert_eq!(shader.at(4, 0), [140, 0, 115, 255]);
    }

    #[test]
    fn radial_gradient_follows_distance() {
        let paint = Paint::Gradient(Gradient {
            stops: stops(),
            kind: GradientKind::Radial { center: Point { x: 0.5, y: 0.5 }, radius: 10.0 },
        });
        let shader = Shader::new(&paint, &Mat3::IDENTITY).unwrap();
        assert_eq!(shader.at(0, 0), [255, 0, 0, 255]);
        assert_eq!(shader.at(5, 0), [128, 0, 128, 255]);
        assert_eq!(shader.at(0, 12), [0, 0, 255, 255]);
    }

    #[test]
    fn turns_run_clockwise_from_the_top() {
        assert_eq!(turns_from_top(0.0, -1.0), 0.0);
        assert_eq!(turns_from_top(1.0, 0.0), 0.25);
        assert_eq!(turns_from_top(0.0, 1.0), 0.5);
        assert_eq!(turns_from_top(-1.0, 0.0), 0.75);
        assert_eq!(turns_from_top(0.0, 0.0), 0.0);
        for i in 0..720 {
            let a = f64::from(i) * 0.5 + 0.25;
            let (dx, dy) = ((a.to_radians()).sin() * 3.0, -(a.to_radians()).cos() * 3.0);
            let t = turns_from_top(dx, dy);
            assert!((t - a / 360.0).abs() < 1e-12, "{a}: {t}");
        }
    }

    #[test]
    fn angular_gradient_starts_at_its_start_angle() {
        let paint = |start| {
            Paint::Gradient(Gradient {
                stops: stops(),
                kind: GradientKind::Angular { center: Point { x: 10.0, y: 10.0 }, start },
            })
        };
        let (from_top, from_right) = (paint(0.0), paint(450.0));
        let top = Shader::new(&from_top, &Mat3::IDENTITY).unwrap();
        // Just right of the top is near t = 0, just left of it near t = 1.
        assert!(top.at(10, 0)[0] > 250);
        assert!(top.at(9, 0)[2] > 250);
        // The two pixels either side of straight down sit symmetrically
        // around halfway.
        let (a, b) = (top.at(9, 19), top.at(10, 19));
        assert!(a[0] < b[0] && (i32::from(a[0]) + i32::from(b[0]) - 255).abs() <= 1, "{a:?} {b:?}");
        let right = Shader::new(&from_right, &Mat3::IDENTITY).unwrap();
        assert!(right.at(19, 10)[0] > 250);
        assert!(right.at(19, 9)[2] > 250);
    }

    #[test]
    fn interpolation_is_premultiplied() {
        let paint = Paint::Gradient(Gradient {
            stops: vec![
                GradientStop { at: 0.0, color: Rgba8::new(255, 255, 255, 255) },
                GradientStop { at: 1.0, color: Rgba8::new(0, 0, 0, 0) },
            ],
            kind: GradientKind::Linear { from: Point { x: 0.0, y: 0.0 }, to: Point { x: 1.0, y: 0.0 } },
        });
        let shader = Shader::new(&paint, &Mat3::scale_translate(10.0, 10.0, 0.0, 0.0)).unwrap();
        // Halfway: premultiplied white at half alpha, not grey.
        assert_eq!(shader.at(4, 0)[3], shader.at(4, 0)[0]);
    }
}
