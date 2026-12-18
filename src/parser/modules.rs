//! Modules: `module Dog { int hp: 10; method bark() { … } }`, assemblies, and `destroy`. A
//! module's fields are read in `fields.rs`.

use super::fields::Fields;
use super::Parser;
use crate::ast::{
    EventDef, LinkDef, Method, ModuleDef, Reaction, ReactionKind, Statement, TypeParam,
};
use crate::mistake::Pos;
use crate::token::{Kind, Token};
use crate::words::is_reserved;

impl<'t> Parser<'t, '_> {
    /// `single module Game { … }`, with `single` next: a module that's one of a kind.
    pub(super) fn single_module(&mut self, pos: Pos) -> Option<Statement> {
        match self.peek_at(1) {
            Some(t) if t.is_word("module") || t.is_word("assembly") => {
                let assembly = t.is_word("assembly");
                self.at += 1;
                let start = self.peek()?.pos;
                match self.module_def(start, assembly, true)? {
                    Statement::Module(mut d) => {
                        d.pos = pos;
                        d.single = Some(pos);
                        d.one_of_a_kind = true;
                        Some(Statement::Module(d))
                    }
                    other => Some(other),
                }
            }
            _ => self.fail(
                pos,
                "`single` goes in front of `module`, for a module there's only ever one of, used \
                 by its name: `single module Game { … }`, then `Game.start();`. Take it out here.",
            ),
        }
    }

    /// `private` and `static` in front of a module's field or method, in either order: where
    /// each is written. Each is written once.
    pub(super) fn member_marks(&mut self) -> (Option<Pos>, Option<Pos>) {
        let (mut private, mut is_static) = (None, None);
        while let Some(t) = self.peek() {
            let slot = if t.is_word("private") {
                &mut private
            } else if t.is_word("static") {
                &mut is_static
            } else {
                break;
            };
            let (pos, word) = (
                t.pos,
                if t.is_word("private") {
                    "private"
                } else {
                    "static"
                },
            );
            if slot.is_some() {
                self.mistakes.add(
                    pos,
                    format!("`{word}` is already written here: once is enough. Take this one out."),
                );
            } else {
                *slot = Some(pos);
            }
            self.at += 1;
        }
        (private, is_static)
    }

    /// `module Dog like Pet { int hp: 10; method … }`, or `assembly House { … }`. `single` says
    /// whether `single` was written in front, for the mistakes' examples.
    pub(super) fn module_def(
        &mut self,
        pos: Pos,
        assembly: bool,
        single: bool,
    ) -> Option<Statement> {
        let word = if assembly { "assembly" } else { "module" };
        self.at += 1;
        let (name, name_pos) = self.new_name(word)?;
        let takes = if self.at_sign("(") {
            self.type_params(word, &name)?
        } else {
            Vec::new()
        };
        let mut like_with = Vec::new();
        let like = if self.at_word("like") {
            self.at += 1;
            match self.peek() {
                Some(Token {
                    kind: Kind::Word(w),
                    pos,
                    ..
                }) if !is_reserved(w) => {
                    let found = (w.clone(), *pos);
                    // `like List(T)`: read as a type, for the types given it.
                    match self.type_word("") {
                        Some((crate::ast::Type::Typed(t), _)) => like_with = t.args.clone(),
                        Some(_) => {}
                        None => return None,
                    }
                    Some(found)
                }
                _ => {
                    let at = self.here();
                    return self.fail(
                        at,
                        format!(
                            "After `like`, name the module {name} builds on: \
                             `{word} {name} like Hero {{ … }}`."
                        ),
                    );
                }
            }
        } else {
            None
        };
        let can = if self.at_word("can") {
            self.can_list(&format!("{word} {name}"))?
        } else {
            Vec::new()
        };
        if self.at_word("like") && like.is_none() && !can.is_empty() {
            // `can … like …`: read, and said to be the other way round.
            let at = self.here();
            self.at += 1;
            let parent = match self.peek() {
                Some(Token {
                    kind: Kind::Word(w),
                    ..
                }) if !is_reserved(w) => {
                    self.at += 1;
                    w.clone()
                }
                _ => "Hero".to_string(),
            };
            let abilities: Vec<&str> = can.iter().map(|(n, _)| n.as_str()).collect();
            self.mistakes.add(
                at,
                format!(
                    "`like` comes first, then `can`: `{word} {name} like {parent} can {} {{ … }}`.",
                    abilities.join(", ")
                ),
            );
        }
        let Some(open) = self.peek().filter(|t| t.is_sign("{")).map(|t| t.pos) else {
            let at = self.here();
            if let Some(Kind::Word(w)) = self.peek().map(|t| &t.kind) {
                if w == "implements" || w == "conforms" {
                    let ability = match self.peek_at(1).map(|t| &t.kind) {
                        Some(Kind::Word(b)) if !is_reserved(b) => b.clone(),
                        _ => "Hittable".to_string(),
                    };
                    return self.fail(
                        at,
                        format!(
                            "Cas has no `{w}`: {} {word} that has an ability says so with \
                             `can`: `{word} {name} can {ability} {{ … }}`.",
                            crate::ast::a_or_an(word)
                        ),
                    );
                }
            }
            // `extends Pet`, `: Pet` or `(Pet)`, from other languages.
            let other = match self.peek().map(|t| &t.kind) {
                Some(Kind::Word(w)) if matches!(w.as_str(), "extends" | "inherits") => {
                    Some(format!(
                        "Cas has no `{w}`: {} {word} builds on another with `like`",
                        crate::ast::a_or_an(word)
                    ))
                }
                Some(Kind::Sign(s @ (":" | "("))) => Some(format!(
                    "{} {word} builds on another with `like`, not with `{s}`",
                    if crate::ast::a_or_an(word) == "an" {
                        "An"
                    } else {
                        "A"
                    }
                )),
                _ => None,
            };
            if let Some(start) = other {
                let base = match self.peek_at(1).map(|t| &t.kind) {
                    Some(Kind::Word(b)) if !is_reserved(b) => b.clone(),
                    _ => "Pet".to_string(),
                };
                return self.fail(at, format!("{start}: `{word} {name} like {base} {{ … }}`."));
            }
            return self.fail(
                at,
                format!(
                    "A {word}'s insides go in braces: its fields and its methods, as in \
                     `{word} {name} {{ int hp: 10; method hit() {{ … }} }}`."
                ),
            );
        };
        self.at += 1;
        let mut fields = Fields::default();
        let mut methods: Vec<Method> = Vec::new();
        let mut reactions: Vec<Reaction> = Vec::new();
        let mut events: Vec<EventDef> = Vec::new();
        let mut links: Vec<LinkDef> = Vec::new();
        let mut init: Option<(Pos, crate::ast::Block)> = None;
        let close = loop {
            match self.peek() {
                None => break self.module_unclosed(open),
                Some(t) if t.is_word("end") && self.end_set_as_name() => self.end_as_name(),
                Some(t) if t.is_word("end") => break self.module_unclosed(open),
                Some(_) if self.at_free_semicolon() => self.at += 1,
                Some(t) if t.is_sign("}") => {
                    self.at += 1;
                    break t.pos;
                }
                Some(t) if t.is_word("has") && self.peek_at(1).is_some_and(|n| n.is_sign("{")) => {
                    self.old_has(&mut fields);
                }
                Some(_) if self.field_ahead() => self.field_line(&mut fields),
                Some(t)
                    if t.is_word("update")
                        || t.is_word("enter")
                        || t.is_word("exit")
                        || t.is_word("event")
                        || t.is_word("link") =>
                {
                    let start = self.at;
                    let read = if t.is_word("event") {
                        self.event_def().map(|e| events.push(e))
                    } else if t.is_word("link") {
                        self.link(false).map(|l| links.push(l))
                    } else {
                        let kind = match () {
                            _ if t.is_word("update") => ReactionKind::Update,
                            _ if t.is_word("enter") => ReactionKind::Enter,
                            _ => ReactionKind::Exit,
                        };
                        self.reaction(kind).map(|r| reactions.push(r))
                    };
                    if read.is_none() {
                        self.skip_after(start);
                    }
                }
                Some(t) if t.is_word("init") => {
                    let at = t.pos;
                    let start = self.at;
                    self.at += 1;
                    match self.block("`init`'s code goes in braces: `init { … }`.") {
                        Some(body) => {
                            if let Some((first, _)) = &init {
                                self.mistakes.add(
                                    at,
                                    format!(
                                        "`{name}` already has an `init` (line {}). Put all of it \
                                         in that one.",
                                        first.line
                                    ),
                                );
                            } else {
                                init = Some((at, body));
                            }
                        }
                        None => self.skip_after(start),
                    }
                }
                Some(t) if t.is_word("private") || t.is_word("static") => {
                    let start = self.at;
                    // Anything but a method after them was read as a field.
                    let (private, is_static) = self.member_marks();
                    if let Some(Statement::Method(mut m)) = self.statement_or_skip() {
                        m.private = private.is_some();
                        m.is_static = is_static.is_some();
                        m.pos = self.tokens[start].pos;
                        methods.push(m);
                    }
                }
                Some(t) if t.is_word("unlink") => {
                    let at = t.pos;
                    let start = self.at;
                    if self.link(true).is_some() {
                        self.mistakes.add(
                            at,
                            "A link written in a module is made for every one of it, so there's \
                             nothing to unlink there. To cut a link, write `unlink` inside one \
                             of its methods: `method quiet() { unlink … : …; }`.",
                        );
                    } else {
                        self.skip_after(start);
                    }
                }
                Some(t) => {
                    let at = t.pos;
                    let start = self.at;
                    match self.statement_or_skip() {
                        Some(Statement::Method(m)) => methods.push(m),
                        Some(Statement::Module(m)) => {
                            self.mistakes.add(
                                m.pos,
                                format!(
                                    "A module is written at the top of the file, not inside \
                                     another: move `module {} {{ … }}` out to the top.",
                                    m.name
                                ),
                            );
                        }
                        Some(Statement::State(d)) => {
                            self.mistakes.add(
                                d.pos,
                                format!(
                                    "A state is made at the top of the file, not inside a \
                                     module: move `state {} = [ … ];` out to the top. To give \
                                     the module a state of its own, write `state: {}.…;` \
                                     straight in the module.",
                                    d.name, d.name
                                ),
                            );
                        }
                        Some(Statement::Data(d)) => {
                            self.mistakes.add(
                                d.pos,
                                format!(
                                    "A data block is made at the top of the file, not inside a \
                                     module: move `data {} {{ … }}` out to the top. A field can \
                                     still hold one: `{} x: {{ … }};`.",
                                    d.name, d.name
                                ),
                            );
                        }
                        Some(Statement::Attach(a)) => {
                            self.mistakes.add(
                                a.pos,
                                format!(
                                    "`attach` is written at the top of the file, not inside a \
                                     module: move `attach {}: {} {{ … }}` out to the top.",
                                    a.data, a.state
                                ),
                            );
                        }
                        Some(Statement::Ability(a)) => {
                            self.mistakes.add(
                                a.pos,
                                format!(
                                    "An ability is made at the top of the file, not inside a \
                                     module: move `ability {} {{ … }}` out to the top, and \
                                     write `can {}` after the module's name.",
                                    a.name, a.name
                                ),
                            );
                        }
                        Some(Statement::Test(_) | Statement::Strict(_)) => {
                            let word = if self.tokens[start].is_word("test") {
                                "test"
                            } else {
                                "strict"
                            };
                            self.mistakes.add(
                                at,
                                format!(
                                    "`{word}` goes at the top of the file, not inside a module: \
                                     move it out to the top."
                                ),
                            );
                        }
                        Some(_) => {
                            let message = loose_line(&name, single, &self.tokens[start..self.at]);
                            self.mistakes.add(at, message);
                        }
                        // Already pointed out: a word that comes later, like `update`, says so.
                        None => {}
                    }
                }
            }
        };
        let has = self.fields_done(fields);
        Some(Statement::Module(ModuleDef {
            pos,
            assembly,
            name,
            name_pos,
            like,
            can,
            has,
            methods,
            reactions,
            events,
            links,
            init,
            close,
            single: None,
            one_of_a_kind: false,
            takes,
            like_with,
            filled: None,
        }))
    }

    /// `(T, U like Card, V can Hittable)` after a module's name, with the `(` next: the types
    /// it takes.
    fn type_params(&mut self, word: &str, name: &str) -> Option<Vec<TypeParam>> {
        let open = self.next()?.pos;
        let example = format!("`{word} {name}(T) {{ … }}`, or `{word} {name}(T like Card)`");
        let mut takes: Vec<TypeParam> = Vec::new();
        loop {
            let (param, pos) = match self.peek() {
                Some(Token {
                    kind: Kind::Word(w),
                    pos,
                    ..
                }) if !is_reserved(w) && crate::ast::Type::from_word(w).is_none() => {
                    (w.clone(), *pos)
                }
                _ => {
                    let at = self.here();
                    return self.fail(
                        at,
                        format!(
                            "A module that takes a type names it in the brackets, with a name of \
                             its own that stands for whichever type is given: {example}."
                        ),
                    );
                }
            };
            self.at += 1;
            if takes.iter().any(|t| t.name == param) {
                self.mistakes.add(
                    pos,
                    format!("`{param}` is named twice in these brackets: give each type its own name, like `{name}(K, V)`."),
                );
            }
            let mut limit = None;
            let mut can = false;
            if self.at_word("like") || self.at_word("can") {
                can = self.at_word("can");
                self.at += 1;
                match self.peek() {
                    Some(Token {
                        kind: Kind::Word(w),
                        pos,
                        ..
                    }) if !is_reserved(w) => {
                        limit = Some((w.clone(), *pos));
                        self.at += 1;
                    }
                    _ => {
                        let at = self.here();
                        let what = if can { "an ability" } else { "a module" };
                        return self.fail(
                            at,
                            format!(
                                "Name {what} after `{}`: {example}.",
                                if can { "can" } else { "like" }
                            ),
                        );
                    }
                }
            }
            takes.push(TypeParam {
                name: param,
                pos,
                limit,
                can,
            });
            if self.eat_sign(",") {
                continue;
            }
            if self.eat_sign(")") {
                return Some(takes);
            }
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "The `(` on line {} isn't closed: name the types it takes, split by `,`, then \
                     `)`, as in {example}.",
                    open.line
                ),
            );
        }
    }

    pub(super) fn module_unclosed(&mut self, open: Pos) -> Pos {
        self.mistakes.add_always(
            open,
            format!(
                "The `{{` on line {} isn't closed: the module needs a `}}` after its last method.",
                open.line
            ),
        );
        self.after_last()
    }

    /// After a mistake that may not have moved on: skips the rest of the statement, as
    /// [`Parser::statement_or_skip`] does.
    pub(super) fn skip_after(&mut self, start: usize) {
        if !std::mem::take(&mut self.resynced) {
            if self.at == start {
                self.at += 1;
            }
            self.skip_statement();
        }
    }

    /// `destroy goblin;`
    pub(super) fn destroy(&mut self, pos: Pos) -> Option<Statement> {
        self.at += 1;
        if self.at_sign(";") {
            let at = self.here();
            return self.fail(
                at,
                "`destroy` names the module to remove: `destroy goblin;`.",
            );
        }
        let value = self.expr()?;
        self.semicolon()?;
        Some(Statement::Destroy { pos, value })
    }
}

/// The mistake for code written straight in a module, outside its `init` and methods
/// (decision 193), showing the line moved into `init`.
fn loose_line(name: &str, single: bool, tokens: &[Token]) -> String {
    let code = super::written_short(tokens);
    if tokens
        .first()
        .is_some_and(|t| t.is_word("wait") || t.is_word("await"))
    {
        // `init` can't wait.
        return format!(
            "`{code}` is code straight inside the module. Code that waits goes in a method that \
             waits: `async method start() {{ {code} }}`, then call `start();` from `init` or \
             wherever it should begin."
        );
    }
    let made = if single {
        format!("{name} is made")
    } else {
        let mut letters = name.chars();
        let lower: String = letters
            .next()
            .map(|c| c.to_lowercase().chain(letters).collect())
            .unwrap_or_default();
        format!("{} {lower} is made", crate::ast::a_or_an(&lower))
    };
    format!(
        "`{code}` is code straight inside the module. Code that should run when {made} goes in \
         `init`: `init {{ {code} }}`. Code that should run at another time goes in a method or \
         an `update` block."
    )
}
