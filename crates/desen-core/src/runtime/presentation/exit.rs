//! Capture before actual unmount; ordinary transaction truncation rolls it back.
use super::super::{
    props,
    scope::Cx,
    world::{Effect, G},
};
use crate::eval::{EvalError, EvalResult};
use crate::leaf;
use crate::value::{ThingRef, Value};
use std::collections::BTreeSet;
fn time(value: Value) -> EvalResult<f64> {
    match value {
        Value::Number(value) | Value::Duration(value) if value.is_finite() && value >= 0.0 => Ok(value),
        _ => Err(EvalError::new("R7004", "Exit timing is not a finite nonnegative duration.")),
    }
}
fn fallback(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    own: crate::schema::Leaf,
    enter: crate::schema::Leaf,
    normal: crate::schema::Leaf,
    reverse: bool,
) -> EvalResult<Value> {
    let value = props::leaf(cx, g, thing, own)?;
    if !value.is_none() {
        return Ok(value);
    }
    if reverse {
        let value = props::leaf(cx, g, thing, enter)?;
        if !value.is_none() {
            return Ok(value);
        }
    }
    props::leaf(cx, g, thing, normal)
}
fn record_kind(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, hidden: bool) {
    let Some((mount, identity, parent)) =
        cx.w.thing(thing).map(|thing| (thing.mount_seq, thing.identity.clone(), thing.parent))
    else {
        return;
    };
    let possible =
        cx.w.thing(thing)
            .and_then(|thing| cx.w.program.def(thing.def))
            .is_some_and(|def| !def.leaves.of(leaf!("motion.transition.exit.to")).is_empty());
    if !possible {
        return;
    }

    let result = (|| -> EvalResult<Option<crate::motion::exit::Exit>> {
        if !hidden && props::effective(cx, g, thing, leaf!("existence.visible"))? != Value::Boolean(true) {
            if let Some(task) = &mut cx.w.task {
                task.effects.push(Effect::Exit(crate::motion::exit::Change::Detach(mount)));
            }
            return Ok(None);
        }
        let fixed = matches!(props::leaf(cx,g,thing,leaf!("geometry.position"))?,Value::Symbol(name)if &*name=="fixed");
        if !fixed && parent.is_some_and(|parent| cx.w.thing(parent).is_some_and(|thing| thing.leaving)) {
            return Ok(None);
        }
        if hidden && fixed {
            return Err(EvalError::not_implemented(
                "Retaining a hidden fixed exit independently of its live logical geometry",
            ));
        }
        if hidden
            && !fixed
            && let Some(parent) = parent
            && props::effective(cx, g, parent, leaf!("existence.visible"))? != Value::Boolean(true)
        {
            return Ok(None);
        }
        let target = props::leaf(cx, g, thing, leaf!("motion.transition.exit.to"))?;
        let reverse = matches!(&target,Value::Symbol(name)if &**name=="reverse");
        let map =
            if reverse { props::leaf(cx, g, thing, leaf!("motion.transition.enter.from"))? } else { target };
        let Value::Record(paths) = &map else {
            return Ok(None);
        };
        if paths.is_empty() {
            return Ok(None);
        }
        let mut leaves = BTreeSet::new();
        for (path, _) in paths.iter() {
            let Some(covered) = crate::schema::covered_leaves(path) else {
                return Err(EvalError::new("R7015", "An exit path is not animatable."));
            };
            for leaf in covered {
                if !crate::motion::progress::eligible(leaf) {
                    return Err(EvalError::new("R7015", "An exit path is not animatable."));
                }
                if !crate::motion::exit::supported(leaf) {
                    return Err(EvalError::not_implemented("Projecting this exit leaf through frozen paint"));
                }
                leaves.insert(leaf);
            }
        }
        let mut targets = Vec::new();
        for leaf in leaves {
            let mut reader = super::Reader { cx, g, thing };
            if let Some(value) = crate::motion::progress::map_value(&mut reader, leaf, &map)? {
                targets.push((leaf, value));
            }
        }
        if targets.is_empty() {
            return Ok(None);
        }
        let duration = time(fallback(
            cx,
            g,
            thing,
            leaf!("motion.transition.exit.duration"),
            leaf!("motion.transition.enter.duration"),
            leaf!("motion.transition.duration"),
            reverse,
        )?)?;
        let delay = time(fallback(
            cx,
            g,
            thing,
            leaf!("motion.transition.exit.delay"),
            leaf!("motion.transition.enter.delay"),
            leaf!("motion.transition.delay"),
            reverse,
        )?)?;
        let own = props::leaf(cx, g, thing, leaf!("motion.transition.exit.easing"))?;
        let reversed = reverse && own.is_none();
        let easing = fallback(
            cx,
            g,
            thing,
            leaf!("motion.transition.exit.easing"),
            leaf!("motion.transition.enter.easing"),
            leaf!("motion.transition.easing"),
            reverse,
        )?;
        if reversed && matches!(&easing,Value::Symbol(name)if &**name=="spring") {
            return Err(EvalError::not_implemented("Reversing a frozen spring exit trajectory"));
        }
        let bounce = match props::leaf(cx, g, thing, leaf!("motion.spring.bounce"))? {
            Value::Number(value) => value,
            _ => return Err(EvalError::new("R7004", "The exit spring bounce is not numeric.")),
        };
        if duration > 0.0 && duration / 1000.0 == 0.0 {
            return Err(EvalError::new("R7004", "The exit duration is not representable."));
        }
        if duration == 0.0 && delay == 0.0 {
            return Ok(None);
        }
        let images = if targets.iter().any(|(leaf, value)| {
            (super::super::images::source_leaves().contains(leaf)
                || *leaf == crate::leaf!("content.vector.source"))
                && !value.is_none()
        }) {
            let density = match props::global(cx, g, "responsive.density")? {
                Value::Number(value) if value.is_finite() && value > 0.0 => value,
                _ => return Err(EvalError::new("R7005", "Image density must be finite and positive.")),
            };
            for (leaf, source) in &targets {
                if super::super::images::source_leaves().contains(leaf) {
                    super::super::images::prepare_frozen(cx, source);
                }
            }
            super::super::native_values::NativeImages::capture(
                &mut cx.w.images,
                targets.iter().map(|(leaf, value)| (*leaf, value)),
                density,
            )
        } else {
            None
        };
        let watch = subscribe(cx.w);
        Ok(Some(crate::motion::exit::Exit {
            watch,
            hidden,
            mount,
            identity,
            fixed,
            targets,
            images,
            duration,
            delay,
            easing,
            bounce,
            reversed,
        }))
    })();
    match result {
        Ok(Some(exit)) => {
            if let Some(task) = &mut cx.w.task {
                task.effects.push(Effect::Exit(crate::motion::exit::Change::Exit(exit)));
            }
        }
        Ok(None) => {}
        Err(error) => {
            let origin = cx.w.thing_origin(thing);
            cx.w.report(error.code, error.message, origin);
        }
    }
}

pub(crate) fn record(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) {
    record_kind(cx, g, thing, false);
}
pub(crate) fn hidden(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) {
    record_kind(cx, g, thing, true);
    if let Some(thing_record) = cx.w.thing_mut(thing)
        && thing_record.on_screen
    {
        thing_record.on_screen = false;
        cx.w.visibility_events.push((thing, false));
    }
}
pub(crate) fn resumed(cx: &mut Cx<'_>, thing: ThingRef) {
    if let Some(mount) = cx.w.thing(thing).map(|thing| thing.mount_seq)
        && let Some(task) = &mut cx.w.task
    {
        task.effects.push(Effect::Exit(crate::motion::exit::Change::Resume { mount, at: task.time }));
    }
}
fn subscribe(w: &mut super::super::world::World) -> std::rc::Rc<()> {
    let watch = w.presentations.mount_watch.upgrade().unwrap_or_else(|| std::rc::Rc::new(()));
    w.presentations.mount_watch = std::rc::Rc::downgrade(&watch);
    watch
}
pub(crate) fn mounted(cx: &mut Cx<'_>, thing: ThingRef) {
    if cx.w.presentations.mount_watch.strong_count() == 0 {
        return;
    }
    let Some((mount, identity)) = cx.w.thing(thing).map(|thing| (thing.mount_seq, thing.identity.clone()))
    else {
        return;
    };
    if let Some(task) = &mut cx.w.task {
        task.effects.push(Effect::Exit(crate::motion::exit::Change::Mounted {
            mount,
            identity,
            at: task.time,
        }));
    }
}
pub(super) fn subscription_heap(
    presentations: &super::Presentations,
    seen: &mut crate::base::hash::WordSet<usize>,
) -> usize {
    if presentations.mount_watch.ptr_eq(&std::rc::Weak::new()) {
        return 0;
    }
    crate::base::bytes::Count::Most
        .shared(
            presentations.mount_watch.as_ptr() as usize,
            presentations.mount_watch.strong_count(),
            2 * std::mem::size_of::<usize>(),
            seen,
        )
        .unwrap_or(0)
}

/// A departing destination uses the actual native snapshot owner. Pushes
/// remain live and never enter this path (07 §10.1–10.2).
pub(crate) fn navigation(
    cx: &mut Cx<'_>,
    thing: ThingRef,
    config: &crate::motion::navigation::Config,
    reverse: bool,
    before: Option<u64>,
) -> Option<crate::motion::exit::Change> {
    let (mount, identity) = cx.w.thing(thing).map(|thing| (thing.mount_seq, thing.identity.clone()))?;
    let exit = crate::motion::exit::Exit {
        watch: subscribe(cx.w),
        hidden: false,
        mount,
        identity,
        fixed: false,
        targets: Vec::new(),
        images: None,
        duration: config.duration,
        delay: 0.0,
        easing: config.easing.clone(),
        bounce: config.bounce,
        reversed: reverse,
    };
    let mut members = Vec::new();
    let mut pending = vec![thing];
    while let Some(thing) = pending.pop() {
        let Some(record) = cx.w.thing(thing) else { continue };
        members.push((record.mount_seq, record.identity.clone()));
        for slot in record.children.iter().rev() {
            if let Some(slot) = cx.w.slot(*slot) {
                for copy in slot.copies.iter().rev() {
                    if let Some(thing) = cx.w.copy(*copy).and_then(|copy| copy.thing) {
                        pending.push(thing);
                    }
                }
            }
        }
    }
    Some(crate::motion::exit::Change::Navigation {
        exit,
        kind: reverse.then_some(config.kind),
        before,
        owner: mount,
        members,
    })
}
