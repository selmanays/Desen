//! Unicode16 UAX9 resolution over logical scalar values. No font or platform.
//! TX8 supplies the base level (HL1); line breaking applies L1/L2 afterwards.
use std::mem::size_of;
use std::ops::Range;

mod data {
    include!("bidi_tables.rs");
}

#[allow(clippy::upper_case_acronyms)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Class {
    L,
    R,
    EN,
    ES,
    ET,
    AN,
    CS,
    B,
    S,
    WS,
    ON,
    LRE,
    LRO,
    AL,
    RLE,
    RLO,
    PDF,
    NSM,
    BN,
    FSI,
    LRI,
    RLI,
    PDI,
}
use Class::*;

impl Class {
    fn from(value: u8) -> Self {
        match value {
            0 => L,
            1 => R,
            2 => EN,
            3 => ES,
            4 => ET,
            5 => AN,
            6 => CS,
            7 => B,
            8 => S,
            9 => WS,
            10 => ON,
            11 => LRE,
            12 => LRO,
            13 => AL,
            14 => RLE,
            15 => RLO,
            16 => PDF,
            17 => NSM,
            18 => BN,
            19 => FSI,
            20 => LRI,
            21 => RLI,
            22 => PDI,
            _ => unreachable!("checked Unicode16 class table"),
        }
    }
    fn isolate(self) -> bool {
        matches!(self, FSI | LRI | RLI)
    }
    fn removed(self) -> bool {
        matches!(self, RLE | LRE | RLO | LRO | PDF | BN)
    }
    fn neutral(self) -> bool {
        matches!(self, B | S | WS | ON | FSI | LRI | RLI | PDI)
    }
    fn strong(self) -> Option<Self> {
        match self {
            L => Some(L),
            R | EN | AN => Some(R),
            _ => None,
        }
    }
    fn resettable(self) -> bool {
        self.removed() || self.isolate() || matches!(self, PDI | WS)
    }
}

pub(crate) fn class(ch: char) -> Class {
    let cp = u32::from(ch);
    let at = data::CLASSES.partition_point(|range| range.0 <= cp) - 1;
    let entry = data::CLASSES[at];
    debug_assert!(cp <= entry.1);
    Class::from(entry.2)
}

pub(crate) fn is_control(ch: char) -> bool {
    let cp = u32::from(ch);
    let at = data::CONTROLS.partition_point(|range| range.0 <= cp);
    at > 0 && cp <= data::CONTROLS[at - 1].1
}

pub(crate) fn mirror(ch: char) -> char {
    data::MIRRORS
        .binary_search_by_key(&u32::from(ch), |row| row.0)
        .ok()
        .and_then(|index| char::from_u32(data::MIRRORS[index].1))
        .unwrap_or(ch)
}

pub(crate) fn needs_mirror_glyph(ch: char) -> bool {
    let cp = u32::from(ch);
    let at = data::MIRRORED.partition_point(|range| range.0 <= cp);
    at > 0 && cp <= data::MIRRORED[at - 1].1 && mirror(ch) == ch
}

fn bracket(ch: char) -> Option<(u32, u32, u8)> {
    let index = data::BRACKETS.binary_search_by_key(&u32::from(ch), |row| row.0).ok()?;
    let row = data::BRACKETS[index];
    Some((row.1, row.2, row.3))
}

fn direction(level: u8) -> Class {
    if level & 1 == 0 { L } else { R }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Bidi {
    pub(crate) starts: Vec<usize>,
    pub(crate) ends: Vec<usize>,
    pub(crate) classes: Vec<Class>,
    pub(crate) levels: Vec<u8>,
    base: u8,
}

impl Bidi {
    pub(crate) fn new(text: &str, rtl: bool) -> Self {
        let mut starts = Vec::new();
        let mut ends = Vec::new();
        let mut classes = Vec::new();
        let mut chars = Vec::new();
        for (at, ch) in text.char_indices() {
            starts.push(at);
            ends.push(at + ch.len_utf8());
            classes.push(class(ch));
            chars.push(ch);
        }
        let base = u8::from(rtl);
        let mut levels = vec![base; chars.len()];
        let mut start = 0;
        while start < chars.len() {
            let end = classes[start..].iter().position(|c| *c == B).map_or(chars.len(), |n| start + n + 1);
            resolve(&chars[start..end], &classes[start..end], base, &mut levels[start..end]);
            start = end;
        }
        Self { starts, ends, classes, levels, base }
    }

    pub(crate) fn bytes(&self) -> usize {
        (self.starts.capacity() + self.ends.capacity()) * size_of::<usize>()
            + self.classes.capacity() * size_of::<Class>()
            + self.levels.capacity()
    }

    pub(crate) fn level_at(&self, byte: usize) -> u8 {
        let at = self.starts.partition_point(|start| *start <= byte).saturating_sub(1);
        self.levels.get(at).copied().unwrap_or(self.base)
    }

    pub(crate) fn removed_at(&self, byte: usize) -> bool {
        let at = self.starts.partition_point(|start| *start <= byte).saturating_sub(1);
        self.classes.get(at).is_some_and(|class| class.removed())
    }

    /// Secure entry shaped one neutral bullet per original grapheme. Restore
    /// its source intervals without ever classifying the secret characters.
    pub(crate) fn remap_bullets(&mut self, original: &[(usize, usize)]) {
        debug_assert_eq!(self.starts.len(), original.len());
        for ((start, end), &(a, b)) in self.starts.iter_mut().zip(&mut self.ends).zip(original) {
            *start = a;
            *end = b;
        }
    }

    /// L1 for a physical line, leaving paragraph resolution shared/cached.
    pub(crate) fn line_levels(&self, bytes: Range<usize>) -> (usize, Vec<u8>) {
        let start = self.starts.partition_point(|at| *at < bytes.start);
        let end = self.starts.partition_point(|at| *at < bytes.end);
        let mut levels = self.levels[start..end].to_vec();
        reset(&self.classes[start..end], self.base, &mut levels);
        (start, levels)
    }
}

#[derive(Clone, Copy)]
struct Status {
    level: u8,
    override_type: Option<Class>,
    isolate: bool,
}

fn resolve(chars: &[char], original: &[Class], base: u8, levels: &mut [u8]) {
    let n = chars.len();
    let mut matching = vec![None; n];
    let mut isolates = Vec::new();
    for (i, &class) in original.iter().enumerate() {
        if class.isolate() {
            isolates.push(i);
        } else if class == PDI
            && let Some(open) = isolates.pop()
        {
            matching[open] = Some(i);
            matching[i] = Some(open);
        }
    }
    // First strong within each isolation context, not within nested isolates.
    let mut first_strong = vec![None; n + 1];
    for i in (0..n).rev() {
        first_strong[i] = match original[i] {
            L => Some(L),
            R | AL => Some(R),
            PDI | B => None,
            c if c.isolate() => matching[i].and_then(|end| first_strong[end + 1]),
            _ => first_strong[i + 1],
        };
    }
    let mut types = original.to_vec();
    let mut stack = vec![Status { level: base, override_type: None, isolate: false }];
    let (mut overflow_isolate, mut overflow_embedding, mut valid_isolate) = (0usize, 0usize, 0usize);
    for i in 0..n {
        let status = stack[stack.len() - 1];
        levels[i] = status.level;
        let own = original[i];
        if matches!(own, RLE | LRE | RLO | LRO) || own.isolate() {
            if own.isolate() {
                types[i] = status.override_type.unwrap_or(own);
            }
            let right = matches!(own, RLE | RLO | RLI) || own == FSI && first_strong[i + 1] == Some(R);
            let next = if right { (status.level + 1) | 1 } else { (status.level + 2) & !1 };
            if next <= 125 && overflow_isolate == 0 && overflow_embedding == 0 {
                let override_type = match own {
                    RLO => Some(R),
                    LRO => Some(L),
                    _ => None,
                };
                stack.push(Status { level: next, override_type, isolate: own.isolate() });
                if own.isolate() {
                    valid_isolate += 1;
                }
            } else if own.isolate() {
                overflow_isolate += 1;
            } else if overflow_isolate == 0 {
                overflow_embedding += 1;
            }
        } else if own == PDI {
            if overflow_isolate > 0 {
                overflow_isolate -= 1;
            } else if valid_isolate > 0 {
                overflow_embedding = 0;
                while stack.last().is_some_and(|entry| !entry.isolate) {
                    stack.pop();
                }
                stack.pop();
                valid_isolate -= 1;
            }
            let current = stack[stack.len() - 1];
            levels[i] = current.level;
            types[i] = current.override_type.unwrap_or(PDI);
        } else if own == PDF {
            if overflow_isolate == 0 {
                if overflow_embedding > 0 {
                    overflow_embedding -= 1;
                } else if stack.len() > 1 && !status.isolate {
                    stack.pop();
                }
            }
        } else if own == B {
            levels[i] = base;
        } else if own != BN {
            types[i] = status.override_type.unwrap_or(own);
        }
    }
    let active: Vec<usize> = (0..n).filter(|&i| !original[i].removed()).collect();
    let mut runs: Vec<Vec<usize>> = Vec::new();
    let mut run_of = vec![usize::MAX; n];
    for &i in &active {
        if runs.last().and_then(|run| run.last()).is_none_or(|&last| levels[last] != levels[i]) {
            runs.push(Vec::new());
        }
        let run = runs.len() - 1;
        run_of[i] = run;
        runs[run].push(i);
    }
    let mut next_run = vec![None; runs.len()];
    let mut incoming = vec![false; runs.len()];
    for (index, run) in runs.iter().enumerate() {
        let last = run[run.len() - 1];
        if original[last].isolate()
            && let Some(end) = matching[last]
        {
            let next = run_of[end];
            if next != index && next != usize::MAX {
                next_run[index] = Some(next);
                incoming[next] = true;
            }
        }
    }
    // X10 boundaries use explicit levels, even after another sequence has
    // received its implicit increments (I1/I2).
    let explicit_levels = levels.to_vec();
    for (start, &has_incoming) in incoming.iter().enumerate() {
        if has_incoming {
            continue;
        }
        let mut sequence = Vec::new();
        let mut run = Some(start);
        while let Some(index) = run {
            sequence.extend_from_slice(&runs[index]);
            run = next_run[index];
        }
        let first = sequence[0];
        let last = sequence[sequence.len() - 1];
        let prev = active.partition_point(|&index| index < first);
        let before = prev.checked_sub(1).map_or(base, |i| explicit_levels[active[i]]);
        let after = if original[last].isolate() && matching[last].is_none() {
            base
        } else {
            active.get(active.partition_point(|&index| index <= last)).map_or(base, |&i| explicit_levels[i])
        };
        let sos = direction(explicit_levels[first].max(before));
        let eos = direction(explicit_levels[last].max(after));
        implicit(chars, original, &sequence, levels, &mut types, sos, eos);
    }
    reset(original, base, levels);
}

fn implicit(
    chars: &[char],
    original: &[Class],
    sequence: &[usize],
    levels: &mut [u8],
    types: &mut [Class],
    sos: Class,
    eos: Class,
) {
    let mut prev = sos;
    for &i in sequence {
        if types[i] == NSM {
            types[i] = if prev.isolate() || prev == PDI { ON } else { prev };
        }
        prev = types[i];
    }
    let mut strong = sos;
    for &i in sequence {
        if types[i] == EN && strong == AL {
            types[i] = AN;
        }
        if matches!(types[i], L | R | AL) {
            strong = types[i];
        }
    }
    for &i in sequence {
        if types[i] == AL {
            types[i] = R;
        }
    }
    for at in 1..sequence.len().saturating_sub(1) {
        let i = sequence[at];
        let left = types[sequence[at - 1]];
        let right = types[sequence[at + 1]];
        if left == EN && right == EN && matches!(types[i], ES | CS) {
            types[i] = EN;
        } else if left == AN && right == AN && types[i] == CS {
            types[i] = AN;
        }
    }
    let mut at = 0;
    while at < sequence.len() {
        if types[sequence[at]] != ET {
            at += 1;
            continue;
        }
        let start = at;
        while at < sequence.len() && types[sequence[at]] == ET {
            at += 1;
        }
        if start > 0 && types[sequence[start - 1]] == EN || at < sequence.len() && types[sequence[at]] == EN {
            for &i in &sequence[start..at] {
                types[i] = EN;
            }
        }
    }
    for &i in sequence {
        if matches!(types[i], ES | ET | CS) {
            types[i] = ON;
        }
    }
    let mut strong = sos;
    for &i in sequence {
        if types[i] == EN && strong == L {
            types[i] = L;
        }
        if matches!(types[i], L | R) {
            strong = types[i];
        }
    }
    let mut stack: Vec<(usize, u32)> = Vec::new();
    let mut pairs = Vec::new();
    for (at, &i) in sequence.iter().enumerate() {
        if types[i] != ON {
            continue;
        }
        let Some((canonical, mate, kind)) = bracket(chars[i]) else { continue };
        if kind == 1 {
            if stack.len() == 63 {
                pairs.clear();
                break;
            } // BD16 requires an empty result on overflow.
            stack.push((at, mate));
        } else if kind == 2
            && let Some(open) = stack.iter().rposition(|(_, expected)| *expected == canonical)
        {
            pairs.push((stack[open].0, at));
            stack.truncate(open);
        }
    }
    pairs.sort_unstable();
    for (open, close) in pairs {
        let embed = direction(levels[sequence[open]]);
        let opposite = if embed == L { R } else { L };
        let enclosed = &sequence[open + 1..close];
        let resolved = if enclosed.iter().any(|&i| types[i].strong() == Some(embed)) {
            Some(embed)
        } else if enclosed.iter().any(|&i| types[i].strong() == Some(opposite)) {
            let before = sequence[..open].iter().rev().find_map(|&i| types[i].strong()).unwrap_or(sos);
            Some(if before == opposite { opposite } else { embed })
        } else {
            None
        };
        if let Some(resolved) = resolved {
            for at in [open, close] {
                types[sequence[at]] = resolved;
                for &i in &sequence[at + 1..] {
                    if original[i] != NSM {
                        break;
                    }
                    types[i] = resolved;
                }
            }
        }
    }
    let mut at = 0;
    while at < sequence.len() {
        if !types[sequence[at]].neutral() {
            at += 1;
            continue;
        }
        let start = at;
        while at < sequence.len() && types[sequence[at]].neutral() {
            at += 1;
        }
        let before = if start == 0 { sos } else { types[sequence[start - 1]].strong().unwrap_or(sos) };
        let after = if at == sequence.len() { eos } else { types[sequence[at]].strong().unwrap_or(eos) };
        for &i in &sequence[start..at] {
            types[i] = if before == after { before } else { direction(levels[i]) };
        }
    }
    for &i in sequence {
        if levels[i] & 1 == 0 {
            if types[i] == R {
                levels[i] += 1;
            } else if matches!(types[i], EN | AN) {
                levels[i] += 2;
            }
        } else if matches!(types[i], L | EN | AN) {
            levels[i] += 1;
        }
    }
}

fn reset(original: &[Class], base: u8, levels: &mut [u8]) {
    for (i, &class) in original.iter().enumerate() {
        if matches!(class, B | S) {
            levels[i] = base;
            let mut at = i;
            while at > 0 && original[at - 1].resettable() {
                at -= 1;
                levels[at] = base;
            }
        }
    }
    let mut at = original.len();
    while at > 0 && original[at - 1].resettable() {
        at -= 1;
        levels[at] = base;
    }
}

/// L2 over scalar or whole-grapheme cells; caller omits X9 cells and keeps
/// isolate formatting cells until after ordering (they have zero advance).
pub(crate) fn reorder(levels: &[u8]) -> Vec<usize> {
    let mut order: Vec<_> = (0..levels.len()).collect();
    let Some(minimum) = levels.iter().copied().filter(|level| level & 1 != 0).min() else { return order };
    let maximum = levels.iter().copied().max().unwrap_or(minimum);
    for level in (minimum..=maximum).rev() {
        let mut at = 0;
        while at < order.len() {
            if levels[order[at]] < level {
                at += 1;
                continue;
            }
            let start = at;
            while at < order.len() && levels[order[at]] >= level {
                at += 1;
            }
            order[start..at].reverse();
        }
    }
    order
}
