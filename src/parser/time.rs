//! Reacting over time: `update`, `enter` and `exit` in modules, events (`event`, `send`,
//! `link`, `unlink`), waiting (`async`, `wait`, `await`, `all`, `first`), timers (`after`,
//! `every`) and `tween`.

use super::Parser;
use crate::ast::{
    EventDef, Expr, ExprKind, LinkDef, Reaction, ReactionKind, Statement, TweenDef, TweenTimes,
    WaitKind,
};
use crate::mistake::Pos;
use crate::token::{Kind, Token};

/// The ways a tween can slide, in the order the rulebook names them.
pub const EASES: &[&str] = &["Linear", "In", "Out", "InOut", "Bounce", "Elastic", "Back"];

impl<'t> Parser<'t, '_> {
    /// `update Calm { … }`, `update { … }`, `enter Fighting { … }` or `exit Fighting { … }`,
    /// with the word next.
    pub(super) fn reaction(&mut self, kind: ReactionKind) -> Option<Reaction> {
        let word = kind.word();
        let pos = self.next()?.pos;
        let (path, path_pos) = if self.at_sign("{") {
            (Vec::new(), pos)
        } else {
            self.option_path(&format!(
                "`{word}` names one of the module's options, then its block: `{word} Calm {{ … }}`."
            ))?
        };
        let shown = if path.is_empty() {
            word.to_string()
        } else {
            format!("{word} {}", path.join("."))
        };
        let body = self.block(&format!(
            "`{shown}`'s code goes in braces: `{shown} {{ … }}`."
        ))?;
        Some(Reaction {
            pos,
            kind,
            path,
            path_pos,
            body,
        })
    }

    /// `event Opened();` or `event Hit(int damage);`, with `event` next.
    pub(super) fn event_def(&mut self) -> Option<EventDef> {
        let pos = self.next()?.pos;
        let (name, name_pos) = self.new_name("event")?;
        if !self.at_sign("(") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "An event's values go in brackets after its name, even when it has none: \
                     `event {name}();`."
                ),
            );
        }
        let open = self.next()?.pos;
        let mut params = Vec::new();
        if !self.eat_sign(")") {
            loop {
                let param = self.param()?;
                if let Some(default) = &param.default {
                    return self.fail(
                        default.pos,
                        format!(
                            "An event's values have no defaults: `send` gives every one. Leave \
                             out `: …` after `{}`.",
                            param.name
                        ),
                    );
                }
                params.push(param);
                self.most_values(params.len(), "This event")?;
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
        if self.at_sign("{") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "An event has no code of its own: it only says that something happened. End \
                     it with `;` (`event {name}();`), and link methods to it to make things \
                     happen."
                ),
            );
        }
        self.semicolon()?;
        Some(EventDef {
            pos,
            name,
            name_pos,
            params,
        })
    }

    /// `send Opened();` or `send Hit(5);`, with `send` next.
    pub(super) fn send(&mut self) -> Option<Statement> {
        let pos = self.next()?.pos;
        let Some(Token {
            kind: Kind::Word(name),
            pos: name_pos,
            ..
        }) = self.peek()
        else {
            let at = self.here();
            return self.fail(
                at,
                "`send` names the event, then its values in brackets: `send Opened();`.",
            );
        };
        let (name, name_pos) = (name.clone(), *name_pos);
        self.at += 1;
        if name == "self" && self.at_sign(".") {
            // `send self.Died();`: a module only ever sends its own events, so `self.` adds
            // nothing.
            let event = match self.peek_at(1).map(|t| &t.kind) {
                Some(Kind::Word(event)) => event.clone(),
                _ => "Opened".to_string(),
            };
            return self.fail(
                name_pos,
                format!(
                    "A module only sends its own events, so `send` names the event alone, \
                     without `self.`: `send {event}( … );`."
                ),
            );
        }
        if self.at_sign(".") {
            return self.fail(
                name_pos,
                format!(
                    "A module sends only its own events, from inside its methods: write \
                     `send Event();` in one of `{name}`'s methods, and call that method on \
                     `{name}`."
                ),
            );
        }
        if !self.at_sign("(") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "`send` gives the event's values in brackets, even when it has none: \
                     `send {name}();`."
                ),
            );
        }
        let args = self.arguments(&name)?;
        self.semicolon()?;
        Some(Statement::Send {
            pos,
            name,
            name_pos,
            args,
            wide: false,
        })
    }

    /// `link front.Opened: alarm.ring;` or `unlink front.Opened: alarm.ring;`, with the word
    /// next.
    pub(super) fn link(&mut self, unlink: bool) -> Option<LinkDef> {
        let word = if unlink { "unlink" } else { "link" };
        let pos = self.next()?.pos;
        let example = format!("`{word} front.Opened: alarm.ring;`");
        if self.at_sign(";") || self.at_sign(":") {
            let at = self.here();
            return self.fail(
                at,
                format!("`{word}` names an event, then `:` and a method: {example}."),
            );
        }
        let event = self.tools()?;
        if !self.eat_sign(":") {
            let at = self.here();
            let message = match self.peek() {
                Some(t) if t.is_word("to") || t.is_word("from") => format!(
                    "Cas writes `:` between the event and the method, not `{}`: {example}.",
                    t.shown()
                ),
                _ => format!("`{word}` needs `:` between the event and the method: {example}."),
            };
            return self.fail(at, message);
        }
        if self.at_sign(";") {
            let at = self.here();
            return self.fail(
                at,
                format!("After the `:`, name the method to run: {example}."),
            );
        }
        let method = self.tools()?;
        self.semicolon()?;
        Some(LinkDef {
            pos,
            unlink,
            event,
            method,
            found: None,
        })
    }

    /// `wait 2;`, or `wait { is hp <= 0? }` with `or after 5;` if it has a time limit, with
    /// `wait` next.
    pub(super) fn wait(&mut self) -> Option<Statement> {
        let pos = self.next()?.pos;
        if !self.at_sign("{") {
            if self.at_sign(";") {
                let at = self.here();
                return self.fail(
                    at,
                    "`wait` says how long, in seconds (`wait 2;`), or what to wait for, in \
                     braces: `wait { is hp <= 0? }`.",
                );
            }
            let seconds = self.expr()?;
            self.semicolon()?;
            return Some(Statement::Wait {
                pos,
                kind: WaitKind::Seconds(seconds),
            });
        }
        let open = self.next()?.pos;
        let example = "`wait { is hp <= 0? }`";
        if !self.at_word("is") {
            let at = self.here();
            return self.fail(
                at,
                format!("Inside `wait {{ }}` goes a question, with `is` and `?`: {example}."),
            );
        }
        self.at += 1;
        let question = self.fallback()?;
        if !self.eat_sign("?") {
            let at = self.here();
            return self.fail(
                at,
                format!("The question in `wait {{ }}` ends with `?`: {example}."),
            );
        }
        if self.at_word("then") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "`wait {{ }}` holds only the question: the code after it runs once the answer \
                     is yes. Take out `then`: {example}."
                ),
            );
        }
        if !self.eat_sign("}") {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "The `{{` of `wait` on line {} isn't closed: write the question, then `}}`, \
                     as in {example}.",
                    open.line
                ),
            );
        }
        self.semicolon_before("or", "`wait`", "`wait { … } or after 5;`");
        let limit = if self.at_word("or") {
            self.at += 1;
            if !self.at_word("after") {
                let at = self.here();
                return self.fail(
                    at,
                    format!(
                        "After `wait {{ … }} or`, write `after` and the most seconds to wait: \
                         `wait {{ is {}? }} or after 5;`.",
                        crate::ast::shown(&question)
                    ),
                );
            }
            self.at += 1;
            let limit = self.expr()?;
            self.semicolon()?;
            Some(limit)
        } else {
            None
        };
        Some(Statement::Wait {
            pos,
            kind: WaitKind::Until {
                question,
                limit,
                timeless: false,
            },
        })
    }

    /// `await …;` as a statement, with `await` next: `await gate.open();`, `await opening;`,
    /// `await all(a, b);` or `await tween …;`.
    pub(super) fn await_statement(&mut self, pos: Pos) -> Option<Statement> {
        if self.peek_at(1).is_some_and(|t| t.is_word("tween")) {
            self.at += 1;
            return self.tween(pos, true);
        }
        let value = self.expr()?;
        self.semicolon()?;
        Some(Statement::Call(value))
    }

    /// `await` and what it waits for, as a value, with `await` next.
    pub(super) fn await_value(&mut self) -> Option<Expr> {
        let pos = self.next()?.pos;
        if self.at_word("tween") {
            return self.fail(
                pos,
                "`await tween …` is a statement on its own line, and gives no value: \
                 `await tween hp: 0 over 2;`.",
            );
        }
        if self.at_sign(";") || self.peek().is_none() {
            let at = self.here();
            return self.fail(
                at,
                "`await` names what to wait for: `await gate.open();` or `await opening;`.",
            );
        }
        let inner = self.tools()?;
        Some(Expr::new(ExprKind::Await(Box::new(inner)), pos))
    }

    /// `all(a, b)` or `first(a, b)`, with the word next.
    pub(super) fn together(&mut self, first: bool) -> Option<Expr> {
        let word = if first { "first" } else { "all" };
        let pos = self.peek()?.pos;
        self.at += 1;
        if !self.at_sign("(") {
            return self.fail(
                pos,
                format!(
                    "`{word}` names the tasks to wait for in brackets, after `await`: \
                     `await {word}(openA, openB);`."
                ),
            );
        }
        let args = self.arguments(word)?;
        let mut tasks = Vec::new();
        for arg in args {
            if let Some((name, at)) = arg.name {
                return self.fail(
                    at,
                    format!("`{word}` doesn't take named values: leave out `{name}:`."),
                );
            }
            tasks.push(arg.value);
        }
        Some(Expr::new(ExprKind::Together { first, tasks }, pos))
    }

    /// `after 2 { … }` or `every 0.5 { … }`, with the word next.
    pub(super) fn timer(&mut self, every: bool) -> Option<Expr> {
        let word = if every { "every" } else { "after" };
        let pos = self.next()?.pos;
        if self.at_sign("{") || self.at_sign(";") {
            let at = self.here();
            return self.fail(
                at,
                format!("`{word}` says how many seconds, then its block: `{word} 2 {{ … }}`."),
            );
        }
        let seconds = self.fallback()?;
        let body = self.block(&format!(
            "`{word}`'s code goes in braces after the seconds: `{word} 2 {{ … }}`."
        ))?;
        Some(Expr::new(
            ExprKind::Timer {
                every,
                seconds: Box::new(seconds),
                body,
            },
            pos,
        ))
    }

    /// `tween hp: 0 over 2 ease Ease.Out;`, with `tween` next and `await` (if any) read.
    pub(super) fn tween(&mut self, pos: Pos, wait: bool) -> Option<Statement> {
        let t = self.tween_parts(pos, wait)?;
        self.semicolon()?;
        Some(Statement::Tween(t))
    }

    /// `tween door.at: [0, 5, 0] over 1.5` as a value, kept in a `Tween`, with `tween` next.
    pub(super) fn tween_value(&mut self) -> Option<Expr> {
        let pos = self.peek()?.pos;
        let t = self.tween_parts(pos, false)?;
        Some(Expr::new(ExprKind::Tween(Box::new(t)), pos))
    }

    /// A tween's parts, with `tween` next: what slides, where to, `over`, then `ease`,
    /// `back and forth`, and `repeat 3` or `forever`, each if it's there.
    fn tween_parts(&mut self, pos: Pos, wait: bool) -> Option<TweenDef> {
        self.at += 1;
        let example = "`tween hp: 0 over 2;`";
        if self.at_sign(":") || self.at_sign(";") {
            let at = self.here();
            return self.fail(
                at,
                format!("`tween` names the value to slide, then `:` and where it goes: {example}."),
            );
        }
        let target = self.tools()?;
        if !self.eat_sign(":") {
            let at = self.here();
            return self.fail(
                at,
                format!("`tween` needs `:` between the value and where it slides to: {example}."),
            );
        }
        let value = self.fallback()?;
        if !self.at_word("over") {
            let at = self.here();
            return self.fail(
                at,
                format!("`tween` needs `over` and the seconds it takes: {example}."),
            );
        }
        self.at += 1;
        let over = self.fallback()?;
        let ease = if self.at_word("ease") {
            self.at += 1;
            Some(self.ease()?)
        } else {
            None
        };
        let back = if self.at_word("back") {
            let at = self.here();
            self.at += 1;
            if !(self.eat_word("and") && self.eat_word("forth")) {
                let here = self.here();
                return self.fail(
                    here,
                    "A tween that slides there and back is written `back and forth`: \
                     `tween bob.y: 1 over 0.8 back and forth forever;`.",
                );
            }
            Some(at)
        } else {
            None
        };
        let times = if self.at_word("repeat") {
            let at = self.here();
            self.at += 1;
            if self.at_sign(";") || self.peek().is_none() {
                let here = self.here();
                return self.fail(
                    here,
                    "`repeat` says how many times the tween slides in all: \
                     `tween light.glow: 1 over 0.2 back and forth repeat 3;`.",
                );
            }
            TweenTimes::Repeat(self.fallback()?, at)
        } else if self.at_word("forever") {
            let at = self.here();
            self.at += 1;
            TweenTimes::Forever(at)
        } else {
            TweenTimes::Once
        };
        if self.at_word("back") || self.at_word("ease") {
            let at = self.here();
            return self.fail(
                at,
                "A tween's parts go in this order: `over`, then `ease`, then `back and forth`, \
                 then `repeat` or `forever`: \
                 `tween bob.y: 1 over 0.8 ease Ease.InOut back and forth forever;`.",
            );
        }
        Some(TweenDef {
            pos,
            wait,
            target,
            value,
            over,
            ease,
            back,
            times,
        })
    }

    /// `Ease.Out`, with `Ease` next.
    fn ease(&mut self) -> Option<(String, Pos)> {
        let options = EASES
            .iter()
            .map(|e| format!("`Ease.{e}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let wrong = |at| (at, format!("After `ease`, write how it slides: {options}."));
        if !self.at_word("Ease") || !self.peek_at(1).is_some_and(|t| t.is_sign(".")) {
            let (at, message) = wrong(self.here());
            return self.fail(at, message);
        }
        self.at += 2;
        match self.peek() {
            Some(Token {
                kind: Kind::Word(name),
                pos,
                ..
            }) if EASES.contains(&name.as_str()) => {
                self.at += 1;
                Some((name.clone(), *pos))
            }
            Some(Token {
                kind: Kind::Word(name),
                pos,
                ..
            }) => {
                let pos = *pos;
                let message = match EASES.iter().find(|e| e.eq_ignore_ascii_case(name)) {
                    Some(close) => format!(
                        "There's no `Ease.{name}`. Capitals matter in names: write `Ease.{close}`."
                    ),
                    None => format!("There's no `Ease.{name}`. The ways to slide are {options}."),
                };
                self.fail(pos, message)
            }
            _ => {
                let (at, message) = wrong(self.here());
                self.fail(at, message)
            }
        }
    }

    /// `async method …`, with `async` next.
    pub(super) fn async_method(&mut self, pos: Pos) -> Option<Statement> {
        if !self.peek_at(1).is_some_and(|t| t.is_word("method")) {
            return self.fail(
                pos,
                "`async` goes in front of `method`, for a method that waits: \
                 `async method openForAWhile() { … }`.",
            );
        }
        self.at += 1;
        // `async method() step: walk;`: an async method kept as a value.
        if self.method_value_ahead() {
            self.at -= 1;
            return self.declare(pos, false).map(Statement::Declare);
        }
        let start = self.peek()?.pos;
        match self.method(start)? {
            Statement::Method(mut m) => {
                m.is_async = true;
                m.pos = pos;
                Some(Statement::Method(m))
            }
            other => Some(other),
        }
    }
}
