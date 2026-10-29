//! Source preparation is a separate VM computation. Clock/progress samples
//! reuse typed, sorted stops and do not redo path conversion or sorting.
use crate::eval::EvalResult;
use crate::leaf;
use crate::schema::Leaf;
use crate::value::{Record, Value};
pub(crate) trait Read {
    fn read(&mut self, leaf: Leaf) -> EvalResult<Value>;
    fn convert(&mut self, leaf: Leaf, value: Value) -> EvalResult<Value>;
    fn report(&mut self, code: &'static str, message: String);
    fn clock_position(&mut self) -> EvalResult<Option<f64>>;
}
pub(crate) fn frame_leaf(leaf: Leaf) -> bool {
    matches!(
        leaf.path(),
        "geometry.position.x" | "geometry.position.y" | "geometry.size.width" | "geometry.size.height"
    )
}
pub(crate) fn eligible(leaf: Leaf) -> bool {
    !leaf.is_bind() && leaf.entry().is_some_and(|entry| entry.animatable)
}
pub(crate) fn map_value(read: &mut impl Read, leaf: Leaf, map: &Value) -> EvalResult<Option<Value>> {
    let Value::Record(map) = map else {
        return Ok(None);
    };
    let mut chosen = None;
    for (key, value) in map.iter() {
        let allowed = crate::schema::entry(key).is_some_and(|entry| match entry.class {
            crate::schema::Class::Leaf => true,
            crate::schema::Class::Group | crate::schema::Class::Alias => entry.shorthand.is_some(),
            _ => false,
        });
        let targets = allowed.then(|| crate::schema::covered_leaves(key)).flatten().filter(|targets| {
            targets.iter().all(|leaf| {
                !leaf.is_bind() && leaf.entry().is_some_and(|entry| entry.animatable && !entry.is_static)
            })
        });
        let Some(targets) = targets else {
            read.report("R7015", format!("The motion path-map key `{key}` is not animatable."));
            continue;
        };
        if !targets.contains(&leaf) {
            continue;
        }
        let value = match read.convert(leaf, value.clone()) {
            Ok(value) => value,
            Err(error) => {
                if error.code == "R7403" {
                    return Err(error);
                }
                read.report(
                    "R7015",
                    format!("The motion path-map key `{key}` has an invalid value: {}", error.message),
                );
                continue;
            }
        };
        if let Some((prior, _)) = &chosen
            && targets.len() == *prior
        {
            read.report(
                "R7016",
                format!("Equal-coverage motion path-map keys assign `{}`; the later key wins.", leaf.path()),
            );
        }
        if chosen.as_ref().is_none_or(|(prior, _)| targets.len() <= *prior) {
            chosen = Some((targets.len(), value));
        }
    }
    Ok(chosen.map(|(_, value)| value))
}
fn stop(at: f64, value: Value, easing: Value) -> Value {
    let mut fields = Record::with_capacity(3);
    fields.insert("at".into(), Value::Number(at));
    fields.insert("value".into(), value);
    fields.insert("easing".into(), easing);
    Value::record(fields)
}
pub(crate) fn prepare(read: &mut impl Read, leaf: Leaf, resolved: Value) -> EvalResult<Value> {
    let from = read.read(leaf!("motion.animation.from"))?;
    let to = read.read(leaf!("motion.animation.to"))?;
    let frames = read.read(leaf!("motion.keyframes"))?;
    let mut stops = Vec::new();
    if let Some(value) = map_value(read, leaf, &from)? {
        stops.push(stop(0.0, value, Value::None));
    }
    if let Value::List(frames) = frames {
        let mut frames: Vec<_> = frames
            .iter()
            .enumerate()
            .filter_map(|(order, value)| {
                let Value::Record(frame) = value else {
                    return None;
                };
                let Value::Number(at) = frame.get("at")? else {
                    return None;
                };
                at.is_finite().then_some((at.clamp(0.0, 1.0), order, frame))
            })
            .collect();
        frames.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (at, _, frame) in frames {
            if let Some(values) = frame.get("values")
                && let Some(value) = map_value(read, leaf, values)?
            {
                stops.push(stop(at, value, frame.get("easing").cloned().unwrap_or(Value::None)));
            }
        }
    }
    if let Some(value) = map_value(read, leaf, &to)? {
        stops.push(stop(1.0, value, Value::None));
    }
    // Same-position stops are resolved once. The later stop wins both
    // when it is the left endpoint and when approached as the right one.
    stops.reverse();
    stops.dedup_by(|a, b| match (a, b) {
        (Value::Record(a), Value::Record(b)) => a.get("at") == b.get("at"),
        _ => false,
    });
    stops.reverse();
    let easing = read.read(leaf!("motion.animation.easing"))?;
    let bounce = read.read(leaf!("motion.spring.bounce"))?;
    let mut data = Record::with_capacity(4);
    data.insert("resolved".into(), resolved);
    data.insert("stops".into(), Value::list(stops));
    data.insert("easing".into(), easing);
    data.insert("bounce".into(), bounce);
    Ok(Value::record(data))
}
pub(crate) fn sample(read: &mut impl Read, leaf: Leaf, prepared: &Value) -> EvalResult<Option<Value>> {
    let Value::Record(data) = prepared else {
        return Ok(None);
    };
    let resolved = data.get("resolved").cloned().unwrap_or(Value::None);
    if !eligible(leaf) || read.read(leaf!("existence.visible"))? == Value::Boolean(false) {
        return Ok(None);
    }
    let Some(Value::List(stops)) = data.get("stops") else {
        return Ok(None);
    };
    if stops.is_empty() {
        return Ok(None);
    }
    let progress = matches!(read.read(leaf!("motion.timeline"))?,Value::Symbol(mode) if &*mode=="progress");
    let u = if progress {
        match read.read(leaf!("motion.timeline.progress.value"))? {
            Value::Number(value) => value.clamp(0.0, 1.0),
            _ => 0.0,
        }
    } else {
        let Some(value) = read.clock_position()? else {
            return Ok(None);
        };
        value
    };
    let mut left = (0.0, &resolved, None);
    let mut right = (1.0, &resolved, None);
    for stop in stops.iter() {
        let Value::Record(stop) = stop else {
            continue;
        };
        let (Some(Value::Number(at)), Some(value)) = (stop.get("at"), stop.get("value")) else {
            continue;
        };
        let easing = stop.get("easing").filter(|value| !value.is_none());
        if *at <= u {
            left = (*at, value, easing);
        } else {
            right = (*at, value, easing);
            break;
        }
    }
    if left.0 == right.0 || u == left.0 {
        return Ok(Some(left.1.clone()));
    }
    let local = (u - left.0) / (right.0 - left.0);
    let easing = left.2.or(data.get("easing")).unwrap_or(&Value::None);
    let bounce = match data.get("bounce") {
        Some(Value::Number(value)) => *value,
        _ => 0.0,
    };
    let eased = super::easing::sample(easing, local, bounce);
    super::value::interpolate(
        left.1,
        right.1,
        eased,
        local >= 0.5,
        leaf.entry().and_then(|entry| entry.ty) == Some("list<Shadow>"),
    )
    .map(Some)
}

/// A frozen trajectory is evaluated only when handing it to a transition.
/// Ordinary live samples do not calculate or allocate velocity metadata.
pub(crate) struct FrozenSample {
    pub value: Value,
    pub velocity: f64,
    pub delta: f64,
}
pub(crate) fn source_active(read: &mut impl Read, prepared: &Value) -> EvalResult<bool> {
    let Value::Record(data) = prepared else {
        return Ok(false);
    };
    let Some(Value::List(stops)) = data.get("stops") else {
        return Ok(false);
    };
    if stops.is_empty() || read.read(leaf!("existence.visible"))? != Value::Boolean(true) {
        return Ok(false);
    }
    if matches!(read.read(leaf!("motion.timeline"))?,Value::Symbol(name) if &*name=="progress") {
        return Ok(true);
    }
    let duration =
        matches!(read.read(leaf!("motion.animation.duration"))?,Value::Duration(duration) if duration>0.0);
    let play = read.read(leaf!("motion.animation.play"))? == Value::Boolean(true);
    let repeat = read.read(leaf!("motion.animation.repeat"))?;
    Ok(duration
        && play
        && (matches!(repeat,Value::Number(value) if value>0.0)
            || matches!(repeat,Value::Symbol(ref name) if &**name=="infinite")))
}
pub(crate) fn sample_frozen(
    prepared: &Value,
    leaf: Leaf,
    u: f64,
    rate: f64,
) -> EvalResult<Option<FrozenSample>> {
    let Value::Record(data) = prepared else {
        return Ok(None);
    };
    let Some(resolved) = data.get("resolved") else {
        return Ok(None);
    };
    let Some(Value::List(stops)) = data.get("stops") else {
        return Ok(None);
    };
    if stops.is_empty() {
        return Ok(None);
    }
    let mut left = (0.0, resolved, None);
    let mut right = (1.0, resolved, None);
    for stop in stops.iter() {
        let Value::Record(stop) = stop else {
            continue;
        };
        let (Some(Value::Number(at)), Some(value)) = (stop.get("at"), stop.get("value")) else {
            continue;
        };
        let easing = stop.get("easing").filter(|value| !value.is_none());
        if *at < u || *at == u && rate >= 0.0 {
            left = (*at, value, easing);
        } else {
            right = (*at, value, easing);
            break;
        }
    }
    if left.0 == right.0 {
        return Ok(Some(FrozenSample { value: left.1.clone(), velocity: 0.0, delta: 0.0 }));
    }
    let local = ((u - left.0) / (right.0 - left.0)).clamp(0.0, 1.0);
    let curve = left.2.or(data.get("easing")).unwrap_or(&Value::None);
    let bounce = match data.get("bounce") {
        Some(Value::Number(value)) => *value,
        _ => 0.0,
    };
    let shadows = leaf.entry().and_then(|entry| entry.ty) == Some("list<Shadow>");
    let continuous = super::value::can_interpolate(left.1, right.1, shadows);
    let delta = if continuous { super::value::delta(left.1, right.1)? } else { 0.0 };
    let velocity = if rate == 0.0 || !continuous {
        0.0
    } else {
        super::easing::slope(curve, local, bounce) * rate / (right.0 - left.0)
    };
    if !velocity.is_finite() {
        return Err(crate::eval::EvalError::new("R7004", "Frozen animation velocity is not finite."));
    }
    let value = if local == 0.0 {
        left.1.clone()
    } else if local == 1.0 {
        right.1.clone()
    } else {
        super::value::interpolate(
            left.1,
            right.1,
            super::easing::sample(curve, local, bounce),
            local >= 0.5,
            shadows,
        )?
    };
    Ok(Some(FrozenSample { value, velocity, delta }))
}
