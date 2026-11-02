//! Sizing (L3, L4, L6, G10, G11) and the flows (L5, L7, L9, L10, L12).

use super::engine::{
    AxisIn, CacheKey, ChildCtx, FlowBox, Item, Placed, Solver, align_h, align_v, content_box, nonneg,
};
use super::geom::{Axis, Rect, Size};
use super::style::{
    Alignment, Direction, Distribution, Flow, Intrinsic, Justification, LineAlignment, SizeValue, finite,
};
use super::tree::NodeId;

/// A measurer's answer as a size: finite and non-negative.
fn sane(v: f64) -> f64 {
    nonneg(finite(v))
}

fn cap_to(v: f64, cap: Option<f64>) -> f64 {
    match cap {
        Some(c) => v.min(c),
        None => v,
    }
}

/// (width input, height input) from main and cross inputs.
fn axes(main: Axis, main_in: AxisIn, cross_in: AxisIn) -> (AxisIn, AxisIn) {
    match main {
        Axis::X => (main_in, cross_in),
        Axis::Y => (cross_in, main_in),
    }
}

/// One resolved line of a horizontal, vertical or wrap flow.
struct Line {
    sum_main: f64,
    gaps: f64,
    /// The largest final cross size.
    cross: f64,
    /// The cross size children align in: Cc, or the line's cross size.
    cc: f64,
    grew: bool,
}

impl Solver<'_> {
    fn item(&self, index: usize) -> Option<Item> {
        self.s.work.get(index).copied()
    }

    fn set_item(&mut self, index: usize, item: Item) {
        if let Some(slot) = self.s.work.get_mut(index) {
            *slot = item;
        }
    }

    /// G10: max, then min, each resolved against the containing box; the
    /// result is never negative. A `%` bound whose reference is unknown does
    /// not apply.
    pub fn clamp(&self, id: NodeId, axis: Axis, value: f64, reference: [Option<f64>; 2]) -> f64 {
        let style = self.style(id);
        let r = reference[axis.index()];
        let mut v = finite(value);
        if let Some(max) = style.max(axis).and_then(|l| l.resolve(r)) {
            v = v.min(max);
        }
        if let Some(min) = style.min(axis).and_then(|l| l.resolve(r)) {
            v = v.max(min);
        }
        nonneg(v)
    }

    /// The border-box size of `id` once its parent resolved each axis to an
    /// exact value or to `fit` (L3, L4), with the aspect ratio (G11) and the
    /// min and max clamps (G10).
    pub fn size_node(&mut self, id: NodeId, w: AxisIn, h: AxisIn, ctx: ChildCtx) -> Size {
        if let (AxisIn::Exact(a), AxisIn::Exact(b)) = (w, h) {
            return Size::new(nonneg(a), nonneg(b));
        }
        let style = self.style(id);
        let ratio = style.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0);
        if let Some(scroll) = style.scroll.filter(|s| s.virtualization) {
            // S3: an unbounded fit viewport takes its whole content size.
            // A cap, max or aspect ratio can bound it before virtualization.
            let fitted = [
                matches!(w, AxisIn::Fit(None)) && !(ratio.is_some() && matches!(h, AxisIn::Exact(_))),
                matches!(h, AxisIn::Fit(None)) && ratio.is_none(),
            ];
            let whole = [Axis::X, Axis::Y].into_iter().any(|axis| {
                fitted[axis.index()]
                    && scroll.axis.scrolls(axis)
                    && style.max(axis).and_then(|l| l.resolve(ctx.reference[axis.index()])).is_none()
            });
            if whole && let Some(info) = self.info_mut(id) {
                info.measure_whole = true;
            }
        }
        let key = CacheKey::new(w, h, &ctx, self.style(id), self.measures_whole(id));
        if let Some(size) = self.s.sizes.get(id, key) {
            return size;
        }
        let refs = ctx.reference;
        let (width, height) = match (w, h) {
            (AxisIn::Exact(a), AxisIn::Exact(b)) => (a, b),
            (AxisIn::Exact(a), AxisIn::Fit(cap)) => {
                let raw = match ratio {
                    Some(r) => a / r,
                    None => self.fit(id, Axis::Y, Some(a), ctx),
                };
                (a, self.clamp(id, Axis::Y, cap_to(raw, cap), refs))
            }
            (AxisIn::Fit(cap), AxisIn::Exact(b)) => {
                let raw = match ratio {
                    Some(r) => b * r,
                    None => self.fit(id, Axis::X, Some(b), ctx),
                };
                (self.clamp(id, Axis::X, cap_to(raw, cap), refs), b)
            }
            (AxisIn::Fit(cap_w), AxisIn::Fit(cap_h)) => {
                let raw_w = self.fit(id, Axis::X, None, ctx);
                let width = self.clamp(id, Axis::X, cap_to(raw_w, cap_w), refs);
                let raw_h = match ratio {
                    Some(r) => width / r,
                    None => self.fit(id, Axis::Y, Some(width), ctx),
                };
                (width, self.clamp(id, Axis::Y, cap_to(raw_h, cap_h), refs))
            }
        };
        let size = Size::new(nonneg(width), nonneg(height));
        self.s.sizes.put(id, key, size);
        self.note_live_size(id, size);
        size
    }

    /// The border-box width `size_node` gives `id` at these inputs. A `fit`
    /// width never reads the height (L4), so it is solved alone, and a flow
    /// that reads only the width does not lay the node out at a height it
    /// never uses; a node the flows measure eagerly is measured in full.
    pub fn width_at(&mut self, id: NodeId, w: AxisIn, h: AxisIn, ctx: ChildCtx) -> f64 {
        match (w, h) {
            (AxisIn::Fit(cap), AxisIn::Fit(_)) if !self.measures_eagerly(id) => {
                // Keyed with an open height, which the width never reads.
                let key = CacheKey::new(w, AxisIn::Fit(None), &ctx, self.style(id), self.measures_whole(id));
                if let Some(width) = self.s.fit_widths.get(id, key) {
                    return width;
                }
                let raw = self.fit(id, Axis::X, None, ctx);
                let width = self.clamp(id, Axis::X, cap_to(raw, cap), ctx.reference);
                self.s.fit_widths.put(id, key, width);
                width
            }
            _ => self.size_node(id, w, h, ctx).width,
        }
    }

    /// The unclamped `fit` size on `axis` (L4): the larger of the content's
    /// fit size and the children's flow extent, plus padding. `other` is the
    /// border-box size on the other axis when known.
    fn fit(&mut self, id: NodeId, axis: Axis, other: Option<f64>, ctx: ChildCtx) -> f64 {
        if let Some(size) = self.virtual_override(id) {
            return size.get(axis);
        }
        let previous_domain = self.whole_domain;
        if self.is_virtual_item(id) && self.info(id).live {
            self.whole_domain = self.info(id).virt;
        }
        let pads = self.pads(id);
        let other_axis = axis.other();
        let inner_other = other.map(|o| nonneg(o - pads.along(other_axis)));
        let avail_w = ctx.avail[0].map(|a| nonneg(a - pads.along(Axis::X)));
        let content = self.content_fit(id, axis, inner_other, avail_w);
        let mut extent = 0.0;
        if self.info(id).flow_len > 0 {
            let mut size = [None, None];
            size[other_axis.index()] = inner_other;
            extent = self.flow_extent(id, size).get(axis);
            if axis == Axis::X
                && matches!(self.style(id).flow, Flow::Wrap { .. })
                && let Some(avail) = avail_w
            {
                // L7: the fit main size is min(available main size, one line).
                extent = extent.min(avail);
            }
        }
        self.whole_domain = previous_domain;
        content.max(extent) + pads.along(axis)
    }

    /// The content's fit size on `axis` inside the content box (L4).
    pub fn content_fit(
        &mut self,
        id: NodeId,
        axis: Axis,
        inner_other: Option<f64>,
        avail_w: Option<f64>,
    ) -> f64 {
        let content = self.style(id).content.clone();
        content.items().fold(0.0_f64, |largest, part| {
            largest.max(self.intrinsic_fit(id, part, axis, inner_other, avail_w))
        })
    }
    fn intrinsic_fit(
        &mut self,
        id: NodeId,
        part: Intrinsic,
        axis: Axis,
        inner_other: Option<f64>,
        avail_w: Option<f64>,
    ) -> f64 {
        match part {
            Intrinsic::Text => {
                let fit_width = |solver: &mut Self| {
                    let max = sane(solver.measure.max_content_width(id));
                    avail_w.map_or(max, |a| max.min(a))
                };
                match axis {
                    Axis::X => fit_width(self),
                    Axis::Y => {
                        let width = match inner_other {
                            Some(w) => w,
                            None => fit_width(self),
                        };
                        sane(self.measure.height_for_width(id, width))
                    }
                }
            }
            Intrinsic::Natural { width, height } => {
                let (w, h) = (sane(width), sane(height));
                let scale = match avail_w {
                    Some(a) if w > a && w > 0.0 => a / w,
                    _ => 1.0,
                };
                match axis {
                    Axis::X => w * scale,
                    Axis::Y => h * scale,
                }
            }
            Intrinsic::Fixed { width, height } => match axis {
                Axis::X => sane(width),
                Axis::Y => sane(height),
            },
        }
    }

    /// The children's flow extent inside a content box of `size`, where a
    /// scroller's scrolled axes are unbounded (S3).
    fn flow_extent(&mut self, id: NodeId, size: [Option<f64>; 2]) -> Size {
        let fb = match self.style(id).scroll {
            Some(scroll) => FlowBox::scroller(size, scroll),
            None => FlowBox::plain(size),
        };
        self.run_flow(id, &fb, false)
    }

    /// Runs the node's flow; with `place`, pushes one `Placed` per in-flow
    /// child, in layout order. Returns the children's flow extent.
    pub fn run_flow(&mut self, id: NodeId, fb: &FlowBox, place: bool) -> Size {
        match &self.style(id).flow {
            Flow::Horizontal => self.linear(id, Axis::X, fb, place),
            Flow::Vertical => self.linear(id, Axis::Y, fb, place),
            Flow::Wrap { line_gap, line_alignment } => self.wrap(id, fb, place, *line_gap, *line_alignment),
            Flow::Grid { .. } => self.grid(id, fb, place),
            Flow::Overlay => self.overlay(id, fb, place),
            Flow::Free => self.free(id, fb, place),
        }
    }

    // --- horizontal and vertical (L5) ------------------------------------

    fn linear(&mut self, id: NodeId, main: Axis, fb: &FlowBox, place: bool) -> Size {
        let info = self.info(id);
        let len = info.flow_len as usize;
        if len == 0 {
            return Size::ZERO;
        }
        let style = self.style(id);
        let gap = finite(style.gap);
        let cross = main.other();
        let (cm, cc) = (fb.size[main.index()], fb.size[cross.index()]);
        let base = self.s.work.len();
        self.prepare_items(id, main, fb, info.flow_start as usize, len, cc);
        let line = self.resolve_line(main, fb, base, len, cm, cc, gap);
        if place {
            let cm_value = cm.unwrap_or(line.sum_main + line.gaps);
            self.place_line(id, main, fb, base, len, &line, gap, cm_value, 0.0);
        }
        self.s.work.truncate(base);
        Size::from_axes(main, nonneg(line.sum_main + line.gaps), line.cross)
    }

    /// L5 steps 1–2: the inputs each child is measured at, and its basis:
    /// the written basis, 0 for a flexible `fill` (L3), the exact main size,
    /// or else the fit main size.
    fn prepare_items(
        &mut self,
        id: NodeId,
        main: Axis,
        fb: &FlowBox,
        start: usize,
        len: usize,
        cc: Option<f64>,
    ) {
        for i in 0..len {
            let child = self.flow_child(start + i);
            let item = self.prepare_flow_item(id, child, main, fb, cc);
            self.s.work.push(item);
        }
    }

    /// The same real L5 child producer used by a retained linear update.
    pub(super) fn prepare_flow_item(
        &mut self,
        id: NodeId,
        child: NodeId,
        main: Axis,
        fb: &FlowBox,
        cc: Option<f64>,
    ) -> Item {
        let style = self.style(id);
        let cross = main.other();
        let (mi, ci) = (main.index(), cross.index());
        let cm = fb.size[mi];
        let ctx = fb.ctx();
        let cs = self.style(child);
        let stretch = style.align_children == Alignment::Stretch && cs.alignment.is_none();
        let mut fills_cross = false;
        let cross_in = match cs.size(cross) {
            SizeValue::Length(l) => match l.resolve(fb.reference[ci]) {
                Some(v) => AxisIn::Exact(self.clamp(child, cross, v, fb.reference)),
                None => AxisIn::Fit(cc),
            },
            SizeValue::Fill => {
                let target = if fb.scrolled[ci] { fb.reference[ci] } else { cc };
                match target {
                    Some(t) => AxisIn::Exact(self.clamp(child, cross, t, fb.reference)),
                    None => {
                        fills_cross = true;
                        AxisIn::Fit(None)
                    }
                }
            }
            SizeValue::Fit => match cc {
                Some(t) if stretch => AxisIn::Exact(self.clamp(child, cross, t, fb.reference)),
                _ => {
                    fills_cross = stretch;
                    AxisIn::Fit(cc)
                }
            },
        };
        let mut flex_fill = false;
        let main_in = match cs.size(main) {
            SizeValue::Length(l) => match l.resolve(fb.reference[mi]) {
                Some(v) => AxisIn::Exact(self.clamp(child, main, v, fb.reference)),
                None => AxisIn::Fit(None),
            },
            // S3: on a scrolled axis `fill` uses its reference box;
            // unbounded pan has no reference on that axis.
            SizeValue::Fill if fb.scrolled[mi] => match fb.reference[mi] {
                Some(t) => AxisIn::Exact(self.clamp(child, main, t, fb.reference)),
                None => AxisIn::Fit(None),
            },
            SizeValue::Fill if cm.is_some() => {
                flex_fill = true;
                AxisIn::Fit(None)
            }
            SizeValue::Fill | SizeValue::Fit => AxisIn::Fit(None),
        };
        let known_basis = match cs.basis.and_then(|b| b.resolve(fb.reference[mi])) {
            Some(b) => Some(nonneg(b)),
            None if flex_fill => Some(0.0),
            None => match main_in {
                AxisIn::Exact(v) => Some(v),
                AxisIn::Fit(_) => None,
            },
        };
        let (w_in, h_in) = axes(main, main_in, cross_in);
        let eager = self.measures_eagerly(child);
        let (basis, measured) = match known_basis {
            // Step 2: the fit main size, measured at the cross input. A
            // row reads only the width.
            None if main == Axis::X && !eager => (self.width_at(child, w_in, h_in, ctx), None),
            None => {
                let size = self.size_node(child, w_in, h_in, ctx);
                (size.get(main), Some(size))
            }
            // Measuring would give only the cross size at the basis,
            // which only a shrinking column reads (L6), so it waits until
            // read. A child measured eagerly is measured now, unless it
            // is a `fill` with an exact cross size, whose size is known.
            Some(basis) => {
                let now = eager && !(flex_fill && matches!(cross_in, AxisIn::Exact(_)));
                (basis, now.then(|| self.size_node(child, w_in, h_in, ctx)))
            }
        };
        let basis_cross = match cross_in {
            AxisIn::Exact(c) => Some(c),
            AxisIn::Fit(_) => measured.map(|m| m.get(cross)),
        };
        let grow = nonneg(finite(cs.grow));
        let shrink = nonneg(finite(cs.shrink));
        let flexible_main = matches!(cs.size(main), SizeValue::Fit | SizeValue::Fill);
        Item {
            id: child,
            main_in,
            cross_in,
            basis,
            main: basis,
            basis_cross,
            cross: 0.0,
            grow: if grow > 0.0 { grow } else { 1.0 },
            shrink,
            grower: (grow > 0.0 && cm.is_some()) || flex_fill,
            shrinker: shrink > 0.0 && (flexible_main || cs.basis.is_some()),
            frozen: false,
            fills_cross,
            fit_main: matches!(cs.size(main), SizeValue::Fit) && cs.basis.is_none(),
        }
    }

    /// L5 steps 3–4 for the items `[base, base + len)`: grow or shrink, the
    /// main clamps, and the final cross sizes.
    #[allow(clippy::too_many_arguments)]
    fn resolve_line(
        &mut self,
        main: Axis,
        fb: &FlowBox,
        base: usize,
        len: usize,
        cm: Option<f64>,
        cc: Option<f64>,
        gap: f64,
    ) -> Line {
        let cross = main.other();
        let gaps = gap * len.saturating_sub(1) as f64;
        let mut grew = false;
        if let Some(cm) = cm {
            let sum_basis: f64 = (0..len).filter_map(|i| self.item(base + i)).map(|it| it.basis).sum();
            let free = cm - sum_basis - gaps;
            if free > 0.0 {
                grew = self.grow_items(base, len, cm - gaps, main, fb.reference);
            } else if free < 0.0 {
                self.shrink_items(base, len, cm - gaps, main, fb);
            }
        }
        let mut sum_main = 0.0;
        let mut cross_max = 0.0f64;
        for i in 0..len {
            let Some(it) = self.item(base + i) else { break };
            let it = self.resolve_flow_item(it, main, fb);
            sum_main += it.main;
            cross_max = cross_max.max(it.cross);
            self.set_item(base + i, it);
        }
        let line_cc = match cc {
            Some(v) => v,
            None => {
                // L5 step 4: `fill` and stretched children take the largest
                // cross size once it is known.
                let target = cross_max;
                for i in 0..len {
                    let Some(mut it) = self.item(base + i) else { break };
                    if it.fills_cross {
                        it.cross = self.clamp(it.id, cross, target, fb.reference);
                        cross_max = cross_max.max(it.cross);
                        self.set_item(base + i, it);
                    }
                }
                target
            }
        };
        Line { sum_main, gaps, cross: nonneg(cross_max), cc: line_cc, grew }
    }

    pub(super) fn resolve_flow_item(&mut self, mut item: Item, main: Axis, fb: &FlowBox) -> Item {
        item.main = self.clamp(item.id, main, item.main, fb.reference);
        item.cross = match item.cross_in {
            AxisIn::Exact(value) => value,
            AxisIn::Fit(_) => {
                let (w, h) = axes(main, AxisIn::Exact(item.main), item.cross_in);
                self.size_node(item.id, w, h, fb.ctx()).get(main.other())
            }
        };
        item
    }

    /// Grows the growers with the free space, freezing each at its max
    /// (L5 step 3). Returns whether any grower took space.
    fn grow_items(
        &mut self,
        base: usize,
        len: usize,
        space: f64,
        main: Axis,
        reference: [Option<f64>; 2],
    ) -> bool {
        for _ in 0..=len {
            let (mut fixed, mut sum_basis, mut total) = (0.0, 0.0, 0.0);
            for it in (0..len).filter_map(|i| self.item(base + i)) {
                if it.grower && !it.frozen {
                    sum_basis += it.basis;
                    total += it.grow;
                } else {
                    fixed += it.main;
                }
            }
            let free = space - fixed - sum_basis;
            if total <= 0.0 || free <= 0.0 {
                break;
            }
            let mut froze = false;
            for i in 0..len {
                let Some(mut it) = self.item(base + i) else { break };
                if !it.grower || it.frozen {
                    continue;
                }
                let target = it.basis + free * it.grow / total;
                let max = self.style(it.id).max(main).and_then(|l| l.resolve(reference[main.index()]));
                match max {
                    Some(m) if target > m => {
                        it.main = m.max(it.basis);
                        it.frozen = true;
                        froze = true;
                    }
                    _ => it.main = target,
                }
                self.set_item(base + i, it);
            }
            if !froze {
                break;
            }
        }
        (0..len).filter_map(|i| self.item(base + i)).any(|it| it.grower && it.main > it.basis)
    }

    /// Takes the negative free space from the shrinkers in proportion to
    /// `shrink × basis`, freezing each at its minimum (L5 step 3, L6).
    fn shrink_items(&mut self, base: usize, len: usize, space: f64, main: Axis, fb: &FlowBox) {
        let reference = fb.reference;
        for _ in 0..=len {
            let (mut fixed, mut sum_basis, mut scaled) = (0.0, 0.0, 0.0);
            for it in (0..len).filter_map(|i| self.item(base + i)) {
                if it.shrinker && !it.frozen {
                    sum_basis += it.basis;
                    scaled += it.shrink * it.basis;
                } else {
                    fixed += it.main;
                }
            }
            let overflow = fixed + sum_basis - space;
            if scaled <= 0.0 || overflow <= 0.0 {
                break;
            }
            let mut froze = false;
            for i in 0..len {
                let Some(mut it) = self.item(base + i) else { break };
                if !it.shrinker || it.frozen {
                    continue;
                }
                let target = it.basis - overflow * it.shrink * it.basis / scaled;
                let floor = match self.style(it.id).min(main).and_then(|l| l.resolve(reference[main.index()]))
                {
                    Some(m) => nonneg(m),
                    None => {
                        // Only a text's block minimum reads the other size.
                        let width = match main {
                            Axis::X => None,
                            Axis::Y => Some(self.cross_at_basis(&mut it, main, fb)),
                        };
                        self.auto_min(it.id, main, width)
                    }
                };
                if target < floor {
                    it.main = floor.min(it.basis);
                    it.frozen = true;
                    froze = true;
                } else {
                    it.main = target;
                }
                self.set_item(base + i, it);
            }
            if !froze {
                break;
            }
        }
    }

    /// The cross size of an item at the inputs L5 step 1 measures it at,
    /// measured when first read.
    fn cross_at_basis(&mut self, it: &mut Item, main: Axis, fb: &FlowBox) -> f64 {
        if let Some(cross) = it.basis_cross {
            return cross;
        }
        let (w_in, h_in) = axes(main, it.main_in, it.cross_in);
        let cross = self.size_node(it.id, w_in, h_in, fb.ctx()).get(main.other());
        it.basis_cross = Some(cross);
        cross
    }

    /// L5 steps 5–7: main and cross positions and the `x`/`y` offsets of the
    /// items `[base, base + len)`, pushed as placements. `cross_start` is the
    /// line's offset on the cross axis inside the content box.
    #[allow(clippy::too_many_arguments)]
    fn place_line(
        &mut self,
        id: NodeId,
        main: Axis,
        fb: &FlowBox,
        base: usize,
        len: usize,
        line: &Line,
        gap: f64,
        cm: f64,
        cross_start: f64,
    ) {
        let style = self.style(id);
        let dir = self.dir(id);
        let n = len as f64;
        let free = cm - line.sum_main - line.gaps;
        let justify = match style.justification {
            Justification::Start => 0.0,
            Justification::Center => free / 2.0,
            Justification::End => free,
        };
        let (lead, extra) = if free <= 0.0 || line.grew {
            (0.0, 0.0)
        } else {
            match style.distribution {
                Distribution::SpaceBetween if len > 1 => (0.0, free / (n - 1.0)),
                Distribution::SpaceAround => (free / n / 2.0, free / n),
                Distribution::SpaceEvenly => (free / (n + 1.0), free / (n + 1.0)),
                Distribution::Packed | Distribution::SpaceBetween => (justify, 0.0),
            }
        };
        let baselines = if style.align_children == Alignment::Baseline && main == Axis::X {
            let mut list = Vec::with_capacity(len);
            for i in 0..len {
                let Some(it) = self.item(base + i) else { break };
                let size = Size::from_axes(main, it.main, it.cross);
                let baseline = self.baseline_of(it.id, size).unwrap_or(size.height);
                list.push(baseline);
            }
            Some(list)
        } else {
            None
        };
        let max_baseline = baselines.as_ref().map_or(0.0, |list| list.iter().fold(0.0f64, |m, b| m.max(*b)));
        let rtl_main = main == Axis::X && dir == Direction::Rtl;
        let mut cursor = lead;
        for i in 0..len {
            let Some(it) = self.item(base + i) else { break };
            let main_pos = if rtl_main { cm - cursor - it.main } else { cursor };
            cursor += it.main + gap + extra;
            let baseline = baselines.as_ref().map(|list| max_baseline - list.get(i).copied().unwrap_or(0.0));
            let placed = self.place_flow_item(id, main, fb, it, main_pos, cross_start, line.cc, baseline);
            if matches!(style.flow, Flow::Wrap { .. }) {
                let start = fb.origin.y + cross_start;
                self.record_flow_band(id, it.id, start, start + line.cross);
            }
            self.s.placed.push(placed);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn place_flow_item(
        &self,
        id: NodeId,
        main: Axis,
        fb: &FlowBox,
        it: Item,
        main_pos: f64,
        cross_start: f64,
        cc: f64,
        baseline: Option<f64>,
    ) -> Placed {
        let style = self.style(id);
        let cross = main.other();
        let dir = self.dir(id);
        let cs = self.style(it.id);
        let free_cross = cc - it.cross;
        let (start, end) = match (cross, dir) {
            (Axis::X, Direction::Rtl) => (free_cross, 0.0),
            _ => (0.0, free_cross),
        };
        let cross_pos = match cs.alignment {
            Some(a) => match cross {
                Axis::Y => align_v(a.vertical(), cc, it.cross),
                Axis::X => align_h(a.horizontal(), self.dir(it.id), cc, it.cross),
            },
            None => match style.align_children {
                Alignment::Center => free_cross / 2.0,
                Alignment::End => end,
                Alignment::Baseline => baseline.unwrap_or(start),
                Alignment::Start | Alignment::Stretch => start,
            },
        };
        let size = Size::from_axes(main, it.main, it.cross);
        let (x, y) = match main {
            Axis::X => (main_pos, cross_start + cross_pos),
            Axis::Y => (cross_start + cross_pos, main_pos),
        };
        let dx = cs.x.resolve_or_px(fb.reference[0]);
        let dy = cs.y.resolve_or_px(fb.reference[1]);
        let rect = Rect::new(fb.origin.x + x + dx, fb.origin.y + y + dy, size.width, size.height);
        let main_again =
            if it.fit_main && it.main == it.basis { AxisIn::Fit(None) } else { AxisIn::Exact(it.main) };
        let (w_in, h_in) = axes(main, main_again, it.cross_in);
        Placed { id: it.id, rect, w_in, h_in, ctx: fb.ctx() }
    }

    // --- wrap (L7) -------------------------------------------------------

    fn wrap(
        &mut self,
        id: NodeId,
        fb: &FlowBox,
        place: bool,
        line_gap: Option<f64>,
        line_alignment: LineAlignment,
    ) -> Size {
        let info = self.info(id);
        let len = info.flow_len as usize;
        if len == 0 {
            return Size::ZERO;
        }
        let gap = finite(self.style(id).gap);
        let line_gap = line_gap.map_or(gap, finite);
        let cm = fb.size[0];
        let base = self.s.work.len();
        // The line's cross size is unknown while children are measured.
        self.prepare_items(id, Axis::X, fb, info.flow_start as usize, len, None);
        let mut lines: Vec<(usize, usize)> = Vec::new();
        let (mut line_start, mut count, mut line_sum) = (0usize, 0usize, 0.0);
        for i in 0..len {
            let Some(it) = self.item(base + i) else { break };
            let hypothetical = self.clamp(it.id, Axis::X, it.basis, fb.reference);
            let breaks = count > 0 && cm.is_some_and(|cm| line_sum + gap + hypothetical > cm);
            if breaks {
                lines.push((line_start, count));
                line_start = i;
                count = 0;
                line_sum = 0.0;
            }
            line_sum += if count > 0 { gap + hypothetical } else { hypothetical };
            count += 1;
        }
        lines.push((line_start, count));
        let mut results = Vec::with_capacity(lines.len());
        let (mut main_max, mut cross_total) = (0.0f64, 0.0);
        for &(start, count) in &lines {
            let line = self.resolve_line(Axis::X, fb, base + start, count, cm, None, gap);
            main_max = main_max.max(line.sum_main + line.gaps);
            cross_total += line.cross;
            results.push(line);
        }
        cross_total += line_gap * lines.len().saturating_sub(1) as f64;
        if place {
            let cm_value = cm.unwrap_or(main_max);
            let free_cross = fb.size[1].map_or(0.0, |c| c - cross_total);
            let mut y = if free_cross > 0.0 {
                match line_alignment {
                    LineAlignment::Start => 0.0,
                    LineAlignment::Center => free_cross / 2.0,
                    LineAlignment::End => free_cross,
                }
            } else {
                0.0
            };
            for (&(start, count), line) in lines.iter().zip(&results) {
                self.place_line(id, Axis::X, fb, base + start, count, line, gap, cm_value, y);
                y += line.cross + line_gap;
            }
        }
        self.s.work.truncate(base);
        Size::new(nonneg(main_max), nonneg(cross_total))
    }

    // --- overlay (L9) and free (L10) -------------------------------------

    /// The axis input of a child sized against the whole content box.
    fn box_child_in(&self, child: NodeId, axis: Axis, fb: &FlowBox, stretch: bool) -> AxisIn {
        let i = axis.index();
        match self.style(child).size(axis) {
            SizeValue::Length(l) => match l.resolve(fb.reference[i]) {
                Some(v) => AxisIn::Exact(self.clamp(child, axis, v, fb.reference)),
                None => AxisIn::Fit(None),
            },
            SizeValue::Fill => {
                let target = if fb.scrolled[i] { fb.reference[i] } else { fb.size[i] };
                match target {
                    Some(t) => AxisIn::Exact(self.clamp(child, axis, t, fb.reference)),
                    None => AxisIn::Fit(None),
                }
            }
            SizeValue::Fit => match fb.size[i] {
                Some(t) if stretch => AxisIn::Exact(self.clamp(child, axis, t, fb.reference)),
                _ => AxisIn::Fit(None),
            },
        }
    }

    fn overlay(&mut self, id: NodeId, fb: &FlowBox, place: bool) -> Size {
        let info = self.info(id);
        let style = self.style(id);
        let dir = self.dir(id);
        let ctx = fb.ctx();
        let mut extent = Size::ZERO;
        for i in 0..info.flow_len as usize {
            let child = self.flow_child(info.flow_start as usize + i);
            let cs = self.style(child);
            let stretch = cs.alignment.is_none() && style.align_children == Alignment::Stretch;
            let w_in = self.box_child_in(child, Axis::X, fb, stretch);
            let h_in = self.box_child_in(child, Axis::Y, fb, false);
            let size = self.size_node(child, w_in, h_in, ctx);
            extent.width = extent.width.max(size.width);
            extent.height = extent.height.max(size.height);
            if !place {
                continue;
            }
            let bw = fb.size[0].unwrap_or(size.width);
            let bh = fb.size[1].unwrap_or(size.height);
            let (x, y) = match cs.alignment {
                Some(a) => (
                    align_h(a.horizontal(), self.dir(child), bw, size.width),
                    align_v(a.vertical(), bh, size.height),
                ),
                None => {
                    let free_h = bh - size.height;
                    let y = match style.justification {
                        Justification::Start => 0.0,
                        Justification::Center => free_h / 2.0,
                        Justification::End => free_h,
                    };
                    let free_w = bw - size.width;
                    let x = match (style.align_children, dir) {
                        (Alignment::Center, _) => free_w / 2.0,
                        (Alignment::End, Direction::Ltr) => free_w,
                        (Alignment::End, Direction::Rtl) => 0.0,
                        (_, Direction::Ltr) => 0.0,
                        (_, Direction::Rtl) => free_w,
                    };
                    (x, y)
                }
            };
            let dx = cs.x.resolve_or_px(fb.reference[0]);
            let dy = cs.y.resolve_or_px(fb.reference[1]);
            let rect = Rect::new(fb.origin.x + x + dx, fb.origin.y + y + dy, size.width, size.height);
            self.s.placed.push(Placed { id: child, rect, w_in, h_in, ctx });
        }
        extent
    }

    fn free(&mut self, id: NodeId, fb: &FlowBox, place: bool) -> Size {
        let info = self.info(id);
        let ctx = fb.ctx();
        let mut extent = Size::ZERO;
        for i in 0..info.flow_len as usize {
            let child = self.flow_child(info.flow_start as usize + i);
            let cs = self.style(child);
            let w_in = self.box_child_in(child, Axis::X, fb, false);
            let h_in = self.box_child_in(child, Axis::Y, fb, false);
            let size = self.size_node(child, w_in, h_in, ctx);
            let dx = cs.x.resolve_or_px(fb.reference[0]);
            let dy = cs.y.resolve_or_px(fb.reference[1]);
            extent.width = extent.width.max(dx + size.width);
            extent.height = extent.height.max(dy + size.height);
            if !place {
                continue;
            }
            let (x, y) = match (cs.alignment, fb.size[0], fb.size[1]) {
                (Some(a), Some(bw), Some(bh)) => (
                    align_h(a.horizontal(), self.dir(child), bw, size.width) + dx,
                    align_v(a.vertical(), bh, size.height) + dy,
                ),
                _ => (dx, dy),
            };
            let rect = Rect::new(fb.origin.x + x, fb.origin.y + y, size.width, size.height);
            self.s.placed.push(Placed { id: child, rect, w_in, h_in, ctx });
        }
        Size::new(nonneg(extent.width), nonneg(extent.height))
    }

    // --- automatic minimum (L6) and baselines (L12) ----------------------

    /// The automatic minimum of `id` on `axis`; `other` is its border-box
    /// size on the other axis, the width a text's block minimum breaks at.
    /// The minimum on the x axis never reads it.
    fn auto_min(&mut self, id: NodeId, axis: Axis, other: Option<f64>) -> f64 {
        let style = self.style(id);
        if style.clipping || style.scrolls(axis) {
            return 0.0;
        }
        if let Some((key, value)) = self.info(id).auto_min[axis.index()]
            && key == other
        {
            return value;
        }
        let pads = self.pads(id);
        let inner_other = other.map(|o| nonneg(o - pads.along(axis.other())));
        let content = match (style.content.has_text(), axis) {
            (true, Axis::X) => sane(self.measure.min_content_width(id)),
            (true, Axis::Y) => inner_other.map_or(0.0, |w| sane(self.measure.min_content_height(id, w))),
            _ => 0.0,
        };
        let children = self.child_minimum(id, axis, inner_other);
        let value = content.max(children) + pads.along(axis);
        if let Some(info) = self.info_mut(id) {
            info.auto_min[axis.index()] = Some((other, value));
        }
        value
    }

    /// The flow extent `id` would have if every in-flow child took its
    /// minimum on `axis`: its `min`, its px size when it has one, or its
    /// automatic minimum. Children are given the parent's content size on
    /// the other axis.
    fn child_minimum(&mut self, id: NodeId, axis: Axis, inner_other: Option<f64>) -> f64 {
        let info = self.info(id);
        let len = info.flow_len as usize;
        if len == 0 {
            return 0.0;
        }
        let style = self.style(id);
        let free = matches!(style.flow, Flow::Free);
        let (mut sum, mut max) = (0.0, 0.0f64);
        for i in 0..len {
            let child = self.flow_child(info.flow_start as usize + i);
            let cs = self.style(child);
            let mut m = match cs.min(axis).and_then(|l| l.resolve(None)) {
                Some(v) => nonneg(v),
                None => match cs.size(axis) {
                    SizeValue::Length(l) if l.percent == 0.0 => nonneg(finite(l.px)),
                    _ => self.auto_min(child, axis, inner_other),
                },
            };
            if free {
                m += cs.offset(axis).resolve_or_px(None);
            }
            sum += m;
            max = max.max(m);
        }
        let gap = finite(style.gap);
        let gaps = gap * (len - 1) as f64;
        let value = match (&style.flow, axis) {
            (Flow::Horizontal, Axis::X) | (Flow::Vertical, Axis::Y) => sum + gaps,
            (Flow::Wrap { line_gap, .. }, Axis::Y) => sum + line_gap.map_or(gap, finite) * (len - 1) as f64,
            _ => max,
        };
        nonneg(value)
    }

    /// L12: the first baseline of `id` laid out at `size`, from its top:
    /// its own text's, else that of the first in-flow child that has one.
    ///
    /// Each node and size is solved once per layout: solving lays the
    /// node's flow out again and asks for its children's baselines, which a
    /// baseline-aligned flow has just asked for while placing them, so
    /// without the memo the work would double with every nested level. A
    /// memoized baseline stays right: it is only asked for while an
    /// ancestor places its children, before the node is arranged, and the
    /// sizes in its subtree change only when its virtual items are arranged
    /// (S7).
    fn baseline_of(&mut self, id: NodeId, size: Size) -> Option<f64> {
        let key = [size.width.to_bits(), size.height.to_bits()];
        if let Some(baseline) = self.s.baselines.get(id, key) {
            return baseline;
        }
        let baseline = self.solve_baseline(id, size);
        self.s.baselines.put(id, key, baseline);
        baseline
    }

    fn solve_baseline(&mut self, id: NodeId, size: Size) -> Option<f64> {
        let cb = content_box(size, self.pads(id), self.dir(id));
        if self.style(id).content.has_text()
            && let Some(b) = self.measure.first_baseline(id, cb.width)
        {
            return Some(cb.y + finite(b));
        }
        if self.info(id).flow_len == 0 {
            return None;
        }
        let base = self.s.placed.len();
        self.run_flow(id, &FlowBox::plain([Some(cb.width), Some(cb.height)]).at(cb.origin()), true);
        let count = self.s.placed.len() - base;
        let mut found = None;
        for i in 0..count {
            let Some(placed) = self.s.placed.get(base + i).copied() else { break };
            if let Some(b) = self.baseline_of(placed.id, placed.rect.size()) {
                found = Some(placed.rect.y + b);
                break;
            }
        }
        self.s.placed.truncate(base);
        found
    }
}
