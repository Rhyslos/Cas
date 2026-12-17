//! Writing arrays and grids as Luau: arrays written out, items read and given values, the
//! array and grid tools, loops through them, and values taken out of a plain `Array`.
//!
//! An array written as a list is made with `V.list({10, 20, 30}, "int")`, a plain Luau list
//! (the fast form), and one written with keys with `V.map({"sword", 10, "apple", 2}, "int")`.
//! Every other array tool is a call to the runtime (`arrays.luau`), which keeps both forms
//! and switches from the fast one in place.

use super::{luau_text, Writer};
use crate::ast::{shown, Arg, BlockBody, Expr, ExprKind, ListItem, LoopVar, Type};

impl Writer {
    /// `[ … ]`, as the array, vector, rotation or colour the checker found it to be.
    pub(super) fn list(&mut self, e: &Expr, items: &[ListItem]) -> String {
        let s = shown(e);
        match &e.ty {
            Type::Array(item) => {
                let tag = luau_text(&item.tag());
                let mut values = Vec::new();
                for i in items {
                    if let Some(key) = &i.key {
                        let message = format!(
                            "The key {} is nothing, so it can't be a key in {s}.",
                            shown(key)
                        );
                        values.push(self.checked(key, &message));
                    }
                    values.push(self.kept(&i.value));
                }
                let make = if items.iter().any(|i| i.key.is_some()) {
                    "V.map"
                } else {
                    "V.list"
                };
                format!("{make}({{{}}}, {tag})", values.join(", "))
            }
            ty => {
                let make = match ty {
                    Type::Vector2 => "V.v2",
                    Type::Vector3 => "V.v3",
                    Type::Rotation => "V.rot",
                    _ => "V.colour",
                };
                let word = ty.word();
                let parts: Vec<String> = items
                    .iter()
                    .map(|i| {
                        let message = format!(
                            "{} is nothing, so it can't be one of a {word}'s numbers.",
                            shown(&i.value)
                        );
                        self.checked(&i.value, &message)
                    })
                    .collect();
                format!("{make}({})", parts.join(", "))
            }
        }
    }

    /// A value going into an array: `nothing` is kept so the item still has its key.
    fn kept(&mut self, e: &Expr) -> String {
        match e.kind {
            ExprKind::Nothing => "V.NONE".to_string(),
            _ if e.maybe_nothing => format!("V.keep({})", self.value(e)),
            _ => self.value(e),
        }
    }

    /// The array or grid in `scores[0]`, checked not to be `nothing`. One kept in a data block
    /// is only read here, never kept, so it isn't copied.
    fn holder(&mut self, of: &Expr, what: &str) -> String {
        let s = shown(of);
        let message = format!("{s} is nothing, so {what}.");
        self.no_copy = crate::ast::owned_by_data(of);
        let a = self.checked(of, &message);
        self.no_copy = false;
        a
    }

    /// A value added to an array, as `add` gives it: the same as any value.
    fn kept_value(&mut self, e: &Expr) -> String {
        self.value(e)
    }

    /// A key, or a grid's place, checked not to be `nothing`.
    pub(super) fn keys(&mut self, of: &Expr, keys: &[Expr]) -> Vec<String> {
        let s = shown(of);
        keys.iter()
            .map(|k| {
                let message = format!(
                    "{} is nothing, so it can't be a key in {s}. Every item has a key: ask \
                     first, `is {} != nothing? then {{ … }}`.",
                    shown(k),
                    shown(k)
                );
                self.checked(k, &message)
            })
            .collect()
    }

    /// `scores[0]` or `tiles[3, 4]`: the item, or `nil` when there's none.
    pub(super) fn index(&mut self, of: &Expr, keys: &[Expr]) -> String {
        // An array or grid read out of one kept in a data block is copied, unless it's only read.
        let copy = !std::mem::take(&mut self.no_copy) && crate::ast::owned_by_data(of) && {
            let item = match &of.ty {
                Type::Array(t) | Type::Grid(t) => (**t).clone(),
                _ => Type::Unknown,
            };
            matches!(item, Type::Array(_) | Type::Grid(_))
        };
        let a = self.holder(of, "its items can't be read");
        let ks = self.keys(of, keys);
        let read = self.item_read(of, keys, &a, &ks);
        if copy {
            format!("V.copy_held({read})")
        } else {
            read
        }
    }

    /// `prices["shield"]: 25;` or `tiles[3, 4] +: 1;`. The array and key are worked out once,
    /// and held while the value (which may read the item, for `+:`) is worked out.
    pub(super) fn set_index(&mut self, target: &Expr, value: &Expr) -> String {
        let ExprKind::Index { of, keys } = &target.kind else {
            unreachable!("the checker lets only items through");
        };
        if crate::ast::owned_by_data(of) {
            return self.set_path(target, value);
        }
        let a = self.holder(of, "its items can't be given a value");
        let ks = self.keys(of, keys);
        let h = self.hidden("a");
        let names: Vec<String> = (0..ks.len()).map(|_| self.hidden("k")).collect();
        let read = self.item_read(of, keys, &h, &names);
        self.held = Some(read);
        let v = self.value(value);
        self.held = None;
        let set = match of.ty {
            Type::Grid(_) => format!(
                "V.grid_set({h}, {}, {v}, {})",
                names.join(", "),
                luau_text(&shown(of))
            ),
            _ => format!("V.set({h}, {}, {v})", names[0]),
        };
        format!(
            "do local {h}, {} = {a}, {}; {set}; end;",
            names.join(", "),
            ks.join(", ")
        )
    }

    /// A tool used on an array: `scores.add(40)`, `enemies.find(Enemy e => e.hp < 5)`.
    pub(super) fn array_tool(&mut self, of: &Expr, name: &str, args: &[Arg]) -> String {
        let s = shown(of);
        if matches!(name, "add" | "remove" | "clear") && crate::ast::owned_by_data(of) {
            // An array kept in a data block is changed as a copy, given back to the data block.
            return self.set_path_with(of, &mut |w: &mut Writer, old| match name {
                "add" => format!("V.changed({old}, V.add, {})", w.kept_value(&args[0].value)),
                "remove" if by_value(args) => format!(
                    "V.changed({old}, V.remove_value, {})",
                    w.value(&args[0].value)
                ),
                "remove" => {
                    let message = format!(
                        "{} is nothing, so it can't be a key in {s}. Ask first: `is {} != \
                         nothing? then {{ … }}`.",
                        shown(&args[0].value),
                        shown(&args[0].value)
                    );
                    format!(
                        "V.changed({old}, V.remove, {})",
                        w.checked(&args[0].value, &message)
                    )
                }
                _ => format!("V.changed({old}, V.clear)"),
            });
        }
        let a = self.holder(of, &format!("{name}() can't be used on it"));
        let item = match &of.ty {
            Type::Array(item) => (**item).clone(),
            _ => Type::Unknown,
        };
        let key = |w: &mut Writer, i: usize| {
            let message = format!(
                "{} is nothing, so it can't be a key in {s}. Ask first: `is {} != nothing? \
                 then {{ … }}`.",
                shown(&args[i].value),
                shown(&args[i].value)
            );
            w.checked(&args[i].value, &message)
        };
        let rule = |w: &mut Writer, i: usize| w.rule(&s, name, &item, &args[i].value);
        if matches!(name, "convert" | "sum" | "min" | "max") && args.len() == 1 {
            if let Some(inline) = self.rule_in_place(&a, name, &item, &args[0].value) {
                return inline;
            }
        }
        match (name, args.len()) {
            ("add", _) => format!("V.add({a}, {})", self.value(&args[0].value)),
            ("remove", _) if by_value(args) => {
                let tool = if compared_as_they_are(&item) {
                    "V.remove_plain"
                } else {
                    "V.remove_value"
                };
                format!("{tool}({a}, {})", self.value(&args[0].value))
            }
            ("remove", _) => format!("V.remove({a}, {})", key(self, 0)),
            ("clear", _) => format!("V.clear({a})"),
            ("count", 0) => format!("V.size({a})"),
            ("count", _) => format!("V.count_where({a}, {})", rule(self, 0)),
            ("has", _) if by_value(args) => {
                let tool = if compared_as_they_are(&item) {
                    "V.has_plain"
                } else {
                    "V.contains_value"
                };
                format!("{tool}({a}, {})", self.value(&args[0].value))
            }
            ("has", _) => format!("V.has({a}, {})", key(self, 0)),
            ("get", 1) => format!("V.get({a}, {})", key(self, 0)),
            ("get", _) => {
                let k = key(self, 0);
                format!("V.get_or({a}, {k}, {})", self.value(&args[1].value))
            }
            ("find", _) => format!("V.find({a}, {})", rule(self, 0)),
            ("first", 0) => format!("V.first({a})"),
            ("first", _) => format!("V.first_where({a}, {})", rule(self, 0)),
            ("last", _) => format!("V.last({a})"),
            ("any", _) => format!("V.any({a}, {})", rule(self, 0)),
            ("all", _) => format!("V.all({a}, {})", rule(self, 0)),
            ("sort", _) => format!("V.sort({a})"),
            ("sortBy", _) => format!("V.sort_by({a}, {})", rule(self, 0)),
            ("sum", 0) => format!("V.sum({a}, {})", luau_text(&item.word())),
            ("min", 0) => format!("V.min({a})"),
            ("max", 0) => format!("V.max({a})"),
            ("sum", _) => {
                let kind = match &args[0].value.ty {
                    Type::Method(m) if m.gives == Some(Type::Int) => "int",
                    _ => "float",
                };
                format!("V.sum_by({a}, {}, {})", rule(self, 0), luau_text(kind))
            }
            ("min", _) => format!("V.best_by({a}, {}, false)", rule(self, 0)),
            ("max", _) => format!("V.best_by({a}, {}, true)", rule(self, 0)),
            ("convert", _) => {
                let tag = match &args[0].value.ty {
                    Type::Method(m) => m.gives.as_ref().map_or("any".to_string(), |t| t.tag()),
                    _ => "any".to_string(),
                };
                format!("V.convert({a}, {}, {})", rule(self, 0), luau_text(&tag))
            }
            ("reverse", _) => format!("V.reverse({a})"),
            ("slice", _) => {
                let start = self.checked(
                    &args[0].value,
                    &format!(
                        "{} is nothing, so slice() can't use it.",
                        shown(&args[0].value)
                    ),
                );
                let count = self.checked(
                    &args[1].value,
                    &format!(
                        "{} is nothing, so slice() can't use it.",
                        shown(&args[1].value)
                    ),
                );
                format!("V.list_slice({a}, {start}, {count}, {})", luau_text(&s))
            }
            ("keyOf", _) => {
                let tool = if compared_as_they_are(&item) {
                    "V.key_of_plain"
                } else {
                    "V.key_of"
                };
                format!("{tool}({a}, {})", self.value(&args[0].value))
            }
            ("join", _) => {
                let between = self.checked(
                    &args[0].value,
                    &format!(
                        "{} is nothing, so join() can't use it.",
                        shown(&args[0].value)
                    ),
                );
                let floats = item == Type::Float;
                format!("V.join_list({a}, {between}, {floats})")
            }
            ("shuffle", 0) => format!("V.shuffle({a})"),
            ("shuffle", _) => {
                let message = format!(
                    "{} is nothing, so it can't shuffle. Give it a generator first, like \
                     `Random dice: 42;`.",
                    shown(&args[0].value)
                );
                let g = self.checked(&args[0].value, &message);
                format!("V.shuffle({a}, {g})")
            }
            _ => unreachable!("the checker lets only known tools through"),
        }
    }

    /// `convert`, `sum`, `min` and `max` with a one-line rule, on an array whose items have a
    /// type (0.38): the rule's value is written into a loop of the tool's own, which goes
    /// through the array as `V.convert` and the rest do (`V.walk`, skipping items that are
    /// nothing), so no call is made for each item, as a loop written by hand makes none. `None`
    /// for any other rule, and when writing the old way (tests/speed.rs), which calls the
    /// runtime's helper, so the two are compared.
    fn rule_in_place(&mut self, a: &str, name: &str, item: &Type, rule: &Expr) -> Option<String> {
        if super::checks_as_calls() || matches!(item, Type::Any | Type::Unknown) {
            return None;
        }
        let ExprKind::Block {
            params,
            body: BlockBody::Value(value),
        } = &rule.kind
        else {
            return None;
        };
        let [param] = params.as_slice() else {
            return None;
        };
        let line = rule.pos.line;
        self.note_variable(line, &param.name, &param.ty);
        let mut inner = self.inner(line);
        inner.hot = true;
        inner.naming = self.naming.take();
        let v = if name == "convert" {
            inner.value(value)
        } else {
            let doing = if name == "sum" {
                "added up"
            } else {
                "compared"
            };
            let message = format!(
                "{} is nothing, so it can't be {doing} in .{name}(). Give back a number for \
                 every item, like `{} ?? 0`.",
                shown(value),
                shown(value)
            );
            inner.checked(value, &message)
        };
        self.hidden = inner.hidden;
        let item_var = format!("v_{}", param.name);
        let [t, w, full, i, k, out, n, y] =
            ["t", "w", "full", "i", "k", "out", "n", "y"].map(|h| self.hidden(h));
        // The item is read straight into the rule's own variable, as a loop's is.
        let x = item_var.clone();
        // Items that are nothing are skipped. A destroyed module has left every array, so one
        // is only met in the copy a walk goes on through when the rule itself destroyed it:
        // then, as in a loop written by hand, the rule meets it as nothing.
        let [none, from] = ["none", "from"].map(|h| self.hidden(h));
        let present = format!("{x} ~= {none}");
        let (start, step, result) = match name {
            "convert" => {
                let tag = match &rule.ty {
                    Type::Method(m) => m.gives.as_ref().map_or("any".to_string(), |t| t.tag()),
                    _ => "any".to_string(),
                };
                (
                    format!("local {out} = table.create({t}.n or #{t}); local {n} = 0;"),
                    format!(
                        "{n} += 1; local {y} = {v}; if {y} == nil then {y} = {none} end; \
                         {out}[{n}] = {y};"
                    ),
                    format!("V.list({out}, {})", luau_text(&tag)),
                )
            }
            "sum" => {
                let whole = matches!(&rule.ty, Type::Method(m) if m.gives == Some(Type::Int));
                (
                    format!("local {out} = 0;"),
                    format!("{out} += {v};"),
                    if whole {
                        format!("V.whole({out})")
                    } else {
                        out.clone()
                    },
                )
            }
            _ => {
                let better = if name == "min" { "<" } else { ">" };
                (
                    format!("local {out}, {n} = nil, 0;"),
                    format!(
                        "local {y} = {v}; if {out} == nil or {y} {better} {n} then {out}, {n} = \
                         {x}, {y} end;"
                    ),
                    out.clone(),
                )
            }
        };
        Some(format!(
            "({}function({t}) local {w} = V.walk({t}); local {full}, {i}, {none} = {w}.full, 0, \
             V.NONE; {start} while true do {i} += 1; local {k}, {x}; local {from} = {w}.copy or \
             {t}; if {full} then {k}, {x}, {i} = V.walk_full({w}, {t}, {i}) else {x} = \
             {from}[{i}] end; if {x} == nil then break end; if {present} then {step} end end; \
             V.walk_end({w}); return {result} end)({a})",
            self.native()
        ))
    }

    /// A rule handed to an array's tool. For a plain `Array`, each item is checked to be the
    /// type the rule takes as it's handed over.
    fn rule(&mut self, array: &str, tool: &str, item: &Type, rule: &Expr) -> String {
        let message = format!(
            "{} is nothing, so it can't be the rule in .{tool}(). Give it a method first.",
            shown(rule)
        );
        let r = self.checked(rule, &message);
        let Type::Method(m) = &rule.ty else {
            return r;
        };
        if *item != Type::Any {
            return r;
        }
        let converters: Vec<String> = m
            .params
            .iter()
            .map(|want| {
                let before = format!("An item of `{array}` is ");
                let after = format!(
                    ", but the rule in `.{tool}()` takes {}. Keep only {} in `{array}` (an \
                     `Array({})` makes sure of that), or write a rule for what it holds.",
                    want.plain(),
                    super::values::plural(want),
                    want.word()
                );
                let x = self.hidden("x");
                let c = self.taken_out(&x, want, &before, &after);
                format!("{}function({x}) return {c} end", self.native_if_hot())
            })
            .collect();
        format!("V.taking({r}, {})", converters.join(", "))
    }

    /// A value from a plain `Array` (or a `key`), held in `v`, checked to be of type `to`.
    pub(super) fn taken_out(&self, v: &str, to: &Type, before: &str, after: &str) -> String {
        let (b, a) = (luau_text(before), luau_text(after));
        match to {
            Type::Int => format!("V.as_int({v}, {b}, {a})"),
            Type::Float => format!("V.as_float({v}, {b}, {a})"),
            Type::BigInt => format!("V.as_big({v}, {b}, {a})"),
            Type::Bool => format!("V.as_bool({v}, {b}, {a})"),
            Type::Text => format!("V.as_text({v}, {b}, {a})"),
            Type::Key => format!("V.as_key({v}, {b}, {a})"),
            Type::State(state) => format!("V.as_option({v}, {}, {b}, {a})", self.name(state)),
            Type::Module(ability) if self.is_ability(ability) => {
                format!("V.as_can({v}, {}, {b}, {a})", luau_text(ability))
            }
            Type::Module(module) => {
                // Made from that very module, it's one, and not destroyed (a destroyed module
                // is given another metatable): asked here, so that costs no call.
                let m = crate::luau::module_ref(module);
                if super::checks_as_calls() {
                    return format!("V.as_module({v}, {m}, {b}, {a})");
                }
                format!(
                    "(if getmetatable({v}) == {m} then {v} else V.as_module({v}, {m}, {b}, {a}))"
                )
            }
            Type::Array(_)
            | Type::Grid(_)
            | Type::Vector2
            | Type::Vector3
            | Type::Rotation
            | Type::Colour
            | Type::Data(_) => {
                format!("V.as_kind({v}, {}, {b}, {a})", luau_text(&to.word()))
            }
            _ => v.to_string(),
        }
    }

    /// A [`ExprKind::Convert`]: a `float` boxed to go into a plain `Array`, web code text made
    /// a colour, or a value taken out of a plain `Array` or a `key` and checked.
    pub(super) fn convert(&mut self, e: &Expr, inner: &Expr) -> String {
        let v = self.value(inner);
        match (&e.ty, &inner.ty) {
            (Type::Any, Type::Float) => format!("V.boxf({v})"),
            (Type::Cooldown, _) => format!("V.cooldown({v})"),
            (Type::Spring, _) => format!("V.spring({v})"),
            (Type::Random, _) => format!("V.own_random({v})"),
            (Type::Any, _) => v,
            (Type::Colour, Type::Text) => {
                format!("V.hex({v}, {})", luau_text(&shown(inner)))
            }
            (to, from) => {
                let s = shown(inner);
                let before = format!("{s} is ");
                let after = if *from == Type::Key {
                    format!(
                        ", but {} is wanted here. Keep keys of one kind in that array, or take \
                         this one out only where it fits.",
                        to.plain()
                    )
                } else {
                    format!(
                        ", but {} is wanted here. Keep only {} in that array (an `Array({})` \
                         makes sure of that), or take it out where its own type goes.",
                        to.plain(),
                        super::values::plural(to),
                        to.word()
                    )
                };
                let held = self.hidden("v");
                let c = self.taken_out(&held, to, &before, &after);
                format!(
                    "({}function({held}) return {c} end)({v})",
                    self.native_if_hot()
                )
            }
        }
    }

    /// A tool used on a grid: `tiles.width()`.
    pub(super) fn grid_tool(&mut self, of: &Expr, name: &str, args: &[Arg]) -> String {
        let g = self.holder(of, &format!("{name}() can't be used on it"));
        match name {
            "width" => format!("{g}.w"),
            "get" => {
                let s = shown(of);
                let place: Vec<String> = args
                    .iter()
                    .take(2)
                    .map(|a| {
                        let message = format!(
                            "{} is nothing, so it can't be a square's place in {s}.",
                            shown(&a.value)
                        );
                        self.checked(&a.value, &message)
                    })
                    .collect();
                match args.get(2) {
                    Some(fallback) => format!(
                        "V.grid_get_or({g}, {}, {})",
                        place.join(", "),
                        self.value(&fallback.value)
                    ),
                    None => format!("V.grid_get({g}, {})", place.join(", ")),
                }
            }
            _ => format!("{g}.h"),
        }
    }

    /// Reading an item that must be there (`scores[9]`, `tiles[3, 4]`), from the array or grid
    /// held in `a` with its keys worked out in `keys`: a key that isn't there, or a square
    /// outside the grid, is a problem whose message names the array and the way to ask first,
    /// with `get` (decision 164).
    pub(super) fn item_read(
        &self,
        of: &Expr,
        written: &[Expr],
        a: &str,
        keys: &[String],
    ) -> String {
        let s = luau_text(&shown(of));
        let item = match &of.ty {
            Type::Array(t) | Type::Grid(t) => (**t).clone(),
            _ => Type::Unknown,
        };
        let fallback = luau_text(&fallback_example(&item));
        let wk: Vec<String> = written.iter().map(shown).collect();
        match of.ty {
            Type::Grid(_) => format!(
                "V.grid_item({a}, {}, {s}, {}, {fallback})",
                keys.join(", "),
                luau_text(&wk.join(", "))
            ),
            _ => format!(
                "V.item({a}, {}, {s}, {}, {fallback})",
                keys[0],
                luau_text(&wk.first().cloned().unwrap_or_default())
            ),
        }
    }

    /// The start of a loop through an array or a grid, keeping each of its variables, and what
    /// ends it. Since 0.32 the loop reads the items itself, in the program's own code, rather
    /// than calling a function for each (`V.walk`, arrays.luau): a `while` loop inside a `do`
    /// block holding the array (`_t`), its walk (`_w`) and the place reached (`_i`), so `skip`
    /// (`continue`), `stop` (`break`) and `return` work as in any loop, and waiting code inside
    /// waits as anywhere. The old way, for tests, calls `V.each` and `V.grid_each` as before.
    pub(super) fn loop_items(&mut self, vars: &[LoopVar], over: &Expr) -> (String, &'static str) {
        let s = shown(over);
        let a = self.holder(over, "the loop can't go through it");
        let old = super::checks_as_calls();
        if let Type::Grid(_) = over.ty {
            let names: Vec<String> = vars.iter().map(|v| format!("v_{}", v.name)).collect();
            if old {
                return (
                    format!("for {} in V.grid_each({a}) do", names.join(", ")),
                    "end;",
                );
            }
            let (g, w, i, width) = (
                self.hidden("t"),
                self.hidden("w"),
                self.hidden("i"),
                self.hidden("n"),
            );
            let [x, y, tile] = names.as_slice() else {
                unreachable!("the checker lets a grid's loop have three variables")
            };
            return (
                format!(
                    "do local {g} = {a}; local {w} = V.walk({g}); local {width} = {g}.w; \
                     local {i} = 0; while true do {i} += 1; \
                     local {tile} = ({w}.copy or {g}.cells)[{i}]; \
                     if {tile} == nil then V.walk_end({w}); break end; \
                     if {tile} == V.NONE then {tile} = nil end; local {x} = ({i} - 1) % {width}; \
                     local {y} = ({i} - 1 - {x}) // {width};"
                ),
                "end; end;",
            );
        }
        let mut check = String::new();
        let key = match vars.len() {
            2 if matches!(vars[0].ty, Type::Module(_)) => {
                // `loop (Goblin g, int n in loot)`: each key is checked to be a Goblin.
                let k = &vars[0];
                let held = self.hidden("k");
                let before = format!("A key of `{s}` is ");
                let after = format!(
                    ", but the loop's `{}` is {}. Keep only {} as keys in `{s}`, or loop with \
                     `key {}` and ask what each is.",
                    k.name,
                    k.ty.plain(),
                    super::values::plural(&k.ty),
                    k.name
                );
                let c = self.taken_out(&held, &k.ty, &before, &after);
                check = format!(" local v_{} = {c};", k.name);
                held
            }
            2 => format!("v_{}", vars[0].name),
            _ if old => "_".to_string(),
            _ => self.hidden("k"),
        };
        let v = vars.last().expect("a loop has a variable");
        let item = if v.checked {
            let held = self.hidden("v");
            let before = format!("An item of `{s}` is ");
            let after = format!(
                ", but the loop's `{}` is {}. Keep only {} in `{s}` (an `Array({})` makes sure \
                 of that), or loop with the type it holds.",
                v.name,
                v.ty.plain(),
                super::values::plural(&v.ty),
                v.ty.word()
            );
            let c = self.taken_out(&held, &v.ty, &before, &after);
            check = format!("{check} local v_{} = {c};", v.name);
            held
        } else {
            format!("v_{}", v.name)
        };
        if old {
            return (
                format!("for {key}, {item} in V.each({a}) do{check}"),
                "end;",
            );
        }
        let (t, w, i) = (self.hidden("t"), self.hidden("w"), self.hidden("i"));
        (
            format!(
                "do local {t} = {a}; local {w} = V.walk({t}); local {i} = 0; while true do \
                 {i} += 1; local {key}, {item}; if {w}.full then {key}, {item}, {i} = \
                 V.walk_full({w}, {t}, {i}) else {item} = ({w}.copy or {t})[{i}]; \
                 {key} = {i} - 1 end; if {item} == nil then V.walk_end({w}); break end; \
                 if {item} == V.NONE then {item} = nil end;{check}"
            ),
            "end; end;",
        )
    }
}

/// Whether two items of this type are the same only when they're the very same value, so
/// `has(value: …)` and `remove(value: …)` can compare them as they are (0.32): numbers, text,
/// `true` and `false`, options and modules, but not vectors, data blocks and the like, which
/// are the same when what's inside is.
fn compared_as_they_are(item: &Type) -> bool {
    !super::checks_as_calls()
        && matches!(
            item,
            Type::Int | Type::Float | Type::Text | Type::Bool | Type::State(_) | Type::Module(_)
        )
}

/// A fallback to show in a message about a missing item, by the items' type: `0` for whole
/// numbers, `""` for text, `…` when there's no plain one to suggest.
fn fallback_example(item: &Type) -> String {
    match item {
        Type::Int | Type::BigInt => "0".to_string(),
        Type::Float => "0.0".to_string(),
        Type::Text => "\"\"".to_string(),
        Type::Bool => "false".to_string(),
        Type::Vector2 => "[0, 0]".to_string(),
        Type::Vector3 | Type::Rotation => "[0, 0, 0]".to_string(),
        _ => "…".to_string(),
    }
}

/// `has(value: …)` or `remove(value: …)`, rather than `key: …` (decision 145).
fn by_value(args: &[Arg]) -> bool {
    matches!(args.first().and_then(|a| a.name.as_ref()), Some((n, _)) if n == "value")
}
