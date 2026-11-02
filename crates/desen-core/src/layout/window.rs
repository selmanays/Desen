//! Exact retained linear placements and an interval index of their boxes.
//! Canonical f64 geometry is preserved. Exact dyadic prefixes can be updated
//! as integer sums; other geometry keeps the original full construction.

use super::engine::{FlowBox, Placed};
use super::geom::{Axis, Rect, Size};
use super::style::{Alignment, Direction, Distribution, Justification};
use super::tree::NodeId;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct WindowKey {
    pub generation: u32,
    pub children_revision: u64,
    pub order_revision: u64,
    pub direction: Direction,
    pub align: Alignment,
    pub distribution: Distribution,
    pub justification: Justification,
    pub gap: u64,
    pub axis: Axis,
    pub projected_order: bool,
}

#[derive(Debug, Clone, Copy)]
struct Bound {
    at: f64,
    index: usize,
}

#[derive(Debug)]
pub(super) struct LinearWindow {
    pub key: WindowKey,
    pub measure_box: FlowBox,
    pub extent: Size,
    pub next_extent: Size,
    pub source_mark: u64,
    pub dynamic: bool,
    pub placement_box: Option<FlowBox>,
    pub items: Vec<Placed>,
    starts: [Vec<Bound>; 2],
    ends: [Vec<Bound>; 2],
    ids: Vec<(NodeId, usize)>,
    pub active: Vec<usize>,
    ranks: Vec<usize>,
    offsets: Vec<i64>,
    prefix: Option<ExactPrefix>,
}

impl LinearWindow {
    pub fn seed(key: WindowKey, measure_box: FlowBox, extent: Size) -> Self {
        Self {
            key,
            measure_box,
            extent,
            next_extent: extent,
            source_mark: 0,
            dynamic: false,
            placement_box: None,
            items: Vec::new(),
            starts: std::array::from_fn(|_| Vec::new()),
            ends: std::array::from_fn(|_| Vec::new()),
            ids: Vec::new(),
            active: Vec::new(),
            ranks: Vec::new(),
            offsets: Vec::new(),
            prefix: None,
        }
    }

    pub fn ready(&self) -> bool {
        self.placement_box.is_some()
    }

    pub fn build(&mut self, placement_box: FlowBox, items: &[Placed]) -> bool {
        self.placement_box = None;
        self.prefix = None;
        self.ranks = Vec::new();
        self.offsets = Vec::new();
        if items.is_empty()
            || !self.extent.width.is_finite()
            || !self.extent.height.is_finite()
            || items.iter().any(|item| {
                let rect = item.rect;
                ![rect.x, rect.y, rect.width, rect.height, rect.right(), rect.bottom()]
                    .into_iter()
                    .all(f64::is_finite)
            })
        {
            return false;
        }
        self.items = items.to_vec();
        for axis in [Axis::X, Axis::Y] {
            let at = axis.index();
            self.starts[at] = items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    #[cfg(test)]
                    record_work(0);
                    Bound { at: start(item.rect, axis), index }
                })
                .collect();
            self.ends[at] = items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    #[cfg(test)]
                    record_work(0);
                    Bound { at: end(item.rect, axis), index }
                })
                .collect();
            let order = |a: &Bound, b: &Bound| {
                #[cfg(test)]
                record_work(0);
                a.at.total_cmp(&b.at).then(a.index.cmp(&b.index))
            };
            self.starts[at].sort_unstable_by(order);
            self.ends[at].sort_unstable_by(order);
        }
        self.ids = items.iter().enumerate().map(|(index, item)| (item.id, index)).collect();
        self.ids.sort_unstable();
        // Exact canonical prefixes must be disjoint on their flow axis.
        // Overlapping/reordered geometry keeps the existing general solver.
        let main = self.key.axis;
        let ordered = &self.starts[main.index()];
        if ordered.windows(2).any(|pair| end(items[pair[0].index].rect, main) > pair[1].at) {
            self.items.clear();
            self.starts = std::array::from_fn(|_| Vec::new());
            self.ends = std::array::from_fn(|_| Vec::new());
            self.ids.clear();
            return false;
        }
        self.placement_box = Some(placement_box);
        self.seed_prefix();
        true
    }

    pub fn index(&self, id: NodeId) -> Option<usize> {
        let at = self.ids.binary_search_by_key(&id, |&(id, _)| id).ok()?;
        Some(self.ids[at].1)
    }

    /// Two binary prefix bounds select the exact overlapping main-axis
    /// interval. Cross-axis clipping and final authored order follow.
    pub fn query(&self, window: Rect, found: &mut Vec<usize>) {
        found.clear();
        let axis = self.key.axis;
        let lo = self.ends[axis.index()]
            .partition_point(|bound| self.bound_at(*bound, axis, true) <= start(window, axis));
        let hi = self.starts[axis.index()]
            .partition_point(|bound| self.bound_at(*bound, axis, false) < end(window, axis));
        for bound in self.starts[axis.index()].get(lo..hi).unwrap_or(&[]) {
            if self.item(bound.index).rect.intersects(&window) {
                found.push(bound.index);
            }
        }
    }

    /// Exactly the separating-axis constraints contributed by all outside
    /// boxes. Kept items contribute nothing, as in arrange_in_flow.
    pub fn outside_constraints(&self, window: Rect, kept: &[usize]) -> Option<[(f64, f64); 2]> {
        Some([self.outside_axis(window, kept, Axis::X)?, self.outside_axis(window, kept, Axis::Y)?])
    }

    fn outside_axis(&self, window: Rect, kept: &[usize], axis: Axis) -> Option<(f64, f64)> {
        let mut result = (f64::NEG_INFINITY, f64::INFINITY);
        let i = axis.index();
        let lo = start(window, axis);
        let hi = end(window, axis);
        if ![lo, hi].into_iter().all(f64::is_finite) {
            return None;
        }
        // A far finite box can still overflow subtraction. The original
        // observer invalidates the range in that case; use its full path.
        for bound in self.starts[i].first().into_iter().chain(self.starts[i].last()) {
            if !(self.bound_at(*bound, axis, false) - hi).is_finite() {
                return None;
            }
        }
        for bound in self.ends[i].first().into_iter().chain(self.ends[i].last()) {
            if !(self.bound_at(*bound, axis, true) - lo).is_finite() {
                return None;
            }
        }
        let before = self.ends[i].partition_point(|bound| self.bound_at(*bound, axis, true) <= lo);
        if let Some(bound) =
            self.ends[i][..before].iter().rev().find(|bound| kept.binary_search(&bound.index).is_err())
        {
            result.0 = self.bound_at(*bound, axis, true) - lo;
        }
        let after = self.starts[i].partition_point(|bound| self.bound_at(*bound, axis, false) < hi);
        if let Some(bound) =
            self.starts[i][after..].iter().find(|bound| kept.binary_search(&bound.index).is_err())
        {
            result.1 = self.bound_at(*bound, axis, false) - hi;
        }
        Some(result)
    }

    /// A contiguous physical interval needs one prefix-tree seek; actual
    /// rows and separating bounds then advance through retained leaves.
    pub fn select_window(
        &self,
        window: Rect,
        kept: &[usize],
        rows: &mut Vec<(usize, Placed)>,
    ) -> Option<[(f64, f64); 2]> {
        rows.clear();
        let Some(prefix) = &self.prefix else {
            let result = self.outside_constraints(window, kept)?;
            let mut selected = Vec::new();
            self.query(window, &mut selected);
            rows.extend(selected.into_iter().map(|index| (index, self.items[index])));
            rows.sort_unstable_by_key(|row| row.0);
            return Some(result);
        };
        let axis = self.key.axis;
        let lo = start(window, axis);
        let hi = end(window, axis);
        if ![lo, hi].into_iter().all(f64::is_finite) {
            return None;
        }
        let ordered = &self.starts[axis.index()];
        let (before, last_sum) = prefix.starts_before(lo, true);
        let (mut first, mut first_sum) = if before == 0 {
            (0, 0)
        } else {
            let rank = before - 1;
            let index = ordered[rank].index;
            let at = (prefix.origin + last_sum) as f64 / 64.0;
            if at + self.items[index].rect.size().get(axis) <= lo {
                (before, last_sum + prefix.steps[rank])
            } else {
                (rank, last_sum)
            }
        };
        let (range_first, range_sum) = (first, first_sum);
        while first < ordered.len() {
            let at = (prefix.origin + first_sum) as f64 / 64.0;
            if at >= hi {
                break;
            }
            #[cfg(test)]
            record_work(1);
            let index = ordered[first].index;
            let mut item = self.items[index];
            match axis {
                Axis::X => item.rect.x = at,
                Axis::Y => item.rect.y = at,
            }
            if item.rect.intersects(&window) {
                rows.push((index, item));
            }
            first_sum += prefix.steps[first];
            first += 1;
        }
        let mut result = [(f64::NEG_INFINITY, f64::INFINITY); 2];
        result[axis.other().index()] = self.outside_axis(window, kept, axis.other())?;
        let (mut rank, mut sum) = (range_first, range_sum);
        while rank > 0 {
            rank -= 1;
            sum -= prefix.steps[rank];
            #[cfg(test)]
            record_work(1);
            let index = ordered[rank].index;
            if kept.binary_search(&index).is_err() {
                let end = (prefix.origin + sum) as f64 / 64.0 + self.items[index].rect.size().get(axis);
                let distance = end - lo;
                if !distance.is_finite() {
                    return None;
                }
                result[axis.index()].0 = distance;
                break;
            }
        }
        while first < ordered.len() {
            #[cfg(test)]
            record_work(1);
            let index = ordered[first].index;
            if kept.binary_search(&index).is_err() {
                let distance = (prefix.origin + first_sum) as f64 / 64.0 - hi;
                if !distance.is_finite() {
                    return None;
                }
                result[axis.index()].1 = distance;
                break;
            }
            first_sum += prefix.steps[first];
            first += 1;
        }
        if axis == Axis::X && self.key.direction == Direction::Rtl {
            rows.reverse();
        }
        Some(result)
    }

    /// Materializes a caller-requested complete readout snapshot in one
    /// physical-order pass. Ordinary getters retain O(log N) random access;
    /// a full snapshot must not repeat that lookup for each native row.
    pub fn visit_items(&self, mut visit: impl FnMut(Placed)) {
        if let Some(prefix) = &self.prefix {
            let mut at = prefix.origin;
            for (rank, bound) in self.starts[self.key.axis.index()].iter().enumerate() {
                let mut item = self.items[bound.index];
                match self.key.axis {
                    Axis::X => item.rect.x = at as f64 / 64.0,
                    Axis::Y => item.rect.y = at as f64 / 64.0,
                }
                visit(item);
                at += prefix.steps[rank];
            }
        } else {
            for &item in &self.items {
                visit(item);
            }
        }
    }

    pub fn rank(&self, index: usize) -> usize {
        self.ranks[index]
    }
    pub fn offset(&self, index: usize) -> Option<i64> {
        self.offsets.get(index).copied()
    }

    pub fn local_position(&self, index: usize, earlier_delta: i64, fb: &FlowBox) -> Option<f64> {
        let prefix = self.prefix.as_ref()?;
        let origin = units(match self.key.axis {
            Axis::X => fb.origin.x,
            Axis::Y => fb.origin.y,
        })?;
        let position = prefix.origin + prefix.sum(self.ranks[index]) + earlier_delta;
        let natural = position - origin - self.offset(index)?;
        (natural.abs() <= (1i64 << 52)).then_some(natural as f64 / 64.0)
    }

    pub fn can_update_locally(&self, key: WindowKey, measure_box: &FlowBox) -> bool {
        self.ready()
            && self.dynamic
            && self.compatible(key)
            && self.same_measure_box(measure_box)
            && self.prefix.is_some()
            && self.offsets.len() == self.items.len()
            && key.distribution == Distribution::Packed
            && key.justification == Justification::Start
            && self.placement_box.is_some_and(|fb| {
                fb.size[key.axis.index()].is_none_or(|n| n.to_bits() == self.extent.get(key.axis).to_bits())
                    && fb.size[key.axis.other().index()].is_some()
            })
    }

    pub fn compatible(&self, key: WindowKey) -> bool {
        WindowKey { children_revision: key.children_revision, ..self.key } == key
    }

    pub fn item(&self, index: usize) -> Placed {
        let mut item = self.items[index];
        if let Some(prefix) = &self.prefix
            && prefix.changed
        {
            let at = (prefix.origin + prefix.sum(self.ranks[index])) as f64 / 64.0;
            match self.key.axis {
                Axis::X => item.rect.x = at,
                Axis::Y => item.rect.y = at,
            }
        }
        item
    }

    fn bound_at(&self, bound: Bound, axis: Axis, trailing: bool) -> f64 {
        if axis != self.key.axis || self.prefix.as_ref().is_none_or(|prefix| !prefix.changed) {
            return bound.at;
        }
        let rect = self.item(bound.index).rect;
        if trailing { end(rect, axis) } else { start(rect, axis) }
    }

    fn seed_prefix(&mut self) {
        let ordered = &self.starts[self.key.axis.index()];
        let mut steps = Vec::with_capacity(ordered.len());
        let Some(origin) = ordered.first().and_then(|b| units(b.at)) else { return };
        let mut ranks = vec![0; self.items.len()];
        for (rank, bound) in ordered.iter().enumerate() {
            let expected = if self.key.axis == Axis::X && self.key.direction == Direction::Rtl {
                ordered.len() - rank - 1
            } else {
                rank
            };
            if bound.index != expected {
                return;
            }
            let Some(at) = units(bound.at) else {
                return;
            };
            let item = self.items[bound.index];
            // Rounded end-start can hide a non-dyadic real dimension at
            // large coordinates. The stored actual measurement itself must
            // be exact before a different prefix can reuse it.
            let Some(size) = units(item.rect.size().get(self.key.axis)) else {
                return;
            };
            if size <= 0 {
                return;
            }
            let Some(next) = ordered.get(rank + 1).map_or_else(|| Some(at + size), |b| units(b.at)) else {
                return;
            };
            if next < at + size {
                return;
            }
            steps.push(next - at);
            ranks[bound.index] = rank;
        }
        let Some(prefix) = ExactPrefix::new(origin, &steps) else {
            self.ranks.clear();
            return;
        };
        let Some(placement) = self.placement_box else { return };
        let Some(flow_origin) = units(match self.key.axis {
            Axis::X => placement.origin.x,
            Axis::Y => placement.origin.y,
        }) else {
            return;
        };
        let Some(extent) = units(self.extent.get(self.key.axis)) else { return };
        let Some(cm) = placement.size[self.key.axis.index()].map_or(Some(extent), units) else { return };
        let Some(gap) = units(f64::from_bits(self.key.gap)).filter(|n| *n >= 0) else { return };
        let mut offsets = Vec::with_capacity(self.items.len());
        let mut cursor = 0i64;
        for item in &self.items {
            let Some(size) = units(item.rect.size().get(self.key.axis)) else { return };
            let Some(at) = units(start(item.rect, self.key.axis)) else { return };
            let natural = if self.key.axis == Axis::X && self.key.direction == Direction::Rtl {
                cm - cursor - size
            } else {
                cursor
            };
            let offset = at - flow_origin - natural;
            if offset.abs() > (1i64 << 52) {
                return;
            }
            offsets.push(offset);
            cursor += size + gap;
        }
        self.ranks = ranks;
        self.offsets = offsets;
        self.prefix = Some(prefix);
    }

    /// Updates only real changed measurements. All non-dyadic or coupled
    /// geometry keeps the original canonical full-index construction.
    pub fn update(&mut self, key: WindowKey, fb: FlowBox, changes: &[(usize, Placed)]) -> bool {
        let axis = key.axis;
        let Some(old_box) = self.placement_box else { return false };
        let mut comparable = old_box;
        comparable.size[axis.index()] = fb.size[axis.index()];
        if !self.dynamic
            || !self.compatible(key)
            || !same_box(&comparable, &fb)
            || key.distribution != Distribution::Packed
            || key.justification != Justification::Start
            || self.extent.get(axis.other()).to_bits() != self.next_extent.get(axis.other()).to_bits()
            || old_box.size[axis.index()].is_some_and(|n| n.to_bits() != self.extent.get(axis).to_bits())
            || fb.size[axis.index()].is_some_and(|n| n.to_bits() != self.next_extent.get(axis).to_bits())
            || units(f64::from_bits(key.gap)).is_none_or(|gap| gap < 0)
        {
            return false;
        }
        let Some(prefix) = self.prefix.as_mut() else { return false };
        let Some(old_extent) = units(self.extent.get(axis)) else { return false };
        let Some(new_extent) = units(self.next_extent.get(axis)) else { return false };
        // From the first mutation until commit, this partial index is not
        // reusable. The caller either rebuilds from actual full placements
        // or drops it; a failed update cannot retain a ready partial tree.
        self.placement_box = None;
        let mut total = 0i64;
        for &(index, actual) in changes {
            let old = self.items[index];
            if old.id != actual.id
                || start(old.rect, axis.other()).to_bits() != start(actual.rect, axis.other()).to_bits()
                || end(old.rect, axis.other()).to_bits() != end(actual.rect, axis.other()).to_bits()
            {
                return false;
            }
            let Some(before) = units(old.rect.size().get(axis)) else { return false };
            let Some(after) = units(actual.rect.size().get(axis)).filter(|n| *n > 0) else { return false };
            let delta = after - before;
            if !prefix.add(self.ranks[index], delta) {
                return false;
            }
            total += delta;
            self.items[index] = actual;
        }
        if new_extent - old_extent != total
            || (prefix.origin + prefix.sum(self.items.len())).abs() > (1i64 << 52)
        {
            return false;
        }
        for &(index, actual) in changes {
            // Check the model directly, independent of `changed` and the
            // just-written item. In particular a zero size delta must not
            // admit an authored main-axis displacement with stale bounds.
            let expected = (prefix.origin + prefix.sum(self.ranks[index])) as f64 / 64.0;
            if expected.to_bits() != start(actual.rect, axis).to_bits() {
                return false;
            }
        }
        self.key = key;
        self.extent = self.next_extent;
        self.placement_box = Some(fb);
        true
    }

    pub fn same_measure_box(&self, fb: &FlowBox) -> bool {
        same_box(&self.measure_box, fb)
    }

    pub fn same_inputs(&self, fb: &FlowBox) -> bool {
        self.placement_box.as_ref().is_some_and(|old| same_box(old, fb))
    }

    #[cfg(test)]
    pub fn retained_heap_bytes(&self) -> usize {
        self.items.capacity() * std::mem::size_of::<Placed>()
            + self.starts.iter().chain(&self.ends).map(|v| v.capacity()).sum::<usize>()
                * std::mem::size_of::<Bound>()
            + self.ids.capacity() * std::mem::size_of::<(NodeId, usize)>()
            + self.active.capacity() * std::mem::size_of::<usize>()
            + self.ranks.capacity() * std::mem::size_of::<usize>()
            + self.offsets.capacity() * std::mem::size_of::<i64>()
            + self
                .prefix
                .as_ref()
                .map_or(0, |p| (p.tree.capacity() + p.steps.capacity()) * std::mem::size_of::<i64>())
    }
}

fn start(rect: Rect, axis: Axis) -> f64 {
    match axis {
        Axis::X => rect.x,
        Axis::Y => rect.y,
    }
}
fn end(rect: Rect, axis: Axis) -> f64 {
    match axis {
        Axis::X => rect.right(),
        Axis::Y => rect.bottom(),
    }
}

fn same_box(a: &FlowBox, b: &FlowBox) -> bool {
    fn optional(a: Option<f64>, b: Option<f64>) -> bool {
        match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => a.to_bits() == b.to_bits(),
            _ => false,
        }
    }
    a.size.into_iter().zip(b.size).all(|(a, b)| optional(a, b))
        && a.avail.into_iter().zip(b.avail).all(|(a, b)| optional(a, b))
        && a.reference.into_iter().zip(b.reference).all(|(a, b)| optional(a, b))
        && a.scrolled == b.scrolled
        && a.origin.x.to_bits() == b.origin.x.to_bits()
        && a.origin.y.to_bits() == b.origin.y.to_bits()
}

#[cfg(test)]
std::thread_local! {
    static WORK: std::cell::Cell<[usize; 4]> = const { std::cell::Cell::new([0; 4]) };
}

#[cfg(test)]
pub(super) fn record_work(owner: usize) {
    WORK.with(|work| {
        let mut counts = work.get();
        counts[owner] += 1;
        work.set(counts);
    });
}

#[cfg(test)]
pub(super) fn take_work() -> [usize; 4] {
    WORK.with(|work| work.replace([0; 4]))
}

// Integer units are admitted only when the original f64 geometry is already
// exact at 1/64px. This is not a rounding policy or a change to authored values.
pub(super) fn units(value: f64) -> Option<i64> {
    let scaled = value * 64.0;
    (scaled.is_finite()
        && scaled.fract() == 0.0
        && !(value == 0.0 && value.is_sign_negative())
        && scaled.abs() <= (1u64 << 52) as f64)
        .then_some(scaled as i64)
}

#[derive(Debug)]
struct ExactPrefix {
    origin: i64,
    tree: Vec<i64>,
    steps: Vec<i64>,
    changed: bool,
}
impl ExactPrefix {
    fn new(origin: i64, steps: &[i64]) -> Option<Self> {
        let mut prefix =
            Self { origin, tree: vec![0; steps.len() + 1], steps: vec![0; steps.len()], changed: false };
        for (index, &step) in steps.iter().enumerate() {
            if !prefix.add(index, step) {
                return None;
            }
        }
        prefix.changed = false;
        ((origin + prefix.sum(steps.len())).abs() <= (1i64 << 52)).then_some(prefix)
    }
    fn add(&mut self, index: usize, delta: i64) -> bool {
        let Some(step) = self.steps.get(index).and_then(|old| old.checked_add(delta)).filter(|n| *n >= 0)
        else {
            return false;
        };
        self.changed |= delta != 0;
        let mut at = index + 1;
        while at < self.tree.len() {
            #[cfg(test)]
            record_work(1);
            let Some(next) = self.tree[at].checked_add(delta) else { return false };
            if next < 0 {
                return false;
            }
            self.tree[at] = next;
            at += at & at.wrapping_neg();
        }
        self.steps[index] = step;
        true
    }

    fn starts_before(&self, coordinate: f64, inclusive: bool) -> (usize, i64) {
        let admits = |at: i64| {
            let at = (self.origin + at) as f64 / 64.0;
            at < coordinate || (inclusive && at == coordinate)
        };
        if self.steps.is_empty() || !admits(0) {
            return (0, 0);
        }
        let (mut rank, mut sum) = (0usize, 0i64);
        let mut bit = 1usize << self.steps.len().ilog2();
        while bit != 0 {
            let next = rank + bit;
            if next < self.steps.len() {
                #[cfg(test)]
                record_work(1);
                let candidate = sum + self.tree[next];
                if admits(candidate) {
                    rank = next;
                    sum = candidate;
                }
            }
            bit >>= 1;
        }
        (rank + 1, sum)
    }

    fn sum(&self, mut count: usize) -> i64 {
        let mut total = 0i64;
        while count > 0 {
            #[cfg(test)]
            record_work(1);
            total += self.tree[count];
            count &= count - 1;
        }
        total
    }
}
