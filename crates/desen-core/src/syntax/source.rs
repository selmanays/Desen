//! Comparing source files while retaining their written value representation.

use std::rc::Rc;

use super::document::{
    Collection, Contract, DesignPage, Manifest, Member, Sample, ThingTree, TypeDecl, TypeFile,
};
use crate::value::{Expr, List, Value};

/// A conservative proof that a file still has its previous normal form.
/// Aggregate identity also preserves nested order and expression metadata.
pub(crate) fn unchanged<T: PartialEq + SourceValues>(before: &T, after: &T) -> bool {
    if before != after || !before.same_metadata(after) {
        return false;
    }
    let mut old = Vec::new();
    let mut new = Vec::new();
    before.values(&mut old);
    after.values(&mut new);
    old.len() == new.len() && old.into_iter().zip(new).all(|(a, b)| same_value(a, b))
}

fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Record(a), Value::Record(b)) => Rc::ptr_eq(a, b),
        (Value::List(a), Value::List(b)) => List::ptr_eq(a, b),
        (Value::Expr(a), Value::Expr(b)) => Expr::ptr_eq(a, b),
        (Value::Number(a), Value::Number(b))
        | (Value::Flex(a), Value::Flex(b))
        | (Value::Duration(a), Value::Duration(b))
        | (Value::Angle(a), Value::Angle(b))
        | (Value::Time(a), Value::Time(b)) => a.to_bits() == b.to_bits(),
        (Value::Length { px: a, pct: ap }, Value::Length { px: b, pct: bp }) => {
            a.to_bits() == b.to_bits() && ap.to_bits() == bp.to_bits()
        }
        _ => std::mem::discriminant(a) == std::mem::discriminant(b) && a == b,
    }
}

pub(crate) trait SourceValues {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>);

    fn same_metadata(&self, _other: &Self) -> bool {
        true
    }
}

fn member_values<'a>(members: &'a [(String, Member)], out: &mut Vec<&'a Value>) {
    out.extend(members.iter().map(|(_, member)| &member.value));
}

fn type_values<'a>(types: &'a [TypeDecl], out: &mut Vec<&'a Value>) {
    for declaration in types {
        out.extend(declaration.fields.iter().map(|field| &field.ty));
        out.extend(declaration.alias.iter());
    }
}

impl SourceValues for Manifest {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        member_values(&self.options, out);
    }
}

impl SourceValues for Contract {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        type_values(&self.types, out);
        for declaration in self.data.iter().chain(&self.actions) {
            out.extend(declaration.params.iter().map(|parameter| &parameter.ty));
            out.push(&declaration.result);
            member_values(&declaration.options, out);
        }
    }
}

impl SourceValues for TypeFile {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        type_values(&self.types, out);
    }
}

fn meta_values<'a>(meta: &'a super::document::TokenMeta, out: &mut Vec<&'a Value>) {
    out.extend(meta.description.iter().chain(&meta.deprecated).map(|member| &member.value));
    member_values(&meta.extensions, out);
}

impl SourceValues for Collection {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        out.push(&self.ty);
        meta_values(&self.meta, out);
        for group in &self.groups {
            meta_values(&group.meta, out);
        }
        for entry in &self.entries {
            out.push(&entry.value);
            out.extend(entry.modes.iter().flatten().map(|mode| &mode.value));
            meta_values(&entry.meta, out);
        }
    }
}

impl SourceValues for DesignPage {
    fn same_metadata(&self, other: &Self) -> bool {
        self.placements.len() == other.placements.len()
            && self.placements.iter().zip(&other.placements).all(|((a, p), (b, q))| {
                a == b && p.x.to_bits() == q.x.to_bits() && p.y.to_bits() == q.y.to_bits()
            })
    }

    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        for tree in &self.trees {
            tree.values(out);
        }
    }
}

impl SourceValues for ThingTree {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        for thing in &self.things {
            out.extend(thing.arguments.values().map(|member| &member.value));
            member_values(&thing.properties, out);
        }
    }
}

impl SourceValues for Sample {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        member_values(&self.options, out);
    }
}
