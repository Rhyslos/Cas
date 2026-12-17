//! Writing modules as Luau, and what's done with them: fields, calls with `.`, `new`, setting
//! fields, and blocks made on the spot.
//!
//! A module is a table in `C`, made between the pieces of top-level code like a state:
//!
//! ```text
//! end; do local M = V.module("Dog", nil); C.Dog = M;
//!   M.__own = function(self)        -- its fields: gives a new Dog its starting values
//!     self.v_name = "Rex";
//!   end;
//!   M.v_bark = function(self) … end;
//! end; P[#P + 1] = function()
//! ```
//!
//! A module made from it is a table whose metatable is `C.Dog`, so `pet:v_bark()` finds the
//! method, and a module built on another with `like` finds the other's methods after its own.

use super::{luau_text, module_ref, Writer};
use crate::ast::{shown, Arg, BlockBody, Expr, ExprKind, ModuleDef, Param, Type};

impl Writer {
    pub(super) fn module(&mut self, d: &ModuleDef) {
        let like = match &d.like {
            Some((parent, _)) => luau_text(parent),
            None => "nil".to_string(),
        };
        // A module known inside by another name shows the name it was written with.
        let shown = match self.renamed.iter().find(|(inside, _)| *inside == d.name) {
            Some((_, written)) => format!(", {}", luau_text(written)),
            None => String::new(),
        };
        self.put(
            d.pos.line,
            &format!(
                "end; do local M = V.module({}, {like}{shown}); {} = M;{}",
                luau_text(&d.name),
                module_ref(&d.name),
                // A host never puts a single module on its things (`V.attach`).
                if d.one_of_a_kind {
                    " M.__one = true;"
                } else {
                    ""
                }
            ),
        );
        if !d.can.is_empty() {
            // Every ability it names, with those they build on: `V.can` looks here, and in the
            // modules it's built on.
            let mut all: Vec<String> = Vec::new();
            let mut todo: Vec<String> = d.can.iter().rev().map(|(n, _)| n.clone()).collect();
            while let Some(a) = todo.pop() {
                if all.contains(&a) || !self.is_ability(&a) {
                    continue;
                }
                for parent in self.abilities[&a].iter().rev() {
                    todo.push(parent.clone());
                }
                all.push(a);
            }
            let listed: Vec<String> = all
                .iter()
                .map(|a| format!("[{}] = true", luau_text(a)))
                .collect();
            self.put(d.pos.line, &format!("M.__can = {{{}}};", listed.join(", ")));
        }
        if let Some(events) = self.events_about(d) {
            self.put(d.pos.line, &events);
        }
        if let Some(methods) = self.methods_about(d) {
            self.put(d.pos.line, &methods);
        }
        if let Some(gives) = self.gives_about(d) {
            self.put(d.pos.line, &gives);
        }
        // What each run of fields writes, line by line: written below in the order the module
        // is written, so a run sharing a line with a method's `}` or `{` comes after or before
        // it, as written.
        let mut run_puts: Vec<Vec<(usize, String)>> = vec![Vec::new(); field_runs(d).len()];
        if let Some(has) = d
            .has
            .as_ref()
            .filter(|h| h.fields.iter().any(|f| !f.is_static))
        {
            // Its fields as text shows them: each one's key, name and whether it's a float.
            let fields: Vec<String> = has
                .fields
                .iter()
                .filter(|f| !f.is_static)
                .map(|f| {
                    let float = if f.ty == Type::Float { ", true" } else { "" };
                    format!("{{\"v_{0}\", \"{0}\"{float}}}", f.name)
                })
                .collect();
            run_puts[0].push((
                first_field_line(d),
                format!("M.__fields = {{{}}};", fields.join(", ")),
            ));
        }
        if let Some(about) = self.about(d) {
            run_puts[0].push((first_field_line(d), about));
        }
        if let Some(has) = &d.has {
            // `g` holds the fields given in `new Dog { … }`, each in a table of its own (it may
            // be nothing): a field given there doesn't work out its own starting value.
            // When reloading, `only` picks the fields to give their starting values (see
            // reload.luau): those new, or whose type changed, in modules already made.
            // Static fields are written on their lines too, but run only for `st`: then `self`
            // is the module's `__static` table, and only they are given values (see
            // `M.__start_static` below).
            //
            // Fields are written straight in the module, maybe with methods between them
            // (decision 193), and each Luau line stays on its Cas line. So each run of fields
            // with nothing else between is a function of its own, ending where the next thing
            // in the module starts; with several, `M.__own` runs them in order.
            let statics = has.fields.iter().any(|f| f.is_static);
            let only = if self.reload || statics { ", only" } else { "" };
            let st = if statics { ", st" } else { "" };
            let runs = field_runs(d);
            self.depth += 1;
            let mut fields: Vec<(crate::mistake::Pos, String, String, bool)> = Vec::new();
            self.in_function = true;
            let outer = std::mem::replace(&mut self.in_module, true);
            for f in &has.fields {
                self.line = f.pos.line;
                let key = format!("v_{}", f.name);
                let text = match (&f.value, &f.ty) {
                    (Some(value), _) if f.is_static => {
                        format!("self.{key} = {};", self.value(value))
                    }
                    (Some(value), _) => {
                        let value = self.value(value);
                        format!(
                            "if g and g.{key} then self.{key} = g.{key}[1] else self.{key} = \
                             {value}; end;"
                        )
                    }
                    (None, Type::Module(part)) => {
                        format!(
                            "self.{key} = V.part(self, {}, \"{key}\");",
                            module_ref(part)
                        )
                    }
                    (None, _) => unreachable!("the checker lets only modules be parts"),
                };
                fields.push((f.pos, key, text, f.is_static));
            }
            self.in_module = outer;
            self.in_function = false;
            if let Some((at, value)) = &has.state {
                self.line = at.line;
                let value = self.value(value);
                fields.push((
                    *at,
                    "v_state".to_string(),
                    format!("self.v_state = {value};"),
                    false,
                ));
            }
            fields.sort_by_key(|(pos, _, _, _)| *pos);
            self.depth -= 1;
            let named = |i: usize| {
                if runs.len() == 1 {
                    "M.__own".to_string()
                } else {
                    format!("M.__own_{}", i + 1)
                }
            };
            let mut fields = fields.into_iter().peekable();
            for (i, (first, end)) in runs.iter().enumerate() {
                run_puts[i].push((
                    first.line,
                    format!("{} = function(self, g{only}{st})", named(i)),
                ));
                while let Some((pos, key, text, is_static)) =
                    fields.next_if(|(pos, _, _, _)| pos < end)
                {
                    let text = match (is_static, self.reload, statics) {
                        (true, _, _) => {
                            format!("if st and (not only or only.{key}) then {text} end;")
                        }
                        (false, true, true) => {
                            format!("if not st and (not only or only.{key}) then {text} end;")
                        }
                        (false, true, false) => {
                            format!("if not only or only.{key} then {text} end;")
                        }
                        (false, false, true) => format!("if not st then {text} end;"),
                        (false, false, false) => text,
                    };
                    run_puts[i].push((pos.line, text));
                }
                run_puts[i].push((end.line, "end;".to_string()));
            }
            let last = runs.len() - 1;
            let after = runs[last].1.line;
            if runs.len() > 1 {
                let calls: Vec<String> = (0..runs.len())
                    .map(|i| format!("{}(self, g{only}{st});", named(i)))
                    .collect();
                run_puts[last].push((
                    after,
                    format!(
                        "M.__own = function(self, g{only}{st}) {} end;",
                        calls.join(" ")
                    ),
                ));
            }
            if statics {
                // Gives the static fields their starting values: as the program starts, or,
                // when reloading, those in `only`.
                run_puts[last].push((
                    after,
                    "M.__start_static = function(only) M.__own(M.__static, nil, only, true) end;"
                        .to_string(),
                ));
            }
        }
        let outer = std::mem::replace(&mut self.in_module, true);
        let outer_module = self
            .module_name
            .replace(crate::project::as_written(&d.name, &self.renamed));
        // Everything in the module, written in the order it's written in, so pieces sharing a
        // line come out in the right order.
        enum Part {
            Fields(usize),
            Init,
            Method(usize),
            Reaction(usize),
            Links,
        }
        let mut parts: Vec<(crate::mistake::Pos, Part)> = field_runs(d)
            .iter()
            .enumerate()
            .map(|(i, (first, _))| (*first, Part::Fields(i)))
            .collect();
        parts.extend(d.init.iter().map(|(at, _)| (*at, Part::Init)));
        parts.extend(
            d.methods
                .iter()
                .enumerate()
                .map(|(i, m)| (m.pos, Part::Method(i))),
        );
        parts.extend(
            d.reactions
                .iter()
                .enumerate()
                .map(|(i, r)| (r.pos, Part::Reaction(i))),
        );
        parts.extend(d.links.first().map(|l| (l.pos, Part::Links)));
        parts.sort_by_key(|(at, _)| *at);
        for (_, part) in parts {
            match part {
                Part::Fields(i) => {
                    for (line, text) in std::mem::take(&mut run_puts[i]) {
                        self.put(line, &text);
                    }
                }
                Part::Init => self.module_init(d),
                Part::Method(i) => self.module_method(&d.methods[i]),
                Part::Reaction(i) => self.reaction(&d.reactions[i]),
                Part::Links => self.module_links(&d.links),
            }
        }
        self.in_module = outer;
        self.module_name = outer_module;
        self.put(d.close.line, "end; P[#P + 1] = function()");
    }

    /// A module's `init`, as `M.__init`.
    fn module_init(&mut self, d: &ModuleDef) {
        if let Some((pos, body)) = &d.init {
            self.put(pos.line, "M.__init = function(self)");
            self.naming = Some(("init", "init".to_string()));
            self.function_body(pos.line, body.close.line, &body.statements, true);
            let guard = self.own_guard("M.__init", false);
            self.put(body.close.line, &format!("end;{guard}"));
        }
    }

    /// One of a module's methods, as `M.v_name`.
    fn module_method(&mut self, m: &crate::ast::Method) {
        for p in &m.params {
            self.note_variable(m.pos.line, &p.name, &p.ty);
        }
        self.naming = Some(("method", m.name.clone()));
        let params: Vec<String> = std::iter::once("self".to_string())
            .chain(m.params.iter().map(|p| format!("v_{}", p.name)))
            .collect();
        self.put(
            m.pos.line,
            &format!(
                "M.v_{} = {}function({})",
                m.name,
                self.native(),
                params.join(", ")
            ),
        );
        self.hot_body(m.pos.line, m.body.close.line, &m.body.statements, true);
        let guard = self.own_guard(&format!("M.v_{}", m.name), m.is_async || m.is_static);
        let guard = if self.guard && !m.is_async && guard.is_empty() {
            // A static method has no module of its own: guarded as one at the top is.
            format!(" M.v_{0} = V.guard(M.v_{0});", m.name)
        } else {
            guard
        };
        self.put(m.body.close.line, &format!("end;{guard}"));
    }

    /// What a host needs to know of a module's fields to read and write them by name
    /// (host.luau): `M.__about`, a function giving each field's key, name, kind (as `Save`'s,
    /// see [`Writer::host_kind`]), marks (`p` private, `s` static, `l` lock, `a` a part) and
    /// type as written, and the state its own `state` is of. A function, so the states, modules
    /// and data blocks it names are all made by the time a host asks.
    fn about(&self, d: &ModuleDef) -> Option<String> {
        let has = d.has.as_ref()?;
        let fields: Vec<String> = has
            .fields
            .iter()
            .map(|f| {
                let mut marks = String::new();
                for (on, mark) in [
                    (f.private, 'p'),
                    (f.is_static, 's'),
                    (f.lock, 'l'),
                    (f.value.is_none(), 'a'),
                ] {
                    if on {
                        marks.push(mark);
                    }
                }
                format!(
                    "{{\"v_{0}\", \"{0}\", {1}, \"{marks}\", {2}{3}}}",
                    f.name,
                    self.host_kind(&f.ty),
                    luau_text(&f.ty.word()),
                    hints_about(f)
                )
            })
            .collect();
        let state = match has.state.as_ref().map(|(_, v)| &v.ty) {
            Some(Type::State(name)) => format!(", state = {}", self.name(name)),
            _ => String::new(),
        };
        Some(format!(
            "M.__about = function() return {{ fields = {{{}}}{state} }} end;",
            fields.join(", ")
        ))
    }

    /// What a host needs to know of a module's own events to send one (host.luau,
    /// `V.send_from`): `M.__events`, a function giving each event's name as written and each
    /// of its values' name, kind (as `M.__about`'s) and type as written. A function, for the
    /// same reason as `M.__about`. Nothing for a module with no events of its own.
    fn events_about(&self, d: &ModuleDef) -> Option<String> {
        if d.events.is_empty() {
            return None;
        }
        let events: Vec<String> = d
            .events
            .iter()
            .map(|e| {
                let values: Vec<String> = e
                    .params
                    .iter()
                    .map(|p| {
                        format!(
                            "{{{}, {}, {}}}",
                            luau_text(&p.name),
                            self.host_kind(&p.ty),
                            luau_text(&p.ty.word())
                        )
                    })
                    .collect();
                format!("{{{}, {{{}}}}}", luau_text(&e.name), values.join(", "))
            })
            .collect();
        Some(format!(
            "M.__events = function() return {{{}}} end;",
            events.join(", ")
        ))
    }

    /// What a host needs to know of a module's own methods (host.luau): to check `V.hosted`
    /// against them when the program starts, and to link one to an event from the host
    /// (`Hosted::link`). `M.__methods`, giving each method's name as written, marks (`p`
    /// private, `s` static, `a` async) and each value it takes, as a pair of its name and its
    /// type as written. Nothing for a module with no methods of its own.
    fn methods_about(&self, d: &ModuleDef) -> Option<String> {
        if d.methods.is_empty() {
            return None;
        }
        let methods: Vec<String> = d
            .methods
            .iter()
            .map(|m| {
                let mut marks = String::new();
                for (on, mark) in [(m.private, 'p'), (m.is_static, 's'), (m.is_async, 'a')] {
                    if on {
                        marks.push(mark);
                    }
                }
                let takes: Vec<String> = m
                    .params
                    .iter()
                    .map(|p| format!("{{{}, {}}}", luau_text(&p.name), luau_text(&p.ty.word())))
                    .collect();
                format!(
                    "{{{}, \"{marks}\", {{{}}}}}",
                    luau_text(&m.name),
                    takes.join(", ")
                )
            })
            .collect();
        Some(format!("M.__methods = {{{}}};", methods.join(", ")))
    }

    /// What each of a module's own `async` methods gives back, for a host answering one later
    /// (host.luau, `V.later`): `M.__gives`, a function giving the kind (as `M.__about`'s) by
    /// the method's name, for those that give something back. A function, for the same reason
    /// as `M.__about`. Nothing for a module with no such method. Since 0.37.
    fn gives_about(&self, d: &ModuleDef) -> Option<String> {
        let gives: Vec<String> = d
            .methods
            .iter()
            .filter(|m| m.is_async)
            .filter_map(|m| {
                let (ty, _) = m.gives.as_ref()?;
                Some(format!("[{}] = {}", luau_text(&m.name), self.host_kind(ty)))
            })
            .collect();
        if gives.is_empty() {
            return None;
        }
        Some(format!(
            "M.__gives = function() return {{{}}} end;",
            gives.join(", ")
        ))
    }

    /// A module's value, stopping the program when it's `nothing` (or destroyed), for
    /// `what` to be done with it: "pet is nothing, so bark() can't be called on it."
    pub(super) fn module_value(&mut self, of: &Expr, what: &str) -> String {
        match &of.kind {
            ExprKind::Me | ExprKind::SelfWord => "self".to_string(),
            ExprKind::Held(_) => self.held.clone().unwrap_or_else(|| "self".to_string()),
            ExprKind::FieldOf { name, .. } if self.host_fields.contains(name) => {
                let s = shown(of);
                // Only what can't be done: the way forward is the host's.
                let what = what.split(". ").next().unwrap_or(what);
                let message = format!(
                    "{s} is nothing, so {what}: the host fills in `{name}` when it puts the module \
                     on one of its things, and this one isn't on one (or that thing is gone). Ask \
                     first: `is {s} != nothing? then {{ … }}`."
                );
                self.checked(of, &message)
            }
            _ => {
                let message = format!("{} is nothing, so {what}.", shown(of));
                self.checked(of, &message)
            }
        }
    }

    /// `pet.name: "Bo";`: the module is worked out once, then its field is set.
    pub(super) fn set_field(&mut self, target: &Expr, value: &Expr) -> String {
        if let ExprKind::Part { .. } | ExprKind::DataField { .. } = target.kind {
            return self.set_path(target, value);
        }
        let ExprKind::FieldOf { of, name } = &target.kind else {
            unreachable!("the checker lets only fields through");
        };
        if matches!(of.kind, ExprKind::Me | ExprKind::SelfWord) {
            self.held = Some("self".to_string());
            if name == "state" {
                let v = self.value(value);
                self.held = None;
                // `exit` and `enter` run as the state changes.
                return format!("V.set_state(self, {v});");
            }
            let text = self.set_to(&format!("self.v_{name}"), value);
            self.held = None;
            return text;
        }
        let s = shown(of);
        let o = self.module_value(
            of,
            &format!(
                "its {name} can't be changed. Give {s} a value first, or ask before changing it: \
                 `is {s} != nothing? then {{ … }}`"
            ),
        );
        let held = self.hidden("o");
        self.held = Some(held.clone());
        let set = self.set_to(&format!("{held}.v_{name}"), value);
        self.held = None;
        format!("do local {held} = {o}; {set} end;")
    }

    /// How one of a module's methods (or its `init`), kept at `at`, is wrapped: guarded
    /// (`V.guard`) without `strict;`, so a problem stops only it, and, when the program writes
    /// `destroy self;`, noting whose code is running (`V.guard_own`, or `V.own` with
    /// `strict;`). An `async` method runs as waiting code of its module, which destroying it
    /// stops already, and a static one has no module of its own: `alone` leaves those out.
    fn own_guard(&self, at: &str, alone: bool) -> String {
        match (self.guard, self.ends_self && !alone) {
            (true, true) => format!(" {at} = V.guard_own({at});"),
            (true, false) if !alone => format!(" {at} = V.guard({at});"),
            (false, true) => format!(" {at} = V.own({at});"),
            _ => String::new(),
        }
    }

    /// Values to do with modules; `None` for every other value.
    pub(super) fn module_kinds(&mut self, e: &Expr) -> Option<String> {
        Some(match &e.kind {
            ExprKind::Me | ExprKind::SelfWord => "self".to_string(),
            ExprKind::Held(_) => self.held.clone().unwrap_or_else(|| "self".to_string()),
            // A template by its name stands for its static fields and methods.
            // Its type is the module the static part is written in, so built-on modules share it.
            ExprKind::ModuleName(name) if !self.top.contains(name) => match &e.ty {
                Type::Module(owner) => format!("{}.__static", module_ref(owner)),
                _ => format!("{}.__static", module_ref(name)),
            },
            ExprKind::ModuleName(name) => self.name(name),
            // A module's name as a kind: the module's template itself (decision 162).
            ExprKind::BlueprintValue(name) => module_ref(name),
            ExprKind::FieldOf { of, name } => {
                let o = self.module_value(of, &format!("its {name} can't be read"));
                if name == "stateTime" {
                    // Worked out from the game's clock and when its state last changed.
                    format!("V.state_time({o})")
                } else {
                    format!("{o}.v_{name}")
                }
            }
            ExprKind::MethodValue { of: None, name } => self.name(name),
            ExprKind::MethodValue { of: Some(of), name } => {
                let o = self.module_value(of, &format!("its method {name} can't be kept"));
                format!("V.bind({o}, \"v_{name}\")")
            }
            ExprKind::New {
                module,
                fields,
                kind,
                ..
            } => {
                let made = match kind {
                    // Made from a blueprint (decision 175): the template it holds.
                    Some(kind) => {
                        let written = shown(kind);
                        let k = self.checked(
                            kind,
                            &format!("{written} is nothing, so no module can be made from it."),
                        );
                        if matches!(kind.ty, Type::Blueprint(_)) {
                            k
                        } else {
                            // From a plain Array: known to be a blueprint only while running.
                            format!("V.as_template({k}, {})", luau_text(&written))
                        }
                    }
                    None => module_ref(module),
                };
                let mut values = vec![made];
                for (name, _, value) in fields {
                    values.push(format!("\"v_{name}\""));
                    values.push(self.value(value));
                }
                format!("V.new({})", values.join(", "))
            }
            ExprKind::Like {
                value,
                module,
                can: true,
                ..
            } => {
                let v = self.value(value);
                format!("V.can({v}, {})", luau_text(module))
            }
            ExprKind::Like {
                value,
                module,
                kind: true,
                ..
            } => {
                // `is c like K?`: the module `K` names, known only while running.
                let v = self.value(value);
                let k = self.name(module);
                let shown = crate::project::as_written(module, &self.renamed);
                format!("V.like_kind({v}, {k}, {})", luau_text(&shown))
            }
            ExprKind::Like { value, module, .. } => {
                let v = self.value(value);
                format!("V.like({v}, {})", module_ref(module))
            }
            ExprKind::ModuleCall {
                of,
                name,
                args,
                written_order,
                field,
                alongside,
                base,
            } => {
                let s = shown(of);
                if let Some(parent) = base {
                    // The version in the module it's built on, run on this module.
                    if name == "init" {
                        return Some(format!("{}.__init(self)", module_ref(parent)));
                    }
                    let method = format!("{}.v_{name}", module_ref(parent));
                    if *alongside {
                        return Some(self.call_with(
                            None,
                            "V.go_with",
                            vec!["self".to_string(), method],
                            args,
                            written_order,
                        ));
                    }
                    return Some(self.call_with(
                        None,
                        &method,
                        vec!["self".to_string()],
                        args,
                        written_order,
                    ));
                }
                if *alongside && *field {
                    // A field holding an `async` method.
                    let o = self.module_value(of, &format!("{name}() can't be called on it"));
                    let message = format!(
                        "{s}.{name} is nothing, so it can't be called. Give it a method first, \
                         or ask before calling it: `is {s}.{name} != nothing? then {{ … }}`."
                    );
                    let f = super::values::or_miss(&format!("{o}.v_{name}"), &luau_text(&message));
                    self.call_with(None, "V.go_value", vec![f], args, written_order)
                } else if *alongside {
                    let o = self.module_value(of, &format!("{name}() can't be called on it"));
                    self.go(o, luau_text(&format!("v_{name}")), args, written_order)
                } else if *field {
                    let o = self.module_value(of, &format!("{name}() can't be called on it"));
                    let message = format!(
                        "{s}.{name} is nothing, so it can't be called. Give it a method first, \
                         or ask before calling it: `is {s}.{name} != nothing? then {{ … }}`."
                    );
                    let callee =
                        super::values::or_miss(&format!("{o}.v_{name}"), &luau_text(&message));
                    self.call_to(None, &callee, args, written_order)
                } else {
                    let o = self.module_value(of, &format!("{name}() can't be called on it"));
                    self.call_to(Some(o), &format!("v_{name}"), args, written_order)
                }
            }
            ExprKind::Block { params, body } => self.block_value(e.pos.line, params, body),
            _ => return None,
        })
    }

    /// A block made on the spot, as a Luau function. A block in braces keeps each of its
    /// statements on its own line, so the text runs over as many lines as the block does.
    pub(super) fn block_value(
        &mut self,
        start: usize,
        params: &[Param],
        body: &BlockBody,
    ) -> String {
        let names: Vec<String> = params.iter().map(|p| format!("v_{}", p.name)).collect();
        for p in params {
            self.note_variable(start, &p.name, &p.ty);
        }
        // A block made on the spot (a timer's, a rule, a method kept as a value) may run any
        // number of times: it's marked native.
        let head = format!("{}function({})", self.native(), names.join(", "));
        let mut inner = self.inner(start);
        inner.hot = true;
        inner.naming = self.naming.take();
        match body {
            BlockBody::Value(value) => {
                let v = inner.value(value);
                self.hidden = inner.hidden;
                format!("{head} return {v} end")
            }
            BlockBody::Statements(block) => {
                inner.depth -= 1;
                inner.function_body(start, block.close.line.max(start), &block.statements, true);
                self.hidden = inner.hidden;
                let close = block.close.line.max(start);
                let mut text = "\n".repeat(start.saturating_sub(self.line));
                text.push_str(&head);
                for line in start..=close {
                    if line > start {
                        text.push('\n');
                    }
                    if let Some(piece) = inner.lines.get(line - 1).filter(|p| !p.is_empty()) {
                        if line == start {
                            text.push(' ');
                        }
                        text.push_str(piece);
                    }
                }
                text.push_str(if text.ends_with('\n') { "end" } else { " end" });
                self.line = close;
                text
            }
        }
    }

    /// A call: `object:method(values)` when there's an object, or `method(values)`. The values
    /// are already in the method's order; when a call named them in another order and they do
    /// things (call methods), they're worked out in the order written first.
    pub(super) fn call_to(
        &mut self,
        object: Option<String>,
        method: &str,
        args: &[Arg],
        written_order: &[usize],
    ) -> String {
        self.call_with(object, method, Vec::new(), args, written_order)
    }

    /// A call as [`Writer::call_to`] writes it, with `lead` (already worked out) before the
    /// values: `V.go(pet, "v_open", …)`.
    pub(super) fn call_with(
        &mut self,
        object: Option<String>,
        method: &str,
        lead: Vec<String>,
        args: &[Arg],
        written_order: &[usize],
    ) -> String {
        let in_order = written_order.windows(2).all(|w| w[0] < w[1]);
        let calls_inside = args.iter().any(|a| super::values::has_call(&a.value));
        if in_order || !calls_inside {
            let values: Vec<String> = lead
                .into_iter()
                .chain(
                    args.iter()
                        .map(|a| self.value(&a.value))
                        .collect::<Vec<_>>(),
                )
                .collect();
            return match object {
                Some(o) => format!("{o}:{method}({})", values.join(", ")),
                None => format!("{method}({})", values.join(", ")),
            };
        }
        let names: Vec<String> = (0..args.len()).map(|_| self.hidden("a")).collect();
        let mut out = format!("({}function() ", self.native_if_hot());
        let object = object.map(|o| {
            let held = self.hidden("o");
            out.push_str(&format!("local {held} = {o}; "));
            held
        });
        for &slot in written_order {
            let v = self.value(&args[slot].value);
            out.push_str(&format!("local {} = {v}; ", names[slot]));
        }
        let rest: Vec<String> = args
            .iter()
            .enumerate()
            .map(|(slot, a)| {
                if written_order.contains(&slot) {
                    names[slot].clone()
                } else {
                    self.value(&a.value)
                }
            })
            .collect();
        let values: Vec<String> = lead.into_iter().chain(rest).collect();
        match object {
            Some(o) => out.push_str(&format!(
                "return {o}:{method}({}) end)()",
                values.join(", ")
            )),
            None => out.push_str(&format!("return {method}({}) end)()", values.join(", "))),
        }
        out
    }
}

/// A field's hints for a Properties panel (decision 163), as the sixth item of its entry in
/// `M.__about`: `, { range = { "float", "0", "10" }, tip = "…", group = "…" }`, its range's
/// ends as written (so a `bigInt`'s keep every digit), or nothing when it has none.
fn hints_about(f: &crate::ast::FieldDef) -> String {
    let mut parts = Vec::new();
    if let Some(range) = &f.hints.range {
        parts.push(format!(
            "range = {{ {}, {}, {} }}",
            luau_text(&f.ty.word()),
            luau_text(&range.low.text),
            luau_text(&range.high.text)
        ));
    }
    if let Some((tip, _, false)) = &f.hints.tip {
        parts.push(format!("tip = {}", luau_text(tip)));
    }
    if let Some((group, _)) = &f.group {
        parts.push(format!("group = {}", luau_text(group)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(", {{ {} }}", parts.join(", "))
    }
}

/// The line of a module's first field (or its own state), where what's said about its fields
/// is written.
fn first_field_line(d: &ModuleDef) -> usize {
    field_runs(d)
        .first()
        .map_or(d.pos.line, |(first, _)| first.line)
}

/// Where each run of a module's fields (and its own state) starts, and where the next thing
/// written in the module after it starts (its `}` after the last): fields with nothing else
/// written between them are one run.
fn field_runs(d: &ModuleDef) -> Vec<(crate::mistake::Pos, crate::mistake::Pos)> {
    let Some(has) = &d.has else {
        return Vec::new();
    };
    let mut items: Vec<crate::mistake::Pos> = has.fields.iter().map(|f| f.pos).collect();
    items.extend(has.state.iter().map(|(at, _)| *at));
    items.sort();
    let mut others: Vec<crate::mistake::Pos> = d
        .methods
        .iter()
        .map(|m| m.pos)
        .chain(d.reactions.iter().map(|r| r.pos))
        .chain(d.events.iter().map(|e| e.pos))
        .chain(d.links.iter().map(|l| l.pos))
        .chain(d.init.iter().map(|(at, _)| *at))
        .collect();
    others.sort();
    let next_after =
        |at: crate::mistake::Pos| others.iter().copied().find(|&o| o > at).unwrap_or(d.close);
    let mut runs: Vec<(crate::mistake::Pos, crate::mistake::Pos)> = Vec::new();
    for at in items {
        match runs.last_mut() {
            Some((_, end)) if at < *end => {}
            _ => runs.push((at, next_after(at))),
        }
    }
    runs
}
