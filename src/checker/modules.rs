//! Checking modules: what each one has (fields, its own state, methods, parts), `like`,
//! templates and single modules, `new`, fields read and set with `.` (private and static ones
//! too), methods called with `.`, `base`, `like` in questions, and `destroy`.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::{Checker, Found, Signature};
use crate::ast::{
    holds_number, is_plain, is_sum, shown, Declare, Expr, ExprKind, MethodType, ModuleDef, Param,
    Program, Statement, Type,
};
use crate::mistake::Pos;

/// A module, as the checker knows it. Only what it says itself: what it gets from the module
/// it's built on is found by walking `like`.
pub(super) struct ModuleInfo {
    pub pos: Pos,
    pub assembly: bool,
    /// The module it's built on, once that's known to be one.
    pub like: Option<String>,
    /// Its fields, its own state among them (named `state`), in the order written.
    pub fields: Vec<FieldInfo>,
    pub methods: HashMap<String, Signature>,
    /// Its own events, by name.
    pub events: HashMap<String, super::events::EventInfo>,
    /// Methods that change its state, for a mistake to suggest one.
    pub state_changers: Vec<StateChanger>,
    /// How and where it's first made with `new` (or as a part), which makes it a template.
    pub made: Option<(Pos, String)>,
    /// Every place a template is used by its name as a thing (`Dog.bark()`), with how that use
    /// would be written on a module made with `new`, for the mistake. A use of one of its
    /// static fields or methods is taken out of the list, as it's right.
    pub by_name: Vec<(Pos, String)>,
    /// Written `single module`: one ready-made thing, used by its name.
    pub single: bool,
    /// Whether it has an `init` of its own.
    pub has_init: bool,
    /// An ability (`ability Hittable { … }`), kept with the modules so its name works as a
    /// type: its `methods` are the heads it lists, with those of the abilities it builds on.
    pub ability: bool,
    /// The abilities it names after `can`, once each is known to be one.
    pub can: Vec<String>,
    /// `module Pool(T)`: the types it takes (it's used filled in, `Pool(Bullet)`).
    pub takes: Vec<crate::ast::TypeParam>,
    /// A module filled in from one that takes types: where from, and with what.
    pub filled: Option<crate::ast::Filled>,
}

#[derive(Clone)]
pub(super) struct FieldInfo {
    pub name: String,
    pub ty: Type,
    pub pos: Pos,
    pub lock: bool,
    /// A part of an assembly: made with it, and owned by it.
    pub part: bool,
    /// The module's own state, which only its own methods change.
    pub state: bool,
    /// `stateTime` or `stateOrigin`: kept by Cas from the module's state, never set.
    pub kept: bool,
    /// The module it's written in (by its inside name).
    pub owner: String,
    /// Written `private`: only its module's own code, and modules built on it, use it.
    pub private: bool,
    /// Written `static`: one value, belonging to its module, shared by every copy.
    pub is_static: bool,
}

/// A method's head as a method type: `method int(int n)`.
pub(super) fn method_type(signature: &Signature) -> Type {
    // Kept as a value, a method taking a `Blueprint K` gives what every module `K` names fits:
    // only a call by its name knows which module it is (decision 162).
    let erased = |t: &Type| super::blueprints::with_kinds(t, &[]);
    Type::Method(Rc::new(MethodType {
        is_async: signature.is_async,
        params: signature.params.iter().map(|(_, t, _)| erased(t)).collect(),
        names: signature.params.iter().map(|(n, _, _)| n.clone()).collect(),
        gives: signature.gives.as_ref().map(erased),
    }))
}

impl Checker<'_> {
    /// Every module's name, and the module it's built on, before anything else is checked.
    pub(super) fn gather_module_names(&mut self, statements: &[Statement]) {
        for statement in statements {
            let Statement::Module(d) = statement else {
                continue;
            };
            let what = if d.assembly {
                "an assembly"
            } else {
                "a module"
            };
            if self.already_named(&d.name, d.name_pos, what) {
                continue;
            }
            self.modules.insert(
                d.name.clone(),
                ModuleInfo {
                    pos: d.name_pos,
                    assembly: d.assembly,
                    like: d.like.as_ref().map(|(name, _)| name.clone()),
                    fields: Vec::new(),
                    methods: HashMap::new(),
                    events: HashMap::new(),
                    state_changers: Vec::new(),
                    made: None,
                    by_name: Vec::new(),
                    single: d.single.is_some(),
                    has_init: d.init.is_some(),
                    ability: false,
                    can: Vec::new(),
                    takes: d.takes.clone(),
                    filled: d.filled.clone(),
                },
            );
        }
        for statement in statements {
            let Statement::Module(d) = statement else {
                continue;
            };
            let Some((parent, at)) = &d.like else {
                continue;
            };
            if !self.is_module(&d.name) {
                continue;
            }
            // `like Pool(Bullett)`: the types given are checked as anywhere a type is used.
            let (parent, at) = (parent.clone(), *at);
            let filled = self
                .modules
                .get(&parent)
                .is_some_and(|m| m.filled.is_some());
            if filled && self.typed_known(&parent, at) {
                continue;
            }
            let (parent, at) = (&parent, &at);
            let message = if self.is_ability(parent) {
                Some(format!(
                    "`{parent}` is an ability, a list of methods, and `like` builds on a module. \
                     To promise its methods, write `can`: `{} {} can {parent} {{ … }}`.",
                    if d.assembly { "assembly" } else { "module" },
                    d.name
                ))
            } else if let Some(problem) = self
                .modules
                .get(parent)
                .and_then(|m| m.filled.as_ref())
                .and_then(|f| f.problem.clone())
            {
                Some(problem)
            } else if self
                .modules
                .get(parent)
                .is_some_and(|m| !m.takes.is_empty())
            {
                Some(format!(
                    "`{parent}` takes a type, given in brackets: `module {} like {}`.",
                    d.name,
                    self.typed_example(parent)
                ))
            } else if self.modules.get(parent).is_some_and(|m| m.single) {
                Some(format!(
                    "`{parent}` is a single module: there's only one, so nothing can be built on \
                     it. To build on it, make it a template, taking `single` out \
                     (`module {parent} {{ … }}`), and make the one you need from it with \
                     `new {parent}`, or as a single module built on it: \
                     `single module Main{parent} like {parent} {{ }}`."
                ))
            } else if self.modules.contains_key(parent) {
                None
            } else if self.data.contains_key(parent) {
                Some(format!(
                    "`{parent}` is a data block, and `like` builds on a module. Build on a \
                     module, or give `{}` a field that holds {}: \
                     `{parent} kept: {};`.",
                    d.name,
                    crate::ast::a(parent),
                    self.data_example(parent)
                ))
            } else if self.states.contains_key(parent) {
                Some(format!(
                    "`{parent}` is a state, and `like` builds on a module. Build on a module, \
                     or give `{}` a state of its own: `state: {parent}.…;` straight in it.",
                    d.name
                ))
            } else {
                Some(
                    match self.modules.keys().find(|m| m.eq_ignore_ascii_case(parent)) {
                        Some(close) => format!(
                        "Cas doesn't know a module called `{parent}`. Capitals matter in names: \
                         did you mean `{close}`?"
                    ),
                        None => format!(
                            "Cas doesn't know a module called `{parent}` to build on. Make it: \
                         `module {parent} {{ … }}`, or check its spelling."
                        ),
                    },
                )
            };
            if let Some(message) = message {
                self.mistakes.add(*at, message);
                self.modules.get_mut(&d.name).unwrap().like = None;
            }
        }
        // A module can't be built on itself, however far round. Looked at in the order
        // written, so the same module is always the one pointed out.
        let names: Vec<String> = statements
            .iter()
            .filter_map(|s| match s {
                Statement::Module(d) if self.is_module(&d.name) => Some(d.name.clone()),
                _ => None,
            })
            .collect();
        for name in names {
            let mut seen = vec![name.clone()];
            let mut at = self.modules[&name].like.clone();
            while let Some(parent) = at {
                if parent == name {
                    let d = statements.iter().find_map(|s| match s {
                        Statement::Module(d) if d.name == name => d.like.clone(),
                        _ => None,
                    });
                    let pos = d.map_or(self.modules[&name].pos, |(_, p)| p);
                    self.mistakes.add(
                        pos,
                        format!(
                            "`{name}` is built on itself: {}. A module can't be built on itself; \
                             take out one of these `like`s.",
                            seen.join(" is like ") + " is like " + &name
                        ),
                    );
                    self.modules.get_mut(&name).unwrap().like = None;
                    break;
                }
                if seen.contains(&parent) {
                    break;
                }
                seen.push(parent.clone());
                at = self.modules.get(&parent).and_then(|m| m.like.clone());
            }
        }
    }

    /// What each module has: its fields' types, its own state, its methods' heads, its parts.
    /// The fields' starting values and the methods' insides are checked later, with the rest.
    pub(super) fn gather_module_insides(&mut self, statements: &mut [Statement]) {
        for statement in statements.iter_mut() {
            let Statement::Module(d) = statement else {
                continue;
            };
            if !self.is_module(&d.name) {
                continue;
            }
            let fields = self.module_fields(d);
            let mut methods = HashMap::new();
            let mut changers = Vec::new();
            let own_kinds = self.own_kinds(d);
            for m in &mut d.methods {
                let outer_kinds = std::mem::replace(&mut self.kind_params, own_kinds.clone());
                self.head_types(&mut m.gives, &mut m.params);
                self.kind_params = outer_kinds;
                if let Some(first) = methods.get(&m.name).map(|s: &Signature| s.pos) {
                    self.mistakes.add(
                        m.name_pos,
                        format!(
                            "`{}` already has a method called `{}` (line {}). Give this one \
                             another name.",
                            d.name, m.name, first.line
                        ),
                    );
                    continue;
                }
                if self.is_host_field(&m.name) {
                    self.host_field_taken(&m.name, m.name_pos, &d.name, "a method");
                    continue;
                }
                if super::kept::is_kept(&m.name) {
                    self.kept_taken(&m.name, m.name_pos, &d.name, "a method");
                    continue;
                }
                if let Some(f) = fields.iter().find(|f| f.name == m.name) {
                    self.mistakes.add(
                        m.name_pos,
                        format!(
                            "`{}` already has a field called `{}` (line {}). A name means one \
                             thing at a time, so give the method another name.",
                            d.name, m.name, f.pos.line
                        ),
                    );
                    continue;
                }
                if m.is_static && d.single.is_some() {
                    self.static_in_single(&d.name, &m.name, m.name_pos);
                    m.is_static = false;
                }
                self.defaults(&mut m.params);
                if changes_state(&m.body.statements) {
                    let mut sets = Vec::new();
                    options_set(&m.body.statements, &mut sets);
                    changers.push(StateChanger {
                        name: m.name.clone(),
                        sets,
                        needs_values: m.params.iter().any(|p| p.default.is_none()),
                        private: m.private,
                        is_static: m.is_static,
                        owner: d.name.clone(),
                    });
                }
                methods.insert(m.name.clone(), signature_of(m));
            }
            let info = self.modules.get_mut(&d.name).unwrap();
            info.fields = fields;
            info.methods = methods;
            info.state_changers = changers;
        }
        self.resolve_short_fields(statements);
        self.check_building_on(statements);
        self.gather_abilities(statements);
        self.check_abilities_kept(statements);
        self.check_parts(statements);
    }

    /// A module's fields, with their types worked out.
    fn module_fields(&mut self, d: &mut ModuleDef) -> Vec<FieldInfo> {
        let mut fields: Vec<FieldInfo> = Vec::new();
        let Some(has) = &mut d.has else {
            return fields;
        };
        for f in &mut has.fields {
            self.known_type(&mut f.ty, f.ty_pos);
            if self.is_host_field(&f.name) {
                self.host_field_taken(&f.name, f.name_pos, &d.name, "a field of its own");
                continue;
            }
            if super::kept::is_kept(&f.name) {
                self.kept_taken(&f.name, f.name_pos, &d.name, "a field of its own");
                continue;
            }
            if let Some(first) = fields.iter().find(|g| g.name == f.name) {
                let message = if f.short {
                    // `hp: 5;` below `int hp: 10;`: most likely meant as setup.
                    let value = f
                        .value
                        .as_ref()
                        .map(crate::ast::shown)
                        .unwrap_or_else(|| "…".to_string());
                    format!(
                        "`{0}` is already one of {1}'s fields (line {2}), so it can't be given a \
                         second starting value here. Change its starting value on line {2}, or, \
                         to set it when {3}, put it in `init`: `init {{ {0}: {value}; }}`.",
                        f.name,
                        d.name,
                        first.pos.line,
                        super::regiven::when_made(&d.name, d.one_of_a_kind)
                    )
                } else {
                    format!(
                        "`{}` already has a field called `{}` (line {}). Give this one another \
                         name.",
                        d.name, f.name, first.pos.line
                    )
                };
                self.mistakes.add(f.name_pos, message);
                continue;
            }
            let part = f.value.is_none();
            if part {
                let module = matches!(f.ty, Type::Module(_));
                let ability = matches!(&f.ty, Type::Module(m) if self.is_ability(m));
                let message = if ability {
                    Some(format!(
                        "`{}` is an ability, a list of methods, so it can't be a part: there's \
                         nothing to make. Give `{}` a value to point at a module that can it: \
                         `{} {}: nothing;`, or make the part a module that can `{}`.",
                        f.ty.word(),
                        f.name,
                        f.ty.word(),
                        f.name,
                        f.ty.word()
                    ))
                } else if !module {
                    Some(format!(
                        "`{}` needs a value to start with: `{} {}: …;`. For no value yet, write \
                         `{} {}: nothing;`.",
                        f.name,
                        f.ty.word(),
                        f.name,
                        f.ty.word(),
                        f.name
                    ))
                } else if !d.assembly {
                    Some(format!(
                        "`{}` has no value, which makes it a part, and only an assembly has \
                         parts. Write `assembly {}` instead of `module {}`, or give it a value: \
                         `{} {}: nothing;`.",
                        f.name,
                        d.name,
                        d.name,
                        f.ty.word(),
                        f.name
                    ))
                } else if f.lock {
                    Some(format!(
                        "A part is made with its assembly and never replaced, so it needs no \
                         `lock`: write `{} {};`.",
                        f.ty.word(),
                        f.name
                    ))
                } else {
                    None
                };
                if let Some(message) = message {
                    self.mistakes.add(f.name_pos, message);
                    continue;
                }
            }
            if f.is_static && part {
                self.mistakes.add(
                    f.name_pos,
                    format!(
                        "A part is made with each `{}`, so it can't be static, shared by every \
                         one. Take `static` out, or give it a value to point at one: \
                         `static {} {}: nothing;`.",
                        d.name,
                        f.ty.word(),
                        f.name
                    ),
                );
                continue;
            }
            if f.is_static && d.single.is_some() {
                self.static_in_single(&d.name, &f.name, f.name_pos);
                f.is_static = false;
            }
            fields.push(FieldInfo {
                name: f.name.clone(),
                ty: f.ty.clone(),
                pos: f.name_pos,
                lock: f.lock,
                part,
                state: false,
                kept: false,
                owner: d.name.clone(),
                private: f.private,
                is_static: f.is_static,
            });
        }
        if let Some((at, value)) = &mut has.state {
            // `state: Asleep;` straight in a module: the option written here says which state it is.
            if let Some(full) = self.bare_in_has(value) {
                self.mistakes.add(
                    value.pos,
                    format!(
                        "A module's own state is set up here, straight in the module, so the state's name \
                         goes in front of the option: `state: {full};`. That's how Cas knows \
                         which state it is; then, inside the module's methods, `state: {};` is \
                         enough.",
                        shown(value)
                    ),
                );
                return fields;
            }
            self.expr(value, None);
            match &value.ty {
                Type::State(_) => fields.push(FieldInfo {
                    name: "state".to_string(),
                    ty: value.ty.clone(),
                    pos: *at,
                    lock: false,
                    part: false,
                    state: true,
                    kept: false,
                    owner: d.name.clone(),
                    private: false,
                    is_static: false,
                }),
                Type::Unknown => {}
                other => {
                    let example = self
                        .states
                        .keys()
                        .min()
                        .map_or("DoorState.Locked".to_string(), |s| self.first_option(s));
                    self.mistakes.add(
                        *at,
                        format!(
                            "A module's own state starts as one of a state's options, and `{}` \
                             is {}. Write the option it starts in: `state: {example};`.",
                            shown(value),
                            other.plain()
                        ),
                    );
                }
            }
        }
        fields
    }

    /// With `like`: what a module says itself must fit with what it builds on.
    fn check_building_on(&mut self, statements: &[Statement]) {
        for statement in statements {
            let Statement::Module(d) = statement else {
                continue;
            };
            let Some(parent) = self.modules.get(&d.name).and_then(|m| m.like.clone()) else {
                continue;
            };
            let own = &self.modules[&d.name];
            let mut problems: Vec<(Pos, String)> = Vec::new();
            for f in &own.fields {
                if let Some(theirs) = self.field_of(&parent, &f.name) {
                    let what = if f.state {
                        "state".to_string()
                    } else {
                        format!("`{}`", f.name)
                    };
                    if theirs.is_static {
                        problems.push((
                            f.pos,
                            format!(
                                "`{}` is static in `{}`: one value, shared by every `{}` and every \
                                 module built on it, with its starting value written there. Take \
                                 this one out, or give it another name.",
                                f.name, theirs.owner, theirs.owner
                            ),
                        ));
                    } else if f.is_static {
                        problems.push((
                            f.pos,
                            format!(
                                "`{}` already has `{}` from `{parent}`, one for each module made, \
                                 so it can't be static here. Give this one another name.",
                                d.name, f.name
                            ),
                        ));
                    } else if theirs.private != f.private {
                        let mark = if theirs.private { "private " } else { "" };
                        let short = d
                            .has
                            .iter()
                            .flat_map(|h| &h.fields)
                            .any(|g| g.name == f.name && g.short);
                        let ty = if short {
                            String::new()
                        } else {
                            format!("{} ", f.ty.word())
                        };
                        problems.push((
                            f.pos,
                            format!(
                                "`{}` already has `{}` from `{parent}`, where it's {}. Giving it a \
                                 new starting value is fine, but it stays as it is there: write \
                                 `{mark}{ty}{}: …;`.",
                                d.name,
                                f.name,
                                if theirs.private { "private" } else { "not private" },
                                f.name
                            ),
                        ));
                    } else if theirs.part {
                        problems.push((
                            f.pos,
                            format!(
                                "`{}` already has the part `{}` from `{parent}`, made with it. \
                                 Take this field out, or give it another name.",
                                d.name, f.name
                            ),
                        ));
                    } else if f.part {
                        problems.push((
                            f.pos,
                            format!(
                                "`{}` already has {what} from `{parent}`, so it can't be a part \
                                 here. Give it another name.",
                                d.name
                            ),
                        ));
                    } else if theirs.ty != f.ty {
                        problems.push((
                            f.pos,
                            format!(
                                "`{}` already has {what} from `{parent}`, where it's {}. Giving \
                                 it a new starting value is fine, but it stays {}: \
                                 change its type back, or give it another name.",
                                d.name,
                                theirs.ty.plain(),
                                theirs.ty.plain()
                            ),
                        ));
                    }
                } else if let Some(m) = self.method_of(&parent, &f.name) {
                    problems.push((
                        f.pos,
                        format!(
                            "`{}` already has a method called `{}` from `{parent}` (line {}). A \
                             name means one thing at a time, so give the field another name.",
                            d.name, f.name, m.pos.line
                        ),
                    ));
                }
            }
            let mut methods: Vec<(&String, &Signature)> = own.methods.iter().collect();
            methods.sort_by_key(|(_, sig)| sig.pos);
            for (name, sig) in methods {
                if let Some(theirs) = self.method_of(&parent, name) {
                    let owner = self.method_owner(&parent, name).unwrap_or_default();
                    if theirs.is_static || sig.is_static {
                        let message = if theirs.is_static {
                            format!(
                                "`{name}` is static in `{owner}`: it belongs to `{owner}` and is \
                                 shared by every module built on it, so `{}` can't replace it. \
                                 Give this one another name.",
                                d.name
                            )
                        } else {
                            format!(
                                "`{}` already has `{name}` from `{parent}`, which works on one \
                                 module, so it can't be replaced by a static one. Give this one \
                                 another name, or take `static` out.",
                                d.name
                            )
                        };
                        problems.push((sig.pos, message));
                    } else if !same_head(sig, &theirs) {
                        problems.push((
                            sig.pos,
                            format!(
                                "`{name}` replaces `{parent}`'s `{name}`, so it takes the same \
                                 values and gives back the same type: write its head as \
                                 `{}` (line {}). {} must fit anywhere {} is \
                                 asked for.",
                                head(name, &theirs),
                                theirs.pos.line,
                                crate::ast::capital_a(&d.name),
                                crate::ast::a(&parent)
                            ),
                        ));
                    }
                } else if let Some(f) = self.field_of(&parent, name) {
                    problems.push((
                        sig.pos,
                        format!(
                            "`{}` already has a field called `{name}` from `{parent}` (line {}). \
                             A name means one thing at a time, so give the method another name.",
                            d.name, f.pos.line
                        ),
                    ));
                }
            }
            for (pos, message) in problems {
                self.mistakes.add(pos, message);
            }
        }
    }

    /// Parts make their modules templates, and an assembly can't be a part of itself.
    fn check_parts(&mut self, statements: &[Statement]) {
        let names: Vec<String> = self.modules.keys().cloned().collect();
        for name in &names {
            for f in self.all_fields(name) {
                if !f.part {
                    continue;
                }
                let Type::Module(part) = &f.ty else { continue };
                if self.modules.get(&**part).is_some_and(|m| m.single) {
                    if f.owner != *name {
                        continue;
                    }
                    self.mistakes.add(
                        f.pos,
                        format!(
                            "`{part}` is a single module, so it can't be a part: a part is made \
                             with each `{name}`. Take `single` out of `single module {part}`, or \
                             give `{}` a value to point at the one there is: `{part} {}: {part};`.",
                            f.name, f.name
                        ),
                    );
                    continue;
                }
                if let Some(m) = self.modules.get_mut(&**part) {
                    if m.made.is_none() || m.made.as_ref().is_some_and(|(p, _)| *p > f.pos) {
                        m.made = Some((f.pos, format!("it's a part of `{name}`")));
                    }
                }
            }
        }
        // A loop is pointed out once, at the part that starts it in the first module written.
        let mut looped: Vec<String> = Vec::new();
        for statement in statements {
            let Statement::Module(d) = statement else {
                continue;
            };
            if !self.is_module(&d.name) || looped.contains(&d.name) {
                continue;
            }
            for f in self.all_fields(&d.name) {
                let Type::Module(part) = &f.ty else { continue };
                if !f.part {
                    continue;
                }
                let mut path = vec![d.name.clone(), part.to_string()];
                if !self.makes(part, &d.name, &mut path) {
                    continue;
                }
                let mut said = a_or_an(&path[0]);
                for (i, m) in path.iter().enumerate().skip(1) {
                    let joiner = if i == 1 { " makes " } else { ", which makes " };
                    said.push_str(joiner);
                    said.push_str(&a_or_an(m));
                }
                self.mistakes.add(
                    f.pos,
                    format!(
                        "`{}` would be made inside itself for ever: {said}, and so on. Make a \
                         part on the way a field with a value, like `{} {}: nothing;`, so it \
                         points at one instead of making one.",
                        d.name, part, f.name
                    ),
                );
                looped.extend(path);
                break;
            }
        }
    }

    /// Whether making a `from` makes a `target` too, through parts, however deep. `path` is
    /// filled in with the modules on the way.
    fn makes(&self, from: &str, target: &str, path: &mut Vec<String>) -> bool {
        if from == target {
            return true;
        }
        for f in self.all_fields(from) {
            let Type::Module(part) = &f.ty else { continue };
            if !f.part || (path[1..].iter().any(|p| **p == **part) && **part != *target) {
                continue;
            }
            path.push(part.to_string());
            if self.makes(part, target, path) {
                return true;
            }
            path.pop();
        }
        false
    }

    /// The module and every module it's built on, nearest first.
    pub(super) fn chain(&self, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut at = Some(name.to_string());
        while let Some(n) = at {
            if out.contains(&n) {
                break;
            }
            at = self.modules.get(&n).and_then(|m| m.like.clone());
            out.push(n);
        }
        out
    }

    /// Whether `child` is `parent`, or built on it.
    pub(super) fn is_like(&self, child: &str, parent: &str) -> bool {
        self.chain(child).iter().any(|m| m == parent)
    }

    /// A field a module has, its own or from the modules it's built on.
    pub(super) fn field_of(&self, module: &str, name: &str) -> Option<FieldInfo> {
        if self.is_ability(module) {
            // An ability lists only methods.
            return None;
        }
        if self.is_host_field(name) {
            // Every module has the host's fields, filled in by the host (section 18).
            let pos = self.modules.get(module)?.pos;
            return self.host_field(name, pos);
        }
        if super::kept::is_kept(name) {
            // Every module with a state of its own has these, kept by Cas as it changes.
            let state = self.field_of(module, "state")?;
            return Some(FieldInfo {
                name: name.to_string(),
                ty: if name == "stateTime" {
                    Type::Float
                } else {
                    state.ty
                },
                pos: state.pos,
                lock: false,
                part: false,
                state: false,
                kept: true,
                owner: state.owner,
                private: false,
                is_static: false,
            });
        }
        self.chain(module).iter().find_map(|m| {
            self.modules
                .get(m)?
                .fields
                .iter()
                .find(|f| f.name == name)
                .cloned()
        })
    }

    /// Every field a module has, the ones it's built on first.
    pub(super) fn all_fields(&self, module: &str) -> Vec<FieldInfo> {
        let mut out: Vec<FieldInfo> = Vec::new();
        for m in self.chain(module).iter().rev() {
            for f in self
                .modules
                .get(m)
                .map(|i| i.fields.clone())
                .unwrap_or_default()
            {
                out.retain(|g| g.name != f.name);
                out.push(f);
            }
        }
        out
    }

    /// A method a module has, its own or from the modules it's built on.
    pub(super) fn method_of(&self, module: &str, name: &str) -> Option<Signature> {
        self.chain(module)
            .iter()
            .find_map(|m| self.modules.get(m)?.methods.get(name).cloned())
    }

    /// What a module has, in words, for mistakes: "Its fields are `hp`; its methods `bark`."
    fn members_in_words(&self, module: &str) -> String {
        let fields: Vec<String> = self
            .all_fields(module)
            .iter()
            .filter(|f| !f.state)
            .map(|f| f.name.clone())
            .collect();
        let mut methods: Vec<String> = Vec::new();
        for m in self.chain(module) {
            if let Some(info) = self.modules.get(&m) {
                let mut own: Vec<&String> = info.methods.keys().collect();
                own.sort();
                for name in own {
                    if !methods.contains(name) {
                        methods.push(name.clone());
                    }
                }
            }
        }
        let list = |items: &[String]| {
            let quoted: Vec<String> = items.iter().map(|i| format!("`{i}`")).collect();
            match quoted.as_slice() {
                [] => String::new(),
                [one] => one.clone(),
                [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
            }
        };
        let fields_are = if fields.len() == 1 {
            "Its field is"
        } else {
            "Its fields are"
        };
        let methods_are = if methods.len() == 1 {
            "its method is"
        } else {
            "its methods are"
        };
        match (fields.is_empty(), methods.is_empty()) {
            (true, true) => "It has no fields or methods yet.".to_string(),
            (false, true) => format!("{fields_are} {}.", list(&fields)),
            (true, false) => format!("{} {}.", capital(methods_are), list(&methods)),
            (false, false) => format!(
                "{fields_are} {}, and {methods_are} {}.",
                list(&fields),
                list(&methods)
            ),
        }
    }

    /// The mistake for a field or method a module doesn't have.
    pub(super) fn no_such_member(&self, module: &str, name: &str, call: bool) -> String {
        if self.is_ability(module) {
            return self.not_in_ability(module, &lower_first(module), name, call);
        }
        let what = if call { "method" } else { "field or method" };
        let close = self
            .all_fields(module)
            .into_iter()
            .map(|f| f.name)
            .chain(self.chain(module).iter().flat_map(|m| {
                self.modules
                    .get(m)
                    .map(|i| i.methods.keys().cloned().collect::<Vec<_>>())
                    .unwrap_or_default()
            }))
            .find(|known| known.eq_ignore_ascii_case(name) && known != name);
        match close {
            Some(close) => format!(
                "{} has no {what} called `{name}`. Capitals matter in names: did you mean \
                 `{close}`?",
                crate::ast::capital_a(module)
            ),
            // A module the program running the code gives can't be written
            // into, so the way forward is only what it has.
            None if self.is_hosts(module) => format!(
                "{} has no {what} called `{name}`. {} It comes ready-made from the program \
                 running this code, so nothing can be added to it here.",
                crate::ast::capital_a(module),
                self.members_in_words(module),
            ),
            None => format!(
                "{} has no {what} called `{name}`. {} To add one, write it in `{} {module}`.",
                crate::ast::capital_a(module),
                self.members_in_words(module),
                self.kind_word(module)
            ),
        }
    }

    /// Whether `module` is the host's own, written in its library.
    fn is_hosts(&self, module: &str) -> bool {
        self.modules
            .get(module)
            .is_some_and(|m| Some(m.pos.file) == self.host_library)
    }

    /// `module` or `assembly`, as the module was written.
    fn kind_word(&self, module: &str) -> &'static str {
        match self.modules.get(module) {
            Some(m) if m.assembly => "assembly",
            _ => "module",
        }
    }

    /// The module a value is, when it's one.
    pub(super) fn module_of(ty: &Type) -> Option<String> {
        match ty {
            Type::Module(m) => Some(m.to_string()),
            // A `K`: whatever it names fits its bound, so the bound's fields and methods work.
            Type::BlueprintOf(k) => k.bound.as_ref().map(|b| b.to_string()),
            _ => None,
        }
    }

    /// `of.name` without brackets, where `of` is a module: a field, its state, or a method kept
    /// as a value. `None` when `of` isn't a module.
    pub(super) fn module_field(
        &mut self,
        e: &mut Expr,
        name: &str,
        name_pos: Pos,
    ) -> Option<(Type, bool)> {
        let ExprKind::Field { of, .. } = &mut e.kind else {
            return None;
        };
        let mut module = Self::module_of(&of.ty)?;
        if self.method_of(&module, name).is_none() && self.field_of(&module, name).is_none() {
            if let Some(ability) = self.also_can_owner(of, name) {
                of.ty = Type::Module(ability.as_str().into());
                module = ability;
            }
        }
        self.by_name_example(of, &format!(".{name}"));
        if matches!(of.kind, ExprKind::Me) {
            self.member_clash(name, name_pos);
        }
        if let Some(f) = self.field_of(&module, name) {
            self.member_access(of, name, &f.owner, f.private, f.is_static, name_pos);
            let of = std::mem::replace(of, Box::new(Expr::new(ExprKind::Me, e.pos)));
            e.kind = ExprKind::FieldOf {
                of,
                name: name.to_string(),
            };
            return Some((f.ty, true));
        }
        if let Some(sig) = self.method_of(&module, name) {
            let owner = self.method_owner(&module, name).unwrap_or_default();
            self.member_access(of, name, &owner, sig.private, sig.is_static, name_pos);
            let of = std::mem::replace(of, Box::new(Expr::new(ExprKind::Me, e.pos)));
            e.kind = ExprKind::MethodValue {
                of: Some(of),
                name: name.to_string(),
            };
            return Some((method_type(&sig), false));
        }
        let message = if self.is_ability(&module) {
            self.not_in_ability(&module, &shown(of), name, false)
        } else if name == "state" {
            format!(
                "{} has no state of its own. To give it one, write `state: …;` \
                 straight in the module, with the option it starts in.",
                crate::ast::capital_a(&module)
            )
        } else if super::kept::is_kept(name) {
            self.kept_without_state(name, &module)
        } else {
            self.no_such_member(&module, name, false)
        };
        self.by_name_handled(of);
        self.mistakes.add(name_pos, message);
        Some((Type::Unknown, true))
    }

    /// Whether `module` is a single module.
    pub(super) fn is_single(&self, module: &str) -> bool {
        self.modules.get(module).is_some_and(|m| m.single)
    }

    /// The module a method is written in: `module` itself, or one it's built on.
    pub(super) fn method_owner(&self, module: &str, name: &str) -> Option<String> {
        self.chain(module).into_iter().find(|m| {
            self.modules
                .get(m)
                .is_some_and(|i| i.methods.contains_key(name))
        })
    }

    /// The mistake for `static` in a single module.
    fn static_in_single(&mut self, module: &str, name: &str, pos: Pos) {
        self.mistakes.add(
            pos,
            format!(
                "`{module}` is a single module, so there's only one, and everything in it is \
                 shared already: just leave `static` out of `{name}`."
            ),
        );
    }

    /// `of.name`, where `name` is a field or method written in `owner`: a template by its name
    /// reaches only its static ones, a module made from it never reaches them, and a private
    /// one is only for its module's own code (and modules built on it). Each mistake is said
    /// here, except a template used by its name for one of its copies' fields or methods,
    /// which `finish_modules` says once it knows whether anything makes one. A static one is
    /// then reached through the module it's written in, so modules built on it share it.
    pub(super) fn member_access(
        &mut self,
        of: &mut Box<Expr>,
        name: &str,
        owner: &str,
        private: bool,
        is_static: bool,
        pos: Pos,
    ) {
        let by_template = matches!(&of.kind, ExprKind::ModuleName(n) if !self.is_single(n));
        if private && !self.module.as_ref().is_some_and(|m| self.is_like(m, owner)) {
            self.by_name_handled(of);
            self.mistakes.add(
                pos,
                format!(
                    "`{name}` is private to {owner}: only {owner}'s own methods (and modules built \
                     on it with `like`) can use it. Add a method to {owner} that does what you \
                     need."
                ),
            );
            return;
        }
        if is_static {
            self.by_name_handled(of);
            let through_copy = !by_template && !matches!(of.kind, ExprKind::Me);
            if through_copy {
                let lower = lower_first(owner);
                let what = if self.method_of(owner, name).is_some() {
                    format!("method shared by every {lower}, not one of each {lower}'s own")
                } else {
                    format!("value shared by every {lower}, not kept in each one")
                };
                let written = if self.method_of(owner, name).is_some() {
                    format!("{owner}.{name}( … )")
                } else {
                    format!("{owner}.{name}")
                };
                let message = if matches!(of.kind, ExprKind::SelfWord) {
                    // Inside its own code, its name alone works too.
                    let alone = written.trim_start_matches(&format!("{owner}."));
                    format!(
                        "`{name}` is static: one {what}, so it's used with the module's name, \
                         `{written}`, or by its name alone in {owner}'s own code: `{alone}`, \
                         not through `self`."
                    )
                } else {
                    format!(
                        "`{name}` is static: one {what}, so it's used with the module's name: \
                         `{written}`."
                    )
                };
                self.mistakes.add(pos, message);
            }
            if by_template {
                // Kept as written (for `cas info`), its type the module it's written in.
                of.ty = Type::Module(owner.into());
            } else {
                let at = of.pos;
                **of = self.template_by_name(owner, at);
            }
        } else if !by_template && matches!(of.kind, ExprKind::Me) {
            self.static_needs_copy(name, pos);
        }
    }

    /// `base.attack( … )`: the version of `attack` the module running replaced, from the module
    /// it's built on (or further up). `base.init()` runs theirs from inside its own `init`.
    pub(super) fn base_call(&mut self, e: &mut Expr, as_value: bool) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::Tool { name, args, .. } = &mut e.kind else {
            unreachable!("base_call() is only given `base.…( … )`");
        };
        let name = name.clone();
        let mut args = std::mem::take(args);
        let unchecked = |c: &mut Self, args: &mut Vec<crate::ast::Arg>| {
            for arg in args.iter_mut() {
                c.expr(&mut arg.value, None);
            }
            (Type::Unknown, true)
        };
        let Some(module) = self.module.clone() else {
            self.mistakes.add(pos, base_outside());
            return unchecked(self, &mut args);
        };
        let Some(parent) = self.modules.get(&module).and_then(|m| m.like.clone()) else {
            self.mistakes.add(
                pos,
                format!(
                    "`{module}` isn't built on another module, so there's no version of `{name}` \
                     for `base` to run. `base` is for a module written with `like`: \
                     `module {module} like Hero {{ … }}`. To run its own `{name}`, call it by \
                     its name: `{name}( … );`."
                ),
            );
            return unchecked(self, &mut args);
        };
        if let Some((_, what)) = self.in_static.clone() {
            self.mistakes.add(
                pos,
                format!(
                    "`{what}` is static: it belongs to {module}, not to one module made from it, \
                     so it has no `base`. `base` is used in the methods of each one."
                ),
            );
            return unchecked(self, &mut args);
        }
        let mut written_order = Vec::new();
        let mut alongside = false;
        let result = if name == "init" {
            let in_init = self.method.as_ref().is_some_and(|(m, _)| m == "init");
            let has = self
                .chain(&parent)
                .iter()
                .any(|m| self.modules.get(m).is_some_and(|i| i.has_init));
            let message = if !in_init {
                Some(format!(
                    "`base.init()` runs `{parent}`'s `init` from inside `{module}`'s own, which \
                     takes its place, so it goes in `{module}`'s `init`: \
                     `init {{ base.init(); … }}`."
                ))
            } else if !has {
                Some(format!(
                    "`{parent}` has no `init`, so `base.init()` has nothing to run. Take it out."
                ))
            } else if !args.is_empty() {
                Some("`init` takes no values: write `base.init();`.".to_string())
            } else {
                None
            };
            if let Some(message) = message {
                self.mistakes.add(pos, message);
                return unchecked(self, &mut args);
            }
            (Type::Unknown, false)
        } else if matches!(name.as_str(), "update" | "enter" | "exit") {
            self.mistakes.add(
                pos,
                format!(
                    "`base` runs a method or `init`, not `{name}`, which Cas runs by itself. To \
                     share code with `{parent}`'s `{name}`, put it in a method of `{parent}` and \
                     call that from both."
                ),
            );
            return unchecked(self, &mut args);
        } else if let Some(sig) = self.method_of(&parent, &name) {
            if sig.is_static {
                self.mistakes.add(
                    pos,
                    format!(
                        "`{name}` is static, so it's never replaced: call it by its name, \
                         `{name}( … )`, without `base`."
                    ),
                );
                return unchecked(self, &mut args);
            }
            let shown_name = format!("base.{name}");
            let r = self.place_args(
                pos,
                &shown_name,
                &sig,
                &mut args,
                &mut written_order,
                as_value && !sig.is_async,
            );
            if sig.is_async {
                alongside = true;
                (Type::Task, false)
            } else {
                r
            }
        } else {
            let message = if self.field_of(&parent, &name).is_some() {
                base_field(&name)
            } else {
                format!(
                    "`{parent}` has no method called `{name}`, so `base.{name}()` has nothing to \
                     run. `base` runs a method `{module}` replaced: one written in `{parent}` (or \
                     a module it's built on) with the same name."
                )
            };
            self.mistakes.add(pos, message);
            return unchecked(self, &mut args);
        };
        let mut me = Expr::new(ExprKind::Me, pos);
        me.ty = Type::Module(module.as_str().into());
        e.kind = ExprKind::ModuleCall {
            of: Box::new(me),
            name,
            args,
            written_order,
            field: false,
            alongside,
            base: Some(parent),
        };
        result
    }

    /// `base` anywhere but before a method's call: `base.hp`, or `base` on its own.
    pub(super) fn base_misused(&mut self, e: &mut Expr) {
        let message = match &mut e.kind {
            ExprKind::Field { name, .. } => base_field(name),
            _ => base_outside(),
        };
        self.mistakes.add(e.pos, message);
    }

    /// `owner` used by its name, for one of its static fields or methods. A template used by
    /// its name has the type of the module whose static field or method follows it, which may
    /// be one it's built on: `Orc` in `Orc.count` is a `Goblin` when `count` is Goblin's.
    pub(super) fn template_by_name(&self, owner: &str, pos: Pos) -> Expr {
        let mut e = Expr::new(ExprKind::ModuleName(owner.to_string()), pos);
        e.ty = Type::Module(owner.into());
        e
    }

    /// What a field or method named on its own inside a module's code belongs to: the module
    /// running ([`ExprKind::Me`]), or, for a static one, the module it's written in.
    pub(super) fn own_holder(
        &mut self,
        owner: &str,
        is_static: bool,
        name: &str,
        pos: Pos,
    ) -> Expr {
        if is_static {
            return self.template_by_name(owner, pos);
        }
        self.static_needs_copy(name, pos);
        let mut me = Expr::new(ExprKind::Me, pos);
        if let Some(module) = &self.module {
            me.ty = Type::Module(module.as_str().into());
        }
        me
    }

    /// Inside a static method or a static field's starting value, a copy's own field or method
    /// can't be named on its own: there's no copy there.
    pub(super) fn static_needs_copy(&mut self, name: &str, pos: Pos) {
        let Some((method, what)) = self.in_static.clone() else {
            return;
        };
        let module = self.module.clone().unwrap_or_default();
        let lower = lower_first(&module);
        let message = if method {
            format!(
                "`{what}` is static: it belongs to {module}, not to one {lower}, so it has no \
                 `{name}`. Give it {} to work on: `static method {what}({module} {lower})`, \
                 then use `{lower}.{name}`.",
                crate::ast::a(&module).replace('`', "")
            )
        } else {
            format!(
                "`{what}` is static: one value shared by every {lower}, so its starting value \
                 can't use `{name}`, which each {lower} has for itself. Start it with a value \
                 of its own, or with another static one."
            )
        };
        self.mistakes.add(pos, message);
    }

    /// A template used by its name has been dealt with at this use: right, or said already.
    fn by_name_handled(&mut self, of: &Expr) {
        if let ExprKind::ModuleName(module) = &of.kind {
            if let Some(info) = self.modules.get_mut(module) {
                info.by_name.retain(|(p, _)| *p != of.pos);
            }
        }
    }

    /// For a module used by its name, how the same use is written on one made with `new`.
    fn by_name_example(&mut self, of: &Expr, rest: &str) {
        if let ExprKind::ModuleName(module) = &of.kind {
            if let Some(info) = self.modules.get_mut(module) {
                if let Some(last) = info.by_name.iter_mut().rfind(|(p, _)| *p == of.pos) {
                    last.1 = rest.to_string();
                }
            }
        }
    }

    /// `of.name( … )` where `of` is a module: one of its methods, or a field holding a method.
    /// Gives `None` when `of` isn't a module, so it's a tool.
    pub(super) fn module_call(&mut self, e: &mut Expr, as_value: bool) -> Option<(Type, bool)> {
        let pos = e.pos;
        let ExprKind::Tool { of, name, args } = &mut e.kind else {
            return None;
        };
        let mut module = Self::module_of(&of.ty)?;
        let name = name.clone();
        if self.method_of(&module, &name).is_none() && self.field_of(&module, &name).is_none() {
            if let Some(ability) = self.also_can_owner(of, &name) {
                // Looked up as the ability here, for `cas info` too.
                of.ty = Type::Module(ability.as_str().into());
                module = ability;
            }
        }
        self.by_name_example(of, &format!(".{name}()"));
        let shown_name = format!("{}.{name}", shown(of));
        let mut args = std::mem::take(args);
        let mut written_order = Vec::new();
        let mut alongside = false;
        let (result, field) = if let Some(sig) = self.method_of(&module, &name) {
            let owner = self.method_owner(&module, &name).unwrap_or_default();
            self.member_access(of, &name, &owner, sig.private, sig.is_static, pos);
            let r = self.place_args(
                pos,
                &shown_name,
                &sig,
                &mut args,
                &mut written_order,
                as_value && !sig.is_async,
            );
            if sig.is_async {
                alongside = true;
                ((Type::Task, false), false)
            } else {
                (r, false)
            }
        } else if let Some(f) = self.field_of(&module, &name) {
            self.member_access(of, &name, &f.owner, f.private, f.is_static, pos);
            if let Type::Method(mt) = &f.ty {
                if mt.is_async {
                    self.value_args(pos, &shown_name, mt, &mut args, false);
                    alongside = true;
                    ((Type::Task, false), true)
                } else {
                    let r = self.value_args(pos, &shown_name, mt, &mut args, as_value);
                    (r, true)
                }
            } else {
                for arg in args.iter_mut() {
                    self.expr(&mut arg.value, None);
                }
                self.mistakes.add(
                    pos,
                    format!(
                        "`{shown_name}` is a field, not a method, so it can't be called with \
                         `( )`. To use its value, write it without brackets: `{shown_name}`."
                    ),
                );
                ((Type::Unknown, true), false)
            }
        } else {
            for arg in args.iter_mut() {
                self.expr(&mut arg.value, None);
            }
            let message = if self.is_ability(&module) {
                self.not_in_ability(&module, &shown(of), &name, true)
            } else {
                self.no_such_member(&module, &name, true)
            };
            self.by_name_handled(of);
            self.mistakes.add(pos, message);
            ((Type::Unknown, true), false)
        };
        let of = std::mem::replace(of, Box::new(Expr::new(ExprKind::Me, pos)));
        e.kind = ExprKind::ModuleCall {
            of,
            name,
            args,
            written_order,
            field,
            alongside,
            base: None,
        };
        Some(result)
    }

    /// `new Dog { name: "Bo" }`
    pub(super) fn new_module(&mut self, e: &mut Expr, expect: Option<Type>) -> (Type, bool) {
        let ExprKind::New {
            module,
            module_pos,
            fields,
            kind,
        } = &mut e.kind
        else {
            unreachable!("new_module() is only given `new`");
        };
        // `new (Goblin)`: the module's name, in brackets.
        if let Some(ExprKind::Brackets(inner)) = kind.as_ref().map(|k| &k.kind) {
            if let ExprKind::Name(n) = &inner.kind {
                if self.modules.contains_key(n) {
                    *module = n.clone();
                    *module_pos = inner.pos;
                    *kind = None;
                }
            }
        }
        // `new k`: a name that isn't a module's, but a value's, holds a blueprint (decision 175).
        if kind.is_none()
            && !self.modules.contains_key(module.as_str())
            && matches!(
                self.find(module),
                Found::Var(_) | Found::Field(_) | Found::TooEarly(_)
            )
        {
            *kind = Some(Box::new(Expr::new(
                ExprKind::Name(module.clone()),
                *module_pos,
            )));
        }
        if kind.is_some() {
            return self.new_from_kind(e);
        }
        if self
            .modules
            .get(module.as_str())
            .is_some_and(|m| !m.takes.is_empty())
        {
            match self.filled_to_make(module, expect.as_ref()) {
                Some(filled) => *module = filled,
                None => {
                    let message = self.new_needs_type(module);
                    self.mistakes.add(*module_pos, message);
                    for (_, _, value) in fields.iter_mut() {
                        self.expr(value, None);
                    }
                    return (Type::Unknown, false);
                }
            }
        }
        let (module, module_pos) = (module.clone(), *module_pos);
        if !self.modules.contains_key(&module) {
            let message = if self.states.contains_key(&module) {
                format!(
                    "`{module}` is a state, and `new` makes modules. A state's options are \
                     written with a `.`: `{}`.",
                    self.first_option(&module)
                )
            } else if self.data.contains_key(&module) {
                format!(
                    "`{module}` is a data block, and `new` makes modules. A data block's values \
                     are written in braces, without `new`: `{module} kept: {};`.",
                    self.data_example(&module)
                )
            } else {
                match self
                    .modules
                    .keys()
                    .find(|m| m.eq_ignore_ascii_case(&module))
                {
                    Some(close) => format!(
                        "Cas doesn't know a module called `{module}`. Capitals matter in names: \
                         did you mean `{close}`?"
                    ),
                    None => format!(
                        "Cas doesn't know a module called `{module}`. Make it, with its fields: \
                         `module {module} {{ int hp: 10; }}`."
                    ),
                }
            };
            self.mistakes.add(module_pos, message);
            for (_, _, value) in fields.iter_mut() {
                self.expr(value, None);
            }
            return (Type::Unknown, false);
        }
        if self.is_ability(&module) {
            let example = match self.module_that_can(&module) {
                Some(m) => format!("`new {m}`"),
                None => format!("`module Crate can {module} {{ … }}`, then `new Crate`"),
            };
            self.mistakes.add(
                module_pos,
                format!(
                    "`{module}` is an ability: a list of methods a module promises to have, so \
                     there's nothing in it to make. Make a module that can `{module}`: \
                     {example}."
                ),
            );
            for (_, _, value) in fields.iter_mut() {
                self.expr(value, None);
            }
            return (Type::Module(module.as_str().into()), false);
        }
        if self.is_single(&module) {
            let example = self.single_example(&module);
            self.mistakes.add(
                module_pos,
                format!(
                    "`{module}` is a single module: there's only one, {example}. To make \
                     many, take out `single`."
                ),
            );
            for (_, _, value) in fields.iter_mut() {
                self.expr(value, None);
            }
            return (Type::Module(module.as_str().into()), false);
        }
        let info = self.modules.get_mut(&module).unwrap();
        if info.made.as_ref().is_none_or(|(p, _)| *p > e.pos) {
            info.made = Some((e.pos, format!("`new {module}` makes one")));
        }
        let shown_new = format!("new {module}");
        self.new_fields(&module, &shown_new, fields);
        (Type::Module(module.as_str().into()), false)
    }

    /// The fields given in braces with `new`, checked against `module`'s: `shown_new` is how
    /// the `new` is written, for messages.
    pub(super) fn new_fields(
        &mut self,
        module: &str,
        shown_new: &str,
        fields: &mut [(String, Pos, Expr)],
    ) {
        let module = module.to_string();
        let mut seen: Vec<(String, Pos)> = Vec::new();
        for (name, at, value) in fields.iter_mut() {
            let field = self.field_of(&module, name);
            let expect = field.as_ref().map(|f| f.ty.clone());
            self.expr(value, expect);
            self.not_a_range(value);
            let message = match &field {
                _ if seen.iter().any(|(n, _)| n == name) => Some(format!(
                    "`{name}` is set twice in this `{shown_new} {{ … }}`. Set each field once."
                )),
                None if name == "state" => Some(format!(
                    "{} has no state of its own to set; and a module always starts \
                     in the state written in it.",
                    crate::ast::capital_a(&module)
                )),
                None => Some(
                    self.no_such_member(&module, name, false)
                        .replace("field or method", "field"),
                ),
                Some(f) if f.kept => Some(self.kept_set(name, name, &module)),
                Some(f) if f.is_static => Some(format!(
                    "`{name}` is static: one value shared by every {}, so `new` doesn't give it. \
                     Set it on its own, with the module's name: `{}.{name}: {};`.",
                    lower_first(&f.owner),
                    f.owner,
                    shown(value)
                )),
                Some(f)
                    if f.private
                        && !self
                            .module
                            .as_ref()
                            .is_some_and(|m| self.is_like(m, &f.owner)) =>
                {
                    Some(format!(
                        "`{name}` is private to {0}: only {0}'s own methods (and modules built on \
                         it with `like`) can use it, so `new` can't give it here. Leave it out, \
                         or add a method to {0} that sets it.",
                        f.owner
                    ))
                }
                Some(f) if f.state => {
                    let fix = match self.state_fix(&module, value) {
                        StateFix::Call(method) => format!(
                            "after making it, call its `{method}()`, which changes it to `{}`",
                            shown(value)
                        ),
                        StateFix::Write { method, call } => format!(
                            "give `{module}` a method that changes it, `{method}`, and call \
                             `{call}` after making it"
                        ),
                    };
                    Some(format!(
                        "A module starts in the state written in it, and only its own \
                         methods change it. Leave out `state: {}` here: {fix}.",
                        shown(value)
                    ))
                }
                Some(f) if f.part => Some(format!(
                    "`{name}` is a part of `{module}`, made along with it, so `new` doesn't give \
                     it. Leave it out: each new `{module}` comes with its own `{name}`."
                )),
                Some(f) => {
                    let ty = f.ty.clone();
                    self.fit(&ty, value, &format!("`{name}`"));
                    None
                }
            };
            if let Some(message) = message {
                self.mistakes.add(*at, message);
            }
            seen.push((name.clone(), *at));
        }
    }

    /// How to change `module`'s state to `value` from outside it, for a mistake: the method
    /// of its own that already does it, or one to write.
    pub(super) fn state_fix(&self, module: &str, value: &Expr) -> StateFix {
        let wanted = shown(value);
        let option = match &value.kind {
            ExprKind::StateOption { path, .. } => Some(path.rsplit('.').next().unwrap_or(path)),
            _ => None,
        };
        let changers = || {
            self.chain(module)
                .into_iter()
                .filter_map(|m| self.modules.get(&m))
                .flat_map(|info| info.state_changers.iter())
                .collect::<Vec<_>>()
        };
        if option.is_some() {
            if let Some(c) = changers().into_iter().find(|c| {
                !c.needs_values
                    && !c.is_static
                    && (!c.private || self.inside_module(&c.owner))
                    && c.sets.iter().any(|set| same_option(set, &wanted, value))
            }) {
                return StateFix::Call(c.name.clone());
            }
        }
        let state = match &value.ty {
            Type::State(state) => state.to_string(),
            _ => self
                .field_of(module, "state")
                .map(|f| f.ty.word())
                .unwrap_or_default(),
        };
        match option {
            Some(option) => {
                let mut chars = option.chars();
                let lower: String = chars
                    .next()
                    .map(|c| c.to_lowercase().chain(chars).collect())
                    .unwrap_or_default();
                let free = |name: &str| {
                    !crate::words::is_cas_word(name)
                        && !self
                            .chain(module)
                            .iter()
                            .filter_map(|m| self.modules.get(m))
                            .any(|m| {
                                m.methods.contains_key(name)
                                    || m.fields.iter().any(|f| f.name == name)
                            })
                };
                let name = if free(&lower) {
                    lower
                } else {
                    let mut n = format!("changeTo{option}");
                    let mut i = 2;
                    while !free(&n) {
                        n = format!("changeTo{option}{i}");
                        i += 1;
                    }
                    n
                };
                StateFix::Write {
                    method: format!("method {name}() {{ state: {wanted}; }}"),
                    call: format!("{name}()"),
                }
            }
            None => StateFix::Write {
                method: format!("method changeTo({state} next) {{ state: next; }}"),
                call: format!("changeTo({wanted})"),
            },
        }
    }

    /// `hero like Wizard`
    pub(super) fn like(&mut self, e: &mut Expr) -> (Type, bool) {
        let ExprKind::Like {
            value,
            module,
            module_pos,
            can,
            kind,
        } = &mut e.kind
        else {
            unreachable!("like() is only given `like`");
        };
        self.expr(value, None);
        if *can {
            return self.can_question(value, module, *module_pos);
        }
        if !self.modules.contains_key(module.as_str())
            && self.like_kind(value, module, *module_pos).is_some()
        {
            // `is c like K?`: K holds a kind, worked out while running.
            *kind = true;
            return (Type::Bool, false);
        }
        if self.is_ability(module) {
            self.mistakes.add(
                *module_pos,
                format!(
                    "`{module}` is an ability, and `like` asks what a module really is. To ask \
                     whether it has the ability, write `can`: `is {} can {module}? then {{ … }}`.",
                    shown(value)
                ),
            );
            return (Type::Bool, false);
        }
        if !self.modules.contains_key(module.as_str()) {
            let message = if self.states.contains_key(module.as_str()) {
                format!(
                    "`{module}` is a state, and `like` asks about modules. To ask about an \
                     option, write `{} in {}`.",
                    shown(value),
                    self.first_option(module)
                )
            } else if self.data.contains_key(module.as_str()) {
                format!(
                    "`{module}` is a data block, and `like` asks about modules. A data block's \
                     type is known before running; to compare its values, use `==`: \
                     `{} == {}`.",
                    shown(value),
                    self.data_example(module)
                )
            } else {
                format!(
                    "Cas doesn't know a module called `{module}`. `like` asks what a module \
                     really is: `is hero like Wizard? then {{ … }}`."
                )
            };
            self.mistakes.add(*module_pos, message);
            return (Type::Bool, false);
        }
        match &value.ty {
            Type::Module(has) if self.is_ability(has) => {
                if !self.some_can(module, has) {
                    self.mistakes.add(
                        value.pos,
                        format!(
                            "`{}` is {}, an ability, and no `{module}` (nor any module built on \
                             one) can `{has}`, so it can never be {}. Ask about a module that \
                             can `{has}`, or write `can {has}` after `{module}`'s name: \
                             `module {module} can {has} {{ … }}`.",
                            shown(value),
                            crate::ast::a(has),
                            crate::ast::a(module)
                        ),
                    );
                }
            }
            Type::Module(has) => {
                if !self.is_like(module, has) && !self.is_like(has, module) {
                    self.mistakes.add(
                        value.pos,
                        format!(
                            "`{}` is {}, and {} can never be {}: neither \
                             is built on the other. Ask about a module built on `{has}`, or \
                             build `{module}` on it: `module {module} like {has}`.",
                            shown(value),
                            crate::ast::a(has),
                            crate::ast::a(has),
                            crate::ast::a(module)
                        ),
                    );
                }
            }
            Type::Unknown => {}
            // A type a module takes, with a limit: always a module, so it can be asked.
            Type::BlueprintOf(k) if k.bound.is_some() => {}
            Type::BlueprintOf(k) if k.given => {
                self.mistakes.add(
                    value.pos,
                    format!(
                        "`like` asks what a module really is, and `{}` is a `{}`, which could be \
                         any type, like `int`. Give `{}` a limit, so it's always a module: \
                         `module {}({} like Card)`.",
                        shown(value),
                        k.name,
                        k.name,
                        self.module.clone().unwrap_or_else(|| "Pool".to_string()),
                        k.name
                    ),
                );
            }
            other => {
                self.mistakes.add(
                    value.pos,
                    format!(
                        "`like` asks what a module really is, and `{}` is {}. Ask it about a \
                         module: `is hero like {module}? then {{ … }}`.",
                        shown(value),
                        other.plain()
                    ),
                );
            }
        }
        (Type::Bool, false)
    }

    /// `thing can Hittable`: whether a module has an ability.
    fn can_question(&mut self, value: &Expr, ability: &str, at: Pos) -> (Type, bool) {
        if !self.is_ability(ability) {
            let message = if self.modules.contains_key(ability) {
                format!(
                    "`{ability}` is a module, and `can` asks about abilities. To ask what a \
                     module really is, write `like`: `is {} like {ability}? then {{ … }}`.",
                    shown(value)
                )
            } else {
                let close = self
                    .modules
                    .iter()
                    .filter(|(_, m)| m.ability)
                    .map(|(n, _)| n)
                    .find(|n| n.eq_ignore_ascii_case(ability));
                match close {
                    Some(close) => format!(
                        "Cas doesn't know an ability called `{ability}`. Capitals matter in \
                         names: did you mean `{close}`?"
                    ),
                    None => format!(
                        "Cas doesn't know an ability called `{ability}`. `can` asks whether a \
                         module has an ability: `is thing can Hittable? then {{ … }}`, with \
                         `ability Hittable {{ … }}` written at the top of a file."
                    ),
                }
            };
            self.mistakes.add(at, message);
            return (Type::Bool, false);
        }
        match &value.ty {
            Type::Module(_) | Type::Unknown => {}
            other => {
                self.mistakes.add(
                    value.pos,
                    format!(
                        "`can` asks whether a module has an ability, and `{}` is {}. Ask it \
                         about a module: `is thing can {ability}? then {{ … }}`.",
                        shown(value),
                        other.plain()
                    ),
                );
            }
        }
        (Type::Bool, false)
    }

    /// `destroy goblin;`
    pub(super) fn destroy(&mut self, value: &mut Expr) {
        self.expr(value, None);
        match &value.ty {
            Type::Module(_) | Type::Unknown => {}
            Type::Nothing => self.mistakes.add(
                value.pos,
                "`destroy` removes a module from the game, and `nothing` isn't one. Name the \
                 module to remove, like `destroy goblin;`.",
            ),
            other => {
                let s = shown(value);
                let fix = match value.kind {
                    ExprKind::Name(_) | ExprKind::FieldOf { .. } => {
                        format!("To empty `{s}`, give it `nothing`: `{s}: nothing;`.")
                    }
                    _ => "Name the module to remove, like `destroy goblin;`.".to_string(),
                };
                self.mistakes.add(
                    value.pos,
                    format!(
                        "`destroy` removes a module from the game, and `{s}` is {}. {fix}",
                        other.plain()
                    ),
                );
            }
        }
    }

    /// A module at the top of the file: its fields' starting values and its methods' insides.
    pub(super) fn module_statement(&mut self, d: &mut ModuleDef) {
        if !self.scopes.is_empty() || self.method.is_some() {
            self.mistakes.add(
                d.pos,
                format!(
                    "A module is written at the top of the file, not inside a block or method: \
                     move `module {} {{ … }}` out to the top.",
                    d.name
                ),
            );
            return;
        }
        if !self.is_module(&d.name) {
            return;
        }
        let outer = self.module.replace(d.name.clone());
        let own_kinds = self.own_kinds(d);
        let outer_kinds = std::mem::replace(&mut self.kind_params, own_kinds);
        if let Some(has) = &mut d.has {
            // Starting values are worked out in order as each one is made, like a method's
            // code: they can use what's at the top of the file, and the fields above them.
            let outer_method = self
                .method
                .replace(("a field's starting value".to_string(), None));
            let outer_place = std::mem::replace(&mut self.place, super::time::Place::Init);
            for f in &mut has.fields {
                let Some(value) = &mut f.value else { continue };
                self.in_static = f.is_static.then(|| (false, f.name.clone()));
                self.expr(value, Some(f.ty.clone()));
                self.in_static = None;
                self.not_a_range(value);
                let ty = f.ty.clone();
                self.fit(&ty, value, &format!("`{}`", f.name));
                self.field_hints(f);
            }
            self.place = outer_place;
            self.method = outer_method;
        }
        if let Some((_, body)) = &mut d.init {
            self.code_block("init", super::time::Place::Init, body);
        }
        for m in &mut d.methods {
            self.in_static = m.is_static.then(|| (true, m.name.clone()));
            self.method(m);
            self.in_static = None;
        }
        self.module_reactions(d);
        self.module = outer;
        self.kind_params = outer_kinds;
    }

    /// A single module is made before the first line of the file runs, and static fields get
    /// their values before that: a mistake for a variable from the top of the file read there,
    /// unless it's ready by then ([`crate::ast::ready_locks`]). Blocks made on the spot are left
    /// alone, since they may run later.
    pub(super) fn before_the_top(&mut self, name: &str, pos: Pos) {
        if self.place != super::time::Place::Init
            || self.scopes.iter().any(|s| s.contains_key(name))
        {
            return;
        }
        let Some(module) = self.module.clone() else {
            return;
        };
        let Some((at, why)) = self.not_ready.get(name).cloned() else {
            return;
        };
        let (early, shared) = match &self.in_static {
            Some((false, field)) => (
                format!(
                    "`{field}` is static, so it gets its value before the first line of the \
                     file runs"
                ),
                "static ",
            ),
            None if self.modules.get(&module).is_some_and(|m| m.single) => (
                format!(
                    "`{module}` is single, so it's made before the first line of the file runs"
                ),
                "",
            ),
            _ => return,
        };
        // Once for each: the fix is the same however often it's read.
        if !self
            .said_not_ready
            .insert((module.clone(), name.to_string()))
        {
            return;
        }
        let place = if at.file == pos.file {
            format!("on line {}", at.line)
        } else {
            format!("on line {} of the file it comes from", at.line)
        };
        let line = self.written(at);
        // Kept short: a long value is left out.
        let line = line.filter(|l| l.chars().count() <= 60);
        let inside = match &line {
            Some(line) => format!(" (`{shared}{line};`)"),
            None => String::new(),
        };
        let mut message =
            format!("`{name}` has no value here yet: {early}, and `{name}` is made {place}.");
        if let Unready::Lock { why, .. } = &why {
            message.push_str(&format!(
                " A `lock` is ready by then only when its value is worked out from numbers and \
                 other such locks, like `lock int size: tile * 4;`, and {why}."
            ));
        }
        message.push_str(&format!(
            " Make it a {shared}field of `{module}` instead{inside}, above what uses it, and \
             write `{module}.{name}` outside `{module}`."
        ));
        match &why {
            Unready::Lockable => {
                let locked = match &line {
                    Some(line) => format!(": `lock {line};`."),
                    None => ".".to_string(),
                };
                message.push_str(&format!(
                    " Or, if it never changes, write `lock` in front of it where it is{locked}"
                ));
            }
            Unready::Lock {
                also: Some((other, other_at)),
                ..
            } => {
                let place = if other_at.file == pos.file {
                    format!("line {}", other_at.line)
                } else {
                    format!("line {} of the file it's made in", other_at.line)
                };
                message.push_str(&format!(
                    " Or, if `{other}` never changes, write `lock` in front of it too, on \
                     {place}."
                ));
            }
            _ => {}
        }
        self.mistakes.add(pos, message);
    }

    /// Inside a module's methods, a name that's both one of its fields or methods and
    /// something at the top of the file would mean both: a mistake where it's used.
    pub(super) fn member_clash(&mut self, name: &str, pos: Pos) {
        let Some(module) = self.module.clone() else {
            return;
        };
        let Some((what, at)) = self.member(name) else {
            return;
        };
        if let Some((top, top_at)) = self.named_at_top(name) {
            let what = what.trim_start_matches("a ");
            self.mistakes.add(
                pos,
                format!(
                    "Inside `{module}`'s methods, `{name}` could mean its {what} (line {}) or \
                     {top} at the top of the file (line {}). Give one of them another name.",
                    at.line, top_at.line
                ),
            );
        }
    }

    /// After everything is checked: a template used by its name, other than for its static
    /// fields and methods, is a mistake at every use, its fix saying whether something makes
    /// one already.
    pub(super) fn finish_modules(&mut self, _program: &mut Program) {
        let mut found = Vec::new();
        for (name, info) in &self.modules {
            for (pos, rest) in &info.by_name {
                let lower = lower_first(name);
                let then = if rest.is_empty() {
                    String::new()
                } else {
                    format!(", then `{lower}{rest}`")
                };
                let message = match &info.made {
                    Some((made_at, how)) => format!(
                        "`{name}` is a template, since {how} (line {}), so it can't be used by \
                         its name. Make one and use that: `{name} {lower}: new {name};`{then}.",
                        made_at.line
                    ),
                    None => format!(
                        "`{name}` is a template: make one with `new {name}` \
                         (`{name} {lower}: new {name};`{then}), or write `single module {name}` \
                         if there's only ever one, to use it by its name."
                    ),
                };
                found.push((*pos, message));
            }
        }
        found.sort();
        for (pos, message) in found {
            self.mistakes.add(pos, message);
        }
    }

    /// The fix for `Game: 3;`, where `module` is a module: how to change one of its fields,
    /// named for real when it has one the code here may change.
    pub(super) fn module_set_fix(&self, module: &str) -> String {
        let single = self.is_single(module);
        let inside = self.inside_module(module);
        let settable = |by_name: bool| {
            self.all_fields(module).into_iter().find(|f| {
                !f.state
                    && !f.kept
                    && !f.lock
                    && !f.part
                    && (inside || !f.private)
                    && (!by_name || single || f.is_static)
            })
        };
        if let Some(f) = settable(true) {
            return format!(
                "To change one of its fields, name the field after a `.`: `{module}.{}: …;`.",
                f.name
            );
        }
        if let Some(f) = settable(false).filter(|_| !single) {
            let lower = lower_first(module);
            return format!(
                "To change a field, make one from it and change the field there: \
                 `{module} {lower}: new {module};`, then `{lower}.{}: …;`.",
                f.name
            );
        }
        let field = if single {
            "int count: 0;"
        } else {
            "static int count: 0;"
        };
        format!(
            "To keep a value in it, give it a field, like `{field}`, and set that: \
             `{module}.count: …;`."
        )
    }

    /// How a single module is used by its name, for a mistake: one of its own methods called,
    /// or one of its fields, that the code here may use. With neither, no name is made up.
    fn single_example(&self, module: &str) -> String {
        let as_itself = format!("used by its name, as `{module}` itself");
        let Some(info) = self.modules.get(module) else {
            return as_itself;
        };
        let inside = self.inside_module(module);
        let mut methods: Vec<(&String, &Signature)> = info
            .methods
            .iter()
            .filter(|(_, sig)| inside || !sig.private)
            .collect();
        methods.sort_by_key(|(_, sig)| sig.pos);
        if let Some((name, sig)) = methods.first() {
            let needs = sig.params.iter().any(|(_, _, d)| d.is_none());
            let needs = if needs { " … " } else { "" };
            return format!("used by its name: `{module}.{name}({needs});`");
        }
        match info
            .fields
            .iter()
            .find(|f| !f.state && (inside || !f.private))
        {
            Some(f) => format!("used by its name: `print({module}.{});`", f.name),
            None => as_itself,
        }
    }
}

/// The mistake for `base.hp`: fields are never replaced.
fn base_field(name: &str) -> String {
    format!(
        "`base` runs the version of a method this module replaced, and fields are never \
         replaced, so `{name}` is used by its name alone: `{name}`, not `base.{name}`."
    )
}

/// The mistake for `base` where it means nothing.
fn base_outside() -> String {
    "`base` runs the version of a method that a module built on another replaced, so it's used \
     inside the methods of a module written with `like`: \
     `module Wizard like Hero { method attack() { base.attack(); … } }`."
        .to_string()
}

/// A name with a small first letter: `goblin` for `Goblin`.
pub(super) fn lower_first(name: &str) -> String {
    let mut letters = name.chars();
    match letters.next() {
        Some(first) => first.to_lowercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// A module's name with "a" or "an" in front: "a `Tree`", "an `Egg`".
fn a_or_an(name: &str) -> String {
    let an = name.starts_with(|c: char| "AEIOUaeiou".contains(c));
    format!("{} `{name}`", if an { "an" } else { "a" })
}

/// A text with a capital first letter.
fn capital(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// A method's head, for the checker.
pub(super) fn signature_of(m: &crate::ast::Method) -> Signature {
    Signature {
        pos: m.name_pos,
        gives: m.gives.as_ref().map(|(ty, _)| ty.clone()),
        params: m
            .params
            .iter()
            .map(|p| (p.name.clone(), p.ty.clone(), p.default.clone()))
            .collect(),
        is_async: m.is_async,
        private: m.private,
        is_static: m.is_static,
    }
}

/// Whether two methods take the same values (names, types and defaults) and give back the
/// same type, so one can replace the other.
pub(super) fn same_head(a: &Signature, b: &Signature) -> bool {
    a.is_async == b.is_async
        && a.private == b.private
        && a.gives == b.gives
        && a.params.len() == b.params.len()
        && a.params.iter().zip(&b.params).all(|(x, y)| {
            x.0 == y.0 && x.1 == y.1 && x.2.as_ref().map(shown) == y.2.as_ref().map(shown)
        })
}

/// A method's head as written: `method int hit(int damage: 1)`.
pub(super) fn head(name: &str, s: &Signature) -> String {
    let params: Vec<String> = s
        .params
        .iter()
        .map(|(n, t, d)| match d {
            Some(d) => format!("{} {n}: {}", t.word(), shown(d)),
            None => format!("{} {n}", t.word()),
        })
        .collect();
    let mark = match (s.private, s.is_async) {
        (true, true) => "private async ",
        (true, false) => "private ",
        (false, true) => "async ",
        (false, false) => "",
    };
    match &s.gives {
        Some(t) => format!("{mark}method {} {name}({})", t.word(), params.join(", ")),
        None => format!("{mark}method {name}({})", params.join(", ")),
    }
}

/// Whether statements change the module's own state anywhere (`state: …;`).
fn changes_state(statements: &[Statement]) -> bool {
    statements.iter().any(|s| match s {
        Statement::Set { name, .. } => name == "state",
        Statement::Question {
            asks, otherwise, ..
        } => {
            asks.iter().any(|(_, b)| changes_state(&b.statements))
                || otherwise
                    .as_ref()
                    .is_some_and(|b| changes_state(&b.statements))
        }
        Statement::Loop { body, .. } => changes_state(&body.statements),
        Statement::Check { whens, .. } => whens.iter().any(|w| changes_state(&w.body.statements)),
        Statement::Choose { .. } => s
            .choose_blocks()
            .iter()
            .any(|b| changes_state(&b.statements)),
        _ => false,
    })
}

/// Every option a method's statements set its own state to, as written: `DoorState.Open`.
/// Whether `set`, an option a method sets the state to as written (`Mood.Busy` or `Busy`), is
/// `value`'s option, shown as `wanted`, however each is written.
fn same_option(set: &str, wanted: &str, value: &Expr) -> bool {
    match &value.kind {
        ExprKind::StateOption { state, path, .. } => {
            set == path || *set == format!("{state}.{path}")
        }
        _ => set == wanted,
    }
}

fn options_set(statements: &[Statement], sets: &mut Vec<String>) {
    for s in statements {
        match s {
            Statement::Set { name, value, .. } if name == "state" => sets.push(shown(value)),
            Statement::Question {
                asks, otherwise, ..
            } => {
                for (_, b) in asks {
                    options_set(&b.statements, sets);
                }
                if let Some(b) = otherwise {
                    options_set(&b.statements, sets);
                }
            }
            Statement::Loop { body, .. } => options_set(&body.statements, sets),
            Statement::Check { whens, .. } => {
                for w in whens {
                    options_set(&w.body.statements, sets);
                }
            }
            Statement::Choose { .. } => {
                for b in s.choose_blocks() {
                    options_set(&b.statements, sets);
                }
            }
            _ => {}
        }
    }
}

/// A method that changes its module's state.
pub struct StateChanger {
    pub name: String,
    /// The options it sets the state to, as written: `DoorState.Open`.
    pub sets: Vec<String>,
    /// Whether a call must give it values, having some without a default.
    pub needs_values: bool,
    /// Marked `private`, so only code inside `owner` (or built on it) may call it.
    pub private: bool,
    /// Marked `static`, so it belongs to the template, not to the one whose state changes.
    pub is_static: bool,
    /// The module it's written in.
    pub owner: String,
}

/// How a mistake suggests changing a module's state from outside it.
pub(super) enum StateFix {
    /// Call this method of its own, which already changes it to that option.
    Call(String),
    /// Write this method in the module, then call it like this.
    Write { method: String, call: String },
}

/// A block made on the spot's values, as variables inside it.
pub(super) fn block_vars(params: &[Param]) -> Vec<(String, super::Var)> {
    params
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                super::Var {
                    ty: p.ty.clone(),
                    pos: p.pos,
                    lock: false,
                    maybe_nothing: true,
                    counter: false,
                },
            )
        })
        .collect()
}

/// Why a variable at the top of a program isn't ready before single modules are made
/// ([`crate::ast::ready_locks`]), for the mistake when one reads it there.
#[derive(Clone)]
pub(super) enum Unready {
    /// Not a `lock`, but writing `lock` in front of it would make it ready.
    Lockable,
    /// Not a `lock`, and `lock` alone wouldn't make it ready.
    Other,
    /// A `lock` whose value isn't worked out from numbers and ready locks: why, in words that
    /// follow "and", and another variable that would help if it were a `lock`, with where it's
    /// made.
    Lock {
        why: String,
        also: Option<(String, Pos)>,
    },
}

/// Every variable at the top of a program that isn't ready before single modules are made, by
/// its name, with why.
pub(super) fn unready(statements: &[Statement]) -> HashMap<String, Unready> {
    let ready = crate::ast::ready_locks(statements);
    let ready_names: HashSet<&str> = ready.iter().map(|d| d.name.as_str()).collect();
    let numbers: HashSet<&str> = ready
        .iter()
        .filter(|d| holds_number(&d.value))
        .map(|d| d.name.as_str())
        .collect();
    let mut tops: HashMap<&str, &Declare> = HashMap::new();
    for s in statements {
        if let Statement::Declare(d) = s {
            tops.entry(d.name.as_str()).or_insert(d);
        }
    }
    let lockable = |d: &Declare| {
        let mut names = Vec::new();
        is_plain(&d.value)
            || is_sum(&d.value, &mut names) && names.iter().all(|n| numbers.contains(n))
    };
    let mut out = HashMap::new();
    for d in tops.values() {
        if ready_names.contains(d.name.as_str()) {
            continue;
        }
        let why = if !d.lock {
            if lockable(d) {
                Unready::Lockable
            } else {
                Unready::Other
            }
        } else {
            let name = &d.name;
            let mut names = Vec::new();
            let mut also = None;
            let why = if !is_sum(&d.value, &mut names) {
                let e = not_a_sum(&d.value);
                match &e.kind {
                    ExprKind::Text(_) => {
                        format!("`{name}` joins text, but only numbers can be worked out like that")
                    }
                    ExprKind::Template(_) => format!(
                        "`{name}` is text with values in it, which is only worked out once the \
                         program runs"
                    ),
                    ExprKind::Bool(_) => format!(
                        "`{name}` works with `true` or `false`, but only numbers can be worked \
                         out like that"
                    ),
                    ExprKind::List(_) => {
                        format!("`{name}` holds a list, which is only made once the program runs")
                    }
                    ExprKind::Binary { .. } | ExprKind::Unary { .. } => format!(
                        "`{name}` uses `{}`, which isn't numbers joined with `+`, `-`, `*`, `/` \
                         or `%`",
                        shown(e)
                    ),
                    _ => format!(
                        "`{name}` uses `{}`, which is only worked out once the program runs",
                        shown(e)
                    ),
                }
            } else {
                match names.iter().find(|n| !numbers.contains(*n)) {
                    Some(&other) if other == name => format!("`{name}` uses itself"),
                    Some(&other) => match tops.get(other) {
                        None => format!(
                            "`{name}` uses `{other}`, which is only known once the program runs"
                        ),
                        Some(t) if !t.lock => {
                            if lockable(t) {
                                also = Some((other.to_string(), t.pos));
                            }
                            format!("`{name}` uses `{other}`, which isn't a `lock`")
                        }
                        Some(_) if ready_names.contains(other) => {
                            format!("`{name}` uses `{other}`, which isn't a number")
                        }
                        Some(t) => {
                            let mut theirs = Vec::new();
                            is_sum(&t.value, &mut theirs);
                            if theirs.contains(&name.as_str()) {
                                format!(
                                    "`{name}` uses `{other}`, which uses `{name}` in turn, so \
                                     neither can be worked out first"
                                )
                            } else {
                                format!("`{name}` uses `{other}`, a `lock` that isn't ready either")
                            }
                        }
                    },
                    None => format!("`{name}` uses a `lock` that isn't ready either"),
                }
            };
            Unready::Lock { why, also }
        };
        out.insert(d.name.clone(), why);
    }
    out
}

/// The first part of a value that keeps it from being worked out from numbers and names with
/// `+`, `-`, `*`, `/` and `%` ([`crate::ast::is_sum`]): the value itself if nothing inside it
/// is to blame.
fn not_a_sum(e: &Expr) -> &Expr {
    let mut names = Vec::new();
    match &e.kind {
        ExprKind::Brackets(inner) | ExprKind::ToBig(inner) => not_a_sum(inner),
        ExprKind::Unary { sign: "-", value } => not_a_sum(value),
        ExprKind::Binary {
            sign: "+" | "-" | "*" | "/" | "%",
            left,
            right,
        } => {
            if !is_sum(left, &mut names) {
                not_a_sum(left)
            } else if !is_sum(right, &mut names) {
                not_a_sum(right)
            } else {
                e
            }
        }
        _ => e,
    }
}
