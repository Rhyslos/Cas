//! Writing what reacts over time as Luau: `update`, `enter` and `exit` blocks, links, `send`,
//! waiting, timers, tweens, and the tools of tasks, timers and cooldowns. The runtime's side
//! is in `work.luau`, `react.luau` and `time.luau`.

use super::{luau_text, Writer};
use crate::ast::{
    shown, Arg, Block, BlockBody, Expr, ExprKind, LinkDef, Reaction, Statement, TweenDef,
    TweenTimes, Type, WaitKind,
};

impl Writer {
    /// An `update`, `enter` or `exit` block in a module, kept with its methods by name:
    /// `M["update:Battle.Melee"] = function(self) … end;`.
    pub(super) fn reaction(&mut self, r: &Reaction) {
        let key = format!("{}:{}", r.kind.word(), r.path.join("."));
        self.put(
            r.pos.line,
            &format!("M[{}] = {}function(self)", luau_text(&key), self.native()),
        );
        // The runtime hears their events as they end, as for every piece it runs.
        let word = r.kind.word();
        let name = if r.path.is_empty() {
            word.to_string()
        } else {
            format!("{word} {}", r.path.join("."))
        };
        self.naming = Some((word, name));
        self.hot_body(r.pos.line, r.body.close.line, &r.body.statements, false);
        self.put(r.body.close.line, "end;");
    }

    /// The links written in a module, made for every one of it as it's made.
    pub(super) fn module_links(&mut self, links: &[LinkDef]) {
        let Some(first) = links.first() else { return };
        let mut text = String::from("M.__linking = function(self)");
        for l in links {
            self.line = l.pos.line;
            text.push(' ');
            text.push_str(&self.link(l));
        }
        text.push_str(" end;");
        self.put(first.pos.line, &text);
    }

    /// A function's statements. One that sends events notes where its own start, and has them
    /// heard as it ends (and before each `return`), so linked methods run right after it.
    pub(super) fn function_body(
        &mut self,
        head: usize,
        close: usize,
        statements: &[Statement],
        may_send: bool,
    ) {
        let piece = self.start_piece(head, close);
        let marked = may_send && sends(statements);
        let outer = std::mem::replace(&mut self.marked, marked);
        let outer_function = std::mem::replace(&mut self.in_function, true);
        self.depth += 1;
        if marked {
            self.put(head, "local _m = V.mark();");
        }
        self.statements(statements);
        if marked {
            self.put(close, "V.deliver(_m);");
        }
        self.depth -= 1;
        self.in_function = outer_function;
        self.marked = outer;
        if let Some(piece) = piece {
            self.piece = piece;
        }
    }

    /// `link front.Opened: alarm.ring;` or `unlink …;`.
    pub(super) fn link(&mut self, l: &LinkDef) -> String {
        let found = l
            .found
            .as_ref()
            .expect("the checker lets only links it found through");
        let source = match &found.source {
            Some(of) => self.checked(
                of,
                &format!(
                    "{} is nothing, so its {} can't be {}ed.",
                    shown(of),
                    found.event,
                    if l.unlink { "unlink" } else { "link" }
                ),
            ),
            None => "nil".to_string(),
        };
        let (target, method) = match &found.target {
            Some(of) => (
                self.checked(
                    of,
                    &format!(
                        "{} is nothing, so its {} can't be {}ed.",
                        shown(of),
                        found.method,
                        if l.unlink { "unlink" } else { "link" }
                    ),
                ),
                luau_text(&format!("v_{}", found.method)),
            ),
            None => ("nil".to_string(), self.name(&found.method)),
        };
        let event = luau_text(&found.event);
        if l.unlink {
            format!("V.unlink({source}, {event}, {target}, {method});")
        } else {
            format!(
                "V.link({source}, {event}, {target}, {method}, {});",
                found.async_method
            )
        }
    }

    /// `send Hit(5);`
    pub(super) fn send(&mut self, s: &Statement) -> String {
        let Statement::Send {
            name, args, wide, ..
        } = s
        else {
            unreachable!("send() is only given `send`");
        };
        let source = if *wide || !self.in_module {
            "nil"
        } else {
            "self"
        };
        let lead = vec![source.to_string(), luau_text(name)];
        let order: Vec<usize> = (0..args.len()).collect();
        let send = self.call_with(None, "V.send", lead, args, &order);
        if self.in_function {
            format!("{send};")
        } else {
            // The top of the file is read line by line, so an event sent there is heard right
            // after its own line.
            format!("do local _q = V.mark(); {send}; V.deliver(_q) end;")
        }
    }

    /// `wait 2;` or `wait { is hp <= 0? } or after 5;`
    pub(super) fn wait(&mut self, kind: &WaitKind) -> String {
        match kind {
            WaitKind::Seconds(seconds) => {
                let s = self.seconds(seconds, "the wait can't know how long it is");
                format!("V.wait({s});")
            }
            WaitKind::Until {
                question,
                limit,
                timeless,
            } => {
                let q = self.yes_or_no(question);
                let limit = match limit {
                    Some(limit) => self.seconds(limit, "`or after` can't know how long to wait"),
                    None => "nil".to_string(),
                };
                format!(
                    "V.wait_until({}function() return {q} end, {limit}, {timeless}, {});",
                    self.native(),
                    luau_text(&shown(question))
                )
            }
        }
    }

    /// A number of seconds, stopping the program when it's `nothing`.
    fn seconds(&mut self, e: &Expr, so: &str) -> String {
        let message = format!("{} is nothing, so {so}.", shown(e));
        self.checked(e, &message)
    }

    /// `tween hp: 0 over 2 ease Ease.Out;`, or with `await` in front.
    pub(super) fn tween(&mut self, t: &TweenDef) -> String {
        let call = self.tween_call(t);
        if t.wait {
            format!("V.await({call});")
        } else {
            format!("{call};")
        }
    }

    /// A tween's call, which starts it and gives it back.
    fn tween_call(&mut self, t: &TweenDef) -> String {
        let module = if self.in_module { "self" } else { "nil" };
        let (holder, key, get, set) = match &t.target.kind {
            ExprKind::Name(name) => {
                let held = self.name(name);
                if self.in_table {
                    (
                        "T".to_string(),
                        format!("\"v_{name}\""),
                        "nil".into(),
                        "nil".into(),
                    )
                } else {
                    (
                        "V.TOP".to_string(),
                        format!("\"v_{name}\""),
                        format!("{}function() return {held} end", self.native()),
                        format!("{}function(x) {held} = x end", self.native()),
                    )
                }
            }
            ExprKind::FieldOf { of, name } => {
                let o = self.module_value(of, &format!("its {name} can't slide"));
                (o, format!("\"v_{name}\""), "nil".into(), "nil".into())
            }
            _ => self.tween_place(&t.target),
        };
        let to = self.value(&t.value);
        let over = self.seconds(&t.over, "the tween can't know how long to take");
        let ease = t.ease.as_ref().map_or("Linear", |(e, _)| e.as_str());
        let kind = match t.target.ty {
            Type::Int => "int",
            Type::Float => "float",
            Type::Rotation => "rotation",
            Type::Colour => "colour",
            _ => "vector",
        };
        let shown = luau_text(&shown(&t.target));
        let times = match &t.times {
            TweenTimes::Once => "1".to_string(),
            TweenTimes::Forever(_) => "math.huge".to_string(),
            TweenTimes::Repeat(count, _) => {
                self.seconds(count, "the tween can't know how many times to slide")
            }
        };
        let back = t.back.is_some();
        format!(
            "V.tween({module}, {holder}, {key}, {get}, {set}, {to}, {over}, \"{ease}\", \
             \"{kind}\", {shown}, {times}, {back})"
        )
    }

    /// What a tween slides when it's deeper than a variable or a field (`hero.at.y`,
    /// `scores[2]`, `bag["apple"].amount`): the thing holding it all and a key naming the way
    /// in, so a new tween on the same value replaces the old one, then how to read it and how
    /// to set it, found again each frame as `:` would.
    fn tween_place(&mut self, target: &Expr) -> (String, String, String, String) {
        // The way in, from the outermost holder: names, and keys worked out now.
        let mut way: Vec<String> = Vec::new();
        let mut at = target;
        loop {
            match &at.kind {
                ExprKind::Part { of, name } | ExprKind::DataField { of, name } => {
                    way.push(luau_text(&format!(".{name}")));
                    at = of;
                }
                ExprKind::Index { of, keys } => {
                    let ks = self.keys(of, keys);
                    let ks: Vec<String> = ks.iter().map(|k| format!("V.key_text({k})")).collect();
                    way.push(format!("\"[\" .. {} .. \"]\"", ks.join(" .. \",\" .. ")));
                    if !crate::ast::owned_by_data(of) {
                        at = of;
                        break;
                    }
                    at = of;
                }
                _ => break,
            }
        }
        way.reverse();
        let (holder, first) = match &at.kind {
            ExprKind::Name(name) if self.in_table => ("T".to_string(), format!("v_{name}")),
            ExprKind::Name(name) => ("V.TOP".to_string(), format!("v_{name}")),
            ExprKind::FieldOf { of, name } => (
                self.module_value(of, &format!("its {name} can't slide")),
                format!("v_{name}"),
            ),
            _ => {
                // An item of an array, which holds it all.
                let message = format!("{} is nothing, so its items can't slide.", shown(at));
                (self.checked(at, &message), String::new())
            }
        };
        let mut key = luau_text(&first);
        for step in way {
            key = format!("{key} .. {step}");
        }
        let get = format!(
            "{}function() return {} end",
            self.native(),
            self.value(target)
        );
        let set = format!(
            "{}function(_x) {} end",
            self.native(),
            self.set_path_with(target, &mut |_, _| "_x".to_string())
        );
        (holder, key, get, set)
    }

    /// Values to do with time; `None` for every other value.
    pub(super) fn time_kinds(&mut self, e: &Expr) -> Option<String> {
        Some(match &e.kind {
            ExprKind::Delta => "V.delta".to_string(),
            ExprKind::Await(inner) => self.await_value(inner),
            ExprKind::Timer {
                every,
                seconds,
                body,
            } => {
                let module = if self.in_module { "self" } else { "nil" };
                let word = if *every { "every" } else { "after" };
                let s = self.seconds(seconds, &format!("`{word}` can't know when to run"));
                let f = self.timer_block(e.pos.line, body, *every);
                let helper = if *every { "V.every" } else { "V.after" };
                format!("{helper}({module}, {s}, {f})")
            }
            ExprKind::Tween(t) => self.tween_call(t),
            ExprKind::Together { .. } => unreachable!("the checker keeps `all` after `await`"),
            _ => return None,
        })
    }

    /// A timer's block, as a function that keeps each statement on its own line.
    fn timer_block(&mut self, start: usize, body: &Block, every: bool) -> String {
        self.naming = Some((if every { "every" } else { "after" }, String::new()));
        self.block_value(start, &[], &BlockBody::Statements(body.clone()))
    }

    /// `await …`
    fn await_value(&mut self, inner: &Expr) -> String {
        if let ExprKind::Together { first, tasks } = &inner.kind {
            let values: Vec<String> = tasks.iter().map(|t| self.value(t)).collect();
            let helper = if *first {
                "V.await_first"
            } else {
                "V.await_all"
            };
            return format!("{helper}(table.pack({}))", values.join(", "));
        }
        let message = format!(
            "{} is nothing, so there's nothing to wait for. Ask first: `is {} != nothing? \
             then {{ await {}; }}`.",
            shown(inner),
            shown(inner),
            shown(inner)
        );
        let v = self.checked(inner, &message);
        format!("V.await({v})")
    }

    /// A tool on a task, a timer or a cooldown; `None` for other values.
    pub(super) fn time_tool(&mut self, of: &Expr, name: &str) -> Option<String> {
        let helper = match (&of.ty, name) {
            (Type::Task, "stop") => "V.task_stop",
            (Type::Timer, "stop") => "V.timer_stop",
            (Type::Timer, "left") => "V.timer_left",
            (Type::Cooldown, "ready") => "V.cooldown_ready",
            (Type::Cooldown, "start") => "V.cooldown_start",
            (Type::Cooldown, "left") => "V.cooldown_left",
            (Type::Tween, "stop") => "V.tween_stop",
            (Type::Tween, "done") => "V.tween_done",
            (Type::Spring, "reset") => "V.spring_reset",
            _ => return None,
        };
        let message = format!("{} is nothing, so {name}() can't be used on it.", shown(of));
        let v = self.checked(of, &message);
        Some(format!("{helper}({v})"))
    }

    /// A call to an `async` method: it starts a task (`V.go`), which runs alongside.
    pub(super) fn go(
        &mut self,
        owner: String,
        method: String,
        args: &[Arg],
        written_order: &[usize],
    ) -> String {
        self.call_with(None, "V.go", vec![owner, method], args, written_order)
    }
}

/// Whether statements send an event, in themselves or in the blocks inside them (but not in
/// blocks made on the spot or timers, which are functions of their own).
pub(super) fn sends(statements: &[Statement]) -> bool {
    statements.iter().any(|s| match s {
        Statement::Send { .. } => true,
        Statement::Question {
            asks, otherwise, ..
        } => {
            asks.iter().any(|(_, b)| sends(&b.statements))
                || otherwise.as_ref().is_some_and(|b| sends(&b.statements))
        }
        Statement::Loop { body, .. } => sends(&body.statements),
        Statement::Check { whens, .. } => whens.iter().any(|w| sends(&w.body.statements)),
        Statement::Choose { .. } => s.choose_blocks().iter().any(|b| sends(&b.statements)),
        _ => false,
    })
}
