//! States: `state Mood = [Calm, Angry];`, `check mood { when Calm { … } }`, and the one-line
//! check `mood is? Calm: "relaxed" | Angry: "furious"`.

use super::Parser;
use crate::ast::{
    shown, Block, Branch, Case, Expr, ExprKind, OptionDef, StateDef, Statement, When,
};
use crate::mistake::Pos;
use crate::token::{Kind, Token};
use crate::words::is_reserved;

impl<'t> Parser<'t, '_> {
    /// `state GameState = [MainMenu, ActiveGame [Exploration, Combat]];`
    pub(super) fn state(&mut self, pos: Pos) -> Option<Statement> {
        // `state: …` (a module's own state) was read as a change before coming here.
        self.at += 1;
        let (name, name_pos) = self.new_name("state")?;
        match self.peek() {
            Some(t) if t.is_sign("=") => self.at += 1,
            Some(t) if t.is_sign(":") => {
                return self.fail(
                    t.pos,
                    format!(
                        "A state's options are given with `=`, the one place Cas uses it: \
                         `state {name} = [ … ];`."
                    ),
                );
            }
            Some(t) if t.is_sign("[") => {
                return self.fail(
                    t.pos,
                    format!("Write `=` before a state's options: `state {name} = [ … ];`."),
                );
            }
            _ => {
                let at = self.here();
                return self.fail(
                    at,
                    format!("A state is a list of options: `state {name} = [Calm, Angry];`."),
                );
            }
        }
        let options = self.options(&name)?;
        self.semicolon()?;
        Some(Statement::State(StateDef {
            pos,
            name,
            name_pos,
            options,
        }))
    }

    /// `[A, B [C, D]]`, with the `[` next. `outer` names what the options are in, for mistakes.
    fn options(&mut self, outer: &str) -> Option<Vec<OptionDef>> {
        self.nested(|parser| parser.options_inside(outer))
    }

    fn options_inside(&mut self, outer: &str) -> Option<Vec<OptionDef>> {
        let Some(open) = self.peek().filter(|t| t.is_sign("[")).map(|t| t.pos) else {
            let at = self.here();
            return self.fail(
                at,
                "A state's options go in `[ ]`, split by `,`: `state Mood = [Calm, Angry];`.",
            );
        };
        self.at += 1;
        let mut options = Vec::new();
        loop {
            if self.eat_sign("]") {
                if options.is_empty() {
                    let message = format!(
                        "`{outer}` has no options in its `[ ]`. Write at least one, like \
                         `[Calm, Angry]`, or leave out the `[ ]` for an option with none inside."
                    );
                    return self.fail(open, message);
                }
                return Some(options);
            }
            let (name, pos) = match self.peek() {
                Some(Token {
                    kind: Kind::Word(w),
                    pos,
                    ..
                }) if !is_reserved(w) => (w.clone(), *pos),
                Some(Token {
                    kind: Kind::Word(w),
                    pos,
                    ..
                }) => {
                    let message = format!(
                        "`{w}` is one of Cas's own words, so it can't be an option's name. Give \
                         the option another name."
                    );
                    let at = *pos;
                    // `[Calm, end]`: passed over with the mistake, so skipping on never takes
                    // it for the file's `end`.
                    if self.peek_at(1).is_some_and(|n| {
                        n.pos.line == at.line && [",", "]", "["].iter().any(|s| n.is_sign(s))
                    }) {
                        self.at += 1;
                    }
                    return self.fail(at, message);
                }
                Some(t) if t.pos.line == open.line || t.pos.line == self.after_last().line => {
                    let message = if t.is_sign(";") || t.is_word("end") {
                        format!(
                            "The `[` on line {} isn't closed: it needs a `]` after the last \
                             option.",
                            open.line
                        )
                    } else {
                        format!(
                            "An option's name goes here: a state's options are names split by \
                             `,`, like `[Calm, Angry]`. `{}` isn't a name.",
                            t.shown()
                        )
                    };
                    return self.fail(t.pos, message);
                }
                _ => {
                    let at = self.here();
                    return self.fail(
                        at,
                        format!(
                            "The `[` on line {} isn't closed: it needs a `]` after the last option.",
                            open.line
                        ),
                    );
                }
            };
            self.at += 1;
            let inner = if self.at_sign("[") {
                self.options(&name)?
            } else {
                Vec::new()
            };
            options.push(OptionDef { name, pos, inner });
            if self.eat_sign(",") || self.at_sign("]") {
                continue;
            }
            let at = self.here();
            let message = match self.peek() {
                Some(t) if t.pos.line == at.line && matches!(t.kind, Kind::Word(_)) => {
                    "Put a `,` between a state's options: `[Calm, Angry]`.".to_string()
                }
                _ => format!(
                    "The `[` on line {} isn't closed: it needs a `]` after the last option.",
                    open.line
                ),
            };
            return self.fail(at, message);
        }
    }

    /// An option's path, next: `Calm`, or `ActiveGame.Combat` for one inside another.
    pub(super) fn option_path(&mut self, missing: &str) -> Option<(Vec<String>, Pos)> {
        let Some(Token {
            kind: Kind::Word(first),
            pos,
            ..
        }) = self.peek()
        else {
            let at = self.here();
            return self.fail(at, missing);
        };
        if is_reserved(first) {
            return self.fail(*pos, missing);
        }
        let pos = *pos;
        let mut path = vec![first.clone()];
        self.at += 1;
        while self.at_sign(".") {
            self.at += 1;
            match self.peek() {
                Some(Token {
                    kind: Kind::Word(w),
                    ..
                }) if !is_reserved(w) => {
                    path.push(w.clone());
                    self.at += 1;
                }
                _ => {
                    let at = self.here();
                    return self.fail(
                        at,
                        "An option's name is missing after `.`, as in `ActiveGame.Combat`.",
                    );
                }
            }
        }
        Some((path, pos))
    }

    /// A `check` as a statement: through a state's options (`check mood { when Calm { … } }`),
    /// on a value (`check lives { when 0 => gameOver(); or => { } }`), or with questions
    /// (`check { when hp <= 0 => die(); or => { } }`). Which it is shows in its `when`s: a
    /// check whose `when`s only name options, with no `or`, goes through a state.
    pub(super) fn check(&mut self, pos: Pos) -> Option<Statement> {
        self.at += 1;
        let parts = self.check_parts(false)?;
        let state_like = parts.subject.is_some()
            && parts.or.is_none()
            && parts.cases.iter().all(|c| {
                c.broken || (!c.tests.is_empty() && c.tests.iter().all(|t| path_of(t).is_some()))
            });
        if state_like {
            let subject = parts.subject.expect("a state's check has a value");
            let whens = parts
                .cases
                .into_iter()
                .map(|c| {
                    if c.broken {
                        return When::broken(c.pos);
                    }
                    let mut paths = c
                        .tests
                        .iter()
                        .map(|t| (path_of(t).expect("only options' names"), option_pos(t)));
                    let (path, path_pos) = paths.next().expect("a `when` names an option");
                    When {
                        pos: c.pos,
                        path,
                        path_pos,
                        also: paths.collect(),
                        body: c.then.into_block(),
                        covers: Vec::new(),
                    }
                })
                .collect();
            return Some(Statement::Check {
                pos,
                subject,
                whens,
            });
        }
        // A check on a value, or with questions: each `when` goes on with `=>`, unless every
        // one names options (a state's check with an `or`, pointed out by the checker).
        let named_only = parts.subject.is_some()
            && parts
                .cases
                .iter()
                .all(|c| c.tests.iter().all(|t| path_of(t).is_some()));
        if !named_only {
            if let (Some((at, _)), false) = (&parts.or, parts.or_arrow) {
                self.mistakes.add(
                    *at,
                    "`or` goes on with `=>`, then one statement or a block: `or => { … }`.",
                );
            }
            for c in parts.cases.iter().filter(|c| !c.arrow && !c.broken) {
                self.mistakes.add(
                    c.pos,
                    format!(
                        "In a `check` {}, each `when` goes on with `=>`, then one statement or a \
                         block: `when {} => {{ … }}`.",
                        if parts.subject.is_some() {
                            "on a value"
                        } else {
                            "with questions"
                        },
                        c.tests.first().map_or_else(|| "…".to_string(), shown)
                    ),
                );
            }
        }
        Some(Statement::Choose {
            pos,
            subject: parts.subject,
            cases: parts
                .cases
                .into_iter()
                .map(|c| Case {
                    pos: c.pos,
                    tests: if c.broken { Vec::new() } else { c.tests },
                    then: c.then.into_block(),
                })
                .collect(),
            or: parts.or.map(|(at, arm)| (at, arm.into_block())),
        })
    }

    /// A `check` giving a value, with `check` next: `check lives { when 0 => "out"; or =>
    /// "in"; }` or `check { when hp <= 0 => Mood.Dead; or => Mood.Calm; }`.
    pub(super) fn check_value(&mut self) -> Option<Expr> {
        let pos = self.next()?.pos;
        let parts = self.nested(|p| p.check_parts(true))?;
        Some(Expr::new(
            ExprKind::Choose {
                subject: parts.subject.map(Box::new),
                cases: parts
                    .cases
                    .into_iter()
                    .map(|c| Case {
                        pos: c.pos,
                        tests: if c.broken { Vec::new() } else { c.tests },
                        then: c.then.into_value(),
                    })
                    .collect(),
                or: parts.or.map(|(at, arm)| (at, Box::new(arm.into_value()))),
            },
            pos,
        ))
    }

    /// What follows `check`: the value checked (none, for questions), then its `when`s and
    /// `or` in braces. `as_value` when the check gives a value, so each `=>` gives one.
    fn check_parts(&mut self, as_value: bool) -> Option<CheckParts> {
        let questions = self.at_sign("{");
        let subject = if questions {
            None
        } else {
            match self.peek() {
                Some(t) if !t.is_sign(";") && !t.is_sign("}") && !t.is_word("end") => {
                    Some(self.expr()?)
                }
                _ => {
                    let at = self.here();
                    return self.fail(
                        at,
                        "`check` is followed by the value it checks and a `when` for each value \
                         (`check lives { when 0 => gameOver(); or => keepGoing(); }`), or \
                         straight by questions in braces (`check { when hp <= 0 => die(); or \
                         => heal(); }`).",
                    );
                }
            }
        };
        let Some(open) = self.peek().filter(|t| t.is_sign("{")).map(|t| t.pos) else {
            let at = self.here();
            return self.fail(
                at,
                "`check` is followed by a block with its `when`s: \
                 `check mood { when Calm { … } when Angry { … } }`, or on a value, \
                 `check lives { when 0 => gameOver(); or => keepGoing(); }`.",
            );
        };
        self.at += 1;
        let mut cases: Vec<RawCase> = Vec::new();
        let mut or: Option<(Pos, Arm)> = None;
        let mut or_arrow = true;
        loop {
            match self.peek() {
                None => {
                    self.unclosed(open, Vec::new());
                    break;
                }
                Some(t) if t.is_word("end") => {
                    self.unclosed(open, Vec::new());
                    break;
                }
                Some(_) if self.at_free_semicolon() => self.at += 1,
                Some(t) if t.is_sign("}") => {
                    self.at += 1;
                    break;
                }
                Some(t) if t.is_word("when") => {
                    if let Some((at, _)) = &or {
                        self.mistakes.add(
                            t.pos,
                            format!(
                                "`or` comes last in a `check`, after every `when`: it runs when \
                                 none of them does. Move the `or` on line {} below this `when`.",
                                at.line
                            ),
                        );
                    }
                    match self.case(questions, as_value) {
                        Some(case) => cases.push(case),
                        None => {
                            cases.push(RawCase::broken(t.pos));
                            self.skip_to_next_when();
                        }
                    }
                }
                Some(t) if t.is_word("or") => {
                    let at = t.pos;
                    self.at += 1;
                    let arrow = self.eat_sign("=>");
                    // In a statement, an `or {` without `=>` is pointed out once it's known
                    // whether the check is on a state (which has no `or` at all).
                    if !arrow && as_value {
                        self.mistakes
                            .add(at, "`or` gives its value after `=>`: `or => 0;`.");
                    }
                    let arm = if !arrow && as_value {
                        None
                    } else {
                        self.arm(arrow, as_value, "or")
                    };
                    match arm {
                        Some(arm) => {
                            if or.is_some() {
                                self.mistakes.add(
                                    at,
                                    "A `check` has one `or`, for everything its `when`s don't \
                                     answer. Put their code together in one.",
                                );
                            } else {
                                or = Some((at, arm));
                                or_arrow = arrow;
                            }
                        }
                        None => self.skip_to_next_when(),
                    }
                }
                Some(t) => {
                    self.mistakes.add(
                        t.pos,
                        "Inside a `check`, each part starts with `when`: `when Calm { … }`, or \
                         `when 0 => …` on a value, and a last `or => …` for everything else.",
                    );
                    cases.push(RawCase::broken(t.pos));
                    self.at += 1;
                    self.skip_to_next_when();
                }
            }
        }
        Some(CheckParts {
            subject,
            cases,
            or,
            or_arrow,
        })
    }

    /// One `when`, with `when` next: what it answers to (options, fixed values, or one
    /// question when `questions`), then what it runs or gives.
    fn case(&mut self, questions: bool, as_value: bool) -> Option<RawCase> {
        let pos = self.next()?.pos;
        if self.at_sign("{") || self.at_sign("=>") || self.at_sign(";") {
            let at = self.here();
            return self.fail(
                at,
                if questions {
                    "`when` asks a question, then `=>`: `when hp <= 0 => die();`."
                } else {
                    "`when` names one of the state's options (`when Calm { … }`), or a value it \
                     answers to (`when 0 => …`)."
                },
            );
        }
        let mut tests = vec![self.expr()?];
        while self.eat_sign(",") {
            tests.push(self.expr()?);
        }
        if questions && tests.len() > 1 {
            let at = tests[1].pos;
            let joined: Vec<String> = tests.iter().map(shown).collect();
            self.mistakes.add(
                at,
                format!(
                    "Each `when` in a `check` with questions asks one question. To answer to \
                     either, join them with `||`: `when {} => …`.",
                    joined.join(" || ")
                ),
            );
        }
        let arrow = self.eat_sign("=>");
        let then = self.arm(arrow, as_value, &format!("when {}", shown(&tests[0])))?;
        Some(RawCase {
            pos,
            tests,
            then,
            arrow,
            broken: false,
        })
    }

    /// What a `when` or `or` runs or gives: after `=>`, a value and `;` (`as_value`), or one
    /// statement or a block; without `=>`, a block (a state's `when Calm { … }`). `head` is
    /// the `when …` or `or` as written, for messages.
    fn arm(&mut self, arrow: bool, as_value: bool, head: &str) -> Option<Arm> {
        if as_value {
            if !arrow {
                let at = self.here();
                return self.fail(
                    at,
                    format!(
                        "In a `check` that gives a value, each `when` gives its value after \
                         `=>`, ending with `;`: `{head} => …;`."
                    ),
                );
            }
            let value = self.expr()?;
            if !self.eat_sign(";") {
                let at = self.after_last();
                return self.fail(
                    at,
                    format!(
                        "Each value a `check` gives ends with `;`, the last one too: \
                         `{head} => {};`.",
                        shown(&value)
                    ),
                );
            }
            return Some(Arm::Value(value));
        }
        if self.at_sign("{") {
            let block = self.block(&format!(
                "A `when`'s code goes in braces: `{head} {{ … }}`."
            ))?;
            return Some(Arm::Block(block));
        }
        let ends = match self.peek() {
            None => true,
            Some(t) => {
                t.is_sign("}")
                    || t.is_sign(";")
                    || t.is_word("when")
                    || t.is_word("or")
                    || t.is_word("end")
            }
        };
        if !arrow || ends {
            let at = self.here();
            return self.fail(
                at,
                format!(
                    "After `{head}`, write `=>` and one statement, or a block: \
                     `{head} => gameOver();` or `{head} => {{ … }}`."
                ),
            );
        }
        let statement = self.statement_or_skip()?;
        Some(Arm::Block(Block {
            statements: vec![statement],
            close: self.after_last(),
        }))
    }

    /// After a mistake inside a `check`: skips to its next `when`, or to its closing `}`.
    fn skip_to_next_when(&mut self) {
        let mut depth = 0usize;
        while let Some(t) = self.peek() {
            if t.is_word("end")
                || (depth == 0 && (t.is_word("when") || t.is_word("or") || t.is_sign("}")))
            {
                return;
            }
            if t.is_sign("{") {
                depth += 1;
            } else if t.is_sign("}") {
                depth -= 1;
            }
            self.at += 1;
        }
    }

    /// The one-line check after its subject, with `is?` next:
    /// `mood is? Calm: "relaxed" | Angry: "furious"`.
    pub(super) fn pick(&mut self, subject: Expr) -> Option<Expr> {
        let pos = subject.pos;
        self.at += 2;
        let mut branches = Vec::new();
        loop {
            let (path, at) = self.option_path(
                "A one-line check names each option, then `:` and its value: \
                 `mood is? Calm: \"relaxed\" | Angry: \"furious\"`.",
            )?;
            let mut also = Vec::new();
            while self.eat_sign(",") {
                also.push(self.option_path(
                    "After a `,`, a one-line check names another option: \
                     `mood is? Calm, Busy: \"fine\" | Angry: \"furious\"`.",
                )?);
            }
            match self.peek() {
                Some(t) if t.is_sign(":") => self.at += 1,
                _ => {
                    let here = self.here();
                    let shown = path.join(".");
                    return self.fail(
                        here,
                        format!(
                            "In a one-line check, each option is followed by `:` and its value: \
                             `{shown}: \"…\"`."
                        ),
                    );
                }
            }
            let value = if self.at_word("either") {
                self.either()?
            } else {
                self.fallback()?
            };
            if let Some(t) = self.peek().filter(|t| t.is_sign(":")) {
                return self.fail(
                    t.pos,
                    "In a one-line check, options are split by one `|`: \
                     `mood is? Calm: \"relaxed\" | Busy: \"busy\"`.",
                );
            }
            if self.at_word("is") && self.peek_at(1).is_some_and(|t| t.is_sign("?")) {
                let here = self.here();
                return self.fail(
                    here,
                    "A one-line check inside another goes in brackets: \
                     `Calm: (pet is? Cat: 1 | Dog: 2)`.",
                );
            }
            branches.push(Branch {
                path,
                pos: at,
                also,
                value,
                covers: Vec::new(),
            });
            if !self.eat_sign("|") {
                break;
            }
        }
        Some(Expr::new(
            ExprKind::Pick {
                subject: Box::new(subject),
                branches,
            },
            pos,
        ))
    }
}

/// What follows `check`, as read: see [`Parser::check_parts`].
struct CheckParts {
    subject: Option<Expr>,
    cases: Vec<RawCase>,
    or: Option<(Pos, Arm)>,
    /// Whether `or` was written with `=>`.
    or_arrow: bool,
}

/// A `when` as read, before the check knows what kind it is.
struct RawCase {
    pos: Pos,
    tests: Vec<Expr>,
    then: Arm,
    arrow: bool,
    /// Couldn't be read, already pointed out: it keeps the check from pointing out what's
    /// missing because of it.
    broken: bool,
}

impl RawCase {
    fn broken(pos: Pos) -> RawCase {
        RawCase {
            pos,
            tests: Vec::new(),
            then: Arm::Block(Block {
                statements: Vec::new(),
                close: pos,
            }),
            arrow: true,
            broken: true,
        }
    }
}

/// What a `when` runs (a block, or one statement made a block) or gives (a value).
enum Arm {
    Block(Block),
    Value(Expr),
}

impl Arm {
    fn into_block(self) -> Block {
        match self {
            Arm::Block(b) => b,
            Arm::Value(v) => Block {
                statements: Vec::new(),
                close: v.pos,
            },
        }
    }

    fn into_value(self) -> Expr {
        match self {
            Arm::Value(v) => v,
            Arm::Block(b) => Expr::new(ExprKind::Nothing, b.close),
        }
    }
}

/// An option's path, when a value is written as one: `Calm` or `ActiveGame.Combat`.
fn path_of(e: &Expr) -> Option<Vec<String>> {
    match &e.kind {
        ExprKind::Name(name) => Some(vec![name.clone()]),
        ExprKind::Field { of, name, .. } => {
            let mut path = path_of(of)?;
            path.push(name.clone());
            Some(path)
        }
        _ => None,
    }
}

/// Where an option's path is written: its first name.
fn option_pos(e: &Expr) -> Pos {
    match &e.kind {
        ExprKind::Field { of, .. } => option_pos(of),
        _ => e.pos,
    }
}
