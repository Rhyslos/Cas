//! Writing statements, blocks and methods as Luau.

use super::{luau_text, Writer, MOST_HANDED, ROOM_BLOCKS};
use crate::ast::{
    shown, Block, Declare, Expr, ExprKind, LoopKind, Method, StateDef, Statement, When,
};

impl Writer {
    /// A method at the top of the file: it ends the piece of top-level code before it, and
    /// starts a new one after it.
    pub(super) fn method(&mut self, m: &Method) {
        let params: Vec<String> = m.params.iter().map(|p| format!("v_{}", p.name)).collect();
        for p in &m.params {
            self.note_variable(m.pos.line, &p.name, &p.ty);
        }
        self.naming = Some(("method", m.name.clone()));
        let head = format!(
            "end; {} = {}function({})",
            self.name(&m.name),
            self.native(),
            params.join(", ")
        );
        self.put(m.pos.line, &head);
        self.hot_body(m.pos.line, m.body.close.line, &m.body.statements, true);
        let name = self.name(&m.name);
        let guard = if self.guard && !m.is_async {
            format!(" {name} = V.guard({name});")
        } else {
            String::new()
        };
        self.put(
            m.body.close.line,
            &format!("end;{guard} P[#P + 1] = function()"),
        );
    }

    /// A state at the top of the file: made between the pieces of top-level code, like a
    /// method, so it's ready before any of them runs.
    pub(super) fn state(&mut self, d: &StateDef) {
        let mut paths = Vec::new();
        option_paths("", &d.options, &mut paths);
        let paths: Vec<String> = paths.iter().map(|p| luau_text(p)).collect();
        let text = format!(
            "end; {} = V.state({}, {{{}}}); P[#P + 1] = function()",
            self.name(&d.name),
            luau_text(&d.name),
            paths.join(", ")
        );
        self.put(d.pos.line, &text);
    }

    /// `check`: the value is worked out once, then each `when` asks for the options it covers.
    fn check(&mut self, line: usize, subject: &Expr, whens: &[When]) {
        let s = shown(subject);
        let message = format!(
            "{s} is nothing, so `check` has no option to go to. Give it an option first, or ask \
             before the check: `is {s} != nothing? then {{ … }}`."
        );
        let value = self.checked(subject, &message);
        let c = self.hidden("c");
        self.put(line, &format!("do local {c} = {value};"));
        let state = match &subject.ty {
            crate::ast::Type::State(state) => state.to_string(),
            _ => unreachable!("the checker lets only states' options through"),
        };
        let mut close = line;
        for (i, when) in whens.iter().enumerate() {
            let word = if i == 0 { "if" } else { "elseif" };
            let asks = self.is_one_of(&c, &state, &when.covers);
            self.put(when.pos.line, &format!("{word} {asks} then"));
            self.block(&when.body);
            close = when.body.close.line;
        }
        if !whens.is_empty() {
            self.put(close, "end;");
        }
        // The check's own `}` is on the line after the last `when`'s, or the same one.
        self.put(close, "end;");
    }

    /// Whether the value in `c` is one of the options `paths` of `state`.
    pub(super) fn is_one_of(&self, c: &str, state: &str, paths: &[String]) -> String {
        let state = self.name(state);
        let asks: Vec<String> = paths
            .iter()
            .map(|p| format!("{c} == {state}[{}]", luau_text(p)))
            .collect();
        if asks.is_empty() {
            return "false".to_string();
        }
        asks.join(" or ")
    }

    pub(super) fn statements(&mut self, statements: &[Statement]) {
        for statement in statements {
            self.statement(statement);
        }
    }

    pub(super) fn block(&mut self, block: &Block) {
        self.depth += 1;
        self.block_depth += 1;
        if self.block_depth.is_multiple_of(ROOM_BLOCKS) {
            self.block_with_room(block);
        } else {
            self.statements(&block.statements);
        }
        self.block_depth -= 1;
        self.depth -= 1;
    }

    /// A block deep inside others, written as a function of its own so it has room of its
    /// own (see [`ROOM_BLOCKS`]). Like a `try`, a `return`, `stop` or `skip` inside gives back
    /// a number saying which, and the code after it does it for real.
    fn block_with_room(&mut self, block: &Block) {
        let (kind, value) = (self.hidden("k"), self.hidden("v"));
        let line = block
            .statements
            .first()
            .map_or(block.close.line, |s| s.pos().line);
        let native = self.native_if_hot();
        self.put(
            line,
            &format!("do local {kind}, {value} = ({native}function()"),
        );
        let outer = (self.in_try, self.try_loops);
        self.in_try = true;
        self.try_loops = 0;
        self.statements(&block.statements);
        (self.in_try, self.try_loops) = outer;
        let after = self.after_leaving(&block.statements, &kind, &value);
        let after = after
            .strip_prefix(" elseif")
            .map(|rest| format!(" if{rest} end"));
        self.put(
            block.close.line,
            &format!("end)();{} end;", after.unwrap_or_default()),
        );
    }

    pub(super) fn statement(&mut self, statement: &Statement) {
        let line = statement.pos().line;
        self.line = line;
        if !matches!(
            statement,
            Statement::Method(_)
                | Statement::State(_)
                | Statement::Module(_)
                | Statement::Ability(_)
                | Statement::Data(_)
                | Statement::Attach(_)
                | Statement::Test(_)
                | Statement::Event(_)
                | Statement::Strict(_)
        ) {
            self.mark(line);
        }
        match statement {
            Statement::Print { values, .. } => {
                let texts: Vec<String> = values.iter().map(|v| self.text_of(v)).collect();
                if texts.len() > MOST_HANDED {
                    // Luau has room to hand over only so many values at once, but a list
                    // unpacked into the call can be as long as needed.
                    let text = format!("V.print(table.unpack({{{}}}));", texts.join(", "));
                    self.put(line, &text);
                } else {
                    self.put(line, &format!("V.print({});", texts.join(", ")));
                }
            }
            Statement::Declare(d) => {
                self.note_variable(line, &d.name, &d.ty);
                self.reading_into = json_read(&d.value).then(|| d.name.clone());
                let text = self.declare(d);
                self.put(line, &text);
            }
            Statement::Set { .. } | Statement::Call(_) => {
                if let Statement::Set { name, value, .. } = statement {
                    self.reading_into = json_read(value).then(|| name.clone());
                }
                let text = self.change(statement);
                self.put(line, &text);
            }
            Statement::SetField { target, value, .. } => {
                self.reading_into = json_read(value).then(|| shown(target));
                let text = self.set_field(target, value);
                self.put(line, &text);
            }
            Statement::SetIndex { target, value, .. } => {
                let text = self.set_index(target, value);
                self.put(line, &text);
            }
            Statement::Destroy { .. } if crate::checker::destroys_self(statement) => {
                // `destroy self;` ends the code it's written in, quietly: the method (and the
                // module's own methods that called it), the block or the timer's block.
                let text = format!("V.destroy_self(self); {}", self.give_back_nothing());
                self.put(line, &text);
            }
            Statement::Destroy { value, .. } => {
                let text = format!("V.destroy({});", self.value(value));
                self.put(line, &text);
            }
            Statement::Question {
                asks, otherwise, ..
            } => {
                let mut close = line;
                for (i, (question, block)) in asks.iter().enumerate() {
                    self.line = question.pos.line;
                    let q = self.yes_or_no(question);
                    let word = if i == 0 { "if" } else { "elseif" };
                    self.put(question.pos.line, &format!("{word} {q} then"));
                    self.block(block);
                    close = block.close.line;
                }
                if let Some(block) = otherwise {
                    self.put(close, "else");
                    self.block(block);
                    close = block.close.line;
                }
                self.put(close, "end;");
            }
            Statement::Loop { kind, body, .. } => self.repeat(line, kind, body),
            Statement::Check { subject, whens, .. } => self.check(line, subject, whens),
            Statement::Choose {
                subject, cases, or, ..
            } => self.choose(line, subject.as_ref(), cases, or.as_ref()),
            Statement::Stop(_) => {
                let text = self.stop_word();
                self.put(line, &text);
            }
            Statement::Skip(_) => {
                let text = self.skip_word();
                self.put(line, &text);
            }
            Statement::Return { value, .. } => {
                // A method that sends events has them heard before it gives its value back;
                // inside a `try`, the return is handed on to the code after it.
                let text = match value {
                    Some(v) => {
                        let v = self.value(v);
                        self.give_back(&v)
                    }
                    None => self.give_back_nothing(),
                };
                self.put(line, &text);
            }
            Statement::Try(t) => self.try_statement(t),
            Statement::Assert { value, message, .. } => {
                let text = self.assert(value, message);
                self.put(line, &text);
            }
            // Tests are written between the pieces, by `test`.
            Statement::Test(_) => {}
            Statement::Send { .. } => {
                let text = self.send(statement);
                self.put(line, &text);
            }
            Statement::Link(l) => {
                let text = self.link(l);
                self.put(line, &text);
            }
            Statement::Wait { kind, .. } => {
                let text = self.wait(kind);
                self.put(line, &text);
            }
            Statement::Tween(t) => {
                let text = self.tween(t);
                self.put(line, &text);
            }
            // Events are only declared: what's sent and linked is written where it happens.
            Statement::Event(_) | Statement::Strict(_) => {}
            Statement::Quit(pos) => self.put(pos.line, "V.quit();"),
            // Methods, states, modules and `attach` are only at the top of a file, written by
            // `method`, `state`, `module` and `attach`; data blocks' shapes at the very start.
            Statement::Method(_)
            | Statement::State(_)
            | Statement::Module(_)
            | Statement::Data(_)
            | Statement::Attach(_) => {}
            // An ability is only checked: a module's abilities are written with the module.
            Statement::Ability(_) => {}
        }
    }

    /// `int lives: 3;`: a new local, or a top name given its value.
    pub(super) fn declare(&mut self, d: &Declare) -> String {
        if self.depth == 0 {
            let target = self.name(&d.name);
            self.set_to(&target, &d.value)
        } else {
            let value = self.value(&d.value);
            format!("local v_{} = {value};", d.name)
        }
    }

    /// A statement that changes something: setting a variable, or calling a method.
    fn change(&mut self, statement: &Statement) -> String {
        match statement {
            Statement::Set { name, value, .. } => {
                let target = self.name(name);
                self.set_to(&target, value)
            }
            Statement::Call(call) => {
                // Changing an array kept in a data block is a whole statement of its own.
                let v = self.value(call);
                if v.starts_with("do ") && v.ends_with(" end;") {
                    v
                } else {
                    format!("{v};")
                }
            }
            // A field changed inside its module's method: `loop (…; …; hp -: 1)`.
            Statement::SetField { target, value, .. } => self.set_field(target, value),
            _ => unreachable!("change() is only given changes"),
        }
    }

    fn repeat(&mut self, line: usize, kind: &LoopKind, body: &Block) {
        self.loop_at_top();
        self.try_loops += 1;
        let outer = self.count_round.take();
        self.repeat_inside(line, kind, body);
        self.count_round = outer;
        self.try_loops -= 1;
    }

    fn repeat_inside(&mut self, line: usize, kind: &LoopKind, body: &Block) {
        let close = body.close.line;
        match kind {
            LoopKind::Forever => {
                self.put(line, "while true do");
                self.block(body);
                self.put(close, "end;");
            }
            LoopKind::Times(times) => {
                let message = format!(
                    "{} is nothing, so the loop can't count to it.",
                    shown(times)
                );
                let n = self.checked(times, &message);
                self.put(line, &format!("for _ = 1, {n} do"));
                self.block(body);
                self.put(close, "end;");
            }
            LoopKind::While(question) => {
                let q = self.yes_or_no(question);
                self.put(line, &format!("while {q} do"));
                self.block(body);
                self.put(close, "end;");
            }
            LoopKind::Count {
                start,
                keep_going,
                change,
            } => {
                // Each round has its own copy of the counter (`local v_i = _n`), so a block
                // made in a round keeps that round's value. The copy is handed on (`_n = v_i`)
                // as the round ends, and the change runs on the next round's copy, at the
                // start of every round but the first, so `skip` still changes the counter.
                self.note_variable(line, &start.name, &start.ty);
                let first = self.hidden("first");
                let carry = self.hidden("n");
                self.depth += 1;
                let counter = format!("v_{}", start.name);
                let begin = self.value(&start.value);
                let q = self.yes_or_no(keep_going);
                let change = self.change(change);
                self.put(
                    line,
                    &format!(
                        "do local {carry} = {begin}; local {first} = true; while true do \
                         local {counter} = {carry}; if not {first} then {change} end; \
                         {first} = false; if not {q} then break end;"
                    ),
                );
                self.count_round = Some((carry.clone(), counter.clone()));
                self.block(body);
                self.depth -= 1;
                self.put(close, &format!("{carry} = {counter}; end; end;"));
            }
            LoopKind::In { vars, over } => {
                for v in vars {
                    self.note_variable(line, &v.name, &v.ty);
                }
                let name = &vars[0].name;
                if let (crate::ast::ExprKind::Name(state), crate::ast::Type::State(_)) =
                    (&over.kind, &over.ty)
                {
                    // A state's options, in the order written.
                    let state = self.name(state);
                    self.put(line, &format!("for _, v_{name} in ipairs({state}) do"));
                } else if let crate::ast::Type::Array(_) | crate::ast::Type::Grid(_) = over.ty {
                    let (text, end) = self.loop_items(vars, over);
                    self.put(line, &text);
                    self.block(body);
                    self.put(close, end);
                    return;
                } else {
                    let (from, to, by) = self.range_parts(over);
                    let by = by.map_or(String::new(), |b| format!(", {b}"));
                    self.put(line, &format!("for v_{name} = {from}, {to}{by} do"));
                }
                self.block(body);
                self.put(close, "end;");
            }
        }
    }
}

/// Every option's path, in the order written, each outer option before those inside it.
fn option_paths(outer: &str, options: &[crate::ast::OptionDef], out: &mut Vec<String>) {
    for option in options {
        let path = if outer.is_empty() {
            option.name.clone()
        } else {
            format!("{outer}.{}", option.name)
        };
        out.push(path.clone());
        option_paths(&path, &option.inner, out);
    }
}

/// Whether a value is `Json.read(text)` itself, whose warning can name where it goes.
fn json_read(value: &Expr) -> bool {
    matches!(&value.kind, ExprKind::Tool { of, name, args }
        if matches!(of.kind, ExprKind::Library("Json")) && name == "read" && args.len() == 1)
}
