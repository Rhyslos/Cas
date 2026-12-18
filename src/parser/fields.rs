//! A module's fields, written straight in it (decision 193): `int hp: 10;`, `Door front;` (a
//! part, in an assembly), `cost: 7;` (a field the module it's built on has, given a new
//! starting value), the module's own `state: Mood.Calm;`, `group "Movement";` headings, and
//! the hints after a field's value. Before Cas 0.28 they went in a `has { }`, which is now a
//! mistake showing the lines to write instead.

use super::Parser;
use crate::ast::{Expr, ExprKind, FieldDef, Has, HintNumber, HintRange, Hints, Type};
use crate::mistake::Pos;
use crate::token::{Kind, Token};
use crate::words::is_reserved;

/// The fields read so far in one module, in the order written.
#[derive(Default)]
pub(super) struct Fields {
    fields: Vec<FieldDef>,
    state: Option<(Pos, Expr)>,
    /// The `group "…";` heading the next fields go under, and how many fields came before it,
    /// to find a heading with no field after it. A heading lasts until the next one or the
    /// module's end, whatever is written between.
    group: Option<(String, Pos, usize)>,
}

impl<'t> Parser<'t, '_> {
    /// Whether one of a module's field lines is next, rather than a method, a block or code:
    /// a field (`int hp: 10;`, `private static int count: 0;`, `lock float most: 9;`,
    /// `Door front;`, `method int(int n) rule: nothing;`), a field given a new starting value
    /// (`cost: 7;`), the module's own state (`state: Mood.Calm;`) or a `group "…";` heading.
    /// Shaped as a statement would read a variable, so it's never mistaken for code.
    pub(super) fn field_ahead(&mut self) -> bool {
        let start = self.at;
        let mut marks = 0;
        while self
            .peek_at(marks)
            .is_some_and(|t| t.is_word("private") || t.is_word("static") || t.is_word("lock"))
        {
            marks += 1;
        }
        self.at = start + marks;
        let ahead = self.field_after_marks(marks > 0);
        self.at = start;
        ahead
    }

    fn field_after_marks(&mut self, marked: bool) -> bool {
        let Some(Token {
            kind: Kind::Word(w),
            ..
        }) = self.peek()
        else {
            // `private` in front of nothing that fits: read as a field, whose mistake says what
            // goes there.
            return marked;
        };
        let next = self.peek_at(1);
        let next_is = |sign: &str| next.is_some_and(|t| t.is_sign(sign));
        match w.as_str() {
            "method" => self.method_value_ahead(),
            "async" if next.is_some_and(|t| t.is_word("method")) => {
                // `async method() step: walk;`, looked at from its `method`.
                self.at += 1;
                let ahead = self.method_value_ahead();
                self.at -= 1;
                ahead
            }
            _ if marked => true,
            "group" => next.is_some_and(|t| matches!(t.kind, Kind::Text(_) | Kind::Template(_))),
            "state" => next_is(":"),
            // `Random dice: 42;` makes a generator; `Random.seed(42);` uses the tool box.
            w if Type::from_word(w).is_some() => {
                !(super::values::LIBRARIES.contains(&w) && next_is("."))
            }
            "Kind" if next_is("(") => self.declares_ahead(),
            w if is_reserved(w) => false,
            _ => match next.map(|t| &t.kind) {
                Some(Kind::Sign(":")) => true,
                Some(Kind::Sign("(")) => self.declares_ahead(),
                // `Node? next: nothing;`: a field, so its type's mistake says there's no `?`.
                Some(Kind::Sign("?")) => {
                    matches!(self.peek_at(2).map(|t| &t.kind),
                        Some(Kind::Word(n)) if !is_reserved(n))
                        && self
                            .peek_at(3)
                            .is_some_and(|t| t.is_sign(":") || t.is_sign(";"))
                }
                Some(Kind::Word(second)) => !is_reserved(second),
                _ => false,
            },
        }
    }

    /// One field line, with [`Parser::field_ahead`] true: a field, the module's own state or a
    /// `group` heading.
    pub(super) fn field_line(&mut self, into: &mut Fields) {
        let Some(t) = self.peek() else { return };
        let at = t.pos;
        let start = self.at;
        if t.is_word("group")
            && self
                .peek_at(1)
                .is_some_and(|n| matches!(n.kind, Kind::Text(_) | Kind::Template(_)))
        {
            match self.group_heading() {
                Some(name) => {
                    self.empty_group(&into.group, into.fields.len());
                    into.group = Some((name, at, into.fields.len()));
                }
                None => self.skip_after(start),
            }
        } else if t.is_word("state") && self.peek_at(1).is_some_and(|n| n.is_sign(":")) {
            self.at += 2;
            let value = self.expr().and_then(|v| self.semicolon().map(|_| v));
            match value {
                Some(value) => match &into.state {
                    Some((first, _)) => self.mistakes.add(
                        at,
                        format!(
                            "This module already has its state (line {}). A module has one \
                             state of its own: take out one of the two.",
                            first.line
                        ),
                    ),
                    None => into.state = Some((at, value)),
                },
                None => self.skip_after(start),
            }
        } else {
            match self.field(at) {
                Some(mut field) => {
                    field.group = into.group.as_ref().map(|(name, at, _)| (name.clone(), *at));
                    into.fields.push(field);
                }
                None => self.skip_after(start),
            }
        }
    }

    /// The fields read, once the module's `}` is reached: a heading with nothing after it is
    /// pointed out.
    pub(super) fn fields_done(&mut self, fields: Fields) -> Option<Has> {
        self.empty_group(&fields.group, fields.fields.len());
        (!fields.fields.is_empty() || fields.state.is_some()).then_some(Has {
            fields: fields.fields,
            state: fields.state,
        })
    }

    /// `has { … }`, with `has` next: how fields were written before Cas 0.28 (decision 193).
    /// Its fields are read and kept, so nothing else is said about them, and the mistake shows
    /// them written straight in the module.
    pub(super) fn old_has(&mut self, into: &mut Fields) {
        let pos = self.next().map_or(self.here(), |t| t.pos);
        let Some(open) = self.peek().filter(|t| t.is_sign("{")).map(|t| t.pos) else {
            return;
        };
        self.at += 1;
        // Each field line written without a mistake, to show; and how many there were.
        let mut lines: Vec<String> = Vec::new();
        let mut read = 0;
        loop {
            match self.peek() {
                None => {
                    self.module_unclosed(open);
                    break;
                }
                Some(t) if t.is_word("end") && self.end_set_as_name() => self.end_as_name(),
                Some(t) if t.is_word("end") => {
                    self.module_unclosed(open);
                    break;
                }
                Some(_) if self.at_free_semicolon() => self.at += 1,
                Some(t) if t.is_sign("}") => {
                    self.at += 1;
                    break;
                }
                Some(_) if self.field_ahead() => {
                    let start = self.at;
                    let before = self.mistakes.count();
                    read += 1;
                    self.field_line(into);
                    if self.mistakes.count() == before {
                        lines.push(super::written_line(&self.tokens[start..self.at]));
                    }
                }
                Some(_) => {
                    // A method or code inside it: skipped, as the mistake below says where
                    // fields go.
                    let start = self.at;
                    self.at += 1;
                    self.skip_after(start);
                }
            }
        }
        let message = match lines.len() {
            0 if read > 0 => "Fields go straight in the module now, with no `has { }` around \
                              them (Cas 0.28): take out `has {` and its `}`, and write its fields \
                              on their own."
                .to_string(),
            0 => "Fields go straight in the module now, with no `has { }` around them (Cas \
                  0.28), so this empty `has { }` can be taken out."
                .to_string(),
            n => {
                let mut shown: Vec<String> =
                    lines.iter().take(4).map(|l| format!("`{l}`")).collect();
                if n > 4 {
                    shown.push("the rest".to_string());
                }
                let listed = match shown.split_last() {
                    Some((last, rest)) if !rest.is_empty() => {
                        format!("{} and {last}", rest.join(", "))
                    }
                    _ => shown.concat(),
                };
                let own = if n == 1 { "its" } else { "their" };
                let write = if n < read {
                    format!("its fields on their own, like {listed}")
                } else {
                    format!("{listed} on {own} own")
                };
                format!(
                    "Fields go straight in the module now, with no `has {{ }}` around them (Cas \
                     0.28): take out `has {{` and its `}}`, and write {write}."
                )
            }
        };
        self.mistakes.add(pos, message);
    }

    fn group_heading(&mut self) -> Option<String> {
        self.at += 1;
        let t = self.next()?;
        let name = match &t.kind {
            Kind::Text(name) if name.trim().is_empty() => {
                return self.fail(
                    t.pos,
                    "A group's heading names what the fields after it are for, so it can't be \
                     empty: `group \"Movement\";`.",
                );
            }
            Kind::Text(name) => name.clone(),
            _ => {
                return self.fail(
                    t.pos,
                    "A group's heading is plain text, shown as it is, so it can't have values in \
                     it: write it out, like `group \"Movement\";`.",
                );
            }
        };
        self.semicolon()?;
        Some(name)
    }

    /// A `group` heading with no field after it, before the next heading or the module's end.
    fn empty_group(&mut self, group: &Option<(String, Pos, usize)>, fields: usize) {
        if let Some((name, at, before)) = group {
            if *before == fields {
                self.mistakes.add(
                    *at,
                    format!(
                        "The group \"{name}\" has no fields after it, so there's nothing for its \
                         heading to go over. Put its fields after it, or take it out."
                    ),
                );
            }
        }
    }

    /// With a field's `:` read: where the hints for a Properties panel start, if its value is
    /// followed by them: `5 (0..10, "How fast it walks");`. They're in brackets at the end, just
    /// before the `;`, holding a range of plain numbers, a tip, or a range then a tip. A range
    /// can't be given to a call, so brackets holding one are always hints; brackets holding only
    /// a tip are a call when they follow a name or a `)` or `]` straight away (`greet("Ada")`).
    fn hints_ahead(&self) -> Option<usize> {
        let mut depth = 0usize;
        let mut i = self.at;
        let semicolon = loop {
            let t = self.tokens.get(i)?;
            match &t.kind {
                Kind::Sign("(" | "[" | "{") => depth += 1,
                Kind::Sign(")" | "]" | "}") if depth == 0 => return None,
                Kind::Sign(")" | "]" | "}") => depth -= 1,
                Kind::Sign(";") if depth == 0 => break i,
                Kind::Word(w) if w == "end" => return None,
                _ => {}
            }
            i += 1;
        };
        let close = semicolon.checked_sub(1)?;
        if !self.tokens.get(close)?.is_sign(")") {
            return None;
        }
        // The `(` matching that `)`.
        let mut depth = 0usize;
        let mut open = close;
        loop {
            let t = &self.tokens[open];
            if t.is_sign(")") {
                depth += 1;
            } else if t.is_sign("(") {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            if open <= self.at {
                return None;
            }
            open -= 1;
        }
        if open <= self.at {
            return None;
        }
        let inside = &self.tokens[open + 1..close];
        let number_end = |at: usize| -> Option<usize> {
            let at = if inside.get(at)?.is_sign("-") {
                at + 1
            } else {
                at
            };
            matches!(inside.get(at)?.kind, Kind::Int(_) | Kind::Float(_)).then_some(at + 1)
        };
        let text_at = |at: usize| {
            inside.len() == at + 1 && matches!(inside[at].kind, Kind::Text(_) | Kind::Template(_))
        };
        let ranged = number_end(0)
            .filter(|&j| inside.get(j).is_some_and(|t| t.is_sign("..")))
            .and_then(|j| number_end(j + 1));
        let fits = match ranged {
            Some(j) if j == inside.len() => true,
            Some(j) => inside[j].is_sign(",") && text_at(j + 1),
            None => text_at(0),
        };
        if !fits {
            return None;
        }
        if ranged.is_none() {
            // Brackets holding only text straight after a name, `)` or `]` are a call.
            let before = &self.tokens[open - 1];
            let touching = before.last.line == self.tokens[open].pos.line
                && before.last.column + 1 == self.tokens[open].pos.column;
            let callable = match &before.kind {
                Kind::Word(w) => !matches!(w.as_str(), "true" | "false" | "nothing"),
                Kind::Sign(")" | "]") => true,
                _ => false,
            };
            if callable && touching {
                return None;
            }
        }
        Some(open)
    }

    /// The hints in brackets, with the `(` next (found by [`Parser::hints_ahead`]).
    fn hints(&mut self) -> Option<Hints> {
        let open = self.next()?.pos;
        let mut hints = Hints {
            pos: Some(open),
            ..Hints::default()
        };
        if !matches!(
            self.peek().map(|t| &t.kind),
            Some(Kind::Text(_) | Kind::Template(_))
        ) {
            let low = self.hint_number()?;
            let at = self.next()?.pos;
            let high = self.hint_number()?;
            hints.range = Some(HintRange {
                pos: low.pos.min(at),
                low,
                high,
            });
            self.eat_sign(",");
        }
        if let Some(t) = self.peek() {
            match &t.kind {
                Kind::Text(tip) => hints.tip = Some((tip.clone(), t.pos, false)),
                Kind::Template(_) => hints.tip = Some((String::new(), t.pos, true)),
                _ => {}
            }
            if hints.tip.is_some() {
                self.at += 1;
            }
        }
        // hints_ahead() found the `)`.
        self.at += 1;
        Some(hints)
    }

    /// One end of a hint's range: a plain number, with `-` in front for one below 0.
    fn hint_number(&mut self) -> Option<HintNumber> {
        let first = self.next()?;
        let pos = first.pos;
        let minus = first.is_sign("-");
        let t = if minus { self.next()? } else { first };
        let (text, value, whole) = match &t.kind {
            Kind::Int(digits) => {
                let digits = digits.replace('_', "");
                let value = digits.parse().unwrap_or(f64::INFINITY);
                (digits, value, true)
            }
            Kind::Float(x) => (
                crate::ast::shown(&Expr::new(ExprKind::Float(*x), pos)),
                *x,
                false,
            ),
            _ => {
                let at = t.pos;
                return self.fail(
                    at,
                    "A range's ends are plain numbers, like `(0..10)`, with `-` in front for one \
                     below 0.",
                );
            }
        };
        Some(if minus {
            HintNumber {
                pos,
                text: format!("-{text}"),
                value: -value,
                whole,
            }
        } else {
            HintNumber {
                pos,
                text,
                value,
                whole,
            }
        })
    }

    /// One field: `int hp: 10;`, `lock int most: 99;`, `private static int count: 0;`, or
    /// `Door front;` with no value.
    fn field(&mut self, pos: Pos) -> Option<FieldDef> {
        let (mut private, mut is_static) = self.member_marks();
        let lock = self.at_word("lock");
        if lock {
            self.at += 1;
            // `lock private int …` is as clear as `private lock int …`.
            let (p, s) = self.member_marks();
            private = private.or(p);
            is_static = is_static.or(s);
        }
        if self.at_word("state") && self.peek_at(1).is_some_and(|n| n.is_sign(":")) {
            let at = private.or(is_static).unwrap_or(pos);
            return self.fail(
                at,
                "A module's own state is read by anyone and changed only by its own methods, \
                 one for each module made, so nothing goes in front of it: `state: Mood.Calm;`.",
            );
        }
        // `cost: 7;`, with no type: a field the module it's built on has, given a new starting
        // value (decision 176). The checker finds its type.
        let short = match self.peek() {
            Some(Token {
                kind: Kind::Word(w),
                pos,
                ..
            }) if !is_reserved(w) && self.peek_at(1).is_some_and(|t| t.is_sign(":")) => {
                Some((w.clone(), *pos))
            }
            _ => None,
        };
        let (ty, ty_pos, name, name_pos) = match short.clone() {
            Some((name, name_pos)) => {
                self.at += 1;
                (Type::Unknown, name_pos, name, name_pos)
            }
            None => {
                let (ty, ty_pos) = self.type_word(
                    "Each field starts with its type, then its name and value: \
                     `int hp: 10;`.",
                )?;
                let (name, name_pos) = self.new_name(&ty.word())?;
                (ty, ty_pos, name, name_pos)
            }
        };
        // How the field is written, for messages: `int hp`, or `cost` on its own.
        let written = if short.is_some() {
            name.clone()
        } else {
            format!("{} {name}", ty.word())
        };
        let mut hints = Hints::default();
        let value = match self.peek() {
            Some(t) if t.is_sign(":") => {
                self.at += 1;
                match self.hints_ahead() {
                    Some(open) => {
                        // The value is read on its own, up to the hints' `(`.
                        let all = self.tokens;
                        self.tokens = &all[..open];
                        let value = self.expr();
                        self.tokens = all;
                        let value = value?;
                        if self.at != open {
                            // A line ending without its `;`: the brackets found were the
                            // next line's.
                            let after = self.after_last();
                            if self.peek().is_some_and(|t| t.pos.line > after.line) {
                                return self.fail(
                                    after,
                                    "A `;` is missing at the end of this field. Every field \
                                     ends with `;`: `int hp: 10;`.",
                                );
                            }
                            // Something between the value and its hints: point at it.
                            let at = self.here();
                            return self.fail(
                                at,
                                format!(
                                    "A field's hints go in brackets straight after its value: \
                                     `{written}: … (0..10, \"…\");`. Take out what's between \
                                     them."
                                ),
                            );
                        }
                        hints = self.hints()?;
                        Some(value)
                    }
                    None => Some(self.expr()?),
                }
            }
            Some(t) if t.is_sign(";") => None,
            Some(t) if t.is_sign("=") => {
                return self.fail(
                    t.pos,
                    format!(
                        "Values are set with `:`, not `=`: `{} {name}: …;`.",
                        ty.word()
                    ),
                );
            }
            Some(t) if t.is_sign("(") => {
                return self.fail(
                    t.pos,
                    format!(
                        "A module's methods are written with `method` in front: \
                         `method {name}( … ) {{ … }}`."
                    ),
                );
            }
            _ => {
                let at = self.here();
                return self.fail(
                    at,
                    format!(
                        "A field is written with its type, its name and a value: `{} {name}: …;`.",
                        ty.word()
                    ),
                );
            }
        };
        self.semicolon()?;
        Some(FieldDef {
            pos,
            lock,
            private: private.is_some(),
            is_static: is_static.is_some(),
            ty,
            ty_pos,
            name,
            name_pos,
            value,
            hints,
            group: None,
            short: short.is_some(),
            kept_hints: None,
        })
    }
}
