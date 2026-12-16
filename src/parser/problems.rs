//! Finding problems: `try { … } error (string message) { … }`, `assert` and `test`.

use super::Parser;
use crate::ast::{Statement, TestDef, TryDef};
use crate::mistake::Pos;
use crate::token::Kind;

const TRY_EXAMPLE: &str = "`try { … } error (string message) { print(message); }`";

impl<'t> Parser<'t, '_> {
    /// `try { … } error (string message) { … }`
    pub(super) fn try_statement(&mut self, pos: Pos) -> Option<Statement> {
        self.at += 1;
        let body = self.block(&format!(
            "`try` is followed by the block it watches over, in braces: {TRY_EXAMPLE}."
        ))?;
        self.semicolon_before("error", "`try`", "`} error (string message) { … }`");
        if !self.at_word("error") {
            let at = self.here();
            // `catch`, `except` and `rescue`, from other languages.
            if let Some(Kind::Word(w)) = self.peek().map(|t| &t.kind) {
                if matches!(w.as_str(), "catch" | "except" | "rescue") {
                    let message = format!(
                        "Cas has no `{w}`: the block after `try` is `error`: {TRY_EXAMPLE}."
                    );
                    // Skip the whole other-language block, so it isn't pointed at again.
                    self.at += 1;
                    while self
                        .peek()
                        .is_some_and(|t| !t.is_sign("{") && !t.is_word("end"))
                    {
                        self.at += 1;
                    }
                    if self.at_sign("{") {
                        let _ = self.block("");
                    }
                    self.resynced = true;
                    return self.fail(at, message);
                }
            }
            // The `try` block was read whole, so what follows is the next statement.
            self.resynced = true;
            return self.fail(
                at,
                format!(
                    "A `try` needs its `error` block straight after it, saying what happens when \
                     something goes wrong: {TRY_EXAMPLE}."
                ),
            );
        }
        let error_pos = self.next()?.pos;
        if !self.eat_sign("(") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "After `error`, name the variable that gets the message, in brackets: \
                     {TRY_EXAMPLE}."
                ),
            );
        }
        let (ty, ty_pos) = self.type_word(&format!(
            "The message is text, so its variable is a `string`: {TRY_EXAMPLE}."
        ))?;
        let (name, name_pos) = self.new_name("string")?;
        if !self.eat_sign(")") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "The brackets after `error` hold one variable for the message, then `)`: \
                     {TRY_EXAMPLE}."
                ),
            );
        }
        let handler = self.block(&format!(
            "The `error` block in braces says what happens when something goes wrong: \
             {TRY_EXAMPLE}."
        ))?;
        Some(Statement::Try(TryDef {
            pos,
            body,
            error_pos,
            ty,
            ty_pos,
            name,
            name_pos,
            handler,
        }))
    }

    /// `assert hp >= 0;` or `assert lives <= 3, "too many lives";`
    pub(super) fn assert(&mut self, pos: Pos) -> Option<Statement> {
        self.at += 1;
        if self.at_sign(";") {
            let at = self.here();
            return self.fail(
                at,
                "`assert` is followed by what must be true here: `assert hp >= 0;`.",
            );
        }
        let value = self.expr()?;
        let message = if self.eat_sign(",") {
            Some(self.expr()?)
        } else {
            None
        };
        self.semicolon()?;
        Some(Statement::Assert {
            pos,
            value,
            message,
        })
    }

    /// `test "what it shows" { … }`
    pub(super) fn test(&mut self, pos: Pos) -> Option<Statement> {
        self.at += 1;
        let example = "`test \"a hero can't go below 0 hp\" { … }`";
        let name = match self.peek() {
            Some(t) => match &t.kind {
                Kind::Text(text) => {
                    self.at += 1;
                    text.clone()
                }
                Kind::Template(_) => {
                    return self.fail(
                        t.pos,
                        format!(
                            "A test's name is written out in full, without values in `{{ }}`: \
                             {example}."
                        ),
                    )
                }
                _ => {
                    let at = self.here();
                    return self.fail(
                        at,
                        format!("A test's name goes in quotes after `test`, saying what it shows: {example}."),
                    );
                }
            },
            None => {
                let at = self.here();
                return self.fail(at, format!("A test needs a name in quotes: {example}."));
            }
        };
        if name.trim().is_empty() {
            return self.fail(
                pos,
                format!("A test's name says what it shows, so it can't be empty: {example}."),
            );
        }
        let body = self.block(&format!(
            "A test's lines go in braces after its name: {example}."
        ))?;
        Some(Statement::Test(TestDef { pos, name, body }))
    }
}
