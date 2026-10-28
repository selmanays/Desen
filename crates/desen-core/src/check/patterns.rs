//! Symbolic rectangular pattern space. Columns keep their own domains;
//! subtracting a written row never enumerates the tuple's Cartesian product.
use std::collections::BTreeSet;

use super::Checker;
use crate::syntax::node::{MatchArm, Node};
use crate::types::Type;
use crate::value::Value;

pub(super) struct Analysis {
    pub useful: Vec<bool>,
    pub exhaustive: bool,
    pub finite: bool,
}

#[derive(Clone)]
enum Base {
    Point(Value),
    Open(Type),
}
#[derive(Clone)]
struct Region {
    base: Base,
    positive: Vec<Value>,
    negative: Vec<Value>,
}
type Column = Vec<Region>;
type Rectangle = Vec<Column>;

impl Checker<'_> {
    pub(super) fn pattern_analysis(&self, types: &[Type], arms: &[MatchArm]) -> Analysis {
        let domains: Rectangle = types.iter().map(|ty| self.pattern_domain(ty)).collect();
        let finite = types.iter().all(|ty| {
            let parts = self.members(ty);
            parts.len() > 1
                || (ty.is_optional_in(self.types) && self.expand(ty) != Type::Any)
                || matches!(self.expand(ty), Type::Boolean | Type::Symbols(_))
        });
        let mut covered = Vec::new();
        let mut useful = Vec::new();
        for arm in arms {
            let rows = rows(&arm.pattern, types.len());
            // Invalid shapes have their native compatibility diagnostic;
            // absence of a candidate row is no independent reachability proof.
            let has_space = rows.is_empty()
                || rows.iter().any(|row| {
                    let candidate = self.constrain_rectangle(&domains, row);
                    self.pattern_useful(candidate, &covered)
                });
            useful.push(has_space);
            covered.extend(rows);
        }
        let exhaustive = !self.pattern_useful(domains, &covered);
        Analysis { useful, exhaustive, finite }
    }

    fn pattern_domain(&self, ty: &Type) -> Column {
        let mut bases = Vec::new();
        if ty.is_optional_in(self.types) && self.expand(ty) != Type::Any {
            bases.push(Base::Point(Value::None));
        }
        let parts = self.members(ty);
        if parts.is_empty() && *ty != Type::Never {
            bases.push(Base::Open(ty.clone()));
        }
        for part in parts {
            match self.expand(&part) {
                Type::Never => {}
                Type::None => {
                    if !bases.iter().any(|b| matches!(b, Base::Point(Value::None))) {
                        bases.push(Base::Point(Value::None));
                    }
                }
                Type::Boolean => {
                    bases.extend([Base::Point(Value::Boolean(true)), Base::Point(Value::Boolean(false))])
                }
                Type::Symbols(names) => {
                    bases.extend(names.iter().cloned().map(|name| Base::Point(Value::Symbol(name))))
                }
                _ => bases.push(Base::Open(part)),
            }
        }
        bases.into_iter().map(|base| Region { base, positive: Vec::new(), negative: Vec::new() }).collect()
    }

    fn constrain_column(&self, column: &Column, pattern: &Value, positive: bool) -> Column {
        column
            .iter()
            .filter_map(|region| {
                let mut next = region.clone();
                if positive {
                    next.positive.push(pattern.clone());
                } else {
                    next.negative.push(pattern.clone());
                }
                self.region_possible(&next).then_some(next)
            })
            .collect()
    }

    fn constrain_rectangle(&self, rectangle: &Rectangle, row: &[Value]) -> Rectangle {
        rectangle
            .iter()
            .zip(row)
            .map(|(column, pattern)| self.constrain_column(column, pattern, true))
            .collect()
    }

    /// DFS over the written matrix. A task is one remaining rectangle at
    /// one row; prefix intersections are shared logically, never expanded
    /// into combinations of finite subject values.
    fn pattern_useful(&self, candidate: Rectangle, covered: &[Vec<Value>]) -> bool {
        if candidate.iter().any(Vec::is_empty) {
            return false;
        }
        let mut work = vec![(0, candidate)];
        let mut seen = BTreeSet::new();
        while let Some((row_index, mut inside)) = work.pop() {
            if !seen.insert(rectangle_key(row_index, &inside)) {
                continue;
            }
            let Some(row) = covered.get(row_index) else { return true };
            for (index, pattern) in row.iter().enumerate() {
                let outside = self.constrain_column(&inside[index], pattern, false);
                if !outside.is_empty() {
                    let mut remainder = inside.clone();
                    remainder[index] = outside;
                    work.push((row_index + 1, remainder));
                }
                inside[index] = self.constrain_column(&inside[index], pattern, true);
                if inside[index].is_empty() {
                    break;
                }
            }
        }
        false
    }

    fn region_possible(&self, original: &Region) -> bool {
        // Positive alternatives branch only within this one column;
        // negative alternatives are a conjunction of their complements.
        let mut work = vec![original.clone()];
        while let Some(mut region) = work.pop() {
            if let Some((index, options)) =
                region.positive.iter().enumerate().find_map(|(i, value)| match value.as_node() {
                    Some(Node::Alt { options }) => Some((i, options.clone())),
                    _ => None,
                })
            {
                for option in options {
                    let mut next = region.clone();
                    next.positive[index] = option;
                    work.push(next);
                }
                continue;
            }
            let mut negatives = Vec::new();
            let mut pending = region.negative.clone();
            while let Some(value) = pending.pop() {
                if let Some(Node::Alt { options }) = value.as_node() {
                    pending.extend(options.iter().cloned());
                } else {
                    negatives.push(value);
                }
            }
            region.negative = negatives;
            if self.simple_region_possible(&region) {
                return true;
            }
        }
        false
    }

    fn simple_region_possible(&self, region: &Region) -> bool {
        if let Base::Point(value) = &region.base {
            return region.positive.iter().all(|p| matches_point(p, value, self.types))
                && region.negative.iter().all(|p| !matches_point(p, value, self.types));
        }
        let Base::Open(domain) = &region.base else { return false };
        if region.negative.iter().any(|p| self.pattern_covers(domain, p)) {
            return false;
        }
        for positive in &region.positive {
            if region.negative.iter().any(|negative| self.pattern_implies(positive, negative)) {
                return false;
            }
        }
        if let Some(literal) = region.positive.iter().find(|p| p.as_node().is_none()) {
            if region.positive.iter().any(|p| p.as_node().is_none() && !crate::eval::ops::equal(p, literal)) {
                return false;
            }
            return crate::eval::ops::equality_representatives(literal).iter().any(|value| {
                crate::eval::fits(value, domain, self.types)
                    && region.positive.iter().all(|p| matches_point(p, value, self.types))
                    && region.negative.iter().all(|p| !matches_point(p, value, self.types))
            });
        }
        for positive in &region.positive {
            if let Some(Node::TypeTest { ty }) = positive.as_node()
                && let Some(tested) = pattern_type(ty)
                && !self.overlaps(domain, &tested)
            {
                return false;
            }
        }
        // Finite literal exclusions cannot cover an open region. Partial
        // structural tests stay possible unless native implication proves
        // their exclusion; sharing a runtime kind is not a coverage proof.
        true
    }

    fn pattern_covers(&self, domain: &Type, pattern: &Value) -> bool {
        match pattern.as_node() {
            Some(Node::Wild | Node::Hole) => true,
            Some(Node::Alt { options }) => options.iter().any(|p| self.pattern_covers(domain, p)),
            Some(Node::TypeTest { ty }) => crate::eval::type_test_covers(domain, ty, self.types),
            _ => false,
        }
    }
    fn pattern_implies(&self, positive: &Value, negative: &Value) -> bool {
        if positive == negative {
            return true;
        }
        match negative.as_node() {
            Some(Node::Wild | Node::Hole) => return true,
            Some(Node::Alt { options }) => return options.iter().any(|p| self.pattern_implies(positive, p)),
            _ => {}
        }
        if positive.as_node().is_none() && negative.as_node().is_none() {
            return crate::eval::ops::equal(positive, negative);
        }
        if let (Some(Node::TypeTest { ty: positive }), Some(Node::TypeTest { ty: negative })) =
            (positive.as_node(), negative.as_node())
            && let Some(positive) = pattern_type(positive)
        {
            return crate::eval::type_test_covers(&positive, negative, self.types);
        }
        false
    }
}

fn pattern_type(value: &Value) -> Option<Type> {
    if let Some(Node::TBuiltin { name, args }) = value.as_node()
        && args.is_empty()
    {
        match &**name {
            "list" => return Some(Type::list(Type::Any)),
            "map" => return Some(Type::map(Type::Any)),
            "handle" | "source" | "stream" => return None,
            _ => {}
        }
    }
    crate::types::lower::lower(value, crate::types::lower::NameContext::Package).ok()
}

fn matches_point(pattern: &Value, value: &Value, types: &dyn crate::types::TypeEnv) -> bool {
    match pattern.as_node() {
        Some(Node::Wild | Node::Hole) => true,
        Some(Node::Alt { options }) => options.iter().any(|p| matches_point(p, value, types)),
        Some(Node::TypeTest { ty }) => crate::eval::type_test(value, ty, types).unwrap_or(false),
        Some(_) => false,
        None => crate::eval::ops::equal(pattern, value),
    }
}

fn rows(pattern: &Value, width: usize) -> Vec<Vec<Value>> {
    let mut out = Vec::new();
    let mut pending = vec![pattern];
    while let Some(value) = pending.pop() {
        match value.as_node() {
            Some(Node::Alt { options }) => pending.extend(options.iter().rev()),
            Some(Node::Wild | Node::Hole) if width > 1 => out.push(vec![value.clone(); width]),
            Some(Node::Tuple { items }) if width > 1 && items.len() == width => out.push(items.clone()),
            _ if width == 1 => out.push(vec![value.clone()]),
            _ => {}
        }
    }
    out
}

fn rectangle_key(row: usize, rectangle: &Rectangle) -> Vec<u8> {
    fn bytes(out: &mut Vec<u8>, value: &[u8]) {
        out.extend_from_slice(&(value.len() as u64).to_le_bytes());
        out.extend_from_slice(value);
    }
    let mut out = row.to_le_bytes().to_vec();
    for column in rectangle {
        out.extend_from_slice(&(column.len() as u64).to_le_bytes());
        for region in column {
            match &region.base {
                Base::Point(value) => {
                    out.push(0);
                    bytes(&mut out, &crate::eval::ops::equality_key(value));
                }
                Base::Open(ty) => {
                    out.push(1);
                    bytes(&mut out, ty.to_string().as_bytes());
                }
            }
            for constraints in [&region.positive, &region.negative] {
                let mut keys: Vec<_> = constraints.iter().map(crate::eval::ops::equality_key).collect();
                keys.sort();
                keys.dedup();
                out.extend_from_slice(&(keys.len() as u64).to_le_bytes());
                for key in keys {
                    bytes(&mut out, &key);
                }
            }
        }
    }
    out
}
