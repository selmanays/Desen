//! Source-derived clock demand, prepared with the stop graph rather than on
//! each clock sample. Holds wake at authored boundaries instead of busy ticks.
use crate::value::Value;
#[derive(Clone, Copy)]
enum Kind {
    Fixed,
    Smooth,
    StepStart,
    StepEnd,
    Discrete,
}
#[derive(Clone, Copy)]
struct Interval {
    start: f64,
    end: f64,
    kind: Kind,
}
#[derive(Default)]
pub(crate) struct Plan {
    intervals: Vec<Interval>,
    constant: bool,
    starts: bool,
}
#[derive(Clone, Copy)]
pub(crate) enum Demand {
    Still,
    Vsync,
    Boundary { at: f64, changes: bool },
}
impl Plan {
    pub(crate) fn heap_bytes(&self) -> usize {
        self.intervals.capacity() * std::mem::size_of::<Interval>()
    }
    pub(crate) fn single_step_end(&self) -> bool {
        matches!(self.intervals.as_slice(),[range] if range.start==0.0&&range.end==1.0&&matches!(range.kind,Kind::StepEnd))
    }
    pub(crate) fn wants_start(&self) -> bool {
        self.starts
    }
    pub(crate) fn prepare(prepared: &Value, leaf: crate::schema::Leaf) -> Self {
        let Value::Record(data) = prepared else {
            return Self::default();
        };
        let Some(resolved) = data.get("resolved") else {
            return Self::default();
        };
        let Some(Value::List(stops)) = data.get("stops") else {
            return Self::default();
        };
        let default = data.get("easing").unwrap_or(&Value::None);
        let mut points = Vec::new();
        for stop in stops.iter() {
            if let Value::Record(stop) = stop
                && let (Some(Value::Number(at)), Some(value)) = (stop.get("at"), stop.get("value"))
            {
                let easing = stop.get("easing").filter(|value| !value.is_none()).unwrap_or(default);
                if points.last().is_some_and(|(prior, _, _)| prior == at) {
                    points.pop();
                }
                points.push((*at, value, easing));
            }
        }
        if points.is_empty() {
            return Self::default();
        }
        if points.first().is_some_and(|point| point.0 > 0.0) {
            points.insert(0, (0.0, resolved, default));
        }
        if points.last().is_some_and(|point| point.0 < 1.0) {
            points.push((1.0, resolved, default));
        }
        let constant = points.iter().all(|(_, value, _)| *value == points[0].1);
        let mut intervals = Vec::with_capacity(points.len().saturating_sub(1));
        for pair in points.windows(2) {
            let (a, av, easing) = pair[0];
            let (b, bv, _) = pair[1];
            let kind = if av == bv {
                Kind::Fixed
            } else if !super::value::can_interpolate(
                av,
                bv,
                leaf.entry().and_then(|entry| entry.ty) == Some("list<Shadow>"),
            ) {
                Kind::Discrete
            } else {
                match easing {
                    Value::Symbol(name) if &**name == "step-start" => Kind::StepStart,
                    Value::Symbol(name) if &**name == "step-end" => Kind::StepEnd,
                    _ => Kind::Smooth,
                }
            };
            intervals.push(Interval { start: a, end: b, kind });
        }
        Self { intervals, constant, starts: !constant || points[0].1 != resolved }
    }
    pub(crate) fn demand(&self, u: f64, reverse: bool) -> Demand {
        if self.constant {
            return Demand::Still;
        }
        let interval = if reverse {
            self.intervals.iter().rev().find(|range| range.start < u && u <= range.end)
        } else {
            self.intervals.iter().find(|range| range.start <= u && u < range.end)
        };
        let Some(range) = interval else {
            return Demand::Still;
        };
        let (start, end) = (range.start, range.end);
        let boundary = |at, changes| Demand::Boundary { at, changes };
        match (range.kind, reverse) {
            (Kind::Smooth, _) => Demand::Vsync,
            (Kind::Fixed, false) => boundary(end, false),
            (Kind::Fixed, true) => boundary(start, false),
            (Kind::StepStart, false) if u == start => Demand::Vsync,
            (Kind::StepStart, false) => boundary(end, false),
            (Kind::StepStart, true) => boundary(start, true),
            (Kind::StepEnd, true) if u == end => Demand::Vsync,
            (Kind::StepEnd, false) => boundary(end, true),
            (Kind::StepEnd, true) => boundary(start, false),
            (Kind::Discrete, false) => {
                let middle = (start + end) / 2.0;
                if u < middle { boundary(middle, true) } else { boundary(end, false) }
            }
            (Kind::Discrete, true) => {
                let middle = (start + end) / 2.0;
                if u == middle {
                    Demand::Vsync
                } else if u > middle {
                    boundary(middle, false)
                } else {
                    boundary(start, false)
                }
            }
        }
    }
}
