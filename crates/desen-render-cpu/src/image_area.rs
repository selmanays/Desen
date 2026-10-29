//! Area averaging for minified premultiplied images (schema/02 IM3).
//! Projected source texel cells are clipped to the exact device pixel.

use super::{Mat3, Px};
use desen_frame::{ImagePart, ImageResource};

type H = [f64; 3];

pub(super) fn sample(
    image: &ImageResource,
    part: &ImagePart,
    m: &Mat3,
    inverse: &Mat3,
    x: i32,
    y: i32,
) -> Option<Px> {
    let s = part.source;
    let d = part.dest;
    if m.is_axis_aligned() {
        let scale_x = (f64::from(s.width) / f64::from(d.width)) / m.0[0].abs();
        let scale_y = (f64::from(s.height) / f64::from(d.height)) / m.0[4].abs();
        if scale_x <= 1.0 && scale_y <= 1.0 {
            return None;
        }
    }
    let mut corners = [[0.0; 2]; 4];
    let mut bounded = true;
    for (corner, (dx, dy)) in corners.iter_mut().zip([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]) {
        let [lx, ly, w] = inverse.map_h(f64::from(x) + dx, f64::from(y) + dy);
        if w <= 0.0 || !w.is_finite() {
            bounded = false;
            break;
        }
        *corner = [
            f64::from(s.x) + (lx / w - f64::from(d.x)) * f64::from(s.width) / f64::from(d.width),
            f64::from(s.y) + (ly / w - f64::from(d.y)) * f64::from(s.height) / f64::from(d.height),
        ];
        if !corner.iter().all(|v| v.is_finite()) {
            bounded = false;
            break;
        }
    }
    if bounded {
        let max_edge = (0..4)
            .map(|i| {
                let a = corners[i];
                let b = corners[(i + 1) % 4];
                (a[0] - b[0]).hypot(a[1] - b[1])
            })
            .fold(0.0, f64::max);
        if max_edge <= 1.0 {
            return None;
        }
    }
    let crop = [
        f64::from(s.x).max(0.0),
        f64::from(s.y).max(0.0),
        (f64::from(s.x) + f64::from(s.width)).min(f64::from(image.width)),
        (f64::from(s.y) + f64::from(s.height)).min(f64::from(image.height)),
    ];
    let range = if bounded {
        let mut range = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for c in corners {
            range = [range[0].min(c[0]), range[1].min(c[1]), range[2].max(c[0]), range[3].max(c[1])];
        }
        [range[0].max(crop[0]), range[1].max(crop[1]), range[2].min(crop[2]), range[3].min(crop[3])]
    } else {
        crop
    };
    let mut total = 0.0;
    let mut sum = [0.0; 4];
    let x0 = range[0].floor().max(0.0) as u32;
    let y0 = range[1].floor().max(0.0) as u32;
    let x1 = range[2].ceil().max(0.0).min(f64::from(image.width)) as u32;
    let y1 = range[3].ceil().max(0.0).min(f64::from(image.height)) as u32;
    for iy in y0..y1 {
        for ix in x0..x1 {
            let cell = [
                f64::from(ix).max(crop[0]),
                f64::from(iy).max(crop[1]),
                (f64::from(ix) + 1.0).min(crop[2]),
                (f64::from(iy) + 1.0).min(crop[3]),
            ];
            if cell[2] <= cell[0] || cell[3] <= cell[1] {
                continue;
            }
            let project = |sx: f64, sy: f64| {
                m.map_h(
                    f64::from(d.x) + (sx - f64::from(s.x)) * f64::from(d.width) / f64::from(s.width),
                    f64::from(d.y) + (sy - f64::from(s.y)) * f64::from(d.height) / f64::from(s.height),
                )
            };
            let quad = [
                project(cell[0], cell[1]),
                project(cell[2], cell[1]),
                project(cell[2], cell[3]),
                project(cell[0], cell[3]),
            ];
            let weight = pixel_area(quad, f64::from(x), f64::from(y));
            if weight <= 0.0 {
                continue;
            }
            let at = (iy as usize * image.width as usize + ix as usize) * 4;
            for (channel, sum) in sum.iter_mut().enumerate() {
                *sum += f64::from(image.pixels[at + channel]) * weight;
            }
            total += weight;
        }
    }
    (total > 0.0).then(|| sum.map(|channel| (channel / total).round().clamp(0.0, 255.0) as u8))
}

fn pixel_area(quad: [H; 4], x: f64, y: f64) -> f64 {
    // A convex quad gains at most one vertex per clipping plane: capacity
    // 12 covers the four pixel planes and the positive-W horizon plane.
    let mut points = [[0.0; 3]; 12];
    points[..4].copy_from_slice(&quad);
    let mut count = 4;
    let planes =
        [[0.0, 0.0, 1.0], [1.0, 0.0, -x], [-1.0, 0.0, x + 1.0], [0.0, 1.0, -y], [0.0, -1.0, y + 1.0]];
    for plane in planes {
        if count == 0 {
            return 0.0;
        }
        let input = points;
        let length = count;
        count = 0;
        let distance = |p: H| plane[0] * p[0] + plane[1] * p[1] + plane[2] * p[2];
        let mut a = input[length - 1];
        let mut da = distance(a);
        for b in input.into_iter().take(length) {
            let db = distance(b);
            if (da >= 0.0) != (db >= 0.0) {
                let t = da / (da - db);
                let c = std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
                let Some(slot) = points.get_mut(count) else {
                    return 0.0;
                };
                *slot = c;
                count += 1;
            }
            if db >= 0.0 {
                let Some(slot) = points.get_mut(count) else {
                    return 0.0;
                };
                *slot = b;
                count += 1;
            }
            a = b;
            da = db;
        }
    }
    if count < 3 {
        return 0.0;
    }
    let mut area = 0.0;
    for i in 0..count {
        let a = points[i];
        let b = points[(i + 1) % count];
        if a[2] <= 0.0 || b[2] <= 0.0 {
            return 0.0;
        }
        area += (a[0] / a[2]) * (b[1] / b[2]) - (b[0] / b[2]) * (a[1] / a[2]);
    }
    (area.abs() / 2.0).clamp(0.0, 1.0)
}
