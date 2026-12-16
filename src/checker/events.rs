//! Checking events: `event` (game-wide at the top of the file, or a module's own), `send`,
//! and `link` and `unlink`, whose method must take the values its event sends.

use std::collections::HashMap;

use super::{Checker, Found, Signature};
use crate::ast::{shown, EventDef, Expr, ExprKind, LinkDef, LinkFound, Statement, Type};
use crate::mistake::Pos;

/// An event, as the checker knows it.
#[derive(Clone)]
pub(super) struct EventInfo {
    pub pos: Pos,
    pub params: Vec<(String, Type)>,
}

impl EventInfo {
    /// The event's values as a method's head, so a `send` is checked like a call.
    fn signature(&self) -> Signature {
        Signature {
            pos: self.pos,
            gives: None,
            params: self
                .params
                .iter()
                .map(|(n, t)| (n.clone(), t.clone(), None))
                .collect(),
            is_async: false,
            private: false,
            is_static: false,
        }
    }

    /// Its values' types in words: "an `int`", or "no values".
    fn values_in_words(&self) -> String {
        types_in_words(
            &self
                .params
                .iter()
                .map(|(_, t)| t.clone())
                .collect::<Vec<_>>(),
        )
    }
}

impl Checker<'_> {
    /// Every event: the game-wide ones at the top of the file, and each module's own.
    pub(super) fn gather_events(&mut self, statements: &mut [Statement]) {
        for statement in statements.iter_mut() {
            match statement {
                Statement::Event(d) => {
                    if self.already_named(&d.name, d.name_pos, "an event") {
                        continue;
                    }
                    let info = self.event_info(d);
                    self.events.insert(d.name.clone(), info);
                }
                Statement::Module(m) if self.is_module(&m.name) => {
                    let mut own: HashMap<String, EventInfo> = HashMap::new();
                    for d in &mut m.events {
                        let clash = self
                            .field_of(&m.name, &d.name)
                            .map(|f| ("a field", f.pos))
                            .or_else(|| {
                                self.method_of(&m.name, &d.name)
                                    .map(|s| ("a method", s.pos))
                            })
                            .or_else(|| own.get(&d.name).map(|e| ("an event", e.pos)));
                        if let Some((what, at)) = clash {
                            self.mistakes.add(
                                d.name_pos,
                                format!(
                                    "`{}` already has {what} called `{}` (line {}). A name means \
                                     one thing at a time, so give the event another name.",
                                    m.name, d.name, at.line
                                ),
                            );
                            continue;
                        }
                        let info = self.event_info(d);
                        own.insert(d.name.clone(), info);
                    }
                    if let Some(info) = self.modules.get_mut(&m.name) {
                        info.events = own;
                    }
                }
                _ => {}
            }
        }
        // A module's own event with the name of a game-wide one would mean both inside it.
        for statement in statements.iter() {
            let Statement::Module(m) = statement else {
                continue;
            };
            for d in &m.events {
                if let Some(wide) = self.events.get(&d.name) {
                    let line = wide.pos.line;
                    self.mistakes.add(
                        d.name_pos,
                        format!(
                            "There's already a game-wide event called `{}` (line {line}), so \
                             inside `{}` its name would mean both. Give this one another name.",
                            d.name, m.name
                        ),
                    );
                }
            }
        }
    }

    fn event_info(&mut self, d: &mut EventDef) -> EventInfo {
        let mut params = Vec::new();
        for p in &mut d.params {
            self.known_type(&mut p.ty, p.ty_pos);
            if params.iter().any(|(n, _)| *n == p.name) {
                self.mistakes.add(
                    p.pos,
                    format!(
                        "`{}` already has a value called `{}`. Give each value its own name.",
                        d.name, p.name
                    ),
                );
                continue;
            }
            params.push((p.name.clone(), p.ty.clone()));
        }
        EventInfo {
            pos: d.name_pos,
            params,
        }
    }

    /// An event a module has, its own or from the modules it's built on.
    pub(super) fn event_of(&self, module: &str, name: &str) -> Option<EventInfo> {
        self.chain(module)
            .iter()
            .find_map(|m| self.modules.get(m)?.events.get(name).cloned())
    }

    /// Every event a module has, in words: "`Opened` and `Closed`".
    fn events_in_words(&self, module: &str) -> String {
        let mut names: Vec<String> = Vec::new();
        for m in self.chain(module) {
            if let Some(info) = self.modules.get(&m) {
                let mut own: Vec<&String> = info.events.keys().collect();
                own.sort();
                names.extend(own.into_iter().cloned());
            }
        }
        super::states::listed(&names, "and")
    }

    /// `send Opened();` or `send Hit(5);`: the module's own event, or a game-wide one.
    pub(super) fn send(&mut self, statement: &mut Statement) {
        let Statement::Send {
            pos,
            name,
            name_pos,
            args,
            wide,
        } = statement
        else {
            unreachable!("send() is only given `send`");
        };
        let own = self.module.clone().and_then(|m| self.event_of(&m, name));
        let info = match own {
            Some(info) => {
                // A module's own event is sent by one module made from it.
                let (name, at) = (name.clone(), *name_pos);
                self.static_needs_copy(&name, at);
                Some(info)
            }
            None => {
                let info = self.events.get(name.as_str()).cloned();
                *wide = info.is_some();
                info
            }
        };
        let Some(info) = info else {
            for arg in args.iter_mut() {
                self.expr(&mut arg.value, None);
            }
            let message = self.unknown_event(name, self.module.clone().as_deref());
            self.mistakes.add(*name_pos, message);
            return;
        };
        let mut order = Vec::new();
        let shown_name = format!("send {name}");
        self.place_args(
            *pos,
            &shown_name,
            &info.signature(),
            args,
            &mut order,
            false,
        );
    }

    /// The mistake for an event Cas doesn't know, inside `module` if there is one.
    fn unknown_event(&self, name: &str, module: Option<&str>) -> String {
        if let Some(module) = module {
            let close = self
                .chain(module)
                .iter()
                .filter_map(|m| self.modules.get(m))
                .flat_map(|i| i.events.keys())
                .chain(self.events.keys())
                .find(|e| e.eq_ignore_ascii_case(name))
                .cloned();
            if let Some(close) = close {
                return format!(
                    "Cas doesn't know an event called `{name}`. Capitals matter in names: did \
                     you mean `{close}`?"
                );
            }
            return format!(
                "Cas doesn't know an event called `{name}`. Declare it in `{module}`: \
                 `event {name}();`, or at the top of the file for a game-wide one."
            );
        }
        if let Some(close) = self.events.keys().find(|e| e.eq_ignore_ascii_case(name)) {
            return format!(
                "Cas doesn't know an event called `{name}`. Capitals matter in names: did you \
                 mean `{close}`?"
            );
        }
        format!(
            "Cas doesn't know a game-wide event called `{name}`. Declare it at the top of the \
             file: `event {name}();`. A module's own events are sent from inside its methods."
        )
    }

    /// `link front.Opened: alarm.ring;` or `unlink …`: the event and the method must exist,
    /// and the method must take the values the event sends.
    pub(super) fn link(&mut self, l: &mut LinkDef) {
        let word = if l.unlink { "unlink" } else { "link" };
        let event = self.link_event(&mut l.event, word);
        let method = self.link_method(&mut l.method, word);
        let (Some((source, event_name, info)), Some((target, method_name, sig))) = (event, method)
        else {
            return;
        };
        let sends: Vec<Type> = info.params.iter().map(|(_, t)| t.clone()).collect();
        let takes: Vec<Type> = sig.params.iter().map(|(_, t, _)| t.clone()).collect();
        if sends != takes {
            let event_shown = shown(&l.event);
            let method_shown = shown(&l.method);
            let head: Vec<String> = info
                .params
                .iter()
                .map(|(n, t)| format!("{} {n}", t.word()))
                .collect();
            self.mistakes.add(
                l.method.pos,
                format!(
                    "`{event_shown}` sends {}, but `{method_shown}` takes {}. A linked method \
                     takes the same values as its event, so `{method_name}` needs the head \
                     `method {method_name}({})`.",
                    info.values_in_words(),
                    types_in_words(&takes),
                    head.join(", ")
                ),
            );
            return;
        }
        l.found = Some(LinkFound {
            source,
            event: event_name,
            target,
            method: method_name,
            async_method: sig.is_async,
        });
    }

    /// The event side of a link: the module it belongs to (`None` for a game-wide one), its
    /// name and what it sends.
    fn link_event(
        &mut self,
        e: &mut Expr,
        word: &str,
    ) -> Option<(Option<Expr>, String, EventInfo)> {
        match &mut e.kind {
            ExprKind::Name(name) => {
                let name = name.clone();
                if let Some(module) = self.module.clone() {
                    if let Some(info) = self.event_of(&module, &name) {
                        self.static_needs_copy(&name, e.pos);
                        let me = Expr {
                            kind: ExprKind::Me,
                            pos: e.pos,
                            ty: Type::Module(module.as_str().into()),
                            maybe_nothing: false,
                            name_at: e.pos,
                        };
                        return Some((Some(me), name, info));
                    }
                }
                if let Some(info) = self.events.get(&name).cloned() {
                    return Some((None, name, info));
                }
                let message = self.unknown_event(&name, self.module.clone().as_deref());
                self.mistakes.add(e.pos, message);
                None
            }
            ExprKind::Field { of, name, name_pos } => {
                let (name, name_pos) = (name.clone(), *name_pos);
                self.expr(of, None);
                match &of.ty {
                    Type::Module(m) => {
                        let m = m.to_string();
                        if let Some(info) = self.event_of(&m, &name) {
                            return Some((Some((**of).clone()), name, info));
                        }
                        let has = self.events_in_words(&m);
                        let message = if has.is_empty() {
                            format!(
                                "{} has no events. To give it one, declare it in `module \
                                 {m}`: `event {name}();`, and `send {name}();` in a method.",
                                crate::ast::capital_a(&m)
                            )
                        } else {
                            format!(
                                "{} has no event called `{name}`: its events are {has}. To \
                                 add one, declare it in `module {m}`: `event {name}();`.",
                                crate::ast::capital_a(&m)
                            )
                        };
                        self.mistakes.add(name_pos, message);
                        None
                    }
                    Type::Unknown => None,
                    other => {
                        self.mistakes.add(
                            of.pos,
                            format!(
                                "Only a module has events, and `{}` is {}. Link a module's \
                                 event, like `{word} front.Opened: alarm.ring;`.",
                                shown(of),
                                other.plain()
                            ),
                        );
                        None
                    }
                }
            }
            _ => {
                self.expr(e, None);
                self.mistakes.add(
                    e.pos,
                    format!(
                        "`{word}` names an event: a module's (`front.Opened`) or a game-wide one \
                         (`Paused`), then `:` and a method: `{word} front.Opened: alarm.ring;`."
                    ),
                );
                None
            }
        }
    }

    /// The method side of a link: the module it belongs to (`None` for a method at the top of
    /// the file), its name and its head.
    fn link_method(
        &mut self,
        e: &mut Expr,
        word: &str,
    ) -> Option<(Option<Expr>, String, Signature)> {
        match &mut e.kind {
            ExprKind::Name(name) => {
                let name = name.clone();
                match self.find(&name) {
                    Found::OwnMethod(sig) => {
                        let module = self.module.clone()?;
                        let owner = self.method_owner(&module, &name).unwrap_or(module);
                        let me = self.own_holder(&owner, sig.is_static, &name, e.pos);
                        Some((Some(me), name, sig))
                    }
                    Found::Method => Some((None, name.clone(), self.methods[&name].clone())),
                    Found::Var(v) if matches!(v.ty, Type::Method(_)) => {
                        self.mistakes.add(
                            e.pos,
                            format!(
                                "`{name}` is a variable holding a method, and a link goes to a \
                                 method itself, so it can't change under the link's feet. Name \
                                 the method: `{word} … : alarm.ring;`."
                            ),
                        );
                        None
                    }
                    Found::Unknown => {
                        let message = self.unknown_name(&name, true);
                        self.mistakes.add(e.pos, message);
                        None
                    }
                    _ => {
                        self.mistakes.add(
                            e.pos,
                            format!(
                                "`{name}` isn't a method, so nothing can be linked to it. Name a \
                                 method after the `:`: `{word} front.Opened: alarm.ring;`."
                            ),
                        );
                        None
                    }
                }
            }
            ExprKind::Field { of, name, name_pos } => {
                let (name, name_pos) = (name.clone(), *name_pos);
                self.expr(of, None);
                match &of.ty {
                    Type::Module(m) => {
                        let m = m.to_string();
                        if let Some(sig) = self.method_of(&m, &name) {
                            let owner = self.method_owner(&m, &name).unwrap_or_default();
                            self.member_access(
                                of,
                                &name,
                                &owner,
                                sig.private,
                                sig.is_static,
                                name_pos,
                            );
                            return Some((Some((**of).clone()), name, sig));
                        }
                        let message = self.no_such_member(&m, &name, true);
                        self.mistakes.add(name_pos, message);
                        None
                    }
                    Type::Unknown => None,
                    other => {
                        self.mistakes.add(
                            of.pos,
                            format!(
                                "A link goes to a module's method, and `{}` is {}. Name a \
                                 module's method, like `alarm.ring`.",
                                shown(of),
                                other.plain()
                            ),
                        );
                        None
                    }
                }
            }
            ExprKind::Tool { .. } | ExprKind::Call { .. } | ExprKind::CallValue { .. } => {
                let s = shown(e);
                let bare = s.split('(').next().unwrap_or(&s).to_string();
                self.mistakes.add(
                    e.pos,
                    format!(
                        "A link names the method without calling it, so leave out the brackets: \
                         `{word} … : {bare};`. The event gives it its values."
                    ),
                );
                None
            }
            _ => {
                self.expr(e, None);
                self.mistakes.add(
                    e.pos,
                    format!(
                        "After the `:`, `{word}` names a method: `{word} front.Opened: \
                         alarm.ring;`."
                    ),
                );
                None
            }
        }
    }
}

/// Types in words: "an `int` and a `float`", or "no values".
fn types_in_words(types: &[Type]) -> String {
    if types.is_empty() {
        return "no values".to_string();
    }
    let words: Vec<String> = types.iter().map(Type::plain).collect();
    match words.as_slice() {
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => unreachable!(),
    }
}
