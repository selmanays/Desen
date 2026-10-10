//! Inline tokenization followed by delimiter matching. Token indices stay
//! stable while markup is removed, so nested runs use the final text.

use std::collections::BTreeMap;

use super::{References, entities, folding, record};
use crate::eval::env::EvalResult;
use crate::eval::limits;
use crate::eval::text::Aligned;
use crate::unicode::{general_category, simple_case_fold};
use crate::value::Value;

struct Token {
    text: String,
    delimiter: Option<Delimiter>,
}

#[derive(Clone, Copy)]
struct Delimiter {
    marker: char,
    original: usize,
    remaining: usize,
    open: bool,
    close: bool,
}

struct Run {
    start: usize,
    end: usize,
    kind: &'static str,
    link: Option<String>,
}

struct Bracket {
    token: usize,
    source: usize,
    image: bool,
    active: bool,
}

struct Inlines {
    tokens: Vec<Token>,
    runs: Vec<Run>,
    brackets: Vec<Bracket>,
    delimiters: Vec<usize>,
    links: Vec<(usize, usize)>,
}

struct EmailMatch {
    start: usize,
    at: usize,
    end: usize,
}

struct HtmlIndex(BTreeMap<&'static str, Vec<usize>>);

impl HtmlIndex {
    fn new(source: &str) -> Self {
        Self(
            ["-->", "?>", "]]>", ">", "'", "\""]
                .into_iter()
                .map(|marker| (marker, source.match_indices(marker).map(|(offset, _)| offset).collect()))
                .collect(),
        )
    }
}

fn email_matches(source: &str) -> Vec<EmailMatch> {
    let bytes = source.as_bytes();
    let mut matches = Vec::new();
    for (at, byte) in bytes.iter().enumerate() {
        if *byte != b'@' {
            continue;
        }
        let mut start = at;
        while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || b".-_+".contains(&bytes[start - 1])) {
            start -= 1;
        }
        let length = bytes[at + 1..]
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || b".-_".contains(byte))
            .count();
        let domain = source[at + 1..at + 1 + length].trim_end_matches('.');
        if start < at
            && domain.contains('.')
            && !domain.ends_with(['-', '_'])
            && domain.split('.').all(|label| !label.is_empty())
        {
            matches.push(EmailMatch { start, at, end: at + 1 + domain.len() });
        }
    }
    matches
}

fn unmatched_parentheses(source: &str) -> Vec<usize> {
    let mut stack = Vec::new();
    let mut escaped = false;
    for (offset, ch) in source.char_indices() {
        if !escaped {
            match ch {
                '(' => stack.push(offset),
                ')' => {
                    stack.pop();
                }
                _ => {}
            }
        }
        escaped = ch == '\\' && !escaped;
    }
    stack
}

pub(super) fn parse(source: &str, references: &References) -> EvalResult<(Value, Value)> {
    let links = {
        let mut grouping = Inlines::new();
        grouping.read(source, references, None)?;
        grouping.links.sort_unstable();
        let mut links: Vec<(usize, usize)> = Vec::new();
        for (start, end) in grouping.links {
            if let Some(previous) = links.last_mut()
                && start <= previous.1
            {
                previous.1 = previous.1.max(end);
            } else {
                links.push((start, end));
            }
        }
        links
    };
    let mut parser = Inlines::new();
    parser.read(source, references, Some(&links))?;
    parser.emphasis(0);
    let mut text = String::with_capacity(source.len());
    let mut offsets = Vec::with_capacity(parser.tokens.len() + 1);
    for token in &parser.tokens {
        offsets.push(text.len());
        if let Some(delimiter) = token.delimiter {
            text.extend(std::iter::repeat_n(delimiter.marker, delimiter.remaining));
        } else {
            text.push_str(&token.text);
        }
    }
    offsets.push(text.len());
    let aligned = Aligned::new(&text);
    let mut runs = Vec::new();
    for (order, run) in parser.runs.into_iter().enumerate() {
        let start = aligned.index_of_offset(offsets[run.start]);
        let end = aligned.index_of_offset(offsets[run.end]);
        if start < end {
            runs.push((start, end, run, order));
        }
    }
    runs.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.start.cmp(&b.2.start))
            .then_with(|| b.2.end.cmp(&a.2.end))
            .then_with(|| b.3.cmp(&a.3))
    });
    let runs = limits::list(
        runs.into_iter()
            .map(|(start, end, run, _)| {
                record(vec![
                    ("start", Value::Number(start as f64)),
                    ("end", Value::Number(end as f64)),
                    ("kind", Value::symbol(run.kind)),
                    ("link", run.link.as_ref().map_or(Value::None, |link| Value::text(link))),
                ])
            })
            .collect(),
    )?;
    Ok((limits::text(&text)?, runs))
}

impl Inlines {
    fn new() -> Self {
        Self {
            tokens: Vec::new(),
            runs: Vec::new(),
            brackets: Vec::new(),
            delimiters: Vec::new(),
            links: Vec::new(),
        }
    }

    fn token(&mut self, text: String) {
        self.tokens.push(Token { text, delimiter: None });
    }

    fn styled(&mut self, text: String, kind: &'static str, link: Option<String>) {
        let start = self.tokens.len();
        self.token(text);
        self.runs.push(Run { start, end: start + 1, kind, link });
    }

    fn deactivate_links(&mut self) {
        for bracket in &mut self.brackets {
            if !bracket.image {
                bracket.active = false;
            }
        }
    }

    fn read(
        &mut self,
        source: &str,
        references: &References,
        links: Option<&[(usize, usize)]>,
    ) -> EvalResult<()> {
        let emails = email_matches(source);
        let html = HtmlIndex::new(source);
        let unmatched = unmatched_parentheses(source);
        let mut backticks: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut i = 0;
        while i < source.len() {
            if source.as_bytes()[i] == b'`' {
                let length = source.as_bytes()[i..].iter().take_while(|byte| **byte == b'`').count();
                backticks.entry(length).or_default().push(i);
                i += length;
            } else {
                i += 1;
            }
        }
        i = 0;
        while i < source.len() {
            let rest = &source[i..];
            let Some(ch) = rest.chars().next() else { break };
            match ch {
                '\\' => {
                    if let Some(next) = rest.get(1..).and_then(|rest| rest.chars().next())
                        && (next.is_ascii_punctuation() || next == '\n')
                    {
                        self.token(next.to_string());
                        i += 1 + next.len_utf8();
                        continue;
                    }
                    self.token(ch.to_string());
                    i += 1;
                }
                '&' => {
                    if let Some((text, length)) = entity(rest) {
                        self.token(text);
                        i += length;
                    } else {
                        self.token(ch.to_string());
                        i += 1;
                    }
                }
                '`' => {
                    let length = rest.bytes().take_while(|byte| *byte == b'`').count();
                    let close = backticks.get(&length).and_then(|positions| {
                        positions.get(positions.partition_point(|position| *position <= i)).copied()
                    });
                    if let Some(close) = close {
                        let content = source[i + length..close].replace('\n', " ");
                        let content = if content.starts_with(' ')
                            && content.ends_with(' ')
                            && content.bytes().any(|byte| byte != b' ')
                        {
                            content.get(1..content.len() - 1).unwrap_or_default().to_string()
                        } else {
                            content
                        };
                        self.styled(content, "code", None);
                        i = close + length;
                    } else {
                        self.token("`".repeat(length));
                        i += length;
                    }
                }
                '*' | '_' | '~' => {
                    let length = rest.chars().take_while(|other| *other == ch).count();
                    let previous = source.get(..i).and_then(|before| before.chars().next_back());
                    let next = source.get(i + length..).and_then(|after| after.chars().next());
                    let (open, close) = flanking(ch, previous, next);
                    let delimiter = (ch != '~' || length <= 2).then_some(Delimiter {
                        marker: ch,
                        original: length,
                        remaining: length,
                        open,
                        close,
                    });
                    if delimiter.is_some() {
                        self.delimiters.push(self.tokens.len());
                    }
                    self.tokens.push(Token { text: ch.to_string().repeat(length), delimiter });
                    i += length;
                }
                '[' | '!' if ch == '[' || rest.starts_with("![") => {
                    let image = ch == '!';
                    let length = if image { 2 } else { 1 };
                    self.brackets.push(Bracket {
                        token: self.tokens.len(),
                        source: i + length,
                        image,
                        active: true,
                    });
                    self.token(rest[..length].to_string());
                    i += length;
                }
                ']' => {
                    let bracket = self.brackets.pop();
                    let target = bracket.as_ref().filter(|bracket| bracket.active).and_then(|bracket| {
                        if let Some((target, length)) = inline_link(&source[i + 1..], &unmatched, i + 1) {
                            return Some((target, length));
                        }
                        let label = source.get(bracket.source..i)?;
                        let after = &source[i + 1..];
                        if let Some(after) = after.strip_prefix('[') {
                            let end = reference_label_end(after)?;
                            let explicit = &after[..end];
                            let name = normalize_label(if explicit.is_empty() { label } else { explicit })?;
                            references.get(&name).map(|target| (target.clone(), end + 2))
                        } else {
                            let name = normalize_label(label)?;
                            references.get(&name).map(|target| (target.clone(), 0))
                        }
                    });
                    if let (Some(bracket), Some((target, length))) = (bracket, target) {
                        self.links.push((bracket.source - if bracket.image { 2 } else { 1 }, i + 1 + length));
                        self.emphasis(bracket.token + 1);
                        self.tokens[bracket.token].text.clear();
                        if safe_link(&target) {
                            self.runs.push(Run {
                                start: bracket.token + 1,
                                end: self.tokens.len(),
                                kind: "link",
                                link: Some(target),
                            });
                        }
                        if !bracket.image {
                            self.deactivate_links();
                        }
                        i += 1 + length;
                    } else {
                        self.token(ch.to_string());
                        i += 1;
                    }
                }
                '<' => {
                    if let Some((text, target, length)) = autolink(rest) {
                        self.deactivate_links();
                        if safe_link(&target) {
                            self.styled(text, "link", Some(target));
                        } else {
                            self.token(text);
                        }
                        i += length;
                    } else if let Some(length) = html_tag_inner(rest, Some((&html, i))) {
                        self.token(rest[..length].to_string());
                        i += length;
                    } else {
                        self.token(ch.to_string());
                        i += 1;
                    }
                }
                '\n' => {
                    let mut spaces = 0;
                    if let Some(previous) = self.tokens.last_mut() {
                        spaces = previous.text.bytes().rev().take_while(|byte| *byte == b' ').count();
                        previous.text.truncate(previous.text.len() - spaces);
                    }
                    self.token(if spaces >= 2 { "\n" } else { " " }.to_string());
                    i += 1;
                    while source.as_bytes().get(i).is_some_and(|byte| matches!(byte, b' ' | b'\t')) {
                        i += 1;
                    }
                }
                _ => {
                    let next = links.and_then(|links| links.get(links.partition_point(|&(_, end)| end <= i)));
                    let unprotected = links.is_some() && next.is_none_or(|&(start, _)| i < start);
                    let boundary = next.map_or(source.len(), |&(start, _)| start);
                    if let Some((text, target, length)) =
                        unprotected.then(|| extended_autolink(&source[..boundary], i, &emails)).flatten()
                    {
                        if safe_link(&target) {
                            self.styled(text, "link", Some(target));
                        } else {
                            self.token(text);
                        }
                        i += length;
                        continue;
                    }
                    let length = rest
                        .char_indices()
                        .skip(1)
                        .find_map(|(offset, next)| {
                            (matches!(
                                next,
                                '\\' | '&' | '`' | '*' | '_' | '~' | '[' | ']' | '<' | '\n' | '!'
                            ) || (next.is_ascii_alphanumeric()
                                && rest
                                    .get(..offset)
                                    .and_then(|before| before.chars().next_back())
                                    .is_some_and(|before| !before.is_ascii_alphanumeric())))
                            .then_some(offset)
                        })
                        .unwrap_or(rest.len());
                    self.token(rest[..length].to_string());
                    i += length;
                }
            }
        }
        Ok(())
    }

    fn emphasis(&mut self, bottom: usize) {
        let mut stack: Vec<usize> = Vec::new();
        let mut lower = [[bottom; 6]; 3];
        let pending = self.delimiters.split_off(self.delimiters.partition_point(|index| *index < bottom));
        for &closer in &pending {
            let Some(mut close) = self.tokens[closer].delimiter else { continue };
            let family = match close.marker {
                '*' => 0,
                '_' => 1,
                _ => 2,
            };
            let category = usize::from(close.open) * 3 + close.original % 3;
            while close.close && close.remaining > 0 {
                let mut found = None;
                for (position, &opener) in stack.iter().enumerate().rev() {
                    if opener < lower[family][category] {
                        break;
                    }
                    let Some(open) = self.tokens[opener].delimiter else { continue };
                    if open.marker != close.marker || open.remaining == 0 || !open.open {
                        continue;
                    }
                    let rule_three = close.marker != '~'
                        && (open.close || close.open)
                        && (open.original + close.original) % 3 == 0
                        && (open.original % 3 != 0 || close.original % 3 != 0);
                    if !rule_three && (close.marker != '~' || open.original == close.original) {
                        found = Some((position, opener, open));
                        break;
                    }
                }
                let Some((position, opener, mut open)) = found else {
                    lower[family][category] = closer;
                    break;
                };
                let used = if close.marker == '~' {
                    close.original
                } else if open.remaining >= 2 && close.remaining >= 2 {
                    2
                } else {
                    1
                };
                open.remaining -= used;
                close.remaining -= used;
                self.tokens[opener].delimiter = Some(open);
                self.tokens[closer].delimiter = Some(close);
                self.runs.push(Run {
                    start: opener + 1,
                    end: closer,
                    kind: if close.marker == '~' {
                        "strikethrough"
                    } else if used == 2 {
                        "bold"
                    } else {
                        "italic"
                    },
                    link: None,
                });
                for &index in stack.iter().skip(position + 1) {
                    if let Some(delimiter) = self.tokens[index].delimiter.take() {
                        self.tokens[index].text = delimiter.marker.to_string().repeat(delimiter.remaining);
                    }
                }
                stack.truncate(position + 1);
                if open.remaining == 0 {
                    stack.pop();
                }
            }
            if close.open && close.remaining > 0 {
                stack.push(closer);
            }
        }
        for index in pending {
            let token = &mut self.tokens[index];
            if let Some(delimiter) = token.delimiter.take() {
                token.text = delimiter.marker.to_string().repeat(delimiter.remaining);
            }
        }
    }
}

fn whitespace(ch: Option<char>) -> bool {
    ch.is_none_or(|ch| {
        matches!(ch, '\t' | '\n' | '\x0c' | '\r')
            || general_category(ch) == crate::unicode::GeneralCategory::Zs
    })
}

fn punctuation(ch: Option<char>) -> bool {
    ch.is_some_and(|ch| general_category(ch).is_punctuation() || general_category(ch).is_symbol())
}

fn flanking(marker: char, previous: Option<char>, next: Option<char>) -> (bool, bool) {
    let left = !whitespace(next) && (!punctuation(next) || whitespace(previous) || punctuation(previous));
    let right = !whitespace(previous) && (!punctuation(previous) || whitespace(next) || punctuation(next));
    if marker == '_' {
        (left && (!right || punctuation(previous)), right && (!left || punctuation(next)))
    } else {
        (left, right)
    }
}

fn safe_link(target: &str) -> bool {
    target.split_once(':').is_some_and(|(scheme, _)| {
        ["https", "http", "mailto", "tel"].iter().any(|allowed| scheme.eq_ignore_ascii_case(allowed))
    })
}

pub(super) fn decode(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut rest = source;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('\\')
            && let Some(ch) = after.chars().next().filter(char::is_ascii_punctuation)
        {
            output.push(ch);
            rest = &after[ch.len_utf8()..];
            continue;
        }
        if rest.starts_with('&')
            && let Some((text, length)) = entity(rest)
        {
            output.push_str(&text);
            rest = &rest[length..];
            continue;
        }
        if let Some(ch) = rest.chars().next() {
            output.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    output
}

fn entity(source: &str) -> Option<(String, usize)> {
    let after = source.strip_prefix('&')?;
    let end = after.bytes().take(33).position(|byte| byte == b';')?;
    let name = &after[..end];
    let text = if let Some(number) = name.strip_prefix('#') {
        let (digits, radix, max) = if let Some(digits) = number.strip_prefix(['x', 'X']) {
            (digits, 16, 6)
        } else {
            (number, 10, 7)
        };
        if digits.is_empty() || digits.len() > max || !digits.chars().all(|ch| ch.is_digit(radix)) {
            return None;
        }
        let number = u32::from_str_radix(digits, radix).ok()?;
        char::from_u32(number).filter(|ch| *ch != '\0').unwrap_or('\u{fffd}').to_string()
    } else {
        let index = entities::NAMED.binary_search_by_key(&name, |(name, _)| *name).ok()?;
        entities::NAMED[index].1.to_string()
    };
    Some((text, end + 2))
}

fn normalize_label(source: &str) -> Option<String> {
    if source.chars().take(1000).count() > 999 || source.trim_matches(|ch| whitespace(Some(ch))).is_empty() {
        return None;
    }
    let mut output = String::new();
    for part in source.split(|ch| whitespace(Some(ch))).filter(|part| !part.is_empty()) {
        if !output.is_empty() {
            output.push(' ');
        }
        for ch in part.chars() {
            if let Ok(index) = folding::FULL.binary_search_by_key(&(ch as u32), |(ch, _)| *ch) {
                output.push_str(folding::FULL[index].1);
            } else {
                output.push(simple_case_fold(ch));
            }
        }
    }
    Some(output)
}

fn reference_label_end(source: &str) -> Option<usize> {
    let mut escaped = false;
    for (count, (offset, ch)) in source.char_indices().enumerate() {
        if count > 999 || (ch == '[' && !escaped) {
            return None;
        }
        if ch == ']' && !escaped {
            return Some(offset);
        }
        escaped = ch == '\\' && !escaped;
    }
    None
}

fn destination(source: &str) -> Option<(String, usize)> {
    destination_inner(source, &[], 0)
}

fn destination_inner(source: &str, unmatched: &[usize], origin: usize) -> Option<(String, usize)> {
    if let Some(after) = source.strip_prefix('<') {
        let mut escaped = false;
        for (offset, ch) in after.char_indices() {
            if ch == '>' && !escaped {
                return Some((decode(&after[..offset]), offset + 2));
            }
            if ch == '\n' || (ch == '<' && !escaped) {
                return None;
            }
            escaped = ch == '\\' && !escaped;
        }
        return None;
    }
    let mut depth = 0usize;
    let mut escaped = false;
    let mut length = 0;
    for (offset, ch) in source.char_indices() {
        if !escaped {
            match ch {
                '(' => {
                    if unmatched.binary_search(&(origin + offset)).is_ok() {
                        return None;
                    }
                    depth += 1;
                }
                ')' if depth == 0 => break,
                ')' => depth -= 1,
                ch if ch.is_ascii_control() || ch == ' ' => break,
                _ => {}
            }
        }
        escaped = ch == '\\' && !escaped;
        length = offset + ch.len_utf8();
    }
    (depth == 0).then(|| (decode(&source[..length]), length))
}

fn title(source: &str) -> Option<usize> {
    let ch = source.chars().next()?;
    let end = match ch {
        '"' => '"',
        '\'' => '\'',
        '(' => ')',
        _ => return None,
    };
    let mut escaped = false;
    for (offset, other) in source.char_indices().skip(1) {
        if other == end && !escaped {
            return Some(offset + other.len_utf8());
        }
        if ch == '(' && other == '(' && !escaped {
            return None;
        }
        escaped = other == '\\' && !escaped;
    }
    None
}

fn inline_link(source: &str, unmatched: &[usize], origin: usize) -> Option<(String, usize)> {
    let after = source.strip_prefix('(')?;
    let trim = after.trim_start_matches([' ', '\t', '\n']);
    if after.len() - trim.len() > 0 && after[..after.len() - trim.len()].matches('\n').count() > 1 {
        return None;
    }
    let (target, length) = destination_inner(trim, unmatched, origin + 1 + after.len() - trim.len())?;
    let after_destination = &trim[length..];
    let trimmed = after_destination.trim_start_matches([' ', '\t', '\n']);
    let tail = if trimmed.starts_with(')') {
        trimmed
    } else {
        if after_destination.len() == trimmed.len() {
            return None;
        }
        let length = title(trimmed)?;
        trimmed[length..].trim_start_matches([' ', '\t', '\n'])
    };
    tail.strip_prefix(')')?;
    Some((target, source.len() - tail.len() + 1))
}

pub(super) fn reference_definition(lines: &[String], references: &mut References) -> Option<usize> {
    let first = lines.first()?;
    let indent = first.bytes().take_while(|byte| *byte == b' ').count();
    if indent > 3 {
        return None;
    }
    let first = first[indent..].strip_prefix('[')?;
    let mut source = first.to_string();
    let mut consumed = 1;
    while reference_label_end(&source).is_none()
        && consumed < lines.len()
        && source.chars().take(1000).count() <= 999
    {
        if super::blank(&lines[consumed]) {
            return None;
        }
        source.push('\n');
        source.push_str(&lines[consumed]);
        consumed += 1;
    }
    let end = reference_label_end(&source)?;
    let name = normalize_label(&source[..end])?;
    let mut rest = source[end + 1..].strip_prefix(':')?.trim_start_matches([' ', '\t']).to_string();
    if rest.is_empty() {
        rest = lines.get(consumed)?.trim_start_matches([' ', '\t']).to_string();
        consumed += 1;
    }
    let (target, length) = destination(&rest)?;
    if length == 0 {
        return None;
    }
    let after = rest[length..].trim_matches([' ', '\t']);
    if !after.is_empty() {
        if rest[length..].len() == after.len() {
            return None;
        }
        consumed += reference_title(after, &lines[consumed..])?;
    } else if let Some(next) = lines.get(consumed) {
        let next = next.trim_matches([' ', '\t']);
        if let Some(additional) = reference_title(next, &lines[consumed + 1..]) {
            consumed += additional + 1;
        }
    }
    references.entry(name).or_insert(target);
    Some(consumed)
}

fn reference_title(first: &str, following: &[String]) -> Option<usize> {
    let open = first.chars().next()?;
    let close = match open {
        '"' => '"',
        '\'' => '\'',
        '(' => ')',
        _ => return None,
    };
    let mut escaped = false;
    for (line_number, line) in std::iter::once(first).chain(following.iter().map(String::as_str)).enumerate()
    {
        if line.trim_matches([' ', '\t']).is_empty() {
            return None;
        }
        for (offset, ch) in line.char_indices() {
            if line_number == 0 && offset == 0 {
                continue;
            }
            if ch == close && !escaped {
                return line[offset + ch.len_utf8()..]
                    .trim_matches([' ', '\t'])
                    .is_empty()
                    .then_some(line_number);
            }
            if open == '(' && ch == '(' && !escaped {
                return None;
            }
            escaped = ch == '\\' && !escaped;
        }
        escaped = false;
    }
    None
}

fn email(source: &str) -> bool {
    let Some((local, domain)) = source.split_once('@') else { return false };
    !local.is_empty()
        && local.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&byte))
        && !domain.is_empty()
        && domain.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                && label.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                && label.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
        })
}

fn autolink(source: &str) -> Option<(String, String, usize)> {
    let after = source.strip_prefix('<')?;
    let end = after.find(|ch: char| ch == '>' || ch == '<' || ch.is_ascii_control() || ch == ' ')?;
    if after.as_bytes().get(end) != Some(&b'>') {
        return None;
    }
    let inside = &after[..end];
    if let Some((scheme, _)) = inside.split_once(':') {
        if (2..=32).contains(&scheme.len())
            && scheme.starts_with(|ch: char| ch.is_ascii_alphabetic())
            && scheme.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"+.-".contains(&byte))
            && inside.chars().all(|ch| !ch.is_ascii_control() && ch != ' ' && ch != '<')
        {
            return Some((inside.to_string(), inside.to_string(), end + 2));
        }
    } else if email(inside) {
        return Some((inside.to_string(), format!("mailto:{inside}"), end + 2));
    }
    None
}

fn extended_autolink(source: &str, offset: usize, emails: &[EmailMatch]) -> Option<(String, String, usize)> {
    let previous = source[..offset].chars().next_back();
    let rest = &source[offset..];
    let url = rest.starts_with("www.") || rest.starts_with("http://") || rest.starts_with("https://");
    if !url {
        let prefix = if rest.starts_with("mailto:") {
            "mailto:"
        } else if rest.starts_with("xmpp:") {
            "xmpp:"
        } else {
            ""
        };
        let local = offset + prefix.len();
        let email = emails.get(emails.partition_point(|email| email.at < local))?;
        if local < email.start || local == email.at || email.end > source.len() {
            return None;
        }
        let mut length = email.end - offset;
        if prefix == "xmpp:" && source[offset + length..].starts_with('/') {
            let resource = source[offset + length + 1..]
                .bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric() || b"@.".contains(byte))
                .count();
            length += resource + 1;
        }
        let text = source[offset..offset + length].to_string();
        let target = if prefix.is_empty() { format!("mailto:{text}") } else { text.clone() };
        return Some((text, target, length));
    }
    if previous.is_some_and(|ch| !ch.is_whitespace() && !matches!(ch, '*' | '_' | '~' | '(')) {
        return None;
    }
    let domain = rest.split_once("://").map_or(rest, |(_, domain)| domain);
    let length_domain = domain
        .char_indices()
        .find_map(|(offset, ch)| (!(ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.'))).then_some(offset))
        .unwrap_or(domain.len());
    let domain = domain[..length_domain].trim_end_matches('.');
    let parts: Vec<&str> = domain.split('.').collect();
    if parts.len() < 2
        || parts.iter().any(|part| part.is_empty())
        || parts.iter().rev().take(2).any(|part| part.contains('_'))
    {
        return None;
    }
    let mut length = rest.find(|ch: char| ch.is_whitespace() || ch == '<').unwrap_or(rest.len());
    let mut text = &rest[..length];
    let mut balance = text.bytes().filter(|byte| *byte == b')').count() as isize
        - text.bytes().filter(|byte| *byte == b'(').count() as isize;
    while let Some(last) = text.chars().next_back() {
        if matches!(last, '?' | '!' | '.' | ',' | ':' | '*' | '_' | '~') || (last == ')' && balance > 0) {
            if last == ')' {
                balance -= 1;
            }
            length -= last.len_utf8();
            text = &rest[..length];
        } else if last == ';' {
            if let Some(amp) = text.rfind('&').filter(|amp| {
                *amp + 1 < text.len() - 1
                    && text[*amp + 1..text.len() - 1].chars().all(|ch| ch.is_ascii_alphanumeric())
            }) {
                length = amp;
                text = &rest[..length];
            } else {
                break;
            }
        } else {
            break;
        }
    }
    let target = if text.starts_with("www.") { format!("http://{text}") } else { text.to_string() };
    Some((text.to_string(), target, length))
}

pub(super) fn html_tag(source: &str) -> Option<usize> {
    html_tag_inner(source, None)
}

fn html_end(source: &str, from: usize, marker: &str, index: Option<(&HtmlIndex, usize)>) -> Option<usize> {
    if let Some((index, origin)) = index {
        let positions = index.0.get(marker)?;
        positions
            .get(positions.partition_point(|position| *position < origin + from))
            .map(|position| position - origin)
    } else {
        source[from..].find(marker).map(|end| from + end)
    }
}

fn html_tag_inner(source: &str, index: Option<(&HtmlIndex, usize)>) -> Option<usize> {
    if source.starts_with("<!-->") {
        return Some(5);
    }
    if source.starts_with("<!--->") {
        return Some(6);
    }
    if source.starts_with("<!--") {
        return html_end(source, 4, "-->", index).map(|end| end + 3);
    }
    if source.starts_with("<?") {
        return html_end(source, 2, "?>", index).map(|end| end + 2);
    }
    if source.starts_with("<![CDATA[") {
        return html_end(source, 9, "]]>", index).map(|end| end + 3);
    }
    if source.starts_with("<!") {
        if source.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic) {
            return html_end(source, 3, ">", index).map(|end| end + 1);
        }
        return None;
    }
    let after = source.strip_prefix('<')?;
    let closing = after.starts_with('/');
    let after = after.strip_prefix('/').unwrap_or(after);
    if !after.starts_with(|ch: char| ch.is_ascii_alphabetic()) {
        return None;
    }
    let name = after.bytes().take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'-').count();
    let mut i = 1 + usize::from(closing) + name;
    loop {
        let before = i;
        html_space(source, &mut i)?;
        if source[i..].starts_with('>') {
            return Some(i + 1);
        }
        if !closing && source[i..].starts_with("/>") {
            return Some(i + 2);
        }
        if closing
            || i == before
            || !source
                .as_bytes()
                .get(i)
                .is_some_and(|byte| byte.is_ascii_alphabetic() || b"_:".contains(byte))
        {
            return None;
        }
        i += 1;
        while source
            .as_bytes()
            .get(i)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || b"_.:-".contains(byte))
        {
            i += 1;
        }
        let after_name = i;
        html_space(source, &mut i)?;
        if source.as_bytes().get(i) != Some(&b'=') {
            i = after_name;
            continue;
        }
        i += 1;
        html_space(source, &mut i)?;
        let value = *source.as_bytes().get(i)?;
        if matches!(value, b'\'' | b'"') {
            i += 1;
            i = html_end(source, i, if value == b'\'' { "'" } else { "\"" }, index)? + 1;
        } else {
            let length = source[i..].bytes().take_while(|byte| !b" \t\n\"'=<>`".contains(byte)).count();
            if length == 0 {
                return None;
            }
            i += length;
        }
    }
}

fn html_space(source: &str, offset: &mut usize) -> Option<()> {
    let mut newline = false;
    while let Some(byte) = source.as_bytes().get(*offset) {
        match byte {
            b' ' | b'\t' => {}
            b'\n' if !newline => newline = true,
            b'\n' => return None,
            _ => break,
        }
        *offset += 1;
    }
    Some(())
}
