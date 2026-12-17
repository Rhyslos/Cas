//! Checking arrays and grids: `[10, 20]` and `["sword": 10]` written out, items read with
//! `[ ]` and given values, the array and grid tools, and loops through them.
//!
//! A plain `Array` holds values of any type: its items have the type [`Type::Any`] until
//! they're taken out into a typed place, which is checked while running (see `fit`).

use std::rc::Rc;

use super::values::{convert, count, loosely_same};
use super::Checker;
use crate::ast::{shown, Arg, BlockBody, Expr, ExprKind, ListItem, LoopVar, MethodType, Type};
use crate::mistake::Pos;

/// The tools an array has, for the mistake when a tool isn't one of them.
const ARRAY_TOOLS: &str = "`add`, `remove`, `count`, `has`, `get`, `clear`, `find`, `first`, \
                           `any`, `all`, `sort`, `sortBy`, `sum`, `min`, `max`, `last`, \
                           `shuffle`, `convert`, `reverse`, `keyOf`, `slice` and `join`";

impl Checker<'_> {
    /// `[ … ]`: an array, or a vector, rotation or colour when one of those is wanted.
    pub(super) fn list(&mut self, e: &mut Expr, expect: Option<Type>) -> (Type, bool) {
        match expect {
            Some(t @ (Type::Vector2 | Type::Vector3 | Type::Rotation | Type::Colour)) => {
                self.parts_list(e, t)
            }
            Some(Type::Array(item)) => self.array_list(e, Some((*item).clone())),
            _ => self.array_list(e, None),
        }
    }

    /// An array written out. With `item` known (from the type it goes into), every item must
    /// fit it; otherwise the items' own type is used, or `Array` when they're mixed.
    fn array_list(&mut self, e: &mut Expr, item: Option<Type>) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::List(items) = &mut e.kind else {
            unreachable!("array_list() is only given arrays written out");
        };
        let keyed = items.iter().filter(|i| i.key.is_some()).count();
        if keyed > 0 && keyed < items.len() {
            let odd = items
                .iter()
                .find(|i| i.key.is_none() == (keyed * 2 > items.len()))
                .map_or(pos, |i| i.value.pos);
            self.mistakes.add(
                odd,
                "This array gives keys to some items and not others. Give every item a key \
                 (`[0: 10, \"sword\": 5]`), or none (`[10, 5]`).",
            );
        }
        let mut seen: Vec<(String, Pos)> = Vec::new();
        for ListItem { key, value } in items.iter_mut() {
            if let Some(key) = key {
                self.key_value(key);
                if let Some(written) = written_key(key) {
                    if let Some((_, first)) = seen.iter().find(|(k, _)| *k == written) {
                        self.mistakes.add(
                            key.pos,
                            format!(
                                "The key `{written}` is in this array twice (line {}). Give each \
                                 item its own key.",
                                first.line
                            ),
                        );
                    } else {
                        seen.push((written, key.pos));
                    }
                }
            }
            self.expr(value, item.clone());
            self.not_a_range(value);
        }
        let item = match item {
            Some(item) => item,
            None => {
                if items.is_empty() {
                    self.mistakes.add(
                        pos,
                        "An empty `[]` needs to know what it will hold: make a variable with \
                         its type first, like `Array(int) scores: [];`.",
                    );
                    return (Type::Unknown, false);
                }
                let mut together = Type::Nothing;
                for i in items.iter() {
                    together = self.joined(&together, &i.value.ty).unwrap_or(Type::Any);
                }
                if together == Type::Nothing {
                    Type::Any
                } else {
                    together
                }
            }
        };
        for i in items.iter_mut() {
            self.fit(&item, &mut i.value, "Each item");
        }
        (Type::Array(Rc::new(item)), false)
    }

    /// `[0, 1, 5]` as a vector, a rotation (in degrees) or a colour (from 0 to 1).
    fn parts_list(&mut self, e: &mut Expr, ty: Type) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::List(items) = &mut e.kind else {
            unreachable!("parts_list() is only given arrays written out");
        };
        let (counts, example, parts): (&[usize], &str, &str) = match ty {
            Type::Vector2 => (&[2], "[1, 0]", "two numbers, x and y"),
            Type::Vector3 => (&[3], "[0, 1, 5]", "three numbers, x, y and z"),
            Type::Rotation => (
                &[3],
                "[0, 90, 0]",
                "three numbers, the degrees around x, y and z",
            ),
            _ => (
                &[3, 4],
                "[1, 0.5, 0]",
                "three numbers from 0 to 1 (red, green and blue), and a fourth for how \
                 see-through it is",
            ),
        };
        let word = ty.word();
        if let Some(key) = items.iter().find_map(|i| i.key.as_ref()) {
            self.mistakes.add(
                key.pos,
                format!("A `{word}` is written as {parts} in `[ ]`, without keys: `{example}`."),
            );
        } else if !counts.contains(&items.len()) {
            self.mistakes.add(
                pos,
                format!(
                    "A `{word}` is {parts}, but this has {}: write `{word} … : {example};`.",
                    count(items.len()).replace("value", "number")
                )
                .replace(" … :", " name:"),
            );
        }
        for item in items.iter_mut() {
            let value = &mut item.value;
            self.expr(value, Some(Type::Float));
            self.not_a_range(value);
            if !matches!(
                value.ty,
                Type::Int | Type::Float | Type::Unknown | Type::Nothing
            ) {
                self.mistakes.add(
                    value.pos,
                    format!(
                        "A `{word}` is made of numbers, and `{}` is {}. Write a number, like `1` \
                         or `0.5`.",
                        shown(value),
                        value.ty.plain()
                    ),
                );
            } else if value.ty == Type::Nothing {
                self.mistakes.add(
                    value.pos,
                    format!("A `{word}` is made of numbers, and can't have `nothing` in it."),
                );
            } else if ty == Type::Colour {
                if let Some(n) = written_number(value) {
                    if !(0.0..=1.0).contains(&n) {
                        self.mistakes.add(
                            value.pos,
                            format!(
                                "A colour's numbers go from 0 to 1, and `{}` is outside that: \
                                 `1` is full and `0.5` half, like `[1, 0.5, 0]`.",
                                shown(value)
                            ),
                        );
                    }
                }
            }
        }
        (ty, false)
    }

    /// An array's key: a whole number, text, a state's option or a module (or a `key`, which
    /// holds one).
    pub(super) fn key_value(&mut self, key: &mut Expr) {
        self.expr(key, Some(Type::Key));
        self.not_a_range(key);
        let s = shown(key);
        let fix = match &key.ty {
            Type::Int
            | Type::Text
            | Type::State(_)
            | Type::Module(_)
            | Type::Key
            | Type::Unknown => return,
            Type::Any => {
                convert(key, Type::Key);
                return;
            }
            Type::Nothing => {
                self.mistakes.add(
                    key.pos,
                    "A key can't be `nothing`: every item has a key. Use a whole number, text, \
                     a state's option or a module, like `0` or `\"sword\"`.",
                );
                return;
            }
            Type::Float => format!(" Round it first: `{s}.round()`."),
            Type::BigInt => " Use an `int` there instead.".to_string(),
            _ => " Use one of those instead, like `0` or `\"sword\"`.".to_string(),
        };
        self.mistakes.add(
            key.pos,
            format!(
                "A key is a whole number, text, a state's option or a module, and `{s}` is \
                 {}.{fix}",
                key.ty.plain()
            ),
        );
    }

    /// `scores[0]` or `tiles[3, 4]`: an item, or `nothing` when there's none.
    pub(super) fn index(&mut self, e: &mut Expr) -> (Type, bool) {
        let ExprKind::Index { of, keys } = &mut e.kind else {
            unreachable!("index() is only given `[ ]` after a value");
        };
        self.expr(of, None);
        self.not_a_range(of);
        let s = shown(of);
        match of.ty.clone() {
            Type::Array(item) => {
                if keys.len() != 1 {
                    self.mistakes.add(
                        keys[1].pos,
                        format!("An array's item is read with one key: `{s}[0]`."),
                    );
                }
                self.key_value(&mut keys[0]);
                for key in keys.iter_mut().skip(1) {
                    self.expr(key, None);
                }
                ((*item).clone(), true)
            }
            Type::Grid(item) => {
                if keys.len() != 2 {
                    self.mistakes.add(
                        e.pos,
                        format!(
                            "A grid's square is read with two whole numbers, across then down: \
                             `{s}[3, 4]`."
                        ),
                    );
                }
                for key in keys.iter_mut() {
                    self.expr(key, Some(Type::Int));
                    self.not_a_range(key);
                    self.fit(&Type::Int, key, "A square's place");
                }
                ((*item).clone(), true)
            }
            other => {
                for key in keys.iter_mut() {
                    self.expr(key, None);
                }
                let fix = match &other {
                    Type::Unknown => return (Type::Unknown, true),
                    Type::Any => format!(
                        "Take it out into an array first: `Array inner: {s};`, then `inner[0]`."
                    ),
                    Type::Vector2 | Type::Vector3 => {
                        format!("A vector's parts are read with a `.`: `{s}.x`.")
                    }
                    Type::Text => {
                        format!("To look for text inside it, write `{s}.contains(\"…\")`.")
                    }
                    _ => "Make an array to hold items, like `Array(int) scores: [10, 20];`."
                        .to_string(),
                };
                self.mistakes.add(
                    e.pos,
                    format!(
                        "`{s}` is {}, and only arrays and grids have items to read with `[ ]`. \
                         {fix}",
                        other.plain()
                    ),
                );
                (Type::Unknown, true)
            }
        }
    }

    /// `prices["shield"]: 25;` or `tiles[3, 4] +: 1;`
    pub(super) fn set_index(
        &mut self,
        pos: Pos,
        target: &mut Expr,
        value: &mut Expr,
        short: Option<&'static str>,
    ) {
        self.expr(target, None);
        let s = shown(target);
        if let ExprKind::Index { of, .. } = &target.kind {
            if let Some(problem) = self.data_array_problem(of) {
                self.mistakes.add(pos, problem);
            }
        }
        if let Some(sign) = short {
            let held = Expr {
                kind: ExprKind::Held(s.clone()),
                pos,
                ty: target.ty.clone(),
                maybe_nothing: true,
                name_at: pos,
            };
            let right = std::mem::replace(value, Expr::new(ExprKind::Nothing, pos));
            *value = Expr::new(
                ExprKind::Binary {
                    sign: crate::ast::short_sign(sign),
                    left: Box::new(held),
                    right: Box::new(right),
                },
                pos,
            );
        }
        let ty = target.ty.clone();
        self.expr(value, Some(ty.clone()));
        self.not_a_range(value);
        if short.is_some() && value.ty == Type::Float && ty == Type::Int {
            self.mistakes.add(
                pos,
                super::statements::short_made_float(&s, "holds", short.unwrap_or("+:"), value),
            );
        } else {
            self.fit(&ty, value, &format!("`{s}`"));
        }
    }

    /// A tool used on an array: `scores.add(40)`, `enemies.find(Enemy e => e.hp < 5)`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn array_tool(
        &mut self,
        of: &mut Expr,
        name: &str,
        args: &mut [Expr],
        pos: Pos,
        as_value: bool,
        item: Type,
        expect: Option<Type>,
    ) -> (Type, bool) {
        let s = shown(of);
        let plain = item == Type::Any;
        let same_list = Type::Array(Rc::new(item.clone()));
        // How many values each tool takes, with an example for the mistake when it's wrong.
        let (takes, example): (&[usize], String) = match name {
            "add" => (&[1], format!("`{s}.add(…)`")),
            "get" => (
                &[1, 2],
                format!("`{s}.get(\"pear\")` or `{s}.get(\"pear\", …)`"),
            ),
            "count" | "first" => (&[0, 1], format!("`{s}.{name}()`, or with a rule")),
            "find" | "any" | "all" => (&[1], format!("`{s}.{name}(int x => x > 5)`")),
            "sortBy" => (&[1], format!("`{s}.sortBy(int a, int b => a > b)`")),
            "clear" | "sort" | "last" | "reverse" => (&[0], format!("`{s}.{name}()`")),
            "sum" | "min" | "max" => (
                &[0, 1],
                format!(
                    "`{s}.{name}()`, or with a rule giving a number for each item: \
                     `{s}.{name}({} x => …)`",
                    rule_type(&item)
                ),
            ),
            "convert" => (
                &[1],
                format!(
                    "`{s}.convert({} x => …)`, a rule turning each item into something",
                    rule_type(&item)
                ),
            ),
            "keyOf" => (&[1], format!("`{s}.keyOf(…)`")),
            "join" => (&[1], format!("`{s}.join(\", \")`")),
            "slice" => (
                &[2],
                format!(
                    "`{s}.slice(0, 2)`, the items at positions 0 to 2 (counted from 0, the stop \
                     included)"
                ),
            ),
            "shuffle" => (
                &[0, 1],
                format!("`{s}.shuffle()`, or with a generator of your own, `{s}.shuffle(dice)`"),
            ),
            _ => {
                for arg in args.iter_mut() {
                    // A block made on the spot is checked inside, without a mistake of its own.
                    self.expr(arg, Some(Type::Unknown));
                }
                let close = ARRAY_TOOLS
                    .split('`')
                    .find(|t| t.eq_ignore_ascii_case(name) && *t != name);
                let message = match (close, other_array_tool(name)) {
                    (Some(close), _) => format!(
                        "Cas has no tool called `.{name}()` for arrays. Capitals matter in \
                         names: did you mean `.{close}()`?"
                    ),
                    (None, Some(cas_way)) => {
                        format!("Cas has no tool called `.{name}()` for arrays. {cas_way}")
                    }
                    (None, None) => format!(
                        "Cas has no tool called `.{name}()` for arrays. Their tools: \
                         {ARRAY_TOOLS}."
                    ),
                };
                self.mistakes.add(pos, message);
                return (Type::Unknown, false);
            }
        };
        if !takes.contains(&args.len()) {
            let message = match takes {
                [0] => format!("`.{name}()` takes no values: write {example}."),
                [1] => format!("`.{name}()` takes one value, as in {example}."),
                [0, 1] if name == "shuffle" => {
                    format!("`.shuffle()` takes no values, or one `Random`: {example}.")
                }
                [0, 1] => format!("`.{name}()` takes no values or a rule: {example}."),
                [2] => format!("`.{name}()` takes two values: {example}."),
                [1, 2] => {
                    format!("`.{name}()` takes a key, and a fallback if you like: {example}.")
                }
                _ => format!("`.{name}()` takes two values: {example}."),
            };
            self.mistakes.add(pos, message);
            for arg in args.iter_mut() {
                self.expr(arg, None);
            }
            return (Type::Unknown, false);
        }
        let numbers = matches!(item, Type::Int | Type::Float | Type::BigInt | Type::Unknown);
        let result = match name {
            "add" | "clear" => {
                if name == "add" {
                    self.item_value(&item, &mut args[0], name);
                }
                let inside = if name == "clear" { "" } else { "…" };
                self.changes_array(of, name, inside, pos, as_value);
                return (Type::Unknown, false);
            }
            // `get(k)` gives the item or nothing; `get(k, fallback)` the fallback instead.
            "get" if args.len() == 1 => {
                self.key_value(&mut args[0]);
                (item.clone(), true)
            }
            "get" => {
                self.key_value(&mut args[0]);
                self.item_value(&item, &mut args[1], name);
                (item.clone(), args[1].maybe_nothing)
            }
            "count" if args.is_empty() => (Type::Int, false),
            "count" => {
                self.rule(&item, &mut args[0], 1, name);
                (Type::Int, false)
            }
            "first" if args.is_empty() => (item.clone(), true),
            "first" => {
                self.rule(&item, &mut args[0], 1, name);
                (item.clone(), true)
            }
            "last" => (item.clone(), true),
            "find" => {
                self.rule(&item, &mut args[0], 1, name);
                (same_list, false)
            }
            "any" | "all" => {
                self.rule(&item, &mut args[0], 1, name);
                (Type::Bool, false)
            }
            "sortBy" => {
                self.rule(&item, &mut args[0], 2, name);
                (same_list, false)
            }
            "convert" => match self.convert_rule(&item, &mut args[0], expect, &s) {
                Some(made) => (Type::Array(Rc::new(made)), false),
                None => (Type::Unknown, false),
            },
            "sum" | "min" | "max" if args.len() == 1 => {
                let gives = self.convert_rule(&item, &mut args[0], None, &s);
                match &gives {
                    Some(Type::Int | Type::Float | Type::Unknown) | None => {}
                    Some(other) => self.mistakes.add(
                        args[0].pos,
                        format!(
                            "The rule in `.{name}()` gives a number for each item, to {}, and \
                             this rule gives {}. Give back a number, as in \
                             `{s}.{name}({} x => …)`.",
                            if name == "sum" { "add up" } else { "compare" },
                            other.plain(),
                            rule_type(&item)
                        ),
                    ),
                }
                if name == "sum" {
                    (gives.unwrap_or(Type::Unknown), false)
                } else {
                    (item.clone(), true)
                }
            }
            "reverse" => (same_list, false),
            "slice" => {
                for (arg, what) in args
                    .iter_mut()
                    .zip(["Where the slice starts", "Where the slice stops"])
                {
                    self.expr(arg, Some(Type::Int));
                    self.not_a_range(arg);
                    self.fit(&Type::Int, arg, what);
                }
                // Only the start can't be below 0: a stop before the start gives an empty list.
                super::values::below_zero_written(
                    self,
                    &args[0],
                    &format!(
                        "positions are counted from 0: `{s}.slice(0, 2)` is the first three, the \
                         stop included"
                    ),
                );
                (same_list, false)
            }
            "keyOf" => {
                self.item_value(&item, &mut args[0], name);
                (Type::Key, true)
            }
            "join" => {
                let between = &mut args[0];
                self.expr(between, Some(Type::Text));
                self.not_a_range(between);
                self.fit(
                    &Type::Text,
                    between,
                    "What goes between the items in `.join()`",
                );
                (Type::Text, false)
            }
            "shuffle" => {
                if let Some(dice) = args.first_mut() {
                    self.expr(dice, Some(Type::Random));
                    self.not_a_range(dice);
                    if !matches!(dice.ty, Type::Random | Type::Unknown | Type::Nothing) {
                        self.mistakes.add(
                            dice.pos,
                            format!(
                                "`.shuffle()` can take a generator of your own, a `Random`, and \
                                 `{}` is {}. Make one with a seed: `Random dice: 42;`, then \
                                 `{s}.shuffle(dice)`.",
                                shown(dice),
                                dice.ty.plain()
                            ),
                        );
                    }
                }
                (same_list, false)
            }
            "sort" if numbers || item == Type::Text => (same_list, false),
            "min" | "max" if item == Type::Text => (item.clone(), true),
            "sum" | "min" | "max" if numbers => {
                let maybe_nothing = name != "sum";
                (item.clone(), maybe_nothing)
            }
            _ => {
                let what = match name {
                    "sum" => "adds up numbers",
                    _ => {
                        "goes from smallest to largest, or A to Z, so it works on numbers and text"
                    }
                };
                let fix = if plain {
                    format!(
                        " A plain `Array` could hold anything: use an `Array(int)`, \
                         `Array(float)`{} instead.",
                        if name == "sum" {
                            ""
                        } else {
                            " or `Array(string)`"
                        }
                    )
                } else if name == "sum" {
                    format!(
                        " To count the items a rule says yes to, write `{s}.count({} x => …)`.",
                        item.word()
                    )
                } else {
                    format!(
                        " To put them in an order of your own, write `{s}.sortBy({} a, {} b => …)`.",
                        item.word(),
                        item.word()
                    )
                };
                self.mistakes.add(
                    pos,
                    format!(
                        "`.{name}()` {what}, and `{s}` holds {}.{fix}",
                        plural(&item)
                    ),
                );
                (Type::Unknown, false)
            }
        };
        result
    }

    /// `.add()`, `.remove()` and `.clear()` change the array they're used on: one kept in a
    /// data block can't be changed this way, and none of them gives anything back.
    fn changes_array(&mut self, of: &Expr, name: &str, inside: &str, pos: Pos, as_value: bool) {
        let s = shown(of);
        if let Some(problem) = self.data_array_problem(of) {
            self.mistakes.add(pos, problem);
        }
        if as_value {
            self.mistakes.add(
                pos,
                format!(
                    "`.{name}()` changes `{s}` and gives nothing back, so it can't be used as a \
                     value. Call it on its own line: `{s}.{name}({inside});`."
                ),
            );
        }
    }

    /// `scores.has(key: 2)`, `scores.has(value: 20)`, `scores.remove(key: 1)` and
    /// `scores.remove(value: 20)` (decision 145): on an array, `has` and `remove` say whether
    /// they mean a key or a value, as a list's keys and values are both numbers and easy to
    /// mix up. `contains` is text's tool; an array asks with `has(value: …)`.
    pub(super) fn key_or_value(
        &mut self,
        of: &mut Expr,
        name: &str,
        args: &mut [Arg],
        pos: Pos,
        as_value: bool,
        item: Type,
    ) -> (Type, bool) {
        let s = shown(of);
        let first = args.first().map(|a| shown(&a.value));
        let problem = if name == "contains" {
            let v = first.clone().unwrap_or_else(|| "…".to_string());
            Some(format!(
                "Arrays ask with `has`: write `{s}.has(value: {v})`."
            ))
        } else {
            let either =
                |k: &str, v: &str| format!("`{s}.{name}(key: {k})` or `{s}.{name}(value: {v})`");
            match &*args {
                [] => Some(format!(
                    "`.{name}()` takes one value, named `key` or `value`: {}.",
                    either("0", "…")
                )),
                [one] => match named(one) {
                    Some("key" | "value") => None,
                    None => {
                        let v = shown(&one.value);
                        Some(format!(
                            "`{name}` on an array could mean a key or a value. Say which: {}.",
                            either(&v, &v)
                        ))
                    }
                    Some(other) => {
                        let v = shown(&one.value);
                        Some(format!(
                            "`.{name}()` on an array names a `key` or a `value`, not `{other}`: \
                             write {}.",
                            either(&v, &v)
                        ))
                    }
                },
                [a, b]
                    if matches!(
                        (named(a), named(b)),
                        (Some("key"), Some("value")) | (Some("value"), Some("key"))
                    ) =>
                {
                    let (k, v) = if named(a) == Some("key") {
                        (a, b)
                    } else {
                        (b, a)
                    };
                    Some(format!(
                        "`.{name}()` asks about a key or a value, not both at once: write {}.",
                        either(&shown(&k.value), &shown(&v.value))
                    ))
                }
                more => {
                    let v = shown(&more[0].value);
                    Some(format!(
                        "`.{name}()` takes one value, named `key` or `value`: {}.",
                        either(&v, &v)
                    ))
                }
            }
        };
        if let Some(problem) = problem {
            for arg in args.iter_mut() {
                self.expr(&mut arg.value, None);
            }
            self.mistakes.add(pos, problem);
            return (Type::Unknown, false);
        }
        let arg = &mut args[0];
        let by_key = named(arg) == Some("key");
        if by_key {
            self.key_value(&mut arg.value);
        } else {
            self.item_value(&item, &mut arg.value, name);
        }
        if name == "has" {
            return (Type::Bool, false);
        }
        let inside = if by_key { "key: …" } else { "value: …" };
        self.changes_array(of, name, inside, pos, as_value);
        (Type::Unknown, false)
    }

    /// A value that goes into an array as an item: `scores.add(40)`.
    fn item_value(&mut self, item: &Type, value: &mut Expr, tool: &str) {
        self.expr(value, Some(item.clone()));
        self.not_a_range(value);
        self.fit(item, value, &format!("The value in `.{tool}()`"));
    }

    /// The rule given to `find`, `first`, `any`, `all`, `count` or `sortBy`: a method taking
    /// `values` items and giving back a yes or no. For a plain `Array`, the rule says the type
    /// it takes, and each item is checked to be of it as it's handed over.
    fn rule(&mut self, item: &Type, arg: &mut Expr, values: usize, tool: &str) {
        let names: Vec<String> = if values == 1 {
            vec!["item".to_string()]
        } else {
            vec!["a".to_string(), "b".to_string()]
        };
        let mut checked = false;
        let params = if *item == Type::Any {
            match &arg.kind {
                ExprKind::Block { params, .. } if params.len() == values => params
                    .iter()
                    .map(|p| {
                        let mut ty = p.ty.clone();
                        self.known_type(&mut ty, p.ty_pos);
                        ty
                    })
                    .collect(),
                _ => {
                    self.expr(arg, None);
                    checked = true;
                    match &arg.ty {
                        Type::Method(m) if m.params.len() == values => m.params.clone(),
                        _ => vec![Type::Unknown; values],
                    }
                }
            }
        } else {
            vec![item.clone(); values]
        };
        let want = Type::Method(Rc::new(MethodType {
            is_async: false,
            params,
            names,
            gives: Some(Type::Bool),
        }));
        if !checked {
            self.expr(arg, Some(want.clone()));
        }
        self.not_a_range(arg);
        self.fit(&want, arg, &format!("The rule in `.{tool}()`"));
    }

    /// The rule given to `convert`, or to `sum`, `min` or `max` with a rule: a method taking an
    /// item and giving back anything. What it gives is the type the new list holds: the type
    /// of the place it goes when that's known (`Array(Vector3) spots: units.convert(…)`), or
    /// else what a one-line block or a method gives. `None` when it can't be known.
    fn convert_rule(
        &mut self,
        item: &Type,
        arg: &mut Expr,
        expect: Option<Type>,
        array: &str,
    ) -> Option<Type> {
        let written: Option<Vec<Type>> = match &arg.kind {
            ExprKind::Block { params, .. } => Some(
                params
                    .iter()
                    .map(|p| {
                        let mut ty = p.ty.clone();
                        self.known_type(&mut ty, p.ty_pos);
                        ty
                    })
                    .collect(),
            ),
            _ => None,
        };
        let example = format!("`{array}.convert({} x => …)`", rule_type(item));
        let params = match written {
            // A rule taking something else: said once here, in the words of the list.
            Some(written)
                if written.len() != 1
                    || (*item != Type::Any && !self.fits_type(&written[0], item)) =>
            {
                let what = if *item == Type::Any {
                    "one item".to_string()
                } else {
                    format!("one item, {}", item.plain())
                };
                self.mistakes.add(
                    arg.pos,
                    format!(
                        "`{array}` holds {}, so its rule takes {what}: {example}.",
                        plural(item)
                    ),
                );
                written
            }
            Some(written) if *item == Type::Any => written,
            _ if *item == Type::Any => vec![Type::Unknown],
            _ => vec![item.clone()],
        };
        let wanted = match expect {
            Some(Type::Array(made)) if *made != Type::Unknown && *made != Type::Any => {
                Some((*made).clone())
            }
            _ => None,
        };
        match (&arg.kind, &wanted) {
            (_, Some(made)) => {
                let want = Type::Method(Rc::new(MethodType {
                    is_async: false,
                    params,
                    names: vec!["item".to_string()],
                    gives: Some(made.clone()),
                }));
                self.expr(arg, Some(want.clone()));
                self.not_a_range(arg);
                self.fit(&want, arg, "The rule in `.convert()`");
                Some(made.clone())
            }
            (
                ExprKind::Block {
                    body: BlockBody::Value(_),
                    ..
                },
                None,
            ) => {
                let want = Type::Method(Rc::new(MethodType {
                    is_async: false,
                    params,
                    names: vec!["item".to_string()],
                    gives: Some(Type::Unknown),
                }));
                self.expr(arg, Some(want));
                self.not_a_range(arg);
                let ExprKind::Block {
                    body: BlockBody::Value(value),
                    ..
                } = &arg.kind
                else {
                    return None;
                };
                let made = value.ty.clone();
                if made == Type::Nothing {
                    self.mistakes.add(
                        value.pos,
                        format!(
                            "This rule gives `nothing` for every item, so the new list would \
                             hold only nothing. Give back what each item becomes: {example}."
                        ),
                    );
                    return None;
                }
                // The rule's own type, now that what it gives is known.
                if let Type::Method(m) = &arg.ty {
                    let mut m = (**m).clone();
                    m.gives = Some(made.clone());
                    arg.ty = Type::Method(Rc::new(m));
                }
                Some(made)
            }
            (ExprKind::Block { .. }, None) => {
                let want = Type::Method(Rc::new(MethodType {
                    is_async: false,
                    params,
                    names: vec!["item".to_string()],
                    gives: Some(Type::Unknown),
                }));
                self.expr(arg, Some(want));
                self.mistakes.add(
                    arg.pos,
                    format!(
                        "A block in braces doesn't say what it gives back, so the new list's \
                         type can't be known. Put the list in a variable of its type, like \
                         `Array(Vector3) spots: {array}.convert(…);`, or write a one-line rule: \
                         {example}."
                    ),
                );
                None
            }
            (_, None) => {
                self.expr(arg, None);
                self.not_a_range(arg);
                match arg.ty.clone() {
                    Type::Method(m) if m.params.len() == 1 && m.gives.is_some() => {
                        let want = Type::Method(Rc::new(MethodType {
                            is_async: false,
                            params,
                            names: vec!["item".to_string()],
                            gives: m.gives.clone(),
                        }));
                        self.fit(&want, arg, "The rule in `.convert()`");
                        m.gives.clone()
                    }
                    Type::Unknown => None,
                    other => {
                        self.mistakes.add(
                            arg.pos,
                            format!(
                                "A rule takes an item and gives back what it becomes, and `{}` \
                                 is {}. Write one: {example}.",
                                shown(arg),
                                other.plain()
                            ),
                        );
                        None
                    }
                }
            }
        }
    }

    /// A tool used on a grid: `tiles.width()`.
    pub(super) fn grid_tool(
        &mut self,
        of: &mut Expr,
        name: &str,
        args: &mut [Expr],
        pos: Pos,
    ) -> (Type, bool) {
        let s = shown(of);
        let item = match &of.ty {
            Type::Grid(item) => (**item).clone(),
            _ => Type::Unknown,
        };
        if name == "get" {
            // `tiles.get(x, y)` gives the square or nothing; with a third value, that instead
            // when the place is outside the grid or the square holds nothing.
            if args.len() != 2 && args.len() != 3 {
                for arg in args.iter_mut() {
                    self.expr(arg, None);
                }
                self.mistakes.add(
                    pos,
                    format!(
                        "`.get()` on a grid takes the square's place, across then down, and a \
                         fallback if you like: `{s}.get(x, y)` or `{s}.get(x, y, 0)`."
                    ),
                );
                return (item, true);
            }
            for arg in args.iter_mut().take(2) {
                self.expr(arg, Some(Type::Int));
                self.not_a_range(arg);
                self.fit(&Type::Int, arg, "A square's place");
            }
            if let Some(fallback) = args.get_mut(2) {
                self.item_value(&item, fallback, name);
                return (item, fallback.maybe_nothing);
            }
            return (item, true);
        }
        for arg in args.iter_mut() {
            self.expr(arg, None);
        }
        match name {
            "width" | "height" if args.is_empty() => (Type::Int, false),
            "width" | "height" => {
                self.mistakes.add(
                    pos,
                    format!("`.{name}()` takes no values: write `{s}.{name}()`."),
                );
                (Type::Int, false)
            }
            _ => {
                self.mistakes.add(
                    pos,
                    format!(
                        "Cas has no tool called `.{name}()` for grids. A grid's tools are \
                         `width()`, `height()` and `get(x, y)`, and its squares are read with \
                         `{s}[x, y]`."
                    ),
                );
                (Type::Unknown, false)
            }
        }
    }

    /// `loop (int s in scores)`, `loop (key k, int s in scores)` or
    /// `loop (int x, int y, int tile in tiles)`: the type and whether it might be `nothing`,
    /// for each of the loop's variables. `None` when `over` isn't an array or a grid.
    pub(super) fn loop_items(
        &mut self,
        vars: &mut [LoopVar],
        over: &Expr,
    ) -> Option<Vec<(Type, bool)>> {
        let s = shown(over);
        let unknown = || vec![(Type::Unknown, false); vars.len()];
        match over.ty.clone() {
            Type::Array(item) => {
                let example = match &*item {
                    Type::Any => "int".to_string(),
                    other => other.word(),
                };
                if vars.len() > 2 {
                    self.mistakes.add(
                        vars[2].name_pos,
                        format!(
                            "A loop through an array has a variable for each item \
                             (`loop ({example} item in {s})`), or a key and an item \
                             (`loop (key k, {example} item in {s})`)."
                        ),
                    );
                    return Some(unknown());
                }
                let mut out = Vec::new();
                if vars.len() == 2 {
                    let k = &vars[0];
                    if let Type::Module(_) = k.ty {
                        // Keys that are modules, each checked as it's taken out (0.22).
                        out.push((k.ty.clone(), false));
                    } else {
                        if !matches!(k.ty, Type::Key | Type::Unknown) {
                            self.mistakes.add(
                                k.ty_pos,
                                format!(
                                    "An array's keys can be text, options, whole numbers or \
                                     modules, so the key's variable is a `key`: \
                                     `loop (key {}, {example} {} in {s})`. When every key is a \
                                     module, it can be that module: `loop (Goblin g, {example} {} \
                                     in {s})`.",
                                    k.name, vars[1].name, vars[1].name
                                ),
                            );
                        }
                        out.push((Type::Key, false));
                    }
                }
                let v = vars.last_mut().expect("a loop has a variable");
                if *item == Type::Any {
                    v.checked = !matches!(v.ty, Type::Unknown);
                } else if !self.fits_type(&v.ty, &item) {
                    self.mistakes.add(
                        v.ty_pos,
                        format!(
                            "`{s}` holds {}, so the loop's variable is {}: \
                             `loop ({example} {} in {s})`.",
                            plural(&item),
                            item.plain(),
                            v.name
                        ),
                    );
                }
                out.push((v.ty.clone(), true));
                Some(out)
            }
            Type::Grid(item) => {
                if vars.len() != 3 {
                    self.mistakes.add(
                        vars[0].ty_pos,
                        format!(
                            "A loop through a grid has three variables, across, down and the \
                             square: `loop (int x, int y, {} tile in {s})`.",
                            item.word()
                        ),
                    );
                    return Some(unknown());
                }
                for v in &vars[..2] {
                    if !matches!(v.ty, Type::Int | Type::Unknown) {
                        self.mistakes.add(
                            v.ty_pos,
                            format!(
                                "A square's place is two whole numbers, so `{}` is an `int`: \
                                 `loop (int x, int y, {} tile in {s})`.",
                                v.name,
                                item.word()
                            ),
                        );
                    }
                }
                let v = &vars[2];
                if !self.fits_type(&v.ty, &item) {
                    self.mistakes.add(
                        v.ty_pos,
                        format!(
                            "`{s}`'s squares hold {}, so the loop's last variable is {}: \
                             `loop (int x, int y, {} {} in {s})`.",
                            plural(&item),
                            item.plain(),
                            item.word(),
                            v.name
                        ),
                    );
                }
                Some(vec![
                    (Type::Int, false),
                    (Type::Int, false),
                    (v.ty.clone(), true),
                ])
            }
            _ => None,
        }
    }

    /// Whether a value of type `ty` can go where `target` goes without changing: the same
    /// type, an `int` where a `float` goes, or a module built on the one wanted.
    pub(super) fn fits_type(&self, target: &Type, ty: &Type) -> bool {
        match (target, ty) {
            (Type::Unknown, _) | (_, Type::Unknown) => true,
            (Type::Float, Type::Int) => true,
            (Type::Module(want), Type::Module(has)) => self.fits_module(has, want),
            _ => loosely_same(target, ty),
        }
    }
}

/// A key written out in full, as it reads, so the same key written twice can be found.
fn written_key(key: &Expr) -> Option<String> {
    match &key.kind {
        ExprKind::Int(digits) => Some(digits.trim_start_matches('0').to_string()),
        ExprKind::Text(t) => Some(format!("\"{t}\"")),
        ExprKind::StateOption { state, path, .. } => Some(format!("{state}.{path}")),
        ExprKind::Unary { sign: "-", value } => written_key(value).map(|k| format!("-{k}")),
        _ => None,
    }
}

/// A number written out in full: `0.5`, `-1`.
fn written_number(e: &Expr) -> Option<f64> {
    match &e.kind {
        ExprKind::Int(digits) => digits.parse().ok(),
        ExprKind::Float(f) => Some(*f),
        ExprKind::Unary { sign: "-", value } => written_number(value).map(|n| -n),
        ExprKind::Brackets(inner) | ExprKind::Convert(inner) => written_number(inner),
        _ => None,
    }
}

/// Items of a type, in words: "`int`s", "text", "values of any type".
pub(super) fn plural(item: &Type) -> String {
    match item {
        Type::Text => "text".to_string(),
        Type::Any => "values of any type".to_string(),
        other => format!("`{}`s", other.word()),
    }
}

/// The name a value is given in a call (`key` in `has(key: 2)`), if any.
fn named(a: &Arg) -> Option<&str> {
    a.name.as_ref().map(|(n, _)| n.as_str())
}

/// The type a rule's value is written with, for examples: `Unit`, or `int` for a plain `Array`.
fn rule_type(item: &Type) -> String {
    match item {
        Type::Any | Type::Unknown => "int".to_string(),
        other => other.word(),
    }
}

/// An array's tool for a name other languages use, with how it's written in Cas.
fn other_array_tool(name: &str) -> Option<&'static str> {
    Some(match name {
        "map" | "transform" | "select" | "collect" => {
            "To make a new list with each item turned into something else, write \
             `list.convert(Unit u => u.at)`."
        }
        "filter" | "where" => {
            "To make a new list of the items a rule says yes to, write \
             `list.find(Unit u => u.hp > 0)`."
        }
        "part" | "sublist" | "subList" | "take" | "sub" | "getRange" | "GetRange" | "substring"
        | "substr" | "Substring" => {
            "A piece of a list is `list.slice(start, stop)`: the items from position `start` to \
             position `stop`, counted from 0, the stop included, so `[10, 20, 30, 40].slice(1, 2)` \
             is `[20, 30]`. The second number is where to stop, not how many."
        }
        "indexOf" | "index" | "findIndex" => {
            "To find the key of an item, write `list.keyOf(value)`, which gives its key, or \
             `nothing`."
        }
        "length" | "len" | "size" => "Arrays count their items with `list.count()`.",
        "reversed" => "A list back to front is `list.reverse()`.",
        "push" | "append" | "insert" => "Arrays add to the end with `list.add(value)`.",
        "concat" | "implode" => "To join a list into text, write `list.join(\", \")`.",
        _ => return None,
    })
}
