//! Exact-area scanline rasterizer.
//!
//! Every edge adds its signed area and cover to an accumulation buffer (the
//! technique of font-rs and stb_truetype v2); a running sum along each row
//! then gives the exact area of the pixel inside the path, per fill rule.
//!
//! Every value a pixel gets depends only on the edges and the pixel's own
//! position, never on the clip: rows are evaluated independently and each
//! row's sum starts at the path's own left edge. That makes a repaint
//! limited to damage bit-identical to a full repaint.

use crate::geom::PixelRect;
use desen_frame::FillRule;

#[cfg(test)]
thread_local! {
    static COVERAGE_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static MASK_INITIALIZED_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A directed line in device space. Rasterized edges lie inside the bounds
/// the path was flattened against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Edge {
    pub(crate) x0: f32,
    pub(crate) y0: f32,
    pub(crate) x1: f32,
    pub(crate) y1: f32,
}

/// 8-bit coverage over a pixel rectangle.
#[derive(Debug, Default)]
pub(crate) struct Mask {
    pub(crate) rect: PixelRect,
    pub(crate) data: Vec<u8>,
}

impl Mask {
    /// Resizes to `rect` with every pixel uncovered.
    pub(crate) fn reset(&mut self, rect: PixelRect) {
        let rect = if rect.is_empty() { PixelRect::EMPTY } else { rect };
        self.rect = rect;
        self.data.clear();
        #[cfg(test)]
        MASK_INITIALIZED_BYTES.with(|bytes| bytes.set(bytes.get() + rect.area()));
        self.data.resize(rect.area(), 0);
    }

    /// Prepares a mask whose caller will overwrite every pixel before use.
    fn prepare_fill(&mut self, rect: PixelRect) {
        let rect = if rect.is_empty() { PixelRect::EMPTY } else { rect };
        self.rect = rect;
        #[cfg(test)]
        MASK_INITIALIZED_BYTES.with(|bytes| {
            bytes.set(bytes.get() + rect.area().saturating_sub(self.data.len()));
        });
        self.data.resize(rect.area(), 0);
    }

    /// Coverage at a device pixel; zero outside the mask.
    pub(crate) fn at(&self, x: i32, y: i32) -> u8 {
        let r = &self.rect;
        if x < r.x0 || x >= r.x1 || y < r.y0 || y >= r.y1 {
            return 0;
        }
        let index = (y - r.y0) as usize * r.width() as usize + (x - r.x0) as usize;
        self.data.get(index).copied().unwrap_or(0)
    }

    /// The coverage row `y` for columns `x0..x1` (which must lie in the mask).
    pub(crate) fn row(&self, y: i32, x0: i32, x1: i32) -> &[u8] {
        let r = &self.rect;
        if y < r.y0 || y >= r.y1 || x0 < r.x0 || x1 > r.x1 || x1 <= x0 {
            return &[];
        }
        let start = (y - r.y0) as usize * r.width() as usize + (x0 - r.x0) as usize;
        self.data.get(start..start + (x1 - x0) as usize).unwrap_or(&[])
    }
}

#[derive(Debug, Default)]
pub(crate) struct Rasterizer {
    /// Always all zero between calls.
    acc: Vec<f32>,
    /// Only edge contributions can change a row's running coverage.
    touched: Vec<Vec<usize>>,
    /// Each accumulator slot is recorded once and cleared with its value.
    visited: Vec<bool>,
}

impl Rasterizer {
    /// Fills the closed edge set into `mask`, which is reset to the part of
    /// `extent` inside `clip`. `extent` holds every edge and every covered
    /// pixel: coverage reaches right of the last edge when edges right of
    /// the flattening bounds were dropped.
    pub(crate) fn fill(
        &mut self,
        edges: &[Edge],
        extent: PixelRect,
        rule: FillRule,
        clip: PixelRect,
        mask: &mut Mask,
    ) {
        let bounds = extent;
        let out = bounds.intersect(&clip);
        mask.prepare_fill(out);
        if out.is_empty() {
            return;
        }
        let origin = bounds.x0;
        let origin_f = origin as f32;
        let span = bounds.width() as usize;
        let stride = span + 2;
        let rows = out.height() as usize;
        let needed = stride * rows;
        if self.acc.len() < needed {
            self.acc.resize(needed, 0.0);
        }
        if self.visited.len() < needed {
            self.visited.resize(needed, false);
        }
        let acc = &mut self.acc[..needed];
        let visited = &mut self.visited[..needed];
        if self.touched.len() < rows {
            self.touched.resize_with(rows, Vec::new);
        }
        let span_f = span as f32;

        for e in edges {
            if e.y0 == e.y1 {
                continue;
            }
            let (dir, xt, yt, xb, yb) =
                if e.y0 < e.y1 { (1.0, e.x0, e.y0, e.x1, e.y1) } else { (-1.0, e.x1, e.y1, e.x0, e.y0) };
            let dxdy = (xb - xt) / (yb - yt);
            let first = (yt.floor() as i32).max(out.y0);
            let last = (yb.ceil() as i32).min(out.y1);
            for row in first..last {
                let fy = row as f32;
                let ya = if yt > fy { yt } else { fy };
                let yz = if yb < fy + 1.0 { yb } else { fy + 1.0 };
                let dy = yz - ya;
                if dy <= 0.0 {
                    continue;
                }
                let xa = (xt + (ya - yt) * dxdy - origin_f).clamp(0.0, span_f);
                let xz = (xt + (yz - yt) * dxdy - origin_f).clamp(0.0, span_f);
                let start = (row - out.y0) as usize * stride;
                if let Some(line) = acc.get_mut(start..start + stride) {
                    accumulate(
                        line,
                        xa,
                        xz,
                        dy * dir,
                        &mut self.touched[(row - out.y0) as usize],
                        &mut visited[start..start + stride],
                    );
                }
            }
        }

        let out_width = out.width() as usize;
        let skip = (out.x0 - origin) as usize;
        for (((line, cov), touched), visited) in acc
            .chunks_exact_mut(stride)
            .zip(mask.data.chunks_exact_mut(out_width))
            .zip(self.touched[..rows].iter_mut())
            .zip(visited.chunks_exact_mut(stride))
        {
            touched.sort_unstable();
            let mut sum = 0.0f32;
            let mut at = 0;
            for &index in touched.iter() {
                if index < skip {
                    sum += line[index];
                } else if index < skip + out_width {
                    let column = index - skip;
                    cov[at..column].fill(coverage(sum, rule));
                    sum += line[index];
                    cov[column] = coverage(sum, rule);
                    at = column + 1;
                }
                line[index] = 0.0;
                visited[index] = false;
            }
            cov[at..].fill(coverage(sum, rule));
            touched.clear();
        }
    }
}

/// Converts an accumulated signed area to 8-bit coverage.
pub(crate) fn coverage(sum: f32, rule: FillRule) -> u8 {
    #[cfg(test)]
    COVERAGE_CALLS.with(|n| n.set(n.get() + 1));
    let a = sum.abs();
    let a = match rule {
        FillRule::NonZero => a.min(1.0),
        FillRule::EvenOdd => (a - 2.0 * (0.5 * a).round()).abs(),
    };
    unit_to_u8(a)
}

/// Maps `0..=1` to `0..=255`, rounding to nearest; NaN maps to 0.
pub(crate) fn unit_to_u8(v: f32) -> u8 {
    (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// Adds one row piece of an edge, from `x0` to `x1` (relative to the row's
/// origin) spanning the signed height `d`.
fn accumulate(line: &mut [f32], x0: f32, x1: f32, d: f32, touched: &mut Vec<usize>, visited: &mut [bool]) {
    let (x0, x1) = if x0 < x1 { (x0, x1) } else { (x1, x0) };
    let x0_floor = x0.floor();
    let x0i = x0_floor as usize;
    let x1_ceil = x1.ceil();
    let x1i = x1_ceil as usize;
    if x1i <= x0i + 1 {
        let xmf = 0.5 * (x0 + x1) - x0_floor;
        add(line, x0i, d - d * xmf, touched, visited);
        add(line, x0i + 1, d * xmf, touched, visited);
        return;
    }
    let s = 1.0 / (x1 - x0);
    let x0f = x0 - x0_floor;
    let a0 = 0.5 * s * (1.0 - x0f) * (1.0 - x0f);
    let x1f = x1 - x1_ceil + 1.0;
    let am = 0.5 * s * x1f * x1f;
    add(line, x0i, d * a0, touched, visited);
    if x1i == x0i + 2 {
        add(line, x0i + 1, d * (1.0 - a0 - am), touched, visited);
    } else {
        let a1 = s * (1.5 - x0f);
        add(line, x0i + 1, d * (a1 - a0), touched, visited);
        for xi in x0i + 2..x1i - 1 {
            add(line, xi, d * s, touched, visited);
        }
        let a2 = a1 + (x1i - x0i - 3) as f32 * s;
        add(line, x1i - 1, d * (1.0 - a2 - am), touched, visited);
    }
    add(line, x1i, d * am, touched, visited);
}

fn add(line: &mut [f32], index: usize, v: f32, touched: &mut Vec<usize>, visited: &mut [bool]) {
    if let Some(a) = line.get_mut(index) {
        *a += v;
        if !visited[index] {
            visited[index] = true;
            touched.push(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn polygon(points: &[(f32, f32)]) -> Vec<Edge> {
        let mut edges = Vec::new();
        for (i, a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            edges.push(Edge { x0: a.0, y0: a.1, x1: b.0, y1: b.1 });
        }
        edges
    }

    fn edge_bounds(edges: &[Edge]) -> PixelRect {
        let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        for e in edges {
            b = [
                b[0].min(e.x0).min(e.x1),
                b[1].min(e.y0).min(e.y1),
                b[2].max(e.x0).max(e.x1),
                b[3].max(e.y0).max(e.y1),
            ];
        }
        PixelRect::outer(f64::from(b[0]), f64::from(b[1]), f64::from(b[2]), f64::from(b[3]))
    }

    fn fill(edges: &[Edge], rule: FillRule, clip: PixelRect) -> Mask {
        let mut raster = Rasterizer::default();
        let mut mask = Mask::default();
        raster.fill(edges, edge_bounds(edges), rule, clip, &mut mask);
        assert!(raster.acc.iter().all(|a| *a == 0.0), "accumulator left dirty");
        mask
    }

    #[test]
    fn reused_fill_masks_keep_exact_coverage_without_reinitializing_the_prefix() {
        let extent = PixelRect::new(-12, -8, 64, 48);
        let outer = polygon(&[(-5.75, -3.5), (47.25, -3.5), (47.25, 34.75), (-5.75, 34.75)]);
        let mut hole = outer.clone();
        hole.extend(polygon(&[(4.25, 3.75), (4.25, 27.5), (39.75, 27.5), (39.75, 3.75)]));
        let repeated: Vec<_> = (0..17).flat_map(|_| outer.iter().copied()).collect();
        let triangle = polygon(&[(-9.25, 1.5), (58.5, 7.25), (8.75, 42.75)]);
        let horizontal = polygon(&[(1.5, 7.25), (29.75, 7.25)]);
        let shapes = [outer, hole, repeated, triangle, horizontal, Vec::new()];
        let clips = [
            extent,
            PixelRect::new(-2, 1, 33, 24),
            PixelRect::new(8, -5, 43, 18),
            PixelRect::new(19, 9, 20, 10),
            PixelRect::new(90, 60, 110, 75),
            PixelRect::new(-8, -6, 58, 43),
            PixelRect::new(-6, 13, 34, 14),
            extent,
        ];
        let mut raster = Rasterizer::default();
        let mut reused = Mask::default();
        let mut work = Vec::new();
        for edges in &shapes {
            for rule in [FillRule::NonZero, FillRule::EvenOdd] {
                for clip in clips {
                    let mut expected = Mask::default();
                    Rasterizer::default().fill(edges, extent, rule, clip, &mut expected);
                    reused.data.fill(193);
                    let tail = expected.data.len().saturating_sub(reused.data.len());
                    MASK_INITIALIZED_BYTES.with(|bytes| bytes.set(0));
                    raster.fill(edges, extent, rule, clip, &mut reused);
                    let initialized = MASK_INITIALIZED_BYTES.with(std::cell::Cell::get);
                    assert_eq!(reused.rect, expected.rect, "{rule:?}, {clip:?}");
                    assert_eq!(reused.data, expected.data, "{rule:?}, {clip:?}");
                    assert!(raster.acc.iter().all(|value| *value == 0.0));
                    assert!(raster.visited.iter().all(|visited| !visited));
                    assert!(raster.touched.iter().all(Vec::is_empty));
                    work.push((initialized, tail));
                }
            }
        }
        // Ordinary reset is also used by partial writers and must clear
        // every byte, including a retained prefix and a relocated rectangle.
        for rect in [clips[1], clips[2], extent, PixelRect::new(9, 4, 9, 6), clips[1]] {
            reused.data.fill(193);
            reused.reset(rect);
            assert_eq!(reused.rect, if rect.is_empty() { PixelRect::EMPTY } else { rect });
            assert_eq!(reused.data.len(), rect.area());
            assert!(reused.data.iter().all(|byte| *byte == 0));
            if let Some(first) = reused.data.first_mut() {
                *first = 255;
            }
            assert!(reused.data.iter().skip(1).all(|byte| *byte == 0));
        }
        for (initialized, tail) in work {
            assert_eq!(initialized, tail, "fill initialized bytes that it immediately overwrites");
        }
    }

    #[test]
    fn constant_coverage_spans_do_not_repeat_pixel_conversion() {
        let mut edges = polygon(&[(0.25, 0.25), (256.25, 0.25), (256.25, 256.25), (0.25, 256.25)]);
        edges.extend(polygon(&[(1.25, 1.25), (1.25, 255.25), (255.25, 255.25), (255.25, 1.25)]));
        COVERAGE_CALLS.with(|n| n.set(0));
        let mask = fill(&edges, FillRule::NonZero, PixelRect::new(0, 0, 300, 300));
        assert_eq!(mask.at(128, 128), 0);
        assert_eq!(mask.at(0, 128), 191);
        assert_eq!(mask.at(1, 128), 64);
        let calls = COVERAGE_CALLS.with(std::cell::Cell::get);
        assert!(calls < 3000, "constant spans converted {calls} pixels");

        let contour = polygon(&[(0.3, 0.2), (32.7, 0.2), (32.7, 24.6), (0.3, 24.6)]);
        let overlap: Vec<_> = (0..129).flat_map(|_| contour.iter().copied()).collect();
        let extent = edge_bounds(&overlap);
        let full = PixelRect::new(0, 0, 40, 30);
        let mut raster = Rasterizer::default();
        let mut reused = Mask::default();
        raster.fill(&overlap, extent, FillRule::EvenOdd, full, &mut reused);
        let capacity: usize = raster.touched.iter().map(Vec::capacity).sum();
        let slots = (extent.width() as usize + 2) * extent.height() as usize;
        assert!(capacity <= 2 * slots, "repeated contours kept {capacity} indices for {slots} slots");

        let triangle = polygon(&[(2.5, 3.25), (18.75, 4.5), (5.25, 17.75)]);
        for (edges, rule, clip) in [
            (overlap.as_slice(), FillRule::NonZero, PixelRect::new(7, 6, 19, 14)),
            (overlap.as_slice(), FillRule::EvenOdd, PixelRect::new(50, 50, 60, 60)),
            (triangle.as_slice(), FillRule::NonZero, full),
            (overlap.as_slice(), FillRule::EvenOdd, full),
        ] {
            let expected = fill(edges, rule, clip);
            raster.fill(edges, edge_bounds(edges), rule, clip, &mut reused);
            assert_eq!(reused.rect, expected.rect);
            assert_eq!(reused.data, expected.data, "reused raster differs for {rule:?}, {clip:?}");
            assert!(raster.acc.iter().all(|a| *a == 0.0));
            assert!(raster.touched.iter().all(Vec::is_empty));
            assert!(raster.visited.iter().all(|visited| !visited));
        }
    }

    #[test]
    fn axis_aligned_square_has_exact_edge_coverage() {
        let edges = polygon(&[(1.5, 1.0), (4.5, 1.0), (4.5, 3.25), (1.5, 3.25)]);
        let mask = fill(&edges, FillRule::NonZero, PixelRect::new(0, 0, 8, 8));
        assert_eq!(mask.rect, PixelRect::new(1, 1, 5, 4));
        assert_eq!(mask.at(1, 1), 128);
        assert_eq!(mask.at(2, 1), 255);
        assert_eq!(mask.at(4, 2), 128);
        assert_eq!(mask.at(2, 3), 64);
        assert_eq!(mask.at(1, 3), 32);
        assert_eq!(mask.at(0, 0), 0);
    }

    #[test]
    fn diagonal_edge_splits_pixels_in_half() {
        let edges = polygon(&[(0.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        let mask = fill(&edges, FillRule::NonZero, PixelRect::new(0, 0, 4, 4));
        for i in 0..4 {
            assert_eq!(mask.at(i, i), 128);
        }
        assert_eq!(mask.at(0, 3), 255);
        assert_eq!(mask.at(3, 0), 0);
    }

    #[test]
    fn total_coverage_equals_polygon_area() {
        let points = [(1.3, 0.7), (9.1, 2.2), (6.4, 8.9), (0.2, 5.5)];
        let edges = polygon(&points);
        let mask = fill(&edges, FillRule::NonZero, PixelRect::new(0, 0, 12, 12));
        let total: f64 = mask.data.iter().map(|c| f64::from(*c) / 255.0).sum();
        let mut area = 0.0f64;
        for (i, a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            area += f64::from(a.0) * f64::from(b.1) - f64::from(b.0) * f64::from(a.1);
        }
        let area = area.abs() / 2.0;
        assert!((total - area).abs() < 0.1, "{total} vs {area}");
    }

    #[test]
    fn fill_rules_differ_on_overlap() {
        let mut edges = polygon(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        edges.extend(polygon(&[(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)]));
        let clip = PixelRect::new(0, 0, 4, 4);
        assert_eq!(fill(&edges, FillRule::NonZero, clip).at(2, 2), 255);
        assert_eq!(fill(&edges, FillRule::EvenOdd, clip).at(2, 2), 0);
        assert_eq!(fill(&edges, FillRule::EvenOdd, clip).at(0, 0), 255);
    }

    #[test]
    fn clip_does_not_change_values() {
        let edges = polygon(&[(0.3, 0.1), (17.7, 3.3), (11.2, 15.9), (2.5, 9.25)]);
        let full = fill(&edges, FillRule::NonZero, PixelRect::new(0, 0, 20, 20));
        let part = fill(&edges, FillRule::NonZero, PixelRect::new(5, 4, 13, 11));
        for y in 4..11 {
            for x in 5..13 {
                assert_eq!(full.at(x, y), part.at(x, y), "pixel {x},{y}");
            }
        }
    }
}
