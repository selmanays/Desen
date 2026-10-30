//! The `grid` flow (L8).

use super::engine::{AxisIn, FlowBox, Placed, Solver, align_h, align_v, nonneg};
use super::geom::{Axis, Rect, Size};
use super::style::{Alignment, Direction, Distribution, Flow, Justification, SizeValue, Track, finite};
use super::tree::NodeId;

/// The most declared tracks a grid axis may have and the largest span; the
/// spec sets no bound, and one is needed to keep the occupancy grid finite.
pub const GRID_TRACK_LIMIT: usize = 1000;

/// The most cells (rows × columns) a grid places children in. Children that
/// would need a cell beyond it are not placed and so not laid out.
pub const GRID_CELL_LIMIT: usize = 1 << 22;

#[derive(Debug, Clone, Copy)]
struct Cell {
    id: NodeId,
    row: usize,
    col: usize,
    rows: usize,
    cols: usize,
}

/// A track as the sizing sees it: fixed px, `fit`, or `fr`.
#[derive(Debug, Clone, Copy)]
enum Sizing {
    Fixed,
    Fit,
    Fr(f64),
}

impl Solver<'_> {
    pub(super) fn grid(&mut self, id: NodeId, fb: &FlowBox, place: bool) -> Size {
        let info = self.info(id);
        let len = info.flow_len as usize;
        let style = self.style(id);
        let Flow::Grid { columns, rows, row_gap } = &style.flow else { return Size::ZERO };
        let column_tracks: Vec<Track> = if columns.is_empty() {
            vec![Track::Fr(1.0)]
        } else {
            columns.iter().copied().take(GRID_TRACK_LIMIT).collect()
        };
        let declared_rows: Vec<Track> = rows.iter().copied().take(GRID_TRACK_LIMIT).collect();
        let ncols = column_tracks.len();
        let col_gap = finite(style.gap);
        let row_gap = row_gap.map_or(col_gap, finite);

        // Placement: a cursor that never moves back.
        let mut cells = Vec::with_capacity(len);
        let mut occupied: Vec<bool> = Vec::new();
        let mut cursor = 0usize;
        'children: for i in 0..len {
            let child = self.flow_child(info.flow_start as usize + i);
            let cs = self.style(child);
            let cols = (cs.span_columns.max(1) as usize).min(ncols);
            let span_rows = (cs.span_rows.max(1) as usize).min(GRID_TRACK_LIMIT);
            let mut pos = cursor;
            let needed = loop {
                let (row, col) = (pos / ncols, pos % ncols);
                let needed = (row + span_rows).saturating_mul(ncols);
                if needed > GRID_CELL_LIMIT {
                    break 'children;
                }
                if col + cols <= ncols && area_free(&occupied, ncols, row, col, span_rows, cols) {
                    break needed;
                }
                pos += 1;
            };
            let (row, col) = (pos / ncols, pos % ncols);
            if occupied.len() < needed {
                occupied.resize(needed, false);
            }
            for r in row..row + span_rows {
                for c in col..col + cols {
                    if let Some(cell) = occupied.get_mut(r * ncols + c) {
                        *cell = true;
                    }
                }
            }
            cursor = row * ncols + col + cols;
            cells.push(Cell { id: child, row, col, rows: span_rows, cols });
        }
        let nrows = cells.iter().map(|c| c.row + c.rows).max().unwrap_or(0).max(declared_rows.len());
        let ctx = fb.ctx();

        // Column widths.
        let mut widths = self.track_sizes(&column_tracks, ncols, fb.size[0], fb.reference[0]);
        for (k, sizing) in widths.iter_mut().enumerate() {
            if let Sizing::Fit = sizing.0 {
                let mut best = 0.0f64;
                for cell in cells.iter().filter(|c| c.col == k && c.cols == 1) {
                    let w_in = self.cell_axis_in(cell.id, Axis::X, fb, None, false);
                    let h_in = self.cell_axis_in(cell.id, Axis::Y, fb, None, false);
                    best = best.max(self.width_at(cell.id, w_in, h_in, ctx));
                }
                sizing.1 = best;
            }
        }
        let widths = finish_fr(widths, fb.size[0], col_gap);

        // Row heights, measured at the cell widths.
        let row_tracks: Vec<Track> =
            (0..nrows).map(|r| declared_rows.get(r).copied().unwrap_or(Track::Fit)).collect();
        let mut heights = self.track_sizes(&row_tracks, nrows, fb.size[1], fb.reference[1]);
        for (k, sizing) in heights.iter_mut().enumerate() {
            if let Sizing::Fit = sizing.0 {
                let mut best = 0.0f64;
                for cell in cells.iter().filter(|c| c.row == k && c.rows == 1) {
                    let cell_w = span_length(&widths, cell.col, cell.cols, col_gap);
                    let w_in = self.cell_axis_in(cell.id, Axis::X, fb, Some(cell_w), false);
                    let h_in = self.cell_axis_in(cell.id, Axis::Y, fb, None, false);
                    best = best.max(self.size_node(cell.id, w_in, h_in, ctx).height);
                }
                sizing.1 = best;
            }
        }
        let heights = finish_fr(heights, fb.size[1], row_gap);

        let total_w = widths.iter().sum::<f64>() + col_gap * ncols.saturating_sub(1) as f64;
        let total_h = heights.iter().sum::<f64>() + row_gap * nrows.saturating_sub(1) as f64;
        if place {
            self.place_grid(id, fb, &cells, &widths, &heights, col_gap, row_gap, &column_tracks, total_w);
        }
        Size::new(nonneg(total_w), nonneg(total_h))
    }

    /// Fixed tracks resolved; `fit` and `fr` left for the caller. `fr`
    /// tracks of an axis whose size is being measured behave as `fit`.
    fn track_sizes(
        &self,
        tracks: &[Track],
        count: usize,
        size: Option<f64>,
        reference: Option<f64>,
    ) -> Vec<(Sizing, f64)> {
        (0..count)
            .map(|k| match tracks.get(k).copied().unwrap_or(Track::Fit) {
                Track::Length(l) => match l.resolve(reference) {
                    Some(v) => (Sizing::Fixed, nonneg(v)),
                    None => (Sizing::Fit, 0.0),
                },
                Track::Fit => (Sizing::Fit, 0.0),
                Track::Fr(f) if size.is_some() => (Sizing::Fr(nonneg(finite(f))), 0.0),
                Track::Fr(_) => (Sizing::Fit, 0.0),
            })
            .collect()
    }

    /// The axis input of a child in a cell whose extent on `axis` is `cell`
    /// (unknown while fit tracks are measured). `%` refers to the grid's
    /// content box (L15).
    fn cell_axis_in(
        &self,
        child: NodeId,
        axis: Axis,
        fb: &FlowBox,
        cell: Option<f64>,
        stretch: bool,
    ) -> AxisIn {
        match self.style(child).size(axis) {
            SizeValue::Length(l) => match l.resolve(fb.reference[axis.index()]) {
                Some(v) => AxisIn::Exact(self.clamp(child, axis, v, fb.reference)),
                None => AxisIn::Fit(None),
            },
            SizeValue::Fill => match cell {
                Some(c) => AxisIn::Exact(self.clamp(child, axis, c, fb.reference)),
                None => AxisIn::Fit(None),
            },
            SizeValue::Fit => match cell {
                Some(c) if stretch => AxisIn::Exact(self.clamp(child, axis, c, fb.reference)),
                _ => AxisIn::Fit(None),
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn place_grid(
        &mut self,
        id: NodeId,
        fb: &FlowBox,
        cells: &[Cell],
        widths: &[f64],
        heights: &[f64],
        col_gap: f64,
        row_gap: f64,
        column_tracks: &[Track],
        total_w: f64,
    ) {
        let style = self.style(id);
        let dir = self.dir(id);
        let ctx = fb.ctx();
        let content_w = fb.size[0].unwrap_or(total_w);
        let ncols = widths.len();
        // Distribution applies to the columns when there is free width and
        // no `fr` column; `packed` keeps them at the start.
        let free = content_w - total_w;
        let has_fr = column_tracks.iter().any(|t| matches!(t, Track::Fr(_)));
        let n = ncols as f64;
        let (lead, extra) = if free > 0.0 && !has_fr && ncols > 0 {
            match style.distribution {
                Distribution::Packed => (0.0, 0.0),
                Distribution::SpaceBetween if ncols > 1 => (0.0, free / (n - 1.0)),
                Distribution::SpaceBetween => (0.0, 0.0),
                Distribution::SpaceAround => (free / n / 2.0, free / n),
                Distribution::SpaceEvenly => (free / (n + 1.0), free / (n + 1.0)),
            }
        } else {
            (0.0, 0.0)
        };
        let mut col_start = Vec::with_capacity(ncols);
        let mut x = lead;
        for w in widths {
            col_start.push(x);
            x += w + col_gap + extra;
        }
        let mut row_start = Vec::with_capacity(heights.len());
        let mut y = 0.0;
        for h in heights {
            row_start.push(y);
            y += h + row_gap;
        }
        let stretch = style.align_children == Alignment::Stretch;
        for cell in cells {
            let cs = self.style(cell.id);
            let cell_x = col_start.get(cell.col).copied().unwrap_or(0.0);
            let cell_y = row_start.get(cell.row).copied().unwrap_or(0.0);
            let cell_w = span_length(widths, cell.col, cell.cols, col_gap + extra);
            let cell_h = span_length(heights, cell.row, cell.rows, row_gap);
            let w_in = self.cell_axis_in(cell.id, Axis::X, fb, Some(cell_w), false);
            let h_in =
                self.cell_axis_in(cell.id, Axis::Y, fb, Some(cell_h), stretch && cs.alignment.is_none());
            let size = self.size_node(cell.id, w_in, h_in, ctx);
            let (ox, oy) = match cs.alignment {
                Some(a) => (
                    align_h(a.horizontal(), self.dir(cell.id), cell_w, size.width),
                    align_v(a.vertical(), cell_h, size.height),
                ),
                None => {
                    let fw = cell_w - size.width;
                    let ox = match (style.justification, dir) {
                        (Justification::Center, _) => fw / 2.0,
                        (Justification::Start, Direction::Ltr) | (Justification::End, Direction::Rtl) => 0.0,
                        (Justification::End, Direction::Ltr) | (Justification::Start, Direction::Rtl) => fw,
                    };
                    let fh = cell_h - size.height;
                    let oy = match style.align_children {
                        Alignment::Center => fh / 2.0,
                        Alignment::End => fh,
                        Alignment::Start | Alignment::Stretch | Alignment::Baseline => 0.0,
                    };
                    (ox, oy)
                }
            };
            // L2: columns flow from the end edge in rtl.
            let left = match dir {
                Direction::Ltr => cell_x + ox,
                Direction::Rtl => content_w - cell_x - cell_w + ox,
            };
            let dx = cs.x.resolve_or_px(fb.reference[0]);
            let dy = cs.y.resolve_or_px(fb.reference[1]);
            let rect =
                Rect::new(fb.origin.x + left + dx, fb.origin.y + cell_y + oy + dy, size.width, size.height);
            if let Some(height) = heights.get(cell.row) {
                let start = fb.origin.y + cell_y;
                self.record_flow_band(id, cell.id, start, start + height);
            }
            self.s.placed.push(Placed { id: cell.id, rect, w_in, h_in, ctx });
        }
    }
}

fn area_free(occupied: &[bool], ncols: usize, row: usize, col: usize, rows: usize, cols: usize) -> bool {
    (row..row + rows)
        .all(|r| (col..col + cols).all(|c| !occupied.get(r * ncols + c).copied().unwrap_or(false)))
}

/// Resolves `fr` tracks from the remaining space; `fit` values were filled
/// in by the caller.
fn finish_fr(tracks: Vec<(Sizing, f64)>, size: Option<f64>, gap: f64) -> Vec<f64> {
    let fixed: f64 = tracks.iter().filter(|(s, _)| !matches!(s, Sizing::Fr(_))).map(|(_, v)| *v).sum();
    let total_fr: f64 = tracks.iter().map(|(s, _)| if let Sizing::Fr(f) = s { *f } else { 0.0 }).sum();
    let gaps = gap * tracks.len().saturating_sub(1) as f64;
    let remaining = size.map_or(0.0, |s| nonneg(s - fixed - gaps));
    tracks
        .into_iter()
        .map(|(sizing, value)| match sizing {
            Sizing::Fr(f) if total_fr > 0.0 => remaining * f / total_fr,
            Sizing::Fr(_) => 0.0,
            Sizing::Fixed | Sizing::Fit => value,
        })
        .collect()
}

fn span_length(tracks: &[f64], start: usize, count: usize, gap: f64) -> f64 {
    let sum: f64 = tracks.iter().skip(start).take(count).sum();
    sum + gap * count.saturating_sub(1) as f64
}
