//! Border patterns measured along each side's centre line (schema/02 PA4).

use crate::geom::Mat3;
use crate::path::{self, Radii};
use desen_frame::BorderStyle;

type Pt = [f64; 2];

#[derive(Debug)]
pub struct Pattern {
    style: BorderStyle,
    width: f64,
    inverse: Mat3,
    points: Vec<Pt>,
    lengths: Vec<f64>,
    straight_axis: Option<(usize, f64, f64)>,
}

impl Pattern {
    /// Layer-space centreline; consumers generate their own real coverage.
    pub fn points(&self) -> &[[f64; 2]] {
        &self.points
    }

    pub fn new(
        style: BorderStyle,
        side: usize,
        rect: [f64; 4],
        radii: &Radii,
        widths: [f64; 4],
        transform: &Mat3,
    ) -> Option<Self> {
        if style == BorderStyle::Solid || widths[side] == 0.0 {
            return None;
        }
        let inverse = transform.inverse()?;
        let [x0, y0, x1, y1] = rect;
        let [wt, wr, wb, wl] = widths;
        let mid = [x0 + wl / 2.0, y0 + wt / 2.0, x1 - wr / 2.0, y1 - wb / 2.0];
        let shrink = |r: Pt, x: f64, y: f64| [(r[0] - x / 2.0).max(0.0), (r[1] - y / 2.0).max(0.0)];
        let r = path::normalize_radii(
            (mid[2] - mid[0]).max(0.0),
            (mid[3] - mid[1]).max(0.0),
            [
                shrink(radii[0], wl, wt),
                shrink(radii[1], wr, wt),
                shrink(radii[2], wr, wb),
                shrink(radii[3], wl, wb),
            ],
        );
        // Rotate every side to a left-to-right top edge. Its two half-corners
        // meet the neighbouring sides; each side starts its own pattern.
        let (a, b, ra, rb, unrotate): (Pt, Pt, Pt, Pt, fn(Pt) -> Pt) = match side {
            0 => ([mid[0], mid[1]], [mid[2], mid[1]], r[0], r[1], |p| p),
            1 => ([mid[1], -mid[2]], [mid[3], -mid[2]], [r[1][1], r[1][0]], [r[2][1], r[2][0]], |p| {
                [-p[1], p[0]]
            }),
            2 => ([-mid[2], -mid[3]], [-mid[0], -mid[3]], r[2], r[3], |p| [-p[0], -p[1]]),
            _ => ([-mid[3], mid[0]], [-mid[1], mid[0]], [r[3][1], r[3][0]], [r[0][1], r[0][0]], |p| {
                [p[1], -p[0]]
            }),
        };
        let mut points = Vec::new();
        let scale = transform.local_scale((x0 + x1) / 2.0, (y0 + y1) / 2.0).unwrap_or(1.0);
        let own = widths[side];
        let previous = widths[(side + 3) % 4];
        let next = widths[(side + 1) % 4];
        if ra[0] > 0.0 && ra[1] > 0.0 {
            let centre = [a[0] + ra[0], a[1] + ra[1]];
            let angle =
                join_angle(centre, ra, [a[0] - previous / 2.0, a[1] - own / 2.0], own, previous, true);
            arc(&mut points, centre, ra, angle, 6.0 * std::f64::consts::FRAC_PI_4, scale);
        } else {
            let extension = [wl, wt, wr, wb][side] / 2.0;
            points.push([a[0] - extension, a[1]]);
        }
        if rb[0] > 0.0 && rb[1] > 0.0 {
            points.push([b[0] - rb[0], b[1]]);
            let centre = [b[0] - rb[0], b[1] + rb[1]];
            let angle = join_angle(centre, rb, [b[0] + next / 2.0, b[1] - own / 2.0], own, next, false);
            arc(&mut points, centre, rb, 6.0 * std::f64::consts::FRAC_PI_4, angle, scale);
        } else {
            let extension = [wr, wb, wl, wt][side] / 2.0;
            points.push([b[0] + extension, b[1]]);
        }
        for p in &mut points {
            *p = unrotate(*p);
        }
        let mut lengths = vec![0.0];
        for pair in points.windows(2) {
            let last = lengths.last().copied().unwrap_or(0.0);
            lengths.push(last + distance(pair[0], pair[1]).sqrt());
        }
        let straight_axis = if transform.is_axis_aligned() && path::radii_are_zero(&r) {
            let axis = side % 2;
            let direction = if side < 2 { 1.0 } else { -1.0 };
            points.first().map(|p| (axis, p[axis], direction))
        } else {
            None
        };
        Some(Self { style, width: widths[side], inverse, points, lengths, straight_axis })
    }

    /// Pattern coverage uses the same device samples regardless of damage.
    /// Work is bounded by visible pixels, even for subpixel pattern periods.
    pub fn coverage(&self, x: i32, y: i32) -> u8 {
        if self.style == BorderStyle::Dashed
            && let Some((axis, start, direction)) = self.straight_axis
        {
            let a = self.inverse.map(f64::from(x), f64::from(y))[axis];
            let b = self.inverse.map(f64::from(x + 1), f64::from(y + 1))[axis];
            let a = (a - start) * direction;
            let b = (b - start) * direction;
            let lo = a.min(b);
            let hi = a.max(b);
            let integral = |t: f64| {
                let period = self.width * 5.0;
                let on = self.width * 3.0;
                (t / period).floor() * on + t.rem_euclid(period).min(on)
            };
            return ((integral(hi) - integral(lo)) / (hi - lo) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        const SAMPLES: u32 = 8;
        let mut covered = 0;
        for sy in 0..SAMPLES {
            for sx in 0..SAMPLES {
                let px = f64::from(x) + (f64::from(sx) + 0.5) / f64::from(SAMPLES);
                let py = f64::from(y) + (f64::from(sy) + 0.5) / f64::from(SAMPLES);
                let [lx, ly, w] = self.inverse.map_h(px, py);
                if w > 0.0 && self.contains([lx / w, ly / w]) {
                    covered += 1;
                }
            }
        }
        ((covered * 255 + SAMPLES * SAMPLES / 2) / (SAMPLES * SAMPLES)) as u8
    }

    fn contains(&self, p: Pt) -> bool {
        let mut best = f64::INFINITY;
        let mut along = 0.0;
        for (i, pair) in self.points.windows(2).enumerate() {
            let [a, b] = [pair[0], pair[1]];
            let d = [b[0] - a[0], b[1] - a[1]];
            let length_squared = d[0] * d[0] + d[1] * d[1];
            if length_squared == 0.0 {
                continue;
            }
            let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / length_squared).clamp(0.0, 1.0);
            let nearest = [a[0] + t * d[0], a[1] + t * d[1]];
            let dist = distance(p, nearest);
            if dist < best {
                best = dist;
                along = self.lengths[i] + t * length_squared.sqrt();
            }
        }
        match self.style {
            BorderStyle::Solid => true,
            BorderStyle::Dashed => along.rem_euclid(5.0 * self.width) < 3.0 * self.width,
            BorderStyle::Dotted => {
                let period = 2.0 * self.width;
                let centre = ((along - self.width / 2.0) / period).round() * period + self.width / 2.0;
                let length = self.lengths.last().copied().unwrap_or(0.0);
                centre >= 0.0
                    && centre - self.width / 2.0 <= length
                    && distance(p, self.at(centre)) <= (self.width / 2.0).powi(2)
            }
        }
    }

    fn at(&self, along: f64) -> Pt {
        let i = self
            .lengths
            .partition_point(|s| *s < along)
            .saturating_sub(1)
            .min(self.points.len().saturating_sub(2));
        let Some(pair) = self.points.get(i..i + 2) else {
            return self.points.last().copied().unwrap_or([0.0; 2]);
        };
        let length = self.lengths[i + 1] - self.lengths[i];
        let t = if length > 0.0 { (along - self.lengths[i]) / length } else { 0.0 };
        [pair[0][0] + t * (pair[1][0] - pair[0][0]), pair[0][1] + t * (pair[1][1] - pair[0][1])]
    }
}

fn distance(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}

/// Where a rounded centre line crosses the width-normalized corner join.
fn join_angle(centre: Pt, radii: Pt, corner: Pt, width: f64, adjacent: f64, left: bool) -> f64 {
    let half_pi = std::f64::consts::FRAC_PI_2;
    let mut lo = if left { 2.0 * half_pi } else { 3.0 * half_pi };
    let mut hi = lo + half_pi;
    for _ in 0..40 {
        let angle = (lo + hi) / 2.0;
        let p = [centre[0] + radii[0] * angle.cos(), centre[1] + radii[1] * angle.sin()];
        let horizontal = if left { p[0] - corner[0] } else { corner[0] - p[0] };
        let difference = adjacent * (p[1] - corner[1]) - width * horizontal;
        if (difference > 0.0) == left {
            lo = angle;
        } else {
            hi = angle;
        }
    }
    (lo + hi) / 2.0
}

fn arc(points: &mut Vec<Pt>, centre: Pt, radii: Pt, start: f64, end: f64, scale: f64) {
    let radius = radii[0].max(radii[1]) * scale;
    let segments = ((radius / path::TOLERANCE).sqrt().ceil() as usize).clamp(1, 128);
    for i in 0..=segments {
        let angle = start + (end - start) * i as f64 / segments as f64;
        points.push([centre[0] + radii[0] * angle.cos(), centre[1] + radii[1] * angle.sin()]);
    }
}
