//! The parser (spec 01 §6–§7): a hand-written recursive-descent parser that
//! reads each file in one pass and builds its document in normal form.

pub(crate) mod expr;

use std::collections::BTreeMap;
use std::rc::Rc;

use super::BoxedDiagnostic;
use super::document::{
    Axis, CanvasPlacement, Collection, Contract, DesignPage, Field, File, FileKind, FileNote, Group,
    LineNote, Manifest, Member, MemberDecl, ModeValue, Note, Param, Rename, Sample, Scope, Section, Thing,
    ThingId, ThingTree, TokenMeta, TypeDecl, TypeFile, Use, VarEntry,
};
use super::lexer::{self, Lexed, MAX_NESTING, Mode, Pos, Punct, Tok, Token};
use super::notes::Notes;
use super::order::{sort_members, sort_properties};
use crate::diag::{Diagnostic, Edit, Fix, Location, Related};
use crate::value::Value;

pub(crate) type PResult<T> = Result<T, Box<Diagnostic>>;

/// Recursion of the parser's own functions deeper than this is D0009. It
/// only guards the stack: canonical text never gets near it, since every
/// counted level stands for a node or a bracket (spec 01 §2 item 8).
const MAX_RECURSION: usize = 256;

pub(crate) struct Parser<'a> {
    toks: Vec<Token>,
    pos: usize,
    file: &'a str,
    lex_error: Option<Box<Diagnostic>>,
    notes: Notes,
    /// Indentation level of the current line.
    indent: usize,
    recursion: usize,
    /// Inside key arguments, where holes are D0102.
    in_key_args: bool,
}

fn loc(token: &Token) -> Location {
    token.start.to(token.end)
}

pub(crate) fn note(before: Vec<String>, after: Option<String>, end: Vec<String>) -> Option<Note> {
    let note = Note { before, after, end };
    (!note.is_empty()).then_some(note)
}

pub(crate) fn line_note(before: Vec<String>, after: Option<String>) -> Option<LineNote> {
    let note = LineNote { before, after };
    (!note.is_empty()).then_some(note)
}

pub(crate) fn file_note(head: Vec<String>, tail: Vec<String>) -> Option<FileNote> {
    let note = FileNote { head, tail };
    (!note.is_empty()).then_some(note)
}

const DECLARATION_HEADS: [&str; 8] =
    ["thing", "page", "type", "data", "action", "variables", "sample", "package"];

impl<'a> Parser<'a> {
    pub(crate) fn new(lexed: Lexed, file: &'a str, has_head: bool) -> Self {
        let Lexed { tokens, comments, blank_lines, error } = lexed;
        Parser {
            toks: tokens,
            pos: 0,
            file,
            lex_error: error,
            notes: Notes::new(comments, blank_lines, has_head),
            indent: 0,
            recursion: 0,
            in_key_args: false,
        }
    }

    // ---- Tokens ----------------------------------------------------------

    fn peek(&self) -> &Token {
        self.peek_n(0)
    }

    fn peek_n(&self, n: usize) -> &Token {
        let index = (self.pos + n).min(self.toks.len().saturating_sub(1));
        // The lexer always ends the list with `Eof` or `Error`.
        &self.toks[index]
    }

    fn bump(&mut self) -> Token {
        let token = self.peek().clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        token
    }

    fn prev(&self) -> &Token {
        &self.toks[self.pos.saturating_sub(1)]
    }

    fn at(&self, punct: Punct) -> bool {
        self.peek().tok == Tok::P(punct)
    }

    fn at_n(&self, n: usize, punct: Punct) -> bool {
        self.peek_n(n).tok == Tok::P(punct)
    }

    fn word_at(&self, n: usize) -> Option<&str> {
        match &self.peek_n(n).tok {
            Tok::Name(name) => Some(name),
            _ => None,
        }
    }

    fn at_word(&self, word: &str) -> bool {
        self.word_at(0) == Some(word)
    }

    fn error(&self, code: &'static str, message: impl Into<String>, location: Location) -> Box<Diagnostic> {
        Box::new(Diagnostic::new(code, message).in_file(self.file).at(location))
    }

    fn fix(&self, label: impl Into<String>, edits: Vec<(Location, String)>) -> Fix {
        Fix {
            label: label.into(),
            edits: edits.into_iter().map(|(l, t)| Edit::replace_text(self.file, l, &t)).collect(),
        }
    }

    /// The diagnostic for the current token when nothing here accepts it.
    fn unexpected(&self, expected: &str) -> Box<Diagnostic> {
        let token = self.peek();
        match &token.tok {
            Tok::Error => {
                self.lex_error.clone().unwrap_or_else(|| self.error("D0102", "Unexpected text.", loc(token)))
            }
            Tok::Name(name) if &**name == "else" => {
                self.error("D0104", "This `else` follows no `if … then` item.", loc(token))
            }
            Tok::P(Punct::Arrow) => self.error(
                "D0109",
                "A lambda is only written as a direct argument of a function call.",
                loc(token),
            ),
            tok => self.error("D0102", format!("Expected {expected}, found {}.", describe(tok)), loc(token)),
        }
    }

    fn expect(&mut self, punct: Punct) -> PResult<Token> {
        if self.at(punct) { Ok(self.bump()) } else { Err(self.unexpected(&format!("`{}`", punct.text()))) }
    }

    fn expect_word(&mut self, word: &str) -> PResult<Token> {
        if self.at_word(word) { Ok(self.bump()) } else { Err(self.unexpected(&format!("`{word}`"))) }
    }

    fn expect_name(&mut self, what: &str) -> PResult<(Rc<str>, Token)> {
        match &self.peek().tok {
            Tok::Name(name) => {
                let name = name.clone();
                Ok((name, self.bump()))
            }
            _ => Err(self.unexpected(what)),
        }
    }

    fn expect_var(&mut self) -> PResult<(Rc<str>, Token)> {
        match &self.peek().tok {
            Tok::Var(name) => {
                let name = name.clone();
                Ok((name, self.bump()))
            }
            _ => Err(self.unexpected("a `$` name")),
        }
    }

    /// Runs `f` one nesting level deeper.
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        self.recursion += 1;
        if self.indent + self.recursion > MAX_RECURSION {
            let token = self.peek();
            return Err(self.error("D0009", "The value nests deeper than 128 levels.", loc(token)));
        }
        let result = f(self);
        self.recursion -= 1;
        result
    }

    /// D0009 when a value at the current line nests deeper than the limit.
    fn check_depth(&self, value: &Value, at: &Token) -> PResult<()> {
        let budget = MAX_NESTING.saturating_sub(self.indent);
        if super::normal::depth_exceeds(value, budget) {
            return Err(self.error("D0009", "The value nests deeper than 128 levels.", loc(at)));
        }
        Ok(())
    }

    // ---- Lines and notes -------------------------------------------------

    /// The first token of the next logical line, skipping layout tokens.
    fn next_code(&self) -> &Token {
        let mut n = 0;
        while matches!(self.peek_n(n).tok, Tok::Indent | Tok::Dedent) {
            n += 1;
        }
        self.peek_n(n)
    }

    /// Places the comments above the next logical line.
    fn line_start(&mut self) {
        let next = self.next_code();
        let position = match next.tok {
            Tok::Eof | Tok::Error => None,
            _ => Some((next.start.line, next.start.col - 1)),
        };
        self.notes.flush(position);
    }

    /// Ends a logical line: its end-of-line comment is returned. A line
    /// that can own a body opens a note frame at `body` (its 0-based
    /// column); any other line must not be followed by an indented line.
    fn end_line(&mut self, body: Option<u32>) -> PResult<Option<String>> {
        if !matches!(self.peek().tok, Tok::Newline) {
            return Err(self.unexpected("the end of the line"));
        }
        let line = self.bump().start.line;
        let after = self.notes.take_after(line);
        if let Some(col) = body {
            self.notes.open(col);
        }
        self.line_start();
        if body.is_none() && matches!(self.peek().tok, Tok::Indent) {
            let token = self.next_code();
            return Err(self.error(
                "D0119",
                "Only a line that can own a body can have indented lines under it.",
                loc(token),
            ));
        }
        Ok(after)
    }

    /// Parses an optional indented body, one `line` call per line.
    fn body(&mut self, mut line: impl FnMut(&mut Self) -> PResult<()>) -> PResult<()> {
        if !matches!(self.peek().tok, Tok::Indent) {
            return Ok(());
        }
        self.bump();
        self.indent += 1;
        loop {
            match self.peek().tok {
                Tok::Dedent => {
                    self.bump();
                    break;
                }
                Tok::Eof => break,
                Tok::Error => return Err(self.unexpected("a line")),
                _ => line(self)?,
            }
        }
        self.indent -= 1;
        Ok(())
    }

    fn duplicate(&self, what: &str, name: &str, first: Location, at: Location) -> Box<Diagnostic> {
        self.error("D0106", format!("The {what} `{name}` is written twice."), at).with_related(Related {
            message: "First written here.".to_string(),
            file: self.file.to_string(),
            location: Some(first),
            identity: None,
        })
    }

    /// D0106 with a fix that deletes the later line.
    fn duplicate_line(&self, what: &str, name: &str, first: Location, head: &Token) -> Box<Diagnostic> {
        let line = head.start.line;
        let removal = Pos { line, col: 1 }.to(Pos { line: self.prev().start.line + 1, col: 1 });
        self.duplicate(what, name, first, loc(head))
            .with_fix(self.fix(format!("Delete the second `{name}`"), vec![(removal, String::new())]))
    }

    // ---- Files -----------------------------------------------------------

    /// Starts a file: places its head comments; `None` for an empty file.
    fn start_file(&mut self, kind: FileKind) -> PResult<Option<()>> {
        self.line_start();
        match &self.peek().tok {
            Tok::Eof => Ok(None),
            Tok::Error => Err(self.unexpected("a declaration")),
            Tok::Name(name) if &**name == "desen" && kind != FileKind::Package => {
                Err(self.error("D0114", "Only `package.dsn` starts with `desen N`.", loc(self.peek())))
            }
            _ => Ok(Some(())),
        }
    }

    fn empty_file(&self) -> Box<Diagnostic> {
        Box::new(
            Diagnostic::new("D6006", "The file has no declaration.")
                .in_file(self.file)
                .at(self.peek().start.point()),
        )
    }

    /// The error for a line at file level that is not this file's
    /// declaration.
    fn misplaced_declaration(&self, kind: FileKind) -> Box<Diagnostic> {
        let token = self.peek();
        if self.at_word("desen") {
            return self.error(
                "D0114",
                "The `desen N` header is the first line of `package.dsn` only.",
                loc(token),
            );
        }
        match self.word_at(0).filter(|w| DECLARATION_HEADS.contains(w)) {
            Some(word) => self.error(
                "D6002",
                format!("A `{word}` declaration does not belong in {}.", kind_description(kind)),
                loc(token),
            ),
            None => self.error(
                "D0105",
                format!("This line does not belong at the top of {}.", kind_description(kind)),
                loc(token),
            ),
        }
    }

    pub(crate) fn file(&mut self, kind: FileKind) -> PResult<File> {
        match kind {
            FileKind::Package => self.package_file(),
            FileKind::Contract | FileKind::Types => self.declarations_file(kind),
            FileKind::Variables => self.variables_file(),
            FileKind::Sample => self.sample_file(),
            FileKind::Page => self.page_file(),
            FileKind::Screen | FileKind::Template => self.thing_file(kind),
        }
    }

    fn finish_single(&mut self, kind: FileKind) -> PResult<()> {
        match self.peek().tok {
            Tok::Eof => Ok(()),
            _ => Err(self.misplaced_declaration(kind)),
        }
    }

    fn page_file(&mut self) -> PResult<File> {
        if self.start_file(FileKind::Page)?.is_none() {
            return Err(self.empty_file());
        }
        if !(self.at_word("page") && matches!(self.peek_n(1).tok, Tok::Name(_))) {
            return Err(self.misplaced_declaration(FileKind::Page));
        }
        let head_notes = self.notes.head();
        let before = self.notes.take_before();
        let head = self.bump();
        let (name, _) = self.expect_name("a page name")?;
        let after = self.end_line(Some(head.start.col - 1))?;
        let mut options = Vec::new();
        self.body(|p| p.option(&mut options, "page"))?;
        let end = self.notes.close();
        let mut page = DesignPage::new(&name);
        page.note = note(before, after, end);
        for (key, member, at) in options {
            if key != "placements" {
                return Err(self.error("D0105", "A page only has a `placements` option.", at));
            }
            let Value::Record(entries) = member.value else {
                return Err(self.error("D2406", "Page placements must be a record of numeric points.", at));
            };
            for (name, value) in entries.iter() {
                let Value::Record(point) = value else {
                    return Err(self.error(
                        "D2406",
                        "A page placement must be `{ x: number, y: number }`.",
                        at,
                    ));
                };
                let (Some(Value::Number(x)), Some(Value::Number(y))) = (point.get("x"), point.get("y"))
                else {
                    return Err(self.error(
                        "D2406",
                        "A page placement must be `{ x: number, y: number }`.",
                        at,
                    ));
                };
                if point.len() != 2 || !x.is_finite() || !y.is_finite() {
                    return Err(self.error(
                        "D2406",
                        "A page placement has exactly two finite numeric coordinates.",
                        at,
                    ));
                }
                page.placements.insert(name.to_string(), CanvasPlacement { x: *x, y: *y });
            }
            page.placements_note = member.note;
        }
        while !matches!(self.peek().tok, Tok::Eof) {
            if !(self.at_word("thing") && matches!(self.peek_n(1).tok, Tok::Name(_))) {
                return Err(self.misplaced_declaration(FileKind::Page));
            }
            let mut things = Vec::new();
            let root = self.thing(&mut things)?;
            page.trees.push(ThingTree { things, root });
        }
        page.file = file_note(head_notes, self.notes.tail());
        Ok(File::Page(page))
    }

    fn thing_file(&mut self, kind: FileKind) -> PResult<File> {
        if self.start_file(kind)?.is_none() {
            return Err(self.empty_file());
        }
        if self.at_word("template") && matches!(self.peek_n(1).tok, Tok::Name(_)) {
            return Err(self.template_head());
        }
        if !(self.at_word("thing") && matches!(self.peek_n(1).tok, Tok::Name(_))) {
            return Err(self.misplaced_declaration(kind));
        }
        let head = self.notes.head();
        let mut things = Vec::new();
        let root = self.thing(&mut things)?;
        self.finish_single(kind)?;
        let tail = self.notes.tail();
        if let Some(thing) = things.get_mut(root.0 as usize) {
            thing.file = file_note(head, tail);
        }
        Ok(File::Thing(ThingTree { things, root }))
    }

    fn template_head(&self) -> Box<Diagnostic> {
        let token = self.peek();
        let name_token = self.peek_n(1);
        let d = self.error(
            "D0105",
            "Templates are written `thing NAME` with `structure.template: true`.",
            loc(token),
        );
        let Tok::Name(name) = &name_token.tok else {
            return d;
        };
        let fix = self.fix(
            format!("Write `thing {name}` and `structure.template: true`"),
            vec![
                (loc(token), "thing".to_string()),
                (name_token.end.point(), "\n  structure.template: true".to_string()),
            ],
        );
        d.with_fix(fix)
    }

    /// `thing NAME NL [INDENT {line} DEDENT]`; returns the thing's id.
    fn thing(&mut self, things: &mut Vec<Thing>) -> PResult<ThingId> {
        let head = self.bump();
        let (name, name_token) = self.expect_name("a thing name")?;
        if !matches!(self.peek().tok, Tok::Newline) {
            return Err(self.thing_head_error(&head, &name_token));
        }
        let before = self.notes.take_before();
        let id = ThingId(things.len() as u32);
        things.push(Thing::new(&name));
        let after = self.end_line(Some(head.start.col - 1))?;
        let mut arguments: BTreeMap<String, (Member, Location)> = BTreeMap::new();
        let mut properties: Vec<(String, Member, Location)> = Vec::new();
        let mut children = Vec::new();
        self.body(|p| p.thing_line(things, &mut arguments, &mut properties, &mut children))?;
        let end = self.notes.close();
        if let Some(thing) = things.get_mut(id.0 as usize) {
            thing.arguments = arguments.into_iter().map(|(k, (m, _))| (k, m)).collect();
            let mut props: Vec<(String, Member)> = properties.into_iter().map(|(k, m, _)| (k, m)).collect();
            sort_properties(&mut props);
            thing.properties = props;
            thing.children = children;
            thing.note = note(before, after, end);
        }
        Ok(id)
    }

    fn thing_head_error(&self, head: &Token, name_token: &Token) -> Box<Diagnostic> {
        let token = self.peek();
        let d = self.error("D0102", "Nothing may follow `thing NAME` on its line.", loc(token));
        // `thing a: [alias::]t` was the old instance form.
        if !self.at(Punct::Colon) {
            return d;
        }
        let mut n = 1;
        let mut target = String::new();
        if let Tok::Name(first) = &self.peek_n(n).tok {
            target.push_str(first);
            n += 1;
            if self.at_n(n, Punct::ColonColon)
                && let Tok::Name(second) = &self.peek_n(n + 1).tok
            {
                target.push_str("::");
                target.push_str(second);
                n += 2;
            }
        }
        if target.is_empty() || !matches!(self.peek_n(n).tok, Tok::Newline) {
            return d;
        }
        let indent = " ".repeat(head.start.col as usize + 1);
        let end = self.peek_n(n - 1).end;
        d.with_fix(self.fix(
            format!("Write `structure.instance: {target}`"),
            vec![(name_token.end.to(end), format!("\n{}structure.instance: {target}", indent))],
        ))
    }

    fn thing_line(
        &mut self,
        things: &mut Vec<Thing>,
        arguments: &mut BTreeMap<String, (Member, Location)>,
        properties: &mut Vec<(String, Member, Location)>,
        children: &mut Vec<ThingId>,
    ) -> PResult<()> {
        let head = self.peek().clone();
        let Tok::Name(word) = &head.tok else {
            return Err(self.error(
                "D0105",
                "A thing's body holds arguments, properties and things.",
                loc(&head),
            ));
        };
        let word = word.clone();
        let next = self.peek_n(1).tok.clone();
        match next {
            Tok::Name(_) if &*word == "thing" => {
                let id = self.thing(things)?;
                children.push(id);
                Ok(())
            }
            Tok::P(Punct::Dot) => self.property(properties),
            Tok::P(Punct::Colon) => {
                self.bump();
                self.bump();
                let before = self.notes.take_before();
                let value = self.item()?;
                self.check_depth(&value, &head)?;
                let after = self.end_line(None)?;
                if let Some((_, first)) = arguments.get(&*word) {
                    return Err(self.duplicate_line("argument", &word, *first, &head));
                }
                arguments
                    .insert(word.to_string(), (Member { value, note: line_note(before, after) }, loc(&head)));
                Ok(())
            }
            _ if matches!(&*word, "if" | "else" | "when" | "on" | "slot") => Err(self.error(
                "D0105",
                format!("`{word}` does not start a line; write it as a property."),
                loc(&head),
            )),
            _ => Err(self.error("D0103", format!("`{word}` needs a `:` and a value."), loc(self.peek_n(1)))),
        }
    }

    /// Reads a dotted path; spaces next to `.` are D0102.
    fn path(&mut self) -> PResult<(String, Token)> {
        let (first, first_token) = self.expect_name("a name")?;
        let mut path = first.to_string();
        while self.at(Punct::Dot) {
            let dot = self.peek().clone();
            if dot.space_before || dot.space_after {
                return Err(self.error("D0102", "Write a path without spaces next to `.`.", loc(&dot)));
            }
            self.bump();
            let (segment, _) = self.expect_name("a name after `.`")?;
            path.push('.');
            path.push_str(&segment);
        }
        Ok((path, first_token))
    }

    fn property(&mut self, properties: &mut Vec<(String, Member, Location)>) -> PResult<()> {
        let before = self.notes.take_before();
        let (path, head) = self.path()?;
        let mut key = path.clone();
        if self.at(Punct::LParen) {
            if matches!(path.as_str(), "data.binding" | "events.custom" | "structure.each") {
                return Err(self.error(
                    "D0102",
                    format!("`{path}` takes no key arguments."),
                    loc(self.peek()),
                ));
            }
            key = self.key_arguments(&path)?;
        }
        match self.peek().tok {
            Tok::P(Punct::Colon) => {}
            Tok::Newline => {
                return Err(self.error(
                    "D0103",
                    format!("`{path}` needs a `:` and a value."),
                    loc(self.peek()),
                ));
            }
            _ => {
                return Err(self.error(
                    "D0103",
                    format!("`{path}` must be followed by `:` or `(`."),
                    loc(self.peek()),
                ));
            }
        }
        self.bump();
        let value = self.property_value(&path)?;
        self.check_depth(&value, &head)?;
        let after = self.end_line(None)?;
        if let Some((_, _, first)) = properties.iter().find(|(k, _, _)| *k == key) {
            return Err(self.duplicate_line("property", &key, *first, &head));
        }
        properties.push((key, Member { value, note: line_note(before, after) }, loc(&head)));
        Ok(())
    }

    /// Reads key arguments and returns the canonical key text (01 §7.13).
    fn key_arguments(&mut self, path: &str) -> PResult<String> {
        let open = self.bump();
        if self.at(Punct::RParen) {
            return Err(self.error(
                "D0102",
                "A key argument list is never empty.",
                open.start.to(self.peek().end),
            ));
        }
        self.in_key_args = true;
        let mut texts = Vec::new();
        let result = (|| -> PResult<()> {
            loop {
                let start = self.peek().clone();
                let value = self.expr()?;
                let Some(text) = super::printer::inline_text(&value) else {
                    return Err(self.error("D0102", "This key argument has no key text.", loc(&start)));
                };
                texts.push(text);
                if self.at(Punct::Comma) {
                    self.bump();
                    if self.at(Punct::RParen) {
                        break;
                    }
                } else {
                    break;
                }
            }
            Ok(())
        })();
        self.in_key_args = false;
        result?;
        self.expect(Punct::RParen)?;
        Ok(format!("{path}({})", texts.join(", ")))
    }

    fn property_value(&mut self, path: &str) -> PResult<Value> {
        match path {
            "data.binding" => self.bindings(),
            "events.custom" => self.event_declarations(),
            "structure.each" => self.repeat(),
            _ if self.at(Punct::LBrace) && matches!(self.peek_n(1).tok, Tok::Var(_)) => self.declarations(),
            _ => self.item(),
        }
    }

    /// `NAME ":" item NL` in a member or sample body.
    fn option(&mut self, options: &mut Vec<(String, Member, Location)>, what: &str) -> PResult<()> {
        let head = self.peek().clone();
        if !(matches!(head.tok, Tok::Name(_)) && self.at_n(1, Punct::Colon)) {
            return Err(self.error(
                "D0105",
                format!("A {what} body holds `name: value` options."),
                loc(&head),
            ));
        }
        let before = self.notes.take_before();
        let (name, _) = self.expect_name("an option name")?;
        self.bump();
        let value = self.item()?;
        self.check_depth(&value, &head)?;
        let after = self.end_line(None)?;
        if let Some((_, _, first)) = options.iter().find(|(k, _, _)| **k == *name) {
            return Err(self.duplicate_line("option", &name, *first, &head));
        }
        options.push((name.to_string(), Member { value, note: line_note(before, after) }, loc(&head)));
        Ok(())
    }

    fn sample_file(&mut self) -> PResult<File> {
        if self.start_file(FileKind::Sample)?.is_none() {
            return Err(self.empty_file());
        }
        if !(self.at_word("sample") && matches!(self.peek_n(1).tok, Tok::Name(_))) {
            return Err(self.misplaced_declaration(FileKind::Sample));
        }
        let head_notes = self.notes.head();
        let before = self.notes.take_before();
        let head = self.bump();
        let (name, _) = self.expect_name("a member name")?;
        let after = self.end_line(Some(head.start.col - 1))?;
        let mut options = Vec::new();
        self.body(|p| p.option(&mut options, "sample"))?;
        let end = self.notes.close();
        self.finish_single(FileKind::Sample)?;
        let tail = self.notes.tail();
        let mut options: Vec<(String, Member)> = options.into_iter().map(|(k, m, _)| (k, m)).collect();
        sort_members(&mut options, &SAMPLE_OPTIONS);
        Ok(File::Sample(Sample {
            name: name.to_string(),
            options,
            note: note(before, after, end),
            file: file_note(head_notes, tail),
        }))
    }

    fn declarations_file(&mut self, kind: FileKind) -> PResult<File> {
        if self.start_file(kind)?.is_none() {
            return Err(self.empty_file());
        }
        let head_notes = self.notes.head();
        let mut types = Vec::new();
        let mut data = Vec::new();
        let mut actions = Vec::new();
        loop {
            match (self.word_at(0), &self.peek_n(1).tok) {
                (Some("type"), Tok::Name(_)) => types.push(self.type_declaration()?),
                (Some("data"), Tok::Name(_)) if kind == FileKind::Contract => {
                    data.push(self.member_declaration()?)
                }
                (Some("action"), Tok::Name(_)) if kind == FileKind::Contract => {
                    actions.push(self.member_declaration()?)
                }
                _ if matches!(self.peek().tok, Tok::Eof) => break,
                _ => return Err(self.misplaced_declaration(kind)),
            }
        }
        let tail = self.notes.tail();
        types.sort_by(|a, b| a.name.cmp(&b.name));
        data.sort_by(|a, b| a.name.cmp(&b.name));
        actions.sort_by(|a, b| a.name.cmp(&b.name));
        let file = file_note(head_notes, tail);
        Ok(match kind {
            FileKind::Contract => File::Contract(Contract { types, data, actions, file }),
            _ => File::Types(TypeFile { types, file }),
        })
    }

    fn type_declaration(&mut self) -> PResult<TypeDecl> {
        let before = self.notes.take_before();
        let head = self.bump();
        let name_token = self.peek().clone();
        let name = match &name_token.tok {
            Tok::Name(name) if lexer::is_type_name(name) => name.clone(),
            _ => return Err(self.unexpected("a type name starting with an uppercase letter")),
        };
        self.bump();
        if self.at(Punct::Assign) {
            self.bump();
            let alias = self.type_expr(false)?;
            self.check_depth(&alias, &head)?;
            let after = self.end_line(None)?;
            return Ok(TypeDecl {
                name: name.to_string(),
                key: None,
                fields: Vec::new(),
                alias: Some(alias),
                note: note(before, after, Vec::new()),
            });
        }
        let key = if self.at_word("key") {
            self.bump();
            Some(self.expect_name("a field name")?.0.to_string())
        } else {
            None
        };
        let after = self.end_line(Some(head.start.col - 1))?;
        let mut fields: Vec<(Field, Location)> = Vec::new();
        self.body(|p| {
            let line = p.peek().clone();
            if !(matches!(line.tok, Tok::Name(_)) && p.at_n(1, Punct::Colon)) {
                return Err(p.error("D0105", "A type's body holds `name: type` fields.", loc(&line)));
            }
            let before = p.notes.take_before();
            let (field, _) = p.expect_name("a field name")?;
            p.bump();
            let ty = p.type_expr(false)?;
            p.check_depth(&ty, &line)?;
            let after = p.end_line(None)?;
            if let Some((_, first)) = fields.iter().find(|(f, _)| *f.name == *field) {
                return Err(p.duplicate_line("field", &field, *first, &line));
            }
            fields.push((Field { name: field.to_string(), ty, note: line_note(before, after) }, loc(&line)));
            Ok(())
        })?;
        let end = self.notes.close();
        Ok(TypeDecl {
            name: name.to_string(),
            key,
            fields: fields.into_iter().map(|(f, _)| f).collect(),
            alias: None,
            note: note(before, after, end),
        })
    }

    fn member_declaration(&mut self) -> PResult<MemberDecl> {
        let before = self.notes.take_before();
        let head = self.bump();
        let (name, _) = self.expect_name("a member name")?;
        self.expect(Punct::LParen)?;
        // The document keeps the parameters as a list, so a name written
        // twice is the checker's D4003, not D0106 (04 §8.3 item 1).
        let mut params: Vec<Param> = Vec::new();
        while !self.at(Punct::RParen) {
            let (param, token) = self.expect_name("a parameter name")?;
            self.expect(Punct::Colon)?;
            let ty = self.type_expr(false)?;
            self.check_depth(&ty, &token)?;
            params.push(Param { name: param.to_string(), ty });
            if self.at(Punct::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(Punct::RParen)?;
        self.expect(Punct::Colon)?;
        let result = self.type_expr(false)?;
        self.check_depth(&result, &head)?;
        let after = self.end_line(Some(head.start.col - 1))?;
        let mut options = Vec::new();
        self.body(|p| p.option(&mut options, "member"))?;
        let end = self.notes.close();
        let mut options: Vec<(String, Member)> = options.into_iter().map(|(k, m, _)| (k, m)).collect();
        sort_members(&mut options, &MEMBER_OPTIONS);
        Ok(MemberDecl { name: name.to_string(), params, result, options, note: note(before, after, end) })
    }

    fn variables_file(&mut self) -> PResult<File> {
        if self.start_file(FileKind::Variables)?.is_none() {
            return Err(self.empty_file());
        }
        if !(self.at_word("variables") && matches!(self.peek_n(1).tok, Tok::Name(_))) {
            return Err(self.misplaced_declaration(FileKind::Variables));
        }
        let head_notes = self.notes.head();
        let before = self.notes.take_before();
        let head = self.bump();
        let (name, _) = self.expect_name("a collection name")?;
        self.expect(Punct::Colon)?;
        let ty = self.type_expr(false)?;
        self.check_depth(&ty, &head)?;
        let after = self.end_line(Some(head.start.col - 1))?;
        let mut axis: Option<Axis> = None;
        let mut meta = TokenMeta::default();
        let mut metas: Vec<(String, Location)> = Vec::new();
        let mut scope: Option<Scope> = None;
        let mut groups: Vec<(Group, Location)> = Vec::new();
        let mut entries: Vec<(VarEntry, Location)> = Vec::new();
        self.body(|p| {
            let line = p.peek().clone();
            let is_axis =
                p.at_word("mode") && matches!(p.peek_n(1).tok, Tok::Name(_)) && p.at_n(2, Punct::Colon);
            let late = |p: &Self, what: &str| {
                p.error("D0105", format!("The {what} comes before the entries of a collection."), loc(&line))
            };
            if is_axis {
                if axis.is_some()
                    || !metas.is_empty()
                    || scope.is_some()
                    || !groups.is_empty()
                    || !entries.is_empty()
                {
                    return Err(p.error(
                        "D0105",
                        "The `mode` line is the first line of a collection.",
                        loc(&line),
                    ));
                }
                axis = Some(p.axis()?);
                return Ok(());
            }
            if p.at_meta() {
                if !entries.is_empty() {
                    return Err(late(p, "metadata"));
                }
                return p.meta_line(&mut meta, &mut metas);
            }
            if p.at_word("scope") && matches!(p.peek_n(1).tok, Tok::Name(_)) {
                if scope.is_some() || !entries.is_empty() {
                    return Err(p.error(
                        "D0105",
                        "A collection has one `scope` line, before its entries.",
                        loc(&line),
                    ));
                }
                scope = Some(p.scope_line()?);
                return Ok(());
            }
            if p.at_word("group") && matches!(p.peek_n(1).tok, Tok::Name(_)) {
                if !entries.is_empty() {
                    return Err(late(p, "`group` line"));
                }
                let group = p.group_line()?;
                if let Some((_, first)) = groups.iter().find(|(g, _)| g.path == group.path) {
                    return Err(p.duplicate("group", &group.path, *first, loc(&line)));
                }
                groups.push((group, loc(&line)));
                return Ok(());
            }
            let entry = p.variable_entry()?;
            if let Some((_, first)) = entries.iter().find(|(e, _)| e.name == entry.name) {
                return Err(p.duplicate("entry", &entry.name, *first, loc(&line)));
            }
            entries.push((entry, loc(&line)));
            Ok(())
        })?;
        let end = self.notes.close();
        self.finish_single(FileKind::Variables)?;
        let tail = self.notes.tail();
        let mut groups: Vec<Group> = groups.into_iter().map(|(g, _)| g).collect();
        groups.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(File::Variables(Collection {
            name: name.to_string(),
            ty,
            axis,
            meta,
            scope,
            groups,
            entries: entries.into_iter().map(|(e, _)| e).collect(),
            note: note(before, after, end),
            file: file_note(head_notes, tail),
        }))
    }

    fn axis(&mut self) -> PResult<Axis> {
        let before = self.notes.take_before();
        self.bump();
        let (name, _) = self.expect_name("an axis name")?;
        self.expect(Punct::Colon)?;
        let mut modes = vec![self.expect_name("a mode name")?.0.to_string()];
        while self.at(Punct::Pipe) {
            self.bump();
            modes.push(self.expect_name("a mode name")?.0.to_string());
        }
        let after = self.end_line(None)?;
        Ok(Axis { name: name.to_string(), modes, note: line_note(before, after) })
    }

    /// A metadata line starts here (02 §8.11): `description TEXT`,
    /// `deprecated true|false|TEXT` or `extension TEXT:`. The same word
    /// followed by `:` or `.` starts an entry, as `mode` does (01 §6.5).
    fn at_meta(&self) -> bool {
        let next = &self.peek_n(1).tok;
        match self.word_at(0) {
            Some("description") => matches!(next, Tok::Text(_)),
            Some("deprecated") => {
                matches!(next, Tok::Text(_))
                    || matches!(next, Tok::Name(word) if matches!(&**word, "true" | "false"))
            }
            Some("extension") => matches!(next, Tok::Text(_)),
            _ => false,
        }
    }

    /// One metadata line into `meta`; a second line of one kind, or of one
    /// extension key, is D0106.
    fn meta_line(&mut self, meta: &mut TokenMeta, seen: &mut Vec<(String, Location)>) -> PResult<()> {
        let head = self.peek().clone();
        let before = self.notes.take_before();
        let word = self.word_at(0).unwrap_or_default().to_string();
        self.bump();
        let value_token = self.bump();
        let value = match &value_token.tok {
            Tok::Text(text) => Value::Text(text.clone()),
            Tok::Name(word) if &**word == "true" => Value::Boolean(true),
            Tok::Name(word) if &**word == "false" => Value::Boolean(false),
            _ => return Err(self.unexpected("a metadata value")),
        };
        let (label, extension) = if word == "extension" {
            let Value::Text(key) = &value else { return Err(self.unexpected("an extension key")) };
            self.expect(Punct::Colon)?;
            let item = self.item()?;
            self.check_depth(&item, &head)?;
            if !item.is_plain() {
                return Err(self.error("D0105", "An extension value is a plain constant.", loc(&head)));
            }
            (format!("extension \"{key}\""), Some((crate::unicode::nfc(key), item)))
        } else {
            (word.clone(), None)
        };
        if let Some((_, first)) = seen.iter().find(|(l, _)| *l == label) {
            return Err(self.duplicate_line("metadata line", &label, *first, &head));
        }
        seen.push((label, loc(&head)));
        let after = self.end_line(None)?;
        let note = line_note(before, after);
        match (word.as_str(), extension) {
            ("description", _) => meta.description = Some(Member { value, note }),
            ("deprecated", _) => meta.deprecated = Some(Member { value, note }),
            (_, Some((key, item))) => {
                let at = meta.extensions.partition_point(|(k, _)| k.as_bytes() < key.as_bytes());
                meta.extensions.insert(at, (key, Member { value: item, note }));
            }
            _ => {}
        }
        Ok(())
    }

    /// `scope [strict] path { , path }` (02 §8.10). A path has two or more
    /// NAMEs, so `strict` is never one.
    fn scope_line(&mut self) -> PResult<Scope> {
        let before = self.notes.take_before();
        self.bump();
        let strict = self.at_word("strict") && !self.at_n(1, Punct::Dot);
        if strict {
            self.bump();
        }
        let mut paths = Vec::new();
        loop {
            let start = self.peek().clone();
            let path = self.dotted_names()?;
            if !path.contains('.') {
                return Err(self.error("D0102", "A scope path names a schema path.", loc(&start)));
            }
            if paths.contains(&path) {
                return Err(self.error(
                    "D0106",
                    format!("The scope path `{path}` is written twice."),
                    loc(&start),
                ));
            }
            paths.push(path);
            if !self.at(Punct::Comma) {
                break;
            }
            self.bump();
        }
        let after = self.end_line(None)?;
        paths.sort_by_key(|path| crate::schema::entry_index(path).unwrap_or(usize::MAX));
        Ok(Scope { strict, paths, note: line_note(before, after) })
    }

    /// NAMEs joined by `.` without spaces, an INT allowed last when
    /// `int_last`.
    fn dotted(&mut self, int_last: bool) -> PResult<String> {
        let start = self.peek().clone();
        let mut out = match &start.tok {
            Tok::Name(name) => name.to_string(),
            Tok::Number { int: true, text, .. } if int_last => {
                self.bump();
                return Ok(text.to_string());
            }
            _ => return Err(self.unexpected("a name")),
        };
        self.bump();
        while self.at(Punct::Dot) {
            let dot = self.bump();
            self.check_dot(&dot)?;
            match self.peek().tok.clone() {
                Tok::Name(name) => {
                    self.bump();
                    out.push('.');
                    out.push_str(&name);
                }
                Tok::Number { int: true, text, .. } if int_last => {
                    self.bump();
                    out.push('.');
                    out.push_str(&text);
                    break;
                }
                _ => return Err(self.unexpected("a name after `.`")),
            }
        }
        Ok(out)
    }

    fn dotted_names(&mut self) -> PResult<String> {
        self.dotted(false)
    }

    /// `group path` and its metadata body (02 §8.11).
    fn group_line(&mut self) -> PResult<Group> {
        let head = self.peek().clone();
        let before = self.notes.take_before();
        self.bump();
        let path = self.dotted_names()?;
        let after = self.end_line(Some(head.start.col - 1))?;
        let mut meta = TokenMeta::default();
        let mut seen = Vec::new();
        self.body(|p| {
            if !p.at_meta() {
                return Err(p.error("D0105", "A group's body holds metadata lines.", loc(p.peek())));
            }
            p.meta_line(&mut meta, &mut seen)
        })?;
        let end = self.notes.close();
        Ok(Group { path, meta, note: note(before, after, end) })
    }

    fn variable_entry(&mut self) -> PResult<VarEntry> {
        let line = self.peek().clone();
        if !matches!(&line.tok, Tok::Name(_) | Tok::Number { int: true, .. }) {
            return Err(self.error(
                "D0105",
                "A collection's body holds entries named by an entry path.",
                loc(&line),
            ));
        }
        let before = self.notes.take_before();
        let name = self.dotted(true)?;
        let mut meta = TokenMeta::default();
        let mut seen = Vec::new();
        if self.at(Punct::Colon) {
            self.bump();
            let value = self.item()?;
            self.check_depth(&value, &line)?;
            let after = self.end_line(Some(line.start.col - 1))?;
            self.body(|p| {
                if !p.at_meta() {
                    return Err(p.error(
                        "D0105",
                        "A single-value entry's body holds metadata lines.",
                        loc(p.peek()),
                    ));
                }
                p.meta_line(&mut meta, &mut seen)
            })?;
            let end = self.notes.close();
            return Ok(VarEntry { name, value, modes: None, meta, note: note(before, after, end) });
        }
        let after = self.end_line(Some(line.start.col - 1))?;
        let mut modes: Vec<(ModeValue, Location)> = Vec::new();
        self.body(|p| {
            let mode_line = p.peek().clone();
            if p.at_meta() {
                if !modes.is_empty() {
                    return Err(p.error(
                        "D0105",
                        "An entry's metadata comes before its mode lines.",
                        loc(&mode_line),
                    ));
                }
                return p.meta_line(&mut meta, &mut seen);
            }
            if !(matches!(mode_line.tok, Tok::Name(_)) && p.at_n(1, Punct::Colon)) {
                return Err(p.error("D0105", "An entry's body holds `mode: value` lines.", loc(&mode_line)));
            }
            let before = p.notes.take_before();
            let (mode, _) = p.expect_name("a mode name")?;
            p.bump();
            let value = p.item()?;
            p.check_depth(&value, &mode_line)?;
            let after = p.end_line(None)?;
            if let Some((_, first)) = modes.iter().find(|(m, _)| *m.mode == *mode) {
                return Err(p.duplicate_line("mode line", &mode, *first, &mode_line));
            }
            modes.push((
                ModeValue { mode: mode.to_string(), value, note: line_note(before, after) },
                loc(&mode_line),
            ));
            Ok(())
        })?;
        let end = self.notes.close();
        Ok(VarEntry {
            name,
            value: Value::None,
            modes: Some(modes.into_iter().map(|(m, _)| m).collect()),
            meta,
            note: note(before, after, end),
        })
    }

    fn package_file(&mut self) -> PResult<File> {
        if self.start_file(FileKind::Package)?.is_none() {
            return Err(self.empty_file());
        }
        if self.at_word("desen") {
            return Err(self.error(
                "D0114",
                "The `desen N` header is written once, on the first line.",
                loc(self.peek()),
            ));
        }
        if !self.at_word("package") {
            return Err(self.misplaced_declaration(FileKind::Package));
        }
        let before = self.notes.take_before();
        let head = self.bump();
        let (owner, name) = match &self.peek().tok {
            Tok::PkgRef(text) => {
                let (owner, name) = text.split_once('/').unwrap_or((text, ""));
                (owner.to_string(), name.to_string())
            }
            _ => {
                return Err(self.error(
                    "D6103",
                    "The `package` line names the package as `owner/name`.",
                    loc(self.peek()),
                ));
            }
        };
        self.bump();
        let after = self.end_line(Some(head.start.col - 1))?;
        let mut options: Vec<(String, Member)> = Vec::new();
        let mut uses: Option<Section<Use>> = None;
        let mut renames: Option<Section<Rename>> = None;
        let mut seen: Vec<String> = Vec::new();
        self.body(|p| {
            let item = p.peek().clone();
            let Tok::Name(word) = &item.tok else {
                return Err(p.error(
                    "D6102",
                    "A manifest holds `version`, `engine`, `entry`, `uses` and `renames`.",
                    loc(&item),
                ));
            };
            let word = word.to_string();
            if !matches!(word.as_str(), "version" | "engine" | "entry" | "uses" | "renames") {
                return Err(p.error("D6102", format!("`{word}` is not a manifest item."), loc(&item)));
            }
            if seen.contains(&word) {
                return Err(p.error(
                    "D6102",
                    format!("The manifest item `{word}` is written twice."),
                    loc(&item),
                ));
            }
            seen.push(word.clone());
            match word.as_str() {
                "version" | "engine" => {
                    let before = p.notes.take_before();
                    p.bump();
                    p.expect(Punct::Colon)?;
                    let text = p.plain_text()?;
                    let after = p.end_line(None)?;
                    options.push((word, Member { value: Value::Text(text), note: line_note(before, after) }));
                }
                "entry" => {
                    let before = p.notes.take_before();
                    p.bump();
                    p.expect(Punct::Colon)?;
                    let (screen, _) = p.expect_name("a screen name")?;
                    let after = p.end_line(None)?;
                    options.push((
                        word,
                        Member { value: Value::Symbol(screen), note: line_note(before, after) },
                    ));
                }
                "uses" => uses = p.uses_section()?,
                _ => renames = p.renames_section()?,
            }
            Ok(())
        })?;
        let end = self.notes.close();
        self.finish_single(FileKind::Package)?;
        let tail = self.notes.tail();
        sort_members(&mut options, &MANIFEST_OPTIONS);
        Ok(File::Package {
            language: 0,
            manifest: Manifest {
                owner,
                name,
                options,
                uses,
                renames,
                note: note(before, after, end),
                file: file_note(Vec::new(), tail),
            },
        })
    }

    fn section_head(&mut self) -> PResult<(Vec<String>, Option<String>)> {
        let before = self.notes.take_before();
        let head = self.bump();
        let after = self.end_line(Some(head.start.col - 1))?;
        Ok((before, after))
    }

    fn uses_section(&mut self) -> PResult<Option<Section<Use>>> {
        let (before, after) = self.section_head()?;
        let mut entries: Vec<(Use, Location)> = Vec::new();
        self.body(|p| {
            let line = p.peek().clone();
            if !(matches!(line.tok, Tok::Name(_)) && p.at_n(1, Punct::Colon)) {
                return Err(p.error(
                    "D0105",
                    "`uses` holds `alias: \"owner/name@x.y.z\"` lines.",
                    loc(&line),
                ));
            }
            let before = p.notes.take_before();
            let (alias, _) = p.expect_name("an alias")?;
            p.bump();
            let pin = p.plain_text()?;
            let after = p.end_line(None)?;
            if let Some((_, first)) = entries.iter().find(|(u, _)| *u.alias == *alias) {
                return Err(p.duplicate_line("alias", &alias, *first, &line));
            }
            entries.push((
                Use { alias: alias.to_string(), pin: pin.to_string(), note: line_note(before, after) },
                loc(&line),
            ));
            Ok(())
        })?;
        let end = self.notes.close();
        let mut entries: Vec<Use> = entries.into_iter().map(|(u, _)| u).collect();
        entries.sort_by(|a, b| a.alias.cmp(&b.alias));
        // A section without lines is absent (01 §6.3 item 3).
        Ok((!entries.is_empty()).then(|| Section { entries, note: note(before, after, end) }))
    }

    fn renames_section(&mut self) -> PResult<Option<Section<Rename>>> {
        let (before, after) = self.section_head()?;
        let mut entries = Vec::new();
        self.body(|p| {
            let before = p.notes.take_before();
            let (kind, _) = p.expect_name("a rename kind")?;
            let from = p.rename_ref()?;
            p.expect(Punct::Arrow)?;
            let to = p.rename_ref()?;
            let after = p.end_line(None)?;
            entries.push(Rename { kind: kind.to_string(), from, to, note: line_note(before, after) });
            Ok(())
        })?;
        let end = self.notes.close();
        Ok((!entries.is_empty()).then(|| Section { entries, note: note(before, after, end) }))
    }

    /// `NAME [ "." ( VAR | NAME ) ]`, kept as written.
    fn rename_ref(&mut self) -> PResult<String> {
        let (name, _) = self.expect_name("a name")?;
        let mut text = name.to_string();
        if self.at(Punct::Dot) {
            let dot = self.bump();
            if dot.space_before || dot.space_after {
                return Err(self.error("D0102", "Write a path without spaces next to `.`.", loc(&dot)));
            }
            match &self.peek().tok {
                Tok::Name(n) => text = format!("{text}.{n}"),
                Tok::Var(n) => text = format!("{text}.${n}"),
                _ => return Err(self.unexpected("a name")),
            }
            self.bump();
        }
        Ok(text)
    }

    /// A text without interpolation (01 §5.3 item 8).
    fn plain_text(&mut self) -> PResult<Rc<str>> {
        match &self.peek().tok {
            Tok::Text(text) => {
                let text = text.clone();
                self.bump();
                Ok(text)
            }
            Tok::TextHead(_) => {
                Err(self.error("D0111", "This text cannot hold an interpolation.", loc(self.peek())))
            }
            _ => Err(self.unexpected("a text")),
        }
    }

    /// Parses a single value, key or expression (01 §7.17).
    pub(crate) fn single(&mut self, what: Single<'_>) -> PResult<SingleResult> {
        self.line_start();
        if matches!(self.peek().tok, Tok::Eof) {
            return Err(self.unexpected("a value"));
        }
        let first = self.peek().clone();
        let result = match what {
            Single::Type => {
                let value = self.type_expr(false)?;
                self.check_depth(&value, &first)?;
                SingleResult::Value(value)
            }
            Single::Expr => {
                let value = self.expr()?;
                self.check_depth(&value, &first)?;
                SingleResult::Value(value)
            }
            Single::Value(key) => {
                let value = if key.contains('.') {
                    let path = key.split('(').next().unwrap_or(key);
                    self.property_value(path)?
                } else {
                    self.item()?
                };
                self.check_depth(&value, &first)?;
                SingleResult::Value(value)
            }
            Single::Key => {
                let (path, head) = self.path()?;
                if !path.contains('.') {
                    return Err(self.error("D0103", "A key is a path of two or more names.", loc(&head)));
                }
                if self.at(Punct::LParen) {
                    if matches!(path.as_str(), "data.binding" | "events.custom" | "structure.each") {
                        return Err(self.error(
                            "D0102",
                            format!("`{path}` takes no key arguments."),
                            loc(self.peek()),
                        ));
                    }
                    SingleResult::Key(self.key_arguments(&path)?)
                } else {
                    SingleResult::Key(path)
                }
            }
        };
        if matches!(self.peek().tok, Tok::Newline) {
            self.bump();
        }
        if !matches!(self.peek().tok, Tok::Eof) {
            return Err(self.unexpected("the end of the value"));
        }
        Ok(result)
    }
}

pub(crate) enum Single<'k> {
    Expr,
    Type,
    Value(&'k str),
    Key,
}

pub(crate) enum SingleResult {
    Value(Value),
    Key(String),
}

pub(crate) const MEMBER_OPTIONS: [&str; 3] = ["paginated", "errors", "progress"];
pub(crate) const SAMPLE_OPTIONS: [&str; 7] =
    ["value", "pages", "result", "chunks", "interval", "delay", "error"];
pub(crate) const MANIFEST_OPTIONS: [&str; 3] = ["version", "engine", "entry"];

fn kind_description(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Package => "`package.dsn`",
        FileKind::Contract => "`contract.dsn`",
        FileKind::Types => "`types.dsn`",
        FileKind::Variables => "a variables file",
        FileKind::Page => "a page file",
        FileKind::Screen => "a screen file",
        FileKind::Template => "a template file",
        FileKind::Sample => "a sample file",
    }
}

fn describe(tok: &Tok) -> String {
    match tok {
        Tok::Name(name) => format!("`{name}`"),
        Tok::Var(name) => format!("`${name}`"),
        Tok::Number { text, .. } => format!("`{text}`"),
        Tok::Color(_) => "a color".to_string(),
        Tok::Text(_) | Tok::TextHead(_) | Tok::TextMid(_) | Tok::TextTail(_) => "a text".to_string(),
        Tok::PkgRef(text) => format!("`{text}`"),
        Tok::P(p) => format!("`{}`", p.text()),
        Tok::Newline => "the end of the line".to_string(),
        Tok::Indent => "an indented line".to_string(),
        Tok::Dedent => "a less indented line".to_string(),
        Tok::Eof | Tok::Error => "the end of the file".to_string(),
    }
}

/// Parses a file's characters with the grammar of `kind`.
pub(crate) fn parse_chars(
    chars: &[char],
    invalid_utf8: bool,
    file: &str,
    kind: FileKind,
    first_line: u32,
) -> PResult<File> {
    let mode = if kind == FileKind::Package { Mode::Package } else { Mode::File };
    let lexed = lexer::lex(chars, invalid_utf8, file, mode, first_line);
    let mut parser = Parser::new(lexed, file, kind != FileKind::Package);
    parser.file(kind)
}

/// Parses a single value, key or expression source (01 §7.17).
pub(crate) fn parse_single(source: &str, what: Single<'_>) -> PResult<SingleResult> {
    let chars: Vec<char> = source.chars().collect();
    let lexed = lexer::lex(&chars, false, "", Mode::Value, 1);
    let mut parser = Parser::new(lexed, "", false);
    parser.single(what)
}
