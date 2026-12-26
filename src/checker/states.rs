//! Checking states: their options, the types named after them, options written out
//! (`GameState.ActiveGame`), `check` and the one-line check, `in`, and loops over a state's
//! options.

use std::collections::HashMap;
use std::rc::Rc;

use super::values::to_big;
use super::{Checker, Found};
use crate::ast::{shown, Branch, Expr, ExprKind, LoopVar, OptionDef, Statement, Type, When};
use crate::mistake::Pos;

/// A state, as the checker knows it.
pub(super) struct StateInfo {
    pub pos: Pos,
    /// Every option's path from the state, in the order written, each outer option before
    /// the options inside it: `MainMenu`, `ActiveGame`, `ActiveGame.Exploration`, …
    pub paths: Vec<String>,
}

impl StateInfo {
    pub(super) fn has(&self, path: &str) -> bool {
        self.paths.iter().any(|p| p == path)
    }

    /// The options directly inside `outer` (`""` for the state itself), as their own names.
    fn inside(&self, outer: &str) -> Vec<String> {
        self.paths
            .iter()
            .filter(|p| outer_of(p) == outer)
            .map(|p| p.rsplit('.').next().unwrap_or(p).to_string())
            .collect()
    }
}

/// The path of the option `path` is inside, or `""` for a top option.
fn outer_of(path: &str) -> &str {
    path.rfind('.').map_or("", |dot| &path[..dot])
}

/// Whether `path` is `outer`, or inside it.
fn within(path: &str, outer: &str) -> bool {
    path == outer || (path.starts_with(outer) && path[outer.len()..].starts_with('.'))
}

/// Whether `path` is a group: an option with options inside it. A group is never a value of its
/// own: a variable is always in one of its inner options.
pub(super) fn is_group(all: &[String], path: &str) -> bool {
    all.iter().any(|p| p.len() > path.len() && within(p, path))
}

/// For each `when` (or one-line check option), given as paths, every option it runs for: the
/// options a value can be in (not groups), its own or inside it, with no more precise `when` of
/// their own. Also the options no `when` covers: named by the outermost option all of whose
/// insides are missing, since one `when` for that covers the rest.
pub(super) fn coverage(all: &[String], whens: &[String]) -> (Vec<Vec<String>>, Vec<String>) {
    let mut covers = vec![Vec::new(); whens.len()];
    let mut uncovered: Vec<&String> = Vec::new();
    for path in all.iter().filter(|p| !is_group(all, p)) {
        let best = whens
            .iter()
            .enumerate()
            .filter(|(_, w)| within(path, w))
            .max_by_key(|(_, w)| w.len());
        match best {
            Some((i, _)) => covers[i].push(path.clone()),
            None => uncovered.push(path),
        }
    }
    let mut missing: Vec<String> = Vec::new();
    for path in all {
        if missing.iter().any(|m| within(path, m)) {
            continue;
        }
        let mut leaves = all.iter().filter(|p| within(p, path) && !is_group(all, p));
        if leaves.all(|leaf| uncovered.contains(&leaf)) && uncovered.iter().any(|u| within(u, path))
        {
            missing.push(path.clone());
        }
    }
    (covers, missing)
}

/// A list in words: "`a`", "`a` and `b`", "`a`, `b` and `c`".
pub(super) fn listed(items: &[String], last: &str) -> String {
    let quoted: Vec<String> = items.iter().map(|i| format!("`{i}`")).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., final_one] => format!("{} {last} {final_one}", rest.join(", ")),
    }
}

impl Checker<'_> {
    /// Before anything else: every state at the top of the file, so any line can use them.
    pub(super) fn gather_states(&mut self, statements: &[Statement]) {
        for statement in statements {
            let Statement::State(d) = statement else {
                continue;
            };
            if self.already_named(&d.name, d.name_pos, "a state") {
                continue;
            }
            let mut paths = Vec::new();
            self.option_paths(&d.name, "", &d.options, &mut paths);
            self.states.insert(
                d.name.clone(),
                StateInfo {
                    pos: d.name_pos,
                    paths,
                },
            );
        }
    }

    fn option_paths(
        &mut self,
        state: &str,
        outer: &str,
        options: &[OptionDef],
        out: &mut Vec<String>,
    ) {
        let mut seen: HashMap<&str, Pos> = HashMap::new();
        for option in options {
            if let Some(first) = seen.get(option.name.as_str()) {
                let place = if outer.is_empty() {
                    format!("`{state}`")
                } else {
                    format!("`{state}.{outer}`")
                };
                self.mistakes.add(
                    option.pos,
                    format!(
                        "{place} already has an option called `{}` (line {}). Give each option \
                         its own name.",
                        option.name, first.line
                    ),
                );
                continue;
            }
            seen.insert(&option.name, option.pos);
            let path = if outer.is_empty() {
                option.name.clone()
            } else {
                format!("{outer}.{}", option.name)
            };
            out.push(path.clone());
            self.option_paths(state, &path, &option.inner, out);
        }
    }

    /// The first option of a state, written out, for examples in mistakes: `Mood.Calm`.
    pub(super) fn first_option(&self, state: &str) -> String {
        match self.states.get(state).and_then(|s| s.paths.first()) {
            Some(path) => format!("{state}.{path}"),
            None => format!("{state}.…"),
        }
    }

    /// Whether a value is a state's own name, as in `Item.from(name)`.
    pub(super) fn names_a_state(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Name(name) if matches!(self.find(name), Found::State))
    }

    /// The option text written out names, as `Mood.Calm`, if it's one a value of `state` can be.
    pub(super) fn option_in(&self, state: &str, e: &Expr) -> Option<String> {
        let ExprKind::Text(text) = &e.kind else {
            return None;
        };
        let info = self.states.get(state)?;
        (info.has(text) && !is_group(&info.paths, text)).then(|| format!("{state}.{text}"))
    }

    /// `Item.from(name)`: the option of a state that text names (0.45, decision 218), or the
    /// one at a place in it (0.47, decision 221), or nothing. `None` when it isn't that call.
    pub(super) fn option_from(&mut self, e: &mut Expr) -> Option<(Type, bool)> {
        let pos = e.pos;
        let ExprKind::Tool { of, name, args } = &mut e.kind else {
            return None;
        };
        let ExprKind::Name(state) = &of.kind else {
            return None;
        };
        if name != "from" || !matches!(self.find(state), super::Found::State) {
            return None;
        }
        let state = state.clone();
        let ty = Type::State(state.as_str().into());
        let inside = match args.first().map(|a| &a.value.kind) {
            Some(ExprKind::Text(text)) => format!("{text}."),
            _ => String::new(),
        };
        let example = format!(
            "`{state}.from(\"{}\")`",
            self.option_path_like(&state, &inside)
        );
        of.ty = ty.clone();
        if let Some((arg_name, at)) = args.iter().find_map(|a| a.name.clone()) {
            self.mistakes.add(
                at,
                format!("`{state}.from()` doesn't take named values: leave out `{arg_name}:`."),
            );
            return Some((Type::Unknown, false));
        }
        let [arg] = args.as_mut_slice() else {
            self.mistakes.add(
                pos,
                format!(
                    "`{state}.from()` takes one value, the option's name as text or its place, \
                     counted from 0: {example}."
                ),
            );
            return Some((Type::Unknown, false));
        };
        let value = &mut arg.value;
        self.expr(value, Some(Type::Text));
        self.not_a_range(value);
        if !matches!(value.ty, Type::Text | Type::Int | Type::Unknown) {
            self.mistakes.add(
                value.pos,
                format!(
                    "`{state}.from()` finds an option by its name as text or its place as an \
                     `int`, but `{}` is {}: {example}.",
                    crate::ast::shown(value),
                    value.ty.plain()
                ),
            );
            return Some((Type::Unknown, false));
        }
        // Written out, it's known now whether there is one.
        if let ExprKind::Int(digits) = &value.kind {
            let count = self.states.get(&state).map_or(0, |s| {
                s.paths.iter().filter(|p| !is_group(&s.paths, p)).count()
            });
            if digits.parse::<usize>().map_or(true, |at| at >= count) {
                let (options, last) = match count {
                    1 => ("one option".to_string(), "the only place is 0".to_string()),
                    _ => (
                        format!("{count} options"),
                        format!("the last place is {}", count.saturating_sub(1)),
                    ),
                };
                let message = format!(
                    "`{state}` has {options}, counted from 0, so {last}, and this is always \
                     nothing."
                );
                self.mistakes.add(value.pos, message);
            }
        }
        if let ExprKind::Text(text) = &value.kind {
            if self.option_in(&state, value).is_none() {
                let group = self.states.get(&state).is_some_and(|s| s.has(text));
                let message = if group {
                    format!(
                        "`{state}.{text}` has options inside it, so it's a group, never a value \
                         of its own, and this is always nothing. Name one of the options inside \
                         it, with a `.` between: {example}."
                    )
                } else {
                    format!(
                        "`{state}` has no option called \"{text}\", so this is always nothing. \
                         Its options are written as they're named, capitals and all: {example}."
                    )
                };
                self.mistakes.add(value.pos, message);
            }
        }
        Some((ty, true))
    }

    /// The first option of a state a value can be, by its path: `Calm`. One whose path starts
    /// with `inside`, if there is one.
    fn option_path_like(&self, state: &str, inside: &str) -> String {
        let paths = self.states.get(state).map_or(&[][..], |s| &s.paths);
        let mut values = paths.iter().filter(|p| !is_group(paths, p));
        let near = values.clone().find(|p| p.starts_with(inside));
        near.or_else(|| values.next())
            .cloned()
            .unwrap_or_else(|| "…".to_string())
    }

    /// A type written in the program: a name that isn't a built-in type must be a state's.
    /// Otherwise it's pointed out, and becomes `Unknown` so it causes no more mistakes.
    pub(super) fn known_type(&mut self, ty: &mut Type, pos: Pos) {
        if let Type::Method(m) = ty {
            let m = std::rc::Rc::make_mut(m);
            for p in &mut m.params {
                self.known_type(p, pos);
            }
            if let Some(g) = &mut m.gives {
                self.known_type(g, pos);
            }
            return;
        }
        if let Type::Array(item) | Type::Grid(item) = ty {
            self.known_type(Rc::make_mut(item), pos);
            return;
        }
        if let Type::Blueprint(Some(of)) = ty {
            if !self.kind_bound_known(of, pos) {
                *ty = Type::Blueprint(None);
            }
            return;
        }
        if let Type::Typed(used) = ty {
            let message = self.typed_left_over(used);
            self.mistakes.add(pos, message);
            *ty = Type::Unknown;
            return;
        }
        let Type::Named(name) = ty else { return };
        if !self.kind_params.iter().any(|(k, _)| **k == **name) && self.typed_known(name, pos) {
            *ty = Type::Unknown;
            return;
        }
        if let Some((_, bound)) = self.kind_params.iter().rev().find(|(k, _)| **k == **name) {
            *ty = Type::kind_of(name.clone(), bound.clone());
            return;
        }
        if self.states.contains_key(&**name) {
            *ty = Type::State(name.clone());
            return;
        }
        if self.modules.contains_key(&**name) {
            *ty = Type::Module(name.clone());
            return;
        }
        if self.data.contains_key(&**name) {
            *ty = Type::Data(name.clone());
            return;
        }
        if let Some(at) = self.kind_names.get(&**name) {
            let message = format!(
                "`{name}` stands for a module only in the method whose head takes `Blueprint {name}` \
                 (line {}): in its head and inside it. Here, write the module's own name, like \
                 `{}`.",
                at.line,
                self.some_template().unwrap_or_else(|| "Health".to_string())
            );
            self.mistakes.add(pos, message);
            *ty = Type::Unknown;
            return;
        }
        if self.is_old_kind(name) {
            let example = self.some_template().unwrap_or_else(|| "Goblin".to_string());
            let message =
                format!("`Kind` is now written `Blueprint` (Cas 0.24): `Blueprint b: {example};`.");
            self.mistakes.add(pos, message);
            *ty = Type::Unknown;
            return;
        }
        let message = match self.found_as_other(name) {
            Some(what) => format!(
                "`{name}` is {what}, not a type. A type is one of Cas's own (`int`, `float`, \
                 `string`, `Array(int)` and the rest), or a state's, module's or data block's \
                 name."
            ),
            None => {
                let close = self
                    .states
                    .keys()
                    .chain(self.modules.keys())
                    .chain(self.data.keys())
                    .find(|known| known.eq_ignore_ascii_case(name));
                let other = crate::words::other_languages_word(name)
                    .or_else(|| crate::words::other_languages_kind(name, "Pet"));
                match close {
                    _ if other.is_some() => other.unwrap_or_default(),
                    Some(known) => format!(
                        "Cas doesn't know the type `{name}`. Capitals matter in names: did you \
                         mean `{known}`?"
                    ),
                    None => format!(
                        "Cas doesn't know the type `{name}`. A type is one of Cas's own \
                         (`int`, `float`, `string`, `Array(int)` and the rest), a state, a \
                         module or a data block. To make `{name}` a state, write \
                         `state {name} = [ … ];` with its options in the brackets, a module: \
                         `module {name} {{ … }}`, or a data block: `data {name} {{ … }}`."
                    ),
                }
            }
        };
        self.mistakes.add(pos, message);
        *ty = Type::Unknown;
    }

    fn found_as_other(&self, name: &str) -> Option<&'static str> {
        if self.methods.contains_key(name) {
            Some("a method")
        } else if self.top.contains_key(name) || self.scopes.iter().any(|s| s.contains_key(name)) {
            Some("a variable")
        } else {
            None
        }
    }

    /// `a.b` without brackets. When it starts with a state's name, it's one of the state's
    /// options (`GameState.ActiveGame.Combat`), and becomes an [`ExprKind::StateOption`].
    pub(super) fn field(&mut self, e: &mut Expr) -> (Type, bool) {
        // `Awake.Wary` where Cas can't tell the state: write it in full.
        let needs_state = super::bare::written_path(e).and_then(|p| self.option_needs_state(&p));
        if let Some(message) = needs_state {
            self.mistakes.add(e.pos, message);
            return (Type::Unknown, false);
        }
        let ExprKind::Field { of, name, name_pos } = &mut e.kind else {
            unreachable!("field() is only given fields");
        };
        let (name, name_pos) = (name.clone(), *name_pos);
        if let ExprKind::Library(lib) = of.kind {
            return self.library_value(e, lib, &name, name_pos);
        }
        if let Some((state, path)) = self.option_parts(of, &name) {
            if let Some(info) = self.states.get(&state) {
                let joined = path.join(".");
                if info.has(&joined) && is_group(&info.paths, &joined) && !self.group_ok {
                    let message = self.group_not_a_value(&state, &joined);
                    self.mistakes.add(e.pos, message);
                    return (Type::Unknown, false);
                }
                if info.has(&joined) {
                    e.kind = ExprKind::StateOption {
                        state: state.clone(),
                        path: joined,
                        bare: false,
                    };
                    return (Type::State(state.as_str().into()), false);
                }
                // `Pose.Run.speed`: the longest start that's an option, then a value attached
                // to it, read like any other value below.
                let option = (1..path.len())
                    .rev()
                    .find(|&k| info.has(&path[..k].join(".")));
                let attached =
                    option.is_some_and(|k| self.attached_with(&state, &path[k]).is_some());
                if !attached {
                    let message = self.no_such_option(&state, &path);
                    self.mistakes.add(name_pos, message);
                    return (Type::Unknown, false);
                }
            }
        }
        self.expr(of, None);
        if let Some(result) = self.module_field(e, &name, name_pos) {
            return result;
        }
        if let Some(result) = self.vector_part(e, &name, name_pos) {
            return result;
        }
        if let Some(result) = self.data_field(e, &name, name_pos) {
            return result;
        }
        if let Some(result) = self.attached_field(e, &name) {
            return result;
        }
        let ExprKind::Field { of, .. } = &mut e.kind else {
            unreachable!("still a field");
        };
        let message = if crate::words::TOOLS.contains(&name.as_str()) {
            format!("`{name}` is a tool, used with brackets: `.{name}()`.")
        } else if let Type::State(state) = &of.ty {
            let of_shown = shown(of);
            if name.starts_with(|c: char| c.is_ascii_lowercase()) {
                self.not_attached(state, &of_shown, &name)
            } else {
                format!(
                    "`{of_shown}` holds one of `{state}`'s options, and has no `.{name}` to read. \
                     To ask which option it holds, compare it: `{of_shown} == {state}.{name}`, or \
                     use `check {of_shown} {{ … }}`."
                )
            }
        } else if of.ty == Type::Unknown {
            return (Type::Unknown, false);
        } else if let Type::Method(_) = of.ty {
            format!(
                "`{}` is a method, which has no `.{name}` to read. To use what it gives back, \
                 call it: `{}( … )`.",
                shown(of),
                shown(of)
            )
        } else if let Type::BlueprintOf(k) = &of.ty {
            format!(
                "`{}` is a `{}`, which could be any type, like `int`, so it has no `.{name}` to \
                 read. To use a module's fields and methods on it, limit the type with the module \
                 every one is built on: `module {}({} like Goblin)`, or with an ability: `({} can \
                 Hittable)`.",
                shown(of),
                k.name,
                self.module.clone().unwrap_or_else(|| "Pool".to_string()),
                k.name,
                k.name
            )
        } else if let Type::Array(_) | Type::Grid(_) = of.ty {
            format!(
                "`{}` is {}, which has no `.{name}` to read. Its items are read with `[ ]`, like \
                 `{}[0]`, and its tools with brackets, like `{}.count()`.",
                shown(of),
                of.ty.plain(),
                shown(of),
                shown(of)
            )
        } else {
            format!(
                "`{}` is {}, which has no `.{name}` to read. Fields are read from modules, like \
                 `pet.{name}`, and parts from vectors, like `at.x`.",
                shown(of),
                of.ty.plain()
            )
        };
        self.mistakes.add(name_pos, message);
        (Type::Unknown, false)
    }

    /// The mistake for a group (an option with options inside it) used as a value.
    fn group_not_a_value(&self, state: &str, path: &str) -> String {
        let inner: Vec<String> = self.states[state]
            .inside(path)
            .iter()
            .map(|o| format!("{state}.{path}.{o}"))
            .collect();
        format!(
            "`{state}.{path}` has options inside it, so it's a group, never a value of its own: \
             something is always in one of the options inside it. Pick one of those: {}. To ask \
             whether a value is anywhere in the group, use `in`: `is now in {state}.{path}?`.",
            listed(&inner, "or")
        )
    }

    /// `a == b` or `a != b` where one side is a group written out: the mistake, suggesting
    /// `in`. Gives whether there was one.
    pub(super) fn group_compared(&mut self, sign: &str, left: &Expr, right: &Expr) -> bool {
        for (group, other) in [(right, left), (left, right)] {
            let ExprKind::Field { of, name, .. } = &group.kind else {
                continue;
            };
            let Some((state, path)) = self.option_parts(of, name) else {
                continue;
            };
            let joined = path.join(".");
            let Some(info) = self.states.get(&state) else {
                continue;
            };
            if !info.has(&joined) || !is_group(&info.paths, &joined) {
                continue;
            }
            let (g, o) = (format!("{state}.{joined}"), shown(other));
            let fix = if sign == "==" {
                format!("`{o} in {g}`")
            } else {
                format!("`not ({o} in {g})`")
            };
            self.mistakes.add(
                group.pos,
                format!(
                    "`{g}` has options inside it, so it's a group: nothing is ever exactly \
                     `{g}`, only one of the options inside it, and `{sign}` would always say \
                     {}. To ask whether `{o}` is anywhere in the group, write {fix}.",
                    if sign == "==" { "no" } else { "yes" }
                ),
            );
            return true;
        }
        false
    }

    /// When `of.name` starts with a state's name: the state, and the option's path after it.
    fn option_parts(&self, of: &Expr, name: &str) -> Option<(String, Vec<String>)> {
        match &of.kind {
            ExprKind::Name(state) if matches!(self.find(state), Found::State) => {
                Some((state.clone(), vec![name.to_string()]))
            }
            ExprKind::Field {
                of, name: inner, ..
            } => {
                let (state, mut path) = self.option_parts(of, inner)?;
                path.push(name.to_string());
                Some((state, path))
            }
            _ => None,
        }
    }

    /// The mistake for an option path a state doesn't have, naming the options it does.
    fn no_such_option(&self, state: &str, path: &[String]) -> String {
        let info = &self.states[state];
        // The longest start of the path that is an option.
        let mut outer = String::new();
        let mut wrong = path[0].clone();
        for (i, part) in path.iter().enumerate() {
            let next = if outer.is_empty() {
                part.clone()
            } else {
                format!("{outer}.{part}")
            };
            if !info.has(&next) {
                wrong = path[i].clone();
                break;
            }
            outer = next;
        }
        let place = if outer.is_empty() {
            state.to_string()
        } else {
            format!("{state}.{outer}")
        };
        let options = info.inside(&outer);
        if wrong.starts_with(|c: char| c.is_ascii_lowercase()) && !outer.is_empty() {
            return self.not_attached(state, &place, &wrong);
        }
        if options.is_empty() {
            return format!(
                "`{place}` has no options inside it, so `{place}.{wrong}` isn't one. Write \
                 `{place}`, or add `{wrong}` inside it: `{} [{wrong}]` in `state {state}`.",
                outer.rsplit('.').next().unwrap_or(&outer)
            );
        }
        if let Some(close) = options.iter().find(|o| o.eq_ignore_ascii_case(&wrong)) {
            return format!(
                "`{place}` has no option called `{wrong}`. Capitals matter in names: did you \
                 mean `{place}.{close}`?"
            );
        }
        let what = if outer.is_empty() {
            "Its options are"
        } else {
            "The options inside it are"
        };
        format!(
            "`{place}` has no option called `{wrong}`. {what} {}.",
            listed(&options, "and")
        )
    }

    /// An option's path as written in a `when` or a one-line check, looked up in `state`.
    /// Gives the path as one piece (`ActiveGame.Combat`), or `None` after a mistake.
    pub(super) fn path_in(
        &mut self,
        state: &str,
        path: &[String],
        pos: Pos,
        place: &str,
    ) -> Option<String> {
        if path.is_empty() {
            // A `when` that couldn't be read, already pointed out.
            return None;
        }
        let joined = path.join(".");
        let info = &self.states[state];
        if info.has(&joined) {
            return Some(joined);
        }
        let message = if path.len() > 1 && path[0] == state && info.has(&path[1..].join(".")) {
            format!(
                "Write the option without its state's name: `{}`. The {place} already knows \
                 it's {}.",
                path[1..].join("."),
                crate::ast::a(state)
            )
        } else if path.len() == 1 {
            let inner: Vec<&String> = info
                .paths
                .iter()
                .filter(|p| p.rsplit('.').next() == Some(&path[0]) && p.contains('.'))
                .collect();
            match inner.first() {
                Some(full) => format!(
                    "`{}` is inside another option, so it's written with its path from the \
                     state: `{full}`.",
                    path[0]
                ),
                None => self.no_such_option(state, path),
            }
        } else {
            self.no_such_option(state, path)
        };
        self.mistakes.add(pos, message);
        None
    }

    /// `check subject { when … }`: every option of the subject's state must be covered.
    pub(super) fn check_statement(&mut self, pos: Pos, subject: &mut Expr, whens: &mut [When]) {
        self.expr(subject, None);
        self.not_a_range(subject);
        if matches!(subject.ty, Type::Int | Type::Text | Type::Bool) {
            // A `check` on a value whose `when`s name things: worked out, or misspelt.
            let s = shown(subject);
            let Some((at, named)) = whens.first().map(|w| (w.path_pos, w.path.join("."))) else {
                self.mistakes.add(
                    pos,
                    format!(
                        "`check {s}` has no `when`: give it one for each value that does \
                         something, like `when 0 => …`, and an `or => …` last for the rest."
                    ),
                );
                return;
            };
            self.mistakes.add(
                at,
                format!(
                    "Each `when` in `check {s}` takes values written out (a number, text, `true` \
                     or `false`, or a range like `3..9`), with an `or => …` last for every \
                     other value, and `{named}` isn't one. To ask about a value worked out \
                     while running, ask questions: `check {{ when {s} == {named} => …; or => …; \
                     }}`."
                ),
            );
            for when in whens.iter_mut() {
                self.block(&mut when.body, &[]);
            }
            return;
        }
        let state = self.state_of(subject, "`check`", pos);
        if let Some(state) = state {
            let lists: Vec<Vec<(Vec<String>, Pos)>> = whens
                .iter()
                .map(|w| {
                    let mut list = vec![(w.path.clone(), w.path_pos)];
                    list.extend(w.also.iter().cloned());
                    list
                })
                .collect();
            if let Some(covers) = self.cover_all(&state, &lists, pos, "`check`") {
                for (when, covers) in whens.iter_mut().zip(covers) {
                    when.covers = covers;
                }
            }
        }
        for when in whens.iter_mut() {
            self.block(&mut when.body, &[]);
        }
    }

    /// The options named by each `when` (or each value of a one-line check), each list as
    /// written: every option of `state` must be covered, and none named twice. Gives what each
    /// covers, or `None` after a mistake.
    fn cover_all(
        &mut self,
        state: &str,
        lists: &[Vec<(Vec<String>, Pos)>],
        pos: Pos,
        place: &str,
    ) -> Option<Vec<Vec<String>>> {
        let check = place == "`check`";
        let mut paths: Vec<String> = Vec::new();
        let mut owner: Vec<usize> = Vec::new();
        let mut at: Vec<Pos> = Vec::new();
        let mut ok = true;
        for (i, list) in lists.iter().enumerate() {
            for (path, path_pos) in list {
                let Some(path) = self.path_in(state, path, *path_pos, place) else {
                    ok = false;
                    continue;
                };
                if let Some(k) = paths.iter().position(|p| *p == path) {
                    let message = if owner[k] == i {
                        format!("`{path}` is named twice here. Name each option once.")
                    } else if check {
                        format!(
                            "This `check` already has a `when` for `{path}` (line {}). Put their \
                             code together in one `when`.",
                            at[k].line
                        )
                    } else {
                        format!(
                            "This one-line check names `{path}` twice. Give each option one value."
                        )
                    };
                    self.mistakes.add(*path_pos, message);
                    ok = false;
                    continue;
                }
                if let Some(k) = (0..paths.len()).find(|&k| {
                    owner[k] == i && (within(&path, &paths[k]) || within(&paths[k], &path))
                }) {
                    let (outer, inner) = if within(&path, &paths[k]) {
                        (paths[k].clone(), path.clone())
                    } else {
                        (path.clone(), paths[k].clone())
                    };
                    self.mistakes.add(
                        *path_pos,
                        format!(
                            "`{inner}` is inside `{outer}`, which is named here already and \
                             covers it. Leave out `{inner}`."
                        ),
                    );
                    ok = false;
                    continue;
                }
                paths.push(path);
                owner.push(i);
                at.push(*path_pos);
            }
        }
        if !ok {
            return None;
        }
        let (covers, missing) = coverage(&self.states[state].paths, &paths);
        let mut out = vec![Vec::new(); lists.len()];
        for (k, list) in covers.into_iter().enumerate() {
            out[owner[k]].extend(list);
        }
        // A `when` for a group whose every inner option has its own never runs.
        for (i, covered) in out.iter().enumerate() {
            if !covered.is_empty() {
                continue;
            }
            let Some(k) = owner.iter().position(|&o| o == i) else {
                continue;
            };
            let what = if check { "`when`" } else { "value" };
            self.mistakes.add(
                at[k],
                format!(
                    "This {what} for `{}` never runs: every option inside it has a {what} of its \
                     own, more precise. Take it out, or take out one of theirs to let this one \
                     cover it.",
                    paths[k]
                ),
            );
        }
        if !missing.is_empty() {
            let message = if check {
                let adds: Vec<String> = missing
                    .iter()
                    .map(|m| format!("when {m} {{ … }}"))
                    .collect();
                format!(
                    "This `check` has no `when` for {} of `{state}`. Every option needs one: \
                     add {}.{}",
                    options_word(&missing),
                    listed(&adds, "and"),
                    self.inner_note(state, &missing)
                )
            } else {
                let adds: Vec<String> = missing.iter().map(|m| format!("| {m}: …")).collect();
                format!(
                    "This one-line check has no value for {} of `{state}`. Every option needs \
                     one: add {}.{}",
                    options_word(&missing),
                    listed(&adds, "and"),
                    self.inner_note(state, &missing).replace("`when`", "value")
                )
            };
            self.mistakes.add(pos, message);
        }
        Some(out)
    }

    /// A note for a missing option that has options inside it: its `when` covers them too.
    fn inner_note(&self, state: &str, missing: &[String]) -> String {
        let info = &self.states[state];
        if missing.iter().any(|m| !info.inside(m).is_empty()) {
            " An option's `when` also covers the options inside it that have no `when` of \
             their own."
                .to_string()
        } else {
            String::new()
        }
    }

    /// The state a `check` or one-line check goes through, or `None` (after a mistake when
    /// the subject isn't a state's option).
    fn state_of(&mut self, subject: &Expr, what: &str, pos: Pos) -> Option<String> {
        match &subject.ty {
            Type::State(state) => Some(state.to_string()),
            Type::Unknown => None,
            other => {
                let s = shown(subject);
                let fix = if what == "`check`" {
                    format!(
                        "For other values, ask questions: `is {s} == …? then {{ … }} or {{ … }}`."
                    )
                } else if matches!(subject.kind, ExprKind::Binary { .. }) {
                    "After a sign, a one-line check goes in brackets: \
                     `\"You feel \" + (mood is? Calm: \"fine\" | Angry: \"cross\")`."
                        .to_string()
                } else {
                    "For other values, pick with `either`: `either hp > 5? \"fine\" or \"hurt\"`."
                        .to_string()
                };
                self.mistakes.add(
                    pos,
                    format!(
                        "{what} goes through a state's options, but `{s}` is {}. {fix}",
                        other.plain()
                    ),
                );
                None
            }
        }
    }

    /// The one-line check: `mood is? Calm: "relaxed" | Angry: "furious"`.
    pub(super) fn pick(&mut self, e: &mut Expr, expect: Option<Type>) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::Pick { subject, branches } = &mut e.kind else {
            unreachable!("pick() is only given one-line checks");
        };
        self.expr(subject, None);
        self.not_a_range(subject);
        let state = self.state_of(subject, "A one-line check", pos);
        let mut ty = expect.clone();
        for b in branches.iter_mut() {
            self.expr(&mut b.value, ty.clone());
            self.not_a_range(&b.value);
            if ty.is_none() && b.value.ty != Type::Nothing {
                ty = Some(b.value.ty.clone());
            }
        }
        let maybe_nothing = branches.iter().any(|b| b.value.maybe_nothing);
        let together = self.branches_type(branches);
        if let Some(state) = state {
            self.pick_options(&state, branches, pos);
        }
        (together, maybe_nothing)
    }

    /// The type a one-line check's values have together, pointing out one that doesn't fit.
    fn branches_type(&mut self, branches: &mut [Branch]) -> Type {
        let mut together = Type::Nothing;
        for i in 0..branches.len() {
            match self.joined(&together, &branches[i].value.ty) {
                Some(ty) => together = ty,
                None => {
                    let first = branches
                        .iter()
                        .find(|b| {
                            self.joined(&b.value.ty, &together).is_some()
                                && b.value.ty != Type::Nothing
                        })
                        .map_or_else(|| branches[0].path.join("."), |b| b.path.join("."));
                    let b = &branches[i];
                    self.mistakes.add(
                        b.value.pos,
                        format!(
                            "A one-line check gives values of one type, but `{}` (for `{}`) is \
                             {} and the value for `{first}` is {}. Make them the same type.",
                            shown(&b.value),
                            b.path.join("."),
                            b.value.ty.plain(),
                            together.plain()
                        ),
                    );
                    return Type::Unknown;
                }
            }
        }
        if together == Type::BigInt {
            for b in branches.iter_mut() {
                if b.value.ty == Type::Int {
                    to_big(&mut b.value);
                }
            }
        }
        together
    }

    fn pick_options(&mut self, state: &str, branches: &mut [Branch], pos: Pos) {
        let lists: Vec<Vec<(Vec<String>, Pos)>> = branches
            .iter()
            .map(|b| {
                let mut list = vec![(b.path.clone(), b.pos)];
                list.extend(b.also.iter().cloned());
                list
            })
            .collect();
        if let Some(covers) = self.cover_all(state, &lists, pos, "one-line check") {
            for (b, covers) in branches.iter_mut().zip(covers) {
                b.covers = covers;
            }
        }
    }

    /// `value in option`: the option, or any option inside it.
    pub(super) fn inside(&mut self, value: &mut Expr, outer: &mut Expr) {
        let was = std::mem::replace(&mut self.group_ok, true);
        // `mood in Awake`: the option can be written without its state's name.
        self.expr(outer, super::bare::state_type(&value.ty));
        self.group_ok = was;
        match (&value.ty, &outer.ty) {
            (_, Type::Unknown) | (Type::Unknown, _) => {}
            (Type::State(a), Type::State(b)) if a == b => {}
            (Type::Nothing, _) | (_, Type::Nothing) => {
                self.mistakes.add(
                    value.pos,
                    "`in` asks whether an option is inside another, and `nothing` is no option \
                     at all. To ask about `nothing`, write `is x == nothing?`.",
                );
            }
            (Type::State(a), Type::State(b)) => {
                self.mistakes.add(
                    value.pos,
                    format!(
                        "`{}` is {} and `{}` is {}, so one can never be inside the \
                         other. Compare it with one of `{a}`'s options: `{} in {}`.",
                        shown(value),
                        crate::ast::a(a),
                        shown(outer),
                        crate::ast::a(b),
                        shown(value),
                        self.first_option(a)
                    ),
                );
            }
            (_, Type::State(b)) => {
                self.mistakes.add(
                    value.pos,
                    format!(
                        "`{}` is {}, so it can't be inside `{}`, one of `{b}`'s options. Ask \
                         about {} instead: `{b} now: {};` then `now in {}`.",
                        shown(value),
                        value.ty.plain(),
                        shown(outer),
                        crate::ast::a(b),
                        self.first_option(b),
                        shown(outer)
                    ),
                );
            }
            _ => {
                self.mistakes.add(
                    outer.pos,
                    match &outer.ty {
                        Type::Array(_) => format!(
                            "`in` asks about a range (`hp in 1..5`) or a state's option \
                             (`now in GameState.ActiveGame`). To ask whether an array holds a \
                             value, write `{}.has(value: {})`; for a key, `{}.has(key: {})`.",
                            shown(outer),
                            shown(value),
                            shown(outer),
                            shown(value)
                        ),
                        _ => format!(
                            "`in` asks about a range (`hp in 1..5`) or a state's option \
                             (`now in GameState.ActiveGame`), but `{}` is {}. {}",
                            shown(outer),
                            outer.ty.plain(),
                            match &value.ty {
                                Type::State(state) => format!(
                                    "To ask about an option, write `{} in {}`.",
                                    shown(value),
                                    self.first_option(state)
                                ),
                                _ => format!(
                                    "To ask whether they're the same, write `{} == {}`.",
                                    shown(value),
                                    shown(outer)
                                ),
                            }
                        ),
                    },
                );
            }
        }
    }

    /// What a `loop (… in over)` goes through: a range, a state's options, an array or a
    /// grid. Gives the type of each of its variables, and whether it might be `nothing`.
    pub(super) fn loop_over(&mut self, vars: &mut [LoopVar], over: &mut Expr) -> Vec<(Type, bool)> {
        let single = |checker: &mut Self, vars: &[LoopVar], example: &str| {
            if vars.len() > 1 {
                checker.mistakes.add(
                    vars[1].ty_pos,
                    format!("This loop has one variable: `{example}`."),
                );
            }
        };
        let name = vars[0].name.clone();
        let (ty, ty_pos) = (vars[0].ty.clone(), vars[0].ty_pos);
        let count = vars.len();
        let rest = |t: Type| {
            let mut out = vec![(t, false)];
            out.extend((1..count).map(|_| (Type::Unknown, false)));
            out
        };
        if matches!(over.kind, ExprKind::Range { .. }) {
            single(self, vars, &format!("loop (int {name} in {})", shown(over)));
            self.range(over);
            if !matches!(ty, Type::Int | Type::Unknown) {
                self.mistakes.add(
                    ty_pos,
                    format!(
                        "A range counts with whole numbers, so its counter is an `int`: \
                         `loop (int {name} in …)`."
                    ),
                );
            }
            return rest(Type::Int);
        }
        if let ExprKind::Name(state) = &over.kind {
            if matches!(self.find(state), Found::State) {
                let state_ty = Type::State(state.as_str().into());
                over.ty = state_ty.clone();
                single(self, vars, &format!("loop ({state} {name} in {state})"));
                if !matches!(ty, Type::Unknown) && ty != state_ty {
                    self.mistakes.add(
                        ty_pos,
                        format!(
                            "The loop goes through `{state}`'s options, so its variable is a \
                             `{state}`: `loop ({state} {name} in {state})`."
                        ),
                    );
                }
                return rest(state_ty);
            }
        }
        self.expr(over, None);
        if let Some(types) = self.loop_items(vars, over) {
            return types;
        }
        let s = shown(over);
        let message = match &over.ty {
            Type::Unknown => None,
            Type::State(state) => Some(format!(
                "A loop goes through all of a state's options, so `in` is followed by the \
                 state's name: `loop ({state} {name} in {state})`."
            )),
            _ => Some(format!(
                "A loop with `in` goes through a range (`loop (int i in 0..9)`), a state's \
                 options (`loop (Mood m in Mood)`), an array (`loop (int s in scores)`) or a \
                 grid, but `{s}` is {}.",
                over.ty.plain()
            )),
        };
        if let Some(message) = message {
            self.mistakes.add(over.pos, message);
        }
        rest(Type::Unknown)
    }
}

/// The missing options in words: "`Busy`", "`Busy` or `Angry`".
fn options_word(missing: &[String]) -> String {
    listed(missing, "or")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_most_precise_when_wins() {
        let all = paths(&[
            "MainMenu",
            "Game",
            "Game.Explore",
            "Game.Fight",
            "Game.Fight.Boss",
        ]);
        let whens = paths(&["Game", "Game.Fight", "MainMenu"]);
        let (covers, missing) = coverage(&all, &whens);
        // Groups (`Game`, `Game.Fight`) are never values, so only the options inside them are
        // covered.
        assert_eq!(covers[0], paths(&["Game.Explore"]));
        assert_eq!(covers[1], paths(&["Game.Fight.Boss"]));
        assert_eq!(covers[2], paths(&["MainMenu"]));
        assert!(missing.is_empty());
    }

    #[test]
    fn only_the_outermost_missing_option_is_named() {
        let all = paths(&["A", "B", "B.C", "B.D"]);
        let (_, missing) = coverage(&all, &paths(&["A"]));
        assert_eq!(missing, paths(&["B"]));
        let (_, missing) = coverage(&all, &paths(&["A", "B.C"]));
        assert_eq!(missing, paths(&["B.D"]));
        let (_, missing) = coverage(&all, &paths(&["A", "B.C", "B.D"]));
        assert!(missing.is_empty());
    }

    #[test]
    fn a_name_that_starts_like_another_is_not_inside_it() {
        assert!(within("Game.Fight", "Game"));
        assert!(!within("GameOver", "Game"));
        assert!(within("Game", "Game"));
    }
}
