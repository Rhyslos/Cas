//! Writing a `check` on a value or with questions (decision 174) as Luau: an `if` for each
//! `when`, top to bottom, the first yes winning, and `else` for `or`.

use super::Writer;
use crate::ast::{shown, Block, Case, Expr, ExprKind};
use crate::mistake::Pos;

impl Writer {
    /// As a statement: `do local c = lives; if c == 0 then … elseif … else … end; end;`.
    pub(super) fn choose(
        &mut self,
        line: usize,
        subject: Option<&Expr>,
        cases: &[Case<Block>],
        or: Option<&(Pos, Block)>,
    ) {
        let c = match subject {
            Some(subject) => {
                let value = self.checked(subject, &nothing_checked(subject));
                let c = self.hidden("c");
                self.put(line, &format!("do local {c} = {value};"));
                Some(c)
            }
            None => {
                self.put(line, "do");
                None
            }
        };
        let mut close = line;
        let mut first = true;
        for case in cases {
            let word = if first { "if" } else { "elseif" };
            first = false;
            let asks = self.asks(c.as_deref(), &case.tests);
            self.put(case.pos.line, &format!("{word} {asks} then"));
            self.block(&case.then);
            close = case.then.close.line;
        }
        if let Some((at, block)) = or {
            let word = if first { "if true then" } else { "else" };
            self.put(at.line, word);
            self.block(block);
            close = block.close.line;
            first = false;
        }
        if !first {
            self.put(close, "end;");
        }
        self.put(close, "end;");
    }

    /// As a value: `(if c == 0 then a elseif … else z)`, the value checked worked out once.
    pub(super) fn choose_value(
        &mut self,
        subject: Option<&Expr>,
        cases: &[Case<Expr>],
        or: Option<&(Pos, Box<Expr>)>,
    ) -> String {
        let (c, start) = match subject {
            Some(subject) => {
                let value = self.checked(subject, &nothing_checked(subject));
                (Some(self.hidden("c")), Some(value))
            }
            None => (None, None),
        };
        let mut out = String::from("(");
        for (i, case) in cases.iter().enumerate() {
            let asks = self.asks(c.as_deref(), &case.tests);
            let value = self.value(&case.then);
            let word = if i == 0 { "if" } else { " elseif" };
            out.push_str(&format!("{word} {asks} then {value}"));
        }
        let last = match or {
            Some((_, value)) => self.value(value),
            None => "nil".to_string(),
        };
        if cases.is_empty() {
            out.push_str(&last);
        } else {
            out.push_str(&format!(" else {last}"));
        }
        out.push(')');
        match (c, start) {
            (Some(c), Some(start)) => format!(
                "({}function({c}) return {out} end)({start})",
                self.native_if_hot()
            ),
            _ => out,
        }
    }

    /// What one `when` asks: whether the value in `c` is one of its values or in its ranges,
    /// or, with no value, its question.
    fn asks(&mut self, c: Option<&str>, tests: &[Expr]) -> String {
        let Some(c) = c else {
            return match tests.first() {
                Some(question) => self.yes_or_no(question),
                None => "false".to_string(),
            };
        };
        let asks: Vec<String> = tests
            .iter()
            .map(|t| match &t.kind {
                ExprKind::Range { from, to, .. } => {
                    let (low, high) = (self.value(from), self.value(to));
                    format!("({c} >= {low} and {c} <= {high})")
                }
                _ => format!("{c} == {}", self.value(t)),
            })
            .collect();
        if asks.is_empty() {
            return "false".to_string();
        }
        asks.join(" or ")
    }
}

/// The problem when the value a `check` checks is `nothing`.
fn nothing_checked(subject: &Expr) -> String {
    let s = shown(subject);
    format!(
        "{s} is nothing, so `check` has no value to go by. Give it one first, or a value for \
         nothing with `??`: `check ({s} ?? 0) {{ … }}`."
    )
}
