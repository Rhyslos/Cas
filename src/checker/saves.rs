//! Checking `Save`: `Save.write`, `Save.read`, `Save.has` and `Save.delete`, what can be
//! saved, and save names written out.

use super::Checker;
use crate::ast::{shown, Expr, ExprKind, Type};
use crate::mistake::Pos;

/// The longest a save's name can be.
pub const MOST_NAME_LETTERS: usize = 64;

/// Whether a save's name is fine: 1 to 64 letters (of any language), digits, spaces, `_` and
/// `-`, not all spaces (0.45, decision 219), and not a name Windows keeps for itself (0.48,
/// decision 222). While running, `saves.luau` asks this too, through the store it's given
/// (`run.rs`), and checks the same itself when a store doesn't ask.
pub fn good_save_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= MOST_NAME_LETTERS
        && name.chars().all(in_a_name)
        && !windows_keeps(name)
}

/// Whether Windows keeps a name for itself, so no file can have it: `con`, `prn`, `aux`, `nul`,
/// and `com` or `lpt` with one digit after it (0 to 9, or ¹, ² or ³, which Windows counts the
/// same), whatever its capitals and however many spaces end it (decision 222).
pub fn windows_keeps(name: &str) -> bool {
    let name = name.trim_end_matches(' ').to_lowercase();
    if matches!(name.as_str(), "con" | "prn" | "aux" | "nul") {
        return true;
    }
    let Some(rest) = name
        .strip_prefix("com")
        .or_else(|| name.strip_prefix("lpt"))
    else {
        return false;
    };
    let mut digit = rest.chars();
    matches!(
        (digit.next(), digit.next()),
        (Some('0'..='9' | '¹' | '²' | '³'), None)
    )
}

/// Whether a letter can be in a save's name.
fn in_a_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, ' ' | '_' | '-')
}

impl Checker<'_> {
    /// `Save.…( … )`. `as_value` says the call's value is used; `expect` is the type wanted
    /// where it goes, which is what `Save.read` gives.
    pub(super) fn save_call(
        &mut self,
        e: &mut Expr,
        as_value: bool,
        expect: Option<Type>,
    ) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::Tool { name, args, .. } = &mut e.kind else {
            unreachable!("save_call() is only given tools");
        };
        let name = name.clone();
        if let Some((arg_name, at)) = args.iter().find_map(|a| a.name.clone()) {
            self.mistakes.add(
                at,
                format!("`Save.{name}()` doesn't take named values: leave out `{arg_name}:`."),
            );
        }
        let wanted = match name.as_str() {
            "write" => 2,
            // `Save.read("game", Game);` puts a save back into a module (decision 172).
            "read" if args.len() == 2 => 2,
            "read" | "has" | "delete" => 1,
            _ => {
                for arg in args.iter_mut() {
                    self.expr(&mut arg.value, None);
                }
                self.mistakes.add(
                    pos,
                    format!(
                        "`Save` has no tool called `{name}`. Its tools are `Save.write(name, \
                         value)`, `Save.read(name)`, `Save.has(name)` and `Save.delete(name)`."
                    ),
                );
                return (Type::Unknown, false);
            }
        };
        let example = match name.as_str() {
            "write" => "`Save.write(\"slot1\", progress);`",
            "read" => "`Progress p: Save.read(\"slot1\");`",
            "has" => "`is Save.has(\"slot1\")? then { … }`",
            _ => "`Save.delete(\"slot1\");`",
        };
        if args.len() != wanted {
            for arg in args.iter_mut() {
                self.expr(&mut arg.value, None);
            }
            let takes = if name == "read" {
                "a save's name, and a module to put it back into if you like \
                 (`Save.read(\"game\", Game);`)"
            } else if wanted == 2 {
                "a save's name, then the value to save"
            } else {
                "a save's name"
            };
            self.mistakes
                .add(pos, format!("`Save.{name}()` takes {takes}: {example}."));
            return (Type::Unknown, false);
        }
        self.save_name(&mut args[0].value, example);
        match name.as_str() {
            "write" => {
                let value = &mut args[1].value;
                self.expr(value, None);
                self.not_a_range(value);
                self.saveable(value);
                if let Type::Module(module) = &value.ty {
                    if !self.is_ability(module) {
                        let module = module.to_string();
                        self.unsaved_hint(pos, value, &module);
                    }
                }
                self.gives_nothing(pos, "write", as_value)
            }
            "read" if args.len() == 2 => {
                let target = &mut args[1].value;
                self.expr(target, None);
                self.not_a_range(target);
                if !matches!(target.ty, Type::Module(_) | Type::Unknown) {
                    self.mistakes.add(
                        target.pos,
                        format!(
                            "`Save.read(name, …)` puts a save of a module back into that module, \
                             and `{}` is {}. To read other values, keep them in a variable: \
                             `Progress p: Save.read(\"slot1\");`.",
                            shown(target),
                            target.ty.plain()
                        ),
                    );
                }
                self.gives_nothing(pos, "read", as_value)
            }
            "delete" => self.gives_nothing(pos, "delete", as_value),
            "has" => (Type::Bool, false),
            _ => match expect {
                Some(ty) if !matches!(ty, Type::Unknown | Type::Nothing) => {
                    match &ty {
                        Type::Module(module) if self.is_single(module) => {
                            self.mistakes.add(
                                pos,
                                format!(
                                    "`{module}` is a single module, and there's only ever one, so \
                                     a save can't make another: put the save back into it, \
                                     `Save.read(\"game\", {module});`."
                                ),
                            );
                        }
                        Type::Module(_) => {}
                        _ => {
                            if let Some(why) = self.not_saveable(&ty) {
                                self.mistakes
                                    .add(pos, format!("This can't be read from a save: {why}"));
                            }
                        }
                    }
                    (ty, true)
                }
                Some(Type::Unknown) => (Type::Unknown, true),
                _ => {
                    self.mistakes.add(
                        pos,
                        "`Save.read` gives back the save as the type of the place it goes, so \
                         it needs one: keep it in a variable of its type first, like \
                         `Progress p: Save.read(\"slot1\");`.",
                    );
                    (Type::Unknown, true)
                }
            },
        }
    }

    /// `Save.write` and `Save.delete` only do something; they give nothing back.
    fn gives_nothing(&mut self, pos: Pos, name: &str, as_value: bool) -> (Type, bool) {
        if as_value {
            self.mistakes.add(
                pos,
                format!(
                    "`Save.{name}( … )` gives nothing back, so it can't be used as a value: \
                     write it on a line of its own, like `Save.{name}(\"slot1\"{});`.",
                    match name {
                        "write" => ", progress",
                        "read" => ", Game",
                        _ => "",
                    }
                ),
            );
        }
        (Type::Unknown, false)
    }

    /// A save's name: text, and when written out, a name that works as a file's name.
    fn save_name(&mut self, e: &mut Expr, example: &str) {
        self.expr(e, Some(Type::Text));
        self.not_a_range(e);
        if !matches!(e.ty, Type::Text | Type::Unknown) {
            self.mistakes.add(
                e.pos,
                format!(
                    "A save's name is text, but `{}` is {}: {example}.",
                    shown(e),
                    e.ty.plain()
                ),
            );
            return;
        }
        if let ExprKind::Text(text) = &e.kind {
            if !good_save_name(text) {
                self.mistakes.add(e.pos, bad_name_message(text));
            }
        }
    }

    /// Points out a value that can't be saved.
    fn saveable(&mut self, e: &Expr) {
        if e.ty == Type::Nothing {
            self.mistakes.add(
                e.pos,
                "Saving `nothing` keeps nothing. To take a save away, write \
                 `Save.delete(\"slot1\");`.",
            );
            return;
        }
        if e.ty == Type::Any {
            self.mistakes.add(
                e.pos,
                format!(
                    "`{}` comes from a plain `Array`, so its type isn't known before running. \
                     Take it out into a variable of its type first, like `int best: {};`, and \
                     save that.",
                    shown(e),
                    shown(e)
                ),
            );
            return;
        }
        if let Type::Module(_) = e.ty {
            // A module is saved whole: its fields, parts and state (decision 172).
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
                        "An array with a module as a key (`{}`) can't be saved: a save holds \
                         values, and a module as a key is the living thing itself. Key it by \
                         something that can be saved instead, like its name: `{}.name`.",
                        shown(key),
                        shown(key)
                    ),
                );
                return;
            }
        }
        if let Some(why) = self.not_saveable(&e.ty) {
            self.mistakes
                .add(e.pos, format!("`{}` can't be saved: {why}", shown(e)));
        }
    }

    /// Saving a module leaves out the fields holding other modules, which come back as
    /// `nothing` (or empty): a hint names them, parts' too (`front.owner`).
    fn unsaved_hint(&mut self, pos: Pos, value: &Expr, module: &str) {
        let mut nothing: Vec<String> = Vec::new();
        let mut empty: Vec<String> = Vec::new();
        self.unsaved_fields(module, "", &mut nothing, &mut empty, false, 0);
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
        let mut parts = Vec::new();
        let comes = |names: &[String]| if names.len() == 1 { "comes" } else { "come" };
        if !nothing.is_empty() {
            parts.push(format!(
                "{} {} back as nothing",
                listed(&nothing),
                comes(&nothing)
            ));
        }
        if !empty.is_empty() {
            parts.push(format!("{} {} back empty", listed(&empty), comes(&empty)));
        }
        let what = if nothing.len() + empty.len() == 1 {
            "holds another module, so it isn't saved"
        } else {
            "hold other modules, so they aren't saved"
        };
        let all: Vec<String> = nothing.iter().chain(empty.iter()).cloned().collect();
        self.mistakes.hint(
            pos,
            format!(
                "{} {what}: {}. A save holds values, and a module is a living thing of its own. \
                 To find one again after reading `{}`, save a value that names it, like its \
                 name, in a field of its own.",
                listed(&all),
                parts.join(", and "),
                shown(value)
            ),
        );
    }

    /// The fields of `module` (and of its parts, after `prefix`) that hold modules: `nothing`
    /// those that come back as nothing, `empty` arrays and grids, which come back empty.
    /// Leaves out private fields with `public_only`, as `Json.write` does.
    pub(super) fn unsaved_fields(
        &self,
        module: &str,
        prefix: &str,
        nothing: &mut Vec<String>,
        empty: &mut Vec<String>,
        public_only: bool,
        depth: usize,
    ) {
        if depth > 20 {
            return;
        }
        for f in self.all_fields(module) {
            if f.is_static || f.state || f.kept || (public_only && f.private) {
                continue;
            }
            let name = format!("{prefix}{}", f.name);
            match &f.ty {
                Type::Module(part) if f.part => {
                    let part = part.to_string();
                    self.unsaved_fields(
                        &part,
                        &format!("{name}."),
                        nothing,
                        empty,
                        public_only,
                        depth + 1,
                    );
                }
                Type::Module(_) | Type::BlueprintOf(..) => nothing.push(name),
                Type::Array(_) | Type::Grid(_) if holds_modules(&f.ty) => empty.push(name),
                _ => {}
            }
        }
    }

    /// Why a type can't be saved, with the way forward, or `None` when it can.
    pub(super) fn not_saveable(&self, ty: &Type) -> Option<String> {
        match ty {
            Type::Unknown
            | Type::Int
            | Type::BigInt
            | Type::Float
            | Type::Bool
            | Type::Text
            | Type::Key
            | Type::Vector2
            | Type::Vector3
            | Type::Rotation
            | Type::Colour
            | Type::State(_)
            | Type::Typed(_) => None,
            // A game's own generator is saved by where it's got to in its numbers, so a loaded
            // game carries on with the same ones.
            Type::Random => None,
            // What a data block holds can always be saved (decided in 0.6).
            Type::Data(_) => None,
            Type::Array(item) | Type::Grid(item) => {
                let what = if matches!(ty, Type::Array(_)) {
                    "Array"
                } else {
                    "Grid"
                };
                if **item == Type::Any {
                    return Some(format!(
                        "a plain `{what}` could hold anything, even modules. Give it the type of \
                         what it holds, like `{what}(int)`, and it can be saved."
                    ));
                }
                self.not_saveable(item)
                    .map(|why| format!("it holds {}, and {why}", item.plain()))
            }
            Type::Module(name) => Some(format!(
                "`{name}` is a module, a living thing. A module is saved on its own, \
                 `Save.write(\"hero\", hero);`, not inside an array or a grid: save each one \
                 under a name of its own, or the values that matter from them."
            )),
            Type::Method(_) => Some(
                "a method is code, and a save holds only values. Save the values it works with \
                 instead."
                    .to_string(),
            ),
            Type::Task | Type::Timer | Type::Cooldown | Type::Spring | Type::Tween => {
                Some(format!(
                    "a save holds values, never what's happening, so {} can't go in one. Save \
                 the values the game needs to pick up again instead, like the seconds left.",
                    crate::ast::a(&ty.word())
                ))
            }
            // A blueprint is saved by its module's name (decision 172).
            Type::Blueprint(_) => None,
            Type::BlueprintOf(k) => Some(format!(
                "it's the module `{}` names, whichever the call gives. Keep it in a variable of \
                 its module's own type first, and save that.",
                k.name
            )),
            Type::Any => Some(
                "a value from a plain `Array` could be anything. Take it out into a variable \
                 of its type first."
                    .to_string(),
            ),
            Type::Nothing | Type::Range | Type::Named(_) => Some(
                "only values can be saved: numbers, text, `true` and `false`, vectors, \
                 rotations, colours, states' options, data blocks, and arrays and grids of \
                 them."
                    .to_string(),
            ),
        }
    }
}

/// The mistake for a save's name that won't do, with one that would.
pub fn bad_name_message(name: &str) -> String {
    let fixed: String = name
        .chars()
        .map(|c| if in_a_name(c) { c } else { '_' })
        .take(MOST_NAME_LETTERS)
        .collect();
    let fixed = if fixed.is_empty() {
        "slot1".to_string()
    } else {
        fixed
    };
    if name.trim().is_empty() {
        "A save needs a name, so it can be found again: give it one, like \"slot1\".".to_string()
    } else if windows_keeps(name) {
        let kept = name.trim_end_matches(' ');
        // `com1` becomes `com_1`, `con` becomes `con1`.
        let other = match kept.char_indices().nth(3) {
            Some((at, _)) => format!("{}_{}", &kept[..at], &kept[at..]),
            None => format!("{kept}1"),
        };
        format!(
            "\"{name}\" is a name Windows keeps for itself, so a save can't use it: no file on \
             Windows can have it. Give it another, like \"{other}\"."
        )
    } else if name.chars().count() > MOST_NAME_LETTERS {
        format!(
            "A save's name is at most {MOST_NAME_LETTERS} letters long, and \"{}…\" is longer. \
             Use a shorter one, like \"slot1\".",
            name.chars().take(20).collect::<String>()
        )
    } else {
        format!(
            "A save's name is made of letters, digits, spaces, `_` and `-`, so it works as a \
             file's name on every computer, and \"{name}\" has something else in it. Try \
             \"{fixed}\"."
        )
    }
}

/// Whether a type is or holds modules, or might (a plain `Array`'s items could be anything).
pub(super) fn holds_modules(ty: &Type) -> bool {
    match ty {
        Type::Module(_) | Type::BlueprintOf(..) | Type::Any => true,
        Type::Array(item) | Type::Grid(item) => holds_modules(item),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_names_work_as_file_names() {
        for good in [
            "slot1",
            "Slot_1",
            "a-b",
            "Day 3",
            "Åses gård",
            "農場 1",
            &"å".repeat(64),
        ] {
            assert!(good_save_name(good), "{good}");
        }
        for bad in ["", "  ", "a/b", "a\tb", "a.json", "a:b", &"x".repeat(65)] {
            assert!(!good_save_name(bad), "{bad}");
        }
        assert!(bad_name_message("my save!").contains("\"my save_\""));
    }

    #[test]
    fn names_windows_keeps_are_refused() {
        for kept in [
            "con", "CON", "Nul ", "nul   ", "prn", "Aux", "com0", "COM9", "lpt1", "Lpt5", "com¹",
            "LPT²", "lpt³ ",
        ] {
            assert!(windows_keeps(kept), "{kept}");
            assert!(!good_save_name(kept), "{kept}");
            assert!(
                bad_name_message(kept).contains("Windows keeps for itself"),
                "{kept}"
            );
        }
        for fine in [
            "console",
            "com10",
            "lpt",
            "com",
            "con1",
            " con",
            "c on",
            "comx",
            "lpt⁴",
            "nulls",
            "com 1",
            "auxiliary",
        ] {
            assert!(!windows_keeps(fine), "{fine}");
            assert!(good_save_name(fine), "{fine}");
        }
        assert_eq!(
            bad_name_message("Nul "),
            "\"Nul \" is a name Windows keeps for itself, so a save can't use it: no file on \
             Windows can have it. Give it another, like \"Nul1\"."
        );
        assert!(bad_name_message("LPT9").ends_with("like \"LPT_9\"."));
        assert!(bad_name_message("com¹ ").ends_with("like \"com_¹\"."));
    }
}
