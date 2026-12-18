//! Abilities: `ability Hittable { method hit(int damage); }`, and the `can Hittable, Burnable`
//! after a module's or an ability's name.

use super::Parser;
use crate::ast::{AbilityDef, Method, Statement};
use crate::mistake::Pos;
use crate::token::{Kind, Token};
use crate::words::is_reserved;

impl<'t> Parser<'t, '_> {
    /// `can Hittable, Burnable`, with `can` next: the abilities named, and where each is
    /// written. `what` is how the thing written is shown in the mistake's example.
    pub(super) fn can_list(&mut self, what: &str) -> Option<Vec<(String, Pos)>> {
        self.at += 1;
        let mut names = Vec::new();
        loop {
            match self.peek() {
                Some(Token {
                    kind: Kind::Word(w),
                    pos,
                    ..
                }) if !is_reserved(w) => {
                    self.at += 1;
                    names.push((w.clone(), *pos));
                }
                _ => {
                    let at = self.here();
                    return self.fail(
                        at,
                        format!(
                            "After `can`, name the abilities, with a `,` between them: \
                             `{what} can Hittable, Burnable {{ … }}`."
                        ),
                    );
                }
            }
            if !self.eat_sign(",") {
                return Some(names);
            }
        }
    }

    /// `ability Hittable can Breakable { method hit(int damage); }`, with `ability` next.
    pub(super) fn ability_def(&mut self, pos: Pos) -> Option<Statement> {
        self.at += 1;
        let (name, name_pos) = self.new_name("ability")?;
        let can = if self.at_word("can") {
            self.can_list(&format!("ability {name}"))?
        } else {
            Vec::new()
        };
        let Some(open) = self.peek().filter(|t| t.is_sign("{")).map(|t| t.pos) else {
            let at = self.here();
            let message = if self.at_word("like") {
                format!(
                    "An ability builds on other abilities with `can`, not `like`: \
                     `ability {name} can Hittable {{ … }}`."
                )
            } else {
                format!(
                    "An ability lists the methods a module needs to have it, in braces, each \
                     with its head only: `ability {name} {{ method hit(int damage); }}`."
                )
            };
            return self.fail(at, message);
        };
        self.at += 1;
        let mut methods: Vec<Method> = Vec::new();
        let close = loop {
            match self.peek() {
                None => break self.ability_unclosed(open),
                Some(t) if t.is_word("end") && self.end_set_as_name() => self.end_as_name(),
                Some(t) if t.is_word("end") => break self.ability_unclosed(open),
                Some(_) if self.at_free_semicolon() => self.at += 1,
                Some(t) if t.is_sign("}") => {
                    self.at += 1;
                    break t.pos;
                }
                Some(t)
                    if t.is_word("method")
                        || t.is_word("private")
                        || t.is_word("static")
                        || (t.is_word("async")
                            && self.peek_at(1).is_some_and(|n| n.is_word("method"))) =>
                {
                    let start = self.at;
                    match self.ability_method(&name) {
                        Some(m) => methods.push(m),
                        None => self.skip_ability_part(start),
                    }
                }
                Some(t) => {
                    let at = t.pos;
                    // `has` was where fields went before Cas 0.28.
                    let message = if t.is_word("has") || self.field_ahead() {
                        format!(
                            "An ability lists only methods, not fields: each module that can \
                             `{name}` keeps its own. For a value every one of them has, list a \
                             method that gives it back: `method int health();`."
                        )
                    } else if t.is_word("event") {
                        format!(
                            "An ability lists only methods, not events. Give each module that \
                             can `{name}` the event itself: `event Hit(int damage);` inside \
                             `module … {{ }}`."
                        )
                    } else {
                        format!(
                            "Inside an ability go only its methods' heads, each ending with `;`: \
                             `ability {name} {{ method hit(int damage); }}`."
                        )
                    };
                    self.mistakes.add(at, message);
                    let start = self.at;
                    if t.is_word("has") || t.is_sign("{") {
                        // Skip the whole block, so its insides don't each make a mistake.
                        self.at += 1;
                        if self.at_sign("{") {
                            let _ = self.block("");
                        }
                    } else {
                        let _ = self.statement_or_skip();
                    }
                    self.resynced = false;
                    if self.at == start {
                        self.at += 1;
                    }
                }
            }
        };
        Some(Statement::Ability(AbilityDef {
            pos,
            name,
            name_pos,
            can,
            methods,
            close,
        }))
    }

    /// One of an ability's methods: `method hit(int damage);`, or `async method rest();`. Its
    /// insides, if it's given some, are read and pointed out.
    fn ability_method(&mut self, ability: &str) -> Option<Method> {
        let (private, is_static) = self.member_marks();
        if let Some(at) = private {
            self.mistakes.add(
                at,
                format!(
                    "An ability's methods are there to be called by anyone, so none of them is \
                     private: take `private` out. A module that can `{ability}` can still have \
                     private methods of its own."
                ),
            );
        }
        if let Some(at) = is_static {
            self.mistakes.add(
                at,
                format!(
                    "An ability lists what each module that can `{ability}` does for itself, so \
                     none of its methods is static: take `static` out."
                ),
            );
        }
        let pos = self.peek()?.pos;
        let is_async = self.at_word("async");
        if is_async {
            self.at += 1;
        }
        if !self.at_word("method") {
            let at = self.here();
            return self.fail(
                at,
                "`private`, `static` and `async` go in front of `method`: \
                 `async method rest();`.",
            );
        }
        let mut m = self.method_head(pos)?;
        m.is_async = is_async;
        if self.at_sign("{") {
            let at = self.here();
            let _ = self.block("");
            self.mistakes.add(
                at,
                format!(
                    "An ability lists only its methods' heads, without their insides: write \
                     `{};`, and put its insides in each module that can `{ability}`.",
                    head_written(&m)
                ),
            );
            return Some(m);
        }
        if !self.eat_sign(";") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "Each of an ability's methods ends with `;` after its head: `{};`.",
                    head_written(&m)
                ),
            );
        }
        Some(m)
    }

    fn ability_unclosed(&mut self, open: Pos) -> Pos {
        self.mistakes.add_always(
            open,
            format!(
                "The `{{` on line {} isn't closed: the ability needs a `}}` after its last method.",
                open.line
            ),
        );
        self.after_last()
    }

    /// After a method head that couldn't be read: on to the next `;` or `}` of the ability.
    fn skip_ability_part(&mut self, start: usize) {
        if self.at == start {
            self.at += 1;
        }
        while let Some(t) = self.peek() {
            if t.is_sign(";") {
                self.at += 1;
                break;
            }
            if t.is_sign("}") || t.is_word("method") || t.is_word("end") {
                break;
            }
            if t.is_sign("{") {
                let _ = self.block("");
                continue;
            }
            self.at += 1;
        }
        self.resynced = false;
    }
}

/// A method's head as written, for a mistake's example: `method int hit(int damage: 1)`.
fn head_written(m: &Method) -> String {
    let params: Vec<String> = m
        .params
        .iter()
        .map(|p| match &p.default {
            Some(d) => format!("{} {}: {}", p.ty.word(), p.name, crate::ast::shown(d)),
            None => format!("{} {}", p.ty.word(), p.name),
        })
        .collect();
    let a = if m.is_async { "async " } else { "" };
    match &m.gives {
        Some((t, _)) => format!("{a}method {} {}({})", t.word(), m.name, params.join(", ")),
        None => format!("{a}method {}({})", m.name, params.join(", ")),
    }
}
