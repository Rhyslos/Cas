//! The parser builds a program's shape from its tokens. When something doesn't fit, it says
//! what and where, skips to the end of that statement, and carries on, so every mistake in a
//! file is found in one go.
//!
//! `statements.rs` reads statements and blocks; `values.rs` reads values (`hp + 1`, `"a"`);
//! `states.rs` reads states, `check` and the one-line check; `modules.rs` reads modules,
//! assemblies and `destroy`; `fields.rs` reads a module's fields, written straight in it; `abilities.rs` reads abilities and the `can` after a module's
//! name; `data.rs` reads data blocks, their values in `{ }`, and `attach`;
//! `time.rs` reads what reacts over time: `update`, `enter` and `exit`, events, `link`,
//! waiting, timers and `tween`.

mod abilities;
mod data;
mod fields;
mod modules;
mod problems;
mod sharing;
mod statements;
mod states;
mod time;
mod values;

pub use time::EASES;
pub use values::LIBRARIES;

use crate::ast::{Block, Program};
use crate::mistake::{Mistakes, Pos};
use crate::token::Token;

pub fn parse(tokens: &[Token], mistakes: &mut Mistakes) -> Program {
    parse_file(tokens, 0, mistakes)
}

/// The same, for file number `file` of a program made of several files.
pub fn parse_file(tokens: &[Token], file: usize, mistakes: &mut Mistakes) -> Program {
    let mut parser = Parser {
        file,
        tokens,
        at: 0,
        mistakes,
        resynced: false,
        nest: 0,
        links: 0,
        gave_up: None,
        in_data_shape: false,
    };
    parser.file()
}

/// How deep values and blocks may sit inside each other: brackets in brackets, blocks in
/// blocks, `-` in front of `-`. No program written by hand comes near it, and it keeps every
/// step of the translator well inside the room it has.
pub const MOST_NESTED: usize = 200;

/// How many values a method, a block made on the spot or an event may take. Luau gives each
/// its own place, and has room for only so many.
pub const MOST_VALUES: usize = 100;

/// How many values one statement may join with signs (`1 + 2 + …`), counting those in
/// the blocks inside it along the way. Thousands are fine; past
/// this, the statement is too long for Cas.
pub const MOST_JOINED: usize = 10_000;

pub(crate) struct Parser<'t, 'm> {
    /// Which file of the program this is.
    file: usize,
    tokens: &'t [Token],
    at: usize,
    mistakes: &'m mut Mistakes,
    /// Set after a mistake that already left the parser at the start of the next statement,
    /// so nothing more is skipped.
    resynced: bool,
    /// How deep inside other values and blocks the parser is (see [`MOST_NESTED`]).
    nest: usize,
    /// How many signs join values in the statement being read, with those in the blocks
    /// inside it (see [`MOST_JOINED`]).
    links: usize,
    /// Set once the file is nested too deep or joins too much to read: the number of mistakes
    /// found before that one. Nothing more of the file is read, and what the parser says while
    /// it leaves the half-read part is let go, since it would only be a knock-on effect.
    gave_up: Option<usize>,
    /// Set while a data block's shape is read, where values have a type and name but no
    /// value, so a mistake there shows the right way to write one.
    in_data_shape: bool,
}

impl<'t> Parser<'t, '_> {
    fn peek(&self) -> Option<&'t Token> {
        self.tokens.get(self.at)
    }

    fn peek_at(&self, ahead: usize) -> Option<&'t Token> {
        self.tokens.get(self.at + ahead)
    }

    fn next(&mut self) -> Option<&'t Token> {
        let token = self.tokens.get(self.at);
        self.at += 1;
        token
    }

    fn at_sign(&self, sign: &str) -> bool {
        self.peek().is_some_and(|t| t.is_sign(sign))
    }

    fn at_word(&self, word: &str) -> bool {
        self.peek().is_some_and(|t| t.is_word(word))
    }

    /// Moves past `sign` if it's next.
    fn eat_sign(&mut self, sign: &str) -> bool {
        let found = self.at_sign(sign);
        if found {
            self.at += 1;
        }
        found
    }

    /// Moves past `word` if it's next.
    fn eat_word(&mut self, word: &str) -> bool {
        let found = self.at_word(word);
        if found {
            self.at += 1;
        }
        found
    }

    /// Just after the token before this one: where something missing would have gone.
    fn after_last(&self) -> Pos {
        match self.at.checked_sub(1).and_then(|i| self.tokens.get(i)) {
            Some(t) => Pos {
                column: t.last.column + 1,
                ..t.last
            },
            None => Pos::in_file(1, 1, self.file),
        }
    }

    /// Where to point at what's next: the next token when it's on the same line as the last
    /// one, or just after the last one when the line ended.
    fn here(&self) -> Pos {
        let after = self.after_last();
        match self.peek() {
            Some(t) if t.pos.line == after.line || self.at == 0 => t.pos,
            _ => after,
        }
    }

    /// With a type starting `ahead` tokens on: how many tokens ahead it ends. A type is a word
    /// (`int`, `Dog`), with its items' type in brackets for `Array(int)` and `Grid(int)`.
    fn type_end(&self, ahead: usize) -> Option<usize> {
        let word = match self.peek_at(ahead).map(|t| &t.kind) {
            Some(crate::token::Kind::Word(w)) => w,
            _ => return None,
        };
        let is_type =
            crate::ast::Type::from_word(word).is_some() || (!crate::words::is_reserved(word));
        if !is_type {
            return None;
        }
        let mut at = ahead + 1;
        // `Pool(Bullet)`: a module that takes types, given them. Only types go in its
        // brackets, so `Dog(int n)` (a method kept as a value) and `greet(name);` aren't.
        if crate::ast::Type::from_word(word).is_none() && word != "Kind" {
            if let Some(end) = self.types_given_end(at) {
                at = end;
            }
        }
        // `Kind(Card)`, Blueprint's old name, is read as a type so its mistake says so.
        if (word == "Array" || word == "Grid" || word == "Blueprint" || word == "Kind")
            && self.peek_at(at).is_some_and(|t| t.is_sign("("))
        {
            let mut depth = 0usize;
            loop {
                match self.peek_at(at) {
                    Some(t) if t.is_sign("(") => depth += 1,
                    Some(t) if t.is_sign(")") => {
                        depth -= 1;
                        if depth == 0 {
                            at += 1;
                            break;
                        }
                    }
                    Some(t) if t.is_sign(";") || t.is_sign("{") => return None,
                    None => return None,
                    _ => {}
                }
                at += 1;
            }
        }
        // `Node? next`: Cas has no `?` after a type, but reading it as one lets the mistake
        // say so where the type is read, rather than that a name is missing. Each caller still
        // checks the name after it (`is ready? then` never has a type in it).
        if self.peek_at(at).is_some_and(|t| t.is_sign("?"))
            && self
                .peek_at(at + 1)
                .is_some_and(|t| t.is_sign("(") || matches!(t.kind, crate::token::Kind::Word(_)))
        {
            return Some(at + 1);
        }
        Some(at)
    }

    /// With `(` at `at` tokens ahead: where the types given a module that takes types end,
    /// just after the `)`, when the brackets hold only types split by `,` (`(Bullet)`,
    /// `(string, Array(int))`).
    fn types_given_end(&self, at: usize) -> Option<usize> {
        if !self.peek_at(at).is_some_and(|t| t.is_sign("(")) {
            return None;
        }
        let mut i = at + 1;
        loop {
            let end = self.type_end(i)?;
            match self.peek_at(end) {
                Some(t) if t.is_sign(",") => i = end + 1,
                Some(t) if t.is_sign(")") => return Some(end + 1),
                _ => return None,
            }
        }
    }

    /// Whether a `;` is next, straight after a `}`. That one `;` is allowed and means nothing
    /// (decision 136), so a block can end `};` like a line that sets a value. Only the first
    /// is free: in `};;` the second follows a `;`, and is a stray one.
    fn at_free_semicolon(&self) -> bool {
        self.at_sign(";")
            && self
                .at
                .checked_sub(1)
                .and_then(|i| self.tokens.get(i))
                .is_some_and(|t| t.is_sign("}"))
    }

    /// With a `;` next, straight after the `}` of a block, and `word` after it, which carries
    /// on the same statement (`} or {`, `} error (…) {`): the `;` would cut the statement in
    /// two. Says so, and moves past the `;` so the rest is read as meant.
    fn semicolon_before(&mut self, word: &str, what: &str, example: &str) {
        if self.at_free_semicolon() && self.peek_at(1).is_some_and(|t| t.is_word(word)) {
            let at = self.peek().map_or_else(|| self.here(), |t| t.pos);
            self.mistakes.add(
                at,
                format!(
                    "`{word}` carries on the same {what}, so no `;` goes between the `}}` and \
                     `{word}`. Take the `;` out: {example}."
                ),
            );
            self.at += 1;
        }
    }

    /// Reads something inside another value or block with `read`, unless that's nested too
    /// deep: then it says so and gives up on the file.
    fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let nest = self.nest;
        self.deeper()?;
        let value = read(self);
        self.nest = nest;
        value
    }

    /// One deeper, unless that's too deep: then it says so and gives up on the file.
    fn deeper(&mut self) -> Option<()> {
        if self.gave_up.is_some() {
            return None;
        }
        if self.nest >= MOST_NESTED {
            let at = self.here();
            return self.give_up(
                at,
                format!(
                    "This is nested more than {MOST_NESTED} deep: values inside values (brackets \
                     inside brackets, `.` after `.`) or blocks inside blocks, that far down, are \
                     too many to follow. Split it into smaller methods or variables: \
                     `int part: (a + b) * c;`, then use `part`."
                ),
            );
        }
        self.nest += 1;
        Some(())
    }

    /// Counts one more sign joining values in this statement (see
    /// [`MOST_JOINED`]); past the most, says so and gives up on the file.
    fn joined_one_more(&mut self) -> Option<()> {
        if self.gave_up.is_some() {
            return None;
        }
        self.links += 1;
        if self.links >= MOST_JOINED {
            let at = self.here();
            return self.give_up(
                at,
                format!(
                    "This statement joins more than {MOST_JOINED} values, which is too long for \
                     Cas to read. Split it into smaller variables: `int first: a + b + c;`, \
                     then `int total: first + d + e;`."
                ),
            );
        }
        Some(())
    }

    /// Says so when `count` values are more than a method, block or event may take: `what`
    /// takes them ("This method").
    fn most_values(&mut self, count: usize, what: &str) -> Option<()> {
        if count <= MOST_VALUES {
            return Some(());
        }
        let at = self.here();
        self.fail(
            at,
            format!(
                "{what} takes more than {MOST_VALUES} values, more than Cas can hand over at \
                 once. Keep values that belong together in a data block, and give it that: \
                 `data Stats {{ int hp; int speed; }}`, then `(Stats stats)`."
            ),
        )
    }

    /// Says why the file can't be read any further, and stops reading it.
    fn give_up<T>(&mut self, pos: Pos, message: String) -> Option<T> {
        self.mistakes.add(pos, message);
        self.mistakes.too_deep = true;
        self.gave_up = Some(self.mistakes.count());
        self.at = self.tokens.len();
        None
    }

    /// Adds a mistake and gives `None`, for `return self.fail(…)`.
    fn fail<T>(&mut self, pos: Pos, message: impl Into<String>) -> Option<T> {
        self.mistakes.add(pos, message);
        None
    }

    /// The statements of a whole file, which must end with `end`.
    fn file(&mut self) -> Program {
        let mut statements = Vec::new();
        let mut imports = Vec::new();
        let mut exports = Vec::new();
        let mut export_all = None;
        let program = |statements, end_line, imports, exports, export_all| Program {
            statements,
            end_line,
            imports,
            exports,
            export_all,
            imported_vars: Default::default(),
            strict_allowed: false,
            strict: false,
            host_fields: Vec::new(),
            host_library: None,
            library_files: Vec::new(),
        };
        loop {
            if let Some(found) = self.gave_up {
                // Only the mistakes found before the file was given up on, and that one.
                self.mistakes.keep_first(found);
                let line = self.tokens.last().map_or(1, |t| t.last.line);
                return program(statements, line, imports, exports, export_all);
            }
            // Each statement counts what joins its values afresh.
            self.links = 0;
            match self.peek() {
                None if self.mistakes.cut_short.contains(&self.file) => {
                    // The file ended inside an unclosed `--[[`, which is said already.
                    let line = self.tokens.last().map_or(1, |t| t.last.line);
                    return program(statements, line, imports, exports, export_all);
                }
                None => {
                    let line = self.tokens.last().map_or(1, |t| t.last.line);
                    self.mistakes.add_always(
                        Pos::in_file(line, 1, self.file),
                        "The file doesn't end with `end`. Every file ends with the word `end` \
                         on its last line.",
                    );
                    return program(statements, line, imports, exports, export_all);
                }
                Some(t) if t.is_word("end") && self.end_set_as_name() => self.end_as_name(),
                Some(t) if t.is_word("end") => {
                    let end_line = t.pos.line;
                    self.at += 1;
                    self.after_end(end_line);
                    return program(statements, end_line, imports, exports, export_all);
                }
                Some(t) if t.is_sign("}") => {
                    self.mistakes.add(
                        t.pos,
                        "This `}` has no `{` before it that it closes. Take it out, or add \
                             the `{` it belongs to.",
                    );
                    self.at += 1;
                }
                Some(_) if self.at_free_semicolon() => self.at += 1,
                Some(t) if t.is_word("export") => {
                    let start = self.at;
                    if let Some(statement) = self.export(&mut exports, &mut export_all) {
                        statements.push(statement);
                    } else if self.at == start + 1 && !std::mem::take(&mut self.resynced) {
                        self.skip_statement();
                    }
                }
                Some(t) if t.is_word("import") => {
                    let start = self.at;
                    match self.import() {
                        Some(import) => imports.push(import),
                        None => {
                            if self.at == start {
                                self.at += 1;
                            }
                            if !std::mem::take(&mut self.resynced) {
                                self.skip_statement();
                            }
                        }
                    }
                }
                Some(t) => {
                    // `strict;` goes before anything else in the file, imports too.
                    let late = t.is_word("strict") && self.at > 0;
                    if let Some(statement) = self.statement_or_skip() {
                        if late {
                            self.mistakes.add(
                                statement.pos(),
                                "`strict;` goes at the very top of `main.cas`, before anything \
                                 else, imports too, so it's seen at once. Move it up to the \
                                 first line.",
                            );
                        }
                        statements.push(statement);
                    }
                }
            }
        }
    }

    /// Whether the word next is one of Cas's own written where a name goes, as the sign after
    /// it on the same line shows: `end: 0;`, `end +: 1;`, `print(end)`, `end.x`. Then it's
    /// passed over with the mistake, never taken for the file's `end` or a block's.
    pub(super) fn own_word_as_name(&self) -> bool {
        const AFTER_A_NAME: [&str; 22] = [
            ":", "+:", "-:", "*:", "/:", ".", "(", ")", "[", ",", ";", "+", "-", "*", "/", "==",
            "!=", "<", ">", "<=", ">=", "??",
        ];
        self.own_word_before(&AFTER_A_NAME)
    }

    /// The same, for a statement starting with `end`: only a sign that sets or reads it (`end:
    /// 0;`, `end +: 1;`, `end.x: 2;`) shows it's a name; `end;` is the file's end written with
    /// a `;`, which has a mistake of its own.
    pub(super) fn end_set_as_name(&self) -> bool {
        self.own_word_before(&[":", "+:", "-:", "*:", "/:", ".", "[", "("])
    }

    fn own_word_before(&self, signs: &[&str]) -> bool {
        let (Some(word), Some(next)) = (self.peek(), self.peek_at(1)) else {
            return false;
        };
        matches!(&word.kind, crate::token::Kind::Word(w) if crate::words::is_reserved(w))
            && next.pos.line == word.pos.line
            && signs.iter().any(|s| next.is_sign(s))
    }

    /// `end: 0;` at the start of a statement: the mistake, and the statement passed over.
    pub(super) fn end_as_name(&mut self) {
        let at = self.peek().map_or_else(|| self.here(), |t| t.pos);
        self.mistakes.add(at, own_word_as_name("end"));
        self.at += 1;
        self.skip_statement();
    }

    /// Nothing but spaces and comments may follow `end`.
    fn after_end(&mut self, end_line: usize) {
        let Some(t) = self.peek() else { return };
        let message = if t.is_sign(";") && t.pos.line == end_line {
            "`end` doesn't take a `;`: write it on its own, as `end`."
        } else {
            "There's more after `end`. `end` must be the last thing in the file, on its \
             last line."
        };
        self.mistakes.add(t.pos, message);
    }

    /// `{ statements }`, with the `{` next. `missing` is said when there's no `{`.
    fn block(&mut self, missing: &str) -> Option<Block> {
        self.nested(|parser| parser.block_inside(missing))
    }

    fn block_inside(&mut self, missing: &str) -> Option<Block> {
        let Some(open) = self.peek().filter(|t| t.is_sign("{")).map(|t| t.pos) else {
            let at = self.here();
            return self.fail(at, missing);
        };
        self.at += 1;
        let mut statements = Vec::new();
        // Each statement inside counts from what the statement around the block had joined,
        // and the block counts as its longest statement.
        let before = self.links;
        let mut most = before;
        loop {
            most = most.max(self.links);
            self.links = before;
            if self.gave_up.is_some() {
                return None;
            }
            match self.peek() {
                None => {
                    return self.unclosed(open, statements);
                }
                Some(t) if t.is_word("end") && self.end_set_as_name() => self.end_as_name(),
                Some(t) if t.is_word("end") => {
                    return self.unclosed(open, statements);
                }
                Some(_) if self.at_free_semicolon() => self.at += 1,
                Some(t) if t.is_sign("}") => {
                    self.at += 1;
                    self.links = most;
                    return Some(Block {
                        statements,
                        close: t.pos,
                    });
                }
                Some(_) => {
                    if let Some(statement) = self.statement_or_skip() {
                        statements.push(statement);
                    }
                }
            }
        }
    }

    fn unclosed(&mut self, open: Pos, statements: Vec<crate::ast::Statement>) -> Option<Block> {
        let cut_short = self.peek().is_none() && self.mistakes.cut_short.contains(&self.file);
        if cut_short {
            // The `}` is inside an unclosed `--[[`, which is said already.
            let close = self.after_last();
            return Some(Block { statements, close });
        }
        self.mistakes.add_always(
            open,
            format!(
                "The `{{` on line {} isn't closed: it needs a `}}` at the end of its block.",
                open.line
            ),
        );
        let close = self.after_last();
        Some(Block { statements, close })
    }

    /// After a mistake: skips to just past the next `;`, or past a whole `{ }` block (and any
    /// `or` blocks after it), so the next statement can be read on its own. Stops before `end`
    /// and before a `}` that closes the block around this statement.
    fn skip_statement(&mut self) {
        let mut depth = 0usize;
        while let Some(t) = self.peek() {
            if t.is_word("end") {
                return;
            }
            if t.is_sign("}") {
                if depth == 0 {
                    return;
                }
                depth -= 1;
                self.at += 1;
                if depth == 0 && !self.at_word("or") {
                    return;
                }
                continue;
            }
            self.at += 1;
            if t.is_sign("{") {
                depth += 1;
            } else if t.is_sign(";") && depth == 0 {
                return;
            }
        }
    }

    /// When the statement just read sets a value that ends with a `}` (a timer, a method made
    /// on the spot, values in braces), its `;` can look like the free one after a block, but
    /// it's needed. Says what's being set, and shows the line with its `;`.
    fn value_block_needs_semicolon(&self) -> Option<String> {
        let close = self.at.checked_sub(1)?;
        if !self.tokens.get(close)?.is_sign("}") {
            return None;
        }
        // The `{` this `}` closes.
        let mut depth = 0usize;
        let mut open = close;
        loop {
            let t = &self.tokens[open];
            if t.is_sign("}") {
                depth += 1;
            } else if t.is_sign("{") {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            open = open.checked_sub(1)?;
        }
        // The start of the line's statement: back along the line to a `;` or a brace.
        let line = self.tokens[open].pos.line;
        let mut start = open;
        while start > 0 {
            let t = &self.tokens[start - 1];
            if t.last.line != line || t.is_sign(";") || t.is_sign("{") || t.is_sign("}") {
                break;
            }
            start -= 1;
        }
        let tokens = &self.tokens[start..=open];
        let colon = tokens.iter().position(|t| t.is_sign(":"));
        let example = format!("`{} … }};`", shown_line(tokens));
        let Some(colon) = colon else {
            return Some(format!(
                "A `;` is missing after this `}}`. This line gives a value, and a value ends with \
                 `;` even after a `}}`: {example}."
            ));
        };
        // What's set: the name before `:`, with any `.` parts (`hero.move`).
        let mut first = colon.checked_sub(1)?;
        while first >= 2 && tokens[first - 1].is_sign(".") {
            first -= 2;
        }
        let name: String = tokens[first..colon].iter().map(|t| t.shown()).collect();
        let made_on_the_spot = tokens[colon..].iter().any(|t| t.is_sign("=>"));
        let what = match tokens.get(colon + 1) {
            _ if made_on_the_spot => "a method made on the spot",
            Some(t) if t.is_word("after") || t.is_word("every") => "a timer",
            Some(t) if t.is_word("async") || t.is_sign("(") => "a method made on the spot",
            Some(t) if t.is_sign("{") => "a data block's values",
            _ => "a value",
        };
        Some(format!(
            "`{name}` is set to {what}, so the line ends with `;` after its `}}`: {example}."
        ))
    }

    /// The `;` that ends a statement. A missing one is reported just after the statement.
    fn semicolon(&mut self) -> Option<()> {
        if self.eat_sign(";") {
            return Some(());
        }
        let after = self.after_last();
        if let Some(message) = self.value_block_needs_semicolon() {
            // The value was read whole: when the line ended there, carry on from the next one.
            let line_ended = self.peek().is_none_or(|t| t.pos.line != after.line);
            self.mistakes.add(after, message);
            return line_ended.then_some(());
        }
        match self.peek() {
            Some(t) if t.pos.line == after.line && !t.is_word("end") => {
                let message = values::unexpected(t).unwrap_or_else(|| {
                    "A `;` is missing at the end of this statement. Every statement ends with `;`."
                        .to_string()
                });
                let at = if message.starts_with("A `;` is missing") {
                    after
                } else {
                    t.pos
                };
                self.fail(at, message)
            }
            _ => {
                self.mistakes.add(
                    after,
                    "A `;` is missing at the end of this statement. Every statement ends with `;`.",
                );
                // The statement itself was fine; carry on from the next line.
                Some(())
            }
        }
    }
}

/// Tokens written out again as a line, for an example in a mistake: spaces only where there
/// were some.
fn shown_line(tokens: &[Token]) -> String {
    let mut line = String::new();
    for (i, t) in tokens.iter().enumerate() {
        if i > 0 && t.pos.column > tokens[i - 1].last.column + 1 {
            line.push(' ');
        }
        line.push_str(&t.shown());
    }
    line
}

/// Tokens written out again as the code they were, for a mistake that shows code moved
/// somewhere else: text with its quotes and backslashes, values in text in their braces, and
/// spaces where there were some (a new line becomes one space).
pub(crate) fn written_line(tokens: &[Token]) -> String {
    let mut line = String::new();
    for (i, t) in tokens.iter().enumerate() {
        if i > 0 {
            let before = &tokens[i - 1];
            if t.pos.line != before.last.line || t.pos.column > before.last.column + 1 {
                line.push(' ');
            }
        }
        line.push_str(&written(t));
    }
    line
}

/// The same, made short for a long statement holding a block: up to its first `{`, then
/// `{ … }`.
pub(crate) fn written_short(tokens: &[Token]) -> String {
    let whole = written_line(tokens);
    let one_line = tokens
        .first()
        .zip(tokens.last())
        .is_none_or(|(a, b)| a.pos.line == b.last.line);
    match tokens.iter().position(|t| t.is_sign("{")) {
        Some(open) if !one_line || whole.chars().count() > 60 => {
            format!("{} {{ … }}", written_line(&tokens[..open]))
        }
        _ => whole,
    }
}

/// One token as it was written.
fn written(t: &Token) -> String {
    use crate::token::{Kind, Piece};
    fn text(s: &str) -> String {
        let mut out = String::new();
        for c in s.chars() {
            match c {
                '\n' => out.push_str("\\n"),
                '"' | '\\' | '{' | '}' => {
                    out.push('\\');
                    out.push(c);
                }
                c => out.push(c),
            }
        }
        out
    }
    match &t.kind {
        Kind::Text(s) => format!("\"{}\"", text(s)),
        Kind::Template(pieces) => {
            let mut out = String::from("\"");
            for piece in pieces {
                match piece {
                    Piece::Text(s) => out.push_str(&text(s)),
                    Piece::Value(tokens, _, pattern) => {
                        out.push('{');
                        out.push_str(&written_line(tokens));
                        if let Some((pattern, _)) = pattern {
                            out.push(':');
                            out.push_str(pattern);
                        }
                        out.push('}');
                    }
                }
            }
            out.push('"');
            out
        }
        Kind::Float(f) => crate::ast::shown(&crate::ast::Expr::new(
            crate::ast::ExprKind::Float(*f),
            t.pos,
        )),
        _ => t.shown(),
    }
}

/// The mistake for one of Cas's own words written as a name.
pub(crate) fn own_word_as_name(word: &str) -> String {
    format!(
        "`{word}` is one of Cas's own words, so it can't be used as a name. Give it another \
         name, like `my{}`.",
        statements::capitalised(word)
    )
}
