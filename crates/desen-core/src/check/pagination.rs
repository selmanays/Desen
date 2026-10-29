//! Static source identity and pagination member requirements (schema/04 D3501).

use std::collections::BTreeSet;

use super::model::{DeclKind, PaginationUse};
use super::names::Binding;
use super::{At, Checker, Cx, EventTy, Site};
use crate::syntax::node::Node;
use crate::types::Type;
use crate::value::Value;

impl Checker<'_> {
    /// `None` is unresolved, so a missing name/contract/hole never creates
    /// a secondary D3501 diagnostic. Source identity is a declaration, not
    /// a source-shaped expression result.
    fn pagination_reference(&mut self, value: &Value, cx: &Cx) -> Option<bool> {
        if matches!(value.as_node(), Some(Node::Hole)) {
            return None;
        }
        let Some(Node::Var { name }) = value.as_node() else { return Some(false) };
        let binding = self.lookup(name, cx)?;
        let Binding::Decl { site, index, kind, bind } = binding else { return Some(false) };
        if bind {
            return Some(false);
        }
        match kind {
            DeclKind::Source => {
                let model = self.model?;
                if model.contract_unparsed {
                    return None;
                }
                let declaration = model.decl(site.tree, site.thing, index)?;
                let Node::MemberCall { member, .. } = declaration.entry.value.as_ref()?.as_node()? else {
                    return None;
                };
                let member = model.contract?.data.iter().find(|declaration| declaration.name == **member)?;
                Some(
                    member
                        .options
                        .iter()
                        .any(|(name, option)| name == "paginated" && option.value == Value::Boolean(true)),
                )
            }
            DeclKind::Parameter => {
                let ty = self.decl_type(site, index);
                if ty == Type::Any {
                    return None;
                }
                let Type::Source(result) = self.expand(&ty.non_optional()) else { return Some(false) };
                Some(matches!(self.expand(&result), Type::List(_)))
            }
            _ => Some(false),
        }
    }

    pub(super) fn pagination_source(&mut self, value: &Value, site: Option<Site>) {
        let cx = Cx::new(site, EventTy::Missing);
        if self.pagination_reference(value, &cx) == Some(false) {
            self.report(
                "D3501",
                "Pagination needs a static paginated data source or a source-list parameter.",
                At::Value(value),
            );
        }
    }

    /// Follow only the queried parameter's real pagination interface.
    /// Template names and nested parameter declarations remain ordinary
    /// tracked native interface reads, including missing names.
    pub(super) fn parameter_paginates(&self, root: Site, index: usize) -> bool {
        let Some(model) = self.model else { return false };
        let mut pending = vec![(root.tree, index)];
        let mut visited = BTreeSet::new();
        while let Some((tree_index, parameter_index)) = pending.pop() {
            if !visited.insert((tree_index, parameter_index)) {
                continue;
            }
            let Some(uses) = model.pagination_uses(tree_index, parameter_index) else { continue };
            for usage in uses {
                match usage {
                    PaginationUse::Direct => return true,
                    PaginationUse::Forward { template, argument } => {
                        let Some(nested) = model.template(&template) else {
                            if model.context.parameters(&template).is_some_and(|(_, parameters)| {
                                parameters.iter().any(|(entry, _, paginates)| {
                                    entry.name.as_ref() == argument && *paginates
                                })
                            }) {
                                return true;
                            }
                            continue;
                        };
                        let Some(parameters) = model.root_params(nested) else { continue };
                        if let Some((index, _)) = parameters.iter().enumerate().find(|(_, parameter)| {
                            &*parameter.name == argument.as_str() && parameter.kind == DeclKind::Parameter
                        }) {
                            pending.push((nested, index));
                        }
                    }
                }
            }
        }
        false
    }

    pub(super) fn pagination_argument(&mut self, required: bool, value: &Value, cx: &Cx) {
        if required && self.pagination_reference(value, cx) == Some(false) {
            self.report(
                "D3501",
                "This source parameter feeds pagination and needs a static paginated data source.",
                At::Value(value),
            );
        }
    }
}
