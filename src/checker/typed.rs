//! Modules that take types (decision 178): `module Pool(T) { … }`, used as `Pool(Bullet)`.
//!
//! Before anything else is checked, each different filling-in a program uses becomes a module
//! of its own, named as it's written (`Pool(Bullet)`), with every `T` inside it put as
//! `Bullet`, placed just after the module it's filled in from. So the rest of the checker, and
//! the Luau writer, see only plain modules.
//!
//! The module that takes types is checked too, once, with each `T` a type of its own that
//! fits only another `T` (as the `K` of a method's `Blueprint K` does). A mistake in it is
//! said there; a mistake that only shows with a real type (a filled-in one's own) is said at
//! the same line when the module itself had none there. Luau is written only for the
//! filled-in ones.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::ast::{Filled, ModuleDef, Statement, Type, TypeParam, TypedUse};
use crate::mistake::Pos;
use crate::project::rename::{rename, Names};

/// The most different fillings-in one program can have: far more than any game needs, and a
/// stop for a module filled in with itself over and over.
const MOST_FILLED: usize = 1000;

/// The longest a filling-in's name can be (`Box(Array(Array(…)))`): past it, a module whose
/// insides fill it in again with a bigger type (`Box(T)` holding a `Box(Array(T))`) is stopped,
/// with a mistake where it's used.
pub(super) const LONGEST: usize = 200;

/// What the program makes at its top, for checking a filling-in's limits before checking.
struct Facts {
    /// Each module, by its name: the module it's built on, and the abilities it names.
    modules: HashMap<String, (Option<String>, Vec<String>)>,
    /// Each ability, by its name: the abilities it builds on.
    abilities: HashMap<String, Vec<String>>,
    /// Every name that's a type: states, modules, abilities and data blocks.
    types: HashSet<String>,
}

impl Facts {
    fn of(statements: &[Statement]) -> Facts {
        let mut facts = Facts {
            modules: HashMap::new(),
            abilities: HashMap::new(),
            types: HashSet::new(),
        };
        for s in statements {
            match s {
                Statement::Module(d) => {
                    let like = d.like.as_ref().map(|(n, _)| n.clone());
                    let can = d.can.iter().map(|(n, _)| n.clone()).collect();
                    facts.modules.entry(d.name.clone()).or_insert((like, can));
                    facts.types.insert(d.name.clone());
                }
                Statement::Ability(d) => {
                    let can = d.can.iter().map(|(n, _)| n.clone()).collect();
                    facts.abilities.entry(d.name.clone()).or_insert(can);
                    facts.types.insert(d.name.clone());
                }
                Statement::State(d) => {
                    facts.types.insert(d.name.clone());
                }
                Statement::Data(d) => {
                    facts.types.insert(d.name.clone());
                }
                _ => {}
            }
        }
        facts
    }

    /// Whether the ability `ability` is `limit` or builds on it.
    fn ability_reaches(&self, ability: &str, limit: &str) -> bool {
        let mut todo = vec![ability.to_string()];
        let mut seen = HashSet::new();
        while let Some(a) = todo.pop() {
            if a == limit {
                return true;
            }
            if seen.insert(a.clone()) {
                todo.extend(self.abilities.get(&a).cloned().unwrap_or_default());
            }
        }
        false
    }

    /// Whether the module or ability `name` fits `limit`: is it or is built on it (a module),
    /// or can it (an ability).
    fn fits(&self, name: &str, limit: &str) -> bool {
        if self.abilities.contains_key(name) {
            return self.abilities.contains_key(limit) && self.ability_reaches(name, limit);
        }
        let mut at = Some(name.to_string());
        let mut seen = HashSet::new();
        while let Some(module) = at {
            if !seen.insert(module.clone()) {
                return false;
            }
            if module == limit {
                return true;
            }
            let Some((like, can)) = self.modules.get(&module) else {
                return false;
            };
            if can.iter().any(|a| self.ability_reaches(a, limit)) {
                return true;
            }
            at = like.clone();
        }
        false
    }
}

/// The type a module's `T` is while the module itself is checked: a type of its own, fitting
/// its limit when it has one the program makes.
fn own_type(p: &TypeParam, facts: &Facts) -> Type {
    let limit = p
        .limit
        .as_ref()
        .map(|(l, _)| l.as_str())
        .filter(|l| facts.modules.contains_key(*l) || facts.abilities.contains_key(*l));
    Type::BlueprintOf(Rc::new(crate::ast::BlueprintParam {
        name: p.name.as_str().into(),
        bound: limit.map(Rc::from),
        given: true,
    }))
}

/// The fillings-in made so far.
#[derive(Default)]
struct Made {
    /// Each one: the module it's filled in from, the types given, and its name.
    list: Vec<(String, TypedUse, String)>,
    /// The ones not built yet, by their place in `list`.
    queue: Vec<usize>,
}

/// Makes a module for every filling-in of a module that takes types, and checks nothing else.
pub(super) fn fill(statements: &mut Vec<Statement>) {
    let generics: HashMap<String, ModuleDef> = statements
        .iter()
        .filter_map(|s| match s {
            Statement::Module(d) if !d.takes.is_empty() && d.filled.is_none() => {
                Some((d.name.clone(), d.clone()))
            }
            _ => None,
        })
        .collect();
    if generics.is_empty() {
        // Types given to names that take none are pointed out when checking (`known_type`).
        return;
    }
    let facts = Facts::of(statements);
    let own: HashMap<String, Vec<Type>> = generics
        .iter()
        .map(|(n, d)| {
            (
                n.clone(),
                d.takes.iter().map(|p| own_type(p, &facts)).collect(),
            )
        })
        .collect();
    let made = RefCell::new(Made::default());
    // The module that takes types whose own insides are being filled in, where `Pool(T)` is
    // the module itself.
    let inside: RefCell<Option<String>> = RefCell::new(None);
    let hook = |used: &TypedUse| -> Option<Type> {
        let g = generics.get(&*used.name)?;
        if used.args.len() != g.takes.len() {
            return None;
        }
        if inside.borrow().as_deref() == Some(g.name.as_str())
            && own.get(&g.name) == Some(&used.args)
        {
            return Some(Type::Module(g.name.as_str().into()));
        }
        let mut made = made.borrow_mut();
        if let Some((_, _, name)) = made.list.iter().find(|(_, u, _)| u == used) {
            return Some(Type::Named(name.as_str().into()));
        }
        let mut name = used.word();
        if name.chars().count() > LONGEST || made.list.len() >= MOST_FILLED {
            return None;
        }
        while made.list.iter().any(|(_, _, n)| *n == name) {
            name.push('\'');
        }
        made.list.push((g.name.clone(), used.clone(), name.clone()));
        let at = made.list.len() - 1;
        made.queue.push(at);
        Some(Type::Named(name.into()))
    };
    let none: HashMap<String, String> = HashMap::new();
    let no_members: HashMap<String, HashSet<String>> = HashMap::new();
    let no_types: HashMap<String, Type> = HashMap::new();
    for s in statements.iter_mut() {
        let types: HashMap<String, Type> = match s {
            Statement::Module(d) if generics.contains_key(&d.name) && d.filled.is_none() => d
                .takes
                .iter()
                .map(|p| (p.name.clone(), own_type(p, &facts)))
                .collect(),
            _ => no_types.clone(),
        };
        *inside.borrow_mut() = match s {
            Statement::Module(d) if !types.is_empty() => Some(d.name.clone()),
            _ => None,
        };
        let names = Names {
            map: &none,
            members: &no_members,
            types: &types,
            filled: Some(&hook),
        };
        rename(std::slice::from_mut(s), &names);
        *inside.borrow_mut() = None;
    }
    // Each filling-in, built in turn: its insides may fill in more.
    let mut built: Vec<(String, Statement)> = Vec::new();
    loop {
        let next = {
            let mut made = made.borrow_mut();
            if made.queue.is_empty() {
                None
            } else {
                let at = made.queue.remove(0);
                Some(made.list[at].clone())
            }
        };
        let Some((from, used, name)) = next else {
            break;
        };
        let decl = &generics[&from];
        let known_names: HashSet<String> = made
            .borrow()
            .list
            .iter()
            .map(|(_, _, n)| n.clone())
            .collect();
        let problem = limits_kept(decl, &used, &facts, &made.borrow().list);
        let unknown = used
            .args
            .iter()
            .any(|a| !known(a, &facts, &known_names, &generics));
        let held_back = problem.is_some() || unknown;
        let checking_only = held_back || used.args.iter().any(has_own_type);
        let types: HashMap<String, Type> = decl
            .takes
            .iter()
            .zip(&used.args)
            .map(|(p, a)| {
                let put = if held_back { Type::Unknown } else { a.clone() };
                (p.name.clone(), put)
            })
            .collect();
        let names_map: HashMap<String, String> = decl
            .takes
            .iter()
            .zip(&used.args)
            .map(|(p, a)| (p.name.clone(), a.word()))
            .collect();
        let mut members = HashMap::new();
        members.insert(decl.name.clone(), members_of(decl));
        let mut instance = Statement::Module(decl.clone());
        let names = Names {
            map: &names_map,
            members: &members,
            types: &types,
            filled: Some(&hook),
        };
        rename(std::slice::from_mut(&mut instance), &names);
        if let Statement::Module(d) = &mut instance {
            d.name = name;
            d.takes = Vec::new();
            d.filled = Some(Filled {
                from: from.clone(),
                with: used.args.clone(),
                problem,
                checking_only,
            });
        }
        built.push((from, instance));
    }
    if built.is_empty() {
        return;
    }
    let old = std::mem::take(statements);
    let mut built: Vec<(String, Option<Statement>)> =
        built.into_iter().map(|(f, s)| (f, Some(s))).collect();
    for s in old {
        let after = match &s {
            Statement::Module(d) if generics.contains_key(&d.name) && d.filled.is_none() => {
                Some(d.name.clone())
            }
            _ => None,
        };
        statements.push(s);
        if let Some(g) = after {
            for (from, instance) in built.iter_mut() {
                if *from == g {
                    statements.extend(instance.take());
                }
            }
        }
    }
}

/// A module's own fields, methods and events: names inside it that are never a `T`.
fn members_of(d: &ModuleDef) -> HashSet<String> {
    let mut members: HashSet<String> = HashSet::new();
    if let Some(has) = &d.has {
        members.extend(has.fields.iter().map(|f| f.name.clone()));
    }
    members.extend(d.methods.iter().map(|m| m.name.clone()));
    members.extend(d.events.iter().map(|e| e.name.clone()));
    members
}

/// Whether a type has a module's own `T` in it: a filling-in made only for checking a module
/// that takes types.
fn has_own_type(ty: &Type) -> bool {
    match ty {
        Type::BlueprintOf(_) => true,
        Type::Array(item) | Type::Grid(item) => has_own_type(item),
        Type::Method(m) => {
            m.params.iter().any(has_own_type) || m.gives.as_ref().is_some_and(has_own_type)
        }
        _ => false,
    }
}

/// Whether every name in a type given is one the program makes (so a filling-in with a
/// misspelt type isn't checked inside, which would only repeat the mistake said where it's
/// used).
fn known(
    ty: &Type,
    facts: &Facts,
    made: &HashSet<String>,
    generics: &HashMap<String, ModuleDef>,
) -> bool {
    match ty {
        Type::Named(n) => {
            (facts.types.contains(&**n) && !generics.contains_key(&**n)) || made.contains(&**n)
        }
        Type::Typed(_) => false,
        Type::Array(item) | Type::Grid(item) => known(item, facts, made, generics),
        Type::Method(m) => {
            m.params.iter().all(|p| known(p, facts, made, generics))
                && m.gives
                    .as_ref()
                    .is_none_or(|g| known(g, facts, made, generics))
        }
        Type::Blueprint(Some(n)) => facts.types.contains(&**n),
        _ => true,
    }
}

/// What's wrong with the types given, for the limits the module puts on them
/// (`module Deck(T like Card)`), or `None` when they're kept.
fn limits_kept(
    decl: &ModuleDef,
    used: &TypedUse,
    facts: &Facts,
    made: &[(String, TypedUse, String)],
) -> Option<String> {
    for (p, arg) in decl.takes.iter().zip(&used.args) {
        let Some((limit, _)) = &p.limit else { continue };
        let limit_is_ability = facts.abilities.contains_key(limit);
        if !limit_is_ability && !facts.modules.contains_key(limit) {
            continue;
        }
        // A filling-in is built on what its module is built on, and can what it can.
        let module_of = |n: &str| -> String {
            made.iter()
                .find(|(_, _, name)| name == n)
                .map_or(n.to_string(), |(from, _, _)| from.clone())
        };
        let fits = match arg {
            Type::Named(n) | Type::Module(n) => facts.fits(&module_of(n), limit),
            Type::BlueprintOf(k) => k.bound.as_ref().is_some_and(|b| facts.fits(b, limit)),
            Type::Unknown => true,
            _ => false,
        };
        if fits {
            continue;
        }
        let word = used.word();
        let given = arg.word();
        let head = format!(
            "`module {}({} {} {limit})`, line {}",
            decl.name,
            p.name,
            if p.can { "can" } else { "like" },
            decl.name_pos.line
        );
        let is_type_name = matches!(arg, Type::Named(_) | Type::Module(_));
        return Some(if limit_is_ability {
            let fix = if is_type_name && facts.modules.contains_key(&module_of(&given)) {
                format!(
                    "Give `{given}` the ability (`module {given} can {limit} {{ … }}`), or fill \
                     it in with a module that has it."
                )
            } else {
                format!("Fill it in with a module that can `{limit}`.")
            };
            format!(
                "`{word}`: `{}` must be a module that can `{limit}` ({head}), and `{given}` \
                 can't. {fix}",
                p.name
            )
        } else {
            format!(
                "`{word}`: `{}` must be `{limit}` or a module built on it ({head}), and `{given}` \
                 isn't. Fill it in with one that is, like `{}({limit})`.",
                p.name, decl.name
            )
        });
    }
    None
}

impl super::Checker<'_> {
    /// How a module that takes types is written filled in, for examples in mistakes:
    /// `Pool(Bullet)`, each type its limit or a module of the program.
    pub(super) fn typed_example(&self, name: &str) -> String {
        let Some(info) = self.modules.get(name) else {
            return format!("{name}(int)");
        };
        let fallback = self.some_template().unwrap_or_else(|| "int".to_string());
        let args: Vec<String> = info
            .takes
            .iter()
            .map(|p| match &p.limit {
                Some((limit, _)) if !p.can => limit.clone(),
                _ => fallback.clone(),
            })
            .collect();
        format!("{name}({})", args.join(", "))
    }

    /// The types a module's code may use for the types it takes (`T`, or `T like Card`): its
    /// own, while it's checked, with the limit as a `Blueprint K`'s bound.
    pub(super) fn own_kinds(&self, d: &ModuleDef) -> Vec<(String, Option<Rc<str>>)> {
        d.takes
            .iter()
            .map(|p| {
                let limit = p
                    .limit
                    .as_ref()
                    .filter(|(l, _)| self.modules.contains_key(l))
                    .map(|(l, _)| Rc::from(l.as_str()));
                (p.name.clone(), limit)
            })
            .collect()
    }

    /// A name used as a type that names a module taking types: without them (`Pool p;`) it's
    /// a mistake; filled in (`Pool(Bullet)`), the types given are checked where it's used,
    /// with what's wrong with them. True when a mistake was said here.
    pub(super) fn typed_known(&mut self, name: &str, pos: Pos) -> bool {
        let Some(info) = self.modules.get(name) else {
            return false;
        };
        if !info.takes.is_empty() {
            let example = self.typed_example(name);
            self.mistakes.add(
                pos,
                format!(
                    "`{name}` takes a type, given in brackets after its name: `{example}`. Write \
                     the type the variable holds that way, like `{example} p: new {name};`."
                ),
            );
            return true;
        }
        let Some(filled) = info.filled.clone() else {
            return false;
        };
        let before = self.mistakes.count();
        for arg in &filled.with {
            let mut arg = arg.clone();
            self.known_type(&mut arg, pos);
        }
        if let Some(problem) = filled.problem {
            self.mistakes.add(pos, problem);
        }
        // Said here, so knock-on mistakes inside it are left unsaid (it's filled with `Unknown`).
        self.mistakes.count() > before
    }

    /// The mistake for a type given to a name that wasn't filled in: a name that takes no
    /// types, the wrong number of them, or one filled in with itself too many times over.
    pub(super) fn typed_left_over(&self, used: &TypedUse) -> String {
        let name = &*used.name;
        let word = used.word();
        match self.modules.get(name) {
            Some(info) if !info.takes.is_empty() && info.takes.len() == used.args.len() => format!(
                "`{}` fills in `{name}` with itself too many times over: a module that takes \
                 types can't hold a bigger filling-in of itself, like `Box(T)` holding a \
                 `Box(Array(T))`. Give it a type that doesn't grow, like `{name}({})`.",
                word.chars().take(60).collect::<String>() + "…",
                info.takes
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Some(info) if !info.takes.is_empty() => {
                let names: Vec<&str> = info.takes.iter().map(|p| p.name.as_str()).collect();
                let count = info.takes.len();
                format!(
                    "`{name}` takes {count} {}, not {}: `{name}({})` (line {}). Give it {}: `{}`.",
                    if count == 1 { "type" } else { "types" },
                    used.args.len(),
                    names.join(", "),
                    info.pos.line,
                    if count == 1 {
                        "one".to_string()
                    } else {
                        count.to_string()
                    },
                    self.typed_example(name)
                )
            }
            Some(_) => format!(
                "`{name}` doesn't take a type, so it's written without brackets: `{name}`. To \
                 make it take one, write `module {name}(T) {{ … }}`."
            ),
            None if self.states.contains_key(name) || self.data.contains_key(name) => {
                format!("`{name}` doesn't take a type, so it's written without brackets: `{name}`.")
            }
            None => format!(
                "Cas doesn't know the type `{name}`. A module that takes a type is made with \
                 its type's name in brackets: `module {name}(T) {{ … }}`, then used as `{word}`."
            ),
        }
    }

    /// The filled-in module `new Pool` makes, from the type wanted where it goes
    /// (`Pool(Bullet) p: new Pool;`), or `None` when no type is wanted there that says.
    pub(super) fn filled_to_make(&self, module: &str, expect: Option<&Type>) -> Option<String> {
        let Some(Type::Module(wanted)) = expect else {
            return None;
        };
        if &**wanted == module {
            return Some(module.to_string());
        }
        let info = self.modules.get(&**wanted)?;
        let filled = info.filled.as_ref()?;
        (filled.from == module).then(|| wanted.to_string())
    }

    /// The mistake for `new Pool` where no type says which `Pool` it makes.
    pub(super) fn new_needs_type(&self, module: &str) -> String {
        let example = self.typed_example(module);
        let lower: String = module
            .chars()
            .next()
            .map(|c| c.to_lowercase().collect::<String>() + &module[c.len_utf8()..])
            .unwrap_or_default();
        format!(
            "`{module}` takes a type, and nothing here says which, so `new {module}` can't be \
             made. Write the type on the variable it goes in: `{example} {lower}: new \
             {module};`."
        )
    }

    /// The types each module takes, checked once its name and every other type's are known:
    /// their names and limits, and modules that can't take types.
    pub(super) fn typed_modules(&mut self, statements: &[Statement]) {
        for s in statements {
            let Statement::Module(d) = s else { continue };
            if d.takes.is_empty() || d.filled.is_some() {
                continue;
            }
            if let Some(at) = d.single {
                self.mistakes.add(
                    at,
                    format!(
                        "A single module is one thing, used by its name, so it can't take a \
                         type. Take out `single` (`module {}(…) {{ … }}`), or the brackets.",
                        d.name
                    ),
                );
            }
            if d.assembly {
                self.mistakes.add(
                    d.name_pos,
                    format!(
                        "An assembly can't take a type yet: its parts are made with it, so \
                         their types must be known. Write `module {}(…)` for a module that \
                         takes one, or give the assembly its parts' types.",
                        d.name
                    ),
                );
            }
            for p in &d.takes {
                let taken = if self.states.contains_key(&p.name) {
                    Some("a state")
                } else if self.is_ability(&p.name) {
                    Some("an ability")
                } else if self.modules.contains_key(&p.name) {
                    Some("a module")
                } else if self.data.contains_key(&p.name) {
                    Some("a data block")
                } else {
                    None
                };
                if let Some(what) = taken {
                    self.mistakes.add(
                        p.pos,
                        format!(
                            "`{}` is already {what}'s name, so it can't also stand for the type \
                             `{}` takes. Give it a name of its own, like `T`.",
                            p.name, d.name
                        ),
                    );
                }
                let Some((limit, at)) = &p.limit else {
                    continue;
                };
                let (word, other) = if p.can {
                    ("can", "like")
                } else {
                    ("like", "can")
                };
                let message = if self.is_ability(limit) && !p.can {
                    Some(format!(
                        "`{limit}` is an ability, so the type is limited with `can`: \
                         `module {}({} can {limit})`.",
                        d.name, p.name
                    ))
                } else if self.is_module(limit) && p.can {
                    Some(format!(
                        "`{limit}` is a module, so the type is limited with `like`: \
                         `module {}({} like {limit})`.",
                        d.name, p.name
                    ))
                } else if self.modules.get(limit).is_some_and(|m| !m.takes.is_empty()) {
                    Some(format!(
                        "`{limit}` takes a type itself, so it can't limit `{}`. Limit it with a \
                         module that takes none, or an ability.",
                        p.name
                    ))
                } else if self.is_single(limit) {
                    Some(format!(
                        "`{limit}` is a single module: nothing is built on it, so no type can \
                         be like it. Limit `{}` with a template or an ability.",
                        p.name
                    ))
                } else if self.modules.contains_key(limit) {
                    None
                } else {
                    let _ = other;
                    Some(format!(
                        "Cas doesn't know a module or ability called `{limit}`, so `{}` can't \
                         be limited by it. After `{word}` goes {}: `module {}({} {word} …)`.",
                        p.name,
                        if p.can { "an ability" } else { "a module" },
                        d.name,
                        p.name
                    ))
                };
                if let Some(message) = message {
                    self.mistakes.add(*at, message);
                }
            }
        }
    }
}
