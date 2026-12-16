//! Checking `try`, `assert` and `test`.

use super::time::Place;
use super::{Checker, Var};
use crate::ast::{shown, Expr, ExprKind, TestDef, TryDef, Type};

impl Checker<'_> {
    /// `try { … } error (string message) { … }`: the message's variable lives in the `error`
    /// block.
    pub(super) fn try_statement(&mut self, t: &mut TryDef) {
        self.block(&mut t.body, &[]);
        self.known_type(&mut t.ty, t.ty_pos);
        if !matches!(t.ty, Type::Text | Type::Unknown) {
            self.mistakes.add(
                t.ty_pos,
                format!(
                    "The message is text, so its variable is a `string`: `error (string {}) {{ … \
                     }}`.",
                    t.name
                ),
            );
        }
        let message = Var {
            ty: Type::Text,
            pos: t.name_pos,
            lock: false,
            maybe_nothing: false,
            counter: false,
        };
        self.block(&mut t.handler, &[(t.name.clone(), message)]);
    }

    /// `assert hp >= 0;` or `assert lives <= 3, "too many lives";`
    pub(super) fn assert(&mut self, value: &mut Expr, message: &mut Option<Expr>) {
        self.expr(value, None);
        self.not_a_range(value);
        if !matches!(value.ty, Type::Bool | Type::Unknown) {
            let s = shown(value);
            self.mistakes.add(
                value.pos,
                format!(
                    "`assert` needs something that's true or false, but `{s}` is {}. Write what \
                     must be true here, like `assert {s} > 0;`.",
                    value.ty.plain()
                ),
            );
        }
        if let Some(message) = message {
            self.expr(message, Some(Type::Text));
            if !matches!(message.ty, Type::Text | Type::Unknown) {
                self.mistakes.add(
                    message.pos,
                    format!(
                        "An `assert`'s message is text, saying what went wrong, but `{}` is {}: \
                         `assert {}, \"…\";`.",
                        shown(message),
                        message.ty.plain(),
                        shown(value)
                    ),
                );
            }
        }
    }

    /// `test "…" { … }`: at the top of the file, each with its own name. It can wait, like the
    /// top of the file.
    pub(super) fn test(&mut self, t: &mut TestDef) {
        if !(self.scopes.is_empty() && self.method.is_none()) {
            self.mistakes.add(
                t.pos,
                format!(
                    "A test is written at the top of the file, not inside a block or method: move \
                     `test \"{}\" {{ … }}` out to the top.",
                    t.name
                ),
            );
            return;
        }
        let key = (t.pos.file, t.name.clone());
        if let Some(first) = self.tests.get(&key) {
            self.mistakes.add(
                t.pos,
                format!(
                    "There's already a test called \"{}\" (line {}). Give each test its own name, \
                     saying what it shows, so `cas test` can tell them apart.",
                    t.name, first.line
                ),
            );
        } else {
            self.tests.insert(key, t.pos);
        }
        self.code_block(&format!("test \"{}\"", t.name), Place::Top, &mut t.body);
    }
}

/// Whether a value is a comparison whose two sides can be worked out again without anything
/// happening twice, so a failed `assert` can show them.
pub fn shows_sides(e: &Expr) -> Option<(&Expr, &Expr)> {
    match &e.kind {
        ExprKind::Brackets(inner) => shows_sides(inner),
        ExprKind::Binary { sign, left, right }
            if matches!(*sign, "==" | "!=" | "<" | ">" | "<=" | ">=")
                && plain(left)
                && plain(right) =>
        {
            Some((left, right))
        }
        _ => None,
    }
}

/// A value read without calling anything: a variable, a field, an item, a part.
fn plain(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Text(_)
        | ExprKind::Bool(_)
        | ExprKind::Nothing
        | ExprKind::Name(_)
        | ExprKind::Me
        | ExprKind::SelfWord
        | ExprKind::ModuleName(_)
        | ExprKind::StateOption { .. }
        | ExprKind::LibValue { .. }
        | ExprKind::Delta => true,
        ExprKind::FieldOf { of, .. }
        | ExprKind::Part { of, .. }
        | ExprKind::DataField { of, .. }
        | ExprKind::Attached { of, .. }
        | ExprKind::Convert(of)
        | ExprKind::ToBig(of)
        | ExprKind::Brackets(of) => plain(of),
        ExprKind::Unary { value, .. } => plain(value),
        ExprKind::Binary { left, right, .. } => plain(left) && plain(right),
        ExprKind::Index { of, keys } => plain(of) && keys.iter().all(plain),
        _ => false,
    }
}

/// Whether a side of a comparison is written out (`0`, `"Bo"`), so there's no need to show it.
pub fn written_out(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Text(_)
        | ExprKind::Bool(_)
        | ExprKind::Nothing
        | ExprKind::StateOption { .. }
        | ExprKind::LibValue { .. } => true,
        ExprKind::Unary { value, .. } | ExprKind::Brackets(value) | ExprKind::ToBig(value) => {
            written_out(value)
        }
        ExprKind::Convert(inner) => written_out(inner),
        _ => false,
    }
}
