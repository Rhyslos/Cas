//! A field's hints for a Properties panel: `float speed: 5 (0..10, "How fast it walks");`
//! (decision 163). Cas only checks them before running; they never clamp a value.

use super::{Checker, INT_MAX};
use crate::ast::{Expr, ExprKind, FieldDef, Type};

impl Checker<'_> {
    /// Checks a field's range and tip: a range only on a number, its ends fitting the field's
    /// type and the smaller first, and a starting value written plainly inside it.
    pub(super) fn field_hints(&mut self, f: &FieldDef) {
        let kept = f.kept_hints.clone().unwrap_or(crate::ast::KeptHints {
            range_from: None,
            tip: false,
        });
        // Hints kept from the field a short field gives a new starting value are checked
        // where they're written; only its own starting value is checked here.
        if let Some((_, at, true)) = f.hints.tip.as_ref().filter(|_| !kept.tip) {
            self.mistakes.add(
                *at,
                "A tip is plain text, shown as it is, so it can't have values in it. Write it \
                 out, and use `\\{` for a brace.",
            );
        }
        if f.private && f.hints.pos.is_some() {
            if let Some(at) = f.hints.pos {
                self.mistakes.hint(
                    at,
                    format!(
                        "`{}` is private, so a Properties panel doesn't show it: its hints are \
                         only notes for whoever reads the code. Take `private` out if it should \
                         show.",
                        f.name
                    ),
                );
            }
        }
        if let Some(from) = &kept.range_from {
            self.start_in_kept_range(f, from);
            return;
        }
        let Some(range) = &f.hints.range else { return };
        let (low, high) = (&range.low, &range.high);
        let name = &f.name;
        let tip = match &f.hints.tip {
            Some((tip, _, false)) => format!(" (\"{tip}\")"),
            _ => String::new(),
        };
        match &f.ty {
            Type::Int | Type::BigInt | Type::Float | Type::Unknown => {}
            other => {
                let written = f
                    .value
                    .as_ref()
                    .map(crate::ast::shown)
                    .unwrap_or_else(|| "…".to_string());
                let keep = if tip.is_empty() {
                    format!(
                        " Take the range out: `{} {name}: {written};`.",
                        other.word()
                    )
                } else {
                    format!(" Keep its tip: `{} {name}: {written}{tip};`.", other.word())
                };
                self.mistakes.add(
                    range.pos,
                    format!(
                        "`{name}` is {}, so it has no range: a range is for numbers (`int`, \
                         `float` and `bigInt`), the smallest and largest it should be.{keep}",
                        other.plain()
                    ),
                );
                return;
            }
        }
        if f.ty.is_whole() {
            for end in [low, high] {
                if !end.whole {
                    self.mistakes.add(
                        end.pos,
                        format!(
                            "`{name}` is {}, so its range's ends are whole numbers, and `{}` \
                             isn't one. Write `{}..{}`.",
                            f.ty.plain(),
                            end.text,
                            whole_text(low.value.floor()),
                            whole_text(high.value.ceil())
                        ),
                    );
                    return;
                }
            }
            if f.ty == Type::Int {
                for end in [low, high] {
                    if end.value.abs() > INT_MAX as f64 {
                        self.mistakes.add(
                            end.pos,
                            format!(
                                "`{}` is past 9,007,199,254,740,991, the most an `int` holds, so \
                                 it can't be an end of `{name}`'s range. Make `{name}` a `bigInt`, \
                                 or bring the end in.",
                                end.text
                            ),
                        );
                        return;
                    }
                }
            }
        }
        if low.value > high.value {
            self.mistakes.add(
                range.pos,
                format!(
                    "The range `{}..{}` goes the wrong way round: the smallest comes first. \
                     Write `{}..{}`.",
                    low.text, high.text, high.text, low.text
                ),
            );
            return;
        }
        if let Some(start) = f.value.as_ref().and_then(plain_number) {
            if start < low.value || start > high.value {
                let value = f.value.as_ref().map(crate::ast::shown).unwrap_or_default();
                let wider = if start < low.value {
                    format!("{value}..{}", high.text)
                } else {
                    format!("{}..{value}", low.text)
                };
                self.mistakes.add(
                    f.value.as_ref().map_or(range.pos, |v| v.pos),
                    format!(
                        "`{name}` starts at {value}, outside its range `{}..{}`. Start it inside \
                         the range, or widen the range: `{wider}`.",
                        low.text, high.text
                    ),
                );
            }
        }
    }
}

impl Checker<'_> {
    /// A short field's starting value (`cost: 12;`) inside the range it keeps from `from`.
    fn start_in_kept_range(&mut self, f: &FieldDef, from: &str) {
        let (Some(range), Some(value)) = (&f.hints.range, &f.value) else {
            return;
        };
        let Some(start) = plain_number(value) else {
            return;
        };
        let (low, high) = (&range.low, &range.high);
        if start >= low.value && start <= high.value {
            return;
        }
        let written = crate::ast::shown(value);
        let wider = if start < low.value {
            format!("{written}..{}", high.text)
        } else {
            format!("{}..{written}", low.text)
        };
        self.mistakes.add(
            value.pos,
            format!(
                "`{0}` starts at {written}, outside the range `{1}..{2}` it has in {from}. Start \
                 it inside the range, or give it a range of its own here: \
                 `{0}: {written} ({wider});`.",
                f.name, low.text, high.text
            ),
        );
    }
}

/// A whole number for a message, without a point: `3`.
fn whole_text(x: f64) -> String {
    format!("{}", x as i64)
}

/// A starting value written out as a plain number (`5`, `-2.5`), as the number it is.
fn plain_number(e: &Expr) -> Option<f64> {
    match &e.kind {
        ExprKind::Int(digits) => digits.replace('_', "").parse().ok(),
        ExprKind::Float(x) => Some(*x),
        ExprKind::Brackets(inner) | ExprKind::ToBig(inner) => plain_number(inner),
        ExprKind::Unary { sign: "-", value } => plain_number(value).map(|x| -x),
        _ => None,
    }
}
