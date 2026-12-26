//! The checker finds mistakes the program's shape alone can't show: names that aren't known,
//! values of the wrong type, `stop` outside a loop. It works out the type of every value, and
//! whether it might be `nothing`, which the Luau writer needs.
//!
//! `statements.rs` checks statements and methods; `values.rs` checks values; `states.rs`
//! checks states, `check` and everything else about states' options; `modules.rs` checks
//! modules, `new`, fields and methods used with `.`, `like` and `destroy`; `abilities.rs`
//! checks abilities, the `can` after a module's name, and `is x can Hittable?`; `arrays.rs` checks
//! arrays and grids, their tools and loops through them; `maths.rs` checks vectors, rotations,
//! colours, and the `Maths` and `Random` tools; `data.rs` checks data blocks, their values and
//! `attach`; `time.rs` checks what reacts over time: `update`, `enter` and `exit`, waiting and
//! the `async` mark, timers and tweens; `generators.rs` checks a game's own random numbers
//! (`Random dice: 42;`) and springs (`Spring cam: 0.3;`); `events.rs` checks events, `send` and links;
//! `hints.rs` checks a field's hints for a Properties panel (`(0..10, "How fast")`);
//! `blueprints.rs` checks `Blueprint`, a module's name as a value, and the `K` a method's head makes of
//! one; `host.rs` gives every module the fields a host gives modules (section 18); `kept.rs` has
//! the mistakes for `stateTime` and `stateOrigin`, which Cas keeps for a module's state;
//! `written.rs` finds a statement as it was written, for fixes built from the programmer's own line.

mod abilities;
mod arrays;
mod bare;
mod blueprints;
mod choose;
mod data;
mod events;
mod generators;
mod hints;
mod host;
mod kept;
mod maths;
mod modules;
mod own;
mod regiven;
mod typed;
pub(crate) use own::destroys_self;
mod json;
pub mod problems;
pub(crate) mod saves;
/// Cas's own check of a save's name, for an engine giving `Save` a store of its own (0.48).
pub use saves::{bad_name_message, good_save_name, windows_keeps};
mod statements;
mod states;
mod time;
mod values;
mod written;

use std::collections::{HashMap, HashSet};

use crate::ast::{Expr, ExprKind, Param, Program, Statement, Type};
use crate::mistake::{Mistakes, Pos};
use data::DataInfo;
use modules::{FieldInfo, ModuleInfo};
use states::StateInfo;

/// The biggest whole number an `int` holds (RULEBOOK section 3): as far as Luau holds whole
/// numbers exactly.
pub const INT_MAX: u64 = 9_007_199_254_740_991;

/// Checks `program`. `sources` holds each file's text, by its number, so a mistake can offer
/// a fix built from the line as it was written.
pub fn check(program: &mut Program, mistakes: &mut Mistakes, sources: Vec<String>) {
    let mut checker = Checker::new(mistakes, sources);
    checker.check_program(program);
}

impl<'m> Checker<'m> {
    fn new(mistakes: &'m mut Mistakes, sources: Vec<String>) -> Checker<'m> {
        Checker {
            mistakes,
            sources,
            top: HashMap::new(),
            methods: HashMap::new(),
            states: HashMap::new(),
            modules: HashMap::new(),
            data: HashMap::new(),
            attached: HashMap::new(),
            events: HashMap::new(),
            place: time::Place::Top,
            first_wait: None,
            made_at_top: HashSet::new(),
            not_ready: HashMap::new(),
            said_not_ready: HashSet::new(),
            steady: HashSet::new(),
            scopes: Vec::new(),
            method: None,
            module: None,
            loops: 0,
            tests: HashMap::new(),
            imported_vars: HashMap::new(),
            group_ok: false,
            partial_data: false,
            narrowed: Vec::new(),
            also_can: Vec::new(),
            host_fields: Vec::new(),
            host_library: None,
            in_static: None,
            kind_params: Vec::new(),
            kind_names: HashMap::new(),
        }
    }

    #[cfg(test)]
    fn for_tests(mistakes: &'m mut Mistakes, source: &str) -> Checker<'m> {
        Checker::new(mistakes, vec![source.to_string()])
    }

    fn check_program(&mut self, program: &mut Program) {
        self.host_fields = program.host_fields.clone();
        self.host_library = program.host_library;
        let checker = self;
        typed::fill(&mut program.statements);
        checker.gather_states(&program.statements);
        checker.gather_data_names(&program.statements);
        checker.gather_ability_names(&program.statements);
        checker.gather_module_names(&program.statements);
        checker.typed_modules(&program.statements);
        checker.gather_data_insides(&mut program.statements);
        checker.gather_module_insides(&mut program.statements);
        checker.gather_events(&mut program.statements);
        checker.gather_attaches(&program.statements);
        checker.gather(&mut program.statements);
        checker.imported_vars = std::mem::take(&mut program.imported_vars);
        checker.strict_statements(program);
        let mut file = None;
        for statement in &mut program.statements {
            let here = statement.pos().file;
            if file != Some(here) {
                file = Some(here);
                for name in checker.imported_vars.remove(&here).unwrap_or_default() {
                    checker.made_at_top.insert(name);
                }
            }
            checker.statement(statement);
        }
        checker.finish_modules(program);
    }
}

impl Checker<'_> {
    /// `strict;`: only at the very top of `main.cas`, once. Sets `program.strict`.
    fn strict_statements(&mut self, program: &mut Program) {
        for s in &program.statements {
            let Statement::Strict(pos) = s else { continue };
            if program.library_files.contains(&pos.file) {
                self.mistakes.hint(
                    *pos,
                    "`strict;` in a library has no effect: only the game's own `main.cas` decides \
                     whether problems stop the whole game. It can be left in, or taken out.",
                );
                continue;
            }
            let message = if !program.strict_allowed {
                "`strict;` goes only at the top of `main.cas`, the file a game starts from, and \
                 counts for the whole game. Take it out here, and write it on the first line of \
                 `main.cas` instead."
            } else if pos.file != 0 {
                "`strict;` goes only at the top of `main.cas`, and counts for the whole game. Take \
                 it out of this file, and write it on the first line of `main.cas` instead."
            } else if program.strict {
                "`strict;` is written once, at the top of `main.cas`. Take this one out."
            } else {
                program.strict = true;
                continue;
            };
            self.mistakes.add(*pos, message);
        }
    }
}

/// A variable, as the checker knows it.
#[derive(Clone)]
struct Var {
    ty: Type,
    pos: Pos,
    lock: bool,
    /// Whether it might hold `nothing` while running.
    maybe_nothing: bool,
    /// A range loop's counter, which the loop sets on its own.
    counter: bool,
}

/// What a call needs to know about a method.
#[derive(Clone)]
struct Signature {
    pos: Pos,
    gives: Option<Type>,
    params: Vec<(String, Type, Option<Expr>)>,
    /// Marked `async`: a call runs it alongside, giving a `Task`.
    is_async: bool,
    /// A module's method marked `private`: only its own code (and modules built on it) calls
    /// it.
    private: bool,
    /// A module's method marked `static`: it belongs to the template, not to one copy.
    is_static: bool,
}

struct Checker<'m> {
    mistakes: &'m mut Mistakes,
    /// Each file's text, by its number: see [`Checker::written`].
    sources: Vec<String>,
    /// Variables made at the top of the file, by name.
    top: HashMap<String, Var>,
    /// Every method, by name. Methods are only made at the top of a file.
    methods: HashMap<String, Signature>,
    /// Every state, by name. States are only made at the top of a file too.
    states: HashMap<String, StateInfo>,
    /// Every module and assembly, by name, made at the top of a file like states.
    modules: HashMap<String, ModuleInfo>,
    /// Every data block, by name, made at the top of a file like states.
    data: HashMap<String, DataInfo>,
    /// For each state, the data blocks attached to it, and where each `attach` is.
    attached: HashMap<String, Vec<(String, Pos)>>,
    /// Game-wide events, by name, made at the top of a file. A module's own are in its info.
    events: HashMap<String, events::EventInfo>,
    /// Where the code being checked runs, which decides whether it can wait.
    place: time::Place,
    /// In a method not marked `async`: the first line that waits, and with which word.
    first_wait: Option<(usize, String)>,
    /// Top variables whose line has been passed, outside methods: using one before that is a
    /// mistake.
    made_at_top: HashSet<String>,
    /// Top variables that have no value yet while single modules are made, by name: where each
    /// is written, and why it isn't ready (see [`Checker::before_the_top`]).
    not_ready: HashMap<String, (Pos, modules::Unready)>,
    /// The modules told of a top variable that isn't ready, with its name.
    said_not_ready: HashSet<(String, String)>,
    /// Local variables (by where their `Declare` is) that are given a value that isn't
    /// nothing and never set again in their block: they're never nothing, so using one needs
    /// no check (decision 197). See [`statements::steady`].
    steady: HashSet<usize>,
    /// Variables inside blocks and methods, innermost last.
    scopes: Vec<HashMap<String, Var>>,
    /// The method being checked: its name and what it gives back.
    method: Option<(String, Option<Type>)>,
    /// The module whose method (or field) is being checked, whose fields and methods can be
    /// named on their own.
    module: Option<String>,
    /// How many loops the statement being checked is inside.
    loops: usize,
    /// Every test's name, by its file, and where it's written: each needs its own.
    tests: HashMap<(usize, String), Pos>,
    /// For a program made of several files: the variables each file imports, which count as
    /// made from that file's first line.
    imported_vars: HashMap<usize, Vec<String>>,
    /// Set while checking the right side of `in`, the one place a group (an option with
    /// options inside it) can be written as a value.
    group_ok: bool,
    /// Set while checking an `attach`'s values, where an inner option may give only some
    /// values and take the rest from its outer options.
    partial_data: bool,
    /// Variables that count as another module for now, innermost last: after
    /// `is hero like Wizard? then`, `hero` counts as a Wizard in that block.
    narrowed: Vec<(String, Type)>,
    /// Variables that have an ability for now, innermost last: after
    /// `is thing can Hittable? then`, `thing` keeps its type and can use Hittable's methods too.
    also_can: Vec<(String, String)>,
    /// The fields a host gives every module (section 18), from the program.
    host_fields: Vec<(String, Type)>,
    /// The host's library's file, from the program: its `lock` fields are the host's to keep.
    host_library: Option<usize>,
    /// Checking a static method or a static field's starting value, which belong to the
    /// template: there's no copy whose fields or methods could be used by name alone.
    /// Holds what's being checked: whether it's a method, and its name.
    in_static: Option<(bool, String)>,
    /// In the head and insides of a method taking a `Blueprint K`: each such value's name, which
    /// stands for a type there, and what every module it names fits (decision 162).
    kind_params: Vec<(String, Option<std::rc::Rc<str>>)>,
    /// Every name a method's head gives to a `Blueprint`, and where: `K` written as a type outside
    /// its method gets a mistake saying where it can be used.
    kind_names: HashMap<String, Pos>,
}

/// What a name means where it's used.
enum Found {
    Var(Var),
    Method,
    State,
    /// A module, by its name.
    Module,
    /// A data block's shape, by its name.
    Data,
    /// A field of the module whose method is being checked.
    Field(FieldInfo),
    /// A method of the module whose method is being checked.
    OwnMethod(Signature),
    /// A variable made at the top of the file further down, used above its line.
    TooEarly(Var),
    Unknown,
}

impl Checker<'_> {
    /// Before anything else: every variable and method made at the top of the file, so methods
    /// can use them and calls can come before the method they call.
    fn gather(&mut self, statements: &mut [Statement]) {
        let mut unready = modules::unready(statements);
        for statement in statements.iter_mut() {
            match statement {
                Statement::Declare(d) => {
                    self.known_type(&mut d.ty, d.ty_pos);
                    if self.already_named(&d.name, d.name_pos, "a variable") {
                        continue;
                    }
                    if let Some(why) = unready.remove(&d.name) {
                        self.not_ready.insert(d.name.clone(), (d.pos, why));
                    }
                    let maybe_nothing = !d.lock
                        || (self.can_be_nothing(&d.value) && !self.bare_option_of(&d.ty, &d.value));
                    self.top.insert(
                        d.name.clone(),
                        Var {
                            ty: d.ty.clone(),
                            pos: d.name_pos,
                            lock: d.lock,
                            maybe_nothing,
                            counter: false,
                        },
                    );
                }
                Statement::Method(m) => {
                    self.head_types(&mut m.gives, &mut m.params);
                    if self.already_named(&m.name, m.name_pos, "a method") {
                        continue;
                    }
                    self.defaults(&mut m.params);
                    let params = m
                        .params
                        .iter()
                        .map(|p| (p.name.clone(), p.ty.clone(), p.default.clone()))
                        .collect();
                    self.methods.insert(
                        m.name.clone(),
                        Signature {
                            pos: m.name_pos,
                            gives: m.gives.as_ref().map(|(ty, _)| ty.clone()),
                            params,
                            is_async: m.is_async,
                            private: false,
                            is_static: false,
                        },
                    );
                }
                _ => {}
            }
        }
    }

    /// A method's default values: fixed values that fit, after every value without one.
    fn defaults(&mut self, params: &mut [Param]) {
        let mut default_seen: Option<&str> = None;
        for p in params.iter_mut() {
            match &mut p.default {
                Some(value) => {
                    if self.uses_names(value) && !self.bare_option_of(&p.ty, value) {
                        self.mistakes.add(
                            value.pos,
                            format!(
                                "A default value is written out in full, like `int {}: 1`: it \
                                 can't use variables or call methods. To work one out, give \
                                 `{}` the default `nothing`, and work it out inside the method \
                                 when it's `nothing`.",
                                p.name, p.name
                            ),
                        );
                        continue;
                    }
                    self.expr(value, Some(p.ty.clone()));
                    self.fit(&p.ty, value, &format!("`{}`", p.name));
                    default_seen.get_or_insert(&p.name);
                }
                None => {
                    if let Some(earlier) = default_seen {
                        self.mistakes.add(
                            p.pos,
                            format!(
                                "Values with a default go after the ones without: `{}` has none, \
                                 but comes after `{earlier}`, which has one.",
                                p.name
                            ),
                        );
                    }
                }
            }
        }
    }

    /// Whether a name made at the top of the file is taken already, saying so if it is.
    /// `this` says what the new one is ("a variable"), for when the one already taken is
    /// further down the file (states are gathered first): the mistake goes on the later line.
    fn already_named(&mut self, name: &str, pos: Pos, this: &str) -> bool {
        let earlier = self.named_at_top(name);
        if let Some((what, at)) = earlier {
            let (here, what, line) = if at > pos {
                (at, this, pos.line)
            } else {
                (pos, what, at.line)
            };
            self.mistakes.add(
                here,
                format!(
                    "There's already {what} called `{name}` (line {line}). Give this one another \
                     name."
                ),
            );
        }
        earlier.is_some()
    }

    /// What a name at the top of the file already is, and where it was made.
    fn named_at_top(&self, name: &str) -> Option<(&'static str, Pos)> {
        match (
            self.top.get(name),
            self.methods.get(name),
            self.states.get(name),
        ) {
            (Some(v), _, _) => Some(("a variable", v.pos)),
            (_, Some(m), _) => Some(("a method", m.pos)),
            (_, _, Some(s)) => Some(("a state", s.pos)),
            _ if self.data.contains_key(name) => Some(("a data block", self.data[name].pos)),
            _ if self.events.contains_key(name) => Some(("an event", self.events[name].pos)),
            _ => self.modules.get(name).map(|m| {
                let what = if m.ability {
                    "an ability"
                } else if m.assembly {
                    "an assembly"
                } else {
                    "a module"
                };
                (what, m.pos)
            }),
        }
    }

    /// Makes a variable inside a block or method, unless its name can already be seen.
    fn make_var(&mut self, name: &str, var: Var) {
        self.make_named(name, var, false);
    }

    /// Makes one of a method's (or a block's) values: like [`Self::make_var`], except that it
    /// may share a field's name, and then hides the field inside (decision 171).
    fn make_value(&mut self, name: &str, var: Var) {
        self.make_named(name, var, true);
    }

    fn make_named(&mut self, name: &str, var: Var, hides_field: bool) {
        let earlier = self
            .scopes
            .iter()
            .rev()
            .find_map(|s| s.get(name))
            .map(|v| ("a variable", v.pos))
            .or_else(|| {
                self.member(name)
                    .filter(|(what, _)| !(hides_field && *what == "a field"))
            })
            .or_else(|| self.named_at_top(name));
        if let Some((what, at)) = earlier {
            self.mistakes.add(
                var.pos,
                format!(
                    "There's already {what} called `{name}` (line {}). A name means one thing at \
                     a time, so give this one another name.",
                    at.line
                ),
            );
            return;
        }
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), var);
        }
    }

    /// A field or method of the module whose method is being checked, and where it's made.
    pub(super) fn member(&self, name: &str) -> Option<(&'static str, Pos)> {
        let module = self.module.as_ref()?;
        if let Some(f) = self.field_of(module, name) {
            return Some(("a field", f.pos));
        }
        self.method_of(module, name).map(|m| ("a method", m.pos))
    }

    fn find(&self, name: &str) -> Found {
        match self.find_unnarrowed(name) {
            Found::Var(mut var) => {
                if let Some((_, ty)) = self.narrowed.iter().rev().find(|(n, _)| n == name) {
                    var.ty = ty.clone();
                }
                Found::Var(var)
            }
            other => other,
        }
    }

    fn find_unnarrowed(&self, name: &str) -> Found {
        if let Some(var) = self.scopes.iter().rev().find_map(|s| s.get(name)) {
            return Found::Var(var.clone());
        }
        if let Some(module) = &self.module {
            if let Some(f) = self.field_of(module, name) {
                return Found::Field(f);
            }
            if let Some(m) = self.method_of(module, name) {
                return Found::OwnMethod(m);
            }
        }
        if let Some(var) = self.top.get(name) {
            if self.method.is_none() && !self.made_at_top.contains(name) {
                return Found::TooEarly(var.clone());
            }
            let mut var = var.clone();
            // A method can run before the top of the file has reached the variable's line,
            // so inside a method it might still be nothing.
            if self.method.is_some() {
                var.maybe_nothing = true;
            }
            return Found::Var(var);
        }
        if self.methods.contains_key(name) {
            return Found::Method;
        }
        if self.states.contains_key(name) {
            return Found::State;
        }
        if self.modules.contains_key(name) {
            return Found::Module;
        }
        if self.data.contains_key(name) {
            return Found::Data;
        }
        Found::Unknown
    }

    /// The mistake for a name Cas doesn't know, with a hint when one helps.
    fn unknown_name(&self, name: &str, as_method: bool) -> String {
        // `Print`, `random.int(…)`: Cas's own word in the wrong capitals. A type that's never
        // a value (`timer: 0;` with no `timer` made) is a name the program forgot to make.
        if let Some(right) = crate::words::capitals_of_cas_word(name).filter(|right| {
            crate::ast::Type::from_word(right).is_none() || crate::parser::LIBRARIES.contains(right)
        }) {
            return format!(
                "Cas doesn't know `{name}`. Capitals matter in names: write `{right}`."
            );
        }
        if let Some(hint) = crate::words::other_languages_word(name) {
            return hint;
        }
        if name == "all" || name == "first" {
            let what = if name == "all" { "all" } else { "the first" };
            return format!(
                "Cas doesn't know `{name}`. To wait for {what} of several tasks, name them in \
                 brackets after `await`: `await {name}(openA, openB);`. As a name, `{name}` is \
                 made with its type first, as in `int {name}: 0;`."
            );
        }
        let visible = self
            .scopes
            .iter()
            .flat_map(|s| s.keys())
            .chain(self.top.keys())
            .chain(self.methods.keys())
            .chain(self.states.keys())
            .chain(self.modules.keys())
            .chain(self.data.keys());
        for known in visible {
            if known.eq_ignore_ascii_case(name) {
                return format!(
                    "Cas doesn't know `{name}`. Capitals matter in names: did you mean `{known}`?"
                );
            }
        }
        if as_method {
            format!(
                "Cas doesn't know a method called `{name}`. Check its spelling, or write the \
                 method: `method {name}() {{ … }}`."
            )
        } else {
            format!(
                "Cas doesn't know `{name}`. A variable is made with its type first, as in \
                 `int {name}: 0;`."
            )
        }
    }
}

impl Checker<'_> {
    /// Whether a value uses a variable or calls a method anywhere inside it. A state's option
    /// (`Mood.Calm`) is written out in full, so it doesn't count.
    fn uses_names(&self, e: &Expr) -> bool {
        uses_names(e, &|name| self.states.contains_key(name))
    }

    /// Whether a value, as written, might be `nothing`, before the checker has looked at it:
    /// only plain written values, and states' options, are sure not to be.
    fn can_be_nothing(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Unary { value, .. } | ExprKind::Brackets(value) => self.can_be_nothing(value),
            _ => !self.option_written(e) && can_be_nothing(e),
        }
    }

    /// Whether a value is a state's option written out: `GameState.ActiveGame.Combat`.
    fn option_written(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Field { of, .. } => self.option_written(of),
            ExprKind::Name(name) => self.states.contains_key(name),
            ExprKind::StateOption { .. } => true,
            _ => false,
        }
    }
}

/// Whether a value uses a variable or calls a method anywhere inside it. A state's option
/// written out (`Mood.Calm`, `Pose.Run.speed`), starting with a name `is_state` says is a
/// state's, doesn't count.
fn uses_names(e: &Expr, is_state: &dyn Fn(&str) -> bool) -> bool {
    let uses_names = |e: &Expr| uses_names(e, is_state);
    match &e.kind {
        ExprKind::Name(_)
        | ExprKind::Call { .. }
        | ExprKind::CallValue { .. }
        | ExprKind::ModuleCall { .. }
        | ExprKind::New { .. }
        | ExprKind::FieldOf { .. }
        | ExprKind::BlueprintValue(_)
        | ExprKind::Me
        | ExprKind::SelfWord
        | ExprKind::Held(_)
        | ExprKind::ModuleName(_)
        | ExprKind::MethodValue { .. }
        | ExprKind::Block { .. }
        | ExprKind::Delta
        | ExprKind::Await(_)
        | ExprKind::Together { .. }
        | ExprKind::Timer { .. }
        | ExprKind::Tween(_) => true,
        ExprKind::Like { value, .. } => uses_names(value),
        ExprKind::StateOption { .. } => false,
        ExprKind::Field { of, .. } => match &of.kind {
            ExprKind::Name(name) => !is_state(name),
            _ => uses_names(of),
        },
        ExprKind::Pick { subject, branches } => {
            uses_names(subject) || branches.iter().any(|b| uses_names(&b.value))
        }
        ExprKind::Choose { subject, cases, or } => {
            subject.as_deref().is_none_or(uses_names)
                || cases
                    .iter()
                    .any(|c| c.tests.iter().any(&uses_names) || uses_names(&c.then))
                || or.as_ref().is_some_and(|(_, v)| uses_names(v))
        }
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Text(_)
        | ExprKind::Bool(_)
        | ExprKind::Nothing => false,
        ExprKind::Template(pieces) => pieces.iter().any(|p| match p {
            crate::ast::TextPiece::Value(v, _) => uses_names(v),
            crate::ast::TextPiece::Text(_) => false,
        }),
        // `Maths.sqrt(16)` and `Random.int(1, 6)` are worked out, like any call.
        ExprKind::Tool { of, .. } if matches!(of.kind, ExprKind::Library(_)) => true,
        ExprKind::Tool { of, args, .. } => {
            uses_names(of) || args.iter().any(|a| uses_names(&a.value))
        }
        ExprKind::Unary { value, .. } | ExprKind::Brackets(value) | ExprKind::ToBig(value) => {
            uses_names(value)
        }
        ExprKind::Binary { left, right, .. } => uses_names(left) || uses_names(right),
        ExprKind::Either { question, yes, no } => {
            uses_names(question) || uses_names(yes) || uses_names(no)
        }
        ExprKind::Range { from, to, by } => {
            uses_names(from) || uses_names(to) || by.as_deref().is_some_and(uses_names)
        }
        ExprKind::In { value, range } => uses_names(value) || uses_names(range),
        ExprKind::List(items) => items
            .iter()
            .any(|i| uses_names(&i.value) || i.key.as_ref().is_some_and(uses_names)),
        ExprKind::Index { of, keys } => uses_names(of) || keys.iter().any(&uses_names),
        // `Maths.pi` and `Vector3.up` are written out in full; tools on them are calls.
        ExprKind::Library(_) | ExprKind::LibValue { .. } => false,
        ExprKind::Convert(inner)
        | ExprKind::Part { of: inner, .. }
        | ExprKind::DataField { of: inner, .. }
        | ExprKind::Attached { of: inner, .. } => uses_names(inner),
        ExprKind::DataValue(fields) => fields.iter().any(|(_, _, v)| uses_names(v)),
    }
}

/// Whether a value, as written, might be `nothing`, before the checker has looked at it: only
/// plain written values are sure not to be.
fn can_be_nothing(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Text(_)
        | ExprKind::Template(_)
        | ExprKind::Bool(_)
        | ExprKind::List(_)
        | ExprKind::DataValue(_)
        | ExprKind::LibValue { .. } => false,
        ExprKind::Unary { value, .. } | ExprKind::Brackets(value) => can_be_nothing(value),
        _ => true,
    }
}
