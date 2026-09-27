//! Note attachment (spec 01 §3.2).
//!
//! The parser drives the collector as it reads: before each logical line it
//! calls `flush` with that line's position, which places every standalone
//! comment above it; each construct takes its `before` comments when it
//! starts and its end-of-line comment when its head line ends. A construct
//! that can own a body is an open frame from its head line until its body
//! ends; comments that the next line leaves inside a frame go to its `end`.

use std::collections::BTreeMap;

use super::lexer::Comment;

struct Frame {
    body_col: u32,
    end: Vec<String>,
}

pub(crate) struct Notes {
    /// Standalone comments in source order.
    standalone: Vec<Comment>,
    next: usize,
    eol: BTreeMap<u32, String>,
    blank_lines: Vec<u32>,
    frames: Vec<Frame>,
    before: Vec<String>,
    head: Vec<String>,
    /// `package.dsn` has no file head (01 §3.2).
    has_head: bool,
    started: bool,
}

impl Notes {
    pub fn new(comments: Vec<Comment>, blank_lines: Vec<u32>, has_head: bool) -> Self {
        let mut standalone = Vec::new();
        let mut eol = BTreeMap::new();
        for comment in comments {
            if comment.standalone {
                standalone.push(comment);
            } else {
                eol.insert(comment.line, comment.text);
            }
        }
        Notes {
            standalone,
            next: 0,
            eol,
            blank_lines,
            frames: vec![Frame { body_col: 0, end: Vec::new() }],
            before: Vec::new(),
            head: Vec::new(),
            has_head,
            started: false,
        }
    }

    /// Places the standalone comments above the next code line, which starts
    /// at `line` and 0-based column `col`; `None` at the end of the file.
    pub fn flush(&mut self, next: Option<(u32, u32)>) {
        if !self.started {
            self.started = true;
            if self.has_head
                && let Some((first_line, _)) = next
                && let Some(&blank) = self.blank_lines.iter().rev().find(|&&b| b < first_line)
            {
                while let Some(comment) = self.standalone.get(self.next).filter(|c| c.line < blank) {
                    self.head.push(comment.text.clone());
                    self.next += 1;
                }
            }
        }
        while let Some(comment) = self.standalone.get(self.next) {
            if let Some((line, _)) = next
                && comment.line >= line
            {
                break;
            }
            let text = comment.text.clone();
            let col = comment.col;
            self.next += 1;
            let frame = self.frames.iter().rposition(|f| f.body_col <= col).unwrap_or(0);
            let body_col = self.frames.get(frame).map_or(0, |f| f.body_col);
            match next {
                Some((_, next_col)) if next_col >= body_col => self.before.push(text),
                _ => {
                    if let Some(f) = self.frames.get_mut(frame) {
                        f.end.push(text);
                    }
                }
            }
        }
    }

    /// The comments above the construct that starts now.
    pub fn take_before(&mut self) -> Vec<String> {
        std::mem::take(&mut self.before)
    }

    /// The end-of-line comment of a head line ending on `line`.
    pub fn take_after(&mut self, line: u32) -> Option<String> {
        self.eol.remove(&line)
    }

    /// Opens a construct at 0-based column `col` that can own a body.
    pub fn open(&mut self, col: u32) {
        self.frames.push(Frame { body_col: col + 2, end: Vec::new() });
    }

    /// Closes the innermost construct and returns its `end` comments.
    pub fn close(&mut self) -> Vec<String> {
        if self.frames.len() > 1 { self.frames.pop().map(|f| f.end).unwrap_or_default() } else { Vec::new() }
    }

    pub fn head(&mut self) -> Vec<String> {
        std::mem::take(&mut self.head)
    }

    /// The file's tail: the `end` of the file itself.
    pub fn tail(&mut self) -> Vec<String> {
        self.frames.first_mut().map(|f| std::mem::take(&mut f.end)).unwrap_or_default()
    }
}
