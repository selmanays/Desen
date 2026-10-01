//! Private probes preserve unfinished structural continuations as holes.

use super::*;

// A result probe retains legal future fields and match arms as holes.
// Each private shape preserves the current active descendant. These
// continuations never become values or fields in the designer's draft.
pub(super) fn parts(part: &Part, types: &EditorContext<'_>) -> Vec<Part> {
    let mut bases = Vec::new();
    match part {
        Part::OpenRecord(open) => bases.extend(open.prefix_choices(types)),
        Part::Record { fields, context, entries, closed: false }
            if entries.iter().any(|(_, part)| !part.complete()) =>
        {
            let mut next = part.clone();
            let Part::Record { entries: next_entries, .. } = &mut next else { unreachable!() };
            for field in fields.iter() {
                if !assignable(&Type::None, &field.ty, types)
                    && !entries.iter().any(|(name, _)| name == &field.name)
                {
                    next_entries.push((
                        field.name.clone(),
                        Part::Hole(Hole {
                            ty: field.ty.clone(),
                            whole: false,
                            test: false,
                            hints: Vec::new(),
                            ..context.clone()
                        }),
                    ));
                }
            }
            bases.push(next);
        }
        Part::Control(control) if control.active().is_some() => {
            if let control::Control::Match { arms, context, closed: false, .. } = &**control
                && !arms.iter().any(|(pattern, _)| pattern.value().as_node() == Some(&Node::Wild))
            {
                let mut next = part.clone();
                let Part::Control(control) = &mut next else { unreachable!() };
                let control::Control::Match { arms, .. } = &mut **control else { unreachable!() };
                arms.push((Part::Value(expr(Node::Wild)), Part::Hole(context.clone())));
                bases.push(next);
            }
        }
        _ => {}
    }
    if !bases.contains(part) {
        bases.push(part.clone());
    }
    let mut out = Vec::new();
    for mut base in bases {
        let mut children = Vec::new();
        base.any_child_mut(&mut |child| {
            children.push(child.clone());
            false
        });
        let mut variants = vec![base];
        for (index, child) in children.iter().enumerate() {
            let choices = parts(child, types);
            let mut next = Vec::new();
            for variant in &variants {
                for choice in &choices {
                    let mut copy = variant.clone();
                    let mut current = 0;
                    copy.any_child_mut(&mut |child| {
                        if current == index {
                            *child = choice.clone();
                            return true;
                        }
                        current += 1;
                        false
                    });
                    if !next.contains(&copy) {
                        next.push(copy);
                    }
                }
            }
            variants = next;
        }
        for variant in variants {
            if !out.contains(&variant) {
                out.push(variant);
            }
        }
    }
    out
}
