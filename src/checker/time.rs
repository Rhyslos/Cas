//! Checking what reacts over time: `update`, `enter` and `exit` in modules, waiting (`wait`,
//! `await`, `all`, `first` and the `async` mark), timers (`after`, `every`), cooldowns and
//! `tween`. Events and links are in `events.rs`.

use super::Checker;
use crate::ast::{
    shown, Block, Expr, ExprKind, ModuleDef, Reaction, ReactionKind, Statement, TweenDef,
    TweenTimes, Type, WaitKind,
};
use crate::mistake::Pos;

/// Where the code being checked runs, which decides whether it can wait.
#[derive(Clone, PartialEq)]
pub(super) enum Place {
    /// The top of the file, which can wait and `await`.
    Top,
    /// A method: it can wait only when it's marked `async`.
    Method { name: String, is_async: bool },
    /// `update`, which runs every frame and can't wait.
    Update(String),
    /// `enter`, for the option at this path (`Battle.Melee`), or `exit`, with none: both can
    /// wait without a mark.
    EnterExit(Option<String>),
    /// A block made on the spot.
    Block,
    /// A timer's block (`after 2 { … }`).
    Timer,
    /// A module's `init`, or its fields' starting values: run all at once as it's made.
    Init,
}

/// The option a statement puts the module whose code is running in (`state: Awake;`), when
/// it's written out.
fn sets_state(s: &Statement) -> Option<&str> {
    let Statement::SetField { target, value, .. } = s else {
        return None;
    };
    let ExprKind::FieldOf { of, name } = &target.kind else {
        return None;
    };
    let own = matches!(of.kind, ExprKind::Me | ExprKind::SelfWord);
    match &value.kind {
        ExprKind::StateOption { path, .. } if own && name == "state" => Some(path),
        _ => None,
    }
}

/// Whether the option at `path` is the one at `option`, or inside it.
fn is_in(path: &str, option: &str) -> bool {
    path.strip_prefix(option)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Whether a statement only ends the code it's in, or a loop's turn.
fn only_ends(s: &Statement) -> bool {
    matches!(
        s,
        Statement::Stop(_) | Statement::Skip(_) | Statement::Return { value: None, .. }
    )
}

impl Checker<'_> {
    /// A module's `update`, `enter` and `exit` blocks, and its links.
    pub(super) fn module_reactions(&mut self, d: &mut ModuleDef) {
        let state = match self.field_of(&d.name, "state").map(|f| f.ty) {
            Some(Type::State(s)) => Some(s.to_string()),
            _ => None,
        };
        let mut seen: Vec<(ReactionKind, String, Pos)> = Vec::new();
        for r in &mut d.reactions {
            let path = self.reaction_path(&d.name, state.as_deref(), r);
            let into = path.clone().filter(|_| r.kind == ReactionKind::Enter);
            if let Some(path) = path {
                if let Some((_, _, first)) =
                    seen.iter().find(|(k, p, _)| *k == r.kind && *p == path)
                {
                    self.mistakes.add(
                        r.pos,
                        format!(
                            "`{}` already has `{}` (line {}). Put all of it in that one.",
                            d.name,
                            r.head(),
                            first.line
                        ),
                    );
                } else {
                    seen.push((r.kind, path, r.pos));
                }
            }
            let place = match r.kind {
                ReactionKind::Update => Place::Update(r.head()),
                _ => Place::EnterExit(into),
            };
            self.code_block(&r.head(), place, &mut r.body);
        }
        for l in &mut d.links {
            self.method = Some(("a link".to_string(), None));
            self.link(l);
            self.method = None;
        }
    }

    /// The option an `update`, `enter` or `exit` is for, as a path, or `""` for `update { }`.
    /// `None` after a mistake.
    fn reaction_path(&mut self, module: &str, state: Option<&str>, r: &Reaction) -> Option<String> {
        let word = r.kind.word();
        if r.path.is_empty() {
            if r.kind == ReactionKind::Update {
                return Some(String::new());
            }
            let example = state.map_or("Calm".to_string(), |s| {
                self.first_option(s)
                    .split_once('.')
                    .map_or(String::new(), |(_, p)| p.to_string())
            });
            self.mistakes.add(
                r.pos,
                format!(
                    "`{word}` runs when the module comes {} one of its options, so it names \
                     the option: `{word} {example} {{ … }}`.",
                    if word == "enter" { "into" } else { "out of" }
                ),
            );
            return None;
        }
        let Some(state) = state else {
            let fix = if r.kind == ReactionKind::Update {
                " To run something every frame whatever happens, write `update { … }` without \
                 an option."
            } else {
                ""
            };
            self.mistakes.add(
                r.pos,
                format!(
                    "`{module}` has no state of its own, so it never comes into or goes out of \
                     `{}`. Give it a state, written straight in the module with the option it \
                     starts in, like \
                     `state: Phase.Calm;`.{fix}",
                    r.path.join(".")
                ),
            );
            return None;
        };
        let place = format!("`{word}`");
        self.path_in(state, &r.path, r.path_pos, &place)
    }

    /// The code of a method, `update`, `enter`, `exit` or timer, where `place` says whether it
    /// can wait.
    pub(super) fn code_block(&mut self, name: &str, place: Place, body: &mut Block) {
        let outer_method = self.method.replace((name.to_string(), None));
        let outer_place = std::mem::replace(&mut self.place, place);
        let loops = std::mem::take(&mut self.loops);
        let scopes = std::mem::take(&mut self.scopes);
        self.block(body, &[]);
        self.scopes = scopes;
        self.loops = loops;
        self.place = outer_place;
        self.method = outer_method;
    }

    /// The first line after one in an `enter`'s block that changes the state to an option
    /// outside the one it's for: that ends the `enter`, so the line never runs (decision 220).
    /// `return;`, `stop;` and `skip;` there change nothing, so they're let be.
    pub(super) fn after_leaving(&mut self, block: &Block) {
        let Place::EnterExit(Some(option)) = &self.place else {
            return;
        };
        let leaves = |s: &Statement| sets_state(s).is_some_and(|to| !is_in(to, option));
        let Some(at) = block.statements.iter().position(leaves) else {
            return;
        };
        let Some(next) = block.statements.get(at + 1).filter(|s| !only_ends(s)) else {
            return;
        };
        let Statement::SetField {
            pos, target, value, ..
        } = &block.statements[at]
        else {
            return;
        };
        let line = format!("{}: {};", shown(target), shown(value));
        let message = format!(
            "This line never runs: `{line}` above it (line {}) leaves `{option}`, which ends this \
             `enter`. Move it above `{line}`, or put it in `enter {} {{ … }}`.",
            pos.line,
            sets_state(&block.statements[at]).unwrap_or_default()
        );
        self.mistakes.add(next.pos(), message);
    }

    /// `wait` or `await` here: fine where code can wait, a mistake anywhere else.
    pub(super) fn waits_here(&mut self, pos: Pos, word: &str) {
        match self.place.clone() {
            Place::Top | Place::EnterExit(_) | Place::Method { is_async: true, .. } => {}
            Place::Method { .. } => {
                self.first_wait.get_or_insert((pos.line, word.to_string()));
            }
            Place::Update(head) => self.mistakes.add(
                pos,
                format!(
                    "`{head}` runs every frame, so it can't wait: {} here would pile up \
                     a paused copy each frame. Wait in an `async` method and call it from here \
                     (`async method attack() {{ … {word} … }}`), or in `enter`.",
                    crate::ast::a(word)
                ),
            ),
            Place::Block => self.mistakes.add(
                pos,
                format!(
                    "A block made on the spot can't wait, since whatever calls it goes straight \
                     on. Put the `{word}` in an `async` method: `async method later() {{ … }}`."
                ),
            ),
            Place::Init => self.mistakes.add(
                pos,
                format!(
                    "A module's `init` and its fields' starting values run all at once as it's \
                     made, so they can't wait. Call an `async` method from `init` that does the \
                     `{word}`, or wait in `enter`."
                ),
            ),
            Place::Timer => self.mistakes.add(
                pos,
                format!(
                    "A timer's block can't wait: it runs all at once when its time comes. For \
                     something later, make another timer inside it (`after 1 {{ … }}`), or call \
                     an `async` method that does the `{word}`."
                ),
            ),
        }
    }

    /// After a method's insides are checked: a method that waits needs the `async` mark.
    pub(super) fn needs_async(&mut self, m: &crate::ast::Method) {
        let Some((line, word)) = self.first_wait.take() else {
            return;
        };
        if m.is_async {
            return;
        }
        self.mistakes.add(
            m.pos,
            format!(
                "`{}` waits (`{word}` on line {line}), so it must be marked `async`: write \
                 `async method {}( … ) {{ … }}`. A call then runs it alongside, and \
                 `await {}( … );` waits for it.",
                m.name, m.name, m.name
            ),
        );
    }

    /// `wait 2;` or `wait { is hp <= 0? } or after 5;`
    pub(super) fn wait(&mut self, pos: Pos, kind: &mut WaitKind) {
        self.waits_here(pos, "wait");
        match kind {
            WaitKind::Seconds(seconds) => self.seconds(seconds, "`wait`", "wait 2;"),
            WaitKind::Until {
                question,
                limit,
                timeless,
            } => {
                self.expr(question, None);
                self.not_a_range(question);
                if !matches!(question.ty, Type::Bool | Type::Unknown) {
                    let s = shown(question);
                    self.mistakes.add(
                        question.pos,
                        format!(
                            "`wait {{ }}` waits for a yes, but `{s}` is {}. Ask a question that \
                             gives `true` or `false`: `wait {{ is hp <= 0? }}`.",
                            question.ty.plain()
                        ),
                    );
                }
                *timeless = !moves_with_time(question);
                if let Some(limit) = limit {
                    self.seconds(limit, "`or after`", "wait { … } or after 5;");
                }
            }
        }
    }

    /// A number of seconds, for `wait`, `after`, `every`, `over` and a cooldown.
    fn seconds(&mut self, e: &mut Expr, what: &str, example: &str) {
        self.expr(e, None);
        self.not_a_range(e);
        if !matches!(e.ty, Type::Int | Type::Float | Type::Unknown) {
            self.mistakes.add(
                e.pos,
                format!(
                    "{what} takes a number of seconds, but `{}` is {}. Give it a number: \
                     `{example}`.",
                    shown(e),
                    e.ty.plain()
                ),
            );
        } else if is_negative(e) {
            self.mistakes.add(
                e.pos,
                format!(
                    "{what} takes a number of seconds, and `{}` is below 0. Give it 0 or more: \
                     `{example}`.",
                    shown(e)
                ),
            );
        }
    }

    /// `after 2 { … }` or `every 0.5 { … }`.
    pub(super) fn timer(&mut self, e: &mut Expr) -> (Type, bool) {
        let ExprKind::Timer {
            every,
            seconds,
            body,
        } = &mut e.kind
        else {
            unreachable!("timer() is only given timers");
        };
        let word = if *every { "every" } else { "after" };
        self.seconds(seconds, &format!("`{word}`"), &format!("{word} 2 {{ … }}"));
        if *every && is_zero_written(seconds) {
            self.mistakes.add(
                seconds.pos,
                "`every 0` would run its block again and again without end. Give it a number \
                 of seconds above 0: `every 0.5 { … }`.",
            );
        }
        // A timer's block sees the variables around it, as a block made on the spot does; a
        // `return` in it only ends the block.
        let outer_place = std::mem::replace(&mut self.place, Place::Timer);
        let outer_method = self.method.replace(("a timer's block".to_string(), None));
        let loops = std::mem::take(&mut self.loops);
        self.block(body, &[]);
        self.loops = loops;
        self.method = outer_method;
        self.place = outer_place;
        (Type::Timer, false)
    }

    /// `await …`: its value, or `as_value: false` on a line of its own.
    pub(super) fn await_value(&mut self, e: &mut Expr, as_value: bool) -> (Type, bool) {
        let pos = e.pos;
        self.waits_here(pos, "await");
        let ExprKind::Await(inner) = &mut e.kind else {
            unreachable!("await_value() is only given `await`");
        };
        if let ExprKind::Together { first, tasks } = &mut inner.kind {
            let word = if *first { "first" } else { "all" };
            if tasks.is_empty() {
                self.mistakes.add(
                    inner.pos,
                    format!(
                        "`{word}( )` needs the tasks to wait for: `await {word}(openA, openB);`."
                    ),
                );
            }
            for task in tasks.iter_mut() {
                self.expr(task, None);
                self.not_a_range(task);
                if !matches!(
                    task.ty,
                    Type::Task | Type::Tween | Type::Unknown | Type::Nothing
                ) {
                    let s = shown(task);
                    self.mistakes.add(
                        task.pos,
                        format!(
                            "`{word}` waits for tasks, and `{s}` is {}. Give it a `Task`, or a \
                             call to an `async` method: `await {word}(gate.open(), door.open());`.",
                            task.ty.plain()
                        ),
                    );
                }
            }
            inner.ty = Type::Unknown;
            return self.awaited_gives_nothing(pos, &format!("await {word}(…)"), as_value);
        }
        // A call is checked as a call on its own line, so one that gives nothing back isn't
        // pointed out twice.
        let (ty, maybe_nothing) = match inner.kind {
            ExprKind::Call { .. } => self.call(inner, false),
            ExprKind::CallValue { .. } => self.call_value(inner, false),
            ExprKind::Tool { .. } => self.tool(inner, false, None),
            _ => {
                self.expr(inner, None);
                (inner.ty.clone(), inner.maybe_nothing)
            }
        };
        inner.ty = ty;
        inner.maybe_nothing = maybe_nothing;
        if let Some(gives) = self.async_gives(inner) {
            return match gives {
                Some(ty) => (ty, true),
                None => self.awaited_gives_nothing(pos, &shown(e), as_value),
            };
        }
        if self.method_called(inner) {
            let s = shown(inner);
            self.mistakes.add(
                inner.pos,
                format!(
                    "`{s}` doesn't wait, so there's nothing to `await`: leave out `await` and \
                     call it, `{s};`. To make a method wait, mark it `async`: \
                     `async method …`."
                ),
            );
            return (Type::Unknown, true);
        }
        match &inner.ty {
            Type::Task | Type::Tween | Type::Nothing => {
                if let ExprKind::Tween(t) = &inner.kind {
                    self.mistakes.add(
                        inner.pos,
                        format!(
                            "To wait for a tween to arrive, write `await tween` on a line of its \
                             own: `await tween {}: …;`.",
                            shown(&t.target)
                        ),
                    );
                }
                self.awaited_gives_nothing(pos, &shown(e), as_value)
            }
            Type::Unknown => (Type::Unknown, true),
            other => {
                let s = shown(inner);
                let message = match &inner.kind {
                    ExprKind::Timer { .. } => format!(
                        "A timer runs alongside, and isn't waited for. To wait, write \
                         `wait {};` and then the code.",
                        match &inner.kind {
                            ExprKind::Timer { seconds, .. } => shown(seconds),
                            _ => String::new(),
                        }
                    ),
                    _ => format!(
                        "`await` waits for a call to an `async` method, a `Task`, `all( … )` or \
                         `first( … )`, and `{s}` is {}.",
                        other.plain()
                    ),
                };
                self.mistakes.add(inner.pos, message);
                (Type::Unknown, true)
            }
        }
    }

    fn awaited_gives_nothing(&mut self, pos: Pos, s: &str, as_value: bool) -> (Type, bool) {
        if as_value {
            self.mistakes.add(
                pos,
                format!(
                    "`{s}` waits, but gives no value, so it can't be used as one. Write it on a \
                     line of its own: `{s};`."
                ),
            );
        }
        (Type::Unknown, true)
    }

    /// For a call to an `async` method: what the method gives back (`Some(None)` for
    /// nothing). `None` for anything else.
    fn async_gives(&self, e: &Expr) -> Option<Option<Type>> {
        match &e.kind {
            ExprKind::Call {
                name,
                callee,
                alongside: true,
                ..
            } => {
                let sig = match callee {
                    crate::ast::Callee::Own => self.method_of(self.module.as_deref()?, name)?,
                    crate::ast::Callee::Value | crate::ast::Callee::OwnValue => {
                        let held = match self.find(name) {
                            super::Found::Var(v) => v.ty,
                            super::Found::Field(f) => f.ty,
                            _ => return None,
                        };
                        return match held {
                            Type::Method(mt) => Some(mt.gives.clone()),
                            _ => None,
                        };
                    }
                    _ => self.methods.get(name)?.clone(),
                };
                Some(sig.gives)
            }
            ExprKind::CallValue {
                of,
                alongside: true,
                ..
            } => match &of.ty {
                Type::Method(mt) => Some(mt.gives.clone()),
                _ => None,
            },
            ExprKind::ModuleCall {
                of,
                name,
                alongside: true,
                field,
                ..
            } => match &of.ty {
                Type::Module(m) if *field => match &self.field_of(m, name)?.ty {
                    Type::Method(mt) => Some(mt.gives.clone()),
                    _ => None,
                },
                Type::Module(m) => Some(self.method_of(m, name)?.gives),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether a value is a call to a method Cas knows that doesn't wait (a call to one that
    /// does is run alongside).
    fn method_called(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Call {
                name,
                callee,
                alongside: false,
                ..
            } => match callee {
                crate::ast::Callee::Method => self.methods.contains_key(name),
                crate::ast::Callee::Own => self
                    .module
                    .as_deref()
                    .is_some_and(|m| self.method_of(m, name).is_some()),
                _ => true,
            },
            ExprKind::CallValue {
                of,
                alongside: false,
                ..
            } => matches!(of.ty, Type::Method(_)),
            ExprKind::ModuleCall {
                of,
                name,
                alongside: false,
                ..
            } => match &of.ty {
                Type::Module(m) => {
                    self.method_of(m, name).is_some() || self.field_of(m, name).is_some()
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// `all( … )` or `first( … )` anywhere but after `await`.
    pub(super) fn together_alone(&mut self, e: &mut Expr) -> (Type, bool) {
        let ExprKind::Together { first, tasks } = &mut e.kind else {
            unreachable!("together_alone() is only given `all` or `first`");
        };
        let word = if *first { "first" } else { "all" };
        for task in tasks.iter_mut() {
            self.expr(task, None);
        }
        self.mistakes.add(
            e.pos,
            format!(
                "`{word}( … )` only goes after `await`, which waits for it: \
                 `await {word}(openA, openB);`."
            ),
        );
        (Type::Unknown, true)
    }

    /// A tool on a task, a timer or a cooldown: `opening.stop()`, `spawning.left()`,
    /// `reload.ready()`. `None` for other values.
    pub(super) fn time_tool(
        &mut self,
        of: &Expr,
        name: &str,
        args: &mut [Expr],
        pos: Pos,
        as_value: bool,
    ) -> Option<(Type, bool)> {
        let tools: &[(&str, Option<Type>)] = match of.ty {
            Type::Task => &[("stop", None)],
            Type::Timer => &[("stop", None), ("left", Some(Type::Float))],
            Type::Cooldown => &[
                ("ready", Some(Type::Bool)),
                ("start", None),
                ("left", Some(Type::Float)),
            ],
            Type::Tween => &[("stop", None), ("done", Some(Type::Bool))],
            _ => return None,
        };
        let s = shown(of);
        let kind = of.ty.word();
        for arg in args.iter_mut() {
            self.expr(arg, None);
        }
        let Some((_, gives)) = tools.iter().find(|(t, _)| *t == name) else {
            let names: Vec<String> = tools.iter().map(|(t, _)| format!("{t}()")).collect();
            let what = if names.len() == 1 {
                format!("its tool is `{}`", names[0])
            } else {
                format!("its tools are {}", super::states::listed(&names, "and"))
            };
            self.mistakes.add(
                pos,
                format!(
                    "A `{kind}` has no `.{name}()`: {what}, as in `{s}.{}`.",
                    names[0]
                ),
            );
            return Some((Type::Unknown, true));
        };
        if !args.is_empty() {
            self.mistakes.add(
                pos,
                format!("`.{name}()` takes no values: write `{s}.{name}()`."),
            );
        }
        match gives {
            Some(ty) => Some((ty.clone(), false)),
            None => {
                if as_value {
                    self.mistakes.add(
                        pos,
                        format!(
                            "`{s}.{name}()` gives nothing back, so it can't be used as a value. \
                             Write it on a line of its own: `{s}.{name}();`."
                        ),
                    );
                }
                Some((Type::Unknown, true))
            }
        }
    }

    /// `tween hp: 0 over 2 ease Ease.Out;`
    /// Why a tween can't slide `target` (`s` as written), or `None` when it can: anything that
    /// can be set with `:` (a variable at the top of the file, a module's field, an array's
    /// item, a vector's part, a data block's value, or one inside those), except a variable
    /// inside a block, which is gone when its block ends while the tween goes on.
    fn tween_problem(&self, target: &Expr, s: &str) -> Option<String> {
        match &target.kind {
            ExprKind::Name(name) => match self.find(name) {
                super::Found::Var(v) if self.scopes.iter().any(|sc| sc.contains_key(name)) => {
                    let _ = v;
                    Some(format!(
                        "`{s}` lives only until its block ends, but a tween goes on sliding \
                         after that. Tween a variable made at the top of the file, a module's \
                         field, or an array's item: `tween hero.hp: 0 over 2;`."
                    ))
                }
                super::Found::Var(v) if v.lock => Some(format!(
                    "`{name}` is locked: it keeps the value it starts with, so it can't slide. \
                     Take `lock` off where it's made (line {}).",
                    v.pos.line
                )),
                _ => None,
            },
            ExprKind::FieldOf { of, name } => match &of.ty {
                Type::Module(m) => match self.field_of(m, name) {
                    Some(f) if f.kept => Some(self.kept_set(s, name, m)),
                    Some(f) if self.host_keeps(&f) => Some(format!(
                        "`{s}` can only be read: the host keeps it, so it can't slide. Tween a \
                         field of the module's own instead."
                    )),
                    Some(f) if f.lock => Some(format!(
                        "`{s}` is locked: it keeps the value it starts with, so it can't slide. \
                         Take `lock` off its field in `{m}` (line {}).",
                        f.pos.line
                    )),
                    _ => None,
                },
                _ => None,
            },
            ExprKind::Index { of, .. } => {
                if crate::ast::owned_by_data(of) {
                    self.data_array_problem(of)
                        .or_else(|| self.tween_holder_problem(of, s))
                } else {
                    None
                }
            }
            ExprKind::Part { of, .. } if of.ty == Type::Colour => {
                let c = shown(of);
                Some(format!(
                    "A colour's parts can't slide one by one. Slide the whole colour instead: \
                     `tween {c}: {c}.withAlpha(0) over 1;`, or `tween {c}: [1, 0.5, 0] over 1;`."
                ))
            }
            ExprKind::Part { of, name } | ExprKind::DataField { of, name } => {
                let (noun, part) = if matches!(target.kind, ExprKind::Part { .. }) {
                    ("a vector", "a part")
                } else {
                    ("a data block", "a value")
                };
                self.holder_problem(of, s, name, noun, part)
                    .or_else(|| self.tween_holder_problem(of, s))
            }
            ExprKind::Attached { .. } => Some(self.fixed(target)),
            ExprKind::Held(_) => None,
            _ if target.ty == Type::Unknown => None,
            _ => Some(format!(
                "A tween slides something that can be set with `:`: a variable made at the top \
                 of the file, a module's field, an array's item, or a part or value inside one. \
                 `{s}` isn't one: keep it in one first, then slide that."
            )),
        }
    }

    /// The same as [`Self::tween_problem`], for what holds the value sliding.
    fn tween_holder_problem(&self, holder: &Expr, s: &str) -> Option<String> {
        match &holder.kind {
            ExprKind::Part { .. }
            | ExprKind::DataField { .. }
            | ExprKind::Index { .. }
            | ExprKind::Attached { .. } => self.tween_problem(holder, s),
            ExprKind::Name(name) if self.scopes.iter().any(|sc| sc.contains_key(name)) => {
                Some(format!(
                    "`{s}` is inside `{name}`, which lives only until its block ends, but a tween \
                     goes on sliding after that. Tween something kept at the top of the file, \
                     in a module's field, or in an array."
                ))
            }
            _ => None,
        }
    }

    pub(super) fn tween(&mut self, t: &mut TweenDef) {
        if t.wait {
            self.waits_here(t.pos, "await tween");
        }
        self.expr(&mut t.target, None);
        let s = shown(&t.target);
        let mut ok = match self.tween_problem(&t.target, &s) {
            Some(problem) => {
                self.mistakes.add(t.target.pos, problem);
                false
            }
            None => t.target.ty != Type::Unknown,
        };
        let ty = t.target.ty.clone();
        let slides = matches!(
            ty,
            Type::Int | Type::Float | Type::Vector2 | Type::Vector3 | Type::Rotation | Type::Colour
        );
        if ok && !slides {
            self.mistakes.add(
                t.target.pos,
                format!(
                    "A tween slides an `int`, a `float`, a vector, a rotation or a colour, and \
                     `{s}` is {}. To change it, give it its new value: `{s}: …;`.",
                    ty.plain()
                ),
            );
            ok = false;
        }
        let expect = ok.then(|| ty.clone());
        self.expr(&mut t.value, expect);
        self.not_a_range(&t.value);
        if ok {
            self.fit(&ty, &mut t.value, &format!("`{s}`"));
        }
        self.seconds(&mut t.over, "`over`", "tween hp: 0 over 2;");
        match &mut t.times {
            TweenTimes::Once => {}
            TweenTimes::Forever(at) => {
                if t.wait {
                    self.mistakes.add(
                        *at,
                        format!(
                            "A tween that slides `forever` never arrives, so `await` would wait \
                             for ever. Leave out `await` and let it slide alongside: \
                             `tween {s}: … forever;`, or give it a count: `repeat 3`."
                        ),
                    );
                }
                if is_zero_written(&t.over) {
                    self.mistakes.add(
                        t.over.pos,
                        "A tween over 0 seconds can't slide `forever`: it would go round without \
                         end in no time at all. Give it some seconds: `over 0.5`.",
                    );
                }
            }
            TweenTimes::Repeat(count, _) => {
                self.expr(count, Some(Type::Int));
                self.not_a_range(count);
                self.fit(&Type::Int, count, "How many times a tween slides");
                if is_negative(count) || is_zero_written(count) {
                    self.mistakes.add(
                        count.pos,
                        format!(
                            "`repeat` says how many times the tween slides in all, so it needs 1 \
                             or more, and it's {}. To slide it for good, write `forever`.",
                            shown(count)
                        ),
                    );
                }
            }
        }
    }
}

/// Whether a number is written below 0: `-1`.
pub(super) fn written_below_zero(e: &Expr) -> bool {
    is_negative(e)
}

fn is_negative(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Unary { sign: "-", value } => {
            matches!(&value.kind, ExprKind::Int(d) if !d.trim_start_matches('0').is_empty())
                || matches!(&value.kind, ExprKind::Float(f) if *f > 0.0)
        }
        ExprKind::Brackets(inner) => is_negative(inner),
        _ => false,
    }
}

/// Whether a number is written as 0.
fn is_zero_written(e: &Expr) -> bool {
    super::values::is_zero(e)
}

/// Whether a question's answer could change with time alone: it calls something (a method,
/// a tool) or reads `delta`. One that doesn't can only change when other code runs.
pub(super) fn moves_with_time(e: &Expr) -> bool {
    let mut found = false;
    visit(e, &mut |e| {
        if matches!(
            e.kind,
            ExprKind::Call { .. }
                | ExprKind::CallValue { .. }
                | ExprKind::ModuleCall { .. }
                | ExprKind::Tool { .. }
                | ExprKind::Delta
                | ExprKind::Await(_)
        ) {
            found = true;
        }
    });
    found
}

/// Calls `f` on a value and every value inside it.
fn visit(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match &e.kind {
        ExprKind::Template(pieces) => {
            for p in pieces {
                if let crate::ast::TextPiece::Value(v, _) = p {
                    visit(v, f);
                }
            }
        }
        ExprKind::Call { args, .. } => args.iter().for_each(|a| visit(&a.value, f)),
        ExprKind::Tool { of, args, .. }
        | ExprKind::ModuleCall { of, args, .. }
        | ExprKind::CallValue { of, args, .. } => {
            visit(of, f);
            args.iter().for_each(|a| visit(&a.value, f));
        }
        ExprKind::New { fields, kind, .. } => {
            if let Some(kind) = kind {
                visit(kind, f);
            }
            fields.iter().for_each(|(_, _, v)| visit(v, f));
        }
        ExprKind::FieldOf { of, .. }
        | ExprKind::Part { of, .. }
        | ExprKind::DataField { of, .. }
        | ExprKind::Attached { of, .. }
        | ExprKind::Field { of, .. } => visit(of, f),
        ExprKind::MethodValue { of: Some(of), .. } => visit(of, f),
        ExprKind::Like { value, .. }
        | ExprKind::Unary { value, .. }
        | ExprKind::Brackets(value)
        | ExprKind::ToBig(value)
        | ExprKind::Convert(value)
        | ExprKind::Await(value) => visit(value, f),
        ExprKind::Binary { left, right, .. } => {
            visit(left, f);
            visit(right, f);
        }
        ExprKind::Either { question, yes, no } => {
            visit(question, f);
            visit(yes, f);
            visit(no, f);
        }
        ExprKind::Range { from, to, by } => {
            visit(from, f);
            visit(to, f);
            if let Some(by) = by {
                visit(by, f);
            }
        }
        ExprKind::In { value, range } => {
            visit(value, f);
            visit(range, f);
        }
        ExprKind::Pick { subject, branches } => {
            visit(subject, f);
            branches.iter().for_each(|b| visit(&b.value, f));
        }
        ExprKind::List(items) => {
            for i in items {
                if let Some(k) = &i.key {
                    visit(k, f);
                }
                visit(&i.value, f);
            }
        }
        ExprKind::Index { of, keys } => {
            visit(of, f);
            keys.iter().for_each(|k| visit(k, f));
        }
        ExprKind::DataValue(fields) => fields.iter().for_each(|(_, _, v)| visit(v, f)),
        ExprKind::Together { tasks, .. } => tasks.iter().for_each(|t| visit(t, f)),
        ExprKind::Timer { seconds, .. } => visit(seconds, f),
        _ => {}
    }
}
