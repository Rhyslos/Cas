//! Checking data blocks: their shapes (`data Move { float speed; string clip; }`), their values
//! written out (`{ speed: 9, clip: "sprint" }`), reading and changing one of their values
//! (`sprint.speed`), and `attach`, which gives each of a state's options its own values
//! (`pose.speed`, `Pose.Run.speed`).
//!
//! A data block is copied when handed over. Underneath it's never changed once made: changing
//! one of its values makes a new one in its place, so a copy can never change the original.

use std::rc::Rc;

use super::states::{coverage, listed};
use super::values::in_words;
use super::Checker;
use crate::ast::{shown, AttachDef, Expr, ExprKind, Statement, Type};
use crate::mistake::Pos;

/// A data block's shape, as the checker knows it.
pub(super) struct DataInfo {
    pub pos: Pos,
    /// Each value's name, type and where it's written, in the order written.
    pub values: Vec<(String, Type, Pos)>,
}

impl Checker<'_> {
    /// Every data block's name, before anything else is checked, so any line can use them.
    pub(super) fn gather_data_names(&mut self, statements: &[Statement]) {
        for statement in statements {
            let Statement::Data(d) = statement else {
                continue;
            };
            if self.already_named(&d.name, d.name_pos, "a data block") {
                continue;
            }
            self.data.insert(
                d.name.clone(),
                DataInfo {
                    pos: d.name_pos,
                    values: Vec::new(),
                },
            );
        }
    }

    /// Each data block's values and their types: plain values only.
    pub(super) fn gather_data_insides(&mut self, statements: &mut [Statement]) {
        for statement in statements.iter_mut() {
            let Statement::Data(d) = statement else {
                continue;
            };
            if self
                .data
                .get(&d.name)
                .is_none_or(|info| info.pos != d.name_pos)
            {
                continue;
            }
            let mut values: Vec<(String, Type, Pos)> = Vec::new();
            for v in &mut d.values {
                self.known_type(&mut v.ty, v.ty_pos);
                if let Some((_, _, first)) = values.iter().find(|(n, _, _)| *n == v.name) {
                    self.mistakes.add(
                        v.name_pos,
                        format!(
                            "`{}` already has a value called `{}` (line {}). Give this one \
                             another name.",
                            d.name, v.name, first.line
                        ),
                    );
                    continue;
                }
                if let Some(message) = not_plain(&d.name, &v.name, &v.ty) {
                    self.mistakes.add(v.ty_pos, message);
                    continue;
                }
                values.push((v.name.clone(), v.ty.clone(), v.name_pos));
            }
            if let Some(info) = self.data.get_mut(&d.name) {
                info.values = values;
            }
        }
    }

    /// Which data blocks are attached to which states, so `pose.speed` can be read on any line.
    /// Two blocks attached to one state can't share a value's name.
    pub(super) fn gather_attaches(&mut self, statements: &[Statement]) {
        for statement in statements {
            let Statement::Attach(a) = statement else {
                continue;
            };
            let data_ok = self.attach_names_data(a);
            let state_ok = self.attach_names_state(a);
            if !data_ok || !state_ok {
                continue;
            }
            let list = self.attached.get(&a.state).cloned().unwrap_or_default();
            if let Some((_, first)) = list.iter().find(|(d, _)| *d == a.data) {
                self.mistakes.add(
                    a.data_pos,
                    format!(
                        "`{}` is already attached to `{}` (line {}). Give each option its \
                         values in that one `attach`.",
                        a.data, a.state, first.line
                    ),
                );
                continue;
            }
            let mine = self.value_names(&a.data);
            let clash = list.iter().find_map(|(other, _)| {
                let theirs = self.value_names(other);
                mine.iter()
                    .find(|n| theirs.contains(n))
                    .map(|n| (other.clone(), n.clone()))
            });
            if let Some((other, value)) = clash {
                let lower = lower_first(&a.state);
                self.mistakes.add(
                    a.data_pos,
                    format!(
                        "`{}` and `{other}` both have a value called `{value}`, and both are \
                         attached to `{}`, so `{lower}.{value}` couldn't mean just one. Give one \
                         of them another name in its data block.",
                        a.data, a.state
                    ),
                );
                continue;
            }
            self.attached
                .entry(a.state.clone())
                .or_default()
                .push((a.data.clone(), a.pos));
        }
    }

    /// Whether an `attach` names a data block first, pointing it out if not.
    fn attach_names_data(&mut self, a: &AttachDef) -> bool {
        if self.data.contains_key(&a.data) {
            return true;
        }
        let message = if self.states.contains_key(&a.data) {
            if self.data.contains_key(&a.state) {
                format!(
                    "`attach` names the data block first, then the state: `attach {}: {} {{ … }}`.",
                    a.state, a.data
                )
            } else {
                format!(
                    "`{}` is a state. `attach` names a data block first, then the state: \
                     `attach Move: {} {{ … }}`, with `data Move {{ … }}` written too.",
                    a.data, a.data
                )
            }
        } else if self.modules.contains_key(&a.data) {
            format!(
                "`{}` is a module, and only data blocks are attached to states: make it \
                 `data {} {{ … }}` with plain values, or keep {} in a field.",
                a.data,
                a.data,
                crate::ast::a(&a.data)
            )
        } else {
            match self.data.keys().find(|d| d.eq_ignore_ascii_case(&a.data)) {
                Some(close) => format!(
                    "Cas doesn't know a data block called `{}`. Capitals matter in names: did \
                     you mean `{close}`?",
                    a.data
                ),
                None => format!(
                    "Cas doesn't know a data block called `{}`. Make it, with its values: \
                     `data {} {{ float speed; }}`.",
                    a.data, a.data
                ),
            }
        };
        self.mistakes.add(a.data_pos, message);
        false
    }

    /// Whether an `attach` names a state after its `:`, pointing it out if not.
    fn attach_names_state(&mut self, a: &AttachDef) -> bool {
        if self.states.contains_key(&a.state) {
            return true;
        }
        if self.states.contains_key(&a.data) {
            // Already pointed out, the other way round.
            return false;
        }
        let message = if self.data.contains_key(&a.state) || self.modules.contains_key(&a.state) {
            format!(
                "`{}` isn't a state, and `attach` gives values to a state's options. Name a \
                 state after the `:`: `attach {}: Pose {{ … }}`.",
                a.state, a.data
            )
        } else {
            match self
                .states
                .keys()
                .find(|s| s.eq_ignore_ascii_case(&a.state))
            {
                Some(close) => format!(
                    "Cas doesn't know a state called `{}`. Capitals matter in names: did you \
                     mean `{close}`?",
                    a.state
                ),
                None => format!(
                    "Cas doesn't know a state called `{}`. Make it, with its options: \
                     `state {} = [Idle, Run];`.",
                    a.state, a.state
                ),
            }
        };
        self.mistakes.add(a.state_pos, message);
        false
    }

    /// A data block's values' names, in the order written.
    fn value_names(&self, data: &str) -> Vec<String> {
        self.data
            .get(data)
            .map(|d| d.values.iter().map(|(n, _, _)| n.clone()).collect())
            .unwrap_or_default()
    }

    /// One of a data block's values: its type.
    fn value_of(&self, data: &str, name: &str) -> Option<Type> {
        self.data
            .get(data)?
            .values
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, t, _)| t.clone())
    }

    /// The data block attached to `state` that has a value called `name`.
    pub(super) fn attached_with(&self, state: &str, name: &str) -> Option<String> {
        self.attached
            .get(state)?
            .iter()
            .find(|(d, _)| self.value_of(d, name).is_some())
            .map(|(d, _)| d.clone())
    }

    /// A data block written out, for examples in mistakes: `{ speed: …, clip: … }`.
    pub(super) fn data_example(&self, data: &str) -> String {
        let values: Vec<String> = self
            .value_names(data)
            .iter()
            .map(|n| format!("{n}: …"))
            .collect();
        if values.is_empty() {
            "{ … }".to_string()
        } else {
            format!("{{ {} }}", values.join(", "))
        }
    }

    /// `{ speed: 9, clip: "sprint" }`: its shape comes from the type it goes into.
    pub(super) fn data_value(&mut self, e: &mut Expr, expect: Option<Type>) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::DataValue(fields) = &mut e.kind else {
            unreachable!("data_value() is only given data blocks written out");
        };
        let data = match &expect {
            Some(Type::Data(d)) if self.data.contains_key(&**d) => d.to_string(),
            Some(Type::Unknown) => {
                for (_, _, value) in fields.iter_mut() {
                    self.expr(value, None);
                }
                return (Type::Unknown, false);
            }
            other => {
                for (_, _, value) in fields.iter_mut() {
                    self.expr(value, None);
                }
                let example = self
                    .data
                    .iter()
                    .min_by_key(|(_, d)| d.pos)
                    .map(|(name, _)| name.clone());
                let message = match (other, example) {
                    (Some(Type::Data(_)), _) => return (Type::Unknown, false),
                    (Some(want), _) if *want != Type::Any => format!(
                        "`{{ … }}` holds a data block's values, but {} is wanted here.{}",
                        want.plain(),
                        match self.example_value(want) {
                            Some(example) => format!(" Write one there instead, like `{example}`."),
                            None => format!(" Write {} there instead.", want.plain()),
                        }
                    ),
                    (_, Some(name)) => format!(
                        "A data block's values in `{{ }}` take their shape from where they go, \
                         and nothing here says which data block they are. Keep them in a \
                         variable of its type first: `{name} kept: {};`.",
                        self.data_example(&name)
                    ),
                    (_, None) => "A data block's values in `{ }` take their shape from where \
                                  they go, and there's no data block here. Write one first, \
                                  like `data Move { float speed; }`, then \
                                  `Move walk: { speed: 2 };`."
                        .to_string(),
                };
                self.mistakes.add(pos, message);
                return (Type::Unknown, false);
            }
        };
        let shape = self.data[&data]
            .values
            .iter()
            .map(|(n, t, _)| (n.clone(), t.clone()))
            .collect::<Vec<_>>();
        let mut seen: Vec<String> = Vec::new();
        for (name, at, value) in fields.iter_mut() {
            let want = shape
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, t)| t.clone());
            self.expr(value, want.clone());
            self.not_a_range(value);
            if seen.contains(name) {
                self.mistakes.add(
                    *at,
                    format!("`{name}` is given twice in these values. Give each value once."),
                );
                continue;
            }
            seen.push(name.clone());
            match want {
                Some(ty) => self.fit(&ty, value, &format!("`{name}` in `{data}`")),
                None => {
                    let message = self.no_such_value(&data, name);
                    self.mistakes.add(*at, message);
                }
            }
        }
        let missing: Vec<String> = shape
            .iter()
            .filter(|(n, _)| !seen.contains(n))
            .map(|(n, _)| n.clone())
            .collect();
        if !missing.is_empty() && !self.partial_data {
            let quoted: Vec<String> = missing.iter().map(|m| format!("`{m}`")).collect();
            let adds: Vec<String> = missing.iter().map(|m| format!("`{m}: …`")).collect();
            self.mistakes.add(
                pos,
                format!(
                    "These values of `{data}` leave out {}. Every value is given: add {}, or \
                     `{}: nothing` for no value yet.",
                    in_words(&quoted, "and"),
                    in_words(&adds, "and"),
                    missing[0]
                ),
            );
        }
        (Type::Data(Rc::from(data.as_str())), false)
    }

    /// The mistake for a value a data block doesn't have.
    fn no_such_value(&self, data: &str, name: &str) -> String {
        let names = self.value_names(data);
        if let Some(close) = names
            .iter()
            .find(|n| n.eq_ignore_ascii_case(name) && *n != name)
        {
            return format!(
                "{} has no value called `{name}`. Capitals matter in names: did you \
                 mean `{close}`?",
                crate::ast::capital_a(data)
            );
        }
        let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
        let are = if names.len() == 1 {
            "Its value is"
        } else {
            "Its values are"
        };
        format!(
            "{} has no value called `{name}`. {are} {}. To add one, write it in \
             `data {data}`.",
            crate::ast::capital_a(data),
            in_words(&quoted, "and")
        )
    }

    /// `sprint.speed`, where `sprint` is a data block. `None` when it isn't one.
    pub(super) fn data_field(
        &mut self,
        e: &mut Expr,
        name: &str,
        name_pos: Pos,
    ) -> Option<(Type, bool)> {
        let ExprKind::Field { of, .. } = &mut e.kind else {
            return None;
        };
        let Type::Data(data) = &of.ty else {
            return None;
        };
        let data = data.to_string();
        let Some(ty) = self.value_of(&data, name) else {
            let message = self.no_such_value(&data, name);
            self.mistakes.add(name_pos, message);
            return Some((Type::Unknown, true));
        };
        let of = std::mem::replace(of, Box::new(Expr::new(ExprKind::Nothing, e.pos)));
        e.kind = ExprKind::DataField {
            of,
            name: name.to_string(),
        };
        Some((ty, true))
    }

    /// `pose.speed` or `Pose.Run.speed`: a value attached to a state's options. `None` when
    /// `of` isn't a state's option, or no data block attached to its state has that value.
    pub(super) fn attached_field(&mut self, e: &mut Expr, name: &str) -> Option<(Type, bool)> {
        let ExprKind::Field { of, .. } = &mut e.kind else {
            return None;
        };
        let Type::State(state) = &of.ty else {
            return None;
        };
        let state = state.to_string();
        let data = self.attached_with(&state, name)?;
        let ty = self.value_of(&data, name)?;
        let of = std::mem::replace(of, Box::new(Expr::new(ExprKind::Nothing, e.pos)));
        e.kind = ExprKind::Attached {
            of,
            state,
            data,
            name: name.to_string(),
        };
        Some((ty, true))
    }

    /// The mistake for `pose.wrong`: no data block attached to the state has that value.
    pub(super) fn not_attached(&self, state: &str, shown_as: &str, name: &str) -> String {
        let names: Vec<String> = self
            .attached
            .get(state)
            .map(|list| list.iter().flat_map(|(d, _)| self.value_names(d)).collect())
            .unwrap_or_default();
        if names.is_empty() {
            return format!(
                "`{shown_as}` has no `{name}`: nothing is attached to `{state}`'s options. To give \
                 each option its own values, attach a data block: `attach Move: {state} {{ … }}`, \
                 with `data Move {{ float {name}; }}`."
            );
        }
        if let Some(close) = names
            .iter()
            .find(|n| n.eq_ignore_ascii_case(name) && *n != name)
        {
            return format!(
                "`{state}` has no value called `{name}` attached. Capitals matter in names: did \
                 you mean `{close}`?"
            );
        }
        let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
        format!(
            "`{state}` has no value called `{name}` attached to its options. Its attached values \
             are {}. To add one, write it in the data block that's attached.",
            in_words(&quoted, "and")
        )
    }

    /// `attach Move: Pose { Idle: { … }; Run: { … }; }`: every option gets values, written out
    /// in full.
    pub(super) fn attach_statement(&mut self, a: &mut AttachDef) {
        if !self.scopes.is_empty() || self.method.is_some() {
            self.mistakes.add(
                a.pos,
                format!(
                    "`attach` is written at the top of the file, not inside a block or method: \
                     move `attach {}: {} {{ … }}` out to the top.",
                    a.data, a.state
                ),
            );
            return;
        }
        let state = self.states.contains_key(&a.state).then(|| a.state.clone());
        let data = self.data.contains_key(&a.data).then(|| a.data.clone());
        let mut paths: Option<Vec<String>> = None;
        if let Some(state) = &state {
            let mut found: Vec<String> = Vec::new();
            let mut ok = true;
            for entry in a.entries.iter() {
                let Some(path) = self.path_in(state, &entry.path, entry.pos, "`attach`") else {
                    ok = false;
                    continue;
                };
                if found.contains(&path) {
                    self.mistakes.add(
                        entry.pos,
                        format!(
                            "This `attach` gives `{path}` its values twice. Give each option \
                             its values once."
                        ),
                    );
                    ok = false;
                    continue;
                }
                found.push(path);
            }
            if ok {
                let (covers, missing) = coverage(&self.states[state].paths, &found);
                for (entry, covers) in a.entries.iter_mut().zip(covers) {
                    entry.covers = covers;
                }
                if !missing.is_empty() {
                    let adds: Vec<String> =
                        missing.iter().map(|m| format!("{m}: {{ … }};")).collect();
                    let inner = if missing.iter().any(|m| self.has_inner(state, m)) {
                        " An option's values also go to the options inside it that aren't given \
                         their own."
                    } else {
                        ""
                    };
                    self.mistakes.add(
                        a.pos,
                        format!(
                            "This `attach` gives no values for {} of `{state}`. Every option \
                             needs them: add {}.{inner}",
                            listed(&missing, "or"),
                            listed(&adds, "and")
                        ),
                    );
                } else {
                    paths = Some(found);
                }
            }
        }
        let want = data
            .as_ref()
            .map_or(Type::Unknown, |d| Type::Data(Rc::from(d.as_str())));
        // An inner option can give only some values, taking the rest from its outer options,
        // so each entry is checked on its own first; what each option ends up with is checked
        // below.
        let partial = std::mem::replace(&mut self.partial_data, true);
        let mut checked = true;
        for entry in a.entries.iter_mut() {
            let value = &mut entry.value;
            if self.uses_names(value) {
                self.mistakes.add(
                    value.pos,
                    format!(
                        "Attached values are made before anything runs, so they're written out \
                         in full, like `{}`: they can't use variables or call methods.",
                        data.as_ref().map_or("{ speed: 6.5 }".to_string(), |d| self
                            .data_example(d)
                            .replace('…', "1"))
                    ),
                );
                checked = false;
                continue;
            }
            self.expr(value, Some(want.clone()));
            self.not_a_range(value);
            if reads_attached(value) {
                self.mistakes.add(
                    value.pos,
                    "Attached values are made before anything runs, so one can't read another \
                     attached value: write the value out in full, like `6.5`.",
                );
                checked = false;
                continue;
            }
            self.fit(&want, value, "An option's values");
        }
        self.partial_data = partial;
        if let (Some(paths), Some(data), true) = (paths, data, checked) {
            self.fill_attached(a, &paths, &data);
        }
    }

    /// Gives each option's values in an `attach` the values it takes from its outer options,
    /// most precise first, and points out an option left without some of them.
    fn fill_attached(&mut self, a: &mut AttachDef, paths: &[String], data: &str) {
        let names = self.value_names(data);
        let given: Vec<Vec<(String, Pos, Expr)>> = a
            .entries
            .iter()
            .map(|e| match &e.value.kind {
                ExprKind::DataValue(fields) => fields.clone(),
                _ => Vec::new(),
            })
            .collect();
        // Each entry's outer entries, nearest first.
        let outers = |path: &str| -> Vec<usize> {
            let mut out = Vec::new();
            let mut at = path;
            while let Some(dot) = at.rfind('.') {
                at = &at[..dot];
                if let Some(k) = paths.iter().position(|p| p == at) {
                    out.push(k);
                }
            }
            out
        };
        for (i, entry) in a.entries.iter_mut().enumerate() {
            if entry.covers.is_empty() {
                continue;
            }
            let mut fields = given[i].clone();
            let mut from: Vec<String> = Vec::new();
            for k in outers(&paths[i]) {
                for field in &given[k] {
                    if !fields.iter().any(|(n, _, _)| *n == field.0) {
                        fields.push(field.clone());
                        if !from.contains(&paths[k]) {
                            from.push(paths[k].clone());
                        }
                    }
                }
            }
            let missing: Vec<String> = names
                .iter()
                .filter(|n| !fields.iter().any(|(f, _, _)| f == *n))
                .cloned()
                .collect();
            if !missing.is_empty() {
                let quoted: Vec<String> = missing.iter().map(|m| format!("`{m}`")).collect();
                let adds: Vec<String> = missing.iter().map(|m| format!("`{m}: …`")).collect();
                let taken = if from.is_empty() {
                    String::new()
                } else {
                    format!(" It takes the others from {}.", listed(&from, "and"))
                };
                self.mistakes.add(
                    entry.pos,
                    format!(
                        "`{}` is left without {} of `{data}`.{taken} Every option needs every \
                         value: add {} to its values, or to an option it's inside.",
                        paths[i],
                        in_words(&quoted, "and"),
                        in_words(&adds, "and")
                    ),
                );
                continue;
            }
            // In the shape's order, as values written in full are shown.
            fields.sort_by_key(|(n, _, _)| names.iter().position(|m| m == n));
            if let ExprKind::DataValue(written) = &mut entry.value.kind {
                *written = fields;
            }
        }
    }

    /// Whether an option has options inside it.
    fn has_inner(&self, state: &str, path: &str) -> bool {
        self.states[state]
            .paths
            .iter()
            .any(|p| p.starts_with(path) && p[path.len()..].starts_with('.'))
    }

    /// Why the value holding a part or value being changed (`at` in `at.y: 0;`, `bag["apple"]`
    /// in `bag["apple"].amount -: 1;`) can't be changed, or `None` when it can: it must be kept
    /// in a variable, a field or an array's item (or inside a data block kept in one), not
    /// locked, not a loop's own variable, and not attached to a state's options. `s` is the
    /// whole thing being changed; `noun` and `part` say what the holder is and what's changed.
    pub(super) fn holder_problem(
        &self,
        holder: &Expr,
        s: &str,
        name: &str,
        noun: &str,
        part: &str,
    ) -> Option<String> {
        let h = shown(holder);
        match &holder.kind {
            ExprKind::Name(var) => match self.find(var) {
                super::Found::Var(v) if v.lock => Some(format!(
                    "`{h}` is locked: it keeps the value it starts with, so `{s}` can't change. \
                     To change it, take `lock` off where it's made (line {}).",
                    v.pos.line
                )),
                super::Found::Var(v) if v.counter => Some(format!(
                    "`{h}` is set by the loop each round, so `{s}` can't be changed inside the \
                     loop. To work with a changed one, make a new variable from it: \
                     `{} next: {h};`.",
                    v.ty.word()
                )),
                _ => None,
            },
            ExprKind::FieldOf { of, name: field } => match &of.ty {
                Type::Module(m) => match self.field_of(m, field) {
                    Some(f) if self.host_keeps(&f) => Some(format!(
                        "`{h}` can only be read: the host keeps it, so `{s}` can't change. Keep \
                         a copy to change: `{} v: {h}; v.{name}: …;`.",
                        holder.ty.word()
                    )),
                    Some(f) if f.lock => Some(format!(
                        "`{h}` is locked: it keeps the value it starts with, so `{s}` can't \
                         change. To change it, take `lock` off its field in `{m}` (line {}).",
                        f.pos.line
                    )),
                    _ => None,
                },
                _ => None,
            },
            ExprKind::Index { .. } | ExprKind::Held(_) => None,
            ExprKind::DataField { of, .. } => self.holder_problem(of, s, name, noun, part),
            ExprKind::Attached { .. } => Some(self.fixed(holder)),
            _ => Some(format!(
                "Only {noun} kept in a variable, a field or an array can have {part} changed. \
                 Keep it first, then change it: `{} v: {h}; v.{name}: …;`.",
                holder.ty.word()
            )),
        }
    }

    /// `sprint.speed: 3;` or `bag["apple"].amount -: 1;`: the data block's holder gets a new
    /// data block with that value changed, so no copy of it changes.
    pub(super) fn set_data(
        &mut self,
        pos: Pos,
        target: &mut Expr,
        value: &mut Expr,
        short: Option<&'static str>,
    ) {
        let s = shown(target);
        let (holder, name) = match &target.kind {
            ExprKind::DataField { of, name } => (of, name.clone()),
            _ => {
                // Attached to a state's options: fixed.
                let message = self.fixed(target);
                self.mistakes.add(pos, message);
                self.expr(value, None);
                return;
            }
        };
        if let Some(problem) = self.holder_problem(holder, &s, &name, "a data block", "a value") {
            self.mistakes.add(pos, problem);
        }
        let ty = target.ty.clone();
        if let Some(sign) = short {
            let held = Expr {
                kind: ExprKind::DataField {
                    of: Box::new(Expr {
                        kind: ExprKind::Held(shown(holder)),
                        pos,
                        ty: holder.ty.clone(),
                        maybe_nothing: false,
                        name_at: pos,
                    }),
                    name: name.clone(),
                },
                pos,
                ty: ty.clone(),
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
        self.expr(value, Some(ty.clone()));
        self.not_a_range(value);
        if short.is_some() && value.ty == Type::Float && ty == Type::Int {
            self.mistakes.add(
                pos,
                super::statements::short_made_float(&s, "is", short.unwrap_or("+:"), value),
            );
        } else {
            self.fit(&ty, value, &format!("`{s}`"));
        }
    }

    /// Why an array or grid kept in a data block can't be changed here (`make().items.add(1);`,
    /// a locked data block, one attached to a state's options), or `None` when it can, or
    /// when it isn't kept in a data block at all.
    pub(super) fn data_array_problem(&self, array: &Expr) -> Option<String> {
        match &array.kind {
            ExprKind::DataField { of, name } => {
                self.holder_problem(of, &shown(array), name, "a data block", "an array")
            }
            ExprKind::Attached { .. } => Some(self.fixed(array)),
            ExprKind::Index { of, .. } if crate::ast::owned_by_data(of) => {
                self.data_array_problem(of)
            }
            _ => None,
        }
    }

    /// When a value attached to a state's options is being changed (`Pose.Run.speed: 3;`):
    /// the mistake saying it's fixed.
    pub(super) fn fixed(&self, attached: &Expr) -> String {
        let state = match &attached.kind {
            ExprKind::Attached { state, .. } => state.clone(),
            _ => String::new(),
        };
        format!(
            "`{}` is attached to `{state}`'s options, so it's fixed: it's the same for \
             everything in that option, and changing it would change it for every one of them at \
             once. A change for one character lives on that character instead, as a field of its \
             own: `float slow: 1;` in its module.",
            shown(attached)
        )
    }
}

/// Why a type can't be one of a data block's values, or `None` when it can.
fn not_plain(data: &str, name: &str, ty: &Type) -> Option<String> {
    Some(match ty {
        Type::Module(m) => format!(
            "`{m}` is a module, and a data block holds plain values, which are copied when \
             handed over; modules are shared, not copied. To keep {}, give a module a field \
             for it: `{m} {name}: nothing;`.",
            crate::ast::a(m)
        ),
        Type::Method(_) => format!(
            "A data block holds plain values, not methods. To keep a method with values, make \
             `{data}` a module, with a field for it: `{} {name}: nothing;`.",
            ty.word()
        ),
        // Arrays and grids are copied along with the data block, so they must hold plain
        // values too.
        Type::Array(item) if **item == Type::Any => format!(
            "A plain `Array` could hold anything, even modules, which a data block can't copy. \
             Give it the type of its items: `Array(int) {name};`."
        ),
        Type::Array(item) | Type::Grid(item) => return not_plain(data, name, item),
        Type::Blueprint(_) => format!(
            "A data block holds plain values, and a `Blueprint` names one of the program's modules, \
             which only lives while it runs, so saves can't hold it. Keep it in a module's \
             field instead: `{} {name}: nothing;`.",
            ty.word()
        ),
        Type::Random => format!(
            "A data block holds plain values, and a `Random` is a generator that moves on with \
             every number it gives: it's shared, not copied. Keep it in a module's field \
             instead: `Random {name}: 42;`."
        ),
        Type::Task | Type::Timer | Type::Cooldown | Type::Spring | Type::Tween => format!(
            "A data block holds plain values, and {} keeps time: it's shared, not copied, \
             and saves never hold one. Keep it in a module's field instead: \
             `{} {name}: nothing;`.",
            crate::ast::a(&ty.word()),
            ty.word()
        ),
        _ => return None,
    })
}

/// Whether a value reads a value attached to a state's options anywhere inside it.
fn reads_attached(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Attached { .. } => true,
        ExprKind::DataValue(fields) => fields.iter().any(|(_, _, v)| reads_attached(v)),
        ExprKind::DataField { of, .. }
        | ExprKind::Part { of, .. }
        | ExprKind::Unary { value: of, .. }
        | ExprKind::Brackets(of)
        | ExprKind::Convert(of)
        | ExprKind::ToBig(of) => reads_attached(of),
        ExprKind::Binary { left, right, .. } => reads_attached(left) || reads_attached(right),
        ExprKind::List(items) => items.iter().any(|i| reads_attached(&i.value)),
        ExprKind::Template(pieces) => pieces.iter().any(|p| match p {
            crate::ast::TextPiece::Value(v, _) => reads_attached(v),
            crate::ast::TextPiece::Text(_) => false,
        }),
        _ => false,
    }
}

/// A name with a small first letter, as a variable holding it might be called: `Pose` → `pose`.
pub(super) fn lower_first(name: &str) -> String {
    let mut letters = name.chars();
    match letters.next() {
        Some(first) => first.to_lowercase().chain(letters).collect(),
        None => String::new(),
    }
}
