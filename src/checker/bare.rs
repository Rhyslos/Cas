//! A state's option written without the state's name (decision 192): where Cas knows a place
//! holds a `Mood`, `Busy` there is `Mood.Busy`, and `Awake.Wary` is `Mood.Awake.Wary`.

use super::regiven::closest;
use super::states::{is_group, listed};
use super::{Checker, Found};
use crate::ast::{Expr, ExprKind, Type};

impl Checker<'_> {
    /// `e` written where a value of `state` goes. When it's one of `state`'s options without
    /// the state's name (or meant as one), gives its type, having made it an option or pointed
    /// out the mistake; `None` when it's read as any other value.
    pub(super) fn bare_option(&mut self, e: &mut Expr, state: &str) -> Option<(Type, bool)> {
        let mut path = written_path(e)?;
        let found = self.find(&path[0]);
        if matches!(found, Found::State) {
            // `Mood.Busy` in full, or a state's name on its own: read as usual.
            return None;
        }
        // A name changed when files were joined is still the option written in its file.
        if let Some(word) = self.word_written(e) {
            path[0] = word;
        }
        let joined = path.join(".");
        let is_option = self.states.get(state)?.has(&joined);
        if !is_option && !matches!(found, Found::Unknown) {
            // `pet.mood`, `other`: a name in reach that isn't an option, read as usual.
            return None;
        }
        let ty = Type::State(state.into());
        // What a name in reach would be: `None` when there's none, otherwise whether it fits.
        let in_reach = match &found {
            Found::Unknown => None,
            Found::Var(v) | Found::TooEarly(v) if path.len() == 1 => {
                if v.ty == Type::Unknown {
                    return None;
                }
                Some((
                    v.ty == ty,
                    format!("the variable `{}` (line {})", path[0], v.pos.line),
                ))
            }
            Found::Field(f) if path.len() == 1 => {
                if f.ty == Type::Unknown {
                    return None;
                }
                Some((
                    f.ty == ty,
                    format!("the field `{}` (line {})", path[0], f.pos.line),
                ))
            }
            // A method, module or data block on its own is never a state's option.
            _ if path.len() == 1 => Some((false, String::new())),
            _ => {
                // `Awake.Wary` where `Awake` is in reach: read it as usual, to see whether
                // that fits, then let go of what reading it found.
                let before = self.mistakes.count();
                let mut trial = e.clone();
                self.expr(&mut trial, None);
                self.mistakes.keep_first(before);
                Some((
                    trial.ty == ty,
                    format!("`{joined}` read from `{}`", path[0]),
                ))
            }
        };
        if !is_option {
            if !self.looks_like_option(state, &path) {
                return None;
            }
            let message = self.no_bare_option(state, &path);
            self.mistakes.add(e.pos, message);
            return Some((Type::Unknown, false));
        }
        let full = format!("{state}.{joined}");
        if let Some((true, what)) = in_reach {
            self.mistakes.add(
                e.pos,
                format!(
                    "`{joined}` could mean {what} or `{full}`, one of `{state}`'s options, and \
                     both fit here. Write the option in full, `{full}`, or give `{}` another \
                     name.",
                    path[0]
                ),
            );
            return Some((ty, false));
        }
        let paths = &self.states[state].paths;
        if is_group(paths, &joined) && !self.group_ok {
            let inner: Vec<String> = paths
                .iter()
                .filter(|p| p.rsplit_once('.').is_some_and(|(outer, _)| outer == joined))
                .cloned()
                .collect();
            self.mistakes.add(
                e.pos,
                format!(
                    "`{joined}` has options inside it, so it's a group, never a value of its \
                     own: something is always in one of the options inside it. Pick one of \
                     those: {}. To ask whether a value is anywhere in the group, use `in`: \
                     `is now in {joined}?`.",
                    listed(&inner, "or")
                ),
            );
            return Some((Type::Unknown, false));
        }
        e.kind = ExprKind::StateOption {
            state: state.to_string(),
            path: joined,
            bare: true,
        };
        Some((ty, false))
    }

    /// Whether `path`, not one of `state`'s options, was most likely meant as one: it starts
    /// with a capital, as options are written, or is close to one of the options' names.
    fn looks_like_option(&self, state: &str, path: &[String]) -> bool {
        let last = &path[path.len() - 1];
        let names: Vec<String> = self.states[state]
            .paths
            .iter()
            .map(|p| p.rsplit('.').next().unwrap_or(p).to_string())
            .collect();
        path[0].starts_with(|c: char| c.is_uppercase()) || closest(last, &names).is_some()
    }

    /// The mistake for an option `state` doesn't have, written without the state's name.
    fn no_bare_option(&self, state: &str, path: &[String]) -> String {
        let info = &self.states[state];
        // The longest start of the path that is an option, and what's inside it.
        let mut outer = String::new();
        let mut wrong = &path[0];
        for part in path {
            let next = if outer.is_empty() {
                part.clone()
            } else {
                format!("{outer}.{part}")
            };
            if !info.has(&next) {
                wrong = part;
                break;
            }
            outer = next;
        }
        // `Wary` for `Awake.Wary`: the option is there, inside another.
        let tail = format!(".{}", path.join("."));
        if let Some(deeper) = info.paths.iter().find(|p| p.ends_with(&tail)) {
            return format!(
                "`{}` is inside `{}`, so it's written with the options it's inside: `{deeper}` \
                 (or `{state}.{deeper}` in full).",
                path.join("."),
                &deeper[..deeper.len() - tail.len()]
            );
        }
        let place = if outer.is_empty() {
            format!("`{state}`")
        } else {
            format!("`{outer}` (in `{state}`)")
        };
        let options: Vec<String> = info
            .paths
            .iter()
            .filter(|p| match p.rsplit_once('.') {
                Some((o, _)) => o == outer,
                None => outer.is_empty(),
            })
            .map(|p| p.rsplit('.').next().unwrap_or(p).to_string())
            .collect();
        if options.is_empty() {
            return format!(
                "{place} has no options inside it, so `{}` isn't one. Write `{outer}`.",
                path.join(".")
            );
        }
        let written = |o: &str| {
            if outer.is_empty() {
                o.to_string()
            } else {
                format!("{outer}.{o}")
            }
        };
        let shown: Vec<String> = options.iter().map(|o| written(o)).collect();
        let what = if outer.is_empty() {
            "Its options are"
        } else {
            "The options inside it are"
        };
        // `Idle` where a `Mood` goes: it's another state's.
        let elsewhere: Vec<String> = self
            .options_named(path)
            .into_iter()
            .filter(|full| full.split('.').next() != Some(state))
            .collect();
        if let Some(other) = elsewhere.first() {
            return format!(
                "`{}` isn't one of `{state}`'s options: it's `{other}`, which can't go where a \
                 `{state}` goes. {what} {}.",
                path.join("."),
                listed(&shown, "and")
            );
        }
        match closest(wrong, &options) {
            Some(close) => format!(
                "{place} has no option called `{wrong}`: did you mean `{}`? {what} {}.",
                written(close),
                listed(&shown, "and")
            ),
            None => format!(
                "{place} has no option called `{wrong}`. {what} {}.",
                listed(&shown, "and")
            ),
        }
    }

    /// For a name (or `Awake.Wary`) Cas doesn't know, written where it can't tell which
    /// state is meant: the mistake when it's one of a state's options, naming it in full.
    pub(super) fn option_needs_state(&self, path: &[String]) -> Option<String> {
        if !matches!(self.find(&path[0]), Found::Unknown) {
            return None;
        }
        let full = self.options_named(path);
        let written = path.join(".");
        match full.as_slice() {
            [] => None,
            [one] => Some(format!(
                "`{written}` is one of `{}`'s options, but nothing here says which state it's \
                 from, so write the state's name in front: `{one}`. Without it, an option works \
                 only where Cas knows the state, like `{} now: {written};`.",
                state_of(one),
                state_of(one)
            )),
            many => Some(format!(
                "`{written}` is an option of more than one state, and nothing here says which: \
                 write the state's name in front, {}.",
                listed(many, "or")
            )),
        }
    }

    /// Whether `e`, before it's checked, is one of the options of `ty`'s state written
    /// without the state's name (`Busy` where a `Mood` goes), as a default value may be.
    pub(super) fn bare_option_of(&self, ty: &Type, e: &Expr) -> bool {
        let (Type::State(state), Some(path)) = (ty, written_path(e)) else {
            return false;
        };
        self.states
            .get(&**state)
            .is_some_and(|info| info.has(&path.join(".")))
    }

    /// `state: Asleep;` straight in a module, where the state isn't known yet: the option in full
    /// (the first state's, if several have it), when it's one of a state's options.
    pub(super) fn bare_in_has(&self, e: &Expr) -> Option<String> {
        let path = written_path(e)?;
        if !matches!(self.find(&path[0]), Found::Unknown) {
            return None;
        }
        self.options_named(&path).into_iter().next()
    }

    /// Every option `path` could be the end of, in full (`Mood.Awake.Wary`), states in the
    /// order written.
    pub(super) fn options_named(&self, path: &[String]) -> Vec<String> {
        let joined = path.join(".");
        let tail = format!(".{joined}");
        let mut states: Vec<(&String, _)> = self.states.iter().collect();
        states.sort_by_key(|(_, info)| info.pos);
        states
            .into_iter()
            .flat_map(|(state, info)| {
                info.paths
                    .iter()
                    .filter(|p| **p == joined || p.ends_with(&tail))
                    .map(move |p| format!("{state}.{p}"))
            })
            .collect()
    }

    /// `mood == Awake`, where `Awake` is a group of `mood`'s state written without the
    /// state's name: the mistake, suggesting `in`. Gives whether there was one.
    pub(super) fn bare_group_compared(&mut self, sign: &str, group: &Expr, other: &Expr) -> bool {
        let Type::State(state) = &other.ty else {
            return false;
        };
        if !self.may_be_bare(group) {
            return false;
        }
        let Some(path) = written_path(group) else {
            return false;
        };
        let joined = path.join(".");
        let Some(info) = self.states.get(&**state) else {
            return false;
        };
        if !info.has(&joined) || !is_group(&info.paths, &joined) {
            return false;
        }
        let o = crate::ast::shown(other);
        let fix = if sign == "==" {
            format!("`{o} in {joined}`")
        } else {
            format!("`not ({o} in {joined})`")
        };
        self.mistakes.add(
            group.pos,
            format!(
                "`{joined}` has options inside it, so it's a group: nothing is ever exactly \
                 `{joined}`, only one of the options inside it, and `{sign}` would always say \
                 {}. To ask whether `{o}` is anywhere in the group, write {fix}.",
                if sign == "==" { "no" } else { "yes" }
            ),
        );
        true
    }

    /// Whether `e` could be an option written without its state's name: a name, or names
    /// joined by `.`, the first of which is nothing in reach.
    pub(super) fn may_be_bare(&self, e: &Expr) -> bool {
        written_path(e).is_some_and(|path| matches!(self.find(&path[0]), Found::Unknown))
    }

    /// The first word of `e` as written in its file, when the files' joining gave it another
    /// name inside.
    fn word_written(&self, e: &Expr) -> Option<String> {
        let source = self.sources.get(e.pos.file)?;
        let line = source.lines().nth(e.pos.line.checked_sub(1)?)?;
        let word: String = line
            .chars()
            .skip(e.pos.column.checked_sub(1)?)
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let path = written_path(e)?;
        (!word.is_empty() && word != path[0] && path[0].starts_with(&word)).then_some(word)
    }
}

/// `Busy` or `Awake.Wary` as written: a name, or names joined by `.`.
pub(super) fn written_path(e: &Expr) -> Option<Vec<String>> {
    match &e.kind {
        ExprKind::Name(name) if name != "base" => Some(vec![name.clone()]),
        ExprKind::Field { of, name, .. } => {
            let mut path = written_path(of)?;
            path.push(name.clone());
            Some(path)
        }
        _ => None,
    }
}

/// The state's name in an option written in full: `Mood` in `Mood.Awake.Wary`.
fn state_of(full: &str) -> &str {
    full.split('.').next().unwrap_or(full)
}

/// The state a value of type `ty` holds an option of, as a type: for the other side of `==`
/// or `in`, where an option can be written without its state's name.
pub(super) fn state_type(ty: &Type) -> Option<Type> {
    matches!(ty, Type::State(_)).then(|| ty.clone())
}
