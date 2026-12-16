//! Abilities: `ability Hittable { method hit(int damage); }`, the `can Hittable` after a
//! module's name, and whether a module can do what its abilities promise.
//!
//! An ability is kept with the modules (in `Checker::modules`, marked `ability`), so its name
//! works as a type wherever a module's does, and its methods are found the way a module's are.
//! Its methods include those of the abilities it builds on. A module that can an ability fits
//! wherever that ability is asked for ([`Checker::fits_module`]).

use std::collections::HashMap;

use super::modules::{lower_first, same_head, ModuleInfo};
use super::{Checker, Signature};
use crate::ast::{AbilityDef, Statement};
use crate::mistake::Pos;

impl Checker<'_> {
    /// Every ability's name, kept with the modules, before anything else is checked.
    pub(super) fn gather_ability_names(&mut self, statements: &[Statement]) {
        for statement in statements {
            let Statement::Ability(d) = statement else {
                continue;
            };
            if self.already_named(&d.name, d.name_pos, "an ability") {
                continue;
            }
            self.modules.insert(
                d.name.clone(),
                ModuleInfo {
                    pos: d.name_pos,
                    assembly: false,
                    like: None,
                    fields: Vec::new(),
                    methods: HashMap::new(),
                    events: HashMap::new(),
                    state_changers: Vec::new(),
                    made: None,
                    by_name: Vec::new(),
                    single: false,
                    has_init: false,
                    ability: true,
                    can: Vec::new(),
                    takes: Vec::new(),
                    filled: None,
                },
            );
        }
    }

    /// Whether `name` is a module (or an assembly), not an ability.
    pub(super) fn is_module(&self, name: &str) -> bool {
        self.modules.get(name).is_some_and(|m| !m.ability)
    }

    /// Whether `name` is the ability written at `pos`: not a second one of the same name.
    fn is_ability_written_at(&self, name: &str, pos: Pos) -> bool {
        self.modules
            .get(name)
            .is_some_and(|m| m.ability && m.pos == pos)
    }

    /// Whether `name` is an ability.
    pub(super) fn is_ability(&self, name: &str) -> bool {
        self.modules.get(name).is_some_and(|m| m.ability)
    }

    /// Each ability's methods (with those of the abilities it builds on), and the abilities
    /// each module names after `can`. Run once every module's own methods are known.
    pub(super) fn gather_abilities(&mut self, statements: &mut [Statement]) {
        // Each ability's own methods first.
        for statement in statements.iter_mut() {
            let Statement::Ability(d) = statement else {
                continue;
            };
            if !self.is_ability_written_at(&d.name, d.name_pos) {
                continue;
            }
            let methods = self.ability_methods(d);
            let can = self.can_list(&d.name, &d.can, true);
            let info = self.modules.get_mut(&d.name).unwrap();
            info.methods = methods;
            info.can = can;
        }
        // An ability can't build on itself, however far round.
        let names: Vec<(String, Vec<(String, Pos)>)> = statements
            .iter()
            .filter_map(|s| match s {
                Statement::Ability(d) if self.is_ability_written_at(&d.name, d.name_pos) => {
                    Some((d.name.clone(), d.can.clone()))
                }
                _ => None,
            })
            .collect();
        for (name, written) in &names {
            let mut path = vec![name.clone()];
            if self.ability_loop(name, name, &mut path) {
                let at = written
                    .iter()
                    .find(|(n, _)| self.ability_reaches(n, name))
                    .map_or(self.modules[name].pos, |(_, p)| *p);
                self.mistakes.add(
                    at,
                    format!(
                        "`{name}` is built on itself: {}. An ability can't be built on itself; \
                         take out one of these `can`s.",
                        path.join(" can ")
                    ),
                );
                self.modules.get_mut(name).unwrap().can.clear();
            }
        }
        // Then the methods each gets from the abilities it builds on, in the order written.
        for (name, _) in &names {
            let mut all = self.modules[name].methods.clone();
            for parent in self.abilities_of(name) {
                if parent == *name {
                    continue;
                }
                let theirs: Vec<(String, Signature)> = self.modules[&parent]
                    .methods
                    .iter()
                    .map(|(n, s)| (n.clone(), s.clone()))
                    .collect();
                for (method, sig) in theirs {
                    match all.get(&method) {
                        Some(mine) if !same_head(mine, &sig) => {
                            let at = if mine.pos.file == sig.pos.file
                                && self.modules[name].methods.contains_key(&method)
                            {
                                mine.pos
                            } else {
                                self.modules[name].pos
                            };
                            self.mistakes.add(
                                at,
                                format!(
                                    "`{name}` gets `{method}` from `{parent}` too, where its head \
                                     is `{}` (line {}). A method means one thing, so write the \
                                     same head in both, or give one another name.",
                                    super::modules::head(&method, &sig),
                                    sig.pos.line
                                ),
                            );
                        }
                        Some(_) => {}
                        None => {
                            all.insert(method, sig);
                        }
                    }
                }
            }
            self.modules.get_mut(name).unwrap().methods = all;
        }
        // The abilities each module names.
        for statement in statements.iter() {
            let Statement::Module(d) = statement else {
                continue;
            };
            if !self.is_module(&d.name) {
                continue;
            }
            let can = self.can_list(&d.name, &d.can, false);
            self.modules.get_mut(&d.name).unwrap().can = can;
        }
    }

    /// An ability's own methods' heads.
    fn ability_methods(&mut self, d: &mut AbilityDef) -> HashMap<String, Signature> {
        let mut methods: HashMap<String, Signature> = HashMap::new();
        for m in &mut d.methods {
            self.head_types(&mut m.gives, &mut m.params);
            if let Some(first) = methods.get(&m.name) {
                self.mistakes.add(
                    m.name_pos,
                    format!(
                        "`{}` already has a method called `{}` (line {}). Give this one another \
                         name, or take it out.",
                        d.name, m.name, first.pos.line
                    ),
                );
                continue;
            }
            if self.is_host_field(&m.name) || super::kept::is_kept(&m.name) {
                self.mistakes.add(
                    m.name_pos,
                    format!(
                        "`{}` is a name Cas gives modules a field of, so a method can't have it. \
                         Give this one another name.",
                        m.name
                    ),
                );
                continue;
            }
            self.defaults(&mut m.params);
            methods.insert(m.name.clone(), super::modules::signature_of(m));
        }
        methods
    }

    /// The abilities named after `can` by `owner`, checked: each must be an ability, named
    /// once. `ability` says whether `owner` is an ability itself.
    fn can_list(&mut self, owner: &str, written: &[(String, Pos)], ability: bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let kind = if ability {
            "an ability"
        } else if self.modules.get(owner).is_some_and(|m| m.assembly) {
            "an assembly"
        } else {
            "a module"
        };
        let word = kind.trim_start_matches("an ").trim_start_matches("a ");
        for (name, at) in written {
            let message = if out.contains(name) {
                Some(format!(
                    "`{name}` is named twice after `can`: once is enough. Take this one out."
                ))
            } else if self.is_ability(name) {
                None
            } else if self.modules.contains_key(name.as_str()) {
                let fix = if ability {
                    format!(
                        "An ability builds only on other abilities; to have `{name}`'s methods, \
                         list them in `{owner}` instead."
                    )
                } else {
                    format!("To build on it, write `like`: `{word} {owner} like {name} {{ … }}`.")
                };
                Some(format!(
                    "`{name}` is a module, and `can` names abilities: lists of methods \
                     {kind} promises to have. {fix}"
                ))
            } else if self.data.contains_key(name.as_str()) {
                Some(format!(
                    "`{name}` is a data block, and `can` names abilities: lists of methods \
                     {kind} promises to have. Name an ability: \
                     `ability Hittable {{ method hit(int damage); }}`."
                ))
            } else if self.states.contains_key(name.as_str()) {
                Some(format!(
                    "`{name}` is a state, and `can` names abilities: lists of methods {kind} \
                     promises to have. To give a module a state of its own, write \
                     `state: {}.…;` straight in the module.",
                    name
                ))
            } else {
                let close = self
                    .modules
                    .iter()
                    .filter(|(_, m)| m.ability)
                    .map(|(n, _)| n)
                    .find(|n| n.eq_ignore_ascii_case(name));
                Some(match close {
                    Some(close) => format!(
                        "Cas doesn't know an ability called `{name}`. Capitals matter in names: \
                         did you mean `{close}`?"
                    ),
                    None => format!(
                        "Cas doesn't know an ability called `{name}`. Make it, listing the \
                         methods it needs: `ability {name} {{ method hit(int damage); }}`."
                    ),
                })
            };
            match message {
                Some(message) => self.mistakes.add(*at, message),
                None => out.push(name.clone()),
            }
        }
        out
    }

    /// Whether going through `can` from `at` comes back to `target`, filling in `path`.
    fn ability_loop(&self, at: &str, target: &str, path: &mut Vec<String>) -> bool {
        let next = self
            .modules
            .get(at)
            .map(|m| m.can.clone())
            .unwrap_or_default();
        for n in next {
            if n == target {
                path.push(n);
                return true;
            }
            if path.contains(&n) {
                continue;
            }
            path.push(n.clone());
            if self.ability_loop(&n, target, path) {
                return true;
            }
            path.pop();
        }
        false
    }

    /// Whether `from` is `target` or builds on it through `can`, however far.
    fn ability_reaches(&self, from: &str, target: &str) -> bool {
        self.abilities_of(from).iter().any(|a| a == target)
    }

    /// Every ability something has: for an ability, itself and every ability it builds on;
    /// for a module, every ability it or a module it's built on names, with what those build
    /// on. Nearest first, each once.
    pub(super) fn abilities_of(&self, name: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut todo: Vec<String> = if self.is_ability(name) {
            vec![name.to_string()]
        } else {
            self.chain(name)
                .iter()
                .flat_map(|m| {
                    self.modules
                        .get(m)
                        .map(|i| i.can.clone())
                        .unwrap_or_default()
                })
                .collect()
        };
        todo.reverse();
        while let Some(a) = todo.pop() {
            if out.contains(&a) {
                continue;
            }
            if let Some(info) = self.modules.get(&a) {
                for parent in info.can.iter().rev() {
                    todo.push(parent.clone());
                }
            }
            out.push(a);
        }
        out
    }

    /// Whether a value of module (or ability) `has` fits where `want` is asked for: it's
    /// `want`, built on it, or has it as an ability.
    pub(super) fn fits_module(&self, has: &str, want: &str) -> bool {
        if self.is_like(has, want) {
            return true;
        }
        self.is_ability(want) && self.abilities_of(has).iter().any(|a| a == want)
    }

    /// For `thing.name`, where `thing` is a variable asked `is thing can Hittable?` around
    /// here and its own type has no `name`: the ability whose method `name` is.
    pub(super) fn also_can_owner(&self, of: &crate::ast::Expr, name: &str) -> Option<String> {
        let var = super::own::narrowed_name(of)?;
        self.also_can
            .iter()
            .rev()
            .filter(|(n, _)| n == var)
            .find(|(_, a)| self.method_of(a, name).is_some())
            .map(|(_, a)| a.clone())
    }

    /// Whether `e` is a variable asked `is e can …?` around here, for an ability that fits
    /// where `want` is asked for.
    pub(super) fn also_fits(&self, e: &crate::ast::Expr, want: &str) -> bool {
        let Some(var) = super::own::narrowed_name(e) else {
            return false;
        };
        self.also_can
            .iter()
            .any(|(n, a)| n == var && self.fits_module(a, want))
    }

    /// Whether some module that is `module`, or built on it, has the ability `ability`.
    pub(super) fn some_can(&self, module: &str, ability: &str) -> bool {
        self.modules
            .iter()
            .filter(|(_, m)| !m.ability)
            .any(|(n, _)| self.is_like(n, module) && self.fits_module(n, ability))
    }

    /// A module that has `ability`, for examples in mistakes: the first written.
    pub(super) fn module_that_can(&self, ability: &str) -> Option<String> {
        let mut found: Vec<(&String, Pos)> = self
            .modules
            .iter()
            .filter(|(n, m)| !m.ability && self.fits_module(n, ability))
            .map(|(n, m)| (n, m.pos))
            .collect();
        found.sort_by_key(|(_, p)| *p);
        found.first().map(|(n, _)| n.to_string())
    }

    /// Once every module's methods are known: each module that names an ability has every
    /// method it lists, with the same head, written itself or got through `like`.
    pub(super) fn check_abilities_kept(&mut self, statements: &[Statement]) {
        for statement in statements {
            let Statement::Module(d) = statement else {
                continue;
            };
            if !self.is_module(&d.name) {
                continue;
            }
            let kind = if d.assembly { "assembly" } else { "module" };
            let mut found: Vec<(Pos, String)> = Vec::new();
            for (ability, at) in &d.can {
                if !self.modules[&d.name].can.contains(ability) {
                    continue;
                }
                let mut wanted: Vec<(String, Signature)> = self.modules[ability]
                    .methods
                    .iter()
                    .map(|(n, s)| (n.clone(), s.clone()))
                    .collect();
                wanted.sort_by_key(|(_, s)| s.pos);
                let mut missing: Vec<String> = Vec::new();
                for (method, theirs) in wanted {
                    let wanted_head = super::modules::head(&method, &theirs);
                    let Some(mine) = self.method_of(&d.name, &method) else {
                        if let Some(f) = self.field_of(&d.name, &method) {
                            found.push((
                                f.pos,
                                format!(
                                    "`{}` can `{ability}`, which needs a method called \
                                     `{method}`, and `{method}` here is a field. Give the field \
                                     another name, and write the method: \
                                     `{wanted_head} {{ … }}`.",
                                    d.name
                                ),
                            ));
                        } else {
                            missing.push(wanted_head);
                        }
                        continue;
                    };
                    let owner = self.method_owner(&d.name, &method).unwrap_or_default();
                    let here = if owner == d.name { mine.pos } else { *at };
                    let from = if owner == d.name {
                        String::new()
                    } else {
                        format!(" (got from `{owner}`)")
                    };
                    let message = if mine.is_static {
                        Some(format!(
                            "`{method}`{from} is static: it belongs to `{owner}`, not to each \
                             one, so it can't be `{ability}`'s `{method}`. Write one that works \
                             on each one: `{wanted_head} {{ … }}`."
                        ))
                    } else if mine.private {
                        Some(format!(
                            "`{method}`{from} is private, and `{ability}`'s methods are there \
                             for anyone to call. Take `private` out: `{wanted_head} {{ … }}`."
                        ))
                    } else if !same_head(&mine, &theirs) {
                        Some(format!(
                            "`{}` can `{ability}`, so its `{method}`{from} has the same head as \
                             in `{ability}` (line {}): the same values, with the same names, \
                             types and defaults, and gives back the same type. Write it as \
                             `{wanted_head}`.",
                            d.name, theirs.pos.line
                        ))
                    } else {
                        None
                    };
                    if let Some(message) = message {
                        found.push((here, message));
                    }
                }
                if !missing.is_empty() {
                    let (needs, them) = if missing.len() == 1 {
                        ("this method, which it doesn't have yet", "it")
                    } else {
                        ("these methods, which it doesn't have yet", "them")
                    };
                    let quoted: Vec<String> = missing.iter().map(|m| format!("`{m}`")).collect();
                    let list = match quoted.as_slice() {
                        [one] => one.clone(),
                        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
                        [] => String::new(),
                    };
                    found.push((
                        *at,
                        format!(
                            "`{}` can `{ability}`, so it needs {needs}: {list}. Add {them} to \
                             `{kind} {}`, with {}: `{} {{ … }}`.",
                            d.name,
                            d.name,
                            if missing.len() == 1 {
                                "its insides"
                            } else {
                                "their insides"
                            },
                            missing[0]
                        ),
                    ));
                }
            }
            found.sort_by_key(|(p, _)| *p);
            for (pos, message) in found {
                self.mistakes.add(pos, message);
            }
        }
    }

    /// An ability where it's checked with the statements: only at the top of a file.
    pub(super) fn ability_statement(&mut self, d: &mut AbilityDef) {
        if !self.scopes.is_empty() || self.method.is_some() {
            self.mistakes.add(
                d.pos,
                format!(
                    "An ability is written at the top of the file, not inside a block or \
                     method: move `ability {} {{ … }}` out to the top.",
                    d.name
                ),
            );
        }
    }

    /// The mistake for using something through an ability that it doesn't list: a field, or
    /// a method another of its modules has.
    pub(super) fn not_in_ability(&self, ability: &str, of: &str, name: &str, call: bool) -> String {
        let mut methods: Vec<(&String, &Signature)> = self
            .modules
            .get(ability)
            .map(|m| m.methods.iter().collect())
            .unwrap_or_default();
        methods.sort_by_key(|(_, s)| s.pos);
        let listed: Vec<String> = methods.iter().map(|(n, _)| format!("`{n}`")).collect();
        let listed = match listed.as_slice() {
            [] => "it lists no methods yet".to_string(),
            [one] => format!("it lists only {one}"),
            [rest @ .., last] => format!("it lists {} and {last}", rest.join(", ")),
        };
        let close = methods
            .iter()
            .map(|(n, _)| n)
            .find(|n| n.eq_ignore_ascii_case(name) && **n != name);
        if let Some(close) = close {
            return format!(
                "`{ability}` has no method called `{name}`. Capitals matter in names: did you \
                 mean `{close}`?"
            );
        }
        let start = format!(
            "`{of}` is a `{ability}`, an ability, so only its methods can be used through it, \
             and {listed}."
        );
        // Asking what it really is helps only when a module that can do the ability has
        // `name` for anyone to use: not private to it, nor static (used by the module's name).
        let found = self.reached_through(ability, name, call);
        if let Some(module) = found
            .iter()
            .find(|r| !r.is_static && (!r.private || self.inside_module(&r.owner)))
        {
            let module = &module.module;
            let used = if call {
                format!("{of}.{name}({});", self.call_values(module, name))
            } else {
                format!("print({of}.{name});")
            };
            return format!(
                "{start} To use `{name}`, ask what it really is first: \
                 `is {of} like {module}? then {{ {used} }}`, or add `{name}` to \
                 `ability {ability}`."
            );
        }
        if let Some(r) = found.iter().find(|r| r.private) {
            let owner = &r.owner;
            return format!(
                "{start} `{name}` is private to {owner}, so it can't be used from here, even \
                 after asking what `{of}` is. Add a method to {owner} that does what you need."
            );
        }
        if let Some(r) = found.first() {
            let owner = &r.owner;
            let written = if call {
                format!("{owner}.{name}({});", self.call_values(owner, name))
            } else {
                format!("print({owner}.{name});")
            };
            return format!(
                "{start} `{name}` is static in {owner}: one shared by every {}, so it's used \
                 with the module's name, not through `{of}`: `{written}`.",
                lower_first(owner)
            );
        }
        format!(
            "{start} No module that can `{ability}` has `{name}` either. To use it through \
             `{of}`, add `{name}` to `ability {ability}` and to each module that can `{ability}`."
        )
    }

    /// What goes in the brackets of a call to `module`'s method `name`, for an example: ` … `
    /// when it needs values, nothing when it needs none.
    fn call_values(&self, module: &str, name: &str) -> &'static str {
        let needs = self
            .method_of(module, name)
            .is_some_and(|sig| sig.params.iter().any(|(_, _, d)| d.is_none()));
        if needs {
            " … "
        } else {
            ""
        }
    }

    /// Whether the code being checked is inside `owner`, or a module built on it, where its
    /// private fields and methods can be used.
    pub(super) fn inside_module(&self, owner: &str) -> bool {
        self.module.as_ref().is_some_and(|m| self.is_like(m, owner))
    }

    /// Each module that can do `ability` and has `name` (a method, or for a value a field or
    /// method), first written first: where it's written, and whether it's private or static.
    fn reached_through(&self, ability: &str, name: &str, call: bool) -> Vec<Reached> {
        let mut modules: Vec<(&String, Pos)> = self
            .modules
            .iter()
            .filter(|(n, m)| !m.ability && self.fits_module(n, ability))
            .map(|(n, m)| (n, m.pos))
            .collect();
        modules.sort_by_key(|(_, p)| *p);
        modules
            .into_iter()
            .filter_map(|(module, _)| {
                let (owner, private, is_static) = match self.method_of(module, name) {
                    Some(sig) => (self.method_owner(module, name)?, sig.private, sig.is_static),
                    None if !call => {
                        let f = self.field_of(module, name)?;
                        (f.owner, f.private, f.is_static)
                    }
                    None => return None,
                };
                Some(Reached {
                    module: module.clone(),
                    owner,
                    private,
                    is_static,
                })
            })
            .collect()
    }
}

/// A module that has a field or method, for [`Checker::not_in_ability`].
struct Reached {
    module: String,
    /// The module it's written in: `module` or one it's built on.
    owner: String,
    private: bool,
    is_static: bool,
}
