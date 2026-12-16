//! Writing `try`, `assert`, `test` and `Save` as Luau.
//!
//! A `try` block is a function run by `pcall`, which Luau lets wait. A `return`, `stop` or
//! `skip` inside it can't leave the function around it directly, so it gives back a number
//! saying which (1, 2 or 3), and the code after the `pcall` does it for real.

use super::{luau_text, Writer};
use crate::ast::{shown, Arg, Expr, LoopKind, Statement, TestDef, TryDef, Type};
use crate::checker::problems::{shows_sides, written_out};

/// What a `try` block's function gives back when a `return`, `stop` or `skip` inside it
/// leaves the `try`.
const RETURNS: usize = 1;
const STOPS: usize = 2;
const SKIPS: usize = 3;

impl Writer {
    pub(super) fn try_statement(&mut self, t: &TryDef) {
        let ok = self.hidden("ok");
        let kind = self.hidden("k");
        let value = self.hidden("v");
        self.put(
            t.pos.line,
            &format!(
                "do V.try_in(); local {ok}, {kind}, {value} = pcall({}function()",
                self.native_if_hot()
            ),
        );
        let outer = (self.in_try, self.try_loops);
        self.in_try = true;
        self.try_loops = 0;
        self.depth += 1;
        self.statements(&t.body.statements);
        self.depth -= 1;
        (self.in_try, self.try_loops) = outer;
        self.note_variable(t.name_pos.line, &t.name, &t.ty);
        self.put(
            t.body.close.line,
            &format!(
                "end); V.try_out(); if not {ok} then local v_{} = V.caught({kind});",
                t.name
            ),
        );
        self.depth += 1;
        self.statements(&t.handler.statements);
        self.depth -= 1;
        let after = self.after_leaving(&t.body.statements, &kind, &value);
        self.put(t.handler.close.line, &format!("{after} end end;"));
    }

    /// What the code after a function holding `statements` (a `try`'s, or a deep block's)
    /// does when they left it with `return`, `stop` or `skip`, which it gave back in `kind`,
    /// with the value given back in `value`: ` elseif {kind} == 1 then … elseif …`.
    pub(super) fn after_leaving(
        &mut self,
        statements: &[Statement],
        kind: &str,
        value: &str,
    ) -> String {
        let mut after = String::new();
        if let Some(gives) = returns_in(statements) {
            let back = if gives {
                self.give_back(value)
            } else {
                self.give_back_nothing()
            };
            after.push_str(&format!(" elseif {kind} == {RETURNS} then {back}"));
        }
        let (stops, skips) = leaves_loop(statements);
        if stops {
            let word = self.loop_word(STOPS);
            after.push_str(&format!(" elseif {kind} == {STOPS} then {word}"));
        }
        if skips {
            let word = self.loop_word(SKIPS);
            after.push_str(&format!(" elseif {kind} == {SKIPS} then {word}"));
        }
        after
    }

    /// `return v` as the code here writes it: from inside another `try`, handed on.
    pub(super) fn give_back(&mut self, v: &str) -> String {
        if self.in_try {
            format!("do return {RETURNS}, {v} end;")
        } else if self.marked {
            format!("do local _r = {v}; V.deliver(_m); return _r end;")
        } else {
            format!("do return {v} end;")
        }
    }

    pub(super) fn give_back_nothing(&self) -> String {
        if self.in_try {
            format!("do return {RETURNS} end;")
        } else if self.marked {
            "do V.deliver(_m); return end;".to_string()
        } else {
            "do return end;".to_string()
        }
    }

    /// `stop` or `skip`, as the code here writes it: from inside a `try` (with no loop of its
    /// own around it), handed on.
    pub(super) fn loop_word(&self, which: usize) -> String {
        if self.in_try && self.try_loops == 0 {
            format!("do return {which} end;")
        } else if which == STOPS {
            "do break end;".to_string()
        } else if let Some((carry, counter)) = &self.count_round {
            format!("do {carry} = {counter}; continue end;")
        } else {
            "do continue end;".to_string()
        }
    }

    pub(super) fn stop_word(&self) -> String {
        self.loop_word(STOPS)
    }

    pub(super) fn skip_word(&self) -> String {
        self.loop_word(SKIPS)
    }

    /// `assert …;`: stops the program with its own message, or one saying what wasn't true,
    /// with the values it compared.
    pub(super) fn assert(&mut self, value: &Expr, message: &Option<Expr>) -> String {
        let q = self.yes_or_no(value);
        let text = match message {
            Some(m) => {
                let v = self.value(m);
                format!("V.text({v})")
            }
            None => {
                let s = shown(value);
                match shows_sides(value) {
                    Some((left, right)) => {
                        let mut parts = Vec::new();
                        for side in [left, right] {
                            if written_out(side) {
                                continue;
                            }
                            let shown_value = match side.ty {
                                Type::Text => {
                                    format!("\"\\\"\" .. {} .. \"\\\"\"", self.text_of(side))
                                }
                                _ => self.text_of(side),
                            };
                            parts.push(format!(
                                "{} .. {shown_value}",
                                luau_text(&format!("{} is ", shown(side)))
                            ));
                        }
                        if parts.is_empty() {
                            luau_text(&format!("`{s}` should be true here, but isn't."))
                        } else {
                            format!(
                                "{} .. {} .. \".\"",
                                luau_text(&format!("`{s}` should be true here, but ")),
                                parts.join(" .. \" and \" .. ")
                            )
                        }
                    }
                    None => luau_text(&format!("`{s}` should be true here, but isn't.")),
                }
            }
        };
        format!("if not {q} then V.stop({text}) end;")
    }

    /// `test "…" { … }`: kept for `cas test`, between the pieces like a method. `cas run`
    /// leaves tests out.
    pub(super) fn test(&mut self, t: &TestDef) {
        if !self.tests || t.pos.file != self.file {
            return;
        }
        self.put(
            t.pos.line,
            &format!(
                "end; V.test({}, {}, function()",
                luau_text(&t.name),
                t.pos.line
            ),
        );
        self.naming = Some(("test", format!("\"{}\"", t.name)));
        self.function_body(t.pos.line, t.body.close.line, &t.body.statements, true);
        self.put(t.body.close.line, "end); P[#P + 1] = function()");
    }

    /// `Save.write(…)`, `Save.read(…)`, `Save.has(…)`, `Save.delete(…)`.
    pub(super) fn save_tool(&mut self, e: &Expr, name: &str, args: &[Arg]) -> String {
        let save = self.value(&args[0].value);
        let save = if args[0].value.maybe_nothing {
            let message = format!(
                "{} is nothing, so it can't be a save's name. Give it a name first, like \
                 \"slot1\".",
                shown(&args[0].value)
            );
            super::values::or_miss(&save, &luau_text(&message))
        } else {
            save
        };
        match name {
            "write" => {
                let value = &args[1].value;
                let kind = self.host_kind(&value.ty);
                let v = self.value(value);
                format!("V.save_write({save}, {v}, {kind})")
            }
            "read" if args.len() == 2 => {
                // `Save.read("game", Game);`: put back into a module (decision 172).
                let target = &args[1].value;
                let message = format!(
                    "{} is nothing, so the save has no module to go back into. Make one first, \
                     or read it as a new one: `Hero h: Save.read(\"hero\");`.",
                    shown(target)
                );
                let m = self.checked(target, &message);
                format!("V.save_read_into({save}, {m})")
            }
            "read" => {
                let kind = self.host_kind(&e.ty);
                format!("V.save_read({save}, {kind})")
            }
            "has" => format!("V.save_has({save})"),
            _ => format!("V.save_delete({save})"),
        }
    }

    /// `Json.write(…)` and `Json.read(…)` (0.36). A reading's warning ends with how to deal
    /// with it, naming the variable it goes into when that's known (`reading_into`).
    pub(super) fn json_tool(&mut self, e: &Expr, name: &str, args: &[Arg]) -> String {
        if name == "write" {
            let value = &args[0].value;
            let kind = self.host_kind(&value.ty);
            let v = self.value(value);
            return format!("V.json_write({v}, {kind})");
        }
        let text = self.value(&args[0].value);
        if args.len() == 2 {
            let target = &args[1].value;
            let message = format!(
                "{} is nothing, so Json.read has no module to put the values into. Make one \
                 first, or read the text as a new one: `Hero h: Json.read(text);`.",
                shown(target)
            );
            let m = self.checked(target, &message);
            let named = luau_text(&shown(target));
            return format!("V.json_read_into({text}, {m}, {named})");
        }
        let fix = match self.reading_into.take() {
            Some(into) => {
                format!("Check the text, or ask `is {into} != nothing?` before using it.")
            }
            None => "Check the text, or ask whether what it gave is `nothing` before using it: \
                     `is … != nothing? then { … }`."
                .to_string(),
        };
        let kind = self.host_kind(&e.ty);
        format!("V.json_read({text}, {kind}, {})", luau_text(&fix))
    }

    /// What a host needs to know to read and write a field of type `ty` (host.luau): as
    /// [`Writer::save_kind`], with `{ module = C.Goblin }` for a module, `{ can = "Hittable" }`
    /// for an ability, `"any"` for a plain `Array`'s items, and the word for what a host can't
    /// give (`"method"`, `"Task"`, `"Timer"`, `"Cooldown"`).
    pub(super) fn host_kind(&self, ty: &Type) -> String {
        match ty {
            Type::Module(name) if self.is_ability(name) => {
                format!("{{ can = {} }}", luau_text(name))
            }
            Type::Module(name) => format!("{{ module = {} }}", super::module_ref(name)),
            Type::Blueprint(Some(name)) if self.is_ability(name) => {
                format!("{{ named = true, can = {} }}", luau_text(name))
            }
            Type::Blueprint(Some(name)) => {
                format!("{{ named = true, module = {} }}", super::module_ref(name))
            }
            Type::Blueprint(None) => "{ named = true }".to_string(),
            Type::Array(item) => format!(
                "{{ array = {}, tag = {} }}",
                self.host_kind(item),
                luau_text(&item.tag())
            ),
            Type::Grid(item) => format!(
                "{{ grid = {}, tag = {} }}",
                self.host_kind(item),
                luau_text(&item.tag())
            ),
            Type::Method(_) => "\"method\"".to_string(),
            Type::Task => "\"Task\"".to_string(),
            Type::Timer => "\"Timer\"".to_string(),
            Type::Cooldown => "\"Cooldown\"".to_string(),
            Type::Spring => "\"Spring\"".to_string(),
            Type::Tween => "\"Tween\"".to_string(),
            other => self.save_kind(other),
        }
    }

    /// What the runtime needs to know to write and read a value of type `ty`: a kind's word
    /// (`"int"`, `"Vector3"`), the state itself, or a table for data blocks, arrays and grids.
    /// A data block's kind is made once, in a table of its own, so one that holds its own kind
    /// can point back at itself.
    pub(super) fn save_kind(&self, ty: &Type) -> String {
        match ty {
            Type::Int => "\"int\"".to_string(),
            Type::BigInt => "\"bigInt\"".to_string(),
            Type::Float => "\"float\"".to_string(),
            Type::Bool => "\"bool\"".to_string(),
            Type::Text => "\"string\"".to_string(),
            Type::Key => "\"key\"".to_string(),
            Type::Vector2 => "\"Vector2\"".to_string(),
            Type::Vector3 => "\"Vector3\"".to_string(),
            Type::Rotation => "\"Rotation\"".to_string(),
            Type::Colour => "\"Colour\"".to_string(),
            Type::Random => "\"Random\"".to_string(),
            Type::State(name) => format!("{{ state = {} }}", self.name(name)),
            Type::Array(item) => format!(
                "{{ array = {}, tag = {} }}",
                self.save_kind(item),
                luau_text(&item.tag())
            ),
            Type::Grid(item) => format!(
                "{{ grid = {}, tag = {} }}",
                self.save_kind(item),
                luau_text(&item.tag())
            ),
            Type::Data(name) => format!("{{ data = D.{name} }}"),
            Type::Blueprint(_) => self.host_kind(ty),
            _ => "\"any\"".to_string(),
        }
    }
}

/// Whether statements in a `try` block hold a `return` (and whether it gives a value), not
/// counting blocks made on the spot, which are functions of their own.
fn returns_in(statements: &[Statement]) -> Option<bool> {
    let mut found = None;
    walk(statements, &mut |s, _| {
        if let Statement::Return { value, .. } = s {
            let gives = value.is_some();
            found = Some(found.unwrap_or(false) || gives);
        }
        // `destroy self;` leaves as `return;` does.
        if crate::checker::destroys_self(s) {
            found = Some(found.unwrap_or(false));
        }
    });
    found
}

/// Whether statements in a `try` block hold a `stop` or `skip` for a loop outside it.
fn leaves_loop(statements: &[Statement]) -> (bool, bool) {
    let mut stops = false;
    let mut skips = false;
    walk(statements, &mut |s, loops| {
        if loops == 0 {
            stops |= matches!(s, Statement::Stop(_));
            skips |= matches!(s, Statement::Skip(_));
        }
    });
    (stops, skips)
}

/// Every statement inside, with how many loops (inside these statements) are around it.
fn walk(statements: &[Statement], f: &mut dyn FnMut(&Statement, usize)) {
    fn go(statements: &[Statement], loops: usize, f: &mut dyn FnMut(&Statement, usize)) {
        for s in statements {
            f(s, loops);
            match s {
                Statement::Question {
                    asks, otherwise, ..
                } => {
                    for (_, b) in asks {
                        go(&b.statements, loops, f);
                    }
                    if let Some(b) = otherwise {
                        go(&b.statements, loops, f);
                    }
                }
                Statement::Loop { body, kind, .. } => {
                    if let LoopKind::Count { change, .. } = kind {
                        f(change, loops + 1);
                    }
                    go(&body.statements, loops + 1, f);
                }
                Statement::Check { whens, .. } => {
                    for w in whens {
                        go(&w.body.statements, loops, f);
                    }
                }
                Statement::Choose { .. } => {
                    for b in s.choose_blocks() {
                        go(&b.statements, loops, f);
                    }
                }
                Statement::Try(t) => {
                    go(&t.body.statements, loops, f);
                    go(&t.handler.statements, loops, f);
                }
                _ => {}
            }
        }
    }
    go(statements, 0, f);
}
