//! Frozen paint belongs to the pipeline after the source transaction unmounts.
use super::{
    pipeline::{Entry, Pipeline},
    scene::{Scene, SceneThing, ThingId},
};
use crate::eval::{EvalError, EvalResult};
use crate::layout::{self, Length, SizeValue};
use crate::motion::exit::Exit;
use crate::paint::{NodeId as PaintId, PaintTree};
use crate::schema::Leaf;
use crate::value::{Color, Value};
use std::collections::{BTreeMap, BTreeSet};

type SampleStamp = (f64, (u64, u64), bool, Option<f64>);

#[derive(Debug)]
pub(super) struct Ghost {
    pub entry: Entry,
    pub style: layout::Style,
    pub parent: Option<ThingId>,
    pub before: Option<ThingId>,
    pub each: Option<u32>,
    pub settled: layout::Rect,
    pub plan: Exit,
    pub paint: Option<PaintTree>,
    pub from: Vec<(Leaf, Value)>,
    pub start: Option<f64>,
    pub done: bool,
    pub order: usize,
    pub stepped: bool,
    sampled: Option<SampleStamp>,
    current: BTreeMap<Leaf, Value>,
    native: Option<std::rc::Rc<crate::runtime::native_values::NativeValues>>,
    visuals: Option<crate::paint::VisualStyle>,
    controls: Option<crate::paint::ControlPaint>,
    shaping_errors: Vec<crate::text::FontError>,
    pub(super) text_input: Option<std::rc::Rc<super::text::CapturedText>>,
}
#[derive(Debug, Default)]
pub(crate) struct Ghosts {
    pub(super) entries: BTreeMap<ThingId, Ghost>,
    pub(super) keys: BTreeSet<u64>,
    identities: BTreeMap<std::rc::Rc<str>, ThingId>,
    pending_mounts: Vec<(ThingId, std::rc::Rc<str>, f64)>,
    pub(super) time: Option<f64>,
}
impl Ghosts {
    pub fn contains(&self, id: ThingId) -> bool {
        self.entries.contains_key(&id)
    }
    fn rebuild_keys(&mut self) {
        self.keys.clear();
        self.identities.clear();
        for ghost in self.entries.values() {
            self.identities.insert(ghost.plan.identity.clone(), ghost.plan.mount);
            if let Some(paint) = &ghost.paint {
                self.keys.extend(paint.frozen_keys());
            }
        }
    }
    pub fn detached(&self, id: ThingId) -> bool {
        self.entries.get(&id).is_some_and(|ghost| !ghost.plan.hidden)
    }
    pub fn holds(&self, key: u64) -> bool {
        self.keys.contains(&key)
    }
}
fn value(paint: &PaintTree, leaf: Leaf) -> Option<Value> {
    let root = paint.frozen_root()?;
    Some(match leaf.path() {
        "existence.opacity" => Value::Number(root.opacity),
        "appearance.fill.color" => root.fill_color.map_or(Value::None, |color| {
            Value::Color(Color { r: color.r, g: color.g, b: color.b, a: color.a })
        }),
        "geometry.position.x" => Value::Number(root.rect.x),
        "geometry.position.y" => Value::Number(root.rect.y),
        "geometry.size.width" => Value::Number(root.rect.width),
        "geometry.size.height" => Value::Number(root.rect.height),
        _ => return None,
    })
}
impl Ghost {
    fn ends(&self, now: f64) -> bool {
        if self.done {
            return true;
        }
        let Some(start) = self.start else {
            return false;
        };
        let elapsed = now - start - self.plan.delay;
        if elapsed < 0.0 {
            return false;
        }
        if self.plan.duration <= 0.0 {
            return true;
        }
        if matches!(&self.plan.easing,Value::Symbol(name)if &**name=="spring") {
            crate::motion::easing::spring(
                elapsed / 1000.0,
                self.plan.duration / 1000.0,
                self.plan.bounce,
                0.0,
            )
            .settled
        } else {
            elapsed >= self.plan.duration
        }
    }
    fn sample(
        &mut self,
        now: f64,
        fonts: Option<&crate::text::FontRegistry>,
    ) -> EvalResult<(bool, Option<f64>)> {
        let revision = (
            self.native.as_deref().map_or(0, |native| native.image_revision()),
            self.plan.images.as_deref().map_or(0, |images| images.revision()),
        );
        if let Some((at, prepared, active, due)) = self.sampled
            && at == now
            && prepared == revision
        {
            return Ok((active, due));
        }
        let start = *self.start.get_or_insert(now);
        let elapsed = now - start - self.plan.delay;
        if !elapsed.is_finite() {
            return Err(EvalError::new("R7004", "Exit time arithmetic is not finite."));
        }
        if elapsed < 0.0 {
            let due = Some(start + self.plan.delay);
            if let (Some(paint), Some(native)) = (self.paint.as_mut(), self.native.as_deref()) {
                let frame = paint
                    .frozen_root()
                    .ok_or_else(|| EvalError::new("R7011", "The frozen native root is absent."))?
                    .rect;
                let images = super::frozen::refresh_images(
                    native,
                    &self.current,
                    frame,
                    self.entry.direction == layout::Direction::Rtl,
                    self.plan.images.as_deref(),
                )?;
                paint
                    .set_frozen_images(images.0, images.1, images.2)
                    .map_err(|_| EvalError::new("R7005", "Updating the frozen image slots failed."))?;
            }
            self.sampled = Some((now, revision, false, due));
            return Ok((false, due));
        }
        let spring = matches!(&self.plan.easing,Value::Symbol(name)if &**name=="spring");
        let (duration, bounce) = (self.plan.duration, self.plan.bounce);
        let (u, done) = if duration <= 0.0 {
            (1.0, true)
        } else if spring {
            let sample = crate::motion::easing::spring(elapsed / 1000.0, duration / 1000.0, bounce, 0.0);
            (sample.position, sample.settled)
        } else {
            let local = (elapsed / duration).clamp(0.0, 1.0);
            let sample = if self.plan.reversed {
                1.0 - crate::motion::easing::sample(&self.plan.easing, 1.0 - local, bounce)
            } else {
                crate::motion::easing::sample(&self.plan.easing, local, bounce)
            };
            (sample, elapsed >= duration)
        };
        if !u.is_finite() {
            return Err(EvalError::new("R7004", "Exit interpolation is not finite."));
        }
        if self.plan.targets.is_empty() {
            if let Some(paint) = self.paint.as_mut() {
                let native = self
                    .native
                    .as_deref()
                    .ok_or_else(|| EvalError::not_implemented("Frozen native input ownership"))?;
                let frame = paint
                    .frozen_root()
                    .ok_or_else(|| EvalError::new("R7011", "The frozen native root is absent."))?
                    .rect;
                let images = super::frozen::refresh_images(
                    native,
                    &self.current,
                    frame,
                    self.entry.direction == layout::Direction::Rtl,
                    self.plan.images.as_deref(),
                )?;
                paint
                    .set_frozen_images(images.0, images.1, images.2)
                    .map_err(|_| EvalError::new("R7005", "Updating the frozen image slots failed."))?;
            }
            // No authored target is being projected. Retain the actual
            // native picture, including its already-presented opacity and
            // transform; source values are not that frozen physical pose.
            self.done = done;
            self.stepped = u != 0.0;
            self.sampled = Some((now, revision, !done, None));
            return Ok((!done, None));
        }
        if self.paint.is_some() {
            for (leaf, to) in &self.plan.targets {
                let Some((_, from)) = self.from.iter().find(|(from, _)| from == leaf) else {
                    return Err(EvalError::not_implemented("Sampling an uncaptured frozen exit input"));
                };
                let value = crate::motion::value::interpolate(
                    from,
                    to,
                    u,
                    true,
                    leaf.path() == "appearance.effect.shadow",
                )?;
                self.current.insert(*leaf, value);
            }
        }
        if let Some(paint) = self.paint.as_mut() {
            let native = self
                .native
                .as_deref()
                .ok_or_else(|| EvalError::not_implemented("Frozen native input ownership"))?;
            let baseline = paint
                .frozen_root()
                .ok_or_else(|| EvalError::new("R7011", "The frozen native root is absent."))?;
            let projected = super::frozen::project(
                native,
                &self.current,
                baseline,
                self.entry.direction == layout::Direction::Rtl,
                &self.plan.targets,
                super::frozen::ProjectionResources {
                    endpoints: self.plan.images.as_deref(),
                    previous_vector: paint.frozen_root().and_then(|root| root.vector.as_ref()),
                    fonts,
                },
            )?;
            self.shaping_errors.extend(projected.shaping_errors);
            paint.edit_frozen_root(|root| {
                root.rect = projected.frame;
                root.vector = projected.vector;
                root.canvas = projected.canvas;
                root.svg = projected.svg;
                root.boolean = projected.boolean.map(|mut next| {
                    next.shape = root.boolean.as_ref().and_then(|old| old.shape.clone());
                    next
                });
                root.transform = projected.transform;
                root.transform_in_motion |= projected.transform_in_motion;
            });
            paint
                .set_frozen_images(projected.images.0, projected.images.1, projected.images.2)
                .map_err(|_| EvalError::new("R7005", "Updating the frozen native image slots failed."))?;
            self.entry.z = projected.z;
            self.visuals = Some(projected.visuals);
            self.controls = Some(projected.controls);
        }
        self.done = done;
        self.stepped = u != 0.0;
        self.sampled = Some((now, revision, !done, None));
        Ok((!done, None))
    }
}
impl Pipeline {
    pub(super) fn ghost_schedule(&self) -> (bool, Option<f64>) {
        let mut due = None::<f64>;
        let mut vsync = false;
        let Some(now) = self.ghosts.time else {
            return (false, None);
        };
        for ghost in self.ghosts.entries.values() {
            let Some(start) = ghost.start else {
                vsync = true;
                continue;
            };
            let begins = start + ghost.plan.delay;
            let ends = begins + ghost.plan.duration;
            let equal = ghost.plan.targets.iter().all(|(leaf, to)| {
                ghost.from.iter().find(|(from, _)| from == leaf).is_none_or(|(_, from)| {
                    from == to
                        || !crate::motion::value::can_interpolate(
                            from,
                            to,
                            leaf.path() == "appearance.effect.shadow",
                        )
                })
            });
            // A discrete value has one real jump after its delay, then sleeps.
            let discrete_pending = ghost.paint.is_some()
                && ghost.plan.targets.iter().any(|(leaf, to)| {
                    ghost.from.iter().find(|(from, _)| from == leaf).is_some_and(|(_, from)| {
                        from != to
                            && !crate::motion::value::can_interpolate(
                                from,
                                to,
                                leaf.path() == "appearance.effect.shadow",
                            )
                            && ghost.current.get(leaf) != Some(to)
                    })
                });
            let raw_end = matches!(&ghost.plan.easing,Value::Symbol(name)if &**name=="step-end");
            let raw_start = matches!(&ghost.plan.easing,Value::Symbol(name)if &**name=="step-start");
            let step_end = if ghost.plan.reversed { raw_start } else { raw_end };
            let step_start = if ghost.plan.reversed { raw_end } else { raw_start };
            let spring = matches!(&ghost.plan.easing,Value::Symbol(name)if &**name=="spring");
            let wake = if now < begins {
                Some(begins)
            } else if discrete_pending {
                vsync = true;
                None
            } else if (!spring && (equal || step_end || step_start && ghost.stepped))
                || ghost.paint.is_none() && !spring
            {
                Some(ends)
            } else {
                vsync = true;
                None
            };
            if let Some(wake) = wake {
                due = Some(due.map_or(wake, |prior| prior.min(wake)));
            }
        }
        (vsync, due)
    }

    pub(super) fn begin_ghost_frame(&mut self, scene: &mut dyn Scene, now: f64) -> bool {
        self.ghosts.time = Some(now);
        self.capture_exits(scene);
        self.advance_ghosts(now)
    }
    pub(super) fn prepare_ghost_order(&mut self, now: f64) {
        // New clocks begin only in an actual paint phase, after the current
        // native topology/culling has settled. Existing clocks keep their
        // origin; the append owner reuses this same typed sample.
        let ready: Vec<_> = self
            .ghosts
            .entries
            .values()
            .filter(|ghost| {
                ghost.start.is_some() || self.ghost_can_paint(ghost.entry.node, ghost.entry.thing)
            })
            .map(|ghost| ghost.entry.thing)
            .collect();
        for thing in ready {
            let projection = self.ghosts.entries.get_mut(&thing).and_then(|ghost| {
                ghost
                    .sample(now, self.measurer.as_ref().map(|measurer| measurer.fonts()))
                    .ok()
                    .map(|_| (ghost.entry.node, ghost.entry.z))
            });
            if let Some((node, z)) = projection {
                self.project_ghost_z(node, thing, z);
            }
            // A typed projection fault remains uncommitted and is reported
            // by paint_ghost. No fabricated native fallback is installed.
        }
        self.resort_paint_order();
    }

    pub(super) fn advance_ghosts(&mut self, now: f64) -> bool {
        self.ghosts.time = Some(now);
        let pending: BTreeSet<_> =
            self.ghosts.pending_mounts.iter().map(|(_, identity, _)| identity.clone()).collect();
        let old = self.ghosts.entries.len();
        let mut released = Vec::new();
        self.ghosts.entries.retain(|_, ghost| {
            let keep = pending.contains(&ghost.plan.identity) || !ghost.ends(now);
            if !keep
                && !ghost.plan.hidden
                && let Some(paint) = &ghost.paint
            {
                released.extend(paint.frozen_keys());
            }
            keep
        });
        let changed = self.ghosts.entries.len() != old;
        if changed {
            self.ghosts.rebuild_keys();
            for key in released {
                if !self.ghosts.holds(key) {
                    self.builder.release(key);
                }
            }
            self.invalidate_ghost_listing();
        }
        changed
    }
    pub(super) fn capture_exits(&mut self, scene: &mut dyn Scene) {
        let exits = scene.take_exits();
        if exits.is_empty() {
            return;
        }
        // Fixed descendants are actual independent paint roots. Capture
        // each with its existing identity and resource owner, no wrapper.
        let mut expanded = Vec::new();
        let mut navigation_extents = BTreeMap::new();
        for change in exits {
            if let crate::motion::exit::Change::Navigation { exit, kind, before, owner, members } = change {
                if let Some(entry) = self.position_of(owner).and_then(|at| self.entries.get(at))
                    && let Some(laid) = self.layout.node(entry.node)
                {
                    navigation_extents.insert(
                        owner,
                        (laid.frame.width, laid.frame.height, entry.direction == layout::Direction::Rtl),
                    );
                }
                for (mount, identity) in members {
                    if mount != exit.mount
                        && self
                            .position_of(mount)
                            .and_then(|at| self.entries.get(at))
                            .is_some_and(|entry| entry.position == layout::PositionMode::Fixed)
                    {
                        let mut fixed = exit.clone();
                        fixed.mount = mount;
                        fixed.identity = identity;
                        fixed.fixed = true;
                        expanded.push(crate::motion::exit::Change::Navigation {
                            exit: fixed,
                            kind,
                            before,
                            owner,
                            members: Vec::new(),
                        });
                    }
                }
                expanded.push(crate::motion::exit::Change::Navigation {
                    exit,
                    kind,
                    before,
                    owner,
                    members: Vec::new(),
                });
            } else {
                expanded.push(change);
            }
        }
        let requested: BTreeSet<_> = expanded
            .iter()
            .filter_map(|change| match change {
                crate::motion::exit::Change::Exit(plan)
                | crate::motion::exit::Change::Navigation { exit: plan, .. } => Some(plan.mount),
                _ => None,
            })
            .collect();
        let mut snapshots = self.paint.freeze_many(&requested);
        for (&owner, extent) in &mut navigation_extents {
            if let Some(Ok(paint)) = snapshots.get(&owner)
                && let Some(root) = paint.frozen_root()
            {
                extent.0 = root.rect.width;
                extent.1 = root.rect.height;
            }
        }
        for change in expanded {
            let mut navigation = None;
            let mut plan = match change {
                crate::motion::exit::Change::Exit(plan) => plan,
                crate::motion::exit::Change::Navigation { exit, kind, before, owner, .. } => {
                    navigation = Some((kind, before, owner));
                    exit
                }
                crate::motion::exit::Change::Detach(id) => {
                    if let Some(ghost) = self.ghosts.entries.get_mut(&id) {
                        ghost.plan.hidden = false;
                    }
                    continue;
                }
                crate::motion::exit::Change::Mounted { mount, identity, at } => {
                    self.ghosts.pending_mounts.push((mount, identity, at));
                    continue;
                }
                crate::motion::exit::Change::Resume { mount: id, at } => {
                    if let Some(mut ghost) = self.ghosts.entries.remove(&id) {
                        if ghost.ends(at) {
                            continue;
                        }
                        let Some(now) = self.ghosts.time else {
                            continue;
                        };
                        match ghost.sample(now, self.measurer.as_ref().map(|measurer| measurer.fonts())) {
                            Ok(_) => {
                                let values = ghost
                                    .current
                                    .iter()
                                    .map(|(&leaf, value)| (leaf, value.clone()))
                                    .collect();
                                scene.restore_exit(&self.geometry(), id, values, &ghost.plan);
                            }
                            Err(error) => scene.motion_error(error.code, &error.message),
                        }
                    }
                    continue;
                }
            };
            let Some(at) = self.position_of(plan.mount) else {
                continue;
            };
            let Some(mut entry) = self.entries.get(at).cloned() else {
                continue;
            };
            let Some(laid) = self.layout.node(entry.node).filter(|laid| laid.seen) else {
                continue;
            };
            let Some(mut style) = self.tree.style(entry.node).cloned() else {
                continue;
            };
            let settled = laid.frame;
            let parent = if plan.fixed {
                None
            } else {
                entry.parent.and_then(|parent| self.entries.get(parent)).map(|parent| parent.thing)
            };
            let before = navigation.map_or_else(
                || if plan.fixed { None } else { self.next_ghost_sibling(at) },
                |(_, before, _)| before,
            );
            let each = style.each_group;
            let paint = match snapshots.remove(&plan.mount) {
                Some(Ok(paint)) => Some(paint),
                None => None,
                Some(Err(_)) => {
                    scene
                        .motion_error("R7005", "Freezing the actual paint subtree exceeded its index space.");
                    continue;
                }
            };
            if let Some((Some(kind), _, owner)) = navigation {
                let Some(root) = paint.as_ref().and_then(|paint| paint.frozen_root()) else { continue };
                use crate::motion::navigation::Kind;
                let Some(&(width, height, rtl)) = navigation_extents.get(&owner) else { continue };
                plan.targets.push(match kind {
                    Kind::Fade => (crate::leaf!("existence.opacity"), Value::Number(0.0)),
                    Kind::End => (
                        crate::leaf!("geometry.position.x"),
                        Value::Number(root.rect.x + width * if rtl { -1.0 } else { 1.0 }),
                    ),
                    Kind::Bottom => {
                        (crate::leaf!("geometry.position.y"), Value::Number(root.rect.y + height))
                    }
                });
            }
            let native = self
                .draws
                .get(entry.node as usize)
                .and_then(Option::as_ref)
                .and_then(|read| read.frozen_native(plan.mount));
            let text_input = self
                .draws
                .get(entry.node as usize)
                .and_then(Option::as_ref)
                .and_then(|read| read.frozen_text(plan.mount));
            let from: EvalResult<Vec<(Leaf, Value)>> = match paint.as_ref() {
                None => Ok(Vec::new()),
                Some(paint) => plan
                    .targets
                    .iter()
                    .map(|(leaf, _)| {
                        if let Some(actual) = value(paint, *leaf) {
                            return Ok((*leaf, actual));
                        }
                        native
                            .as_ref()
                            .ok_or_else(|| {
                                EvalError::not_implemented("Capturing an unavailable frozen native input")
                            })?
                            .read(*leaf)
                            .map(|actual| (*leaf, actual))
                    })
                    .collect(),
            };
            let from = match from {
                Ok(from) => from,
                Err(error) => {
                    scene.motion_error(error.code, &error.message);
                    continue;
                }
            };
            if let (Some(paint), Some(native)) = (paint.as_ref(), native.as_deref()) {
                let baseline = paint.frozen_root();
                if let Some(baseline) = baseline {
                    let current = from.iter().cloned().collect();
                    match super::frozen::project(
                        native,
                        &current,
                        baseline,
                        entry.direction == layout::Direction::Rtl,
                        &plan.targets,
                        super::frozen::ProjectionResources {
                            endpoints: plan.images.as_deref(),
                            previous_vector: paint.frozen_root().and_then(|root| root.vector.as_ref()),
                            fonts: self.measurer.as_ref().map(|measurer| measurer.fonts()),
                        },
                    ) {
                        Ok(projected) => {
                            for error in projected.shaping_errors {
                                let error = super::text::shaping_failure(error);
                                scene.motion_error(error.code, &error.message);
                            }
                        }
                        Err(error) => {
                            scene.motion_error(error.code, &error.message);
                            continue;
                        }
                    }
                }
            }
            style.visible = false;
            style.exiting = true;
            style.width = SizeValue::Length(Length::px(settled.width));
            style.height = SizeValue::Length(Length::px(settled.height));
            style.min_width = None;
            style.min_height = None;
            style.max_width = None;
            style.max_height = None;
            style.aspect_ratio = None;
            style.grow = 0.0;
            style.shrink = 0.0;
            style.basis = None;
            style.scroll = None;
            style.text_input = false;
            style.content = layout::Content::None;
            entry.text = None;
            entry.scroller = false;
            entry.facts.input = None;
            entry.facts.scroll = None;
            entry.facts.focus_scope = None;
            self.ghosts.entries.insert(
                plan.mount,
                Ghost {
                    entry,
                    style,
                    parent,
                    before,
                    each,
                    settled,
                    plan,
                    paint,
                    current: from.iter().cloned().collect(),
                    native,
                    visuals: None,
                    controls: None,
                    shaping_errors: Vec::new(),
                    text_input,
                    from,
                    start: self.ghosts.time,
                    done: false,
                    order: at,
                    stepped: false,
                    sampled: None,
                },
            );
        }
        self.ghosts.rebuild_keys();
        self.invalidate_ghost_listing();
    }
    pub(super) fn merge_ghosts(&mut self, scene: &mut dyn Scene, list: &mut Vec<SceneThing>) {
        if self.ghosts.entries.is_empty() {
            self.ghosts.pending_mounts = Vec::new();
            return;
        }
        // This runs only when Pipeline::read rebuilds the actual source
        // listing. Ordinary motion frames take the retained listing path.
        let mut wanted = BTreeMap::new();
        for ghost in self.ghosts.entries.values() {
            wanted.insert(ghost.plan.mount, None);
            if let Some(parent) = ghost.parent {
                wanted.insert(parent, None);
            }
            if let Some(before) = ghost.before {
                wanted.insert(before, None);
            }
        }
        for (mount, _, _) in &self.ghosts.pending_mounts {
            wanted.insert(*mount, None);
        }
        let live = anchors(list, &self.ghosts.entries, wanted);
        let mut released = Vec::new();
        self.ghosts.entries.retain(|_, ghost| {
            let keep = ghost.plan.fixed
                || ghost.parent.is_none_or(|parent| live.get(&parent).is_some_and(|anchor| !anchor.frozen));
            if !keep && let Some(paint) = &ghost.paint {
                released.extend(paint.frozen_keys());
            }
            keep
        });
        self.ghosts.rebuild_keys();
        for key in released {
            if !self.ghosts.holds(key) {
                self.builder.release(key);
            }
        }
        let mut retired = Vec::new();
        for (mount, identity, at) in std::mem::take(&mut self.ghosts.pending_mounts) {
            let Some(old) = self.ghosts.identities.remove(&identity) else {
                continue;
            };
            let Some(mut ghost) = self.ghosts.entries.remove(&old) else {
                continue;
            };
            let playing = !ghost.ends(at);
            if playing
                && live.contains_key(&mount)
                && let Some(now) = self.ghosts.time
            {
                match ghost.sample(now, self.measurer.as_ref().map(|measurer| measurer.fonts())) {
                    Ok(_) => {
                        let from = ghost.current.iter().map(|(&leaf, value)| (leaf, value.clone())).collect();
                        scene.restore_exit(&self.geometry(), mount, from, &ghost.plan);
                    }
                    Err(error) => scene.motion_error(error.code, &error.message),
                }
            }
            if !ghost.plan.hidden
                && let Some(paint) = &ghost.paint
            {
                retired.extend(paint.frozen_keys());
            }
        }
        self.ghosts.rebuild_keys();
        for key in retired {
            if !self.ghosts.holds(key) {
                self.builder.release(key);
            }
        }
        let pending = placements(&self.ghosts.entries, &live, list);
        merge_slots(list, pending);
    }
    fn next_ghost_sibling(&self, at: usize) -> Option<ThingId> {
        let entry = self.entries.get(at)?;
        if let Some(parent) = entry.parent {
            let siblings = self.children_of(parent);
            let index = siblings.binary_search(&at).ok()?;
            siblings.get(index + 1).and_then(|&next| self.entries.get(next)).map(|next| next.thing)
        } else {
            // Distinct exiting roots inspect disjoint following subtrees.
            self.entries.iter().skip(at + 1).find(|next| next.parent.is_none()).map(|next| next.thing)
        }
    }
    pub(super) fn paint_ghost(
        &mut self,
        scene: &mut dyn Scene,
        thing: ThingId,
        parent: Option<PaintId>,
        now: f64,
    ) -> Option<PaintId> {
        let ghost = self.ghosts.entries.get_mut(&thing)?;
        let result = ghost.sample(now, self.measurer.as_ref().map(|measurer| measurer.fonts()));
        match result {
            Ok((false, None)) => {}
            Ok(_) => {}
            Err(error) => {
                ghost.done = true;
                scene.motion_error(error.code, &error.message);
                return None;
            }
        }
        for error in ghost.shaping_errors.drain(..) {
            let error = super::text::shaping_failure(error);
            scene.motion_error(error.code, &error.message);
        }
        let paint = ghost.paint.as_mut()?;
        let mut text_projection_failed = false;
        let text_projection = if let Some(display) =
            ghost.text_input.as_deref().filter(|display| display.wanted(&ghost.plan.targets))
        {
            let native = ghost.native.as_deref()?;
            let frame = paint.frozen_root()?.rect;
            let resolved = match super::frozen::text(
                native,
                &ghost.current,
                frame,
                ghost.entry.direction == layout::Direction::Rtl,
                display,
                self.measurer.as_ref().map(|measurer| measurer.fonts()),
            ) {
                Ok(value) => value,
                Err(error) => {
                    scene.motion_error(error.code, &error.message);
                    return None;
                }
            };
            let Some(measurer) = self.measurer.as_mut() else {
                scene.motion_error("R7011", "The frozen text font registry is unavailable.");
                return None;
            };
            measurer.set_spans(
                ghost.entry.node,
                &resolved.text,
                &resolved.style,
                resolved.kind,
                &resolved.spans,
            );
            let paragraph = measurer.place(
                ghost.entry.node,
                crate::text::paragraph::TextBox::new(
                    Some(resolved.content.width),
                    Some(resolved.content.height),
                ),
            );
            text_projection_failed = paragraph.is_none();
            paragraph.map(|paragraph| {
                let origin = crate::paint::Point64::new(resolved.content.x, resolved.content.y);
                let glyphs = super::text::paint_glyphs(paragraph, origin, &resolved.paint);
                let clip = (resolved.kind.is_input() || paragraph.clips()).then_some(resolved.content);
                (glyphs, clip, resolved.paint.selection_color)
            })
        } else {
            None
        };
        let runs = text_projection.as_ref().map(|(glyphs, _, _)| glyphs.runs());
        let text = text_projection.as_ref().zip(runs.as_ref()).map(|((glyphs, clip, color), runs)| {
            crate::paint::Text {
                clip: *clip,
                backgrounds: &glyphs.backgrounds,
                selection_color: *color,
                runs,
                ..Default::default()
            }
        });
        let placed = self.layout.node(ghost.entry.node)?.frame;
        let shift = (placed.x - ghost.settled.x, placed.y - ghost.settled.y);
        // Exit endpoints keep the last actual local origin; layout only
        // moves its frozen slot. Undo this temporary shift after appending.
        paint.edit_frozen_root(|root| {
            root.rect.x += shift.0;
            root.rect.y += shift.1;
        });
        let result = self.paint.append_frozen(
            paint,
            parent,
            ghost.visuals.as_ref(),
            if text_projection_failed {
                crate::paint::FrozenText::Failed
            } else {
                text.as_ref().map_or(crate::paint::FrozenText::Retain, crate::paint::FrozenText::Replace)
            },
            ghost.controls.as_ref(),
        );
        paint.edit_frozen_root(|root| {
            root.rect.x -= shift.0;
            root.rect.y -= shift.1;
        });
        match result {
            Ok(root) => root,
            Err(_) => {
                scene.motion_error("R7005", "Appending frozen paint exceeded its index space.");
                None
            }
        }
    }
}

#[cfg(test)]
impl Ghosts {
    pub(super) fn heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        let mut bytes = count.map(self.entries.len(), size_of::<ThingId>(), size_of::<Ghost>())
            + count.set(self.keys.len(), size_of::<u64>())
            + count.map(self.identities.len(), size_of::<std::rc::Rc<str>>(), size_of::<ThingId>())
            + self.pending_mounts.capacity() * size_of::<(ThingId, std::rc::Rc<str>, f64)>();
        for (_, identity, _) in &self.pending_mounts {
            bytes += count.text(identity, seen);
        }
        for identity in self.identities.keys() {
            bytes += count.text(identity, seen);
        }
        for ghost in self.entries.values() {
            bytes +=
                count.map(ghost.current.len(), std::mem::size_of::<Leaf>(), std::mem::size_of::<Value>())
                    + ghost.current.values().map(|value| value.bytes(seen, count)).sum::<usize>()
                    + ghost.visuals.as_ref().map_or(0, |visuals| visuals.heap_bytes())
                    + ghost.native.as_ref().map_or(0, |values| {
                        crate::runtime::native_values::NativeValues::shared_heap(values, count, seen)
                    })
                    + ghost
                        .text_input
                        .as_ref()
                        .map_or(0, |value| super::text::CapturedText::shared_heap(value, count, seen));
            bytes += ghost.plan.heap_bytes(count, seen)
                + ghost.from.capacity() * size_of::<(Leaf, Value)>()
                + ghost.shaping_errors.capacity() * size_of::<crate::text::FontError>()
                + match &ghost.style.flow {
                    layout::Flow::Grid { columns, rows, .. } => {
                        (columns.capacity() + rows.capacity()) * size_of::<layout::Track>()
                    }
                    _ => 0,
                }
                + ghost.paint.as_ref().map_or(0, |paint| {
                    paint.frozen_heap_bytes()
                        + paint.snapshot_heap_bytes(count, seen)
                        + paint.vector_heap_bytes(count, seen)
                });
            for (_, value) in &ghost.from {
                bytes += value.bytes(seen, count);
            }
        }
        bytes
    }
}

/// A topology pass records only owners/anchors requested by active ghosts.
/// The traversal stack follows the scene's existing tree pre-order contract.
#[derive(Clone, Copy)]
struct Anchor {
    at: usize,
    end: usize,
    frozen: bool,
}
fn anchors(
    list: &[SceneThing],
    ghosts: &BTreeMap<ThingId, Ghost>,
    mut wanted: BTreeMap<ThingId, Option<Anchor>>,
) -> BTreeMap<ThingId, Anchor> {
    let mut stack: Vec<(ThingId, bool)> = Vec::new();
    for (at, thing) in list.iter().enumerate() {
        while stack.last().map(|&(id, _)| id) != thing.parent {
            let Some((closed, _)) = stack.pop() else {
                break;
            };
            if let Some(Some(anchor)) = wanted.get_mut(&closed) {
                anchor.end = at;
            }
        }
        let frozen = stack.last().is_some_and(|&(_, frozen)| frozen) || ghosts.contains_key(&thing.id);
        if let Some(anchor) = wanted.get_mut(&thing.id) {
            *anchor = Some(Anchor { at, end: list.len(), frozen });
        }
        stack.push((thing.id, frozen));
    }
    wanted.into_iter().filter_map(|(id, anchor)| anchor.map(|anchor| (id, anchor))).collect()
}
/// Every forward ghost link is resolved once. Adjacent exiting siblings
/// share a real surviving anchor; their old source order breaks ties.
fn placements(
    ghosts: &BTreeMap<ThingId, Ghost>,
    anchors: &BTreeMap<ThingId, Anchor>,
    list: &[SceneThing],
) -> Vec<(usize, usize, SceneThing)> {
    let mut resolved = BTreeMap::<ThingId, usize>::new();
    for &id in ghosts.keys() {
        if resolved.contains_key(&id) {
            continue;
        }
        let mut path = Vec::new();
        let mut visiting = BTreeSet::new();
        let mut cursor = id;
        let at = loop {
            if let Some(&at) = resolved.get(&cursor) {
                break at;
            }
            let Some(ghost) = ghosts.get(&cursor) else {
                break list.len();
            };
            let end =
                ghost.parent.and_then(|parent| anchors.get(&parent)).map_or(list.len(), |anchor| anchor.end);
            if !visiting.insert(cursor) {
                break end;
            }
            path.push(cursor);
            let Some(before) = ghost.before else {
                break end;
            };
            if let Some(anchor) = anchors
                .get(&before)
                .filter(|anchor| list.get(anchor.at).is_some_and(|thing| thing.parent == ghost.parent))
            {
                break anchor.at;
            }
            if ghosts.get(&before).is_some_and(|next| next.parent == ghost.parent) {
                cursor = before;
            } else {
                break end;
            }
        };
        for id in path {
            resolved.insert(id, at);
        }
    }
    let mut pending: Vec<_> = ghosts
        .values()
        .filter(|ghost| !anchors.contains_key(&ghost.plan.mount))
        .map(|ghost| {
            (
                resolved.get(&ghost.plan.mount).copied().unwrap_or(list.len()),
                ghost.order,
                SceneThing { id: ghost.plan.mount, parent: ghost.parent, each: ghost.each },
            )
        })
        .collect();
    pending.sort_by_key(|&(at, order, _)| (at, order));
    pending
}
fn merge_slots(list: &mut Vec<SceneThing>, pending: Vec<(usize, usize, SceneThing)>) {
    if pending.is_empty() {
        return;
    }
    let source = std::mem::take(list);
    let mut merged = Vec::with_capacity(source.len() + pending.len());
    let mut pending = pending.into_iter().peekable();
    for (at, thing) in source.into_iter().enumerate() {
        while pending.peek().is_some_and(|&(before, _, _)| before == at) {
            if let Some((_, _, ghost)) = pending.next() {
                merged.push(ghost);
            }
        }
        merged.push(thing);
    }
    merged.extend(pending.map(|(_, _, ghost)| ghost));
    *list = merged;
}

#[cfg(test)]
impl Ghosts {
    pub(super) fn snapshot_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        self.entries
            .values()
            .filter_map(|ghost| ghost.paint.as_ref())
            .map(|paint| paint.snapshot_heap_bytes(count, seen))
            .sum()
    }
}
