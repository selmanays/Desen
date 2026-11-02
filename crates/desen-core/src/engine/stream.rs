//! The message stream between ticks (spec 07 §2.1–§2.2 step 1).
//!
//! Messages wait here until the next `tick`. Taking them for a frame
//! coalesces what the spec allows and nothing else: consecutive moves of
//! the same pointer with no other message between them become one move,
//! and consecutive `progress` parts of the same response become the last.

use desen_frame::{InputKind, Message, MessageBody, PointerPhase, ResponsePart};

/// A message taken for a frame, with the ids of the inputs it stands for
/// (a coalesced move answers for every input it absorbed, 09 §5.10 item 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Queued {
    pub message: Message,
    pub input_ids: Vec<u64>,
}

#[derive(Debug, Default)]
pub struct Stream {
    pending: Vec<Queued>,
    last_t: Option<f64>,
}

impl Stream {
    pub fn new() -> Self {
        Stream { pending: Vec::new(), last_t: None }
    }

    /// Clamps `t` so the stream's times never decrease (07 §2.1 item 3).
    /// A non-finite time takes the previous one.
    pub fn clamp_time(&mut self, t: f64) -> f64 {
        let t = match self.last_t {
            Some(last) if !t.is_finite() || t < last => last,
            None if !t.is_finite() => 0.0,
            _ => t,
        };
        self.last_t = Some(t);
        t
    }

    /// Queues a message for the next frame; `t` is clamped first.
    pub fn push(&mut self, mut message: Message) {
        message.t = self.clamp_time(message.t);
        let input_ids = match &message.body {
            MessageBody::Input(input) => vec![input.id],
            _ => Vec::new(),
        };
        if let Some(last) = self.pending.last_mut()
            && coalesces(&last.message, &message)
        {
            last.message = message;
            last.input_ids.extend(input_ids);
            return;
        }
        self.pending.push(Queued { message, input_ids });
    }

    /// Everything queued since the last frame, in stream order.
    pub fn take(&mut self) -> Vec<Queued> {
        std::mem::take(&mut self.pending)
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// The time of the latest message, if any arrived.
    pub fn last_time(&self) -> Option<f64> {
        self.last_t
    }
}

/// Whether `next` replaces `previous` (07 §2.2 step 1).
fn coalesces(previous: &Message, next: &Message) -> bool {
    match (&previous.body, &next.body) {
        (MessageBody::Input(a), MessageBody::Input(b)) => match (&a.kind, &b.kind) {
            (InputKind::Pointer(a), InputKind::Pointer(b)) => {
                a.kind == PointerPhase::Move && b.kind == PointerPhase::Move && a.pointer == b.pointer
            }
            _ => false,
        },
        (MessageBody::Response(a), MessageBody::Response(b)) => {
            a.request == b.request
                && matches!(a.part, ResponsePart::Progress { .. })
                && matches!(b.part, ResponsePart::Progress { .. })
        }
        _ => false,
    }
}

#[cfg(test)]
impl Stream {
    pub(super) fn oracle_observation(&self) -> super::oracle::StreamObservation {
        super::oracle::StreamObservation {
            pending: self.pending.clone(),
            last_time: self.last_t.map(f64::to_bits),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desen_frame::{Input, KeyInput, KeyPhase, Modifiers, Point, PointerInput, PointerType, Response};

    fn pointer(t: f64, id: u64, pointer: u64, kind: PointerPhase, x: f32) -> Message {
        Message {
            t,
            body: MessageBody::Input(Input {
                id,
                kind: InputKind::Pointer(PointerInput {
                    kind,
                    pointer,
                    pointer_type: PointerType::Mouse,
                    button: None,
                    buttons: Vec::new(),
                    position: Point { x, y: 0.0 },
                    pressure: 0.0,
                    modifiers: Modifiers::default(),
                }),
            }),
        }
    }

    fn key(t: f64, id: u64) -> Message {
        Message {
            t,
            body: MessageBody::Input(Input {
                id,
                kind: InputKind::Key(KeyInput {
                    kind: KeyPhase::Down,
                    key: "a".into(),
                    physical: "a".into(),
                    text: Some("a".into()),
                    repeat: false,
                    modifiers: Modifiers::default(),
                    clipboard: None,
                }),
            }),
        }
    }

    #[test]
    fn consecutive_moves_of_one_pointer_coalesce() {
        let mut stream = Stream::new();
        stream.push(pointer(1.0, 1, 7, PointerPhase::Move, 1.0));
        stream.push(pointer(2.0, 2, 7, PointerPhase::Move, 2.0));
        stream.push(pointer(3.0, 3, 7, PointerPhase::Move, 3.0));
        let taken = stream.take();
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].input_ids, vec![1, 2, 3]);
        assert_eq!(taken[0].message, pointer(3.0, 3, 7, PointerPhase::Move, 3.0));
        assert!(stream.is_empty());
    }

    #[test]
    fn anything_between_moves_keeps_them_apart() {
        let mut stream = Stream::new();
        stream.push(pointer(1.0, 1, 7, PointerPhase::Move, 1.0));
        stream.push(key(1.5, 2));
        stream.push(pointer(2.0, 3, 7, PointerPhase::Move, 2.0));
        stream.push(pointer(2.5, 4, 8, PointerPhase::Move, 2.0));
        stream.push(pointer(3.0, 5, 8, PointerPhase::Down, 2.0));
        stream.push(pointer(3.0, 6, 8, PointerPhase::Move, 2.0));
        let ids: Vec<Vec<u64>> = stream.take().into_iter().map(|q| q.input_ids).collect();
        assert_eq!(ids, vec![vec![1], vec![2], vec![3], vec![4], vec![5], vec![6]]);
    }

    #[test]
    fn progress_parts_coalesce_per_request() {
        let progress = |t: f64, request: u64, value: f64| Message {
            t,
            body: MessageBody::Response(Response { request, part: ResponsePart::Progress { value } }),
        };
        let mut stream = Stream::new();
        stream.push(progress(1.0, 4, 0.1));
        stream.push(progress(2.0, 4, 0.5));
        stream.push(progress(3.0, 5, 0.2));
        let taken = stream.take();
        assert_eq!(taken.len(), 2);
        assert_eq!(taken[0].message, progress(2.0, 4, 0.5));
    }

    #[test]
    fn times_never_decrease() {
        let mut stream = Stream::new();
        stream.push(key(10.0, 1));
        stream.push(key(5.0, 2));
        stream.push(key(f64::NAN, 3));
        stream.push(key(12.0, 4));
        let times: Vec<f64> = stream.take().into_iter().map(|q| q.message.t).collect();
        assert_eq!(times, vec![10.0, 10.0, 10.0, 12.0]);
    }
}
