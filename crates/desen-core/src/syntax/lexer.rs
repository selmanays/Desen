//! The lexer (spec 01 §1–§5): characters, lines and indentation, comments,
//! names, literals and the code, text and interpolation states.
//!
//! Lexing stops at the first error. The token list then ends with a
//! `Tok::Error` token; the parser reports the stored error only when it
//! reaches that token, so an earlier grammar error wins (10 §2.5).

use std::rc::Rc;

use super::BoxedDiagnostic;
use crate::diag::{Diagnostic, Edit, Fix, Location};
use crate::unicode::normalize::nfc;
use crate::value::Color;

/// Indentation, bracket and expression nesting deeper than this is D0009.
pub(crate) const MAX_NESTING: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Pos {
    pub line: u32,
    pub col: u32,
}

impl Pos {
    pub fn to(self, end: Pos) -> Location {
        Location { line: self.line, column: self.col, end_line: end.line, end_column: end.col }
    }

    pub fn point(self) -> Location {
        self.to(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Punct {
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    AtBrace,
    Comma,
    Colon,
    ColonColon,
    Dot,
    Question,
    QuestionQuestion,
    Arrow,
    Pipe,
    Assign,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    At,
}

impl Punct {
    pub fn text(self) -> &'static str {
        match self {
            Punct::LParen => "(",
            Punct::RParen => ")",
            Punct::LBracket => "[",
            Punct::RBracket => "]",
            Punct::LBrace => "{",
            Punct::RBrace => "}",
            Punct::AtBrace => "@{",
            Punct::Comma => ",",
            Punct::Colon => ":",
            Punct::ColonColon => "::",
            Punct::Dot => ".",
            Punct::Question => "?",
            Punct::QuestionQuestion => "??",
            Punct::Arrow => "->",
            Punct::Pipe => "|",
            Punct::Assign => "=",
            Punct::EqEq => "==",
            Punct::NotEq => "!=",
            Punct::Lt => "<",
            Punct::Le => "<=",
            Punct::Gt => ">",
            Punct::Ge => ">=",
            Punct::Plus => "+",
            Punct::Minus => "-",
            Punct::Star => "*",
            Punct::Slash => "/",
            Punct::At => "@",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    None,
    Percent,
    Fraction,
    Duration,
    Angle,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tok {
    Name(Rc<str>),
    Var(Rc<str>),
    /// `value` is the literal's value in its kind's unit (ms for durations).
    /// `int` marks an INT: digits only, no fraction and no unit.
    Number {
        value: f64,
        unit: Unit,
        int: bool,
        text: Rc<str>,
    },
    Color(Color),
    Text(Rc<str>),
    TextHead(Rc<str>),
    TextMid(Rc<str>),
    TextTail(Rc<str>),
    PkgRef(Rc<str>),
    P(Punct),
    Newline,
    Indent,
    Dedent,
    Eof,
    Error,
}

#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub tok: Tok,
    pub start: Pos,
    pub end: Pos,
    pub space_before: bool,
    pub space_after: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Comment {
    pub line: u32,
    pub col: u32,
    pub text: String,
    /// Alone on its line; otherwise it ends a line of code.
    pub standalone: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// A `.dsn` file.
    File,
    /// `package.dsn` after its header: the manifest line reads a PKGREF.
    Package,
    /// A single value, key or expression (01 §7.17): no indentation.
    Value,
}

#[derive(Debug, Default)]
pub(crate) struct Lexed {
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub blank_lines: Vec<u32>,
    pub error: Option<Box<Diagnostic>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bracket {
    Paren,
    Square,
    Brace,
    Interpolation,
}

type LexResult<T> = Result<T, Box<Diagnostic>>;

struct Lexer<'a> {
    src: &'a [char],
    i: usize,
    line: u32,
    col: u32,
    file: &'a str,
    mode: Mode,
    /// Where invalid UTF-8 cut the source short.
    invalid_utf8: bool,
    out: Lexed,
    indents: Vec<u32>,
    brackets: Vec<(Bracket, Pos)>,
    logical_start: Option<Pos>,
    at_line_start: bool,
    last_was_space: bool,
    /// The previous token was a NAME directly followed by `.`, so digits read
    /// as an INT (`space.4`, 01 §5.1).
    int_after_dot: bool,
    seen_code: bool,
}

/// Lexes `src`, whose first character sits at `first_line`, column 1.
pub(crate) fn lex(src: &[char], invalid_utf8: bool, file: &str, mode: Mode, first_line: u32) -> Lexed {
    let mut lexer = Lexer {
        src,
        i: 0,
        line: first_line,
        col: 1,
        file,
        mode,
        invalid_utf8,
        out: Lexed::default(),
        indents: vec![0],
        brackets: Vec::new(),
        logical_start: None,
        at_line_start: true,
        last_was_space: true,
        int_after_dot: false,
        seen_code: false,
    };
    if let Err(error) = lexer.run() {
        let pos = lexer.pos();
        lexer.out.tokens.push(Token {
            tok: Tok::Error,
            start: pos,
            end: pos,
            space_before: true,
            space_after: true,
        });
        lexer.out.error = Some(error);
    }
    lexer.out
}

/// The escape set E (01 §5.4).
pub(crate) fn is_escaped(c: char) -> bool {
    matches!(c as u32,
        0x0..=0x8 | 0xB..=0x1F | 0x7F..=0x9F | 0xAD | 0x34F | 0x61C | 0x115F | 0x1160 | 0x17B4 | 0x17B5
        | 0x180E | 0x200B | 0x200E | 0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFEFF
        | 0xFFA0 | 0xFFF9..=0xFFFB | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0000..=0xE007F)
}

pub(crate) fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

pub(crate) fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// True when `text` is a NAME token (01 §4.1).
pub(crate) fn is_name(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    match chars.next() {
        Some(c) if is_name_start(c) => {}
        _ => return false,
    }
    while let Some(c) = chars.next() {
        if c == '-' {
            match chars.peek() {
                Some(&n) if is_name_char(n) => {}
                _ => return false,
            }
        } else if !is_name_char(c) {
            return false;
        }
    }
    true
}

/// True when `text` is an INT as written: `0` or digits without a leading `0`.
pub(crate) fn is_int_text(text: &str) -> bool {
    text == "0"
        || (text.starts_with(|c: char| ('1'..='9').contains(&c)) && text.bytes().all(|b| b.is_ascii_digit()))
}

/// True when `text` is an entry path (02 §8.4): `INT | NAME { "." NAME }
/// [ "." INT ]`.
pub(crate) fn is_entry_path(text: &str) -> bool {
    if is_int_text(text) {
        return true;
    }
    let segments: Vec<&str> = text.split('.').collect();
    let last = segments.len() - 1;
    segments
        .iter()
        .enumerate()
        .all(|(at, segment)| is_name(segment) || (at == last && at > 0 && is_int_text(segment)))
}

/// True when `text` is the body of a VAR (no `$`).
pub(crate) fn is_var_name(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(chars.next(), Some(c) if is_name_start(c)) && chars.all(is_name_char)
}

/// True when `text` is a TYPENAME.
pub(crate) fn is_type_name(text: &str) -> bool {
    is_name(text) && text.starts_with(|c: char| c.is_ascii_uppercase())
}

/// Multiplies a decimal digit string by a small factor.
fn mul_digits(digits: &str, factor: u32) -> String {
    let mut out: Vec<u8> = Vec::with_capacity(digits.len() + 4);
    let mut carry: u64 = 0;
    for d in digits.bytes().rev() {
        let product = u64::from(d - b'0') * u64::from(factor) + carry;
        out.push(b'0' + (product % 10) as u8);
        carry = product / 10;
    }
    while carry > 0 {
        out.push(b'0' + (carry % 10) as u8);
        carry /= 10;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// The correctly rounded value of `int.frac × factor × 10^shift`.
fn decimal_value(int: &str, frac: &str, factor: u32, shift: i64) -> Option<f64> {
    let digits = mul_digits(&format!("{int}{frac}"), factor);
    let exponent = shift - frac.len() as i64;
    format!("{digits}e{exponent}").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The exact decimal text of `int.frac × factor`, without needless zeros.
fn decimal_text(int: &str, frac: &str, factor: u32) -> String {
    let digits = mul_digits(&format!("{int}{frac}"), factor);
    let split = digits.len().saturating_sub(frac.len());
    let (whole, fraction) = digits.split_at(split);
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    if fraction.is_empty() { whole.to_string() } else { format!("{whole}.{fraction}") }
}

impl<'a> Lexer<'a> {
    fn pos(&self) -> Pos {
        Pos { line: self.line, col: self.col }
    }

    fn peek(&self) -> Option<char> {
        self.src.get(self.i).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.src.get(self.i + offset).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += 1;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }

    fn error(&self, code: &'static str, message: impl Into<String>, location: Location) -> Box<Diagnostic> {
        Box::new(Diagnostic::new(code, message).in_file(self.file).at(location))
    }

    fn fix(&self, label: impl Into<String>, location: Location, text: &str) -> Fix {
        Fix { label: label.into(), edits: vec![Edit::replace_text(self.file, location, text)] }
    }

    /// The location of the character at the current position.
    fn here(&self) -> Location {
        let start = self.pos();
        start.to(Pos { line: start.line, col: start.col + 1 })
    }

    fn push(&mut self, tok: Tok, start: Pos) {
        let end = self.pos();
        let space_after = matches!(self.peek(), None | Some(' ' | '\n' | '\r'));
        self.out.tokens.push(Token { tok, start, end, space_before: self.last_was_space, space_after });
        self.last_was_space = false;
    }

    fn nesting(&self) -> usize {
        self.indents.len() - 1 + self.brackets.len()
    }

    /// The innermost open bracket is an interpolation: its `}` returns to text.
    fn in_interpolation(&self) -> bool {
        matches!(self.brackets.last(), Some((Bracket::Interpolation, _)))
    }

    /// Some open bracket is an interpolation, however deeply nested: no text,
    /// comment or line break may appear (01 §5.3 item 5).
    fn inside_interpolation(&self) -> bool {
        self.brackets.iter().any(|(bracket, _)| *bracket == Bracket::Interpolation)
    }

    fn run(&mut self) -> LexResult<()> {
        loop {
            if self.at_line_start && self.brackets.is_empty() {
                self.line_start()?;
                if self.at_line_start {
                    // The whole line was blank or a comment.
                    if self.peek().is_none() {
                        return self.finish();
                    }
                    continue;
                }
            }
            let Some(c) = self.peek() else {
                return self.finish();
            };
            match c {
                ' ' => {
                    self.bump();
                    self.last_was_space = true;
                }
                '\n' => self.newline()?,
                '\r' => {
                    if self.peek_at(1) == Some('\n') {
                        self.bump();
                        self.newline()?;
                    } else {
                        return Err(self.error(
                            "D0011",
                            "A carriage return must be followed by a line feed.",
                            self.here(),
                        ));
                    }
                }
                '\t' => return Err(self.tab_error(None)),
                '/' if self.peek_at(1) == Some('/') => {
                    if self.inside_interpolation() {
                        let start = self.pos();
                        let end = Pos { line: start.line, col: start.col + 2 };
                        return Err(self.error(
                            "D0017",
                            "An interpolation cannot hold a comment.",
                            start.to(end),
                        ));
                    }
                    // Inside brackets a comment may stand alone on its line.
                    let standalone = self.at_line_start;
                    self.comment(standalone)?;
                }
                _ => self.token(c)?,
            }
        }
    }

    fn tab_error(&self, context: Option<&str>) -> Box<Diagnostic> {
        let location = self.here();
        let d = self.error("D0001", "Tabs are not allowed; use spaces.", location);
        match context {
            Some("indent") => d.with_fix(self.fix("Replace the tab with two spaces", location, "  ")),
            Some("text") => d.with_fix(self.fix("Write the tab as `\\t`", location, "\\t")),
            Some("comment") => d.with_fix(self.fix("Replace the tab with a space", location, " ")),
            _ => d,
        }
    }

    /// Reads the indentation of a physical line at bracket depth 0.
    fn line_start(&mut self) -> LexResult<()> {
        let mut column = 0u32;
        loop {
            match self.peek() {
                Some(' ') => {
                    self.bump();
                    column += 1;
                }
                Some('\t') => return Err(self.tab_error(Some("indent"))),
                _ => break,
            }
        }
        self.last_was_space = true;
        match self.peek() {
            None => Ok(()),
            Some('\n') => {
                self.out.blank_lines.push(self.line);
                self.bump();
                Ok(())
            }
            Some('\r') if self.peek_at(1) == Some('\n') => {
                self.out.blank_lines.push(self.line);
                self.bump();
                self.bump();
                Ok(())
            }
            Some('/') if self.peek_at(1) == Some('/') => {
                self.comment(true)?;
                match self.peek() {
                    Some('\n') => {
                        self.bump();
                    }
                    Some('\r') if self.peek_at(1) == Some('\n') => {
                        self.bump();
                        self.bump();
                    }
                    _ => {}
                }
                Ok(())
            }
            Some(_) => {
                self.at_line_start = false;
                let pos = self.pos();
                self.logical_start = Some(pos);
                if self.mode != Mode::Value {
                    self.indentation(column, pos)?;
                }
                Ok(())
            }
        }
    }

    fn indentation(&mut self, column: u32, pos: Pos) -> LexResult<()> {
        let first = !std::mem::replace(&mut self.seen_code, true);
        let top = self.indents.last().copied().unwrap_or(0);
        if first && column != 0 {
            return Err(self.error("D0005", "The first line of a file starts at column 1.", pos.point()));
        }
        if column == top {
            return Ok(());
        }
        if column > top {
            if column != top + 2 {
                return Err(self.error(
                    "D0005",
                    format!(
                        "Indent by two spaces: this line is at column {} but the next level is column {}.",
                        column + 1,
                        top + 3
                    ),
                    pos.point(),
                ));
            }
            self.indents.push(column);
            if self.nesting() > MAX_NESTING {
                return Err(self.error("D0009", "The file nests deeper than 128 levels.", pos.point()));
            }
            self.push_layout(Tok::Indent, pos);
            return Ok(());
        }
        while self.indents.last().is_some_and(|&t| t > column) {
            self.indents.pop();
            self.push_layout(Tok::Dedent, pos);
        }
        if self.indents.last().copied() != Some(column) {
            return Err(self.error(
                "D0006",
                "This line's indentation matches no enclosing line.",
                pos.point(),
            ));
        }
        Ok(())
    }

    fn push_layout(&mut self, tok: Tok, pos: Pos) {
        self.out.tokens.push(Token { tok, start: pos, end: pos, space_before: true, space_after: true });
    }

    fn newline(&mut self) -> LexResult<()> {
        if self.inside_interpolation() {
            return Err(self.error("D0014", "An interpolation must close on its line.", self.here()));
        }
        if self.brackets.is_empty() {
            if self.logical_start.take().is_some() {
                let pos = self.pos();
                self.push_layout(Tok::Newline, pos);
            }
            self.at_line_start = true;
        }
        self.bump();
        self.last_was_space = true;
        Ok(())
    }

    fn finish(&mut self) -> LexResult<()> {
        if self.invalid_utf8 {
            return Err(self.error("D0010", "The file is not valid UTF-8.", self.pos().point()));
        }
        if let Some(&(bracket, pos)) = self.brackets.last() {
            if bracket == Bracket::Interpolation {
                return Err(self.error("D0014", "The text is not closed.", pos.to(self.pos())));
            }
            let end = Pos { line: pos.line, col: pos.col + 1 };
            return Err(self.error("D0007", "This bracket is never closed.", pos.to(end)));
        }
        let pos = self.pos();
        if self.logical_start.take().is_some() {
            self.push_layout(Tok::Newline, pos);
        }
        while self.indents.len() > 1 {
            self.indents.pop();
            self.push_layout(Tok::Dedent, pos);
        }
        self.push_layout(Tok::Eof, pos);
        Ok(())
    }

    /// Reads a comment starting at `//`.
    fn comment(&mut self, standalone: bool) -> LexResult<()> {
        let start = self.pos();
        self.bump();
        self.bump();
        let mut raw = String::new();
        loop {
            match self.peek() {
                None | Some('\n') => break,
                Some('\r') if self.peek_at(1) == Some('\n') => break,
                Some('\r') => {
                    return Err(self.error(
                        "D0011",
                        "A carriage return must be followed by a line feed.",
                        self.here(),
                    ));
                }
                Some('\t') => return Err(self.tab_error(Some("comment"))),
                Some('\u{FEFF}') => {
                    let location = self.here();
                    return Err(self
                        .error("D0010", "A byte-order mark is only allowed inside a text.", location)
                        .with_fix(self.fix("Delete the byte-order mark", location, "")));
                }
                Some(c) if is_escaped(c) => {
                    return Err(self.error(
                        "D0011",
                        format!("A comment cannot hold U+{:04X}; comments have no escapes.", c as u32),
                        self.here(),
                    ));
                }
                Some(c) => {
                    raw.push(c);
                    self.bump();
                }
            }
        }
        let body = raw.strip_prefix(' ').unwrap_or(&raw);
        let text = nfc(body.trim_end_matches(' '));
        if !self.brackets.is_empty() {
            return Err(self.comment_in_brackets(start, standalone, &text));
        }
        self.out.comments.push(Comment { line: start.line, col: start.col - 1, text, standalone });
        self.last_was_space = true;
        Ok(())
    }

    fn comment_in_brackets(&self, start: Pos, standalone: bool, text: &str) -> Box<Diagnostic> {
        let location = start.to(self.pos());
        let d =
            self.error("D0002", "A comment cannot stand inside brackets; write it above the line.", location);
        let Some(line_start) = self.logical_start else {
            return d;
        };
        let indent = " ".repeat(line_start.col.saturating_sub(1) as usize);
        let comment = if text.is_empty() { "//".to_string() } else { format!("// {text}") };
        let insert = Pos { line: line_start.line, col: 1 };
        let removal = if standalone {
            let from = Pos { line: start.line, col: 1 };
            let to = Pos { line: start.line + 1, col: 1 };
            from.to(to)
        } else {
            let mut from = start;
            let mut index = self.i;
            // Walk back over the comment and the spaces before it.
            let comment_len = (self.pos().col - start.col) as usize;
            index = index.saturating_sub(comment_len);
            while index > 0 && self.src.get(index - 1) == Some(&' ') {
                index -= 1;
                from.col -= 1;
            }
            from.to(self.pos())
        };
        d.with_fix(Fix {
            label: "Move the comment above the line".to_string(),
            edits: vec![
                Edit::replace_text(self.file, insert.point(), &format!("{indent}{comment}\n")),
                Edit::replace_text(self.file, removal, ""),
            ],
        })
    }

    fn token(&mut self, c: char) -> LexResult<()> {
        let start = self.pos();
        if self.at_line_start {
            // A line inside brackets: indentation is ignored.
            self.at_line_start = false;
        }
        if self.logical_start.is_none() && self.brackets.is_empty() {
            self.logical_start = Some(start);
        }
        let int_after_dot = std::mem::take(&mut self.int_after_dot);
        match c {
            '$' => {
                self.bump();
                if !self.peek().is_some_and(is_name_start) {
                    return Err(self.error("D0012", "`$` must be followed by a name.", start.to(self.pos())));
                }
                let name = self.read_while(is_name_char);
                self.push(Tok::Var(Rc::from(name.as_str())), start);
            }
            '@' => {
                self.bump();
                match self.peek() {
                    Some('{') => {
                        self.bump();
                        self.open(Bracket::Brace, start)?;
                        self.push(Tok::P(Punct::AtBrace), start);
                    }
                    Some(n) if is_name_start(n) => self.push(Tok::P(Punct::At), start),
                    _ => {
                        return Err(self.error(
                            "D0012",
                            "`@` must be followed by a name or `{`.",
                            start.to(self.pos()),
                        ));
                    }
                }
            }
            '#' => self.color(start)?,
            '"' => {
                if self.inside_interpolation() {
                    return Err(self.error("D0017", "An interpolation cannot hold a text.", self.here()));
                }
                if self.peek_at(1) == Some('"') && self.peek_at(2) == Some('"') {
                    return Err(self.text_block(start));
                }
                self.bump();
                self.text_part(start, true)?;
            }
            '0'..='9' => self.number(start, int_after_dot)?,
            '.' => {
                let after_name = !self.last_was_space
                    && matches!(self.out.tokens.last(), Some(Token { tok: Tok::Name(_), .. }));
                let after_operand = !self.last_was_space
                    && matches!(
                        self.out.tokens.last(),
                        Some(Token {
                            tok: Tok::Name(_)
                                | Tok::Var(_)
                                | Tok::P(Punct::RParen | Punct::RBracket | Punct::RBrace),
                            ..
                        })
                    );
                if self.peek_at(1).is_some_and(|n| n.is_ascii_digit()) && !after_operand {
                    self.bump();
                    let location = start.to(self.pos());
                    return Err(self
                        .error("D0008", "A number cannot start with `.`.", location)
                        .with_fix(self.fix("Write a leading `0`", location, "0.")));
                }
                self.bump();
                self.push(Tok::P(Punct::Dot), start);
                self.int_after_dot = after_name;
            }
            c if is_name_start(c) => {
                let mut name = self.read_while(is_name_char);
                while self.peek() == Some('-') && self.peek_at(1).is_some_and(is_name_char) {
                    self.bump();
                    name.push('-');
                    name.push_str(&self.read_while(is_name_char));
                }
                let pkgref = self.mode == Mode::Package
                    && name == "package"
                    && start.col == 1
                    && self.peek() == Some(' ');
                self.push(Tok::Name(Rc::from(name.as_str())), start);
                if pkgref {
                    self.pkgref()?;
                }
            }
            '(' => self.simple_open(Bracket::Paren, Punct::LParen, start)?,
            '[' => self.simple_open(Bracket::Square, Punct::LBracket, start)?,
            '{' => self.simple_open(Bracket::Brace, Punct::LBrace, start)?,
            ')' => self.close(Bracket::Paren, Punct::RParen, start)?,
            ']' => self.close(Bracket::Square, Punct::RBracket, start)?,
            '}' => {
                if self.in_interpolation() {
                    self.brackets.pop();
                    self.bump();
                    self.text_part(start, false)?;
                } else {
                    self.close(Bracket::Brace, Punct::RBrace, start)?;
                }
            }
            ',' => self.punct(1, Punct::Comma, start),
            ':' => {
                if self.peek_at(1) == Some(':') {
                    self.punct(2, Punct::ColonColon, start)
                } else {
                    self.punct(1, Punct::Colon, start)
                }
            }
            '?' => {
                if self.peek_at(1) == Some('?') {
                    self.punct(2, Punct::QuestionQuestion, start)
                } else {
                    self.punct(1, Punct::Question, start)
                }
            }
            '-' => {
                if self.peek_at(1) == Some('>') {
                    self.punct(2, Punct::Arrow, start)
                } else {
                    self.punct(1, Punct::Minus, start)
                }
            }
            '|' => self.punct(1, Punct::Pipe, start),
            '=' => {
                if self.peek_at(1) == Some('=') {
                    self.punct(2, Punct::EqEq, start)
                } else {
                    self.punct(1, Punct::Assign, start)
                }
            }
            '!' => {
                if self.peek_at(1) == Some('=') {
                    self.punct(2, Punct::NotEq, start)
                } else {
                    return Err(self.error("D0012", "`!` is only written as part of `!=`.", self.here()));
                }
            }
            '<' => {
                if self.peek_at(1) == Some('=') {
                    self.punct(2, Punct::Le, start)
                } else {
                    self.punct(1, Punct::Lt, start)
                }
            }
            '>' => {
                if self.peek_at(1) == Some('=') {
                    self.punct(2, Punct::Ge, start)
                } else {
                    self.punct(1, Punct::Gt, start)
                }
            }
            '+' => self.punct(1, Punct::Plus, start),
            '*' => self.punct(1, Punct::Star, start),
            '/' => self.punct(1, Punct::Slash, start),
            '\u{FEFF}' => {
                let location = self.here();
                return Err(self
                    .error("D0010", "A byte-order mark is only allowed inside a text.", location)
                    .with_fix(self.fix("Delete the byte-order mark", location, "")));
            }
            ';' | '\\' | '`' | '~' | '^' | '&' | '\'' | '%' => {
                return Err(self.error("D0012", format!("Unexpected character `{c}`."), self.here()));
            }
            c => {
                let message = if c.is_ascii() {
                    format!("Control character U+{:04X} is not allowed here.", c as u32)
                } else {
                    format!("`{c}` (U+{:04X}) is only allowed inside a text or a comment.", c as u32)
                };
                return Err(self.error("D0011", message, self.here()));
            }
        }
        Ok(())
    }

    fn read_while(&mut self, keep: fn(char) -> bool) -> String {
        let mut text = String::new();
        while let Some(c) = self.peek().filter(|&c| keep(c)) {
            text.push(c);
            self.bump();
        }
        text
    }

    fn punct(&mut self, length: usize, punct: Punct, start: Pos) {
        for _ in 0..length {
            self.bump();
        }
        self.push(Tok::P(punct), start);
    }

    fn open(&mut self, bracket: Bracket, start: Pos) -> LexResult<()> {
        self.brackets.push((bracket, start));
        if self.nesting() > MAX_NESTING {
            let end = Pos { line: start.line, col: start.col + 1 };
            return Err(self.error("D0009", "The value nests deeper than 128 levels.", start.to(end)));
        }
        Ok(())
    }

    fn simple_open(&mut self, bracket: Bracket, punct: Punct, start: Pos) -> LexResult<()> {
        self.bump();
        self.open(bracket, start)?;
        self.push(Tok::P(punct), start);
        Ok(())
    }

    fn close(&mut self, bracket: Bracket, punct: Punct, start: Pos) -> LexResult<()> {
        match self.brackets.last() {
            Some(&(open, _)) if open == bracket => {
                self.brackets.pop();
                self.bump();
                self.push(Tok::P(punct), start);
                Ok(())
            }
            _ => Err(self.error("D0007", format!("`{}` closes no open bracket.", punct.text()), self.here())),
        }
    }

    fn pkgref(&mut self) -> LexResult<()> {
        while self.peek() == Some(' ') {
            self.bump();
        }
        self.last_was_space = true;
        let start = self.pos();
        let mut text = String::new();
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\n' || c == '\r' || (c == '/' && self.peek_at(1) == Some('/')) {
                break;
            }
            if c == '\t' {
                return Err(self.tab_error(None));
            }
            text.push(c);
            self.bump();
        }
        if !is_pkgref(&text) {
            return Err(self.error(
                "D6103",
                "A package is named `owner/name`, each part lowercase letters, digits and single hyphens, at most 64 characters.",
                start.to(self.pos()),
            ));
        }
        self.push(Tok::PkgRef(Rc::from(text.as_str())), start);
        Ok(())
    }

    fn color(&mut self, start: Pos) -> LexResult<()> {
        self.bump();
        let run = self.read_while(is_name_char);
        let valid = matches!(run.len(), 3 | 4 | 6 | 8) && run.chars().all(|c| c.is_ascii_hexdigit());
        if !valid {
            return Err(self.error(
                "D0013",
                "A color is `#` and 3, 4, 6 or 8 hex digits.",
                start.to(self.pos()),
            ));
        }
        let digits: Vec<u8> = run.chars().filter_map(|c| c.to_digit(16)).map(|d| d as u8).collect();
        let channel = |i: usize, short: bool| -> u8 {
            let get = |k: usize| digits.get(k).copied().unwrap_or(0);
            if short { get(i) * 17 } else { get(2 * i) * 16 + get(2 * i + 1) }
        };
        let short = digits.len() <= 4;
        let alpha = digits.len() == 4 || digits.len() == 8;
        let color = Color {
            r: channel(0, short),
            g: channel(1, short),
            b: channel(2, short),
            a: if alpha { channel(3, short) } else { 255 },
        };
        self.push(Tok::Color(color), start);
        Ok(())
    }

    fn number(&mut self, start: Pos, int_only: bool) -> LexResult<()> {
        let int = self.read_while(|c| c.is_ascii_digit());
        let leading_zero = int.len() > 1 && int.starts_with('0');
        let mut frac = String::new();
        if !int_only && self.peek() == Some('.') {
            if self.peek_at(1).is_some_and(|c| c.is_ascii_digit()) {
                self.bump();
                frac = self.read_while(|c| c.is_ascii_digit());
            } else {
                let dot = self.here();
                self.bump();
                let location = start.to(self.pos());
                return Err(self
                    .error("D0008", "A number cannot end with `.`.", location)
                    .with_fix(self.fix("Remove the `.`", dot, "")));
            }
        }
        if leading_zero {
            let location = start.to(self.pos());
            let trimmed = int.trim_start_matches('0');
            let whole = if trimmed.is_empty() { "0" } else { trimmed };
            let fixed = if frac.is_empty() { whole.to_string() } else { format!("{whole}.{frac}") };
            return Err(self
                .error("D0008", "A number cannot have leading zeros.", location)
                .with_fix(self.fix(format!("Write `{fixed}`"), location, &fixed)));
        }
        let exponent = matches!(self.peek(), Some('e' | 'E'))
            && (self.peek_at(1).is_some_and(|c| c.is_ascii_digit())
                || (matches!(self.peek_at(1), Some('+' | '-'))
                    && self.peek_at(2).is_some_and(|c| c.is_ascii_digit())));
        if exponent {
            self.bump();
            self.bump();
            self.read_while(|c| c.is_ascii_digit());
            return Err(self.error(
                "D0008",
                "Numbers are written without an exponent.",
                start.to(self.pos()),
            ));
        }
        if self.peek() == Some('_') && self.peek_at(1).is_some_and(|c| c.is_ascii_digit()) {
            self.read_while(|c| c.is_ascii_digit() || c == '_');
            return Err(self.error(
                "D0008",
                "Numbers are written without digit separators.",
                start.to(self.pos()),
            ));
        }
        let mut unit = Unit::None;
        let mut factor = 1;
        let mut shift = 0;
        if !int_only {
            match self.peek() {
                Some('%') => {
                    self.bump();
                    unit = Unit::Percent;
                    if self.peek().is_some_and(is_name_char) {
                        let suffix = format!("%{}", self.read_while(is_name_char));
                        return Err(self.unit_error(start, &int, &frac, &suffix));
                    }
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    let suffix = self.read_while(is_name_char);
                    (unit, factor, shift) = match suffix.as_str() {
                        "fr" => (Unit::Fraction, 1, 0),
                        "ms" => (Unit::Duration, 1, 0),
                        "s" => (Unit::Duration, 1, 3),
                        "min" => (Unit::Duration, 6, 4),
                        "h" => (Unit::Duration, 36, 5),
                        "deg" => (Unit::Angle, 1, 0),
                        _ => return Err(self.unit_error(start, &int, &frac, &suffix)),
                    };
                }
                _ => {}
            }
        }
        let text = self.src.get(self.char_index_of(start)..self.i).map(|s| s.iter().collect::<String>());
        let Some(value) = decimal_value(&int, &frac, factor, shift) else {
            return Err(self.error("D0008", "The number is too large.", start.to(self.pos())));
        };
        let is_int = frac.is_empty() && unit == Unit::None;
        self.push(
            Tok::Number { value, unit, int: is_int, text: Rc::from(text.unwrap_or_default().as_str()) },
            start,
        );
        Ok(())
    }

    /// The source index of `pos` on the current line.
    fn char_index_of(&self, pos: Pos) -> usize {
        self.i - (self.col - pos.col) as usize
    }

    fn unit_error(&self, start: Pos, int: &str, frac: &str, suffix: &str) -> Box<Diagnostic> {
        let location = start.to(self.pos());
        let number = decimal_text(int, frac, 1);
        let d = self.error(
            "D0004",
            format!("`{suffix}` is not a unit; units are `%`, `fr`, `ms`, `s`, `min`, `h` and `deg`."),
            location,
        );
        let replacement = match suffix {
            "px" => Some(number),
            "sec" | "secs" | "second" | "seconds" => Some(format!("{number}s")),
            "msec" | "msecs" | "millisecond" | "milliseconds" => Some(format!("{number}ms")),
            "mins" | "minute" | "minutes" => Some(format!("{number}min")),
            "hr" | "hrs" | "hour" | "hours" => Some(format!("{number}h")),
            "degs" | "degree" | "degrees" => Some(format!("{number}deg")),
            "turn" | "turns" => Some(format!("{}deg", decimal_text(int, frac, 360))),
            _ => None,
        };
        match replacement {
            Some(text) => d.with_fix(self.fix(format!("Write `{text}`"), location, &text)),
            None => d,
        }
    }

    fn text_block(&self, start: Pos) -> Box<Diagnostic> {
        let end = Pos { line: start.line, col: start.col + 3 };
        let d = self.error(
            "D0018",
            "Text blocks are not part of language 1; write one text with `\\n`.",
            start.to(end),
        );
        // The fix joins the block's lines into one text when the block closes.
        let body_start = self.i + 3;
        let rest = self.src.get(body_start..).unwrap_or(&[]);
        let close = (0..rest.len()).find(|&k| rest.get(k..k + 3) == Some(&['"', '"', '"']));
        let Some(close) = close else {
            return d;
        };
        let body: String = rest.get(..close).unwrap_or(&[]).iter().collect();
        let body = body.strip_prefix('\n').or_else(|| body.strip_prefix("\r\n")).unwrap_or(&body);
        let mut text = String::from("\"");
        for c in body.chars() {
            match c {
                '\\' => text.push_str("\\\\"),
                '"' => text.push_str("\\\""),
                '{' => text.push_str("\\{"),
                '}' => text.push_str("\\}"),
                '\n' => text.push_str("\\n"),
                '\r' => {}
                '\t' => text.push_str("\\t"),
                c => text.push(c),
            }
        }
        text.push('"');
        let mut end = start;
        for c in rest.get(..close + 3).unwrap_or(&[]).iter().chain(['"', '"', '"'].iter()) {
            if *c == '\n' {
                end.line += 1;
                end.col = 1;
            } else {
                end.col += 1;
            }
        }
        d.with_fix(self.fix("Write one text", start.to(end), &text))
    }

    /// Reads literal characters of a text up to `"` or `{`.
    fn text_part(&mut self, start: Pos, first: bool) -> LexResult<()> {
        let mut literal = String::new();
        loop {
            let Some(c) = self.peek() else {
                if self.invalid_utf8 {
                    return Err(self.error("D0010", "The file is not valid UTF-8.", self.pos().point()));
                }
                return Err(self.error("D0014", "The text is not closed.", start.to(self.pos())));
            };
            match c {
                '"' => {
                    self.bump();
                    let text = Rc::from(nfc(&literal).as_str());
                    self.push(if first { Tok::Text(text) } else { Tok::TextTail(text) }, start);
                    return Ok(());
                }
                '\\' => literal.push(self.escape()?),
                '{' => {
                    let brace = self.pos();
                    let mut k = 1;
                    while self.peek_at(k) == Some(' ') {
                        k += 1;
                    }
                    if self.peek_at(k) == Some('}') {
                        let end = Pos { line: brace.line, col: brace.col + k as u32 + 1 };
                        return Err(self.error("D0017", "An interpolation cannot be empty.", brace.to(end)));
                    }
                    self.bump();
                    let text = Rc::from(nfc(&literal).as_str());
                    self.push(if first { Tok::TextHead(text) } else { Tok::TextMid(text) }, start);
                    self.open(Bracket::Interpolation, brace)?;
                    self.last_was_space = false;
                    return Ok(());
                }
                '}' => {
                    let location = self.here();
                    return Err(self
                        .error("D0016", "Write `}` in a text as `\\}`.", location)
                        .with_fix(self.fix("Write `\\}`", location, "\\}")));
                }
                '\n' => {
                    return Err(self.error(
                        "D0014",
                        "The text is not closed on its line.",
                        start.to(self.pos()),
                    ));
                }
                '\r' if self.peek_at(1) == Some('\n') => {
                    return Err(self.error(
                        "D0014",
                        "The text is not closed on its line.",
                        start.to(self.pos()),
                    ));
                }
                '\r' => {
                    return Err(self.error(
                        "D0011",
                        "A carriage return must be followed by a line feed.",
                        self.here(),
                    ));
                }
                '\t' => return Err(self.tab_error(Some("text"))),
                c => {
                    literal.push(c);
                    self.bump();
                }
            }
        }
    }

    fn escape(&mut self) -> LexResult<char> {
        let start = self.pos();
        self.bump();
        let bad = |lexer: &Self| {
            lexer.error(
                "D0015",
                "Valid escapes are `\\\"`, `\\\\`, `\\{`, `\\}`, `\\n`, `\\t` and `\\u{…}`.",
                start.to(lexer.pos()),
            )
        };
        let Some(c) = self.peek() else {
            return Err(bad(self));
        };
        let simple = match c {
            '"' => Some('"'),
            '\\' => Some('\\'),
            '{' => Some('{'),
            '}' => Some('}'),
            'n' => Some('\n'),
            't' => Some('\t'),
            _ => None,
        };
        if let Some(value) = simple {
            self.bump();
            return Ok(value);
        }
        if c != 'u' || self.peek_at(1) != Some('{') {
            if c != '\n' && c != '\r' {
                self.bump();
            }
            return Err(bad(self));
        }
        self.bump();
        self.bump();
        let digits = self.read_while(|c| c.is_ascii_hexdigit());
        if self.peek() != Some('}') || digits.is_empty() || digits.len() > 6 {
            return Err(bad(self));
        }
        self.bump();
        u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32).ok_or_else(|| {
            self.error("D0015", "`\\u{…}` must name a Unicode scalar value.", start.to(self.pos()))
        })
    }
}

/// `owner/name`: each part `[a-z0-9]+(-[a-z0-9]+)*`, at most 64 characters
/// (PKGREF, 01 §5).
pub fn is_pkgref(text: &str) -> bool {
    let Some((owner, name)) = text.split_once('/') else {
        return false;
    };
    is_package_part(owner) && is_package_part(name)
}

pub(crate) fn is_package_part(part: &str) -> bool {
    part.len() <= 64
        && !part.is_empty()
        && part.split('-').all(|piece| {
            !piece.is_empty() && piece.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// `MAJOR.MINOR.PATCH` (or `MAJOR.MINOR` with `parts` 2): decimal, no
/// leading zeros, nothing else (02 §5.3).
pub(crate) fn is_version(text: &str, parts: usize) -> bool {
    let pieces: Vec<&str> = text.split('.').collect();
    pieces.len() == parts
        && pieces.iter().all(|p| {
            !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && (*p == "0" || !p.starts_with('0'))
        })
}

/// A pin `owner/name@x.y.z` (02 §6.1).
pub(crate) fn is_pin(pin: &str) -> bool {
    let Some((id, version)) = pin.split_once('@') else { return false };
    is_pkgref(id) && is_version(version, 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex_str(src: &str) -> Lexed {
        let chars: Vec<char> = src.chars().collect();
        lex(&chars, false, "t.dsn", Mode::File, 1)
    }

    fn kinds(src: &str) -> Vec<Tok> {
        let lexed = lex_str(src);
        assert!(lexed.error.is_none(), "{:?}", lexed.error);
        lexed.tokens.into_iter().map(|t| t.tok).collect()
    }

    fn error(src: &str) -> Diagnostic {
        *lex_str(src).error.unwrap_or_else(|| panic!("no error for {src:?}"))
    }

    #[test]
    fn nothing_textual_inside_an_interpolation_even_in_brackets() {
        assert_eq!(error("a.b: \"{trim(\"a\")}\"\n").code, "D0017");
        assert_eq!(error("a.b: \"{[\"a\"]}\"\n").code, "D0017");
        assert_eq!(error("a.b: \"{f(1 // no\n").code, "D0017");
        assert_eq!(error("a.b: \"{f(1,\n2)}\"\n").code, "D0014");
        assert!(lex_str("a.b: \"{f({ x: 1 }.x)}\"\n").error.is_none());
    }

    #[test]
    fn names_with_hyphens_and_vars() {
        let toks = kinds("focus-visible $a-1 x-1");
        assert_eq!(toks[0], Tok::Name("focus-visible".into()));
        assert_eq!(toks[1], Tok::Var("a".into()));
        assert_eq!(toks[2], Tok::P(Punct::Minus));
        assert!(matches!(toks[3], Tok::Number { value, .. } if value == 1.0));
        assert_eq!(toks[4], Tok::Name("x-1".into()));
    }

    #[test]
    fn numbers_and_units() {
        let toks = kinds("1.5s 3min 1h 200ms 50% 1fr 180deg 0.5");
        let values: Vec<(f64, Unit)> = toks
            .iter()
            .filter_map(|t| match t {
                Tok::Number { value, unit, .. } => Some((*value, *unit)),
                _ => None,
            })
            .collect();
        assert_eq!(
            values,
            vec![
                (1500.0, Unit::Duration),
                (180000.0, Unit::Duration),
                (3600000.0, Unit::Duration),
                (200.0, Unit::Duration),
                (50.0, Unit::Percent),
                (1.0, Unit::Fraction),
                (180.0, Unit::Angle),
                (0.5, Unit::None),
            ]
        );
    }

    #[test]
    fn number_errors_and_fixes() {
        let d = error(".5");
        assert_eq!(d.code, "D0008");
        assert_eq!(d.fixes[0].edits[0].value.as_deref(), Some("0."));
        let d = error("5.");
        assert_eq!(d.code, "D0008");
        let d = error("007");
        assert_eq!(d.fixes[0].edits[0].value.as_deref(), Some("7"));
        assert_eq!(error("1e5").code, "D0008");
        assert_eq!(error("1_000").code, "D0008");
        let d = error("12px");
        assert_eq!(d.code, "D0004");
        assert_eq!(d.fixes[0].edits[0].value.as_deref(), Some("12"));
        assert_eq!(error("2sec").fixes[0].edits[0].value.as_deref(), Some("2s"));
        assert_eq!(error("1turn").fixes[0].edits[0].value.as_deref(), Some("360deg"));
        assert_eq!(error("0.25turn").fixes[0].edits[0].value.as_deref(), Some("90deg"));
    }

    #[test]
    fn dotted_int_after_name() {
        let toks = kinds("space.4");
        assert_eq!(toks[0], Tok::Name("space".into()));
        assert_eq!(toks[1], Tok::P(Punct::Dot));
        assert!(matches!(toks[2], Tok::Number { int: true, value, .. } if value == 4.0));
    }

    #[test]
    fn colors() {
        let toks = kinds("#fff #0D99FF #0000001A #FFF8");
        assert_eq!(toks[0], Tok::Color(Color { r: 255, g: 255, b: 255, a: 255 }));
        assert_eq!(toks[1], Tok::Color(Color { r: 0x0D, g: 0x99, b: 0xFF, a: 255 }));
        assert_eq!(toks[2], Tok::Color(Color { r: 0, g: 0, b: 0, a: 0x1A }));
        assert_eq!(toks[3], Tok::Color(Color { r: 255, g: 255, b: 255, a: 0x88 }));
        assert_eq!(error("#12345").code, "D0013");
        assert_eq!(error("#FFFG").code, "D0013");
    }

    #[test]
    fn texts_and_interpolation() {
        let toks = kinds(r#""a{$x}b{1}c" "q\"\\\{\}\n\t\u{41}""#);
        assert_eq!(toks[0], Tok::TextHead("a".into()));
        assert_eq!(toks[1], Tok::Var("x".into()));
        assert_eq!(toks[2], Tok::TextMid("b".into()));
        assert_eq!(toks[4], Tok::TextTail("c".into()));
        assert_eq!(toks[5], Tok::Text("q\"\\{}\n\tA".into()));
        assert_eq!(error("\"a}\"").code, "D0016");
        assert_eq!(error("\"a").code, "D0014");
        assert_eq!(error("\"{}\"").code, "D0017");
        assert_eq!(error("\"{ \"x\" }\"").code, "D0017");
        assert_eq!(error("\"\\q\"").code, "D0015");
        assert_eq!(error("\"\\u{D800}\"").code, "D0015");
        assert_eq!(error("\"\"\"x\"\"\"").code, "D0018");
        assert_eq!(error("\"{f(}\"").code, "D0007");
    }

    #[test]
    fn indentation() {
        let toks = kinds("a\n  b\n    c\nd\n");
        let layout: Vec<&Tok> = toks.iter().filter(|t| matches!(t, Tok::Indent | Tok::Dedent)).collect();
        assert_eq!(layout.len(), 4);
        assert_eq!(error("a\n   b").code, "D0005");
        assert_eq!(error("  a").code, "D0005");
        assert_eq!(error("a\n  b\n    c\n x").code, "D0006");
        assert_eq!(error("a\n\tb").code, "D0001");
    }

    #[test]
    fn brackets_ignore_lines() {
        let toks = kinds("a: [\n1,\n    2,\n]\n");
        assert!(!toks.iter().any(|t| matches!(t, Tok::Indent)));
        assert_eq!(toks.iter().filter(|t| matches!(t, Tok::Newline)).count(), 1);
        assert_eq!(error("a: [1)").code, "D0007");
        assert_eq!(error("a: [1").code, "D0007");
    }

    #[test]
    fn comments() {
        let lexed = lex_str("// head\n\nthing a // eol\n  //  two\n  //\n");
        assert!(lexed.error.is_none());
        let texts: Vec<(&str, bool)> =
            lexed.comments.iter().map(|c| (c.text.as_str(), c.standalone)).collect();
        assert_eq!(texts, vec![("head", true), ("eol", false), (" two", true), ("", true)]);
        assert_eq!(lexed.blank_lines, vec![2]);
        let d = error("a: [ // x\n]");
        assert_eq!(d.code, "D0002");
        assert_eq!(d.fixes[0].edits.len(), 2);
        assert_eq!(error("// a\u{200B}").code, "D0011");
        assert_eq!(error("\"{a // x}\"").code, "D0017");
    }

    #[test]
    fn forbidden_characters() {
        assert_eq!(error("a; b").code, "D0012");
        assert_eq!(error("a ! b").code, "D0012");
        assert_eq!(error("$ a").code, "D0012");
        assert_eq!(error("@ a").code, "D0012");
        assert_eq!(error("é").code, "D0011");
        assert_eq!(error("a\rb").code, "D0011");
        assert_eq!(error("\u{FEFF}a").code, "D0010");
        assert!(lex_str("\"\u{FEFF}\u{200B}\"").error.is_none());
    }

    #[test]
    fn pkgref() {
        let chars: Vec<char> = "package acme/chat-app\n".chars().collect();
        let lexed = lex(&chars, false, "package.dsn", Mode::Package, 3);
        assert!(lexed.error.is_none());
        assert_eq!(lexed.tokens[1].tok, Tok::PkgRef("acme/chat-app".into()));
        assert_eq!(lexed.tokens[1].start, Pos { line: 3, col: 9 });
        let chars: Vec<char> = "package 3d-tools/x\n".chars().collect();
        assert!(lex(&chars, false, "package.dsn", Mode::Package, 1).error.is_none());
        let chars: Vec<char> = "package Acme/x\n".chars().collect();
        assert_eq!(lex(&chars, false, "package.dsn", Mode::Package, 1).error.map(|d| d.code), Some("D6103"));
    }

    #[test]
    fn minus_spacing_is_recorded() {
        let lexed = lex_str("$w-1 a - b -c");
        let minus: Vec<(bool, bool)> = lexed
            .tokens
            .iter()
            .filter(|t| t.tok == Tok::P(Punct::Minus))
            .map(|t| (t.space_before, t.space_after))
            .collect();
        assert_eq!(minus, vec![(false, false), (true, true), (true, false)]);
    }
}
