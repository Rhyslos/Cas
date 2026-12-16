//! Checking `Json` (0.36, decision 203): `Json.write(value)` and `Json.read(text)`, and what
//! can be turned into JSON text and back. It follows `Save` (saves.rs) wherever it fits.

use super::saves::holds_modules;
use super::Checker;
use crate::ast::{shown, Expr, ExprKind, Type};
use crate::mistake::Pos;

impl Checker<'_> {
    /// `Json.…( … )`. `as_value` says the call's value is used; `expect` is the type wanted
    /// where it goes, which is what `Json.read` gives.
    pub(super) fn json_call(
        &mut self,
        e: &mut Expr,
        as_value: bool,
        expect: Option<Type>,
    ) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::Tool { name, args, .. } = &mut e.kind else {
            unreachable!("json_call() is only given tools");
        };
        let name = name.clone();
        if let Some((arg_name, at)) = args.iter().find_map(|a| a.name.clone()) {
            self.mistakes.add(
                at,
                format!("`Json.{name}()` doesn't take named values: leave out `{arg_name}:`."),
            );
        }
        let fits = match name.as_str() {
            "write" => args.len() == 1,
            "read" => args.len() == 1 || args.len() == 2,
            _ => {
                for arg in args.iter_mut() {
                    self.expr(&mut arg.value, None);
                }
                self.mistakes.add(
                    pos,
                    format!(
                        "`Json` has no tool called `{name}`. Its tools are `Json.write(value)`, \
                         which gives the value as JSON text, and `Json.read(text)`, which reads \
                         it back: `string text: Json.write(hero);`, `Hero h: Json.read(text);`."
                    ),
                );
                return (Type::Unknown, false);
            }
        };
        if !fits {
            for arg in args.iter_mut() {
                self.expr(&mut arg.value, None);
            }
            let takes = if name == "write" {
                "one value, the one to write as JSON text: `string text: Json.write(hero);`"
            } else {
                "the JSON text, and a module to put its values into if you like: \
                 `Hero h: Json.read(text);`, or `Json.read(text, Game);`"
            };
            self.mistakes
                .add(pos, format!("`Json.{name}()` takes {takes}."));
            return (Type::Unknown, false);
        }
        if name == "write" {
            let value = &mut args[0].value;
            self.expr(value, None);
            self.not_a_range(value);
            self.json_writable(value);
            if let Type::Module(module) = &value.ty {
                if !self.is_ability(module) {
                    let module = module.to_string();
                    self.unwritten_hint(pos, value, &module);
                }
            }
            if !as_value {
                self.mistakes.add(
                    pos,
                    format!(
                        "`Json.write( … )` gives the value back as text, and changes nothing, \
                         so on a line of its own it does nothing. Keep the text: `string text: \
                         Json.write({});`.",
                        shown(&args[0].value)
                    ),
                );
            }
            return (Type::Text, false);
        }
        self.json_text_arg(&mut args[0].value);
        if args.len() == 2 {
            let target = &mut args[1].value;
            self.expr(target, None);
            self.not_a_range(target);
            if !matches!(target.ty, Type::Module(_) | Type::Unknown) {
                self.mistakes.add(
                    target.pos,
                    format!(
                        "`Json.read(text, …)` puts the text's values into a module already made, \
                         and `{}` is {}. To read other values, keep them in a variable of their \
                         type: `Settings s: Json.read(text);`.",
                        shown(target),
                        target.ty.plain()
                    ),
                );
            }
            if as_value {
                self.mistakes.add(
                    pos,
                    format!(
                        "`Json.read(text, {})` puts the values into `{}` and gives nothing \
                         back, so it can't be used as a value: write it on a line of its own, \
                         like `Json.read(text, {});`.",
                        shown(target),
                        shown(target),
                        shown(target)
                    ),
                );
            }
            return (Type::Unknown, false);
        }
        match expect {
            Some(ty) if !matches!(ty, Type::Unknown | Type::Nothing) => {
                match &ty {
                    Type::Module(module) if self.is_single(module) => {
                        self.mistakes.add(
                            pos,
                            format!(
                                "`{module}` is a single module, and there's only ever one, so \
                                 `Json.read` can't make another: put the values into it, \
                                 `Json.read(text, {module});`."
                            ),
                        );
                    }
                    Type::Module(module) if self.is_ability(module) => {
                        self.mistakes.add(
                            pos,
                            format!(
                                "`{module}` is an ability, which many modules can, and JSON \
                                 text doesn't say which module it holds, so `Json.read` can't \
                                 tell which to make. Read it as the module itself: `Hero h: \
                                 Json.read(text);`."
                            ),
                        );
                    }
                    Type::Module(_) => {}
                    _ => {
                        if let Some(why) = self.not_json(&ty) {
                            self.mistakes
                                .add(pos, format!("This can't be read from JSON: {why}"));
                        }
                    }
                }
                (ty, true)
            }
            Some(Type::Unknown) => (Type::Unknown, true),
            _ => {
                self.mistakes.add(
                    pos,
                    "`Json.read` gives back the text's values as the type of the place they go, \
                     so it needs one: keep them in a variable of their type first, like \
                     `Settings s: Json.read(text);`.",
                );
                (Type::Unknown, true)
            }
        }
    }

    /// The text `Json.read` reads.
    fn json_text_arg(&mut self, e: &mut Expr) {
        self.expr(e, Some(Type::Text));
        self.not_a_range(e);
        if !matches!(e.ty, Type::Text | Type::Unknown | Type::Nothing) {
            self.mistakes.add(
                e.pos,
                format!(
                    "`Json.read` reads JSON text, but `{}` is {}. Give it text, like \
                     `Hero h: Json.read(text);`, where `text` holds what `Json.write` gave.",
                    shown(e),
                    e.ty.plain()
                ),
            );
        }
    }

    /// Points out a value that can't be written as JSON.
    fn json_writable(&mut self, e: &Expr) {
        if e.ty == Type::Any {
            self.mistakes.add(
                e.pos,
                format!(
                    "`{}` comes from a plain `Array`, so its type isn't known before running. \
                     Take it out into a variable of its type first, like `int best: {};`, and \
                     write that.",
                    shown(e),
                    shown(e)
                ),
            );
            return;
        }
        if matches!(e.ty, Type::Module(_) | Type::Nothing) {
            // A module is written as an object of its public fields; `nothing` as null.
            return;
        }
        if let (ExprKind::List(items), Type::Array(_)) = (&e.kind, &e.ty) {
            if let Some(key) = items
                .iter()
                .filter_map(|i| i.key.as_ref())
                .find(|k| matches!(k.ty, Type::Module(_)))
            {
                self.mistakes.add(
                    key.pos,
                    format!(
                        "An array with a module as a key (`{}`) can't be written as JSON: JSON \
                         holds values, and a module as a key is the living thing itself. Key it \
                         by something that can be written instead, like its name: `{}.name`.",
                        shown(key),
                        shown(key)
                    ),
                );
                return;
            }
        }
        if let Some(why) = self.not_json(&e.ty) {
            self.mistakes.add(
                e.pos,
                format!("`{}` can't be written as JSON: {why}", shown(e)),
            );
        }
    }

    /// `Json.write` writes a field holding another module as `null` (an array of them as
    /// `[]`, a grid of them with every square `null`): a hint names them, parts' too, as
    /// `Save.write`'s does.
    fn unwritten_hint(&mut self, pos: Pos, value: &Expr, module: &str) {
        let mut nothing: Vec<String> = Vec::new();
        let mut empty: Vec<String> = Vec::new();
        self.unsaved_fields(module, "", &mut nothing, &mut empty, true, 0);
        if nothing.is_empty() && empty.is_empty() {
            return;
        }
        let listed = |names: &[String]| {
            let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
            match quoted.len() {
                1 => quoted[0].clone(),
                n => format!("{} and {}", quoted[..n - 1].join(", "), quoted[n - 1]),
            }
        };
        let all: Vec<String> = nothing.iter().chain(empty.iter()).cloned().collect();
        let what = if all.len() == 1 {
            "holds another module"
        } else {
            "hold other modules"
        };
        let mut parts = Vec::new();
        if !nothing.is_empty() {
            parts.push(format!(
                "{} {} written as null",
                listed(&nothing),
                if nothing.len() == 1 { "is" } else { "are" }
            ));
        }
        if !empty.is_empty() {
            parts.push(format!(
                "{} {} written without the modules in {}",
                listed(&empty),
                if empty.len() == 1 { "is" } else { "are" },
                if empty.len() == 1 { "it" } else { "them" }
            ));
        }
        self.mistakes.hint(
            pos,
            format!(
                "{} {what}, which JSON can't hold: {}, so reading the text back gives nothing \
                 or empty there. JSON holds values, and a module is a living thing of its own. \
                 To find one again after reading `{}`, write a value that names it, like its \
                 name, in a field of its own.",
                listed(&all),
                parts.join(", and "),
                shown(value)
            ),
        );
    }

    /// Why a type can't be written as JSON and read back, with the way forward, or `None`
    /// when it can.
    pub(super) fn not_json(&self, ty: &Type) -> Option<String> {
        match ty {
            Type::Array(item) | Type::Grid(item) => {
                let what = if matches!(ty, Type::Array(_)) {
                    "Array"
                } else {
                    "Grid"
                };
                if **item == Type::Any {
                    return Some(format!(
                        "a plain `{what}` could hold anything, even modules. Give it the type of \
                         what it holds, like `{what}(int)`, and it can be."
                    ));
                }
                if holds_modules(item) {
                    return Some(format!(
                        "it holds modules, which are living things. A module is written on its \
                         own, `Json.write(hero)`, not inside an array or a grid. To write many, \
                         keep their values in data blocks instead: `{what}(Stats)`."
                    ));
                }
                self.not_json(item)
                    .map(|why| format!("it holds {}, and {why}", item.plain()))
            }
            Type::Module(_) => None,
            Type::Method(_) => Some(
                "a method is code, and JSON holds only values. Write the values it works with \
                 instead."
                    .to_string(),
            ),
            Type::Task | Type::Timer | Type::Cooldown | Type::Spring | Type::Tween => {
                Some(format!(
                    "JSON holds values, never what's happening, so {} can't go in it. Write \
                     the values the game needs instead, like the seconds left.",
                    crate::ast::a(&ty.word())
                ))
            }
            Type::BlueprintOf(k) => Some(format!(
                "it's the module `{}` names, whichever the call gives. Keep it in a variable of \
                 its module's own type first, and write that.",
                k.name
            )),
            Type::Any => Some(
                "a value from a plain `Array` could be anything. Take it out into a variable \
                 of its type first."
                    .to_string(),
            ),
            Type::Nothing | Type::Range | Type::Named(_) => Some(
                "only values can be: numbers, text, `true` and `false`, vectors, rotations, \
                 colours, states' options, blueprints, data blocks, modules, and arrays and \
                 grids of them."
                    .to_string(),
            ),
            _ => None,
        }
    }
}
