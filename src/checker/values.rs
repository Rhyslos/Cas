//! Checking values: their types, whether they might be `nothing`, and calls to methods.

use std::rc::Rc;

use super::modules::{block_vars, method_type};
use super::statements::{always_returns, too_early};
use super::{Checker, Found, Signature, INT_MAX};
use crate::ast::{shown, Arg, BlockBody, Callee, Expr, ExprKind, MethodType, TextPiece, Type};

impl Checker<'_> {
    /// Works out a value's type, pointing out mistakes inside it. `expect` is the type wanted
    /// where the value goes, so a long whole number can be a `bigInt` there.
    pub(super) fn expr(&mut self, e: &mut Expr, expect: Option<Type>) {
        let (ty, maybe_nothing) = self.kind(e, expect);
        e.ty = ty;
        e.maybe_nothing = maybe_nothing;
    }

    fn kind(&mut self, e: &mut Expr, expect: Option<Type>) -> (Type, bool) {
        let pos = e.pos;
        // `mood: Busy;`: where a state's option goes, it can be written without the state's name.
        if let Some(Type::State(state)) = &expect {
            if matches!(e.kind, ExprKind::Name(_) | ExprKind::Field { .. }) {
                let state = state.to_string();
                if let Some(found) = self.bare_option(e, &state) {
                    return found;
                }
            }
        }
        // Values the checker made itself already know their type.
        let known = (e.ty.clone(), e.maybe_nothing);
        match &mut e.kind {
            ExprKind::FieldOf { .. }
            | ExprKind::Held(_)
            | ExprKind::ModuleName(_)
            | ExprKind::BlueprintValue(_)
            | ExprKind::MethodValue { .. }
            | ExprKind::ModuleCall { .. } => known,
            ExprKind::Me => match &self.module {
                Some(module) => (Type::Module(module.as_str().into()), false),
                None => (Type::Unknown, false),
            },
            ExprKind::SelfWord => self.self_word(pos),
            ExprKind::New { .. } => self.new_module(e, expect),
            ExprKind::Like { .. } => self.like(e),
            ExprKind::Block { .. } => self.block_value(e, expect),
            ExprKind::Int(digits) => {
                let fits = digits.parse::<u64>().is_ok_and(|n| n <= INT_MAX);
                if fits {
                    (Type::Int, false)
                } else if expect == Some(Type::BigInt) {
                    (Type::BigInt, false)
                } else {
                    self.mistakes.add(
                        pos,
                        "This whole number is too big for an `int`, which holds whole numbers up \
                         to 9,007,199,254,740,991, and down to minus that. For bigger ones, use \
                         a `bigInt`.",
                    );
                    (Type::Unknown, false)
                }
            }
            ExprKind::Float(f) => {
                if f.is_infinite() {
                    self.mistakes.add(
                        pos,
                        "This number is too big for a `float`, which holds numbers with up to \
                         308 digits before the point. Write a smaller number.",
                    );
                }
                (Type::Float, false)
            }
            ExprKind::Text(_) => (Type::Text, false),
            ExprKind::Template(pieces) => {
                for piece in pieces {
                    if let TextPiece::Value(value, pattern) = piece {
                        self.expr(value, None);
                        self.not_a_range(value);
                        self.not_shown(value);
                        if let Some(pattern) = pattern {
                            self.patterned(value, pattern);
                        }
                    }
                }
                (Type::Text, false)
            }
            ExprKind::Bool(_) => (Type::Bool, false),
            ExprKind::Nothing => (Type::Nothing, true),
            ExprKind::Name(name) if name == "base" => {
                self.base_misused(e);
                (Type::Unknown, true)
            }
            ExprKind::Name(name) => match self.find(name) {
                Found::Var(var) => {
                    self.before_the_top(name, pos);
                    (var.ty, var.maybe_nothing)
                }
                Found::Field(f) => {
                    self.member_clash(name, pos);
                    if self.is_host_field(&f.name) {
                        self.uses_host_field(&f.name, pos);
                    }
                    let of = self.own_holder(&f.owner, f.is_static, &f.name, pos);
                    e.kind = ExprKind::FieldOf {
                        of: Box::new(of),
                        name: f.name.clone(),
                    };
                    (f.ty, true)
                }
                Found::OwnMethod(sig) => {
                    self.member_clash(name, pos);
                    let name = name.clone();
                    let module = self.module.clone().unwrap_or_default();
                    let owner = self.method_owner(&module, &name).unwrap_or(module);
                    let of = self.own_holder(&owner, sig.is_static, &name, pos);
                    e.kind = ExprKind::MethodValue {
                        of: Some(Box::new(of)),
                        name,
                    };
                    (method_type(&sig), false)
                }
                Found::Method => {
                    let sig = self.methods[name.as_str()].clone();
                    e.kind = ExprKind::MethodValue {
                        of: None,
                        name: name.clone(),
                    };
                    (method_type(&sig), false)
                }
                Found::Module if matches!(&expect, Some(Type::Blueprint(_))) => {
                    let name = name.clone();
                    self.kind_value(e, &name)
                }
                Found::Module if self.is_ability(name) => {
                    let module = self
                        .module_that_can(name)
                        .unwrap_or_else(|| "Crate".to_string());
                    self.mistakes.add(
                        pos,
                        format!(
                            "`{name}` is an ability: a list of methods a module promises to \
                             have, not a thing to use by its name. Use a module that can \
                             `{name}`, kept in a variable: `{name} thing: new {module};`, then \
                             `thing.…`."
                        ),
                    );
                    (Type::Unknown, true)
                }
                Found::Module => {
                    let name = name.clone();
                    if let Some(info) = self.modules.get_mut(&name).filter(|m| !m.single) {
                        info.by_name.push((pos, String::new()));
                    }
                    e.kind = ExprKind::ModuleName(name.clone());
                    (Type::Module(name.as_str().into()), false)
                }
                Found::Unknown if self.is_host_field(name) => {
                    self.mistakes.add(
                        pos,
                        format!(
                            "`{name}` is a field the host gives every module it puts on its \
                             things, so it's used inside a module: `module Walker {{ update {{ \
                             print({name}); }} }}`."
                        ),
                    );
                    (Type::Unknown, true)
                }
                Found::Unknown if name == "state" => {
                    let message = self.state_outside_module();
                    self.mistakes.add(pos, message);
                    (Type::Unknown, true)
                }
                Found::Unknown if super::kept::is_kept(name) => {
                    let message = self.kept_outside_module(name);
                    self.mistakes.add(pos, message);
                    (Type::Unknown, true)
                }
                Found::Data => {
                    let example = self.data_example(name);
                    self.mistakes.add(
                        pos,
                        format!(
                            "`{name}` is a data block's shape, not a value. Its values are \
                             written in braces where {} goes: `{name} kept: {example};`.",
                            crate::ast::a(name)
                        ),
                    );
                    (Type::Unknown, true)
                }
                Found::State => {
                    let example = self.first_option(name);
                    self.mistakes.add(
                        pos,
                        format!(
                            "`{name}` is a state, not one of its options. Name the option after \
                             a `.`: `{example}`."
                        ),
                    );
                    (Type::Unknown, true)
                }
                Found::TooEarly(var) => {
                    self.mistakes.add(pos, too_early(name, var.pos.line));
                    (Type::Unknown, true)
                }
                Found::Unknown => {
                    let message = match self.option_needs_state(std::slice::from_ref(name)) {
                        Some(message) => message,
                        None => self.unknown_name(name, false),
                    };
                    self.mistakes.add(pos, message);
                    (Type::Unknown, true)
                }
            },
            ExprKind::Field { of, .. } if is_base(of) => {
                self.base_misused(e);
                (Type::Unknown, true)
            }
            ExprKind::Field { .. } => self.field(e),
            ExprKind::StateOption { state, .. } => (Type::State(state.as_str().into()), false),
            ExprKind::Pick { .. } => self.pick(e, expect),
            ExprKind::Choose { .. } => self.choose_value(e, expect),
            ExprKind::Call { .. } => self.call(e, true),
            ExprKind::CallValue { .. } => self.call_value(e, true),
            ExprKind::Tool { .. } => self.tool(e, true, expect),
            ExprKind::List(_) => self.list(e, expect),
            ExprKind::Index { .. } => self.index(e),
            ExprKind::LibValue { .. }
            | ExprKind::Convert(_)
            | ExprKind::Part { .. }
            | ExprKind::DataField { .. }
            | ExprKind::Attached { .. } => known,
            ExprKind::DataValue(_) => self.data_value(e, expect),
            ExprKind::Library(lib) => {
                // The parser only makes one before a `.`, which `field` and `tool` look at
                // first; this is only reached when that went wrong already.
                let lib = *lib;
                self.mistakes.add(
                    pos,
                    format!("`{lib}` holds tools, used after a `.`, like `Maths.sqrt(16)`."),
                );
                (Type::Unknown, false)
            }
            ExprKind::Unary { sign, value } => {
                let sign = *sign;
                self.expr(value, expect);
                if sign == "not" {
                    self.wants(value, Type::Bool, "`not` turns round a yes or no");
                    (Type::Bool, false)
                } else {
                    if !value.ty.is_number() && !value.ty.is_vector() && value.ty != Type::Unknown {
                        if let Some(message) = minus_goes_last(value) {
                            self.mistakes.add(value.pos, message);
                        } else {
                            self.not_maths("-", value);
                        }
                        return (Type::Unknown, false);
                    }
                    (value.ty.clone(), false)
                }
            }
            ExprKind::Brackets(inner) => {
                self.expr(inner, expect);
                (inner.ty.clone(), inner.maybe_nothing)
            }
            ExprKind::Binary { .. } => self.binary(e, expect),
            ExprKind::Either { question, yes, no } => {
                let expect = expect.clone();
                self.expr(question, None);
                self.wants(
                    question,
                    Type::Bool,
                    "`either` asks a question with a yes or no",
                );
                self.expr(yes, expect.clone());
                self.expr(no, expect.or(Some(yes.ty.clone())));
                self.not_a_range(yes);
                self.not_a_range(no);
                let maybe_nothing = yes.maybe_nothing || no.maybe_nothing;
                match self.unify(yes, no) {
                    Some(ty) => (ty, maybe_nothing),
                    None => {
                        self.mistakes.add(
                            no.pos,
                            format!(
                                "`either` picks one of two values of the same type, but `{}` is \
                                 {} and `{}` is {}. Give both the same type.",
                                shown(yes),
                                yes.ty.plain(),
                                shown(no),
                                no.ty.plain()
                            ),
                        );
                        (Type::Unknown, maybe_nothing)
                    }
                }
            }
            ExprKind::Range { .. } => {
                self.range(e);
                (Type::Range, false)
            }
            ExprKind::In { value, range } => {
                self.expr(value, None);
                if matches!(range.kind, ExprKind::Range { .. }) {
                    self.range(range);
                } else {
                    self.inside(value, range);
                    return (Type::Bool, false);
                }
                match &value.ty {
                    Type::Int | Type::Unknown => {}
                    Type::Float => {
                        let v = shown(value);
                        self.mistakes.add(
                            value.pos,
                            format!(
                                "A range holds whole numbers, and `{v}` is a `float`. Round it \
                                 first (`{v}.round() in …`), or compare: `{v} >= 1 && {v} <= 5`."
                            ),
                        );
                    }
                    other => {
                        self.mistakes.add(
                            value.pos,
                            format!(
                                "A range holds whole numbers, and `{}` is {}. Ask about an \
                                 `int` instead, as in `hp in 1..5`.",
                                shown(value),
                                other.plain()
                            ),
                        );
                    }
                }
                (Type::Bool, false)
            }
            ExprKind::ToBig(inner) => (Type::BigInt, inner.maybe_nothing),
            ExprKind::Delta => (Type::Float, false),
            ExprKind::Await(_) => self.await_value(e, true),
            ExprKind::Together { .. } => self.together_alone(e),
            ExprKind::Timer { .. } => self.timer(e),
            ExprKind::Tween(t) => {
                self.tween(t);
                (Type::Tween, false)
            }
        }
    }

    /// `1..6 by 2`: whole numbers, and a step that isn't 0.
    pub(super) fn range(&mut self, e: &mut Expr) {
        e.ty = Type::Range;
        let ExprKind::Range { from, to, by } = &mut e.kind else {
            return;
        };
        for part in [Some(from), Some(to), by.as_mut()].into_iter().flatten() {
            self.expr(part, None);
            self.not_a_range(part);
            if !matches!(part.ty, Type::Int | Type::Unknown | Type::Range) {
                self.mistakes.add(
                    part.pos,
                    format!(
                        "A range counts with whole numbers (`int`s), but `{}` is {}.{}",
                        shown(part),
                        part.ty.plain(),
                        if part.ty == Type::Float {
                            format!(" Round it first: `{}.round()`.", shown(part))
                        } else {
                            " Use an `int` there, like `0..9`.".to_string()
                        }
                    ),
                );
            }
        }
        if let Some(by) = by {
            if is_zero(by) {
                self.mistakes.add(
                    by.pos,
                    "A range's step can't be 0: it would never get anywhere. Step by another \
                     number, like `by 1` or `by -1`.",
                );
                return;
            }
        }
        self.range_direction(e);
    }

    /// Which way a range counts. Written with plain numbers (`10..1`, `-3..3 by 2`), it counts
    /// whichever way it's written, so `10..1` counts down by 1, and a `by` going the other way
    /// is a mistake. Worked out, it counts up unless it says `by -1`; a range from a worked-out
    /// start to a plain end (`hp..0`) gets a hint, since it may be meant to count down.
    fn range_direction(&mut self, e: &mut Expr) {
        let pos = e.pos;
        let ExprKind::Range { from, to, by } = &mut e.kind else {
            return;
        };
        let (a, b) = (plain_number(from), plain_number(to));
        let step = by.as_deref().map(plain_number);
        match (a, b, step) {
            (Some(a), Some(b), None) if a > b => {
                // Counts down by 1, as written.
                let one = Expr {
                    ty: Type::Int,
                    ..Expr::new(ExprKind::Int("1".to_string()), to.pos)
                };
                *by = Some(Box::new(Expr {
                    ty: Type::Int,
                    ..Expr::new(
                        ExprKind::Unary {
                            sign: "-",
                            value: Box::new(one),
                        },
                        to.pos,
                    )
                }));
            }
            (Some(a), Some(b), Some(Some(step))) if (a < b && step < 0) || (a > b && step > 0) => {
                let range = format!("{}..{}", shown(from), shown(to));
                let (way, sign, fixed) = if a < b {
                    ("up", "above", step.abs())
                } else {
                    ("down", "below", -step.abs())
                };
                self.mistakes.add(
                    by.as_ref().map_or(pos, |b| b.pos),
                    format!(
                        "`{range}` counts {way}, so its step is {sign} 0: \
                         `{range} by {fixed}`. Or write its ends the other way round to count \
                         the other way."
                    ),
                );
            }
            (None, Some(_), None) => {
                let range = format!("{}..{}", shown(from), shown(to));
                self.mistakes.hint(
                    pos,
                    format!(
                        "`{range}` is worked out, so it counts up, and is empty whenever `{}` is \
                         above {}. To count down, write `{range} by -1`; to count up and not see \
                         this again, write `{range} by 1`.",
                        shown(from),
                        shown(to)
                    ),
                );
            }
            _ => {}
        }
    }

    /// A range anywhere but a loop or after `in` is a mistake.
    pub(super) fn not_a_range(&mut self, e: &Expr) {
        if e.ty == Type::Range {
            self.mistakes.add(
                e.pos,
                "A range like `1..6` only goes in a loop (`loop (int i in 1..6)`) or after `in` \
                 (`is hp in 1..5?`).",
            );
        }
    }

    /// A method kept as a value can't be shown as text.
    pub(super) fn not_shown(&mut self, e: &Expr) {
        if let Type::Method(_) = e.ty {
            let s = shown(e);
            self.mistakes.add(
                e.pos,
                format!(
                    "`{s}` is a method, which can't be shown as text. To show what it gives \
                     back, call it: `{s}( … )`."
                ),
            );
        }
    }

    /// A number's pattern in text (`"{price:0.00}"`) goes only on a number. A value whose type
    /// isn't known before running (from a plain `Array`) is checked while running.
    fn patterned(&mut self, e: &Expr, pattern: &crate::ast::Pattern) {
        let fits = e.ty.is_number() || matches!(e.ty, Type::Any | Type::Unknown | Type::Nothing);
        if fits {
            return;
        }
        let s = shown(e);
        let what = match &e.ty {
            Type::Text => "text".to_string(),
            other => other.plain(),
        };
        self.mistakes.add(
            pattern.pos,
            format!(
                "`{s}` is {what}, so `:{}` can't format it. Patterns are for numbers: \
                 `\"{{gold:000}}\"` gives `007`, `\"{{price:0.00}}\"` gives `3.50`. For {what}, \
                 write `{{{s}}}` without a pattern.",
                pattern.written
            ),
        );
    }

    /// A block made on the spot, `(int n) { … }` or `int n => …`, which goes where a method
    /// kept as a value is wanted: its values must be the ones the method's type says.
    fn block_value(&mut self, e: &mut Expr, expect: Option<Type>) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::Block { params, body } = &mut e.kind else {
            unreachable!("block_value() is only given blocks");
        };
        for p in params.iter_mut() {
            self.known_type(&mut p.ty, p.ty_pos);
            if let Some(d) = &p.default {
                self.mistakes.add(
                    d.pos,
                    format!(
                        "A block made on the spot has no default values: it's called with every \
                         value. Write `{} {}` without `:` and what follows it.",
                        p.ty.word(),
                        p.name
                    ),
                );
            }
        }
        let wanted = match &expect {
            Some(Type::Method(m)) => Some(m.clone()),
            _ => None,
        };
        let written = MethodType {
            is_async: false,
            params: params.iter().map(|p| p.ty.clone()).collect(),
            names: params.iter().map(|p| p.name.clone()).collect(),
            gives: wanted.as_ref().and_then(|m| m.gives.clone()),
        };
        if wanted.as_ref().is_some_and(|w| w.is_async) {
            self.mistakes.add(
                pos,
                format!(
                    "An `{}` is wanted here, and a block made on the spot can't wait. Write an \
                     `async method` at the top of the file and use its name here: \
                     `async method step() {{ wait 1; }}`, then `step`.",
                    wanted.as_ref().map(|w| w.word()).unwrap_or_default()
                ),
            );
            return (Type::Unknown, false);
        }
        match &wanted {
            None if expect != Some(Type::Unknown) => {
                self.mistakes.add(
                    pos,
                    "A block made on the spot goes where a method is wanted: in a variable or \
                     value that holds one, like `method int(int n) triple: int n => n * 3;`.",
                );
            }
            Some(want) if want.params != written.params => {
                let values: Vec<String> = want
                    .params
                    .iter()
                    .zip(&want.names)
                    .map(|(t, n)| format!("{} {n}", t.word()))
                    .collect();
                self.mistakes.add(
                    pos,
                    format!(
                        "This block is wanted as `{}`, so it takes {}: write `({}) {{ … }}`.",
                        want.word(),
                        if values.is_empty() {
                            "no values"
                        } else {
                            "the same values"
                        },
                        values.join(", ")
                    ),
                );
            }
            _ => {}
        }
        let vars = block_vars(params);
        let gives = written.gives.clone();
        let outer_place = std::mem::replace(&mut self.place, super::time::Place::Block);
        match body {
            BlockBody::Value(value) => {
                self.scopes.push(std::collections::HashMap::new());
                for (name, var) in vars {
                    self.make_value(&name, var);
                }
                let outer = self
                    .method
                    .replace(("this block".to_string(), gives.clone()));
                self.expr(value, gives.clone());
                self.method = outer;
                self.scopes.pop();
                self.not_a_range(value);
                match (&wanted, &gives) {
                    (Some(want), None) => self.mistakes.add(
                        value.pos,
                        format!(
                            "A one-line block gives back a value, but `{}` gives nothing back. \
                             Write the block in braces instead: `( … ) {{ … }}`.",
                            want.word()
                        ),
                    ),
                    (Some(_), Some(ty)) => {
                        self.fit(ty, value, "What the block gives back");
                    }
                    _ => {}
                }
            }
            BlockBody::Statements(block) => {
                let outer = self
                    .method
                    .replace(("this block".to_string(), gives.clone()));
                let loops = std::mem::take(&mut self.loops);
                self.method_block(block, &vars);
                self.loops = loops;
                self.method = outer;
                if let Some(ty) = &gives {
                    if !always_returns(&block.statements) {
                        self.mistakes.add(
                            pos,
                            format!(
                                "This block gives back {}, but can reach its end without giving \
                                 one: every way through it needs a `return …;`.",
                                ty.plain()
                            ),
                        );
                    }
                }
            }
        }
        self.place = outer_place;
        match wanted {
            Some(want) => (Type::Method(want), false),
            None => (Type::Method(Rc::new(written)), false),
        }
    }

    /// Points out a value that isn't of type `want`. `job` says why it's wanted.
    fn wants(&mut self, e: &Expr, want: Type, job: &str) {
        if e.ty != want && e.ty != Type::Unknown {
            let s = shown(e);
            let fix = match &e.ty {
                Type::State(state) => format!(
                    " Compare it to make a question: `{s} == {}`.",
                    self.first_option(state)
                ),
                Type::Text => format!(" Compare it to make a question: `{s} == \"…\"`."),
                Type::Nothing => " Use `true` or `false` instead.".to_string(),
                Type::Module(_) => format!(" To ask whether it's there, write `{s} != nothing`."),
                Type::Method(_) => format!(" Call it to use what it gives back: `{s}( … )`."),
                Type::Any => format!(" Take it out into a `bool` first: `bool yes: {s};`."),
                Type::Array(_) => format!(" To ask whether it has items, write `{s}.count() > 0`."),
                _ => format!(" Compare it to make a question: `{s} > 0`."),
            };
            self.mistakes
                .add(e.pos, format!("{job}, but `{s}` is {}.{fix}", e.ty.plain()));
        }
    }

    fn not_maths(&mut self, sign: &str, e: &Expr) {
        let s = shown(e);
        let fix = match &e.ty {
            Type::Text => format!(" To read text as a number, write `{s}.int()` or `{s}.float()`."),
            Type::Bool | Type::State(_) | Type::Module(_) => {
                format!(" To show it with text, put it in text: `\"{{{s}}}\"`.")
            }
            Type::Method(_) => format!(" Call it to use what it gives back: `{s}( … )`."),
            Type::Any => format!(" Take it out into a number first: `int n: {s};`."),
            Type::Key => format!(" Take it out into an `int` first: `int n: {s};`."),
            Type::Array(_) if matches!(e.kind, ExprKind::List(_)) => {
                " To use it as a vector, make it one first: `Vector3 step: [0, 1, 0];`.".to_string()
            }
            Type::Array(_) | Type::Grid(_) => {
                format!(" To add up its items, write `{s}.sum()`.")
            }
            Type::Rotation | Type::Colour => {
                " Rotations and colours can't be used in maths in this version of Cas.".to_string()
            }
            Type::Data(data) => match self.data.get(&**data).and_then(|d| d.values.first()) {
                Some((first, _, _)) => {
                    format!(" To use one of its values, name it: `{s}.{first}`.")
                }
                None => " Use a number there, like `1`.".to_string(),
            },
            _ => " Use a number there, like `1`.".to_string(),
        };
        let message = if e.ty == Type::Nothing {
            format!(
                "`nothing` can't be used with `{sign}`: it means no value at all. Use a number \
                 instead, like `0`."
            )
        } else if sign == "+" {
            format!(
                "`+` adds numbers or joins text, and `{s}` is {}.{fix}",
                e.ty.plain()
            )
        } else {
            format!(
                "`{sign}` works on numbers, and `{s}` is {}.{fix}",
                e.ty.plain()
            )
        };
        self.mistakes.add(e.pos, message);
    }

    fn binary(&mut self, e: &mut Expr, expect: Option<Type>) -> (Type, bool) {
        let ExprKind::Binary { sign, left, right } = &mut e.kind else {
            unreachable!("binary() is only given two values joined by a sign");
        };
        let sign = *sign;
        let number_expect = expect.clone().filter(|t| *t == Type::BigInt);
        match sign {
            "??" => {
                self.expr(left, expect.clone());
                self.expr(right, expect.or(Some(left.ty.clone())));
                self.not_a_range(left);
                self.not_a_range(right);
                self.missing_key_fallback(left, right);
                match self.unify(left, right) {
                    Some(ty) => (ty, right.maybe_nothing),
                    None => {
                        self.mistakes.add(
                            right.pos,
                            format!(
                                "`??` gives a fallback of the same type, but `{}` is {} and `{}` \
                                 is {}.{}",
                                shown(left),
                                left.ty.plain(),
                                shown(right),
                                right.ty.plain(),
                                match self.example_value(&left.ty) {
                                    Some(example) => format!(
                                        " Give a fallback that's {}, like `{} ?? {example}`.",
                                        left.ty.plain(),
                                        shown(left)
                                    ),
                                    None => " Give a fallback of the same type.".to_string(),
                                }
                            ),
                        );
                        (Type::Unknown, true)
                    }
                }
            }
            "&&" | "||" => {
                self.expr(left, None);
                self.expr(right, None);
                let job = format!("`{sign}` joins two questions, each a yes or no");
                self.wants(left, Type::Bool, &job);
                self.wants(right, Type::Bool, &job);
                (Type::Bool, false)
            }
            "==" | "!=" => {
                self.group_compared(sign, left, right);
                // `Busy == mood`: an option without its state's name can be on either side, so
                // the side that says the state is read first.
                let swapped = self.may_be_bare(left) && !self.may_be_bare(right);
                let (first, second) = if swapped {
                    (&mut *right, &mut *left)
                } else {
                    (&mut *left, &mut *right)
                };
                self.expr(first, None);
                let second_expect = match &first.ty {
                    Type::BigInt
                    | Type::Vector2
                    | Type::Vector3
                    | Type::Rotation
                    | Type::Colour
                    | Type::Blueprint(_)
                    | Type::Data(_)
                    | Type::State(_) => Some(first.ty.clone()),
                    _ => None,
                };
                if self.bare_group_compared(sign, second, first) {
                    return (Type::Bool, false);
                }
                self.expr(second, second_expect);
                self.not_a_range(left);
                self.not_a_range(right);
                if left.ty != Type::Nothing
                    && right.ty != Type::Nothing
                    && self.unify(left, right).is_none()
                {
                    let fix = match self.example_value(&left.ty) {
                        Some(example) => format!(
                            " Compare it with {}, like `{} {sign} {example}`.",
                            left.ty.plain(),
                            shown(left)
                        ),
                        None => format!(" Compare it with another {}.", left.ty.plain())
                            .replace("another a ", "another ")
                            .replace("another an ", "another "),
                    };
                    self.mistakes.add(
                        left.pos,
                        format!(
                            "`{}` is {} and `{}` is {}, so they can never be the same.{fix}",
                            shown(left),
                            left.ty.plain(),
                            shown(right),
                            right.ty.plain()
                        ),
                    );
                }
                (Type::Bool, false)
            }
            "<" | ">" | "<=" | ">=" => {
                self.expr(left, None);
                let right_expect = (left.ty == Type::BigInt).then_some(Type::BigInt);
                self.expr(right, right_expect);
                // Text compares alphabetically.
                let text = |t: &Type| matches!(t, Type::Text | Type::Unknown);
                if text(&left.ty)
                    && text(&right.ty)
                    && (left.ty == Type::Text || right.ty == Type::Text)
                {
                    return (Type::Bool, false);
                }
                for side in [&**left, &**right] {
                    if side.ty == Type::Text && (right.ty.is_number() || left.ty.is_number()) {
                        let (s, o) = if std::ptr::eq(side, &**left) {
                            (shown(left), shown(right))
                        } else {
                            (shown(right), shown(left))
                        };
                        self.mistakes.add(
                            side.pos,
                            format!(
                                "`{s}` is text and `{o}` is a number, so `{sign}` can't compare \
                                 them. To compare how many letters it has, write \
                                 `{s}.count() {sign} {o}`; to read the text as a number, \
                                 `{s}.int()`."
                            ),
                        );
                        continue;
                    }
                    if side.ty == Type::Nothing {
                        self.mistakes.add(
                            side.pos,
                            format!(
                                "`nothing` can't be compared with `{sign}`: it means no value at \
                                 all. To ask whether a value is there, write `x != nothing`."
                            ),
                        );
                    } else if !side.ty.is_number() && side.ty != Type::Unknown {
                        let s = shown(side);
                        let fix = match &side.ty {
                            Type::State(state) => format!(
                                " For options, `==` asks for exactly one, and `in` for one or any \
                                 inside it: `{s} in {}`.",
                                self.first_option(state)
                            ),
                            Type::Text => format!(
                                " Text compares only with text, alphabetically: \
                                 `{s} {sign} \"m\"`."
                            ),
                            Type::Module(_) => " To ask whether two modules are the very same \
                                 one, use `==`."
                                .to_string(),
                            Type::Any => {
                                format!(" Take it out into a number first: `int n: {s};`.")
                            }
                            Type::Vector2 | Type::Vector3 => {
                                format!(" To compare how long it is, write `{s}.length()`.")
                            }
                            Type::Array(_) => {
                                format!(" To compare how many items it has, write `{s}.count()`.")
                            }
                            Type::Bool => " To compare a yes or no, use `==`.".to_string(),
                            _ => " To ask whether two are the same, use `==`.".to_string(),
                        };
                        self.mistakes.add(
                            side.pos,
                            format!(
                                "`{sign}` compares numbers, or text alphabetically, and `{s}` is \
                                 {}.{fix}",
                                side.ty.plain()
                            ),
                        );
                    }
                }
                if left.ty.is_number() && right.ty.is_number() && self.unify(left, right).is_none()
                {
                    self.mistakes.add(left.pos, big_and_float(left, right));
                }
                (Type::Bool, false)
            }
            _ => {
                // Where a vector is wanted, a list written out in the sum is one:
                // `at +: [1, 0] * delta;`.
                let vector_expect = expect.clone().filter(|t| t.is_vector());
                let may_be_vector = |e: &Expr| {
                    matches!(
                        e.kind,
                        ExprKind::List(_) | ExprKind::Binary { .. } | ExprKind::Brackets(_)
                    )
                };
                let left_expect = match &vector_expect {
                    Some(v) if may_be_vector(left) => Some(v.clone()),
                    _ => number_expect.clone(),
                };
                self.expr(left, left_expect);
                let right_expect = if left.ty.is_vector() && (sign == "+" || sign == "-") {
                    Some(left.ty.clone())
                } else if left.ty == Type::Rotation && sign == "*" {
                    // `facing * [0, 0, 5]` could be a direction turned or one turn after
                    // another: the place it goes says which, or it's a mistake asking.
                    expect
                        .clone()
                        .filter(|t| matches!(t, Type::Vector3 | Type::Rotation))
                } else if sign == "*" && left.ty.is_number() && may_be_vector(right) {
                    vector_expect.or(number_expect)
                } else {
                    number_expect.or((left.ty == Type::BigInt).then_some(Type::BigInt))
                };
                self.expr(right, right_expect);
                self.not_a_range(left);
                self.not_a_range(right);
                if sign == "+" && (left.ty == Type::Text || right.ty == Type::Text) {
                    return (Type::Text, false);
                }
                if left.ty == Type::Rotation || right.ty == Type::Rotation {
                    return self.rotation_maths(sign, left, right);
                }
                if left.ty.is_vector() || right.ty.is_vector() {
                    return self.vector_maths(sign, left, right);
                }
                let mut ok = true;
                for side in [&**left, &**right] {
                    if !side.ty.is_number() && side.ty != Type::Unknown && side.ty != Type::Range {
                        self.not_maths(sign, side);
                        ok = false;
                    }
                }
                if !ok || left.ty == Type::Unknown || right.ty == Type::Unknown {
                    return (Type::Unknown, false);
                }
                if (sign == "/" || sign == "%") && is_zero(right) {
                    self.mistakes.add(
                        right.pos,
                        "Numbers can't be divided by 0. Divide by another number.",
                    );
                }
                match self.unify(left, right) {
                    None => {
                        self.mistakes.add(left.pos, big_and_float(left, right));
                        (Type::Unknown, false)
                    }
                    Some(_) if sign == "/" => (Type::Float, false),
                    Some(ty) => (ty, false),
                }
            }
        }
    }

    /// `prices["pear"] ?? 0`: since 0.20 a key that isn't there stops that piece of code
    /// rather than giving `nothing` (decision 164), so `??` only catches an item that holds
    /// `nothing`. A hint shows `get`, which gives the fallback for a missing key too.
    fn missing_key_fallback(&mut self, left: &Expr, right: &Expr) {
        let mut inner = left;
        while let ExprKind::Brackets(e) = &inner.kind {
            inner = e;
        }
        let ExprKind::Index { of, keys } = &inner.kind else {
            return;
        };
        if !matches!(of.ty, Type::Array(_) | Type::Grid(_)) {
            return;
        }
        let keys: Vec<String> = keys.iter().map(shown).collect();
        let (what, missing) = if matches!(of.ty, Type::Grid(_)) {
            ("a place outside the grid", "outside")
        } else {
            ("a key that isn't there", "missing")
        };
        self.mistakes.hint(
            left.pos,
            format!(
                "`{}` stops this piece of code when it's {missing}: `??` only gives the fallback \
                 for an item that holds `nothing`, not for {what}. Write `{}.get({}, {})` to get \
                 the fallback either way.",
                shown(inner),
                shown(of),
                keys.join(", "),
                shown(right)
            ),
        );
    }

    /// Whether a value fits where a value of type `target` goes, pointing it out if not. An
    /// `int` fits where a `float` or a `bigInt` goes, and is made into one.
    pub(super) fn fit(&mut self, target: &Type, e: &mut Expr, subject: &str) {
        let ty = e.ty.clone();
        if ty == *target || ty == Type::Unknown || *target == Type::Unknown || ty == Type::Nothing {
            return;
        }
        match (target, &ty) {
            (Type::Any, Type::Method(_)) => self.mistakes.add(
                e.pos,
                format!(
                    "A plain `Array` can't hold methods, since what they take can't be checked \
                     as they come out. Keep them in an array of their own type, like \
                     `Array({}) rules: [ … ];`.",
                    ty.word()
                ),
            ),
            (
                Type::Any,
                Type::Task
                | Type::Timer
                | Type::Cooldown
                | Type::Spring
                | Type::Tween
                | Type::Random,
            ) => self.mistakes.add(
                e.pos,
                format!(
                    "A plain `Array` holds values, and `{}` is {}, which keeps time. Keep it in \
                     an array of its own type, like `Array({}) kept: [ … ];`.",
                    shown(e),
                    ty.plain(),
                    ty.word()
                ),
            ),
            // `Cooldown reload: 0.3;`: a number of seconds makes a new cooldown, ready.
            (Type::Cooldown, Type::Int | Type::Float) => {
                if super::time::written_below_zero(e) {
                    self.mistakes.add(
                        e.pos,
                        format!(
                            "A cooldown lasts a number of seconds, and `{}` is below 0. Give it \
                             0 or more: `Cooldown reload: 0.3;`.",
                            shown(e)
                        ),
                    );
                }
                convert(e, Type::Cooldown)
            }
            // `Spring cam: 0.3;`: a number of seconds makes a new spring, at rest.
            (Type::Spring, Type::Int | Type::Float) => {
                if super::time::written_below_zero(e) {
                    self.mistakes.add(
                        e.pos,
                        format!(
                            "A spring catches up in a number of seconds, and `{}` is below 0. \
                             Give it 0 or more: `Spring cam: 0.3;`.",
                            shown(e)
                        ),
                    );
                }
                convert(e, Type::Spring)
            }
            // `Random dice: 42;`: a whole number, its seed, makes a game's own generator.
            (Type::Random, Type::Int) => convert(e, Type::Random),
            (Type::Random, Type::Float) => self.mistakes.add(
                e.pos,
                format!(
                    "A generator of your own starts from a seed, a whole number, and `{}` is a \
                     `float`. Give it a whole number: `Random dice: 42;`, or round it: \
                     `Random dice: ({}).round();`.",
                    shown(e),
                    shown(e)
                ),
            ),
            (Type::Random | Type::Spring | Type::Tween, _) => {
                let s = shown(e);
                let how = match target {
                    Type::Random => "a `Random` is made from a seed, a whole number: \
                                     `Random dice: 42;`"
                        .to_string(),
                    Type::Spring => "a `Spring` is made from the seconds it takes to catch up: \
                                     `Spring cam: 0.3;`"
                        .to_string(),
                    _ => "a `Tween` is made by a tween: `Tween t: tween x: 3 over 1;`".to_string(),
                };
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is {}, and `{s}` is {}: {how}.",
                        target.plain(),
                        ty.plain()
                    ),
                );
            }
            // A `float` keeps showing as one inside a plain `Array`.
            (Type::Any, Type::Float) => convert(e, Type::Any),
            (Type::Any, _) => {}
            (Type::Blueprint(want), _) => {
                let want = want.clone();
                self.fit_kind(&want, e, subject);
            }
            // Inside a method taking a `Blueprint K`: a `K` fits where what every module it names
            // fits is asked for, but only another `K` fits a `K` (see kinds.rs).
            (Type::Module(want), Type::BlueprintOf(has))
                if has
                    .bound
                    .as_ref()
                    .is_some_and(|b| self.fits_module(b, want)) => {}
            (Type::BlueprintOf(k), _) if k.given => {
                let k = k.name.clone();
                let s = shown(e);
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is a `{k}`, whichever type is given where its module is used, \
                         and `{s}` is {}, which might not be one. Only another `{k}` (or \
                         `nothing`) fits: one given to a method as a `{k}`, or kept in a `{k}` \
                         field or an `Array({k})`.",
                        ty.plain()
                    ),
                );
            }
            (Type::BlueprintOf(k), _) => {
                let k = k.name.clone();
                let s = shown(e);
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is the module `{k}` names, whichever the call gives, and `{s}` \
                         is {}, which might be another. Ask first: \
                         `is {s} like {k}? then {{ … }}`, and use it inside.",
                        ty.plain()
                    ),
                );
            }
            (Type::Key, Type::Int | Type::Text | Type::State(_) | Type::Module(_)) => {}
            // Taken out of a plain `Array`, or out of a `key`: checked while running.
            (_, Type::Any)
            | (Type::Int | Type::Text | Type::State(_) | Type::Module(_), Type::Key) => {
                convert(e, target.clone())
            }
            (Type::Colour, Type::Text) => {
                if let ExprKind::Text(code) = &e.kind {
                    if !is_web_code(code) {
                        self.mistakes.add(
                            e.pos,
                            format!(
                                "A colour written as text is a web code: `#` and six letters \
                                 from 0 to 9 and a to f, like `\"#87ceeb\"`, with two more on the \
                                 end for how see-through it is. `{}` isn't one.",
                                shown(e)
                            ),
                        );
                        return;
                    }
                }
                convert(e, Type::Colour);
            }
            (Type::Array(a), Type::Array(b)) | (Type::Grid(a), Type::Grid(b))
                if loosely_same(a, b) => {}
            (Type::Array(_), Type::Array(_)) | (Type::Grid(_), Type::Grid(_)) => {
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is {}, but `{}` is {}. Arrays are shared, not copied, so one \
                         can't stand in for another kind: make the types the same.",
                        target.plain(),
                        shown(e),
                        ty.plain()
                    ),
                );
            }
            (Type::Float, Type::Int) => {}
            (Type::BigInt, Type::Int) => to_big(e),
            (_, Type::Range) => {}
            (Type::Data(want), _) => {
                let example = self.data_example(want);
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is {}, but `{}` is {}. Give it {}'s values in braces: \
                         `{example}`.",
                        target.plain(),
                        shown(e),
                        ty.plain(),
                        crate::ast::a(want)
                    ),
                );
            }
            (Type::Module(want), Type::Module(has))
                if self.fits_module(has, want) || self.also_fits(e, want) => {}
            (Type::Module(want), _) if self.is_ability(want) => {
                let example = match self.module_that_can(want) {
                    Some(m) if self.is_single(&m) => format!(", such as `{m}`"),
                    Some(m) => format!(", such as `new {m}`"),
                    None => String::new(),
                };
                let fix = match &ty {
                    Type::Module(has) if self.is_module(has) => format!(
                        " To let {} be one, write `can {want}` after its name: \
                         `module {has} can {want} {{ … }}`.",
                        crate::ast::a(has)
                    ),
                    _ => String::new(),
                };
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is {}, an ability, but `{}` is {}. Give it a module that \
                         can `{want}`{example}.{fix}",
                        target.plain(),
                        shown(e),
                        ty.plain(),
                    ),
                );
            }
            (Type::Module(want), _) => {
                let made = match self.modules.get(&**want) {
                    Some(m) if m.single => format!("`{want}` itself"),
                    _ => format!("`new {want}`"),
                };
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is {}, but `{}` is {}. Give it {}, or a module built \
                         on one with `like`, such as {made}.",
                        target.plain(),
                        shown(e),
                        ty.plain(),
                        crate::ast::a(want)
                    ),
                );
            }
            (Type::Method(want), Type::Method(got))
                if want.is_async != got.is_async
                    && want.params == got.params
                    && want.gives == got.gives =>
            {
                let message = if got.is_async {
                    format!(
                        "`{}` waits (it's `async`), and {subject} holds a method that doesn't. \
                         Keep it in an `{}` instead, so calling it can run it alongside or wait \
                         for it with `await`.",
                        shown(e),
                        got.word()
                    )
                } else {
                    format!(
                        "{subject} holds an `async` method, one that can wait, and `{}` doesn't \
                         wait. Mark that method `async` (`async method …`), or keep it in a \
                         `{}`.",
                        shown(e),
                        got.word()
                    )
                };
                self.mistakes.add(e.pos, message);
            }
            (Type::Method(want), Type::Method(_)) => self.mistakes.add(
                e.pos,
                format!(
                    "{subject} holds a method that's `{}`, but `{}` is `{}`. Give it a method \
                     that takes the same types of value and gives back the same type.",
                    want.word(),
                    shown(e),
                    ty.word()
                ),
            ),
            (Type::Method(want), _) => self.mistakes.add(
                e.pos,
                format!(
                    "{subject} holds a method that's `{}`, but `{}` is {}. Give it a method's \
                     name, or a block made on the spot, like `{}`.",
                    want.word(),
                    shown(e),
                    ty.plain(),
                    block_example(want)
                ),
            ),
            (_, Type::Method(_)) => {
                let s = shown(e);
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is {}, but `{s}` is a method. To use what it gives back, call \
                         it: `{s}( … )`.",
                        target.plain()
                    ),
                );
            }
            (Type::Int, Type::Float) => {
                let why = if matches!(&e.kind, ExprKind::Binary { sign: "/", .. }) {
                    " (`/` always gives a `float`)"
                } else {
                    ""
                };
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is an `int`, but `{}` is a `float`{why}. Round it first: \
                         `.round()`, `.floor()` or `.ceil()`.",
                        shown(e)
                    ),
                );
            }
            (Type::Int, Type::BigInt) => self.mistakes.add(
                e.pos,
                format!(
                    "{subject} is an `int`, but `{}` is a `bigInt`, which can hold more than an \
                     `int` can. Use a `bigInt` there instead.",
                    shown(e)
                ),
            ),
            (Type::Text, _) => self.mistakes.add(
                e.pos,
                format!(
                    "{subject} is text, but `{}` is {}. To make it text, put it in text: \
                     `\"{{{}}}\"`.",
                    shown(e),
                    ty.plain(),
                    shown(e)
                ),
            ),
            (Type::State(state), Type::Text) if !matches!(e.kind, ExprKind::Text(_)) => {
                let s = shown(e);
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is {}, but `{s}` is text. To find the option it names, write \
                         `{state}.from({s})`, which is `nothing` if there's none.",
                        target.plain()
                    ),
                );
            }
            (Type::State(state), Type::Int) if !matches!(e.kind, ExprKind::Int(_)) => {
                let s = shown(e);
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is {}, but `{s}` is an `int`. To find the option at that \
                         place, counted from 0, write `{state}.from({s})`, which is `nothing` if \
                         there's none.",
                        target.plain()
                    ),
                );
            }
            (Type::State(state), _) => {
                let example = self
                    .option_in(state, e)
                    .unwrap_or_else(|| self.first_option(state));
                self.mistakes.add(
                    e.pos,
                    format!(
                        "{subject} is {}, but `{}` is {}. Give it one of `{state}`'s options, \
                         written with the state's name in front: `{example}`.",
                        target.plain(),
                        shown(e),
                        ty.plain()
                    ),
                );
            }
            _ => self.mistakes.add(
                e.pos,
                format!(
                    "{subject} is {}, but `{}` is {}.{}",
                    target.plain(),
                    shown(e),
                    ty.plain(),
                    example_of(target)
                ),
            ),
        }
    }

    /// A statement that's only a value: it must be a method call, or it does nothing.
    pub(super) fn call_statement(&mut self, e: &mut Expr) {
        match e.kind {
            ExprKind::Await(_) => {
                let (ty, maybe_nothing) = self.await_value(e, false);
                e.ty = ty;
                e.maybe_nothing = maybe_nothing;
                return;
            }
            ExprKind::Timer { .. } => {
                self.expr(e, None);
                return;
            }
            ExprKind::Call { .. } => {
                let (ty, maybe_nothing) = self.call(e, false);
                e.ty = ty;
                e.maybe_nothing = maybe_nothing;
                return;
            }
            ExprKind::CallValue { .. } => {
                let (ty, maybe_nothing) = self.call_value(e, false);
                e.ty = ty;
                e.maybe_nothing = maybe_nothing;
                return;
            }
            ExprKind::Tool { .. } => {
                let (ty, maybe_nothing) = self.tool(e, false, None);
                e.ty = ty;
                e.maybe_nothing = maybe_nothing;
                if matches!(e.kind, ExprKind::ModuleCall { .. }) || e.ty == Type::Unknown {
                    return;
                }
            }
            _ => self.expr(e, None),
        }
        let message = match &e.kind {
            ExprKind::MethodValue { .. } => format!(
                "`{}` is a method. To call it, add brackets: `{}( … );`.",
                shown(e),
                shown(e)
            ),
            ExprKind::New { module, .. } => format!(
                "`{}` makes {}, but doesn't keep it. To keep it, make a variable: \
                 `{module} {}: {};`.",
                shown(e),
                crate::ast::a(module),
                self.free_name("kept"),
                self.written(e.pos).unwrap_or_else(|| shown(e))
            ),
            ExprKind::Tool { of, name, .. } if of.ty == e.ty && !self.names_a_state(of) => {
                self.kept_result(e, of, name)
            }
            _ => match self.written(e.pos) {
                Some(written) => format!(
                    "`{}` works out a value but does nothing with it. To show it, write \
                     `print({written});`.",
                    shown(e)
                ),
                None => format!(
                    "`{}` works out a value but does nothing with it. To show it, put it in \
                     `print( );`, as in `print({});`, keeping what's in its brackets.",
                    shown(e),
                    shown(e)
                ),
            },
        };
        self.mistakes.add(e.pos, message);
    }

    /// A tool that gives a new value of its own type (`scores.sortBy(…)`, `name.trim()`) used
    /// as a statement on its own: the fix keeps the call as written, in a new variable, or
    /// given back to what it was used on when that can be changed.
    fn kept_result(&self, e: &Expr, of: &Expr, tool: &str) -> String {
        let (call, brackets) = match self.written(e.pos) {
            Some(written) => (written, ""),
            None => (shown(e), ", keeping what's in its brackets"),
        };
        let what = match e.ty {
            Type::Array(_) => "a new list",
            Type::Text => "new text",
            _ => "a new value",
        };
        let variable = self.free_name(match tool {
            "sort" | "sortBy" => "sorted",
            "find" => "found",
            "shuffle" => "shuffled",
            "trim" => "trimmed",
            "upper" | "lower" | "replace" | "replaceAll" => "changed",
            "reverse" => "reversed",
            "slice" => "piece",
            "repeat" => "repeated",
            "normalized" => "direction",
            _ => "kept",
        });
        let mut message = format!(
            "`{}` gives back {what}, but doesn't change `{}`. To keep it, put it in a variable: \
             `{} {variable}: {call};`",
            shown(e),
            shown(of),
            e.ty.word()
        );
        let can_change = match &of.kind {
            ExprKind::Name(name) => !matches!(self.find(name), Found::Var(v) if v.lock),
            ExprKind::Field { .. }
            | ExprKind::FieldOf { .. }
            | ExprKind::DataField { .. }
            | ExprKind::Index { .. } => true,
            _ => false,
        };
        if can_change {
            message += &format!(
                ", or give it back to `{}`: `{}: {call};`",
                shown(of),
                shown(of)
            );
        }
        message + brackets + "."
    }

    /// `base`, or `base2`, `base3` … : the first that names nothing yet, for a new variable in
    /// a fix.
    pub(super) fn free_name(&self, base: &str) -> String {
        let mut name = base.to_string();
        let mut n = 2;
        while !matches!(self.find(&name), Found::Unknown) {
            name = format!("{base}{n}");
            n += 1;
        }
        name
    }

    /// A call to a method: its values are matched up with the method's, put in the method's
    /// order, and any left out are filled in with their defaults.
    pub(super) fn call(&mut self, e: &mut Expr, as_value: bool) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::Call { name, .. } = &e.kind else {
            unreachable!("call() is only given calls");
        };
        let found = self.find(name);
        if matches!(found, Found::Field(_) | Found::OwnMethod(_)) {
            let name = name.clone();
            self.member_clash(&name, pos);
        } else if matches!(found, Found::Var(_)) {
            let name = name.clone();
            self.before_the_top(&name, pos);
        }
        let ExprKind::Call {
            name,
            args,
            callee,
            written_order,
            alongside,
        } = &mut e.kind
        else {
            unreachable!("still a call");
        };
        let held = match &found {
            Found::Var(v) => Some(v.ty.clone()),
            Found::Field(f) => Some(f.ty.clone()),
            _ => None,
        };
        if let Some(Type::Method(mt)) = held {
            *callee = if matches!(found, Found::Field(_)) {
                Callee::OwnValue
            } else {
                Callee::Value
            };
            let name = name.clone();
            if mt.is_async {
                // Runs alongside, giving its `Task`, or is waited for with `await`.
                *alongside = true;
                self.value_args(pos, &name, &mt, args, false);
                return (Type::Task, false);
            }
            return self.value_args(pos, &name, &mt, args, as_value);
        }
        let signature = match found {
            Found::Method => self.methods.get(name.as_str()).cloned(),
            Found::OwnMethod(sig) if sig.is_static => {
                // One of the module's static methods: called on the module it's written in.
                let name = name.clone();
                let module = self.module.clone().unwrap_or_default();
                let owner = self.method_owner(&module, &name).unwrap_or(module);
                let args = std::mem::take(args);
                let of = self.template_by_name(&owner, pos);
                e.kind = ExprKind::Tool {
                    of: Box::new(of),
                    name,
                    args,
                };
                return self
                    .module_call(e, as_value)
                    .expect("a module's name is a module");
            }
            Found::OwnMethod(sig) => {
                let called = format!("{name}()");
                self.static_needs_copy(&called, pos);
                *callee = Callee::Own;
                Some(sig)
            }
            Found::Module => {
                let mut letters = name.chars();
                let lower: String = letters
                    .next()
                    .map(|c| c.to_lowercase().chain(letters).collect())
                    .unwrap_or_default();
                let kept = self.free_name(&lower);
                // The method to show: one that needs no values and gives none back, if any.
                let method = self.modules.get(name.as_str()).and_then(|m| {
                    let mut methods: Vec<(&String, &Signature)> = m.methods.iter().collect();
                    methods.sort_by_key(|(n, sig)| {
                        let needs = sig.params.iter().any(|(_, _, default)| default.is_none());
                        (needs, sig.gives.is_some(), n.to_string())
                    });
                    methods.first().map(|(n, sig)| {
                        let needs = sig.params.iter().any(|(_, _, default)| default.is_none());
                        let values = if needs { " … " } else { "" };
                        format!("{n}({values})")
                    })
                });
                let call = match method {
                    Some(method) => format!(
                        " To call one of its methods, name it after a `.`: `{kept}.{method};`."
                    ),
                    None => String::new(),
                };
                self.mistakes.add(
                    pos,
                    format!(
                        "`{name}` is a module, not a method, so it isn't called with `( )`. To \
                         make one, write `new {name}`: `{name} {kept}: new {name};`.{call}"
                    ),
                );
                None
            }
            Found::Field(_) => {
                self.mistakes.add(
                    pos,
                    format!(
                        "`{name}` is a field, not a method, so it can't be called with `( )`. To \
                         use its value, write it without brackets: `{name}`."
                    ),
                );
                None
            }
            Found::Var(_) | Found::TooEarly(_) => {
                self.mistakes.add(
                    pos,
                    format!(
                        "`{name}` is a variable, not a method, so it can't be called with `( )`. \
                         To use its value, write it without brackets: `{name}`."
                    ),
                );
                None
            }
            Found::Data => {
                let example = self.data_example(name);
                self.mistakes.add(
                    pos,
                    format!(
                        "`{name}` is a data block, not a method, so it can't be called with \
                         `( )`. Its values are written in braces: `{name} kept: {example};`."
                    ),
                );
                None
            }
            Found::State => {
                let example = self.first_option(name);
                self.mistakes.add(
                    pos,
                    format!(
                        "`{name}` is a state, not a method, so it can't be called with `( )`. \
                         Its options are written after a `.`: `{example}`."
                    ),
                );
                None
            }
            Found::Unknown => {
                let message = self.unknown_name(name, true);
                self.mistakes.add(pos, message);
                None
            }
        };
        let Some(signature) = signature else {
            for arg in args.iter_mut() {
                self.expr(&mut arg.value, None);
            }
            return (Type::Unknown, true);
        };
        let name = name.clone();
        if signature.is_async {
            *alongside = true;
            self.place_args(pos, &name, &signature, args, written_order, false);
            return (Type::Task, false);
        }
        self.place_args(pos, &name, &signature, args, written_order, as_value)
    }

    /// A method held by a value, called: `steps[i]()`. The value must hold a method; one that
    /// might be `nothing` is checked while running.
    pub(super) fn call_value(&mut self, e: &mut Expr, as_value: bool) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::CallValue {
            of,
            args,
            alongside,
        } = &mut e.kind
        else {
            unreachable!("call_value() is only given calls of a value");
        };
        self.expr(of, None);
        let s = shown(of);
        match of.ty.clone() {
            Type::Method(mt) if mt.is_async => {
                // Runs alongside, giving its `Task`, or is waited for with `await`.
                *alongside = true;
                self.value_args(pos, &s, &mt, args, false);
                (Type::Task, false)
            }
            Type::Method(mt) => self.value_args(pos, &s, &mt, args, as_value),
            other => {
                if other != Type::Unknown {
                    let message = match other {
                        Type::Nothing => format!(
                            "`{s}` is `nothing`, so there's no method to call. Put a method \
                             there first, in an array of methods: \
                             `Array(method()) steps: [openGate];`."
                        ),
                        Type::Any => format!(
                            "`{s}` comes from a plain `Array`, which can't hold methods, so it \
                             can't be called with `( )`. Keep methods in an array of their own \
                             type: `Array(method()) steps: [openGate, closeGate];`."
                        ),
                        other
                            if matches!(
                                of.kind,
                                ExprKind::Call { .. }
                                    | ExprKind::Tool { .. }
                                    | ExprKind::ModuleCall { .. }
                                    | ExprKind::CallValue { .. }
                            ) =>
                        {
                            format!(
                                "`{s}` gives back {}, not a method, so what it gives can't be \
                                 called with `( )`. Take out the `( … )` after `{s}`.",
                                other.plain()
                            )
                        }
                        other => format!(
                            "`{s}` is {}, not a method, so it can't be called with `( )`. To \
                             use its value, write it without brackets: `{s}`.",
                            other.plain()
                        ),
                    };
                    self.mistakes.add(pos, message);
                }
                for arg in args.iter_mut() {
                    self.expr(&mut arg.value, None);
                }
                (Type::Unknown, true)
            }
        }
    }

    /// A call's values matched up with a method's: put in the method's order, with any left
    /// out filled in with their defaults. Gives the call's type.
    pub(super) fn place_args(
        &mut self,
        pos: crate::mistake::Pos,
        name: &str,
        signature: &Signature,
        args: &mut Vec<Arg>,
        written_order: &mut Vec<usize>,
        as_value: bool,
    ) -> (Type, bool) {
        let params = &signature.params;
        let named = args.iter().filter(|a| a.name.is_some()).count();
        let mut placed: Vec<Option<Arg>> = (0..params.len()).map(|_| None).collect();
        let mut order = Vec::new();
        let written = std::mem::take(args);
        let mut ok = true;
        if named > 0 && named < written.len() {
            self.mistakes.add(
                pos,
                format!(
                    "A call names all of its values or none of them: `{name}( … )` names some. \
                     Name every one, as in `{name}({})`, or none.",
                    params
                        .iter()
                        .map(|(p, _, _)| format!("{p}: …"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
            ok = false;
        } else if named == 0 && written.len() > params.len() {
            self.mistakes.add(
                pos,
                format!(
                    "`{name}` takes {}, but this call gives {}. Give it {}: `{name}({})`.",
                    count(params.len()),
                    written.len(),
                    if params.is_empty() {
                        "none"
                    } else {
                        "only those"
                    },
                    params
                        .iter()
                        .map(|(p, _, _)| p.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
            ok = false;
        }
        // Each value with the slot it goes in, found first: the kinds a call gives decide the
        // types of the method's other values (decision 162), so they're checked before them.
        let mut slotted: Vec<(Arg, Option<usize>)> = Vec::with_capacity(written.len());
        let mut named_already = vec![false; params.len()];
        for (i, arg) in written.into_iter().enumerate() {
            let slot = match &arg.name {
                None => Some(i),
                Some((arg_name, at)) => {
                    let slot = params.iter().position(|(p, _, _)| p == arg_name);
                    match slot {
                        None => {
                            let names: Vec<String> =
                                params.iter().map(|(p, _, _)| format!("`{p}`")).collect();
                            let has = if names.is_empty() {
                                "takes no values".to_string()
                            } else {
                                format!("takes {}", in_words(&names, "and"))
                            };
                            self.mistakes.add(
                                *at,
                                format!("`{name}` has no value called `{arg_name}`: it {has}."),
                            );
                            ok = false;
                        }
                        Some(s) if named_already[s] => {
                            self.mistakes.add(
                                *at,
                                format!(
                                    "`{arg_name}` is named twice in this call. Name each value \
                                     once."
                                ),
                            );
                            ok = false;
                        }
                        _ => {}
                    }
                    if let Some(s) = slot {
                        named_already[s] = true;
                    }
                    slot
                }
            };
            slotted.push((arg, slot));
        }
        let is_kind = |slot: Option<usize>| {
            matches!(
                slot.and_then(|s| params.get(s)),
                Some((_, Type::Blueprint(_), _))
            )
        };
        let takes_kinds = params
            .iter()
            .any(|(_, t, _)| matches!(t, Type::Blueprint(_)));
        let mut kinds: Vec<(String, Type)> = Vec::new();
        for kinds_first in [true, false] {
            if kinds_first && !takes_kinds {
                continue;
            }
            for (arg, slot) in slotted.iter_mut() {
                if takes_kinds && is_kind(*slot) != kinds_first {
                    continue;
                }
                let param = slot.and_then(|s| params.get(s));
                let ty = param.map(|(_, t, _)| super::blueprints::with_kinds(t, &kinds));
                self.expr(&mut arg.value, ty.clone());
                self.not_a_range(&arg.value);
                if let (Some((p, _, _)), Some(ty)) = (param, &ty) {
                    self.fit(ty, &mut arg.value, &format!("`{p}` in {name}( … )"));
                }
            }
            if kinds_first {
                let given: Vec<(usize, &Expr)> = slotted
                    .iter()
                    .filter_map(|(a, slot)| slot.map(|s| (s, &a.value)))
                    .collect();
                kinds = self.kinds_given(params, &given);
            }
        }
        for (mut arg, slot) in slotted {
            if let Some(s) = slot.filter(|s| *s < placed.len() && placed[*s].is_none()) {
                order.push(s);
                arg.name = None;
                placed[s] = Some(arg);
            }
        }
        let mut filled = Vec::new();
        for (slot, (p, _, default)) in placed.into_iter().zip(params) {
            match (slot, default) {
                (Some(arg), _) => filled.push(arg),
                (None, Some(default)) => filled.push(Arg {
                    name: None,
                    written_name: None,
                    value: default.clone(),
                }),
                (None, None) => {
                    if ok {
                        self.mistakes.add(
                            pos,
                            format!(
                                "`{name}` needs a value for `{p}`, which has no default. Give \
                                 it one in the call: `{name}({p}: …)`."
                            ),
                        );
                    }
                    ok = false;
                }
            }
        }
        *args = filled;
        *written_order = order;
        match signature.gives.as_ref() {
            Some(ty) => (super::blueprints::with_kinds(ty, &kinds), true),
            None => {
                if as_value {
                    let bare = name.rsplit('.').next().unwrap_or(name);
                    self.mistakes.add(
                        pos,
                        format!(
                            "`{name}` gives nothing back, so it can't be used as a value. To have \
                             it give one, write the type after `method`: `method int {bare}( … )`, \
                             with a `return …;` inside."
                        ),
                    );
                }
                (Type::Unknown, true)
            }
        }
    }

    /// A call to a method kept as a value: its values in order, never named, and all of them.
    pub(super) fn value_args(
        &mut self,
        pos: crate::mistake::Pos,
        name: &str,
        mt: &MethodType,
        args: &mut [Arg],
        as_value: bool,
    ) -> (Type, bool) {
        if let Some((arg_name, at)) = args.iter().find_map(|a| a.name.clone()) {
            self.mistakes.add(
                at,
                format!(
                    "`{name}` holds a method, which is called with its values in order, without \
                     names: leave out `{arg_name}:`."
                ),
            );
        } else if args.len() != mt.params.len() {
            let names: Vec<&str> = mt.names.iter().map(String::as_str).collect();
            self.mistakes.add(
                pos,
                format!(
                    "`{name}` holds a method that takes {}, but this call gives {}. Give it every \
                     value, in order: `{name}({})`.",
                    count(mt.params.len()),
                    args.len(),
                    names.join(", ")
                ),
            );
        }
        for (i, arg) in args.iter_mut().enumerate() {
            let want = mt.params.get(i).cloned();
            self.expr(&mut arg.value, want.clone());
            self.not_a_range(&arg.value);
            if let Some(want) = want {
                let p = &mt.names[i];
                self.fit(&want, &mut arg.value, &format!("`{p}` in {name}( … )"));
            }
            arg.name = None;
        }
        match &mt.gives {
            Some(ty) => (ty.clone(), true),
            None => {
                if as_value {
                    self.mistakes.add(
                        pos,
                        format!(
                            "`{name}` holds a method that gives nothing back, so it can't be used \
                             as a value. Call it on its own line: `{name}( … );`."
                        ),
                    );
                }
                (Type::Unknown, true)
            }
        }
    }

    /// A tool used on a value: `hp.round()`, `name.upper()`. When the value is a module, it's
    /// one of the module's methods instead: `pet.bark()`.
    pub(super) fn tool(
        &mut self,
        e: &mut Expr,
        as_value: bool,
        expect: Option<Type>,
    ) -> (Type, bool) {
        if matches!(&e.kind, ExprKind::Tool { of, .. } if is_base(of)) {
            return self.base_call(e, as_value);
        }
        if let ExprKind::Tool { of, .. } = &mut e.kind {
            if let ExprKind::Library("Save") = of.kind {
                return self.save_call(e, as_value, expect);
            }
            if let ExprKind::Library("Json") = of.kind {
                return self.json_call(e, as_value, expect);
            }
            if let ExprKind::Library(lib) = of.kind {
                return self.library_call(e, lib, expect, as_value);
            }
            if let Some(result) = self.option_from(e) {
                return result;
            }
        }
        if let ExprKind::Tool { of, .. } = &mut e.kind {
            self.expr(of, None);
        }
        if let Some(result) = self.module_call(e, as_value) {
            return result;
        }
        let ExprKind::Tool { of, name, args } = &mut e.kind else {
            unreachable!("tool() is only given tools");
        };
        if let Type::Array(item) = &of.ty {
            if matches!(name.as_str(), "has" | "remove" | "contains") {
                let (item, name) = ((**item).clone(), name.clone());
                return self.key_or_value(of, &name, args, e.pos, as_value, item);
            }
        }
        if let Some((arg_name, at)) = args.iter().find_map(|a| a.name.clone()) {
            self.mistakes.add(
                at,
                format!("`.{name}()` doesn't take named values: leave out `{arg_name}:`."),
            );
            return (Type::Unknown, false);
        }
        let mut args: Vec<Expr> = args.iter().map(|a| a.value.clone()).collect();
        let pos = e.pos;
        let result = self.tool_on(of, name.as_str(), &mut args, pos, as_value, expect);
        if let ExprKind::Tool { args: written, .. } = &mut e.kind {
            for (arg, checked) in written.iter_mut().zip(args) {
                arg.value = checked;
            }
        }
        result
    }

    /// A tool (`round`, `upper` …) on a value already checked.
    fn tool_on(
        &mut self,
        of: &mut Expr,
        name: &str,
        args: &mut [Expr],
        pos: crate::mistake::Pos,
        as_value: bool,
        expect: Option<Type>,
    ) -> (Type, bool) {
        let e_pos = pos;
        self.not_a_range(of);
        let of_ty = of.ty.clone();
        match of_ty {
            Type::Random => return self.own_random_tool(of, name, args, pos),
            Type::Spring => return self.spring_tool(of, name, args, pos, as_value),
            _ => {}
        }
        if let Some(result) = self.time_tool(of, name, args, pos, as_value) {
            return result;
        }
        match &of_ty {
            Type::Array(item) => {
                let item = (**item).clone();
                return self.array_tool(of, name, args, pos, as_value, item, expect);
            }
            Type::Grid(_) => return self.grid_tool(of, name, args, pos),
            Type::Vector2 | Type::Vector3 => return self.vector_tool(of, name, args, pos),
            Type::Rotation | Type::Colour => return self.rotation_tool(of, name, args, pos),
            Type::Data(data) => {
                let s = shown(of);
                let data = data.to_string();
                let message = match self.data.get(&data).and_then(|d| d.values.first()) {
                    Some((first, _, _)) => format!(
                        "`{s}` is {}, a data block, which holds values and has no methods \
                         or tools, so `.{name}()` can't be used on it. Its values are read \
                         without brackets: `{s}.{first}`.",
                        crate::ast::a(&data)
                    ),
                    None => format!(
                        "`{s}` is {}, a data block, which holds values and has no methods \
                         or tools. To give it methods, make it a module.",
                        crate::ast::a(&data)
                    ),
                };
                self.mistakes.add(pos, message);
                for arg in args.iter_mut() {
                    self.expr(arg, None);
                }
                return (Type::Unknown, false);
            }
            Type::Any | Type::Key => {
                let s = shown(of);
                let example = if of_ty == Type::Key {
                    format!("`string text: {s};`")
                } else {
                    format!("`string text: {s};`, then `text.{name}()`")
                };
                self.mistakes.add(
                    pos,
                    format!(
                        "`{s}` is {}, so its tools aren't known until it's taken out into a \
                         variable of its own type, like {example}.",
                        of_ty.plain()
                    ),
                );
                for arg in args.iter_mut() {
                    self.expr(arg, None);
                }
                return (Type::Unknown, false);
            }
            _ => {}
        }
        if of_ty == Type::Nothing {
            self.mistakes.add(
                e_pos,
                format!(
                    "`nothing` has no tools, so `.{name}()` can't be used on it: it means no \
                     value at all. Use the tool on a value, like `\"text\".{name}()`."
                ),
            );
            return (Type::Unknown, false);
        }
        // What the tool needs: the types it works on, its values, and what it gives back.
        let (works_on, takes, gives, maybe_nothing): (&[Type], &[Type], Type, bool) = match name {
            "round" | "floor" | "ceil" => (&[Type::Int, Type::Float], &[], Type::Int, false),
            "decimals" => (&[Type::Int, Type::Float], &[Type::Int], Type::Text, false),
            "padded" => (&[Type::Int], &[Type::Int], Type::Text, false),
            "count" => (&[Type::Text], &[], Type::Int, false),
            "upper" | "lower" | "trim" => (&[Type::Text], &[], Type::Text, false),
            "contains" | "startsWith" | "endsWith" => {
                (&[Type::Text], &[Type::Text], Type::Bool, false)
            }
            "replace" | "replaceAll" => {
                (&[Type::Text], &[Type::Text, Type::Text], Type::Text, false)
            }
            "indexOf" => (&[Type::Text], &[Type::Text], Type::Int, true),
            "slice" => (&[Type::Text], &[Type::Int, Type::Int], Type::Text, false),
            "repeat" => (&[Type::Text], &[Type::Int], Type::Text, false),
            "int" => (&[Type::Text], &[], Type::Int, true),
            "float" => (&[Type::Text], &[], Type::Float, true),
            "split" => (
                &[Type::Text],
                &[Type::Text],
                Type::Array(Rc::new(Type::Text)),
                false,
            ),
            _ => {
                let tools = match of_ty {
                    Type::Int => "`round`, `floor`, `ceil`, `decimals` and `padded`",
                    Type::Float => "`round`, `floor`, `ceil` and `decimals`",
                    Type::Text => {
                        "`count`, `upper`, `lower`, `contains`, `startsWith`, `endsWith`, \
                         `indexOf`, `slice`, `replace`, `replaceAll`, `repeat`, `split`, `trim`, \
                         `int` and `float`"
                    }
                    _ => "none",
                };
                let message = if of_ty == Type::Unknown {
                    format!(
                        "Cas has no tool called `.{name}()`. Check its spelling: text has \
                             tools like `.upper()`, and numbers tools like `.round()`."
                    )
                } else if let Type::State(state) = &of_ty {
                    format!(
                        "`{}` is {}, and a state's options have no tools. To show one as \
                             text, put it in text: `\"{{{}}}\"`.",
                        shown(of),
                        Type::State(state.clone()).plain(),
                        shown(of)
                    )
                } else if let Type::BlueprintOf(k) = of_ty.clone().filter_given() {
                    format!(
                        "`{}` is a `{}`, which could be any type, like `int`, so it has no \
                         `.{name}()`. To call a module's methods on it, limit the type with an \
                         ability that has the method: `module {}({} can Hittable)`, or with the \
                         module every one is built on: `({} like Goblin)`.",
                        shown(of),
                        k.name,
                        self.module.clone().unwrap_or_else(|| "Pool".to_string()),
                        k.name,
                        k.name
                    )
                } else if let Some(cas_name) = other_text_tool(name).filter(|_| of_ty == Type::Text)
                {
                    format!("Cas has no tool called `.{name}()` for text. {cas_name}")
                } else if tools == "none" {
                    format!(
                        "Cas has no tool called `.{name}()` for {}: it has no tools.",
                        of_ty.plain()
                    )
                } else {
                    format!(
                        "Cas has no tool called `.{name}()` for {}. Its tools: {tools}.",
                        of_ty.plain()
                    )
                };
                self.mistakes.add(e_pos, message);
                for arg in args.iter_mut() {
                    self.expr(arg, None);
                }
                return (Type::Unknown, false);
            }
        };
        if of_ty != Type::Unknown && !works_on.contains(&of_ty) {
            let on: Vec<String> = works_on.iter().map(|t| t.plain()).collect();
            let s = shown(of);
            let brackets = if takes.is_empty() { "()" } else { "( … )" };
            let fix = match &of_ty {
                Type::Text => format!(" Read it as a number first: `{s}.int().{name}{brackets}`."),
                Type::State(_) | Type::Bool | Type::Int | Type::Float | Type::BigInt
                    if works_on.contains(&Type::Text) =>
                {
                    format!(" Put it in text first: `\"{{{s}}}\".{name}{brackets}`.")
                }
                Type::Float => format!(" Round it first: `{s}.round().{name}{brackets}`."),
                _ => String::new(),
            };
            self.mistakes.add(
                e_pos,
                format!(
                    "`.{name}()` works on {}, and `{s}` is {}.{fix}",
                    in_words(&on, "or"),
                    of_ty.plain()
                ),
            );
        }
        if args.len() != takes.len() {
            let example = match name {
                "decimals" => "`speed.decimals(2)`",
                "padded" => "`score.padded(3)`",
                "contains" => "`name.contains(\"Ad\")`",
                "split" => "`line.split(\",\")`",
                "startsWith" => "`name.startsWith(\"Sir \")`",
                "endsWith" => "`file.endsWith(\".png\")`",
                "indexOf" => "`line.indexOf(\":\")`",
                "repeat" => "`\"-\".repeat(10)`",
                "replace" => "`line.replace(\"cat\", \"dog\")`, the first cat",
                "replaceAll" => "`line.replaceAll(\"cat\", \"dog\")`, every cat",
                "slice" => {
                    "`name.slice(2, 3)`, letters 2 and 3 (counted from 0, the stop included)"
                }
                _ => "",
            };
            let message = match takes.len() {
                0 => format!("`.{name}()` takes no values: write `.{name}()`."),
                1 => format!("`.{name}()` takes one value, as in {example}."),
                _ => format!("`.{name}()` takes {} values, as in {example}.", takes.len()),
            };
            self.mistakes.add(e_pos, message);
        }
        for (at, (arg, want)) in args.iter_mut().zip(takes).enumerate() {
            self.expr(arg, Some(want.clone()));
            self.not_a_range(arg);
            self.fit(want, arg, &format!("The value in `.{name}()`"));
            // Only a slice's start can't be below 0: a stop before the start gives "".
            if name == "repeat" || (name == "slice" && at == 0) {
                let rule = if name == "slice" {
                    format!(
                        "letters are counted from 0: `{}.slice(0, 2)` is the first three, the \
                         stop included",
                        shown(of)
                    )
                } else {
                    format!("counts are 0 or more: `{}.repeat(3)`", shown(of))
                };
                below_zero_written(self, arg, &rule);
            }
        }
        for arg in args.iter_mut().skip(takes.len()) {
            self.expr(arg, None);
        }
        (gives, maybe_nothing)
    }
}

impl Checker<'_> {
    /// The type two values have together, for `??`, `either` and maths, making an `int` into a
    /// `bigInt` beside one. `None` when they don't go together.
    pub(super) fn unify(&self, a: &mut Expr, b: &mut Expr) -> Option<Type> {
        let ty = self.joined(&a.ty, &b.ty)?;
        if ty == Type::BigInt {
            for side in [a, b] {
                if side.ty == Type::Int {
                    to_big(side);
                }
            }
        }
        Some(ty)
    }

    /// The type two types have together: an `int` beside a `float` is a `float`, `nothing`
    /// takes the other's type, and two modules the one the other is built on. `None` when they
    /// don't go together.
    pub(super) fn joined(&self, a: &Type, b: &Type) -> Option<Type> {
        match (a, b) {
            (Type::Unknown, _) | (_, Type::Unknown) => Some(Type::Unknown),
            (Type::Nothing, t) | (t, Type::Nothing) => Some(t.clone()),
            (x, y) if x == y => Some(x.clone()),
            (Type::Method(_), Type::Any) | (Type::Any, Type::Method(_)) => None,
            (Type::Any, _) | (_, Type::Any) => Some(Type::Any),
            (Type::Key, Type::Int | Type::Text | Type::State(_) | Type::Module(_))
            | (Type::Int | Type::Text | Type::State(_) | Type::Module(_), Type::Key) => {
                Some(Type::Key)
            }
            (Type::Array(x), Type::Array(y)) if loosely_same(x, y) => Some(a.clone()),
            (Type::Grid(x), Type::Grid(y)) if loosely_same(x, y) => Some(a.clone()),
            (Type::Int, Type::Float) | (Type::Float, Type::Int) => Some(Type::Float),
            (Type::Int, Type::BigInt) | (Type::BigInt, Type::Int) => Some(Type::BigInt),
            (Type::Blueprint(Some(x)), Type::Blueprint(Some(y))) if self.fits_module(x, y) => {
                Some(b.clone())
            }
            (Type::Blueprint(Some(x)), Type::Blueprint(Some(y))) if self.fits_module(y, x) => {
                Some(a.clone())
            }
            (Type::Blueprint(_), Type::Blueprint(_)) => Some(Type::Blueprint(None)),
            (Type::BlueprintOf(x), Type::Module(y))
                if x.bound.as_ref().is_some_and(|x| self.fits_module(x, y)) =>
            {
                Some(b.clone())
            }
            (Type::Module(x), Type::BlueprintOf(y))
                if y.bound.as_ref().is_some_and(|y| self.fits_module(y, x)) =>
            {
                Some(a.clone())
            }
            (Type::Module(x), Type::Module(y)) if self.fits_module(x, y) => Some(b.clone()),
            (Type::Module(x), Type::Module(y)) if self.fits_module(y, x) => Some(a.clone()),
            _ => None,
        }
    }

    /// A value of a type, written out, for examples in mistakes: `0`, `Mood.Calm`.
    pub(super) fn example_value(&self, ty: &Type) -> Option<String> {
        Some(match ty {
            Type::Int | Type::BigInt => "0".to_string(),
            Type::Float => "0.5".to_string(),
            Type::Bool => "true".to_string(),
            Type::Text => "\"…\"".to_string(),
            Type::State(state) => self.first_option(state),
            Type::Vector2 => "[0, 0]".to_string(),
            Type::Vector3 | Type::Rotation => "[0, 0, 0]".to_string(),
            Type::Colour => "[1, 1, 1]".to_string(),
            Type::Key => "\"…\"".to_string(),
            Type::Array(_) => "[]".to_string(),
            Type::Data(data) => self.data_example(data),
            _ => return None,
        })
    }
}

/// A block made on the spot of a method type, for examples: `(int n) { … }`.
fn block_example(m: &MethodType) -> String {
    let values: Vec<String> = m
        .params
        .iter()
        .zip(&m.names)
        .map(|(t, n)| format!("{} {n}", t.word()))
        .collect();
    format!("({}) {{ … }}", values.join(", "))
}

/// A short example of a value of a type, to end a mistake with: " For example: `0`."
fn example_of(ty: &Type) -> String {
    let example = match ty {
        Type::Int => "3",
        Type::BigInt => "3",
        Type::Float => "1.5",
        Type::Bool => "true",
        _ => return String::new(),
    };
    format!(" Give it {} instead, like `{example}`.", ty.plain())
}

fn big_and_float(a: &Expr, b: &Expr) -> String {
    format!(
        "A `bigInt` and a `float` can't be mixed: `{}` is {} and `{}` is {}. Round the `float` \
         first, with `.round()`.",
        shown(a),
        a.ty.plain(),
        shown(b),
        b.ty.plain()
    )
}

/// Wraps a value so it's changed to type `to` while running: see [`ExprKind::Convert`].
pub(super) fn convert(e: &mut Expr, to: Type) {
    let pos = e.pos;
    let maybe_nothing = e.maybe_nothing;
    let inner = std::mem::replace(e, Expr::new(ExprKind::Nothing, pos));
    *e = Expr {
        name_at: inner.name_at,
        kind: ExprKind::Convert(Box::new(inner)),
        pos,
        ty: to,
        maybe_nothing,
    };
}

/// Whether two types are the same, where a type not worked out (after a mistake already
/// pointed out) matches anything.
pub(super) fn loosely_same(a: &Type, b: &Type) -> bool {
    match (a, b) {
        (Type::Unknown, _) | (_, Type::Unknown) => true,
        (Type::Array(x), Type::Array(y)) | (Type::Grid(x), Type::Grid(y)) => loosely_same(x, y),
        _ => a == b,
    }
}

/// Whether text is a colour's web code: `#87ceeb`, or `#87ceeb80` with how see-through.
pub(super) fn is_web_code(text: &str) -> bool {
    let Some(digits) = text.strip_prefix('#') else {
        return false;
    };
    (digits.len() == 6 || digits.len() == 8) && digits.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Makes an `int` value into a `bigInt` one.
pub(super) fn to_big(e: &mut Expr) {
    let pos = e.pos;
    let maybe_nothing = e.maybe_nothing;
    let inner = std::mem::replace(e, Expr::new(ExprKind::Nothing, pos));
    *e = Expr {
        name_at: inner.name_at,
        kind: ExprKind::ToBig(Box::new(inner)),
        pos,
        ty: Type::BigInt,
        maybe_nothing,
    };
}

/// Whether a value is a written 0 (`0`, `0.0`, `-0`).
pub(super) fn is_zero(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(digits) => digits.bytes().all(|b| b == b'0'),
        ExprKind::Float(f) => *f == 0.0,
        ExprKind::Unary { sign: "-", value } | ExprKind::Brackets(value) => is_zero(value),
        _ => false,
    }
}

pub(super) fn count(n: usize) -> String {
    match n {
        0 => "no values".to_string(),
        1 => "1 value".to_string(),
        n => format!("{n} values"),
    }
}

/// A list in words: "`a`", "`a` and `b`", "`a`, `b` and `c`".
pub(super) fn in_words(items: &[String], last: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., final_one] => format!("{} {last} {final_one}", rest.join(", ")),
    }
}

/// A whole number written out, with a minus in front if any: `3`, `-2`. Anything worked out
/// gives `None`.
fn plain_number(e: &Expr) -> Option<i64> {
    match &e.kind {
        ExprKind::Int(digits) => digits.parse().ok(),
        ExprKind::Unary { sign: "-", value } => match &value.kind {
            ExprKind::Int(digits) => digits.parse::<i64>().ok().map(|n| -n),
            _ => None,
        },
        _ => None,
    }
}

/// For `-7.padded(3)`: the tool goes on `7` first, and the `-` on what it gives back, which
/// isn't a number. Says so, and shows the number and its `-` in brackets: `(-7).padded(3)`.
fn minus_goes_last(value: &Expr) -> Option<String> {
    let mut number = value;
    while let ExprKind::Tool { of, .. } = &number.kind {
        number = of;
    }
    if std::ptr::eq(number, value) || !matches!(number.kind, ExprKind::Int(_) | ExprKind::Float(_))
    {
        return None;
    }
    let n = shown(number);
    let written = match &value.kind {
        ExprKind::Tool { of, name, args } if std::ptr::eq(&**of, number) => {
            let args: Vec<String> = args.iter().map(|a| shown(&a.value)).collect();
            format!("{n}.{name}({})", args.join(", "))
        }
        _ => shown(value),
    };
    let rest = written.strip_prefix(&n).unwrap_or(&written);
    Some(format!(
        "`-{written}` works out `{written}` first, on {n} without its `-`, and `-` can't be \
         used on what that gives back, which is {}. Put the number and its `-` in brackets, \
         so the method goes on -{n}: `(-{n}){rest}`.",
        value.ty.plain()
    ))
}

/// Whether a value is the word `base`, which only goes before a method's call.
pub(super) fn is_base(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Name(n) if n == "base")
}

/// Text's tool for a name other languages use, with how it's written in Cas: `indexOf` is
/// `positionOf`.
fn other_text_tool(name: &str) -> Option<&'static str> {
    Some(match name {
        "find" | "position" | "positionOf" | "index" | "search" => {
            "To find where some text is, write `text.indexOf(\"x\")`, which gives how many \
             letters come before it, or `nothing`; to ask whether it's there, \
             `text.contains(\"x\")`."
        }
        "substring" | "substr" | "Substring" | "Substr" | "subString" | "part" | "sub" | "mid"
        | "Mid" | "cut" | "piece" => {
            "A piece of text is `text.slice(start, stop)`: the letters from `start` to `stop`, \
             counted from 0, the stop included, so `\"blåbær\".slice(2, 3)` is `\"åb\"` and \
             `name.slice(0, 2)` is the first three letters. The second number is where to stop, \
             not how many."
        }
        "length" | "len" | "size" => "Text counts its letters with `text.count()`.",
        "toUpper" | "toUpperCase" | "uppercase" => "Capitals are `text.upper()`.",
        "toLower" | "toLowerCase" | "lowercase" => "Small letters are `text.lower()`.",
        "join" => {
            "`join` is a tool of a list of text: `words.join(\", \")` joins every word, with \
             \", \" between each two."
        }
        "strip" => "Text without spaces at either end is `text.trim()`.",
        _ => return None,
    })
}

/// A whole number written below 0 (`-1`) where a position or a count goes: a mistake, as it
/// would stop the program as soon as it ran. `rule` says how they're counted, with an example.
pub(super) fn below_zero_written(checker: &mut Checker<'_>, e: &Expr, rule: &str) {
    if let ExprKind::Unary { sign: "-", value } = &e.kind {
        if matches!(value.kind, ExprKind::Int(_)) && !is_zero(value) {
            checker
                .mistakes
                .add(e.pos, format!("`{}` is below 0, and {rule}.", shown(e)));
        }
    }
}
