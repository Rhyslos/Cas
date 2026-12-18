//! Statements: `print`, variables, `is … ? then`, `loop`, `method` and the rest.

use super::Parser;
use std::rc::Rc;

use crate::ast::{
    Block, Declare, Expr, ExprKind, LoopKind, LoopVar, Method, MethodType, Param, Statement, Type,
};
use crate::mistake::Pos;
use crate::token::{Kind, Token};
use crate::words::{
    capitals_of_cas_word, is_later_word, is_other_languages_kind, is_reserved, not_ready,
    other_languages_kind, other_languages_word,
};

impl<'t> Parser<'t, '_> {
    /// One statement, or `None` after a mistake, with the rest of the statement skipped.
    pub(super) fn statement_or_skip(&mut self) -> Option<Statement> {
        let start = self.at;
        let statement = self.statement();
        if statement.is_none() && !std::mem::take(&mut self.resynced) {
            // Always move on, so a mistake can never stop the parser in one place.
            if self.at == start {
                self.at += 1;
            }
            self.skip_statement();
        }
        statement
    }

    fn statement(&mut self) -> Option<Statement> {
        let token = self.peek()?;
        let pos = token.pos;
        match &token.kind {
            Kind::Word(w) => self.word_statement(w, pos),
            Kind::Sign(";") => {
                self.at += 1;
                self.resynced = true;
                self.fail(
                    pos,
                    "There's a `;` with no statement before it. Take it out: one `;` ends each \
                     statement.",
                )
            }
            Kind::Sign("{") => self.fail(
                pos,
                "A block in braces needs something in front of it that runs it, like \
                 `is … ? then` or `loop`.",
            ),
            Kind::Text(_) | Kind::Template(_) => self.fail(
                pos,
                "A statement can't start with text. To show it, write print(\"…\");",
            ),
            Kind::Int(_) | Kind::Float(_) => self.fail(
                pos,
                "A statement can't start with a number. To show it, write print(…);",
            ),
            Kind::Sign(s) => self.fail(
                pos,
                format!(
                    "A statement can't start with `{s}`. Take it out, or look for what's missing \
                     before it, such as a `(` or `{{`."
                ),
            ),
        }
    }

    fn word_statement(&mut self, word: &str, pos: Pos) -> Option<Statement> {
        match word {
            "print" => {
                self.at += 1;
                self.print(pos)
            }
            "lock" => {
                self.at += 1;
                self.declare(pos, true).map(Statement::Declare)
            }
            // `Random dice: 42;` makes a generator; `Random.seed(42);` uses the tool box.
            w if Type::from_word(w).is_some()
                && !(super::values::LIBRARIES.contains(&w)
                    && self.peek_at(1).is_some_and(|t| t.is_sign("."))) =>
            {
                self.declare(pos, false).map(Statement::Declare)
            }
            // `Kind(Card) b: …;`, written with `Blueprint`'s old name: read as a declaration,
            // so its type's mistake says what it's called now.
            "Kind" if self.peek_at(1).is_some_and(|t| t.is_sign("(")) && self.declares_ahead() => {
                self.declare(pos, false).map(Statement::Declare)
            }
            "is" => self.question(pos),
            "loop" => self.repeat(pos),
            "quit" | "strict"
                if word == "quit" || self.peek_at(1).is_some_and(|t| t.is_sign(";")) =>
            {
                self.at += 1;
                self.semicolon()?;
                Some(if word == "quit" {
                    Statement::Quit(pos)
                } else {
                    Statement::Strict(pos)
                })
            }
            "stop" | "skip" => {
                self.at += 1;
                self.semicolon()?;
                Some(if word == "stop" {
                    Statement::Stop(pos)
                } else {
                    Statement::Skip(pos)
                })
            }
            "return" => {
                self.at += 1;
                let value = if self.at_sign(";") {
                    None
                } else {
                    Some(self.expr()?)
                };
                self.semicolon()?;
                Some(Statement::Return { pos, value })
            }
            "method" if self.method_value_ahead() => {
                self.declare(pos, false).map(Statement::Declare)
            }
            "method" => self.method(pos),
            "state"
                if self.peek_at(1).is_some_and(|t| {
                    t.is_sign(":") || ["+:", "-:", "*:", "/:"].iter().any(|s| t.is_sign(s))
                }) =>
            {
                // A module's own state, changed inside one of its methods: `state: Door.Open;`.
                self.set(pos)
            }
            "state" => self.state(pos),
            "module" => self.module_def(pos, false, false),
            "assembly" => self.module_def(pos, true, false),
            "single" => self.single_module(pos),
            "ability" => self.ability_def(pos),
            "private" | "static" => {
                // Read what follows all the same, so its own mistakes are found too.
                self.at += 1;
                let rest = self.statement_or_skip();
                self.mistakes.add(pos, marks_outside_module(word));
                rest
            }
            "base" => {
                // `base.attack();`: checked by the checker, which knows the module.
                let value = self.expr()?;
                if self.at_sign(":") || ["+:", "-:", "*:", "/:"].iter().any(|s| self.at_sign(s)) {
                    let at = self.here();
                    return self.fail(
                        at,
                        "`base` runs the version of a method this module replaced, and fields \
                         are never replaced, so a field is used by its name alone: `hp: 3;`, not \
                         `base.hp: 3;`.",
                    );
                }
                self.semicolon()?;
                Some(Statement::Call(value))
            }
            "self" => {
                // `self.hp: 3;`, `self.hit();`: checked by the checker, which knows the module.
                if self
                    .peek_at(1)
                    .is_some_and(|t| [":", "+:", "-:", "*:", "/:"].iter().any(|s| t.is_sign(s)))
                {
                    return self.fail(
                        pos,
                        "`self` is the module whose code is running, so it can't be given \
                         another value. To change one of its fields, write the field after \
                         `self.`, like `self.hp: 3;`.",
                    );
                }
                let value = self.expr()?;
                if let Some(sign) = [":", "+:", "-:", "*:", "/:"]
                    .into_iter()
                    .find(|s| self.at_sign(s))
                {
                    return self.set_field(pos, value, sign);
                }
                self.semicolon()?;
                Some(Statement::Call(value))
            }
            "destroy" => self.destroy(pos),
            "data" => self.data_def(pos),
            "attach" => self.attach(pos),
            "new" => {
                // Pointed out by the checker, which says how to keep what it makes.
                let value = self.expr()?;
                self.semicolon()?;
                Some(Statement::Call(value))
            }
            "has" if self.peek_at(1).is_some_and(|t| t.is_sign("{")) => self.fail(
                pos,
                "A module's fields go straight in it, with no `has { }` around them (Cas \
                 0.28): `module Dog { int hp: 10; }`.",
            ),
            "init" => self.fail(
                pos,
                "`init` goes inside a module, and runs once when one is made: \
                 `module Dog { int hp: 10; init { print(\"made\"); } }`.",
            ),
            "check" => self.check(pos),
            "try" => self.try_statement(pos),
            "assert" => self.assert(pos),
            "test" => self.test(pos),
            "error" if self.try_error_ahead() => self.fail(
                pos,
                "`error` goes straight after a `try` block: \
                 `try { … } error (string message) { … }`.",
            ),
            "export" | "import" => self.fail(
                pos,
                format!(
                    "`{word}` goes at the top of the file, outside every block and method: \
                     move it out to the top."
                ),
            ),
            "async" => self.async_method(pos),
            "wait" => self.wait(),
            "await" => self.await_statement(pos),
            "send" => self.send(),
            "tween" => self.tween(pos, false),
            "event" => self.event_def().map(Statement::Event),
            "link" => self.link(false).map(Statement::Link),
            "unlink" => self.link(true).map(Statement::Link),
            "after" | "every" => {
                // A timer on its own line ends with its block, so it needs no `;`; one is
                // allowed, as a timer kept in a `Timer` ends with one.
                let timer = self.timer(word == "every").map(Statement::Call);
                self.eat_sign(";");
                timer
            }
            "update" | "enter" | "exit" => self.fail(
                pos,
                format!(
                    "`{word}` goes inside a module with a state of its own, before or after its \
                     methods: `module Hero {{ {word} Calm {{ … }} }}`."
                ),
            ),
            "group"
                if self
                    .peek_at(1)
                    .is_some_and(|t| matches!(t.kind, Kind::Text(_) | Kind::Template(_))) =>
            {
                self.fail(
                    pos,
                    "`group \"…\";` names a heading for the fields after it, so it goes inside a \
                     module, above them: `module Hero { group \"Movement\"; float speed: 5; }`.",
                )
            }
            "when"
                if self
                    .peek_at(1)
                    .is_some_and(|t| matches!(t.kind, Kind::Word(_))) =>
            {
                self.fail(
                    pos,
                    "`when` goes inside a `check`, one for each option: \
                 `check mood { when Calm { … } when Angry { … } }`.",
                )
            }
            "or" => self.fail(
                pos,
                "`or` goes straight after the `}` of a question: `} or is … ? then { … }`, \
                 and a last `} or { … }`.",
            ),
            w if is_later_word(w) => self.fail(pos, not_ready(w)),
            // `Random.int(1, 6);`: the checker says it does nothing, and how to keep it.
            w if super::values::LIBRARIES.contains(&w) => {
                let value = self.expr()?;
                self.semicolon()?;
                Some(Statement::Call(value))
            }
            w if is_reserved(w) => self.fail(
                pos,
                format!(
                    "A statement can't start with `{w}`. Statements start with a type \
                     (`int lives: 3;`), a name (`lives: 2;`), or a word like `print`, `is` or \
                     `loop`."
                ),
            ),
            w => {
                // `timer t: 2;` is the type `Timer` written in small letters; `timer: 0;`,
                // `timer +: delta;`, `timer.stop();` and `Base b: …;` use a name of the
                // program's own, which the checker finds (and hints at the capitals only when
                // there's no such name).
                let declares = matches!(self.peek_at(1).map(|t| &t.kind), Some(Kind::Word(_)));
                // A word alone on its line (`END` as the last line) is never a statement.
                let alone = self.peek_at(1).is_none_or(|t| t.pos.line != pos.line);
                if let Some(right) = capitals_of_cas_word(w)
                    .filter(|right| alone || (declares && Type::from_word(right).is_some()))
                {
                    return self.fail(
                        pos,
                        format!(
                            "Cas doesn't know `{w}`. Capitals matter in names: write `{right}`."
                        ),
                    );
                }
                let next = self.peek_at(1);
                match next.map(|t| &t.kind) {
                    Some(Kind::Sign(":" | "+:" | "-:" | "*:" | "/:")) => self.set(pos),
                    Some(Kind::Sign("=")) => self.fail(
                        next.unwrap().pos,
                        format!("Values are set with `:`, not `=`: write `{w}: …;`."),
                    ),
                    Some(Kind::Sign(sign @ ("+" | "-" | "*" | "/")))
                        if self.peek_at(2).is_some_and(|t| t.is_sign("=")) =>
                    {
                        let message = match *sign {
                            "+" => format!("To add to a value, write `+:`: `{w} +: 1;`."),
                            "-" => format!("To take from a value, write `-:`: `{w} -: 1;`."),
                            "*" => format!("To multiply a value, write `*:`: `{w} *: 2;`."),
                            _ => format!("To divide a value, write `/:`: `{w} /: 2;`."),
                        };
                        self.fail(next.unwrap().pos, message)
                    }
                    Some(Kind::Sign("+")) if self.peek_at(2).is_some_and(|t| t.is_sign("+")) => {
                        self.fail(
                            next.unwrap().pos,
                            format!("Cas has no `++`: to add 1, write `{w} +: 1;`."),
                        )
                    }
                    // `Node? next: nothing;`: read as a variable, so its type's mistake says
                    // there's no `?` after a type.
                    Some(Kind::Sign("?"))
                        if matches!(self.peek_at(2).map(|t| &t.kind),
                            Some(Kind::Word(n)) if !is_reserved(n))
                            && self
                                .peek_at(3)
                                .is_some_and(|t| t.is_sign(":") || t.is_sign(";")) =>
                    {
                        self.declare(pos, false).map(Statement::Declare)
                    }
                    // `Pool(Bullet) bullets: new Pool;`: a module that takes types, given them.
                    Some(Kind::Sign("(")) if self.declares_ahead() => {
                        self.declare(pos, false).map(Statement::Declare)
                    }
                    Some(Kind::Word(second)) if !is_reserved(second) => {
                        if let Some(hint) = self.other_languages_head(w, second) {
                            return self.fail(pos, hint);
                        }
                        // A type the checker will look for, such as a state's name:
                        // `Mood mood: Mood.Calm;`.
                        self.declare(pos, false).map(Statement::Declare)
                    }
                    _ => {
                        if let Some(hint) =
                            other_languages_word(w).filter(|_| self.other_languages_shape())
                        {
                            return self.fail(pos, hint);
                        }
                        let value = self.expr()?;
                        if let Some(sign) = [":", "+:", "-:", "*:", "/:"]
                            .into_iter()
                            .find(|s| self.at_sign(s))
                        {
                            return self.set_field(pos, value, sign);
                        }
                        self.semicolon()?;
                        Some(Statement::Call(value))
                    }
                }
            }
        }
    }

    /// With `error` next: whether it's shaped like a `try`'s `error (string message) {`, so
    /// it's the word with that job rather than a name (`error: "";`).
    fn try_error_ahead(&self) -> bool {
        if self
            .peek_at(1)
            .is_none_or(|t| t.is_sign(";") || t.is_sign("{") || t.is_word("end"))
        {
            return true;
        }
        if !self.peek_at(1).is_some_and(|t| t.is_sign("(")) {
            return false;
        }
        let Some(j) = self.type_end(2) else {
            return self.peek_at(2).is_some_and(|t| t.is_sign(")"))
                && self.peek_at(3).is_some_and(|t| t.is_sign("{"));
        };
        matches!(self.peek_at(j).map(|t| &t.kind), Some(Kind::Word(_)))
            && self.peek_at(j + 1).is_some_and(|t| t.is_sign(")"))
    }

    /// With `word name` next, where neither is Cas's own: the mistake when `word` is another
    /// language's word, as in `class Pet { … }` or `let lives: 3;`. A declaration of a type
    /// the program made (`match m: new match;`) has a `:` after its name, and is left alone
    /// for words that can be a module's name.
    fn other_languages_head(&self, word: &str, name: &str) -> Option<String> {
        let declares = self.peek_at(2).is_some_and(|t| t.is_sign(":"));
        if is_other_languages_kind(word) {
            return if declares {
                None
            } else {
                other_languages_kind(word, name)
            };
        }
        // `public class Pet { … }`: the kind of thing matters more than the word in front.
        if is_other_languages_kind(name) && other_languages_word(word).is_some() {
            let real = match self.peek_at(2).map(|t| &t.kind) {
                Some(Kind::Word(n)) if !is_reserved(n) => n.as_str(),
                _ => "Pet",
            };
            return other_languages_kind(name, real);
        }
        if declares && matches!(word, "switch" | "match" | "case") {
            return None;
        }
        other_languages_word(word)
    }

    /// Whether what follows a word at the start of a statement looks like another language's
    /// statement (`else { … }`, `case 1:`, `while (x) { … }`) rather than a name in use
    /// (`self.hp: 3;`, `match(x);`, `var[0]: 1;`), which the checker looks up.
    fn other_languages_shape(&self) -> bool {
        match self.peek_at(1).map(|t| &t.kind) {
            None | Some(Kind::Word(_)) | Some(Kind::Sign("{" | "<")) => true,
            Some(Kind::Int(_) | Kind::Float(_) | Kind::Text(_) | Kind::Template(_)) => true,
            Some(Kind::Sign("(")) => {
                // What follows the matching `)`: a block or a word never follows a call.
                let mut depth = 0usize;
                let mut i = 1;
                while let Some(t) = self.peek_at(i) {
                    if t.is_sign("(") {
                        depth += 1;
                    } else if t.is_sign(")") {
                        depth -= 1;
                        if depth == 0 {
                            return self.peek_at(i + 1).is_some_and(|t| {
                                t.is_sign("{") || matches!(t.kind, Kind::Word(_))
                            });
                        }
                    }
                    i += 1;
                }
                false
            }
            _ => false,
        }
    }

    /// `print(value, value, …);`, with `print` already read.
    fn print(&mut self, pos: Pos) -> Option<Statement> {
        if !self.at_sign("(") {
            let at = self
                .peek()
                .filter(|t| t.pos.line == pos.line)
                .map_or(pos, |t| t.pos);
            return self.fail(
                at,
                "`print` needs brackets around what it shows: print(\"Hello\");",
            );
        }
        let args = self.arguments("print")?;
        let mut values = Vec::new();
        for arg in args {
            if let Some((name, at)) = arg.name {
                return self.fail(
                    at,
                    format!(
                        "`print` doesn't take named values: write print({name}) without `{name}:`."
                    ),
                );
            }
            values.push(arg.value);
        }
        self.semicolon()?;
        Some(Statement::Print { pos, values })
    }

    /// A type's word, next: `int`, or a mistake for one that isn't a type (yet).
    pub(super) fn type_word(&mut self, missing: &str) -> Option<(Type, Pos)> {
        self.nested(|parser| parser.type_word_inside(missing))
    }

    fn type_word_inside(&mut self, missing: &str) -> Option<(Type, Pos)> {
        let start = self.at;
        let (ty, pos) = self.type_word_read(missing)?;
        if self.at_sign("?") {
            let message = self.no_question_after_type(&ty, start);
            return self.fail(pos, message);
        }
        Some((ty, pos))
    }

    /// The mistake for `Node? next`, with the `?` next and the type starting at `start`: Cas
    /// has no `?` after a type (it's set aside in OPEN.md), as any value can be `nothing`. The
    /// fix is the same thing written without it, shaped by what follows.
    fn no_question_after_type(&self, ty: &Type, start: usize) -> String {
        let ty = ty.word();
        let name = match self.peek_at(1).map(|t| &t.kind) {
            Some(Kind::Word(n)) => Some(n.clone()),
            _ => None,
        };
        let after = self.peek_at(2);
        // `Array(int?)`: the type is an array's or a grid's items.
        let items_of = match start.checked_sub(2).map(|i| &self.tokens[i..start]) {
            Some([list, open]) if open.is_sign("(") => match &list.kind {
                Kind::Word(w) if w == "Array" || w == "Grid" => Some(w.clone()),
                _ => None,
            },
            _ => None,
        };
        let fix = match name {
            Some(name) if after.is_some_and(|t| t.is_sign("(")) => {
                format!(
                    "Write `method {ty} {name}( … ) {{ … }}`: a method can give back `nothing`."
                )
            }
            Some(name) if after.is_some_and(|t| t.is_sign(",") || t.is_sign(")")) => {
                format!("Write `{ty} {name}`: it can be given `nothing`.")
            }
            Some(name) if after.is_some_and(|t| t.is_word("in")) => {
                format!("Write `loop ({ty} {name} in …)`.")
            }
            Some(name) if self.in_data_shape => format!("Write `{ty} {name};`."),
            Some(name) => {
                let lock = start
                    .checked_sub(1)
                    .is_some_and(|i| self.tokens[i].is_word("lock"));
                let lock = if lock { "lock " } else { "" };
                // The value as written, when it's one word or number: `int lives: 3;`.
                let value = match (after, self.peek_at(3), self.peek_at(4)) {
                    (None, _, _) => "nothing".to_string(),
                    (Some(t), _, _) if t.is_sign(";") => "nothing".to_string(),
                    (Some(colon), Some(v), Some(end))
                        if colon.is_sign(":")
                            && end.is_sign(";")
                            && matches!(v.kind, Kind::Word(_) | Kind::Int(_) | Kind::Text(_)) =>
                    {
                        match &v.kind {
                            Kind::Text(text) if !text.contains(['"', '\\', '\n', '{']) => {
                                format!("\"{text}\"")
                            }
                            _ => v.shown(),
                        }
                    }
                    _ => "…".to_string(),
                };
                format!("Write `{lock}{ty} {name}: {value};`.")
            }
            None => match items_of {
                Some(list) => {
                    let one = if list == "Grid" {
                        "a square"
                    } else {
                        "an item"
                    };
                    format!("Write `{list}({ty})`: {one} can be `nothing`.")
                }
                None if self.peek_at(1).is_some_and(|t| t.is_sign("(")) => {
                    format!("Write `method {ty}( … )`, without the `?`.")
                }
                None => format!("Write `{ty}`, without the `?`."),
            },
        };
        format!("Cas has no `?` after a type yet: every value can already be `nothing`. {fix}")
    }

    fn type_word_read(&mut self, missing: &str) -> Option<(Type, Pos)> {
        let token = self.peek();
        let Some(Token {
            kind: Kind::Word(w),
            pos,
            ..
        }) = token
        else {
            let at = self.here();
            return self.fail(at, missing);
        };
        let pos = *pos;
        if w == "Kind" && self.peek_at(1).is_some_and(|t| t.is_sign("(")) {
            let message = self.old_kind_word();
            return self.fail(pos, message);
        }
        if let Some(ty) = Type::from_word(w) {
            self.at += 1;
            if w == "Array" || w == "Grid" {
                return self.items_type(w, ty, pos);
            }
            if w == "Blueprint" {
                return self.kind_type(pos);
            }
            return Some((ty, pos));
        }
        if w == "method" {
            return self.method_type().map(|ty| (ty, pos));
        }
        // `async method()`: a method that waits, kept as a value.
        if w == "async" && self.peek_at(1).is_some_and(|t| t.is_word("method")) {
            self.at += 1;
            return self.method_type().map(|ty| match ty {
                Type::Method(m) => {
                    let mut m = (*m).clone();
                    m.is_async = true;
                    (Type::Method(Rc::new(m)), pos)
                }
                other => (other, pos),
            });
        }
        let message = if is_later_word(w) {
            not_ready(w)
        } else if let Some(right) =
            capitals_of_cas_word(w).filter(|right| Type::from_word(right).is_some())
        {
            // `timer t: 2;` for `Timer`; but `Base` or `Print` may be the program's own module.
            format!("Cas doesn't know the type `{w}`. Capitals matter in names: write `{right}`.")
        } else if is_reserved(w) {
            missing.to_string()
        } else {
            // Any other name may be a state's or a module's: the checker looks for it.
            let name: std::rc::Rc<str> = w.as_str().into();
            if self.types_given_end(1).is_some() {
                return self.typed_use(name, pos);
            }
            self.at += 1;
            return Some((Type::Named(name), pos));
        };
        self.fail(pos, message)
    }

    /// `Pool(Bullet)`, with its name next: a module that takes types, given them.
    fn typed_use(&mut self, name: std::rc::Rc<str>, pos: Pos) -> Option<(Type, Pos)> {
        self.at += 2;
        let mut args = Vec::new();
        loop {
            let (ty, _) = self.type_word(&format!(
                "Write the types given `{name}` in its brackets, split by `,`: `{name}(Bullet)`."
            ))?;
            args.push(ty);
            if self.eat_sign(",") {
                continue;
            }
            self.eat_sign(")");
            break;
        }
        Some((
            Type::Typed(std::rc::Rc::new(crate::ast::TypedUse { name, args })),
            pos,
        ))
    }

    /// The items' type of `Array(int)` or `Grid(int)`, with `Array` or `Grid` already read.
    /// A plain `Array`, without brackets, holds values of any type.
    fn items_type(&mut self, word: &str, plain: Type, pos: Pos) -> Option<(Type, Pos)> {
        if !self.at_sign("(") {
            if word == "Grid" {
                let at = self.here();
                return self.fail(
                    at,
                    "A grid's type says what its squares hold, in brackets: `Grid(int)`.",
                );
            }
            return Some((plain, pos));
        }
        let open = self.next()?.pos;
        if self.at_sign(")") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "Write the type of the items between the brackets, like `{word}(int)`, or \
                     leave out the brackets for an `Array` that holds anything."
                ),
            );
        }
        let (inner, _) = self.type_word(&format!(
            "Write the items' type in the brackets: `{word}(int)`."
        ))?;
        if !self.eat_sign(")") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "The `(` on line {} isn't closed: write the items' type, then `)`, as in \
                     `{word}(int)`.",
                    open.line
                ),
            );
        }
        let inner = std::rc::Rc::new(inner);
        let ty = if word == "Grid" {
            Type::Grid(inner)
        } else {
            Type::Array(inner)
        };
        Some((ty, pos))
    }

    /// Whether a type and then a name start the statement: `Kind(Card) b`, not `Kind(x);`.
    pub(super) fn declares_ahead(&self) -> bool {
        self.type_end(0).is_some_and(|j| {
            matches!(self.peek_at(j), Some(Token { kind: Kind::Word(w), .. }) if !is_reserved(w))
        })
    }

    /// The mistake for `Kind(Card)`, with `Kind` next: `Blueprint`'s name before 0.24 (decision
    /// 177). The fix is built from what's written: the name in the brackets, and the value's
    /// name after them when there is one.
    fn old_kind_word(&self) -> String {
        let word_at = |i: usize| match self.peek_at(i).map(|t| &t.kind) {
            Some(Kind::Word(w)) if !is_reserved(w) => Some(w.clone()),
            _ => None,
        };
        let inner = word_at(2).unwrap_or_else(|| "Card".to_string());
        let closed = self.peek_at(3).is_some_and(|t| t.is_sign(")"));
        let fix = match word_at(4).filter(|_| closed) {
            Some(name) if self.peek_at(5).is_some_and(|t| t.is_sign(":")) => {
                format!("`Blueprint({inner}) {name}: …;`")
            }
            Some(name) => format!("`Blueprint({inner}) {name}`"),
            None => format!("`Blueprint({inner})`"),
        };
        format!("`Kind` is now written `Blueprint` (Cas 0.24): {fix}.")
    }

    /// `Blueprint`, or `Blueprint(Component)`, with `Blueprint` already read: the name of a module, any
    /// module, or one that fits `Component` (built on it, or able to do it).
    fn kind_type(&mut self, pos: Pos) -> Option<(Type, Pos)> {
        if !self.at_sign("(") {
            return Some((Type::Blueprint(None), pos));
        }
        let open = self.next()?.pos;
        let inner = match self.peek() {
            Some(Token {
                kind: Kind::Word(w),
                ..
            }) if !is_reserved(w) => w.clone(),
            _ => {
                let at = self.here();
                return self.fail(
                    at,
                    "A `Blueprint`'s brackets hold the module or ability every module it names must \
                     fit: `Blueprint(Component)`. Leave out the brackets for any module: `Blueprint`.",
                );
            }
        };
        self.at += 1;
        if self.at_sign("?") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "Cas has no `?` after a type yet: every value can already be `nothing`. \
                     Write `Blueprint({inner})`."
                ),
            );
        }
        if !self.eat_sign(")") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "The `(` on line {} isn't closed: write one module's or ability's name, then \
                     `)`, as in `Blueprint({inner})`.",
                    open.line
                ),
            );
        }
        Some((Type::Blueprint(Some(inner.as_str().into())), pos))
    }

    /// A method's type, with `method` next: `method int(int n)`, or `method(string who)` for
    /// one that gives nothing back.
    fn method_type(&mut self) -> Option<Type> {
        self.at += 1;
        let gives = if self.at_sign("(") {
            None
        } else {
            Some(
                self.type_word(
                    "A method's type is written like its head without a name: `method int(int n)`.",
                )?
                .0,
            )
        };
        if !self.at_sign("(") {
            let at = self.here();
            return self.fail(
                at,
                "A method's type has its values in brackets, each with its type and a name: \
                 `method int(int n)`.",
            );
        }
        let open = self.next()?.pos;
        let mut params = Vec::new();
        let mut names = Vec::new();
        if !self.eat_sign(")") {
            loop {
                let (ty, _) = self.type_word(
                    "Each value in a method's type needs its type and a name: `method int(int n)`.",
                )?;
                if self.at_word("in") {
                    // `loop (method( step in steps)`: the bracket was never closed.
                    let at = self.here();
                    return self.fail(
                        at,
                        format!(
                            "The `(` on line {} isn't closed: a method's type needs a `)` after \
                             its values, as in `loop (method() step in steps)`.",
                            open.line
                        ),
                    );
                }
                let (name, _) = self.new_name(&ty.word())?;
                if let Some(t) = self.peek().filter(|t| t.is_sign(":")) {
                    return self.fail(
                        t.pos,
                        "A method kept as a value has no default values: it's called with every \
                         value. Leave out the `:` and what follows it.",
                    );
                }
                params.push(ty);
                names.push(name);
                self.most_values(params.len(), "This method's type")?;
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
                         values.",
                        open.line
                    ),
                );
            }
        }
        Some(Type::Method(Rc::new(MethodType {
            is_async: false,
            params,
            names,
            gives,
        })))
    }

    /// With `method` next: whether this keeps a method as a value (`method int(int n) triple:
    /// …;`), rather than making one (`method int triple(int n) { … }`). It is when a name, not
    /// a `{`, follows the brackets.
    pub(super) fn method_value_ahead(&self) -> bool {
        // `method method int(int n) maker() { … }` makes a method that gives one back.
        if self.peek_at(1).is_some_and(|t| t.is_word("method")) {
            return false;
        }
        // The type it gives back, if any (`int`, `Array(int)`), then its values in brackets.
        let mut i = 1;
        if !self.peek_at(1).is_some_and(|t| t.is_sign("(")) {
            match self.type_end(1) {
                Some(j) => i = j,
                None => return false,
            }
        }
        if !self.peek_at(i).is_some_and(|t| t.is_sign("(")) {
            return false;
        }
        let mut depth = 0;
        loop {
            match self.peek_at(i) {
                Some(t) if t.is_sign("(") => depth += 1,
                Some(t) if t.is_sign(")") => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                Some(t) if t.is_sign("{") || t.is_sign(";") => return false,
                None => return false,
                _ => {}
            }
            i += 1;
        }
        matches!(self.peek_at(i + 1), Some(Token { kind: Kind::Word(w), .. }) if !is_reserved(w))
    }

    /// A new name, next: `lives`. `what` names what's being made, for mistakes.
    pub(super) fn new_name(&mut self, after: &str) -> Option<(String, Pos)> {
        match self.peek() {
            Some(Token {
                kind: Kind::Word(w),
                pos,
                ..
            }) => {
                if is_reserved(w) {
                    // Written as a name (`method end()`, `float end: 0;`), the word is passed
                    // over with the mistake, so skipping to the next statement doesn't stop at
                    // it: `end` there would be taken for the file's end.
                    let (at, message) = (*pos, super::own_word_as_name(w));
                    if self.peek_at(1).is_some_and(|n| {
                        n.pos.line == at.line
                            && ["(", ")", ":", ";", "{", ",", "=", "+:", "-:", "*:", "/:"]
                                .iter()
                                .any(|s| n.is_sign(s))
                    }) {
                        self.at += 1;
                    }
                    return self.fail(at, message);
                }
                self.at += 1;
                Some((w.clone(), *pos))
            }
            // `int[] scores` or `Array<int> scores`, as other languages write a list's type.
            Some(t)
                if t.is_sign("<")
                    || (t.is_sign("[") && self.peek_at(1).is_some_and(|n| n.is_sign("]"))) =>
            {
                let at = t.pos;
                let items = match (after, self.peek_at(1).map(|n| &n.kind)) {
                    (_, Some(Kind::Word(inner))) if t.is_sign("<") => inner.clone(),
                    ("Array" | "Grid", _) => "int".to_string(),
                    (ty, _) => ty.to_string(),
                };
                let kind = if after == "Grid" { "Grid" } else { "Array" };
                // The name after `[]` or `<int>`, when there is one.
                let name_at = if t.is_sign("<") { 3 } else { 2 };
                let name = match self.peek_at(name_at).map(|n| &n.kind) {
                    Some(Kind::Word(n)) if !is_reserved(n) => n.clone(),
                    _ => "scores".to_string(),
                };
                self.fail(
                    at,
                    format!(
                        "The type of what's inside goes in brackets after `{kind}`: \
                         `{kind}({items}) {name}: …;`."
                    ),
                )
            }
            _ => {
                let at = self.here();
                let example = match after {
                    "method" => "`method greet() { … }`".to_string(),
                    "state" => "`state Mood = [Calm, Angry];`".to_string(),
                    "module" => "`module Dog { … }`".to_string(),
                    "ability" => "`ability Hittable { … }`".to_string(),
                    "assembly" => "`assembly House { … }`".to_string(),
                    "data" => "`data Move { float speed; }`".to_string(),
                    "event" => "`event Opened();`".to_string(),
                    ty => format!("`{ty} lives: …;`"),
                };
                self.fail(
                    at,
                    format!("A name is missing after `{after}`. Give it one, as in {example}."),
                )
            }
        }
    }

    /// `int lives: 3`, with `lock` already read when there is one. No `;`.
    fn declaration(&mut self, pos: Pos, lock: bool) -> Option<Declare> {
        if lock && self.peek_at(1).is_some_and(|t| t.is_sign(":")) {
            let at = self.here();
            return self.fail(
                at,
                "`lock` goes in front of a new variable's type: `lock int maxLives: 3;`. A \
                 variable can only be locked where it's made.",
            );
        }
        let (ty, ty_pos) = self.type_word(if lock {
            "`lock` goes in front of a variable's type: `lock int maxLives: 3;`."
        } else {
            "A type is missing here, as in `int lives: 3;`."
        })?;
        let (name, name_pos) = self.new_name(&ty.word())?;
        match self.peek() {
            Some(t) if t.is_sign(":") => self.at += 1,
            Some(t) if t.is_sign("=") => {
                return self.fail(
                    t.pos,
                    format!(
                        "Values are set with `:`, not `=`: `{} {name}: …;`.",
                        ty.word()
                    ),
                );
            }
            Some(t) if t.is_sign("(") => {
                return self.fail(
                    pos,
                    format!(
                        "A method is written with `method` in front: `method {} {name}( … ) {{ … }}`.",
                        ty.word()
                    ),
                );
            }
            _ => {
                let at = self.here();
                return self.fail(
                    at,
                    format!(
                        "`{name}` needs a value to start with: `{} {name}: …;`. For no value yet, \
                         write `{} {name}: nothing;`.",
                        ty.word(),
                        ty.word()
                    ),
                );
            }
        }
        let value = self.expr()?;
        Some(Declare {
            pos,
            lock,
            ty,
            ty_pos,
            name,
            name_pos,
            value,
        })
    }

    pub(super) fn declare(&mut self, pos: Pos, lock: bool) -> Option<Declare> {
        let declare = self.declaration(pos, lock)?;
        self.semicolon()?;
        Some(declare)
    }

    /// `lives: 2;`, `lives +: 1;` or `lives -: 1;`.
    pub(super) fn set(&mut self, pos: Pos) -> Option<Statement> {
        let statement = self.change(pos)?;
        self.semicolon()?;
        Some(statement)
    }

    /// `lives: 2`, `lives +: 1` or a method call, without the `;`: what can change a counting
    /// loop's variable, and the start of a plain statement.
    fn change(&mut self, pos: Pos) -> Option<Statement> {
        let is_set = matches!(self.peek_at(1), Some(t) if t.is_sign(":") || ["+:", "-:", "*:", "/:"].iter().any(|s| t.is_sign(s)));
        if !is_set {
            let value = self.expr()?;
            return Some(Statement::Call(value));
        }
        let Some(Kind::Word(name)) = self.next().map(|t| &t.kind) else {
            return self.fail(pos, "A name is missing here.");
        };
        let sign = self.next().map_or(":", |t| match t.kind {
            Kind::Sign(s) => s,
            _ => ":",
        });
        let value = self.expr()?;
        let (value, short) = match sign {
            ":" => (value, None),
            sign => {
                let op = crate::ast::short_sign(sign);
                let left = Expr::new(ExprKind::Name(name.clone()), pos);
                let whole = Expr::new(
                    ExprKind::Binary {
                        sign: op,
                        left: Box::new(left),
                        right: Box::new(value),
                    },
                    pos,
                );
                (whole, Some(sign))
            }
        };
        Some(Statement::Set {
            pos,
            name: name.clone(),
            value,
            short,
        })
    }

    /// `pet.name: "Bo";` or `pet.hp +: 1;`, with the field already read and `sign` next.
    fn set_field(&mut self, pos: Pos, target: Expr, sign: &'static str) -> Option<Statement> {
        if !matches!(target.kind, ExprKind::Field { .. } | ExprKind::Index { .. }) {
            let at = self.here();
            let shown = crate::ast::shown(&target);
            return self.fail(
                at,
                format!(
                    "Only a variable, a module's field or an array's item can be given a value, \
                     and `{shown}` is none of them. To keep what it gives, make a variable: \
                     `int kept: {shown};`."
                ),
            );
        }
        self.at += 1;
        let value = self.expr()?;
        self.semicolon()?;
        if matches!(target.kind, ExprKind::Index { .. }) {
            return Some(Statement::SetIndex {
                pos,
                target,
                value,
                short: (sign != ":").then_some(sign),
            });
        }
        Some(Statement::SetField {
            pos,
            target,
            value,
            short: (sign != ":").then_some(sign),
        })
    }

    /// `is … ? then { } or is … ? then { } or { }`
    fn question(&mut self, pos: Pos) -> Option<Statement> {
        let mut asks = Vec::new();
        let mut otherwise = None;
        self.at += 1;
        loop {
            let question = self.expr()?;
            self.question_mark()?;
            let block = self.block("`then` is followed by a block in braces: `then { … }`.")?;
            asks.push((question, block));
            self.semicolon_before("or", "question", "`} or { … }`");
            if !self.at_word("or") {
                break;
            }
            self.at += 1;
            if self.at_word("is") {
                self.at += 1;
                continue;
            }
            if self.at_sign("{") {
                otherwise = Some(self.block("")?);
                break;
            }
            let at = self.here();
            return self.fail(
                at,
                "After `or`, write another question (`or is … ? then { … }`), or a block for \
                 when every question said no (`or { … }`).",
            );
        }
        Some(Statement::Question {
            pos,
            asks,
            otherwise,
        })
    }

    /// The `? then` after a question.
    fn question_mark(&mut self) -> Option<()> {
        match self.peek() {
            Some(t) if t.is_sign("?") => self.at += 1,
            Some(t) if t.is_word("then") => {
                return self.fail(
                    t.pos,
                    "A question ends with `?` before `then`: `is lives == 0? then { … }`.",
                );
            }
            Some(t) if t.pos.line == self.after_last().line => {
                let message = super::values::unexpected(t).unwrap_or_else(|| {
                    "A question ends with `?`: `is lives == 0? then { … }`.".to_string()
                });
                return self.fail(t.pos, message);
            }
            _ => {
                let at = self.after_last();
                return self.fail(at, "A question ends with `?`: `is lives == 0? then { … }`.");
            }
        }
        if !self.at_word("then") {
            let at = self.here();
            return self.fail(
                at,
                "Write `then` after the `?`: `is lives == 0? then { … }`.",
            );
        }
        self.at += 1;
        Some(())
    }

    /// Every kind of `loop`.
    fn repeat(&mut self, pos: Pos) -> Option<Statement> {
        self.at += 1;
        let missing = "A loop's block goes in braces: `loop 3 { … }`.";
        let kind = if self.at_sign("{") {
            LoopKind::Forever
        } else if self.at_sign("(") {
            self.loop_brackets()?
        } else {
            LoopKind::Times(self.expr()?)
        };
        let body = self.block(missing)?;
        Some(Statement::Loop { pos, kind, body })
    }

    /// What's in a loop's brackets: a question, counting, or what to go through with `in`.
    fn loop_brackets(&mut self) -> Option<LoopKind> {
        let open = self.next()?.pos;
        // A type and a name start a loop's own variable: `int i: 0; …` or `int s in …`.
        let name_at = self.type_end(0).filter(|&j| {
            matches!(self.peek_at(j), Some(Token { kind: Kind::Word(w), .. }) if !is_reserved(w))
        });
        let after = name_at.and_then(|j| self.peek_at(j + 1));
        let first_is_type = matches!(self.peek().map(|t| &t.kind),
            Some(Kind::Word(w)) if Type::from_word(w).is_some());
        // A method's type can only start a loop's variable, so its mistakes are found there.
        let method_first = self.at_word("method")
            || (self.at_word("async") && self.peek_at(1).is_some_and(|t| t.is_word("method")));
        let kind = match after {
            _ if method_first => self.loop_vars()?,
            // `loop (key k int v in …)`, with a `,` missing, is pointed out on the way.
            Some(t)
                if t.is_word("in")
                    || t.is_sign(",")
                    || (first_is_type && matches!(t.kind, Kind::Word(_))) =>
            {
                self.loop_vars()?
            }
            Some(t) if t.is_sign(":") && first_is_type => {
                let start_pos = self.peek()?.pos;
                let start = self.declaration(start_pos, false)?;
                self.counting_semicolon()?;
                let keep_going = self.expr()?;
                self.counting_semicolon()?;
                let change_pos = self.peek().map_or(self.after_last(), |t| t.pos);
                let change = self.change(change_pos)?;
                LoopKind::Count {
                    start: Box::new(start),
                    keep_going,
                    change: Box::new(change),
                }
            }
            _ => LoopKind::While(self.expr()?),
        };
        if !self.eat_sign(")") {
            let at = self.here();
            let message = match self.peek() {
                Some(t) if t.pos.line == at.line => super::values::unexpected(t),
                _ => None,
            };
            return self.fail(
                at,
                message.unwrap_or_else(|| {
                    format!(
                        "The `(` of the loop on line {} isn't closed: it needs a `)`.",
                        open.line
                    )
                }),
            );
        }
        Some(kind)
    }

    /// A loop's variables, `in`, and what to go through: `key k, int v in prices`.
    fn loop_vars(&mut self) -> Option<LoopKind> {
        let mut vars = Vec::new();
        loop {
            let (ty, ty_pos) = self.type_word(
                "A loop's variable starts with its type: `loop (int i in 0..9)` or \
                 `loop (int s in scores)`.",
            )?;
            if self.at_word("in") {
                let at = self.here();
                return self.fail(
                    at,
                    format!(
                        "The loop's variable needs a name after its type: `loop ({} item in …)`.",
                        ty.word()
                    ),
                );
            }
            let (name, name_pos) = self.new_name(&ty.word())?;
            vars.push(LoopVar {
                ty,
                ty_pos,
                name,
                name_pos,
                checked: false,
            });
            if self.eat_sign(",") {
                continue;
            }
            if self.at_word("in") {
                self.at += 1;
                break;
            }
            let at = self.here();
            return self.fail(
                at,
                "A loop's variables are split by `,`, then `in` and what to go through: \
                 `loop (key k, int price in prices)`.",
            );
        }
        let over = self.expr()?;
        Some(LoopKind::In { vars, over })
    }

    fn counting_semicolon(&mut self) -> Option<()> {
        if self.eat_sign(";") {
            return Some(());
        }
        let at = self.here();
        self.fail(
            at,
            "Counting has three parts split by `;`: `loop (int i: 0; i < 10; i +: 1) { … }`.",
        )
    }

    /// `method int doubleIt(int value) { … }`
    pub(super) fn method(&mut self, pos: Pos) -> Option<Statement> {
        let mut m = self.method_head(pos)?;
        m.body = self.block(&format!(
            "A method's insides go in braces: `method {}( … ) {{ … }}`.",
            m.name
        ))?;
        Some(Statement::Method(m))
    }

    /// A method's head, `method int doubleIt(int value)`, with `method` next: everything but its
    /// body, which is left empty.
    pub(super) fn method_head(&mut self, pos: Pos) -> Option<Method> {
        self.at += 1;
        let first = self.peek();
        let second = self
            .type_end(0)
            .map_or(self.peek_at(1), |j| self.peek_at(j));
        let gives = match (first.map(|t| &t.kind), second) {
            (Some(Kind::Word(w)), Some(t)) if t.is_sign("(") && Type::from_word(w).is_some() => {
                return self.fail(
                    pos,
                    format!(
                        "A method needs a name after the type it gives back: \
                         `method {w} total() {{ … }}`. To keep a method as a value, give the \
                         variable a name after the brackets: `method {w}(int n) rule: …;`."
                    ),
                );
            }
            (Some(Kind::Word(w)), Some(_)) if w == "method" => {
                Some(self.type_word("A type is missing here, as in `method int total() { … }`.")?)
            }
            (
                Some(Kind::Word(_)),
                Some(Token {
                    kind: Kind::Word(_),
                    ..
                }),
            ) => Some(self.type_word("A type is missing here, as in `method int total() { … }`.")?),
            _ => None,
        };
        let (name, name_pos) = self.new_name("method")?;
        if !self.at_sign("(") {
            let at = self.here();
            return self.fail(
                at,
                format!("A method's values go in brackets after its name, even when it has none: `method {name}() {{ … }}`."),
            );
        }
        let open = self.next()?.pos;
        let mut params = Vec::new();
        if !self.eat_sign(")") {
            loop {
                params.push(self.param()?);
                self.most_values(params.len(), "This method")?;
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
                        "The `(` of `{name}` on line {} isn't closed: it needs a `)`, with a `,` \
                         between its values.",
                        open.line
                    ),
                );
            }
        }
        let close = self.after_last();
        Some(Method {
            pos,
            is_async: false,
            private: false,
            is_static: false,
            name,
            name_pos,
            gives,
            params,
            body: Block {
                statements: Vec::new(),
                close,
            },
        })
    }

    /// One of a method's values: `int damage`, or `int damage: 1` with a default.
    pub(super) fn param(&mut self) -> Option<Param> {
        if let (
            Some(Token {
                kind: Kind::Word(w),
                pos,
                ..
            }),
            Some(next),
        ) = (self.peek(), self.peek_at(1))
        {
            if (next.is_sign(",") || next.is_sign(")") || next.is_sign(":"))
                && Type::from_word(w).is_none()
            {
                return self.fail(
                    *pos,
                    format!("Each of a method's values needs its type in front: `int {w}`."),
                );
            }
        }
        let (ty, ty_pos) =
            self.type_word("Each of a method's values needs its type and name: `int damage`.")?;
        let (name, pos) = self.new_name(&ty.word())?;
        let default = if self.eat_sign(":") {
            Some(self.expr()?)
        } else {
            None
        };
        Some(Param {
            ty,
            ty_pos,
            name,
            pos,
            default,
        })
    }
}

/// The mistake for `private` or `static` outside a module, where it means nothing.
pub(super) fn marks_outside_module(word: &str) -> String {
    if word == "private" {
        "`private` goes in front of a module's field or method, to keep it to the module's own \
         code: `private int rage: 0;` inside the module. Take it out here: anything else is \
         its file's own already, and only `export` shares it with other files."
            .to_string()
    } else {
        "`static` goes in front of a module's field or method, for one value or method shared by \
         every module made from it: `static int count: 0;` inside the module. Take it out here."
            .to_string()
    }
}

/// A word with a capital first letter: `loop` → `Loop`, for example names like `myLoop`.
pub(super) fn capitalised(word: &str) -> String {
    let mut letters = word.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}
