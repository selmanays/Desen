//! Two-contact recognition and the shared native rotation gesture owner.

use super::*;
use crate::interaction::constants::ROTATE_START_DEG;

#[derive(Debug, Clone, Copy)]
pub(super) struct TouchRotation {
    last: f64,
    raw: f64,
    start: Option<f64>,
}

impl InputState {
    pub(super) fn touch_gestures(&mut self, input: &PointerInput, density: f64) -> Vec<GestureInput> {
        fn pair(touches: &[(u64, Point)]) -> (f32, f64, Point) {
            let (a, b) = (touches[0].1, touches[1].1);
            let (x, y) = (b.x - a.x, b.y - a.y);
            (
                x.hypot(y),
                f64::from(y).atan2(f64::from(x)).to_degrees(),
                Point { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 },
            )
        }
        let mut out = Vec::new();
        let index = self.touches.iter().position(|&(id, _)| id == input.pointer);
        match input.kind {
            PointerPhase::Down => {
                if index.is_none() {
                    self.touches.push((input.pointer, input.position));
                    if self.touches.len() == 2 {
                        let (distance, angle, _) = pair(&self.touches);
                        self.touch_pinch = Some((distance, false));
                        self.touch_rotation =
                            (distance > 0.0).then_some(TouchRotation { last: angle, raw: 0.0, start: None });
                    }
                }
            }
            PointerPhase::Move | PointerPhase::Up | PointerPhase::Cancel => {
                let Some(i) = index else { return out };
                if i < 2
                    && self.touches.len() >= 2
                    && (self.touch_pinch.is_some() || self.touch_rotation.is_some())
                {
                    if input.kind != PointerPhase::Cancel {
                        self.touches[i].1 = input.position;
                    }
                    let (distance, angle, position) = pair(&self.touches);
                    let ended = matches!(input.kind, PointerPhase::Up | PointerPhase::Cancel);
                    if let Some((reference, started)) = self.touch_pinch {
                        let slop = SLOP_TOUCH_SCREEN_PX
                            / if density.is_finite() && density > 0.0 { density as f32 } else { 1.0 };
                        if started && reference > 0.0 {
                            out.push(GestureInput {
                                kind: GestureKind::Pinch,
                                phase: if input.kind == PointerPhase::Cancel {
                                    GesturePhase::Cancel
                                } else if ended {
                                    GesturePhase::End
                                } else {
                                    GesturePhase::Change
                                },
                                scale: distance / reference,
                                angle: 0.0,
                                position,
                            });
                        } else if !ended && (distance - reference).abs() > slop && distance > 0.0 {
                            self.touch_pinch = Some((distance, true));
                            out.push(GestureInput {
                                kind: GestureKind::Pinch,
                                phase: GesturePhase::Begin,
                                scale: 1.0,
                                angle: 0.0,
                                position,
                            });
                        }
                    }
                    if distance > 0.0 {
                        let rotation = self.touch_rotation.get_or_insert(TouchRotation {
                            last: angle,
                            raw: 0.0,
                            start: None,
                        });
                        rotation.raw += (angle - rotation.last + 180.0).rem_euclid(360.0) - 180.0;
                        rotation.last = angle;
                        if let Some(start) = rotation.start {
                            out.push(GestureInput {
                                kind: GestureKind::Rotate,
                                phase: if input.kind == PointerPhase::Cancel {
                                    GesturePhase::Cancel
                                } else if ended {
                                    GesturePhase::End
                                } else {
                                    GesturePhase::Change
                                },
                                scale: 1.0,
                                angle: (rotation.raw - start) as f32,
                                position,
                            });
                        } else if !ended && rotation.raw.abs() > ROTATE_START_DEG {
                            rotation.start = Some(rotation.raw);
                            out.push(GestureInput {
                                kind: GestureKind::Rotate,
                                phase: GesturePhase::Begin,
                                scale: 1.0,
                                angle: 0.0,
                                position,
                            });
                        }
                    } else if ended
                        && let Some(TouchRotation { raw, start: Some(start), .. }) = self.touch_rotation
                    {
                        out.push(GestureInput {
                            kind: GestureKind::Rotate,
                            phase: if input.kind == PointerPhase::Cancel {
                                GesturePhase::Cancel
                            } else {
                                GesturePhase::End
                            },
                            scale: 1.0,
                            angle: (raw - start) as f32,
                            position,
                        });
                    }
                    if ended {
                        self.touch_pinch = None;
                        self.touch_rotation = None;
                    }
                }
                if matches!(input.kind, PointerPhase::Up | PointerPhase::Cancel) {
                    self.touches.remove(i);
                }
            }
            PointerPhase::Leave => {}
        }
        out
    }

    pub(super) fn rotate_gesture(
        &mut self,
        cx: &mut Cx<'_, '_>,
        input: &GestureInput,
        touch: bool,
        cancelled: bool,
    ) {
        if input.phase != GesturePhase::Cancel
            && (!input.angle.is_finite() || !input.position.x.is_finite() || !input.position.y.is_finite())
        {
            return;
        }
        let (angle, position) = if cancelled {
            self.rotation_value.unwrap_or((0.0, input.position))
        } else {
            self.rotation_value = Some((input.angle, input.position));
            (input.angle, input.position)
        };
        let hit = hit_at(cx.pipeline, position);
        cx.modality(if touch { Modality::Touch } else { Modality::Pointer });
        cx.begin(TaskKind::Input { activation: false });
        if input.phase == GesturePhase::Begin {
            if self.rotation_target.is_some() {
                self.end_rotate(cx, true);
                cx.program.history_input(HistoryInput::Gesture {
                    kind: GestureKind::Rotate,
                    phase: GesturePhase::End,
                });
            }
            cx.program.history_input(HistoryInput::Gesture {
                kind: GestureKind::Rotate,
                phase: GesturePhase::Begin,
            });
            self.rotation_target = hit.and_then(|h| cx.tree().chain(h).find(|&t| cx.tree().active(t)));
        }
        if let Some(target) = self
            .rotation_target
            .filter(|&t| cx.tree().can_receive(t) && cx.program.navigation_target(Some(t)) == Some(t))
        {
            let phase = match input.phase {
                GesturePhase::Begin => "start",
                GesturePhase::Change => "change",
                GesturePhase::End | GesturePhase::Cancel => "end",
            };
            let payload = Payload::default()
                .call("position", point_call(position))
                .field("angle", Value::Angle(f64::from(angle)));
            let outcome = cx.dispatch(
                target,
                &Event::new("interaction.gesture.rotate").with("phase", sym(phase)),
                &payload,
            );
            if !outcome.prevented && !cancelled {
                if self.rotating.is_none() && input.phase != GesturePhase::End {
                    let chain: Vec<_> = cx.tree().chain(target).collect();
                    if let Some(thing) = chain.into_iter().find(|&thing| {
                        self.editable(cx, thing)
                            && cx.leaf(thing, leaf!("manipulation.rotatable.enabled")) == Value::Boolean(true)
                    }) {
                        self.start_rotate_at(cx, thing, position, false);
                    }
                }
                if let Some(mut rotating) = self.rotating.take() {
                    if !rotating.pointer
                        && self.editable(cx, rotating.thing)
                        && cx.tree().can_receive(rotating.thing)
                        && cx.leaf(rotating.thing, leaf!("manipulation.rotatable.enabled"))
                            == Value::Boolean(true)
                    {
                        rotating.raw = f64::from(angle);
                        self.report_rotation(cx, &mut rotating);
                        cx.out.consumed = true;
                    }
                    self.rotating = Some(rotating);
                }
            }
        }
        if matches!(input.phase, GesturePhase::End | GesturePhase::Cancel) {
            cx.program.history_input(HistoryInput::Gesture { kind: GestureKind::Rotate, phase: input.phase });
        }
        if matches!(input.phase, GesturePhase::End | GesturePhase::Cancel)
            && self.rotation_target.take().is_some()
            && self.rotating.as_ref().is_some_and(|r| !r.pointer)
        {
            self.end_rotate(cx, cancelled);
        }
        if matches!(input.phase, GesturePhase::End | GesturePhase::Cancel) {
            self.rotation_value = None;
        }
        if !touch {
            self.update_hover(cx, hit);
        }
        self.end_task(cx);
        self.follow_ups(cx);
    }
}

#[cfg(test)]
impl TouchRotation {
    pub(super) fn oracle_snapshot(&self) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::{optional, real, record};
        record([("last", real(self.last)), ("raw", real(self.raw)), ("start", optional(self.start, real))])
    }
}
