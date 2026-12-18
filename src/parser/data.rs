//! Data blocks: `data Move { float speed; string clip; }`, their values written out
//! (`{ speed: 9, clip: "sprint" }`), and `attach Move: Pose { Idle: { … }; Run: { … }; }`.

use super::Parser;
use crate::ast::{AttachDef, AttachEntry, DataDef, DataValueDef, Expr, ExprKind, Statement};
use crate::mistake::Pos;
use crate::token::{Kind, Token};
use crate::words::is_reserved;

impl<'t> Parser<'t, '_> {
    /// `data Move { float speed; string clip; }`, with `data` next.
    pub(super) fn data_def(&mut self, pos: Pos) -> Option<Statement> {
        self.at += 1;
        let (name, name_pos) = self.new_name("data")?;
        let Some(open) = self.peek().filter(|t| t.is_sign("{")).map(|t| t.pos) else {
            let at = self.here();
            let message = if self.at_sign("=") || self.at_sign(":") {
                format!(
                    "A data block's values go straight into braces, without `=` or `:`: \
                     `data {name} {{ float speed; string clip; }}`."
                )
            } else {
                format!(
                    "A data block's values go in braces, each with its type and name: \
                     `data {name} {{ float speed; string clip; }}`."
                )
            };
            return self.fail(at, message);
        };
        self.at += 1;
        let mut values = Vec::new();
        let mut broken = false;
        loop {
            match self.peek() {
                None => return self.data_unclosed(open),
                Some(t) if t.is_word("end") && self.end_set_as_name() => self.end_as_name(),
                Some(t) if t.is_word("end") => return self.data_unclosed(open),
                Some(_) if self.at_free_semicolon() => self.at += 1,
                Some(t) if t.is_sign("}") => {
                    self.at += 1;
                    break;
                }
                Some(t) => {
                    let start = self.at;
                    match self.data_value_def(t, &name) {
                        Some(value) => values.push(value),
                        None => {
                            broken = true;
                            self.skip_in_braces(start);
                        }
                    }
                }
            }
        }
        if values.is_empty() && broken {
            self.resynced = true;
            return None;
        }
        if values.is_empty() {
            // The whole block is read already: nothing more to skip.
            self.resynced = true;
            return self.fail(
                name_pos,
                format!(
                    "`{name}` has no values in its braces. A data block holds at least one, \
                     with its type and name: `data {name} {{ float speed; }}`."
                ),
            );
        }
        Some(Statement::Data(DataDef {
            pos,
            name,
            name_pos,
            values,
        }))
    }

    /// One value in a data block's shape, `float speed;`, with its first token `t` next.
    fn data_value_def(&mut self, t: &Token, data: &str) -> Option<DataValueDef> {
        if t.is_word("method") {
            return self.fail(
                t.pos,
                format!(
                    "A data block holds values only, never methods. To give `{data}` methods, \
                     make it a module: `module {data} {{ … method … }}`, its fields straight in it."
                ),
            );
        }
        if t.is_word("lock") {
            return self.fail(
                t.pos,
                format!(
                    "A data block's values can't be locked one by one. To keep a whole data \
                     block from changing, lock the variable that holds it: \
                     `lock {data} kept: {{ … }};`."
                ),
            );
        }
        if t.is_word("has") || t.is_word("state") {
            return self.fail(
                t.pos,
                format!(
                    "A data block holds plain values, each with its type and name, like \
                     `float speed;`. For fields and a state of its own, make `{data}` a module."
                ),
            );
        }
        self.in_data_shape = true;
        let read = self.type_word(&format!(
            "Each value in a data block has its type, then its name: `data {data} {{ float \
             speed; }}`."
        ));
        self.in_data_shape = false;
        let (ty, ty_pos) = read?;
        let (name, name_pos) = self.new_name(&ty.word())?;
        match self.peek() {
            Some(t) if t.is_sign(":") || t.is_sign("=") => {
                return self.fail(
                    t.pos,
                    format!(
                        "A data block's shape gives each value's type and name only: `{} \
                         {name};`. Values are given where it's used: `{data} x: {{ {name}: … }};`.",
                        ty.word()
                    ),
                );
            }
            Some(t) if t.is_sign(",") => {
                return self.fail(
                    t.pos,
                    format!(
                        "Each value in a data block ends with `;`: `{} {name};`.",
                        ty.word()
                    ),
                );
            }
            _ => {}
        }
        self.semicolon()?;
        Some(DataValueDef {
            ty,
            ty_pos,
            name,
            name_pos,
        })
    }

    fn data_unclosed<T>(&mut self, open: Pos) -> Option<T> {
        self.mistakes.add_always(
            open,
            format!(
                "The `{{` on line {} isn't closed: it needs a `}}` after the last value.",
                open.line
            ),
        );
        self.resynced = true;
        None
    }

    /// After a mistake inside braces: skips to just past the next `;`, or stops before the `}`
    /// that closes them.
    fn skip_in_braces(&mut self, start: usize) {
        if std::mem::take(&mut self.resynced) {
            return;
        }
        if self.at == start {
            self.at += 1;
        }
        let mut depth = 0usize;
        while let Some(t) = self.peek() {
            if t.is_word("end") || (depth == 0 && t.is_sign("}")) {
                return;
            }
            self.at += 1;
            if t.is_sign("{") {
                depth += 1;
            } else if t.is_sign("}") {
                depth -= 1;
            } else if t.is_sign(";") && depth == 0 {
                return;
            }
        }
    }

    /// `attach Move: Pose { Idle: { speed: 0 }; Run: { speed: 6.5 }; }`, with `attach` next.
    pub(super) fn attach(&mut self, pos: Pos) -> Option<Statement> {
        self.at += 1;
        let how = "`attach` names the data block, then `:` and the state, then each option's \
                   values in braces: `attach Move: Pose { Idle: { … }; Run: { … }; }`.";
        let (data, data_pos) = self.plain_name(how)?;
        if !self.eat_sign(":") {
            let at = self.here();
            return self.fail(at, how);
        }
        let (state, state_pos) = self.plain_name(how)?;
        let Some(open) = self.peek().filter(|t| t.is_sign("{")).map(|t| t.pos) else {
            let at = self.here();
            return self.fail(at, how);
        };
        self.at += 1;
        let mut entries = Vec::new();
        let close = loop {
            match self.peek() {
                None => return self.data_unclosed(open),
                Some(t) if t.is_word("end") && self.end_set_as_name() => self.end_as_name(),
                Some(t) if t.is_word("end") => return self.data_unclosed(open),
                Some(_) if self.at_free_semicolon() => self.at += 1,
                Some(t) if t.is_sign("}") => {
                    self.at += 1;
                    break t.pos;
                }
                Some(_) => {
                    let start = self.at;
                    match self.attach_entry() {
                        Some(entry) => entries.push(entry),
                        None => self.skip_in_braces(start),
                    }
                }
            }
        };
        Some(Statement::Attach(AttachDef {
            pos,
            data,
            data_pos,
            state,
            state_pos,
            entries,
            close,
        }))
    }

    /// A name that isn't one of Cas's own words, next.
    fn plain_name(&mut self, missing: &str) -> Option<(String, Pos)> {
        match self.peek() {
            Some(Token {
                kind: Kind::Word(w),
                pos,
                ..
            }) if !is_reserved(w) => {
                self.at += 1;
                Some((w.clone(), *pos))
            }
            _ => {
                let at = self.here();
                self.fail(at, missing)
            }
        }
    }

    /// `Run: { speed: 6.5, clip: "run" };` in an `attach`.
    fn attach_entry(&mut self) -> Option<AttachEntry> {
        let (path, pos) = self.option_path(
            "Each option in an `attach` is named, then `:` and its values: \
             `Idle: { speed: 0, clip: \"idle\" };`.",
        )?;
        let shown = path.join(".");
        match self.peek() {
            Some(t) if t.is_sign(":") => self.at += 1,
            Some(t) if t.is_sign("=") => {
                return self.fail(
                    t.pos,
                    format!("An option's values are given with `:`, not `=`: `{shown}: {{ … }};`."),
                );
            }
            _ => {
                let at = self.here();
                return self.fail(
                    at,
                    format!(
                        "In an `attach`, each option is followed by `:` and its values: \
                         `{shown}: {{ … }};`."
                    ),
                );
            }
        }
        let value = self.expr()?;
        if self.at_sign(",") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "In an `attach`, each option's values end with `;`, not `,`: \
                     `{shown}: {{ … }};`."
                ),
            );
        }
        self.semicolon()?;
        Some(AttachEntry {
            path,
            pos,
            value,
            covers: Vec::new(),
        })
    }

    /// `{ speed: 9, clip: "sprint" }`, with the `{` next: a data block's values, named, split
    /// by `,`. A last `,` is allowed.
    pub(super) fn data_value(&mut self) -> Option<Expr> {
        let open = self.next()?.pos;
        let mut fields = Vec::new();
        loop {
            if self.eat_sign("}") {
                break;
            }
            let named = match (self.peek(), self.peek_at(1)) {
                (
                    Some(Token {
                        kind: Kind::Word(w),
                        pos,
                        ..
                    }),
                    Some(colon),
                ) if colon.is_sign(":") && !is_reserved(w) => Some((w.clone(), *pos)),
                _ => None,
            };
            let Some((name, at)) = named else {
                let message = match self.peek() {
                    None => Some(format!(
                        "The `{{` on line {} isn't closed: it needs a `}}` after the last value.",
                        open.line
                    )),
                    Some(t) if t.is_sign(";") || t.is_word("end") => Some(format!(
                        "The `{{` on line {} isn't closed: it needs a `}}` after the last value.",
                        open.line
                    )),
                    Some(t)
                        if matches!(&t.kind, Kind::Word(_))
                            && self.peek_at(1).is_some_and(|n| n.is_sign("=")) =>
                    {
                        Some(format!(
                            "A data block's values are given with `:`, not `=`: `{{ {}: … }}`.",
                            t.shown()
                        ))
                    }
                    _ => None,
                };
                let at = self.here();
                let message = message.unwrap_or_else(|| {
                    "Inside `{ }`, each of a data block's values is named, then `:` and the \
                     value, split by `,`: `{ speed: 9, clip: \"sprint\" }`."
                        .to_string()
                });
                return self.fail_in_braces(at, message);
            };
            self.at += 2;
            let Some(value) = self.expr() else {
                if !self.resynced {
                    self.skip_past_close();
                }
                return None;
            };
            fields.push((name, at, value));
            if self.eat_sign(",") {
                continue;
            }
            if self.eat_sign("}") {
                break;
            }
            let at = self.here();
            let message = match self.peek() {
                Some(t) if t.is_sign(";") || t.is_word("end") => format!(
                    "The `{{` on line {} isn't closed: it needs a `}}` after the last value.",
                    open.line
                ),
                _ => "Put a `,` between the values in `{ … }`, and close it with `}`.".to_string(),
            };
            return self.fail_in_braces(at, message);
        }
        Some(Expr::new(ExprKind::DataValue(fields), open))
    }

    /// A mistake inside a data block's `{ }`: skips past its `}` when it's on the way, so the
    /// rest of the statement is skipped as usual and the `}` isn't taken for a stray one.
    fn fail_in_braces<T>(&mut self, at: Pos, message: String) -> Option<T> {
        self.mistakes.add(at, message);
        self.skip_past_close();
        None
    }

    /// Inside a data block's `{ }`: moves past its `}`, unless the statement ends first.
    fn skip_past_close(&mut self) {
        let mut depth = 0usize;
        let mut ahead = 0;
        while let Some(t) = self.peek_at(ahead) {
            if t.is_word("end") || (t.is_sign(";") && depth == 0) {
                return;
            }
            if t.is_sign("{") {
                depth += 1;
            } else if t.is_sign("}") {
                if depth == 0 {
                    self.at += ahead + 1;
                    return;
                }
                depth -= 1;
            }
            ahead += 1;
        }
    }
}
