//! CommonMark 0.31.2 with GFM 0.29 tables, strikethrough and autolinks
//! mapped to the language's structured text values (05 §16).

mod entities;
mod folding;
mod inline;

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::eval::env::EvalResult;
use crate::eval::limits::{self, VALUE_NESTING};
use crate::value::{Record, Value};

type References = BTreeMap<String, String>;

enum Block {
    Paragraph(String),
    Literal(String),
    Heading(String, usize),
    List { ordered: bool, start: usize, items: Vec<Vec<Block>> },
    Code { text: String, language: Option<String> },
    Quote(Vec<Block>),
    Rule,
    Table { rows: Vec<Vec<String>>, alignments: Vec<Option<&'static str>> },
}

pub(super) fn parse(source: &str) -> EvalResult<Value> {
    limits::check_text(source)?;
    let source = source.replace("\r\n", "\n").replace('\r', "\n").replace('\0', "\u{fffd}");
    let lines: Vec<String> = source.split_terminator('\n').map(str::to_string).collect();
    let mut references = References::new();
    let blocks = blocks(&lines, &[], &mut references, 1)?;
    values(&blocks, &references)
}

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(key, value)| (Rc::from(key), value)).collect::<Record>())
}

fn values(blocks: &[Block], references: &References) -> EvalResult<Value> {
    limits::list(blocks.iter().map(|block| block.value(references)).collect::<EvalResult<_>>()?)
}

impl Block {
    fn value(&self, references: &References) -> EvalResult<Value> {
        let mut fields = vec![
            (
                "type",
                Value::symbol(match self {
                    Self::Paragraph(_) | Self::Literal(_) => "paragraph",
                    Self::Heading(_, _) => "heading",
                    Self::List { .. } => "item-list",
                    Self::Code { .. } => "code",
                    Self::Quote(_) => "quote",
                    Self::Rule => "rule",
                    Self::Table { .. } => "table",
                }),
            ),
            ("text", Value::text("")),
            ("runs", Value::list(Vec::new())),
            ("level", Value::None),
            ("ordered", Value::None),
            ("start", Value::None),
            ("items", Value::None),
            ("blocks", Value::None),
            ("language", Value::None),
            ("rows", Value::None),
            ("alignments", Value::None),
        ];
        match self {
            Self::Paragraph(source) | Self::Heading(source, _) => {
                let (text, runs) = inline::parse(source, references)?;
                fields[1].1 = text;
                fields[2].1 = runs;
                if let Self::Heading(_, level) = self {
                    fields[3].1 = Value::Number(*level as f64);
                }
            }
            Self::Literal(source) => fields[1].1 = limits::text(source)?,
            Self::List { ordered, start, items } => {
                fields[4].1 = Value::Boolean(*ordered);
                if *ordered {
                    fields[5].1 = Value::Number(*start as f64);
                }
                fields[6].1 = limits::list(
                    items
                        .iter()
                        .map(|blocks| Ok(record(vec![("blocks", values(blocks, references)?)])))
                        .collect::<EvalResult<_>>()?,
                )?;
            }
            Self::Code { text, language } => {
                fields[1].1 = limits::text(text)?;
                fields[8].1 = language.as_ref().map_or(Value::None, |value| Value::text(value));
            }
            Self::Quote(blocks) => fields[7].1 = values(blocks, references)?,
            Self::Rule => {}
            Self::Table { rows, alignments } => {
                fields[9].1 = limits::list(
                    rows.iter()
                        .map(|row| {
                            limits::list(
                                row.iter()
                                    .map(|cell| {
                                        let (text, runs) = inline::parse(cell, references)?;
                                        Ok(record(vec![("text", text), ("runs", runs)]))
                                    })
                                    .collect::<EvalResult<_>>()?,
                            )
                        })
                        .collect::<EvalResult<_>>()?,
                )?;
                fields[10].1 = limits::list(
                    alignments.iter().map(|alignment| alignment.map_or(Value::None, Value::symbol)).collect(),
                )?;
            }
        }
        let value = record(fields);
        limits::check_nesting(&value)?;
        Ok(value)
    }
}

fn blank(line: &str) -> bool {
    line.bytes().all(|byte| byte == b' ' || byte == b'\t')
}

fn indentation(line: &str) -> usize {
    let mut column = 0;
    for byte in line.bytes() {
        match byte {
            b' ' => column += 1,
            b'\t' => column += 4 - column % 4,
            _ => break,
        }
    }
    column
}

fn strip_indent(line: &str, columns: usize) -> String {
    let mut column = 0;
    let mut offset = 0;
    for byte in line.bytes() {
        if column >= columns {
            break;
        }
        match byte {
            b' ' => column += 1,
            b'\t' => column += 4 - column % 4,
            _ => break,
        }
        offset += 1;
    }
    let mut out = " ".repeat(column.saturating_sub(columns));
    out.push_str(line.get(offset..).unwrap_or_default());
    out
}

fn unindent(line: &str) -> Option<&str> {
    (indentation(line) <= 3).then(|| line.trim_start_matches([' ', '\t']))
}

fn heading(line: &str) -> Option<(String, usize)> {
    let rest = unindent(line)?;
    let count = rest.bytes().take_while(|byte| *byte == b'#').count();
    if !(1..=6).contains(&count) {
        return None;
    }
    let rest = rest.get(count..)?;
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    let content = rest.trim_matches([' ', '\t']);
    let closing = content.bytes().rev().take_while(|byte| *byte == b'#').count();
    let before = content.get(..content.len().saturating_sub(closing)).unwrap_or_default();
    let content = if closing > 0 && (before.is_empty() || before.ends_with([' ', '\t'])) {
        before.trim_end_matches([' ', '\t'])
    } else {
        content
    };
    Some((content.to_string(), count))
}

fn setext(line: &str) -> Option<usize> {
    let rest = unindent(line)?.trim_end_matches([' ', '\t']);
    let byte = *rest.as_bytes().first()?;
    (matches!(byte, b'=' | b'-') && rest.bytes().all(|other| other == byte)).then_some(if byte == b'=' {
        1
    } else {
        2
    })
}

fn rule(line: &str) -> bool {
    let Some(rest) = unindent(line) else { return false };
    let Some(byte) = rest.bytes().find(|byte| *byte != b' ' && *byte != b'\t') else { return false };
    matches!(byte, b'*' | b'-' | b'_')
        && rest.bytes().filter(|other| *other == byte).count() >= 3
        && rest.bytes().all(|other| other == byte || other == b' ' || other == b'\t')
}

struct Fence<'a> {
    marker: u8,
    length: usize,
    indent: usize,
    info: &'a str,
}

fn fence(line: &str) -> Option<Fence<'_>> {
    let rest = unindent(line)?;
    let marker = *rest.as_bytes().first()?;
    if !matches!(marker, b'`' | b'~') {
        return None;
    }
    let length = rest.bytes().take_while(|byte| *byte == marker).count();
    let info = rest.get(length..)?.trim_matches([' ', '\t']);
    if length < 3 || (marker == b'`' && info.contains('`')) {
        return None;
    }
    Some(Fence { marker, length, indent: indentation(line), info })
}

fn quote(line: &str) -> Option<String> {
    let rest = unindent(line)?.strip_prefix('>')?;
    if !rest.starts_with([' ', '\t']) {
        return Some(rest.to_string());
    }
    // Resolve the optional padding and code indent at the source's tab
    // columns; whitespace after that indent remains literal code content.
    let origin = indentation(line) + 1;
    let mut column = origin;
    let mut offset = 0;
    for byte in rest.bytes() {
        if column - origin >= 1 + 4 {
            break;
        }
        match byte {
            b' ' => column += 1,
            b'\t' => column += 4 - column % 4,
            _ => break,
        }
        offset += 1;
    }
    let mut content = " ".repeat((column - origin).saturating_sub(1));
    content.push_str(&rest[offset..]);
    Some(content)
}

struct Marker {
    ordered: bool,
    delimiter: u8,
    start: usize,
    content_indent: usize,
    content: String,
}

fn marker(line: &str) -> Option<Marker> {
    let rest = unindent(line)?;
    let bytes = rest.as_bytes();
    let first = *bytes.first()?;
    let (ordered, start, width, delimiter) = if matches!(first, b'-' | b'+' | b'*') {
        (false, 0, 1, first)
    } else {
        let count = bytes.iter().take_while(|byte| byte.is_ascii_digit()).count();
        if count == 0 || count > 9 {
            return None;
        }
        let delimiter = *bytes.get(count)?;
        if !matches!(delimiter, b'.' | b')') {
            return None;
        }
        (true, rest.get(..count)?.parse().ok()?, count + 1, delimiter)
    };
    let tail = rest.get(width..)?;
    if !tail.is_empty() && !tail.starts_with([' ', '\t']) {
        return None;
    }
    let indent = indentation(line);
    let padding = indentation(&format!("{}{}", " ".repeat(indent + width), tail)) - indent - width;
    let padding = if (1..=4).contains(&padding) && !blank(tail) { padding } else { 1 };
    let content_indent = indent + width + padding;
    let content = strip_indent(&format!("{}{}", " ".repeat(indent + width), tail), content_indent);
    Some(Marker { ordered, delimiter, start, content_indent, content })
}

fn interrupts(line: &str, paragraph: bool) -> bool {
    heading(line).is_some()
        || fence(line).is_some()
        || quote(line).is_some()
        || rule(line)
        || html_block(line).is_some_and(|kind| !paragraph || kind != HtmlBlock::CompleteTag)
        || marker(line).is_some_and(|marker| {
            !paragraph || (!marker.content.is_empty() && (!marker.ordered || marker.start == 1))
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HtmlBlock {
    RawTag,
    Comment,
    Instruction,
    Declaration,
    Cdata,
    BlockTag,
    CompleteTag,
}

impl HtmlBlock {
    fn ends(self, line: &str) -> bool {
        match self {
            Self::RawTag => {
                let lower = line.to_ascii_lowercase();
                ["</script>", "</pre>", "</style>", "</textarea>"].iter().any(|end| lower.contains(end))
            }
            Self::Comment => line.contains("-->"),
            Self::Instruction => line.contains("?>"),
            Self::Declaration => line.contains('>'),
            Self::Cdata => line.contains("]]>"),
            Self::BlockTag | Self::CompleteTag => blank(line),
        }
    }
}

fn html_block(line: &str) -> Option<HtmlBlock> {
    let rest = unindent(line)?;
    if rest.starts_with("<!--") {
        return Some(HtmlBlock::Comment);
    }
    if rest.starts_with("<?") {
        return Some(HtmlBlock::Instruction);
    }
    if rest.starts_with("<![CDATA[") {
        return Some(HtmlBlock::Cdata);
    }
    if rest.starts_with("<!") && rest.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic) {
        return Some(HtmlBlock::Declaration);
    }
    let lower = rest.to_ascii_lowercase();
    let after = lower.strip_prefix('<')?;
    let end = after.bytes().take_while(|byte| byte.is_ascii_alphanumeric()).count();
    if ["script", "pre", "style", "textarea"].contains(&&after[..end])
        && after.get(end..).is_some_and(|tail| tail.is_empty() || tail.starts_with([' ', '\t', '>']))
    {
        return Some(HtmlBlock::RawTag);
    }
    let after = after.strip_prefix('/').unwrap_or(after);
    let end = after.bytes().take_while(|byte| byte.is_ascii_alphanumeric()).count();
    const TAGS: &[&str] = &[
        "address",
        "article",
        "aside",
        "base",
        "basefont",
        "blockquote",
        "body",
        "caption",
        "center",
        "col",
        "colgroup",
        "dd",
        "details",
        "dialog",
        "dir",
        "div",
        "dl",
        "dt",
        "fieldset",
        "figcaption",
        "figure",
        "footer",
        "form",
        "frame",
        "frameset",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "head",
        "header",
        "hr",
        "html",
        "iframe",
        "legend",
        "li",
        "link",
        "main",
        "menu",
        "menuitem",
        "nav",
        "noframes",
        "ol",
        "optgroup",
        "option",
        "p",
        "param",
        "search",
        "section",
        "summary",
        "table",
        "tbody",
        "td",
        "tfoot",
        "th",
        "thead",
        "title",
        "tr",
        "track",
        "ul",
    ];
    if TAGS.contains(&&after[..end])
        && after.get(end..).is_some_and(|tail| {
            tail.is_empty() || tail.starts_with([' ', '\t', '>']) || tail.starts_with("/>")
        })
    {
        return Some(HtmlBlock::BlockTag);
    }
    if ["<pre/", "<script/", "<style/", "<textarea/"].iter().any(|prefix| lower.starts_with(prefix)) {
        return None;
    }
    let length = inline::html_tag(rest)?;
    blank(&rest[length..]).then_some(HtmlBlock::CompleteTag)
}

#[derive(Default)]
struct Lazy {
    paragraph: bool,
    fence: Option<(u8, usize)>,
    html: Option<HtmlBlock>,
    previous: Option<String>,
    table: bool,
}

impl Lazy {
    fn accept(&mut self, line: &str) {
        self.accept_at(line, 0);
    }

    fn accept_at(&mut self, line: &str, depth: usize) {
        if depth >= VALUE_NESTING {
            self.paragraph = false;
            return;
        }
        if let Some((marker, length)) = self.fence {
            if fence(line).is_some_and(|close| {
                close.marker == marker && close.length >= length && close.info.is_empty()
            }) {
                self.fence = None;
            }
            self.paragraph = false;
            return;
        }
        if let Some(kind) = self.html {
            if kind.ends(line) {
                self.html = None;
            }
            self.paragraph = false;
            return;
        }
        if self.table && !blank(line) && !interrupts(line, true) {
            self.paragraph = false;
            return;
        }
        self.table = false;
        if let Some(content) = quote(line) {
            self.accept_at(&content, depth + 1);
            return;
        } else if let Some(marker) = marker(line) {
            self.accept_at(&marker.content, depth + 1);
            return;
        } else if let Some(open) = fence(line) {
            self.fence = Some((open.marker, open.length));
            self.paragraph = false;
        } else if let Some(kind) =
            html_block(line).filter(|kind| !self.paragraph || *kind != HtmlBlock::CompleteTag)
        {
            if !kind.ends(line) {
                self.html = Some(kind);
            }
            self.paragraph = false;
        } else if self.paragraph && setext(line).is_some() {
            self.paragraph = false;
        } else if self.paragraph
            && self.previous.as_ref().is_some_and(|previous| table_delimiter(previous, line).is_some())
        {
            self.table = true;
            self.paragraph = false;
        } else {
            self.paragraph = !blank(line)
                && heading(line).is_none()
                && !rule(line)
                && (self.paragraph || indentation(line) < 4);
        }
        self.previous = Some(line.to_string());
    }
}

fn blocks(
    lines: &[String],
    lazy_lines: &[bool],
    references: &mut References,
    depth: usize,
) -> EvalResult<Vec<Block>> {
    if depth > VALUE_NESTING {
        return Err(limits::too_deep());
    }
    let mut output = Vec::new();
    let mut i = 0;
    while let Some(line) = lines.get(i) {
        if blank(line) {
            i += 1;
            continue;
        }
        limits::check_entries(output.len() + 1)?;
        if let Some((text, level)) = heading(line) {
            output.push(Block::Heading(text, level));
            i += 1;
        } else if let Some(open) = fence(line) {
            let mut content = Vec::new();
            let language = inline::decode(open.info).split_whitespace().next().map(str::to_string);
            i += 1;
            while let Some(line) = lines.get(i) {
                if fence(line).is_some_and(|close| {
                    close.marker == open.marker && close.length >= open.length && close.info.is_empty()
                }) {
                    i += 1;
                    break;
                }
                content.push(strip_indent(line, open.indent));
                i += 1;
            }
            output.push(Block::Code { text: content.join("\n"), language });
        } else if rule(line) {
            output.push(Block::Rule);
            i += 1;
        } else if let Some(kind) = html_block(line) {
            let mut content = Vec::new();
            while let Some(line) = lines.get(i) {
                let end = kind.ends(line);
                if blank(line) && matches!(kind, HtmlBlock::BlockTag | HtmlBlock::CompleteTag) {
                    break;
                }
                content.push(line.clone());
                i += 1;
                if end {
                    break;
                }
            }
            output.push(Block::Literal(content.join("\n")));
        } else if let Some(content) = quote(line) {
            let mut inner = vec![content];
            let mut inner_lazy = vec![lazy_lines.get(i).copied().unwrap_or(false)];
            i += 1;
            let mut lazy = Lazy::default();
            lazy.accept(&inner[0]);
            while let Some(line) = lines.get(i) {
                if let Some(content) = quote(line) {
                    lazy.accept(&content);
                    inner.push(content);
                    inner_lazy.push(lazy_lines.get(i).copied().unwrap_or(false));
                } else if lazy.paragraph && !blank(line) && !interrupts(line, true) {
                    inner.push(line.clone());
                    inner_lazy.push(true);
                } else {
                    break;
                }
                i += 1;
            }
            output.push(Block::Quote(blocks(&inner, &inner_lazy, references, depth + 2)?));
        } else if let Some(first) = marker(line) {
            let mut items = Vec::new();
            let ordered = first.ordered;
            let start = first.start;
            let delimiter = first.delimiter;
            while let Some(item) = lines.get(i).and_then(|line| marker(line)) {
                if item.ordered != ordered || item.delimiter != delimiter || rule(&lines[i]) {
                    break;
                }
                let mut inner = vec![item.content];
                let mut inner_lazy = vec![lazy_lines.get(i).copied().unwrap_or(false)];
                let mut after_blank = false;
                let mut lazy = Lazy::default();
                lazy.accept(&inner[0]);
                i += 1;
                while let Some(line) = lines.get(i) {
                    if blank(line) {
                        inner.push(String::new());
                        inner_lazy.push(false);
                        after_blank = true;
                        lazy.accept("");
                    } else if indentation(line) >= item.content_indent {
                        let content = strip_indent(line, item.content_indent);
                        lazy.accept(&content);
                        inner.push(content);
                        inner_lazy.push(lazy_lines.get(i).copied().unwrap_or(false));
                        after_blank = false;
                    } else if marker(line).is_some()
                        || interrupts(line, true)
                        || after_blank
                        || !lazy.paragraph
                    {
                        break;
                    } else {
                        inner.push(line.clone());
                        inner_lazy.push(true);
                    }
                    i += 1;
                }
                limits::check_entries(items.len() + 1)?;
                items.push(blocks(&inner, &inner_lazy, references, depth + 4)?);
            }
            output.push(Block::List { ordered, start, items });
        } else if indentation(line) >= 4 {
            let mut content = Vec::new();
            while let Some(line) = lines.get(i) {
                if indentation(line) >= 4 {
                    content.push(strip_indent(line, 4));
                } else if blank(line) {
                    content.push(String::new());
                } else {
                    break;
                }
                i += 1;
            }
            while content.last().is_some_and(|line| blank(line)) {
                content.pop();
            }
            output.push(Block::Code { text: content.join("\n"), language: None });
        } else {
            let mut content = Vec::new();
            let mut complete = false;
            while let Some(line) = lines.get(i) {
                if let Some(level) = setext(line)
                    .filter(|_| !content.is_empty() && !lazy_lines.get(i).copied().unwrap_or(false))
                {
                    output.push(Block::Heading(
                        content.join("\n").trim_end_matches([' ', '\t']).to_string(),
                        level,
                    ));
                    i += 1;
                    complete = true;
                    break;
                }
                if blank(line) || (!content.is_empty() && interrupts(line, true)) {
                    break;
                }
                if content.is_empty() {
                    if let Some(consumed) = inline::reference_definition(&lines[i..], references) {
                        i += consumed;
                        continue;
                    }
                    if let Some(alignments) = lines.get(i + 1).and_then(|delimiter| {
                        (!lazy_lines.get(i + 1).copied().unwrap_or(false))
                            .then(|| table_delimiter(line, delimiter))
                            .flatten()
                    }) {
                        let width = alignments.len();
                        let mut rows = vec![cells(line)];
                        i += 2;
                        while let Some(line) = lines.get(i) {
                            if blank(line) || interrupts(line, true) {
                                break;
                            }
                            let mut row = cells(line);
                            row.resize(width, String::new());
                            row.truncate(width);
                            limits::check_entries(rows.len() + 1)?;
                            rows.push(row);
                            i += 1;
                        }
                        output.push(Block::Table { rows, alignments });
                        complete = true;
                        break;
                    }
                }
                content.push(line.trim_start_matches([' ', '\t']).to_string());
                i += 1;
            }
            if !complete && !content.is_empty() {
                output.push(Block::Paragraph(content.join("\n").trim_end_matches([' ', '\t']).to_string()));
            }
        }
    }
    Ok(output)
}

fn cells(line: &str) -> Vec<String> {
    let line = line.trim_matches([' ', '\t']);
    let line = line.strip_prefix('|').unwrap_or(line);
    let trailing = line.ends_with('|')
        && line.as_bytes().iter().rev().skip(1).take_while(|byte| **byte == b'\\').count() % 2 == 0;
    let line = if trailing { line.get(..line.len() - 1).unwrap_or_default() } else { line };
    let mut output = Vec::new();
    let mut cell = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if ch == '|' && !escaped {
            output.push(cell.trim_matches([' ', '\t']).to_string());
            cell.clear();
        } else if ch == '|' && escaped {
            cell.pop();
            cell.push('|');
        } else {
            cell.push(ch);
        }
        escaped = ch == '\\' && !escaped;
    }
    output.push(cell.trim_matches([' ', '\t']).to_string());
    output
}

fn table_delimiter(header: &str, line: &str) -> Option<Vec<Option<&'static str>>> {
    if indentation(line) > 3 || !header.contains('|') {
        return None;
    }
    let delimiter = cells(line);
    if delimiter.len() != cells(header).len() {
        return None;
    }
    delimiter
        .iter()
        .map(|cell| {
            let middle = cell.trim_matches(':');
            if middle.is_empty() || !middle.bytes().all(|byte| byte == b'-') || cell.matches(':').count() > 2
            {
                return None;
            }
            Some(match (cell.starts_with(':'), cell.ends_with(':')) {
                (true, true) => Some("center"),
                (true, false) => Some("start"),
                (false, true) => Some("end"),
                _ => None,
            })
        })
        .collect()
}
