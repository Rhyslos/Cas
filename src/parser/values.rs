//! Values: numbers, text, names, calls, tools, and the signs between them.
//!
//! From the loosest to the tightest: `either` and the one-line check (`mood is? …`, read in
//! `states.rs`), `??`, `||`, `&&`, `not`, comparing and `in`, ranges (`..` and `by`), `+` and
//! `-`, `*` `/` and `%`, a `-` in front, and then tools and fields after a `.` (`hp.round()`,
//! `Mood.Calm`).

use super::Parser;
use crate::ast::{Arg, BlockBody, Expr, ExprKind, ListItem, Param, Pattern, TextPiece};
use crate::mistake::Pos;
use crate::token::{Kind, Piece, Token};
use crate::words::{is_later_word, is_reserved, not_ready};

/// What to say about a token that doesn't fit where it is, when there's something more
/// useful to say than the general mistake.
pub fn unexpected(t: &Token) -> Option<String> {
    Some(match &t.kind {
        Kind::Sign("=") => {
            "To compare, write `==`; to set a value, write `:`. A single `=` only defines a \
             state's options."
                .to_string()
        }
        Kind::Sign("=>") => "A one-line block names its values before `=>`, each with its \
             type, then gives back one value: `int n => n * 3`."
            .to_string(),
        Kind::Sign("|") => "`|` splits the options of a one-line check, as in \
             `mood is? Calm: 1 | Angry: 2`. To join two questions, write `||`."
            .to_string(),
        Kind::Word(w) if is_later_word(w) => not_ready(w),
        Kind::Word(w) if w == "and" || w == "or" => format!(
            "Questions are joined with `&&` (both) and `||` (either), not `{w}`: \
             `is hp > 0 && alive? then {{ … }}`."
        ),
        _ => return None,
    })
}

/// Cas's ready-made tool boxes, used with a `.` after them: `Maths.sqrt(16)`.
pub const LIBRARIES: &[&str] = &[
    "Maths", "Random", "Vector2", "Vector3", "Rotation", "Grid", "Colour", "Color", "Save", "Json",
];

impl<'t> Parser<'t, '_> {
    /// A whole value. `either` can only start one, and a one-line check (`mood is? …`) can only
    /// follow one: after a sign, each needs brackets.
    pub(super) fn expr(&mut self) -> Option<Expr> {
        self.nested(Self::expr_inside)
    }

    fn expr_inside(&mut self) -> Option<Expr> {
        if self.at_word("either") {
            return self.either();
        }
        let value = self.fallback()?;
        if self.at_word("is") {
            if self.peek_at(1).is_some_and(|t| t.is_sign("?")) {
                return self.pick(value);
            }
            let is = self.peek()?;
            if is.pos.line == self.after_last().line {
                return self.fail(
                    is.pos,
                    "A question starts with `is`: `is mood == Mood.Calm? then { … }`. A one-line \
                     check is written with `is?` after the value: \
                     `mood is? Calm: \"relaxed\" | Angry: \"furious\"`.",
                );
            }
        }
        Some(value)
    }

    pub(super) fn either(&mut self) -> Option<Expr> {
        let pos = self.next()?.pos;
        let question = self.fallback()?;
        if !self.eat_sign("?") {
            let at = self.here();
            return self.fail(
                at,
                "`either` asks a question ending with `?`, then gives two values split by \
                 `or`: `either hp > 5? \"fine\" or \"hurt\"`.",
            );
        }
        let yes = self.expr()?;
        if !self.at_word("or") {
            let at = self.here();
            return self.fail(
                at,
                "`either` needs `or` between its two values: `either hp > 5? \"fine\" or \"hurt\"`.",
            );
        }
        self.at += 1;
        let no = self.expr()?;
        Some(Expr::new(
            ExprKind::Either {
                question: Box::new(question),
                yes: Box::new(yes),
                no: Box::new(no),
            },
            pos,
        ))
    }

    /// Signs that join two values, loosest first, each level reading the next one's values.
    fn joined(
        &mut self,
        signs: &[&'static str],
        next: fn(&mut Self) -> Option<Expr>,
    ) -> Option<Expr> {
        let mut left = next(self)?;
        while let Some(sign) = signs.iter().copied().find(|s| self.at_sign(s)) {
            self.joined_one_more()?;
            self.at += 1;
            let right = next(self)?;
            let pos = left.pos;
            left = Expr::new(
                ExprKind::Binary {
                    sign,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                pos,
            );
        }
        Some(left)
    }

    pub(super) fn fallback(&mut self) -> Option<Expr> {
        self.joined(&["??"], Self::either_side)
    }

    fn either_side(&mut self) -> Option<Expr> {
        self.joined(&["||"], Self::both)
    }

    fn both(&mut self) -> Option<Expr> {
        self.joined(&["&&"], Self::not)
    }

    fn not(&mut self) -> Option<Expr> {
        if self.at_word("not") {
            let pos = self.next()?.pos;
            let value = self.nested(Self::not)?;
            return Some(Expr::new(
                ExprKind::Unary {
                    sign: "not",
                    value: Box::new(value),
                },
                pos,
            ));
        }
        self.compare()
    }

    fn compare(&mut self) -> Option<Expr> {
        const SIGNS: [&str; 6] = ["==", "!=", "<=", ">=", "<", ">"];
        let left = self.range()?;
        let pos = left.pos;
        let joined = if self.at_word("in") {
            self.at += 1;
            let range = self.range()?;
            Expr::new(
                ExprKind::In {
                    value: Box::new(left),
                    range: Box::new(range),
                },
                pos,
            )
        } else if self.at_word("like") || self.at_word("can") {
            let can = self.at_word("can");
            self.at += 1;
            match self.peek() {
                Some(Token {
                    kind: Kind::Word(module),
                    pos: module_pos,
                    ..
                }) if !is_reserved(module) => {
                    self.at += 1;
                    Expr::new(
                        ExprKind::Like {
                            value: Box::new(left),
                            module: module.clone(),
                            module_pos: *module_pos,
                            can,
                            kind: false,
                        },
                        pos,
                    )
                }
                _ => {
                    let at = self.here();
                    let message = if can {
                        "`can` asks whether a module has an ability, so the ability's name \
                         follows it: `is thing can Hittable? then { … }`."
                    } else {
                        "`like` asks what a module really is, so a module's name follows it: \
                         `is hero like Wizard? then { … }`."
                    };
                    return self.fail(at, message);
                }
            }
        } else if let Some(sign) = SIGNS.iter().copied().find(|s| self.at_sign(s)) {
            self.at += 1;
            // `===` and `!==`, from other languages, are read as `==` or `!=` with `=` after.
            if let (Some(t), Some(before)) = (self.peek(), self.tokens.get(self.at - 1)) {
                let touching =
                    t.pos.line == before.last.line && t.pos.column == before.last.column + 1;
                if t.is_sign("=") && touching && (sign == "==" || sign == "!=") {
                    let right = if sign == "==" {
                        "Cas has no `===`: `==` already asks whether two values are exactly the \
                         same: `is lives == 0? then { … }`."
                    } else {
                        "Cas has no `!==`: `!=` already asks whether two values are different: \
                         `is lives != 0? then { … }`."
                    };
                    return self.fail(before.pos, right);
                }
            }
            let right = self.range()?;
            Expr::new(
                ExprKind::Binary {
                    sign,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                pos,
            )
        } else {
            return Some(left);
        };
        if let Some(t) = self
            .peek()
            .filter(|t| SIGNS.iter().any(|s| t.is_sign(s)) || t.is_word("in") || t.is_word("like"))
        {
            // `1 < x < 5`: shown with the program's own values, `1 < x && x < 5`.
            let example = match &joined.kind {
                ExprKind::Binary { sign, left, right } => {
                    let (a, b) = (crate::ast::shown(left), crate::ast::shown(right));
                    let next = self.peek_at(1).map_or("…".to_string(), |n| match &n.kind {
                        Kind::Int(_) | Kind::Float(_) | Kind::Word(_) | Kind::Text(_) => n.shown(),
                        _ => "…".to_string(),
                    });
                    format!("`{a} {sign} {b} && {b} {} {next}`", t.shown())
                }
                _ => "`0 < hp && hp < 10`".to_string(),
            };
            return self.fail(
                t.pos,
                format!("Compare two values at a time, joined with `&&`: {example}."),
            );
        }
        Some(joined)
    }

    fn range(&mut self) -> Option<Expr> {
        let from = self.sum()?;
        if !self.eat_sign("..") {
            if self.at_word("by") {
                let at = self.here();
                return self.fail(at, "`by` sets the step of a range: `10..0 by -2`.");
            }
            return Some(from);
        }
        let to = self.sum()?;
        let by = if self.at_word("by") {
            self.at += 1;
            Some(Box::new(self.sum()?))
        } else {
            None
        };
        let pos = from.pos;
        Some(Expr::new(
            ExprKind::Range {
                from: Box::new(from),
                to: Box::new(to),
                by,
            },
            pos,
        ))
    }

    fn sum(&mut self) -> Option<Expr> {
        self.joined(&["+", "-"], Self::product)
    }

    fn product(&mut self) -> Option<Expr> {
        self.joined(&["*", "/", "%"], Self::negative)
    }

    fn negative(&mut self) -> Option<Expr> {
        if self.at_sign("-") {
            let pos = self.next()?.pos;
            let value = self.nested(Self::negative)?;
            return Some(Expr::new(
                ExprKind::Unary {
                    sign: "-",
                    value: Box::new(value),
                },
                pos,
            ));
        }
        self.tools()
    }

    /// A value followed by any number of tools: `name.trim().upper()`. Each `.` or `[ ]` puts
    /// the value so far inside another, so each counts as one deeper (see
    /// [`super::MOST_NESTED`]).
    pub(super) fn tools(&mut self) -> Option<Expr> {
        let nest = self.nest;
        let value = self.tools_inside();
        self.nest = nest;
        value
    }

    fn tools_inside(&mut self) -> Option<Expr> {
        let mut value = self.single()?;
        while self.at_sign(".") || self.at_sign("[") || self.call_follows(&value) {
            self.deeper()?;
            if self.at_sign("[") {
                value = self.index(value)?;
                continue;
            }
            if self.at_sign("(") {
                // A method held by an array's item, or given back by a call: `steps[i]()`.
                let args = self.arguments(&crate::ast::shown(&value))?;
                let start = value.pos;
                value = Expr::new(
                    ExprKind::CallValue {
                        of: Box::new(value),
                        args,
                        alongside: false,
                    },
                    start,
                );
                continue;
            }
            self.at += 1;
            let Some(Token {
                kind: Kind::Word(name),
                pos,
                ..
            }) = self.peek()
            else {
                let at = self.here();
                return self.fail(
                    at,
                    "A tool's name is missing after `.`, as in `hp.round()`.",
                );
            };
            let pos = *pos;
            self.at += 1;
            if !self.at_sign("(") {
                // `GameState.ActiveGame`, or a field: the checker works out which.
                let start = value.pos;
                value = Expr::named(
                    ExprKind::Field {
                        of: Box::new(value),
                        name: name.clone(),
                        name_pos: pos,
                    },
                    start,
                    pos,
                );
                continue;
            }
            // A tool (`hp.round()`) or a module's method (`pet.bark()`): the checker works out
            // which, and whether named values are allowed.
            let args = self.arguments(name)?;
            let start = value.pos;
            value = Expr::named(
                ExprKind::Tool {
                    of: Box::new(value),
                    name: name.clone(),
                    args,
                },
                start,
                pos,
            );
        }
        Some(value)
    }

    /// Whether a `(` next, on the same line, calls the method `value` holds: after an item
    /// (`steps[i]()`) or a call that gives a method back (`maker()(3)`). Anything else before a
    /// `(` is left for the statement to point out.
    fn call_follows(&self, value: &Expr) -> bool {
        self.at_sign("(")
            && self
                .peek()
                .is_some_and(|t| t.pos.line == self.after_last().line)
            && matches!(
                value.kind,
                ExprKind::Index { .. }
                    | ExprKind::Call { .. }
                    | ExprKind::Tool { .. }
                    | ExprKind::CallValue { .. }
            )
    }

    /// `scores[0]` or `tiles[3, 4]`, with the `[` next.
    fn index(&mut self, of: Expr) -> Option<Expr> {
        let open = self.next()?.pos;
        if self.at_sign("]") {
            return self.fail(
                open,
                format!(
                    "Write the key between `[` and `]`: `{}[0]`.",
                    crate::ast::shown(&of)
                ),
            );
        }
        let mut keys = Vec::new();
        loop {
            keys.push(self.expr()?);
            if self.eat_sign(",") {
                continue;
            }
            if self.eat_sign("]") {
                break;
            }
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "The `[` on line {} isn't closed: write the key, then `]`, as in \
                     `scores[0]`.",
                    open.line
                ),
            );
        }
        let pos = of.pos;
        Some(Expr::new(
            ExprKind::Index {
                of: Box::new(of),
                keys,
            },
            pos,
        ))
    }

    /// `[10, 20, 30]` or `["sword": 10, "apple": 2]`, with the `[` next. The last item may have
    /// a `,` after it.
    fn list(&mut self) -> Option<Expr> {
        let open = self.next()?.pos;
        let mut items = Vec::new();
        loop {
            if self.eat_sign("]") {
                break;
            }
            if self.peek().is_none() || self.at_sign(";") || self.at_word("end") {
                return self.fail(
                    open,
                    format!(
                        "The `[` on line {} isn't closed: it needs a `]` after the last item.",
                        open.line
                    ),
                );
            }
            let first = self.expr()?;
            let item = if self.eat_sign(":") {
                let value = self.expr()?;
                ListItem {
                    key: Some(first),
                    value,
                }
            } else {
                ListItem {
                    key: None,
                    value: first,
                }
            };
            items.push(item);
            if self.eat_sign(",") {
                continue;
            }
            if self.eat_sign("]") {
                break;
            }
            let at = self.here();
            let message = match self.peek() {
                Some(t) if t.is_sign("=") => {
                    "A key is given its item with `:`, not `=`: `[\"sword\": 10]`.".to_string()
                }
                Some(t) if t.is_sign(";") || t.is_word("end") => format!(
                    "The `[` on line {} isn't closed: it needs a `]` after the last item.",
                    open.line
                ),
                _ => "Put a `,` between the items in `[ … ]`, and close it with `]`.".to_string(),
            };
            return self.fail(at, message);
        }
        Some(Expr::new(ExprKind::List(items), open))
    }

    /// One value on its own: a number, text, a name, a call, or a value in brackets.
    fn single(&mut self) -> Option<Expr> {
        let Some(token) = self.peek() else {
            let at = self.after_last();
            return self.fail(at, self.value_missing());
        };
        let pos = token.pos;
        let kind = match &token.kind {
            Kind::Int(digits) => ExprKind::Int(digits.clone()),
            Kind::Float(f) => ExprKind::Float(*f),
            Kind::Text(t) => ExprKind::Text(t.clone()),
            Kind::Template(pieces) => {
                self.at += 1;
                return self.template(pieces, pos);
            }
            Kind::Word(_) if self.one_liner_ahead() => return self.one_liner(),
            Kind::Word(w) => match w.as_str() {
                "new" => return self.new_module(pos),
                // A module's own state, read inside one of its methods.
                "state" => ExprKind::Name("state".to_string()),
                // `base.attack()`, inside a module built on another: the checker says the rest.
                "base" => ExprKind::Name("base".to_string()),
                // The module whose code is running: the checker says where it can be used.
                "self" => ExprKind::SelfWord,
                "true" => ExprKind::Bool(true),
                "false" => ExprKind::Bool(false),
                "nothing" => ExprKind::Nothing,
                w if LIBRARIES.contains(&w) => {
                    let lib = LIBRARIES
                        .iter()
                        .copied()
                        .find(|l| *l == w)
                        .unwrap_or("Maths");
                    if self.peek_at(1).is_some_and(|t| t.is_sign(".")) {
                        self.at += 1;
                        return Some(Expr::new(ExprKind::Library(lib), pos));
                    }
                    let message = match lib {
                        "Maths" => "`Maths` holds the maths tools, used after a `.`: \
                                    `Maths.sqrt(16)`."
                            .to_string(),
                        "Random" => "`Random` holds the tools for random numbers, used after a \
                                     `.`: `Random.int(1, 6)`."
                            .to_string(),
                        "Save" => "`Save` holds the tools for saving, used after a `.`: \
                                   `Save.write(\"slot1\", progress);`."
                            .to_string(),
                        "Json" => "`Json` holds the tools for turning values into JSON text and \
                                   back, used after a `.`: `string text: Json.write(hero);`."
                            .to_string(),
                        "Grid" => "`Grid` is a type. A grid is made with `Grid.filled(width, \
                                   height, start)`: `Grid(int) tiles: Grid.filled(20, 10, 0);`."
                            .to_string(),
                        ty => format!(
                            "`{ty}` is a type. Make a variable with it, like `{ty} at: [0, 1, 5];`."
                        ),
                    };
                    return self.fail(pos, message);
                }
                w @ ("Array" | "key") => {
                    return self.fail(
                        pos,
                        format!(
                            "`{w}` is a type. Make a variable with it, like {}.",
                            if w == "Array" {
                                "`Array(int) scores: [10, 20];`"
                            } else {
                                "`key k: \"sword\";`"
                            }
                        ),
                    );
                }
                "delta" | "dt" => ExprKind::Delta,
                "await" => return self.await_value(),
                // Straight after `await`, `all(…)` and `first(…)` wait for several tasks;
                // anywhere else they're names, and a call is to a method of that name.
                "all" | "first"
                    if self.peek_at(1).is_some_and(|t| t.is_sign("("))
                        && self
                            .at
                            .checked_sub(1)
                            .and_then(|i| self.tokens.get(i))
                            .is_some_and(|t| t.is_word("await")) =>
                {
                    return self.together(w == "first")
                }
                "after" | "every" => return self.timer(w == "every"),
                "tween" => return self.tween_value(),
                "check" => return self.check_value(),
                // `Ease.Out(0.5)`: each way to slide is a tool too.
                "Ease" if self.peek_at(1).is_some_and(|t| t.is_sign(".")) => {
                    self.at += 1;
                    return Some(Expr::new(ExprKind::Library("Ease"), pos));
                }
                "Ease" => {
                    return self.fail(
                        pos,
                        "`Ease` says how a tween slides, after `ease`: \
                         `tween hp: 0 over 2 ease Ease.Out;`. Each way is a tool too, taking how \
                         far through from 0 to 1: `Ease.Out(0.5)`.",
                    );
                }
                "either" => {
                    return self.fail(
                        pos,
                        "After a sign, `either` goes in brackets: \
                         `\"You feel \" + (either hp > 5? \"fine\" or \"hurt\")`.",
                    );
                }
                w if is_later_word(w) => return self.fail(pos, not_ready(w)),
                w if is_reserved(w) => {
                    let at = if token.pos.line == self.after_last().line || self.at == 0 {
                        pos
                    } else {
                        self.after_last()
                    };
                    if self.own_word_as_name() {
                        // `print(end)`, `end + 1`: a name that is one of Cas's own words.
                        self.at += 1;
                        return self.fail(pos, super::own_word_as_name(w));
                    }
                    let message = if w == "end" || w == "then" {
                        self.value_missing()
                    } else {
                        format!(
                            "`{w}` is one of Cas's own words, so it can't be used as a value. \
                             If it's meant as a name, give it another one, like `my{}`.",
                            super::statements::capitalised(w)
                        )
                    };
                    return self.fail(at, message);
                }
                name => {
                    self.at += 1;
                    if self.at_sign("(") {
                        let args = self.arguments(name)?;
                        return Some(Expr::new(
                            ExprKind::Call {
                                name: name.to_string(),
                                args,
                                written_order: Vec::new(),
                                callee: crate::ast::Callee::Method,
                                alongside: false,
                            },
                            pos,
                        ));
                    }
                    return Some(Expr::new(ExprKind::Name(name.to_string()), pos));
                }
            },
            Kind::Sign("[") => return self.list(),
            Kind::Sign("(") if self.block_ahead() => return self.block_value(),
            Kind::Sign("(") => {
                let open = pos;
                self.at += 1;
                let inner = self.expr()?;
                if !self.eat_sign(")") {
                    let at = self.here();
                    let message = match self.peek() {
                        Some(t) if t.pos.line == at.line => unexpected(t),
                        _ => None,
                    };
                    return self.fail(
                        at,
                        message.unwrap_or_else(|| {
                            format!(
                                "The `(` on line {} isn't closed: it needs a `)`.",
                                open.line
                            )
                        }),
                    );
                }
                return Some(Expr::new(ExprKind::Brackets(Box::new(inner)), open));
            }
            Kind::Sign("{") => return self.data_value(),
            Kind::Sign(s @ (";" | ")" | "," | "}" | "?")) => {
                let _ = s;
                let at = self.after_last();
                return self.fail(at, self.value_missing());
            }
            Kind::Sign(s) => {
                let message =
                    unexpected(token).unwrap_or_else(|| format!("A value can't start with `{s}`. Write a value here, like `1`, `\"text\"` or a name."));
                return self.fail(pos, message);
            }
        };
        self.at += 1;
        Some(Expr::new(kind, pos))
    }

    /// With `(` next: whether a block made on the spot starts here, `(int n) { … }`, rather
    /// than a value in brackets. A type and a name together can't start a value.
    fn block_ahead(&self) -> bool {
        match self.peek_at(1).map(|t| &t.kind) {
            Some(Kind::Sign(")")) => self
                .peek_at(2)
                .is_some_and(|t| t.is_sign("{") || t.is_sign("=>")),
            Some(Kind::Word(w)) if w == "method" => true,
            _ => self.type_end(1).is_some_and(|j| {
                matches!(self.peek_at(j), Some(Token { kind: Kind::Word(n), .. }) if !is_reserved(n))
            }),
        }
    }

    /// `(int n) { return n * 3; }`, with the `(` next.
    fn block_value(&mut self) -> Option<Expr> {
        let open = self.next()?.pos;
        let mut params = Vec::new();
        if !self.eat_sign(")") {
            loop {
                params.push(self.param()?);
                self.most_values(params.len(), "This block")?;
                if self.eat_sign(",") {
                    continue;
                }
                if self.eat_sign(")") {
                    break;
                }
                let at = self.here();
                return self.fail(
                    at,
                    format!(
                        "The `(` on line {} isn't closed: it needs a `)`, with a `,` between the \
                         block's values.",
                        open.line
                    ),
                );
            }
        }
        if let Some(t) = self.peek().filter(|t| t.is_sign("=>")) {
            let message = if params.is_empty() {
                "A one-line block names its values before `=>`. A block with no values is \
                 written in braces: `() { return 3; }`."
            } else {
                "A one-line block has no brackets of its own: `int n => n * 3`. With brackets, \
                 the block goes in braces: `(int n) { return n * 3; }`."
            };
            return self.fail(t.pos, message);
        }
        let body = self.block(
            "A block made on the spot goes in braces after its values: \
             `(int n) { return n * 3; }`.",
        )?;
        Some(Expr::new(
            ExprKind::Block {
                params,
                body: BlockBody::Statements(body),
            },
            open,
        ))
    }

    /// Whether a one-line block starts here: its values, each a type and a name, split by `,`,
    /// then `=>`.
    fn one_liner_ahead(&self) -> bool {
        let mut i = 0;
        loop {
            let Some(j) = self.type_end(i) else {
                return false;
            };
            let name = matches!(self.peek_at(j), Some(Token { kind: Kind::Word(w), .. })
                if !is_reserved(w));
            if !name {
                return false;
            }
            match self.peek_at(j + 1) {
                Some(t) if t.is_sign("=>") => return true,
                Some(t) if t.is_sign(",") => i = j + 2,
                _ => return false,
            }
        }
    }

    /// `int a, int b => a > b`, with the first type next.
    fn one_liner(&mut self) -> Option<Expr> {
        let pos = self.peek()?.pos;
        let mut params = Vec::new();
        loop {
            let (ty, ty_pos) =
                self.type_word("A one-line block's values each have a type: `int n => n * 3`.")?;
            let (name, at) = self.new_name(&ty.word())?;
            params.push(Param {
                ty,
                ty_pos,
                name,
                pos: at,
                default: None,
            });
            self.most_values(params.len(), "This block")?;
            if !self.eat_sign(",") {
                break;
            }
        }
        // one_liner_ahead() found the `=>`.
        self.at += 1;
        let value = self.expr()?;
        Some(Expr::new(
            ExprKind::Block {
                params,
                body: BlockBody::Value(Box::new(value)),
            },
            pos,
        ))
    }

    /// `new Dog`, or `new Dog { name: "Bo", hp: 3 }`, with `new` next. Or a module made from
    /// a blueprint (decision 175): `new k` (read as a module's name: the checker tells them apart),
    /// `new pool[n]`, or anything in brackets, `new (blueprints.first())`. A `.` after the name
    /// still belongs to the new module, as ever: `new Runner.top`.
    fn new_module(&mut self, pos: Pos) -> Option<Expr> {
        self.at += 1;
        let (module, module_pos) = match self.peek() {
            Some(Token {
                kind: Kind::Word(w),
                pos,
                ..
            }) if !is_reserved(w) => (w.clone(), *pos),
            Some(t) if t.is_sign("(") => {
                let kind = self.single()?;
                return self.new_braces(pos, crate::ast::shown(&kind), kind.pos, Some(kind));
            }
            _ => {
                let at = self.here();
                return self.fail(
                    at,
                    "`new` makes a module from a template, so the module's name follows it: \
                     `new Dog`. To make one from a blueprint, write the blueprint there: `new b`, or \
                     `new (blueprints.first())`.",
                );
            }
        };
        self.at += 1;
        if let Some(t) = self.peek().filter(|t| t.is_sign("(")) {
            // Modules' names start with a capital letter, by habit; a method's don't.
            let message = if module.starts_with(|c: char| c.is_lowercase()) {
                format!(
                    "`new` makes a module from a template's name or from a blueprint, and \
                     `{module}( … )` is a call. To make one from the blueprint it gives back, put the \
                     call in brackets: `new ({module}( … ))`."
                )
            } else if let Some(end) = self.types_given_end(0) {
                // `new Pool(Bullet)`: the type goes on the variable (decision 179).
                let given: Vec<String> = self.tokens[self.at..self.at + end]
                    .iter()
                    .map(Token::shown)
                    .collect();
                let given = given.join("").replace(',', ", ");
                format!(
                    "The type a module takes goes on the variable, not after `new`: \
                     `{module}{given} p: new {module};`."
                )
            } else {
                format!(
                    "A module is made with `new {module}`, without brackets. To give its fields \
                     values, add them in braces: `new {module} {{ hp: 5 }}`."
                )
            };
            return self.fail(t.pos, message);
        }
        if self.at_sign("[") {
            // `new pool[n]`: an item of an array of blueprints.
            let nest = self.nest;
            let mut kind = Expr::new(ExprKind::Name(module), module_pos);
            while self.at_sign("[") {
                self.deeper()?;
                kind = self.index(kind)?;
            }
            self.nest = nest;
            return self.new_braces(pos, crate::ast::shown(&kind), module_pos, Some(kind));
        }
        self.new_braces(pos, module, module_pos, None)
    }

    /// The rest of `new …`: the fields in braces, if any, after the module's name or the blueprint.
    fn new_braces(
        &mut self,
        pos: Pos,
        module: String,
        module_pos: Pos,
        kind: Option<Expr>,
    ) -> Option<Expr> {
        let mut fields = Vec::new();
        let braces = self.at_sign("{")
            && (self.peek_at(1).is_some_and(|t| t.is_sign("}"))
                || self.peek_at(2).is_some_and(|t| t.is_sign(":")));
        if braces {
            let open = self.next()?.pos;
            loop {
                if self.eat_sign("}") {
                    break;
                }
                let (name, at) = match (self.peek(), self.peek_at(1)) {
                    (
                        Some(Token {
                            kind: Kind::Word(w),
                            pos,
                            ..
                        }),
                        Some(colon),
                    ) if colon.is_sign(":") => (w.clone(), *pos),
                    _ => {
                        let at = self.here();
                        let message = match self.peek() {
                            Some(t) if t.is_sign(";") || t.is_word("end") => format!(
                                "The `{{` on line {} isn't closed: it needs a `}}` after the \
                                 last field.",
                                open.line
                            ),
                            _ => format!(
                                "Inside `new {module} {{ }}`, each field is named, then `:` and \
                                 its value, split by `,`: `new {module} {{ name: \"Bo\" }}`."
                            ),
                        };
                        return self.fail(at, message);
                    }
                };
                self.at += 2;
                let value = self.expr()?;
                fields.push((name, at, value));
                if self.eat_sign(",") {
                    continue;
                }
                if self.eat_sign("}") {
                    break;
                }
                let at = self.here();
                return self.fail(
                    at,
                    format!(
                        "Put a `,` between the fields in `new {module} {{ … }}`, and close it with \
                         `}}`."
                    ),
                );
            }
        }
        Some(Expr::new(
            ExprKind::New {
                module,
                module_pos,
                fields,
                kind: kind.map(Box::new),
            },
            pos,
        ))
    }

    fn value_missing(&self) -> String {
        match self.at.checked_sub(1).and_then(|i| self.tokens.get(i)) {
            Some(t) => format!(
                "A value is missing after `{}`. Write one there, like `1`, `\"text\"` or a name.",
                t.shown()
            ),
            None => {
                "A value is missing here. Write one, like `1`, `\"text\"` or a name.".to_string()
            }
        }
    }

    /// Text with values in it: each value's tokens are read on their own.
    fn template(&mut self, pieces: &'t [Piece], pos: Pos) -> Option<Expr> {
        let mut parts = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Text(t) => parts.push(TextPiece::Text(t.clone())),
                Piece::Value(tokens, open, written) => {
                    if tokens.is_empty() {
                        // Already pointed out by the lexer.
                        return None;
                    }
                    let mut inner = Parser {
                        file: self.file,
                        tokens,
                        at: 0,
                        mistakes: &mut *self.mistakes,
                        resynced: false,
                        nest: self.nest,
                        links: self.links,
                        gave_up: None,
                        in_data_shape: self.in_data_shape,
                    };
                    let value = inner.expr();
                    let left_over = inner.peek();
                    let (links, gave_up) = (inner.links, inner.gave_up);
                    self.links = links;
                    if gave_up.is_some() {
                        self.gave_up = gave_up;
                        self.at = self.tokens.len();
                        return None;
                    }
                    let value = value?;
                    if let Some(t) = left_over {
                        let message = unexpected(t).unwrap_or_else(|| {
                            "Only one value goes between `{` and `}` in text. Give each value its own \
                             braces: `\"{a} and {b}\"`."
                                .to_string()
                        });
                        let _ = open;
                        return self.fail(t.pos, message);
                    }
                    let pattern = match written {
                        Some((text, at)) => Some(Box::new(self.pattern(text, *at)?)),
                        None => None,
                    };
                    parts.push(TextPiece::Value(value, pattern));
                }
            }
        }
        Some(Expr::new(ExprKind::Template(parts), pos))
    }

    /// A number's pattern, as written after the `:` in `"{price:0.00}"`: `+` first if any,
    /// then zeros (`000`) or a width (`3`), then `.` and zeros for decimals.
    fn pattern(&mut self, text: &str, pos: Pos) -> Option<Pattern> {
        let written = text.trim();
        let forms = "A number's pattern after `:` is written with `000` (at least that many \
                     digits, zeros in front: `007`), or a width like `3` (spaces in front: `  7`), \
                     then `.00` for that many decimals (`0.00` gives `3.50`), and `+` first to \
                     always show the sign (`+0` gives `+3`).";
        if written.contains([',', '#']) {
            return self.fail(
                pos,
                format!(
                    "`{written}` asks for thousands split with `,`, which Cas's patterns don't \
                     do yet. {forms}"
                ),
            );
        }
        let bad = |s: &mut Self| -> Option<Pattern> {
            let shown = if written.is_empty() {
                "Nothing follows the `:` in these braces.".to_string()
            } else {
                format!("`{written}` isn't a number's pattern.")
            };
            s.fail(pos, format!("{shown} {forms}"))
        };
        let (plus, rest) = match written.strip_prefix('+') {
            Some(rest) => (true, rest),
            None => (false, written),
        };
        let (whole, decimals) = match rest.split_once('.') {
            Some((whole, after)) => (whole, Some(after)),
            None => (rest, None),
        };
        if whole.is_empty() || !whole.chars().all(|c| c.is_ascii_digit()) {
            return bad(self);
        }
        let decimals = match decimals {
            Some(d) if d.is_empty() || !d.chars().all(|c| c == '0') => return bad(self),
            Some(d) => Some(d.len()),
            None => None,
        };
        let (zeros, width) = if whole.chars().all(|c| c == '0') {
            (whole.len(), 0)
        } else if whole.starts_with('0') {
            return self.fail(
                pos,
                format!(
                    "`{written}` mixes zeros and a width. Write zeros for zeros in front \
                     (`000`), or a width for spaces in front (`3`), not both. {forms}"
                ),
            );
        } else {
            (0, whole.parse().unwrap_or(usize::MAX))
        };
        if zeros.max(width).max(decimals.unwrap_or(0)) > 99 {
            return self.fail(
                pos,
                format!(
                    "`{written}` is too long: a pattern goes up to 99 digits, 99 wide or 99 \
                     decimals. Use a smaller one, like `000` or `0.00`."
                ),
            );
        }
        Some(Pattern {
            plus,
            zeros,
            width,
            decimals,
            written: written.to_string(),
            pos,
        })
    }

    /// `( value, value, … )` after a method's or tool's name, with the `(` next. Values may be
    /// named: `(x: 3, y: 5)`.
    pub(super) fn arguments(&mut self, name: &str) -> Option<Vec<Arg>> {
        let open = self.next()?.pos;
        let mut args = Vec::new();
        if self.eat_sign(")") {
            return Some(args);
        }
        loop {
            let named = match (self.peek(), self.peek_at(1)) {
                (
                    Some(Token {
                        kind: Kind::Word(w),
                        pos,
                        ..
                    }),
                    Some(colon),
                ) if colon.is_sign(":") => {
                    self.at += 2;
                    Some((w.clone(), *pos))
                }
                _ => None,
            };
            if self.at_sign(")")
                || self.at_sign(";")
                || self.peek().is_none()
                || (self.at_word("end") && !self.own_word_as_name())
            {
                // `print(;` or `print(` at a line's end.
                return self.fail(open, missing_bracket(name, open));
            }
            let value = self.expr()?;
            args.push(Arg {
                written_name: named.clone(),
                name: named,
                value,
            });
            let token = self.peek();
            match token {
                Some(t) if t.is_sign(",") => {
                    self.at += 1;
                    if self.at_sign(")") {
                        self.at += 1;
                        return self.fail(
                            t.pos,
                            "There's a `,` with nothing after it. Take it out, or write the \
                             value that's missing after it.",
                        );
                    }
                }
                Some(t) if t.is_sign(")") => {
                    self.at += 1;
                    return Some(args);
                }
                Some(t) if t.pos.line == open.line && !t.is_sign(";") && !t.is_word("end") => {
                    let message = match &t.kind {
                        Kind::Text(_)
                        | Kind::Template(_)
                        | Kind::Int(_)
                        | Kind::Float(_)
                        | Kind::Word(_)
                            if !matches!(&t.kind, Kind::Word(w) if is_later_word(w)) =>
                        {
                            format!("Put a `,` between the values in {name}( … ).")
                        }
                        _ => unexpected(t).unwrap_or_else(|| missing_bracket(name, open)),
                    };
                    return self.fail(t.pos, message);
                }
                _ => {
                    // The bracket was never closed, but the statement ended: carry on from the
                    // next one.
                    self.mistakes.add(open, missing_bracket(name, open));
                    self.eat_sign(";");
                    self.resynced = true;
                    return None;
                }
            }
        }
    }
}

fn missing_bracket(name: &str, open: Pos) -> String {
    format!(
        "The `(` of {name}( on line {} isn't closed: it needs a `)`.",
        open.line
    )
}
