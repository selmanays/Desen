//! Incremental framing (04 §12.3). Ignored SSE fields consume no line
//! buffer. Only the next logical chunk is materialized; the remaining
//! encoded transport bytes stay encoded until the preceding Data task ends.
use super::{Failure, RESPONSE_SIZE};
use desen_frame::HttpStream;
use std::collections::VecDeque;

#[derive(Debug)]
pub(crate) enum Framed {
    Chunk(Vec<u8>),
    Error(Vec<u8>),
}

#[derive(Debug)]
struct Input {
    bytes: Vec<u8>,
    at: usize,
}

#[derive(Debug)]
enum Line {
    // Five bytes are the length of the grammar keyword `event`, not a
    // configurable line/input limit. A non-keyword is discarded immediately.
    Name { word: [u8; 5], len: usize },
    Data { skip_space: bool },
    Event { word: [u8; 5], len: usize, skip_space: bool, possible: bool },
    Ignore,
}
impl Default for Line {
    fn default() -> Self {
        Self::Name { word: [0; 5], len: 0 }
    }
}

#[derive(Debug)]
pub(crate) struct StreamBody {
    format: HttpStream,
    pending: VecDeque<Input>,
    line: Line,
    ndjson: Vec<u8>,
    ndjson_bytes: usize,
    ndjson_started: bool,
    data: Vec<u8>,
    has_data: bool,
    error_event: bool,
    after_cr: bool,
    // A UTF-8 BOM is recognized only at the very start of an SSE stream.
    bom: u8,
    ended: bool,
    done: bool,
    failed: bool,
}
impl StreamBody {
    pub(crate) fn new(format: HttpStream) -> Self {
        Self {
            format,
            pending: VecDeque::new(),
            line: Line::default(),
            ndjson: Vec::new(),
            ndjson_bytes: 0,
            ndjson_started: false,
            data: Vec::new(),
            has_data: false,
            error_event: false,
            after_cr: false,
            bom: 0,
            ended: false,
            done: false,
            failed: false,
        }
    }
    pub(crate) fn heap_bytes(&self) -> usize {
        self.pending.capacity() * std::mem::size_of::<Input>()
            + self.pending.iter().map(|input| input.bytes.capacity()).sum::<usize>()
            + self.ndjson.capacity()
            + self.data.capacity()
    }
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        if self.failed || self.ended {
            return;
        }
        // A WebSocket message is one logical chunk even when it is empty.
        if !bytes.is_empty() || self.format == HttpStream::WebSocket {
            self.pending.push_back(Input { bytes: bytes.to_vec(), at: 0 });
        }
    }
    pub(crate) fn end(&mut self) {
        self.ended = true;
    }
    pub(crate) fn complete(&self) -> bool {
        self.done
    }
    fn too_large(&mut self) -> Failure {
        self.failed = true;
        self.done = true;
        self.pending = VecDeque::new();
        self.ndjson = Vec::new();
        self.data = Vec::new();
        Failure::engine("network", "R7303", format!("The stream chunk is larger than {RESPONSE_SIZE} bytes."))
    }
    /// At most one framed chunk is returned. Call again only after its
    /// native Data task has settled, so decoded payloads cannot batch up.
    pub(crate) fn next(&mut self) -> Option<Result<Framed, Failure>> {
        if self.failed || self.done {
            return None;
        }
        while let Some(mut input) = self.pending.pop_front() {
            if self.format == HttpStream::WebSocket {
                return Some(if input.bytes.len() > RESPONSE_SIZE {
                    Err(self.too_large())
                } else {
                    Ok(Framed::Chunk(input.bytes))
                });
            }
            while input.at < input.bytes.len() {
                let byte = input.bytes[input.at];
                input.at += 1;
                if let Some(frame) = self.byte(byte) {
                    if !self.failed && input.at < input.bytes.len() {
                        self.pending.push_front(input);
                    }
                    return Some(frame);
                }
            }
        }
        if self.ended {
            self.done = true;
            if self.format == HttpStream::Ndjson && self.ndjson_started {
                self.ndjson_started = false;
                return Some(Ok(Framed::Chunk(std::mem::take(&mut self.ndjson))));
            }
            // Incomplete SSE events are discarded, just as EventSource does.
            self.data = Vec::new();
            self.ndjson = Vec::new();
        }
        None
    }
    fn byte(&mut self, byte: u8) -> Option<Result<Framed, Failure>> {
        if self.format == HttpStream::Sse && self.bom < 3 {
            const BOM: [u8; 3] = [0xef, 0xbb, 0xbf];
            if byte == BOM[usize::from(self.bom)] {
                self.bom += 1;
                return None;
            }
            if self.bom != 0 {
                self.line = Line::Ignore;
            }
            self.bom = 3;
        }
        if self.after_cr {
            self.after_cr = false;
            if byte == b'\n' {
                return None;
            }
        }
        if byte == b'\r' || byte == b'\n' {
            self.after_cr = byte == b'\r';
            return self.line_end();
        }
        if self.format == HttpStream::Ndjson {
            self.ndjson_bytes = self.ndjson_bytes.saturating_add(1);
            if !self.ndjson_started && matches!(byte, b' ' | b'\t') {
                return None;
            }
            self.ndjson_started = true;
            if self.ndjson_bytes > RESPONSE_SIZE {
                return Some(Err(self.too_large()));
            }
            self.ndjson.push(byte);
            return None;
        }
        let line = std::mem::replace(&mut self.line, Line::Ignore);
        self.line = match line {
            Line::Name { word, len } if byte == b':' => match &word[..len] {
                b"data" => {
                    if let Err(failure) = self.start_data() {
                        return Some(Err(failure));
                    }
                    Line::Data { skip_space: true }
                }
                b"event" => Line::Event { word: [0; 5], len: 0, skip_space: true, possible: true },
                _ => Line::Ignore,
            },
            Line::Name { mut word, mut len } => {
                if len == word.len() {
                    Line::Ignore
                } else {
                    word[len] = byte;
                    len += 1;
                    if b"data".starts_with(&word[..len]) || b"event".starts_with(&word[..len]) {
                        Line::Name { word, len }
                    } else {
                        Line::Ignore
                    }
                }
            }
            Line::Data { skip_space } => {
                if !(skip_space && byte == b' ') {
                    if self.data.len() == RESPONSE_SIZE {
                        return Some(Err(self.too_large()));
                    }
                    self.data.push(byte);
                }
                Line::Data { skip_space: false }
            }
            Line::Event { mut word, mut len, skip_space, mut possible } => {
                if !(skip_space && byte == b' ') {
                    if len < word.len() {
                        word[len] = byte;
                        len += 1;
                    } else {
                        possible = false;
                    }
                }
                Line::Event { word, len, skip_space: false, possible }
            }
            Line::Ignore => Line::Ignore,
        };
        None
    }
    fn start_data(&mut self) -> Result<(), Failure> {
        if self.has_data {
            if self.data.len() == RESPONSE_SIZE {
                return Err(self.too_large());
            }
            self.data.push(b'\n');
        }
        self.has_data = true;
        Ok(())
    }
    fn line_end(&mut self) -> Option<Result<Framed, Failure>> {
        if self.format == HttpStream::Ndjson {
            self.ndjson_bytes = 0;
            if std::mem::take(&mut self.ndjson_started) {
                return Some(Ok(Framed::Chunk(std::mem::take(&mut self.ndjson))));
            }
            return None;
        }
        let line = std::mem::take(&mut self.line);
        match line {
            Line::Name { len: 0, .. } => {
                let data = std::mem::take(&mut self.data);
                let has_data = std::mem::take(&mut self.has_data);
                let error = std::mem::take(&mut self.error_event);
                has_data.then_some(Ok(if error { Framed::Error(data) } else { Framed::Chunk(data) }))
            }
            Line::Name { word, len } if &word[..len] == b"data" => self.start_data().err().map(Err),
            Line::Name { word, len } if &word[..len] == b"event" => {
                self.error_event = false;
                None
            }
            Line::Event { word, len, possible, .. } => {
                self.error_event = possible && &word[..len] == b"error";
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
impl StreamBody {
    pub(crate) fn oracle_snapshot(&self) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::*;
        let line = match &self.line {
            Line::Name { word, len } => record([
                ("kind", text("name")),
                ("word", OracleValue::Bytes(word.to_vec())),
                ("length", uint(*len as u64)),
            ]),
            Line::Data { skip_space } => {
                record([("kind", text("data")), ("skip_space", boolean(*skip_space))])
            }
            Line::Event { word, len, skip_space, possible } => record([
                ("kind", text("event")),
                ("word", OracleValue::Bytes(word.to_vec())),
                ("length", uint(*len as u64)),
                ("skip_space", boolean(*skip_space)),
                ("possible", boolean(*possible)),
            ]),
            Line::Ignore => text("ignore"),
        };
        record([
            (
                "format",
                text(match self.format {
                    HttpStream::Sse => "sse",
                    HttpStream::Ndjson => "ndjson",
                    HttpStream::WebSocket => "websocket",
                }),
            ),
            (
                "pending",
                sequence(self.pending.iter().map(|i| {
                    record([("bytes", OracleValue::Bytes(i.bytes.clone())), ("at", uint(i.at as u64))])
                })),
            ),
            ("line", line),
            ("ndjson", OracleValue::Bytes(self.ndjson.clone())),
            ("ndjson_bytes", uint(self.ndjson_bytes as u64)),
            ("ndjson_started", boolean(self.ndjson_started)),
            ("data", OracleValue::Bytes(self.data.clone())),
            ("has_data", boolean(self.has_data)),
            ("error_event", boolean(self.error_event)),
            ("after_cr", boolean(self.after_cr)),
            ("bom", uint(u64::from(self.bom))),
            ("ended", boolean(self.ended)),
            ("done", boolean(self.done)),
            ("failed", boolean(self.failed)),
        ])
    }
}
