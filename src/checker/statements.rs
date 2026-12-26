//! Checking statements, blocks and methods.

use std::collections::HashMap;

use super::modules::StateFix;
use super::{Checker, Found, Var};
use crate::ast::{shown, Block, Declare, Expr, ExprKind, LoopKind, Method, Statement, Type};
use crate::mistake::Pos;

impl Checker<'_> {
    /// Whether the statement being checked is at the top of the file, outside every block.
    fn at_top(&self) -> bool {
        self.scopes.is_empty() && self.method.is_none()
    }

    pub(super) fn statement(&mut self, statement: &mut Statement) {
        if let Some(field) = self.own_field_set(statement) {
            // A field set inside one of its module's methods (`hp -: 1;`), or the module's own
            // state (`state: DoorState.Open;`): checked as a field of the module.
            *statement = field;
            return self.statement(statement);
        }
        match statement {
            Statement::Print { values, .. } => {
                for value in values {
                    self.expr(value, None);
                    self.not_a_range(value);
                    self.not_shown(value);
                }
            }
            Statement::Module(d) => self.module_statement(d),
            Statement::Ability(d) => self.ability_statement(d),
            Statement::SetField {
                pos,
                target,
                value,
                short,
            } => self.set_field(*pos, target, value, *short),
            Statement::Destroy { value, .. } => self.destroy(value),
            Statement::SetIndex {
                pos,
                target,
                value,
                short,
            } => self.set_index(*pos, target, value, *short),
            Statement::Declare(d) => self.declare(d, false),
            Statement::Set {
                pos,
                name,
                value,
                short,
            } => {
                let var = match self.find(name) {
                    Found::Var(var) => {
                        // `score +: 1;` reads it first.
                        if short.is_some() {
                            self.before_the_top(name, *pos);
                        }
                        Some(var)
                    }
                    Found::TooEarly(var) => {
                        self.mistakes.add(*pos, too_early(name, var.pos.line));
                        None
                    }
                    Found::Method | Found::OwnMethod(_) => {
                        self.mistakes.add(
                            *pos,
                            format!(
                                "`{name}` is a method, so it can't be given a value. To keep a \
                                 value, make a variable with another name: `int total: 0;`."
                            ),
                        );
                        None
                    }
                    Found::Module => {
                        let fix = self.module_set_fix(name);
                        self.mistakes.add(
                            *pos,
                            format!("`{name}` is a module, so it can't be given a value. {fix}"),
                        );
                        None
                    }
                    // Made into a `SetField` by `own_field_set`.
                    Found::Field(_) => None,
                    Found::Data => {
                        let example = self.data_example(name);
                        self.mistakes.add(
                            *pos,
                            format!(
                                "`{name}` is a data block's shape, so it can't be given a value. \
                                 To keep one, make a variable: `{name} kept: {example};`."
                            ),
                        );
                        None
                    }
                    Found::State => {
                        let example = self.first_option(name);
                        self.mistakes.add(
                            *pos,
                            format!(
                                "`{name}` is a state, so it can't be given a value. To keep one \
                                 of its options, make a variable: `{name} now: {example};`."
                            ),
                        );
                        None
                    }
                    Found::Unknown if name == "state" => {
                        let message = self.state_outside_module();
                        self.mistakes.add(*pos, message);
                        None
                    }
                    Found::Unknown if super::kept::is_kept(name) => {
                        let message = self.kept_outside_module(name);
                        self.mistakes.add(*pos, message);
                        None
                    }
                    Found::Unknown => {
                        let message = self.unknown_name(name, false);
                        self.mistakes.add(*pos, message);
                        None
                    }
                };
                let expect = var.as_ref().map(|v| v.ty.clone());
                self.expr(value, expect);
                self.not_a_range(value);
                let Some(var) = var else { return };
                if var.lock {
                    self.mistakes.add(
                        *pos,
                        format!(
                            "`{name}` is locked: it keeps the value it starts with. To change \
                             it, take `lock` off where it's made (line {}).",
                            var.pos.line
                        ),
                    );
                } else if var.counter {
                    self.mistakes.add(
                        *pos,
                        format!(
                            "`{name}` is set by the loop each round, so it can't be changed \
                             inside the loop. To work with a changed value, make a new \
                             variable from it: `{} next: {name};`.",
                            var.ty.word()
                        ),
                    );
                } else if short.is_some() && value.ty == Type::Float && var.ty == Type::Int {
                    self.mistakes.add(
                        *pos,
                        short_made_float(name, "is", short.unwrap_or("+:"), value),
                    );
                } else {
                    self.fit(&var.ty, value, &format!("`{name}`"));
                }
            }
            Statement::Call(e) => self.call_statement(e),
            Statement::Question {
                asks, otherwise, ..
            } => {
                for (question, block) in asks {
                    self.question(question);
                    // After `is hero like Wizard?`, `hero` counts as a Wizard in the block,
                    // as long as the block doesn't give it another value.
                    let narrowed = self.narrowing(question, block);
                    if let Some(n) = &narrowed {
                        self.narrowed.push(n.clone());
                    }
                    // After `is thing can Hittable?`, `thing` keeps its own type and can use
                    // Hittable's methods too.
                    let can = self.can_narrowing(question, block);
                    if let Some(c) = &can {
                        self.also_can.push(c.clone());
                    }
                    self.block(block, &[]);
                    if narrowed.is_some() {
                        self.narrowed.pop();
                    }
                    if can.is_some() {
                        self.also_can.pop();
                    }
                }
                if let Some(block) = otherwise {
                    self.block(block, &[]);
                }
            }
            Statement::Loop { kind, body, .. } => self.repeat(kind, body),
            Statement::Check {
                pos,
                subject,
                whens,
            } => self.check_statement(*pos, subject, whens),
            Statement::Choose {
                pos,
                subject,
                cases,
                or,
            } => self.choose_statement(*pos, subject, cases, or),
            Statement::State(d) => {
                if !self.at_top() {
                    self.mistakes.add(
                        d.pos,
                        format!(
                            "A state is made at the top of the file, not inside a block or \
                             method: move `state {} = [ … ];` out to the top.",
                            d.name
                        ),
                    );
                }
            }
            // Checked with the whole program, in `strict_statements`; `quit;` works anywhere
            // code runs.
            Statement::Strict(_) | Statement::Quit(_) => {}
            Statement::Stop(pos) => self.in_a_loop("stop", *pos),
            Statement::Skip(pos) => self.in_a_loop("skip", *pos),
            Statement::Return { pos, value } => {
                let Some((name, gives)) = self.method.clone() else {
                    self.mistakes.add(
                        *pos,
                        "`return` is only used inside a method, to give back its value and end \
                         it. To stop a loop, write `stop;`.",
                    );
                    if let Some(value) = value {
                        self.expr(value, None);
                    }
                    return;
                };
                match (gives, value) {
                    (None, Some(value)) => {
                        self.expr(value, None);
                        // `update Calm`, `update` and a timer's block aren't methods with a head to change.
                        let fix = if name.contains(' ') || name == "update" {
                            String::new()
                        } else {
                            format!(
                                " To give back a value, write its type after `method`: \
                                 `method int {name}( … )`."
                            )
                        };
                        self.mistakes.add(
                            value.pos,
                            format!(
                                "`{name}` gives nothing back, so its `return` has no value: \
                                 write `return;`.{fix}"
                            ),
                        );
                    }
                    (Some(ty), None) => {
                        self.mistakes.add(
                            *pos,
                            format!(
                                "`{name}` gives back {}, so `return` needs one: `return …;`.",
                                ty.plain()
                            ),
                        );
                    }
                    (Some(ty), Some(value)) => {
                        self.expr(value, Some(ty.clone()));
                        self.not_a_range(value);
                        self.fit(&ty, value, &format!("What `{name}` gives back"));
                    }
                    (None, None) => {}
                }
            }
            Statement::Method(m) => self.method(m),
            Statement::Data(d) => {
                if !self.at_top() {
                    self.mistakes.add(
                        d.pos,
                        format!(
                            "A data block is made at the top of the file, not inside a block or \
                             method: move `data {} {{ … }}` out to the top.",
                            d.name
                        ),
                    );
                }
            }
            Statement::Attach(a) => self.attach_statement(a),
            Statement::Event(d) => {
                if !self.at_top() {
                    self.mistakes.add(
                        d.pos,
                        format!(
                            "An event is declared at the top of the file, for the whole game, or \
                             in a module, for its own: move `event {}( … );` out of here.",
                            d.name
                        ),
                    );
                }
            }
            Statement::Send { .. } => self.send(statement),
            Statement::Link(l) => self.link(l),
            Statement::Wait { pos, kind } => self.wait(*pos, kind),
            Statement::Tween(t) => self.tween(t),
            Statement::Try(t) => self.try_statement(t),
            Statement::Assert { value, message, .. } => self.assert(value, message),
            Statement::Test(t) => self.test(t),
        }
    }

    /// For a `lives: 2;` that names a field of the module whose method this is: the same
    /// statement as a `SetField`, so it's checked (and written) like `pet.hp: 2;`.
    fn own_field_set(&self, statement: &Statement) -> Option<Statement> {
        let Statement::Set {
            pos,
            name,
            value,
            short,
        } = statement
        else {
            return None;
        };
        if !matches!(self.find(name), Found::Field(_)) {
            return None;
        }
        // For `+:` and `-:` the parser wrote the sum out in full; the field side is made again
        // by `set_field`, so only the value after the sign is kept.
        let raw = match (&value.kind, short) {
            (ExprKind::Binary { right, .. }, Some(_)) => (**right).clone(),
            _ => value.clone(),
        };
        let me = Expr::new(ExprKind::Me, *pos);
        Some(Statement::SetField {
            pos: *pos,
            target: Expr::new(
                ExprKind::Field {
                    of: Box::new(me),
                    name: name.clone(),
                    name_pos: *pos,
                },
                *pos,
            ),
            value: raw,
            short: *short,
        })
    }

    /// The mistake for `state` on its own where there's no module's own state to mean.
    pub(super) fn state_outside_module(&self) -> String {
        match &self.module {
            Some(module) => {
                let example = self
                    .states
                    .keys()
                    .min()
                    .map_or("DoorState.Locked".to_string(), |s| self.first_option(s));
                format!(
                    "`{module}` has no state of its own. Give it one, written straight in the \
                     module with the option it starts in: `state: {example};`."
                )
            }
            None => "`state` on its own means a module's own state, inside one of its methods: \
                     `method unlock() { state: DoorState.Shut; }`. To read a module's state, \
                     write `front.state`."
                .to_string(),
        }
    }

    /// `pet.name: "Bo";`, `pet.hp +: 1;`, or a field set inside its module's own method.
    fn set_field(
        &mut self,
        pos: Pos,
        target: &mut Expr,
        value: &mut Expr,
        short: Option<&'static str>,
    ) {
        self.expr(target, None);
        if let ExprKind::Part { .. } = target.kind {
            return self.set_part(pos, target, value, short);
        }
        if let ExprKind::DataField { .. } | ExprKind::Attached { .. } = target.kind {
            return self.set_data(pos, target, value, short);
        }
        let ExprKind::FieldOf { of, name } = &target.kind else {
            let s = shown(target);
            let message = match &target.kind {
                ExprKind::MethodValue { .. } => Some(format!(
                    "`{s}` is a method, so it can't be given a value. To keep a method in a \
                     module, give it a field that holds one: \
                     `method int(int n) rule: nothing;`."
                )),
                ExprKind::StateOption { .. } => Some(format!(
                    "`{s}` is one of a state's options, which never change. To keep an option, \
                     make a variable: `{} now: {s};`.",
                    target.ty.word()
                )),
                _ if target.ty == Type::Unknown => None,
                _ => Some(format!(
                    "Only a variable or a module's field can be given a value, and `{s}` is \
                     neither."
                )),
            };
            if let Some(message) = message {
                self.mistakes.add(pos, message);
            }
            self.expr(value, None);
            return;
        };
        if self.is_host_field(name) {
            let name = name.clone();
            self.host_field_set(&name, pos);
            self.expr(value, None);
            return;
        }
        let me = matches!(of.kind, ExprKind::Me | ExprKind::SelfWord);
        // A `K` (in a method taking `Blueprint K`) has the fields of what it fits.
        let Some(module) = Self::module_of(&of.ty) else {
            unreachable!("a field is only read from a module");
        };
        let field = self
            .field_of(&module, name)
            .expect("a field read is one the module has");
        let s = shown(target);
        if field.kept {
            let message = self.kept_set(&s, name, &module);
            self.mistakes.add(pos, message);
            self.expr(value, None);
            return;
        }
        let from_outside = field.state && !me;
        if from_outside {
            // Said once the value is checked, since the fix names the option it gives.
        } else if self.host_keeps(&field) {
            let message = self.host_kept_set(&s, &module);
            self.mistakes.add(pos, message);
        } else if field.lock {
            self.mistakes.add(
                pos,
                format!(
                    "`{s}` is locked: it keeps the value it starts with. To change it, take `lock` \
                     off its field in `{module}` (line {}).",
                    field.pos.line
                ),
            );
        } else if field.part {
            self.mistakes.add(
                pos,
                format!(
                    "`{s}` is a part of its `{module}`, made with it and owned by it, so it can't \
                     be replaced. To point at another {}, give `{module}` a field with a value: \
                     `{} other: nothing;`.",
                    field.ty.word(),
                    field.ty.word()
                ),
            );
        }
        if let Some(sign) = short {
            let held = Expr {
                kind: ExprKind::FieldOf {
                    of: Box::new(Expr {
                        kind: ExprKind::Held(if matches!(of.kind, ExprKind::Me) {
                            String::new()
                        } else {
                            shown(of)
                        }),
                        pos,
                        ty: of.ty.clone(),
                        maybe_nothing: false,
                        name_at: pos,
                    }),
                    name: name.clone(),
                },
                pos,
                ty: field.ty.clone(),
                maybe_nothing: true,
                name_at: pos,
            };
            let right = std::mem::replace(value, Expr::new(ExprKind::Nothing, pos));
            *value = Expr::new(
                ExprKind::Binary {
                    sign: crate::ast::short_sign(sign),
                    left: Box::new(held),
                    right: Box::new(right),
                },
                pos,
            );
        }
        self.expr(value, Some(field.ty.clone()));
        self.not_a_range(value);
        if from_outside {
            let fix = match self.state_fix(&module, value) {
                StateFix::Call(method) => format!(
                    "Call its method that does it instead: `{}.{method}();`.",
                    shown(of)
                ),
                StateFix::Write { method, call } => format!(
                    "Write a method in `{module}` that changes it: `{method}`, and call that: \
                     `{}.{call};`.",
                    shown(of)
                ),
            };
            self.mistakes.add(
                pos,
                format!(
                    "Only `{module}`'s own methods change its state, so whatever has to happen \
                     along with the change can't be skipped. {fix}"
                ),
            );
        }
        if short.is_some() && value.ty == Type::Float && field.ty == Type::Int {
            self.mistakes.add(
                pos,
                short_made_float(&s, "is", short.unwrap_or("+:"), value),
            );
        } else {
            self.fit(&field.ty, value, &format!("`{s}`"));
        }
    }

    fn in_a_loop(&mut self, word: &str, pos: crate::mistake::Pos) {
        if self.loops == 0 {
            let fix = if word == "stop" && self.method.is_some() {
                " To leave a method, write `return;`."
            } else {
                ""
            };
            self.mistakes.add(
                pos,
                format!("`{word}` only works inside a loop, like `loop 3 {{ … {word}; … }}`.{fix}"),
            );
        }
    }

    fn declare(&mut self, d: &mut Declare, counter_loop: bool) {
        if !self.at_top() || counter_loop {
            // Top variables had their types looked at when they were gathered.
            self.known_type(&mut d.ty, d.ty_pos);
        }
        self.expr(&mut d.value, Some(d.ty.clone()));
        self.not_a_range(&d.value);
        self.fit(&d.ty, &mut d.value, &format!("`{}`", d.name));
        if self.at_top() && !counter_loop {
            // Gathered already; from here on, it can be used.
            self.made_at_top.insert(d.name.clone());
            return;
        }
        let steady = self.steady.remove(&(d as *const Declare as usize));
        let maybe_nothing = !(d.lock || steady) || d.value.maybe_nothing;
        self.make_var(
            &d.name,
            Var {
                ty: d.ty.clone(),
                pos: d.name_pos,
                lock: d.lock,
                maybe_nothing,
                counter: false,
            },
        );
    }

    /// A question asked by `is` or `loop ( … )`: it must say yes or no.
    /// For `is hero like Wizard? then { … }` (or `is thing can Hittable? then { … }`): the
    /// variable and the module (or ability) it counts as in the block, when the question is
    /// only that, `hero` is a variable named on its own, and the
    /// block never gives it another value.
    fn narrowing(&self, question: &crate::ast::Expr, block: &Block) -> Option<(String, Type)> {
        let mut q = question;
        while let ExprKind::Brackets(inner) = &q.kind {
            q = inner;
        }
        let ExprKind::Like {
            value,
            module,
            can: false,
            ..
        } = &q.kind
        else {
            return None;
        };
        let name = super::own::narrowed_name(value)?;
        if name != super::own::SELF && !matches!(self.find(name), Found::Var(_)) {
            return None;
        }
        // `is c like K?`, where `K` holds a kind: `c` counts as the module `K` names.
        let counts_as = match &q.kind {
            ExprKind::Like { kind: true, .. } => self.kind_narrowing(module)?,
            _ if self.is_module(module) => Type::Module(module.as_str().into()),
            _ => return None,
        };
        let mut changed = false;
        crate::walk::each_statement(&block.statements, &mut |s| {
            if matches!(s, Statement::Set { name: n, .. } if n == name) {
                changed = true;
            }
        });
        (!changed).then(|| (name.to_string(), counts_as))
    }

    /// For `is thing can Hittable? then { … }`: the variable and the ability it has too in the
    /// block, when the question is only that, `thing` is a variable named on its own, and the
    /// block never gives it another value.
    fn can_narrowing(
        &self,
        question: &crate::ast::Expr,
        block: &Block,
    ) -> Option<(String, String)> {
        let mut q = question;
        while let ExprKind::Brackets(inner) = &q.kind {
            q = inner;
        }
        let ExprKind::Like {
            value,
            module,
            can: true,
            ..
        } = &q.kind
        else {
            return None;
        };
        let name = super::own::narrowed_name(value)?;
        let ty = match self.find(name) {
            Found::Var(var) => var.ty,
            _ if name == super::own::SELF => value.ty.clone(),
            _ => return None,
        };
        if !self.is_ability(module) || !matches!(ty, Type::Module(_)) {
            return None;
        }
        let mut changed = false;
        crate::walk::each_statement(&block.statements, &mut |s| {
            if matches!(s, Statement::Set { name: n, .. } if n == name) {
                changed = true;
            }
        });
        (!changed).then(|| (name.to_string(), module.clone()))
    }

    fn question(&mut self, question: &mut crate::ast::Expr) {
        self.expr(question, None);
        self.not_a_range(question);
        if !matches!(question.ty, Type::Bool | Type::Unknown) {
            let shown = crate::ast::shown(question);
            let fix = match &question.ty {
                Type::State(state) => {
                    let example = self.first_option(state);
                    format!(" To ask about its option, compare it: `{shown} == {example}`.")
                }
                Type::Int | Type::Float | Type::BigInt => {
                    format!(" Compare it to make a question: `{shown} > 0`.")
                }
                Type::Text => format!(" Compare it to make a question: `{shown} == \"…\"`."),
                Type::Module(_) => {
                    format!(" To ask whether it's there, write `{shown} != nothing`.")
                }
                Type::Any => format!(" Take it out into a `bool` first: `bool yes: {shown};`."),
                Type::Array(_) => {
                    format!(" To ask whether it has items, write `{shown}.count() > 0`.")
                }
                _ => " Ask a question that gives `true` or `false`, like `hp > 0`.".to_string(),
            };
            self.mistakes.add(
                question.pos,
                format!(
                    "A question needs a yes or no (`true` or `false`), but `{shown}` is {}.{fix}",
                    question.ty.plain()
                ),
            );
        }
    }

    /// A block's statements, in a new scope holding `vars` (a loop's counter, say).
    pub(super) fn block(&mut self, block: &mut Block, vars: &[(String, Var)]) {
        steady(&block.statements, &mut self.steady);
        self.scopes.push(HashMap::new());
        for (name, var) in vars {
            self.make_var(name, var.clone());
        }
        for statement in &mut block.statements {
            self.statement(statement);
        }
        self.scopes.pop();
        self.after_destroy_self(block);
        self.after_leaving(block);
    }

    /// A method's (or a block made on the spot's) statements, with its values: like
    /// [`Self::block`], except that a value may share a field's name and hide it inside, where
    /// `self.` still reaches the field (`method setHp(int hp) { self.hp: hp; }`).
    pub(super) fn method_block(&mut self, block: &mut Block, vars: &[(String, Var)]) {
        steady(&block.statements, &mut self.steady);
        self.scopes.push(HashMap::new());
        for (name, var) in vars {
            self.make_value(name, var.clone());
        }
        for statement in &mut block.statements {
            self.statement(statement);
        }
        self.scopes.pop();
        self.after_destroy_self(block);
        self.after_leaving(block);
    }

    fn repeat(&mut self, kind: &mut LoopKind, body: &mut Block) {
        let mut vars = Vec::new();
        // A counting loop's variable lives in a scope around the loop's own block.
        let mut outer_scope = false;
        match kind {
            LoopKind::Forever => {}
            LoopKind::Times(times) => {
                self.expr(times, None);
                self.not_a_range(times);
                if !matches!(times.ty, Type::Int | Type::Unknown) {
                    let shown = crate::ast::shown(times);
                    let message = if times.ty == Type::Bool {
                        format!(
                            "To repeat while a question says yes, put it in brackets: \
                             `loop ({shown}) {{ … }}`."
                        )
                    } else {
                        format!(
                            "`loop` repeats a whole number of times, but `{shown}` is {}.{}",
                            times.ty.plain(),
                            if times.ty == Type::Float {
                                // A `(` straight after `loop` starts a question, so a sum is
                                // rounded on a line of its own first.
                                if needs_brackets(times) {
                                    let bare = match &times.kind {
                                        ExprKind::Brackets(inner) => crate::ast::shown(inner),
                                        _ => shown.clone(),
                                    };
                                    let times = self.free_name("times");
                                    format!(
                                        " Round it first, on a line of its own: \
                                         `int {times}: ({bare}).round();`, then \
                                         `loop {times} {{ … }}`."
                                    )
                                } else {
                                    format!(" Round it first: `loop {shown}.round() {{ … }}`.")
                                }
                            } else {
                                " Give it an `int`, like `loop 3 { … }`.".to_string()
                            }
                        )
                    };
                    self.mistakes.add(times.pos, message);
                }
            }
            LoopKind::While(question) => {
                self.expr(question, None);
                if question.ty == Type::Int {
                    let shown = crate::ast::shown(question);
                    self.mistakes.add(
                        question.pos,
                        format!(
                            "`loop ( … )` repeats while a question says yes. To repeat a number \
                             of times, leave out the brackets: `loop {shown} {{ … }}`."
                        ),
                    );
                } else {
                    self.question(question);
                }
            }
            LoopKind::Count {
                start,
                keep_going,
                change,
            } => {
                self.scopes.push(HashMap::new());
                outer_scope = true;
                self.declare(start, true);
                self.question(keep_going);
                self.statement(change);
            }
            LoopKind::In { vars: own, over } => {
                for v in own.iter_mut() {
                    self.known_type(&mut v.ty, v.ty_pos);
                }
                let types = self.loop_over(own, over);
                for (v, (ty, maybe_nothing)) in own.iter().zip(types) {
                    vars.push((
                        v.name.clone(),
                        Var {
                            ty,
                            pos: v.name_pos,
                            lock: false,
                            maybe_nothing,
                            counter: true,
                        },
                    ));
                }
            }
        }
        self.loops += 1;
        self.block(body, &vars);
        self.loops -= 1;
        if outer_scope {
            self.scopes.pop();
        }
    }

    pub(super) fn method(&mut self, m: &mut Method) {
        if !self.at_top() {
            self.mistakes.add(
                m.pos,
                format!(
                    "A method is written at the top of the file, not inside a block or another \
                     method: move `method {}( … ) {{ … }}` out to the top.",
                    m.name
                ),
            );
            return;
        }
        // Defaults were checked when the method was gathered.
        let params: Vec<(String, Var)> = m
            .params
            .iter()
            .map(|p| {
                (
                    p.name.clone(),
                    Var {
                        ty: p.ty.clone(),
                        pos: p.pos,
                        lock: false,
                        maybe_nothing: true,
                        counter: false,
                    },
                )
            })
            .collect();
        self.method = Some((m.name.clone(), m.gives.as_ref().map(|(ty, _)| ty.clone())));
        // A `Blueprint K` it takes stands for a type inside it too.
        let mut kinds = self.kind_params.clone();
        kinds.extend(super::blueprints::kinds_taken(&m.params));
        let outer_kinds = std::mem::replace(&mut self.kind_params, kinds);
        let loops = std::mem::take(&mut self.loops);
        let place = super::time::Place::Method {
            name: m.name.clone(),
            is_async: m.is_async,
        };
        let outer_place = std::mem::replace(&mut self.place, place);
        let outer_wait = self.first_wait.take();
        self.method_block(&mut m.body, &params);
        self.needs_async(m);
        self.first_wait = outer_wait;
        self.place = outer_place;
        self.loops = loops;
        self.method = None;
        self.kind_params = outer_kinds;
        if let Some((ty, _)) = &m.gives {
            if !always_returns(&m.body.statements) {
                self.mistakes.add(
                    m.pos,
                    format!(
                        "`{}` gives back {}, but can reach its end without giving one: every way \
                         through it needs a `return …;`.",
                        m.name,
                        ty.plain()
                    ),
                );
            }
        }
    }
}

/// Whether statements always end in `return` (or never end at all): then a method can't reach
/// its end without giving back its value.
pub(super) fn always_returns(statements: &[Statement]) -> bool {
    statements.iter().any(|s| match s {
        Statement::Return { .. } => true,
        // `destroy self;` ends the code it's in, giving back nothing.
        s if super::own::destroys_self(s) => true,
        Statement::Question {
            asks,
            otherwise: Some(last),
            ..
        } => {
            asks.iter().all(|(_, b)| always_returns(&b.statements))
                && always_returns(&last.statements)
        }
        Statement::Loop {
            kind: LoopKind::Forever,
            body,
            ..
        } => !stops(&body.statements),
        // A `check` covers every option, so one of its `when`s always runs.
        Statement::Check { whens, .. } => {
            !whens.is_empty() && whens.iter().all(|w| always_returns(&w.body.statements))
        }
        // With an `or`, one of its blocks always runs.
        Statement::Choose { or: Some(_), .. } => s
            .choose_blocks()
            .iter()
            .all(|b| always_returns(&b.statements)),
        // Either the `try` block runs to its end, or the `error` block runs.
        Statement::Try(t) => {
            always_returns(&t.body.statements) && always_returns(&t.handler.statements)
        }
        _ => false,
    })
}

/// Whether a loop's own statements have a `stop` for it (not one belonging to a loop inside).
fn stops(statements: &[Statement]) -> bool {
    statements.iter().any(|s| match s {
        Statement::Stop(_) => true,
        Statement::Question {
            asks, otherwise, ..
        } => {
            asks.iter().any(|(_, b)| stops(&b.statements))
                || otherwise.as_ref().is_some_and(|b| stops(&b.statements))
        }
        Statement::Check { whens, .. } => whens.iter().any(|w| stops(&w.body.statements)),
        Statement::Choose { .. } => s.choose_blocks().iter().any(|b| stops(&b.statements)),
        Statement::Try(t) => stops(&t.body.statements) || stops(&t.handler.statements),
        _ => false,
    })
}

pub(super) fn too_early(name: &str, line: usize) -> String {
    format!(
        "`{name}` is used here before it's made, on line {line}. Move the line that makes it \
         above the line that uses it."
    )
}

/// Whether a value needs brackets around it before a tool can follow it: `(1 + 1.5).round()`,
/// but `hp.round()`.
fn needs_brackets(e: &Expr) -> bool {
    !matches!(
        e.kind,
        ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Name(_)
            | ExprKind::Call { .. }
            | ExprKind::CallValue { .. }
            | ExprKind::Tool { .. }
            | ExprKind::Field { .. }
            | ExprKind::FieldOf { .. }
            | ExprKind::ModuleCall { .. }
            | ExprKind::Index { .. }
            | ExprKind::Part { .. }
            | ExprKind::DataField { .. }
            | ExprKind::Attached { .. }
            | ExprKind::LibValue { .. }
            | ExprKind::Delta
            | ExprKind::Convert(_)
    )
}

/// The mistake for `+:`, `-:`, `*:` or `/:` (`short`) that would make `s`, an `int`, a
/// `float`; `is` says whether `s` "is" one or "holds" one. `value` is the sum written out.
pub(super) fn short_made_float(s: &str, is: &str, short: &str, value: &Expr) -> String {
    let right = match &value.kind {
        ExprKind::Binary { right, .. } => shown(right),
        _ => shown(value),
    };
    match short {
        "/:" => format!(
            "`{s}` {is} an `int`, and `/` always gives a `float`, even between two `int`s, so \
             `{s} /: {right}` would make it a `float`. Round it as it's divided: \
             `{s}: ({s} / {right}).floor();`, or `.round()` or `.ceil()`."
        ),
        "*:" => format!(
            "`{s}` {is} an `int`, but this would make it a `float`. Round it as it's multiplied: \
             `{s}: ({s} * {right}).round();`, or `.floor()` or `.ceil()`."
        ),
        _ => format!(
            "`{s}` {is} an `int`, but this would make it a `float`. Round the value first: \
             `.round()`, `.floor()` or `.ceil()`."
        ),
    }
}

/// Notes in `out` each variable declared in `statements` that's an `int`, `float`, `string` or
/// `bool` given a value, and never set again anywhere after it in the block (inside blocks,
/// loops and blocks made on the spot too): it can never be nothing (decision 197). Only these
/// plain types are noted, as nothing but setting the variable itself changes them. When
/// checks are written the old way (`crate::luau::write_checks_as_calls`), none are.
fn steady(statements: &[Statement], out: &mut std::collections::HashSet<usize>) {
    if crate::luau::checks_as_calls() {
        return;
    }
    for (i, statement) in statements.iter().enumerate() {
        let Statement::Declare(d) = statement else {
            continue;
        };
        if d.lock
            || !matches!(
                d.ty,
                crate::ast::Type::Int
                    | crate::ast::Type::Float
                    | crate::ast::Type::Text
                    | crate::ast::Type::Bool
            )
        {
            continue;
        }
        let mut set = false;
        crate::walk::each_statement(&statements[i + 1..], &mut |s| {
            if let Statement::Set { name, .. } = s {
                set |= *name == d.name;
            }
        });
        if !set {
            out.insert(d as *const Declare as usize);
        }
    }
}
