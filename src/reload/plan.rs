//! What a reload does, worked out by comparing the program running with the new one: what the
//! runtime is told to do (see `reload.luau`), and what the editor is told happened.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::shape::{ModuleShape, Place, Shape, TopKind};

/// What happened to one thing, for the editor: its name as written, where it's written, and
/// what happened, in plain words.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub place: Place,
    pub message: String,
}

/// What a reload did, sorted as the editor is told it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// New or changed code and things: from the next frame, the new code runs.
    pub changed: Vec<Entry>,
    /// Values kept as they were.
    pub kept: Vec<Entry>,
    /// Values given their starting value again, or swapped for another (an option taken out).
    pub reset: Vec<Entry>,
    /// Things taken out.
    pub dropped: Vec<Entry>,
    /// Links the host made (`Hosted::link`) whose event or method no longer fit, so they were
    /// cut: which, and why, in the words `Hosted::link` refuses them with.
    pub links: Vec<LinkDropped>,
}

/// A link made by the host, by the number [`crate::host::Hosted::link`] gave it (`cas::host`
/// with the `run` feature).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LinkId(pub u64);

/// A link the host made that a reload cut, as its event or method no longer fit.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkDropped {
    pub id: LinkId,
    /// Why, in the words [`crate::host::Hosted::link`] would refuse it with now.
    pub message: String,
}

impl Report {
    /// The whole reload in one line.
    pub fn summary(&self) -> String {
        if self.changed.is_empty()
            && self.reset.is_empty()
            && self.dropped.is_empty()
            && self.links.is_empty()
        {
            return "The new code is in. Nothing changed that the running game uses, so it goes \
                    on as it was."
                .to_string();
        }
        let mut parts = Vec::new();
        let mut count = |n: usize, what: &str| {
            if n > 0 {
                parts.push(format!("{n} {what}"));
            }
        };
        count(self.changed.len(), "changed");
        count(self.reset.len(), "started again");
        count(self.dropped.len(), "taken out");
        count(self.links.len(), "of the host's links cut");
        format!(
            "The new code is in: {}. Everything else kept its value.",
            parts.join(", ")
        )
    }
}

/// What the runtime counted while reloading.
#[derive(Clone, Debug, Default)]
pub struct Counts {
    /// How many modules made so far are of each module, or built on it.
    pub live: HashMap<String, usize>,
    /// How many were destroyed, of each module taken out.
    pub destroyed: HashMap<String, usize>,
    /// Options taken out of states, swapped in values holding them.
    pub moved: Vec<Moved>,
}

/// Values holding an option taken out (`from`), now holding `to` (the state's first option),
/// or nothing when the whole state was taken out.
#[derive(Clone, Debug)]
pub struct Moved {
    pub state: String,
    pub from: String,
    pub to: Option<String>,
    /// Whether these are modules' own states (otherwise variables, fields and items).
    pub own: bool,
    pub count: usize,
}

/// What the runtime is told to do, by Luau keys (`v_hp`) and inside names.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub fresh: Vec<String>,
    pub dropped: Vec<String>,
    pub methods: Vec<String>,
    /// By module: fields to give their starting values, and fields taken out.
    pub fields: BTreeMap<String, (Vec<String>, Vec<String>)>,
    /// By module: static fields to give their starting values, and static fields taken out.
    pub statics: BTreeMap<String, (Vec<String>, Vec<String>)>,
    /// By module: true when it starts again in its starting option, false when it has no state.
    pub states: BTreeMap<String, bool>,
    pub rebuilt: Vec<String>,
    pub relink: Vec<String>,
    pub dropped_modules: Vec<String>,
    pub dropped_states: Vec<String>,
    /// By data block: values to clear in those made before.
    pub data: BTreeMap<String, Vec<String>>,
    /// What's told to the editor, once the runtime's counts are known.
    facts: Vec<Fact>,
}

/// One thing that happened, before it's counted.
#[derive(Clone, Debug)]
enum Fact {
    CodeChanged(String, Place),
    CodeNew(String, Place),
    CodeGone(String, Place),
    VariableNew(String, Place),
    VariableKept(String, Place, bool),
    VariableRetyped(String, Place, String),
    TopGone(String, Place, TopKind),
    ModuleNew(String, Place, bool),
    ModuleKept(String, Place),
    ModuleGone(String, Place),
    LikeChanged(String, Place, Option<String>),
    FieldNew(String, String, Place),
    FieldRetyped(String, String, Place, String),
    FieldStartChanged(String, String, Place),
    FieldGone(String, String, Place),
    StaticNew(String, String, Place),
    StaticRetyped(String, String, Place, String),
    StaticKept(String, String, Place, bool),
    StaticGone(String, String, Place),
    StateGiven(String, Place),
    StateRetyped(String, Place, String),
    StateLost(String, Place),
    LinksChanged(String, Place),
    StateNew(String, Place),
    StateChanged(String, Place, Vec<String>, Vec<String>),
    DataNew(String, Place),
    DataGone(String, Place),
    DataValueNew(String, String, Place),
    DataValueRetyped(String, String, Place, String),
    DataValueGone(String, String, Place),
}

impl Plan {
    /// What changes from `old`, the program running, to `new`.
    pub fn between(old: &Shape, new: &Shape) -> Plan {
        let mut plan = Plan::default();
        plan.tops(old, new);
        plan.modules(old, new);
        plan.states(old, new);
        plan.data(old, new);
        plan.code(old, new);
        plan
    }

    fn tops(&mut self, old: &Shape, new: &Shape) {
        for top in &new.tops {
            let before = old.tops.iter().find(|t| t.name == top.name);
            let key = format!("v_{}", top.name);
            match (top.kind, before) {
                (TopKind::Variable, Some(b)) if b.kind == TopKind::Variable && b.ty == top.ty => {
                    self.facts.push(Fact::VariableKept(
                        top.name.clone(),
                        top.place.clone(),
                        b.text != top.text,
                    ));
                }
                (TopKind::Variable, Some(b)) if b.kind == TopKind::Variable => {
                    self.fresh.push(key);
                    self.facts.push(Fact::VariableRetyped(
                        top.name.clone(),
                        top.place.clone(),
                        top.ty.clone(),
                    ));
                }
                (TopKind::Variable, _) => {
                    self.fresh.push(key);
                    self.facts
                        .push(Fact::VariableNew(top.name.clone(), top.place.clone()));
                }
                (TopKind::Module, Some(b)) if b.kind == TopKind::Module => {}
                (TopKind::Module, _) => self.fresh.push(key),
                (TopKind::Method, Some(b)) if b.kind == TopKind::Method => self.methods.push(key),
                (TopKind::Method | TopKind::State, _) => {}
            }
        }
        for top in &old.tops {
            if !new.tops.iter().any(|t| t.name == top.name) {
                self.dropped.push(format!("v_{}", top.name));
                // A module's and a state's own entries say they were taken out.
                if matches!(top.kind, TopKind::Variable | TopKind::Method) {
                    self.facts
                        .push(Fact::TopGone(top.name.clone(), top.place.clone(), top.kind));
                }
            }
        }
    }

    fn modules(&mut self, old: &Shape, new: &Shape) {
        for m in &new.modules {
            let Some(b) = old.modules.iter().find(|o| o.name == m.name) else {
                let one = new
                    .tops
                    .iter()
                    .any(|t| t.name == m.name && t.kind == TopKind::Module);
                self.facts
                    .push(Fact::ModuleNew(m.name.clone(), m.place.clone(), one));
                self.statics_of(m, None);
                continue;
            };
            self.facts
                .push(Fact::ModuleKept(m.name.clone(), m.place.clone()));
            self.fields_of(m, b);
            self.statics_of(m, Some(b));
            if m.like != b.like {
                self.rebuilt.push(m.name.clone());
                self.facts.push(Fact::LikeChanged(
                    m.name.clone(),
                    m.place.clone(),
                    m.like.clone(),
                ));
            }
            match (&b.state, &m.state) {
                (None, Some(_)) => {
                    self.states.insert(m.name.clone(), true);
                    self.facts
                        .push(Fact::StateGiven(m.name.clone(), m.place.clone()));
                }
                (Some(was), Some(now)) if was != now => {
                    self.states.insert(m.name.clone(), true);
                    self.facts.push(Fact::StateRetyped(
                        m.name.clone(),
                        m.place.clone(),
                        now.clone(),
                    ));
                }
                (Some(_), None) => {
                    self.states.insert(m.name.clone(), false);
                    self.facts
                        .push(Fact::StateLost(m.name.clone(), m.place.clone()));
                }
                _ => {}
            }
            if m.links != b.links {
                self.relink.push(m.name.clone());
                self.facts
                    .push(Fact::LinksChanged(m.name.clone(), m.place.clone()));
            }
        }
        for m in &old.modules {
            if !new.modules.iter().any(|n| n.name == m.name) {
                self.dropped_modules.push(m.name.clone());
                self.facts
                    .push(Fact::ModuleGone(m.name.clone(), m.place.clone()));
            }
        }
    }

    fn fields_of(&mut self, m: &ModuleShape, b: &ModuleShape) {
        let mut start = Vec::new();
        let mut drop = Vec::new();
        let at = |line: usize| Place {
            file: m.place.file.clone(),
            line,
        };
        for f in &m.fields {
            match b.fields.iter().find(|o| o.name == f.name) {
                None => {
                    start.push(format!("v_{}", f.name));
                    self.facts
                        .push(Fact::FieldNew(m.name.clone(), f.name.clone(), at(f.line)));
                }
                Some(o) if o.ty != f.ty => {
                    start.push(format!("v_{}", f.name));
                    self.facts.push(Fact::FieldRetyped(
                        m.name.clone(),
                        f.name.clone(),
                        at(f.line),
                        f.ty.clone(),
                    ));
                }
                Some(o) if o.text != f.text => {
                    self.facts.push(Fact::FieldStartChanged(
                        m.name.clone(),
                        f.name.clone(),
                        at(f.line),
                    ));
                }
                Some(_) => {}
            }
        }
        for f in &b.fields {
            if !m.fields.iter().any(|n| n.name == f.name) {
                drop.push(format!("v_{}", f.name));
                self.facts.push(Fact::FieldGone(
                    m.name.clone(),
                    f.name.clone(),
                    Place {
                        file: b.place.file.clone(),
                        line: f.line,
                    },
                ));
            }
        }
        if !start.is_empty() || !drop.is_empty() {
            self.fields.insert(m.name.clone(), (start, drop));
        }
    }

    /// A module's static fields, compared with those of `b`, the module before (if it was
    /// there): each is one value, kept like a variable at the top of the file.
    fn statics_of(&mut self, m: &ModuleShape, b: Option<&ModuleShape>) {
        let none = Vec::new();
        let before = b.map_or(&none, |b| &b.statics);
        let mut start = Vec::new();
        let mut drop = Vec::new();
        let at = |line: usize| Place {
            file: m.place.file.clone(),
            line,
        };
        for f in &m.statics {
            match before.iter().find(|o| o.name == f.name) {
                None => {
                    start.push(format!("v_{}", f.name));
                    self.facts
                        .push(Fact::StaticNew(m.name.clone(), f.name.clone(), at(f.line)));
                }
                Some(o) if o.ty != f.ty => {
                    start.push(format!("v_{}", f.name));
                    self.facts.push(Fact::StaticRetyped(
                        m.name.clone(),
                        f.name.clone(),
                        at(f.line),
                        f.ty.clone(),
                    ));
                }
                Some(o) => self.facts.push(Fact::StaticKept(
                    m.name.clone(),
                    f.name.clone(),
                    at(f.line),
                    o.text != f.text,
                )),
            }
        }
        for f in before {
            if !m.statics.iter().any(|n| n.name == f.name) {
                drop.push(format!("v_{}", f.name));
                let place = Place {
                    file: b.map_or(m.place.file.clone(), |b| b.place.file.clone()),
                    line: f.line,
                };
                self.facts
                    .push(Fact::StaticGone(m.name.clone(), f.name.clone(), place));
            }
        }
        if !start.is_empty() || !drop.is_empty() {
            self.statics.insert(m.name.clone(), (start, drop));
        }
    }

    fn states(&mut self, old: &Shape, new: &Shape) {
        for s in &new.states {
            match old.states.iter().find(|o| o.name == s.name) {
                None => self
                    .facts
                    .push(Fact::StateNew(s.name.clone(), s.place.clone())),
                Some(o) if o.options != s.options => {
                    let added = s
                        .options
                        .iter()
                        .filter(|p| !o.options.contains(p))
                        .cloned()
                        .collect();
                    let gone = o
                        .options
                        .iter()
                        .filter(|p| !s.options.contains(p))
                        .cloned()
                        .collect();
                    self.facts.push(Fact::StateChanged(
                        s.name.clone(),
                        s.place.clone(),
                        added,
                        gone,
                    ));
                }
                Some(_) => {}
            }
        }
        for s in &old.states {
            if !new.states.iter().any(|n| n.name == s.name) {
                self.dropped_states.push(s.name.clone());
                self.facts.push(Fact::TopGone(
                    s.name.clone(),
                    s.place.clone(),
                    TopKind::State,
                ));
            }
        }
    }

    fn data(&mut self, old: &Shape, new: &Shape) {
        for d in &new.data {
            let Some(o) = old.data.iter().find(|o| o.name == d.name) else {
                self.facts
                    .push(Fact::DataNew(d.name.clone(), d.place.clone()));
                continue;
            };
            let mut clear = Vec::new();
            for (name, ty) in &d.values {
                match o.values.iter().find(|(n, _)| n == name) {
                    None => self.facts.push(Fact::DataValueNew(
                        d.name.clone(),
                        name.clone(),
                        d.place.clone(),
                    )),
                    Some((_, was)) if was != ty => {
                        clear.push(format!("v_{name}"));
                        self.facts.push(Fact::DataValueRetyped(
                            d.name.clone(),
                            name.clone(),
                            d.place.clone(),
                            ty.clone(),
                        ));
                    }
                    Some(_) => {}
                }
            }
            for (name, _) in &o.values {
                if !d.values.iter().any(|(n, _)| n == name) {
                    clear.push(format!("v_{name}"));
                    self.facts.push(Fact::DataValueGone(
                        d.name.clone(),
                        name.clone(),
                        d.place.clone(),
                    ));
                }
            }
            if !clear.is_empty() {
                self.data.insert(d.name.clone(), clear);
            }
        }
        for d in &old.data {
            if !new.data.iter().any(|n| n.name == d.name) {
                self.facts
                    .push(Fact::DataGone(d.name.clone(), d.place.clone()));
            }
        }
    }

    fn code(&mut self, old: &Shape, new: &Shape) {
        let new_modules: BTreeSet<&str> = new
            .modules
            .iter()
            .filter(|m| !old.modules.iter().any(|o| o.name == m.name))
            .map(|m| m.name.as_str())
            .collect();
        let gone_modules: BTreeSet<&str> = old
            .modules
            .iter()
            .filter(|m| !new.modules.iter().any(|n| n.name == m.name))
            .map(|m| m.name.as_str())
            .collect();
        for c in &new.code {
            // A new module's code is new with it.
            if c.module.as_deref().is_some_and(|m| new_modules.contains(m)) {
                continue;
            }
            match old.code.iter().find(|o| o.name == c.name) {
                None => self
                    .facts
                    .push(Fact::CodeNew(c.name.clone(), c.place.clone())),
                Some(o) if o.text != c.text => self
                    .facts
                    .push(Fact::CodeChanged(c.name.clone(), c.place.clone())),
                Some(_) => {}
            }
        }
        for c in &old.code {
            if c.module
                .as_deref()
                .is_some_and(|m| gone_modules.contains(m))
            {
                continue;
            }
            // A method at the top of the file taken out says so with the names at the top.
            if c.module.is_none() {
                continue;
            }
            if !new.code.iter().any(|n| n.name == c.name) {
                self.facts
                    .push(Fact::CodeGone(c.name.clone(), c.place.clone()));
            }
        }
    }

    /// What the editor is told, with the runtime's counts. Names are shown as written in `new`
    /// (or `old`, for what was taken out).
    pub fn report(&self, counts: &Counts, old: &Shape, new: &Shape) -> Report {
        let mut r = Report::default();
        let n = |s: &str| format!("`{}`", new.shown(s));
        let o = |s: &str| format!("`{}`", old.shown(s));
        let live = |module: &str| counts.live.get(module).copied().unwrap_or(0);
        // "the 3 Goblin modules made so far", or nothing when none are.
        let made = |module: &str| -> Option<String> {
            match live(module) {
                0 => None,
                1 => Some(format!("the 1 {} module made so far", new.shown(module))),
                k => Some(format!("the {k} {} modules made so far", new.shown(module))),
            }
        };
        let entry = |name: String, place: &Place, message: String| Entry {
            name,
            place: place.clone(),
            message,
        };
        // A message naming the modules made so far of `module`, worded for one or several.
        let about = |module: &str, message: String| {
            if live(module) == 1 {
                singular(message)
            } else {
                message
            }
        };
        for fact in &self.facts {
            match fact {
                Fact::CodeChanged(name, at) => r.changed.push(entry(
                    new.shown(name),
                    at,
                    format!("{} changed: from now on, it runs the new code.", n(name)),
                )),
                Fact::CodeNew(name, at) => {
                    r.changed
                        .push(entry(new.shown(name), at, format!("{} is new.", n(name))))
                }
                Fact::CodeGone(name, at) => r.dropped.push(entry(
                    old.shown(name),
                    at,
                    format!("{} was taken out.", o(name)),
                )),
                Fact::VariableNew(name, at) => r.changed.push(entry(
                    new.shown(name),
                    at,
                    format!("{} is new, and was given its starting value.", n(name)),
                )),
                Fact::VariableKept(name, at, start_changed) => r.kept.push(entry(
                    new.shown(name),
                    at,
                    if *start_changed {
                        format!(
                            "{} kept its value. Its new starting value is only used when the \
                             program starts again.",
                            n(name)
                        )
                    } else {
                        format!("{} kept its value.", n(name))
                    },
                )),
                Fact::VariableRetyped(name, at, ty) => r.reset.push(entry(
                    new.shown(name),
                    at,
                    format!(
                        "{} is {} now, so it was given its starting value again.",
                        n(name),
                        a_type(&new.shown(ty))
                    ),
                )),
                Fact::TopGone(name, at, kind) => {
                    let message = match kind {
                        TopKind::Variable => {
                            format!("{} was taken out, so its value is gone.", o(name))
                        }
                        _ => format!("{} was taken out.", o(name)),
                    };
                    r.dropped.push(entry(old.shown(name), at, message));
                }
                Fact::ModuleNew(name, at, one) => r.changed.push(entry(
                    new.shown(name),
                    at,
                    if *one {
                        format!("{} is new, and was made.", n(name))
                    } else {
                        format!("{} is new.", n(name))
                    },
                )),
                Fact::ModuleKept(name, at) => {
                    if let Some(made) = made(name) {
                        let message = format!(
                            "{} kept their fields, state and waiting code.",
                            capital(&made)
                        );
                        r.kept
                            .push(entry(new.shown(name), at, about(name, message)));
                    }
                }
                Fact::ModuleGone(name, at) => {
                    let message = match counts.destroyed.get(name).copied().unwrap_or(0) {
                        0 => format!("{} was taken out.", o(name)),
                        1 => format!(
                            "{} was taken out, so the 1 made from it was destroyed.",
                            o(name)
                        ),
                        k => format!(
                            "{} was taken out, so the {k} made from it were destroyed.",
                            o(name)
                        ),
                    };
                    r.dropped.push(entry(old.shown(name), at, message));
                }
                Fact::LikeChanged(name, at, like) => {
                    let what = match like {
                        Some(like) => format!("{} is built on {} now", n(name), n(like)),
                        None => format!("{} isn't built on another module now", n(name)),
                    };
                    let message = about(
                        name,
                        match made(name) {
                            Some(made) => format!(
                                "{what}: {made} were given the fields they didn't have yet."
                            ),
                            None => format!("{what}."),
                        },
                    );
                    r.changed.push(entry(new.shown(name), at, message));
                }
                Fact::FieldNew(module, field, at) => {
                    let name = format!("{}.{field}", new.shown(module));
                    let message = about(
                        module,
                        match made(module) {
                            Some(made) => {
                                format!("`{name}` is new: {made} were given its starting value.")
                            }
                            None => format!("`{name}` is new."),
                        },
                    );
                    r.changed.push(entry(name, at, message));
                }
                Fact::FieldRetyped(module, field, at, ty) => {
                    let name = format!("{}.{field}", new.shown(module));
                    let ty = a_type(&new.shown(ty.trim_start_matches("part ")));
                    let message = about(
                        module,
                        match made(module) {
                            Some(made) => format!(
                            "`{name}` is {ty} now, so {made} were given its starting value again."
                        ),
                            None => format!("`{name}` is {ty} now."),
                        },
                    );
                    let list = if live(module) > 0 {
                        &mut r.reset
                    } else {
                        &mut r.changed
                    };
                    list.push(entry(name, at, message));
                }
                Fact::FieldStartChanged(module, field, at) => {
                    if let Some(made) = made(module) {
                        let name = format!("{}.{field}", new.shown(module));
                        let message = format!(
                            "`{name}` has a new starting value, for {} modules made from now on: \
                             {made} kept theirs.",
                            new.shown(module)
                        );
                        r.kept.push(entry(name.clone(), at, about(module, message)));
                    }
                }
                Fact::FieldGone(module, field, at) => {
                    let name = format!("{}.{field}", old.shown(module));
                    let message = about(
                        module,
                        match made(module) {
                            Some(made) => format!("`{name}` was taken out of {made}."),
                            None => format!("`{name}` was taken out."),
                        },
                    );
                    r.dropped.push(entry(name, at, message));
                }
                Fact::StaticNew(module, field, at) => {
                    let name = format!("{}.{field}", new.shown(module));
                    let message = format!("`{name}` is new, and was given its starting value.");
                    r.changed.push(entry(name, at, message));
                }
                Fact::StaticRetyped(module, field, at, ty) => {
                    let name = format!("{}.{field}", new.shown(module));
                    let message = format!(
                        "`{name}` is {} now, so it was given its starting value again.",
                        a_type(&new.shown(ty))
                    );
                    r.reset.push(entry(name, at, message));
                }
                Fact::StaticKept(module, field, at, start_changed) => {
                    let name = format!("{}.{field}", new.shown(module));
                    let message = if *start_changed {
                        format!(
                            "`{name}` kept its value. Its new starting value is only used when \
                             the program starts again."
                        )
                    } else {
                        format!("`{name}` kept its value.")
                    };
                    r.kept.push(entry(name, at, message));
                }
                Fact::StaticGone(module, field, at) => {
                    let name = format!("{}.{field}", old.shown(module));
                    let message = format!("`{name}` was taken out, so its value is gone.");
                    r.dropped.push(entry(name, at, message));
                }
                Fact::StateGiven(name, at) => r.changed.push(entry(
                    new.shown(name),
                    at,
                    about(
                        name,
                        match made(name) {
                            Some(made) => format!(
                                "{} has a state now: {made} are in its starting option.",
                                n(name)
                            ),
                            None => format!("{} has a state now.", n(name)),
                        },
                    ),
                )),
                Fact::StateRetyped(name, at, ty) => {
                    let message = about(
                        name,
                        match made(name) {
                            Some(made) => format!(
                                "{}'s state is {} now, so {made} started again in its starting \
                             option.",
                                n(name),
                                a_type(&new.shown(ty))
                            ),
                            None => {
                                format!("{}'s state is {} now.", n(name), a_type(&new.shown(ty)))
                            }
                        },
                    );
                    let list = if live(name) > 0 {
                        &mut r.reset
                    } else {
                        &mut r.changed
                    };
                    list.push(entry(new.shown(name), at, message));
                }
                Fact::StateLost(name, at) => r.dropped.push(entry(
                    new.shown(name),
                    at,
                    about(
                        name,
                        match made(name) {
                            Some(made) => {
                                format!("{} has no state now, so {made} left theirs.", n(name))
                            }
                            None => format!("{} has no state now.", n(name)),
                        },
                    ),
                )),
                Fact::LinksChanged(name, at) => r.changed.push(entry(
                    new.shown(name),
                    at,
                    about(
                        name,
                        match made(name) {
                            Some(made) => format!(
                            "The links written in {} changed: they were made again for {made}. A \
                             link taken out stays until it's unlinked.",
                            n(name)
                        ),
                            None => format!("The links written in {} changed.", n(name)),
                        },
                    ),
                )),
                Fact::StateNew(name, at) => {
                    r.changed
                        .push(entry(new.shown(name), at, format!("{} is new.", n(name))))
                }
                Fact::StateChanged(name, at, added, gone) => {
                    let mut parts = Vec::new();
                    if !added.is_empty() {
                        parts.push(format!("new options {}", list(added)));
                    }
                    if !gone.is_empty() {
                        parts.push(format!("{} taken out", list(gone)));
                    }
                    r.changed.push(entry(
                        new.shown(name),
                        at,
                        format!("{} changed: {}.", n(name), parts.join("; ")),
                    ));
                }
                Fact::DataNew(name, at) => {
                    r.changed
                        .push(entry(new.shown(name), at, format!("{} is new.", n(name))))
                }
                Fact::DataGone(name, at) => r.dropped.push(entry(
                    old.shown(name),
                    at,
                    format!("{} was taken out.", o(name)),
                )),
                Fact::DataValueNew(data, value, at) => {
                    let name = format!("{}.{value}", new.shown(data));
                    r.changed.push(entry(
                        name.clone(),
                        at,
                        format!(
                            "`{name}` is new: {} values made before now have nothing in it.",
                            new.shown(data)
                        ),
                    ));
                }
                Fact::DataValueRetyped(data, value, at, ty) => {
                    let name = format!("{}.{value}", new.shown(data));
                    r.reset.push(entry(
                        name.clone(),
                        at,
                        format!(
                            "`{name}` is {} now, so it's nothing in {} values made before now.",
                            a_type(&new.shown(ty)),
                            new.shown(data)
                        ),
                    ));
                }
                Fact::DataValueGone(data, value, at) => {
                    let name = format!("{}.{value}", old.shown(data));
                    r.dropped
                        .push(entry(name.clone(), at, format!("`{name}` was taken out.")));
                }
            }
        }
        for m in &counts.moved {
            let from = format!("{}.{}", old.shown(&m.state), m.from);
            let place = new
                .states
                .iter()
                .find(|s| s.name == m.state)
                .or_else(|| old.states.iter().find(|s| s.name == m.state))
                .map(|s| s.place.clone())
                .unwrap_or(Place {
                    file: new.names.first().cloned().unwrap_or_default(),
                    line: 1,
                });
            let what = match (m.own, m.count) {
                (true, 1) => "the 1 module in it".to_string(),
                (true, k) => format!("the {k} modules in it"),
                (false, 1) => "the 1 value holding it".to_string(),
                (false, k) => format!("the {k} values holding it"),
            };
            let message = match &m.to {
                Some(to) => format!(
                    "`{from}` was taken out, so {what} went back to `{}.{to}`, the first option.",
                    new.shown(&m.state)
                ),
                None => format!("`{from}` was taken out, so {what} now hold nothing."),
            };
            r.reset.push(entry(from, &place, message));
        }
        r
    }
}

/// A message about one module made so far rather than several: "the 1 Goblin module made so
/// far was given…".
fn singular(text: String) -> String {
    text.replace(" were given", " was given")
        .replace(" they didn't", " it didn't")
        .replace(" are in its", " is in its")
        .replace("kept their fields", "kept its fields")
        .replace("kept theirs", "kept its own")
        .replace("left theirs", "left its own")
}

/// `a float`, `an int`, `a Mood`.
fn a_type(ty: &str) -> String {
    let an = ty.chars().next().is_some_and(|c| "AEIOUaeiou".contains(c));
    format!("{} {ty}", if an { "an" } else { "a" })
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `Sleepy`, `Sleepy and Dozy`, `Sleepy, Dozy and Up`.
fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(source: &str) -> Shape {
        let mut none = crate::project::InMemory::default();
        let editing = crate::luau::Editing {
            debug: None,
            reload: false,
        };
        let built =
            crate::project::translate_for_editor("game.cas", "main", source, &mut none, &editing);
        built
            .result
            .ok()
            .and_then(|t| t.shape)
            .expect("no mistakes")
    }

    #[test]
    fn a_plan_says_what_is_new_gone_and_of_another_type() {
        let old = shape(
            "state Mood = [Calm, Sleepy];\nmodule Goblin { int hp: 1; string tag: \"a\"; }\n\
             single module Ghost { }\nint score: 1;\nint lives: 3;\nend",
        );
        let new = shape(
            "state Mood = [Calm];\nmodule Goblin { float hp: 1.5; int speed: 2; state: \
             Mood.Calm; }\nfloat score: 1.0;\nint gold: 0;\nend",
        );
        let plan = Plan::between(&old, &new);
        assert_eq!(plan.fresh, ["v_score", "v_gold"]);
        assert_eq!(plan.dropped, ["v_Ghost", "v_lives"]);
        assert_eq!(
            plan.fields.get("Goblin"),
            Some(&(
                vec!["v_hp".to_string(), "v_speed".to_string()],
                vec!["v_tag".to_string()]
            ))
        );
        assert_eq!(plan.states.get("Goblin"), Some(&true));
        assert_eq!(plan.dropped_modules, ["Ghost"]);
        let counts = Counts {
            live: [("Goblin".to_string(), 2)].into_iter().collect(),
            ..Counts::default()
        };
        let report = plan.report(&counts, &old, &new);
        let messages: Vec<&str> = report.reset.iter().map(|e| e.message.as_str()).collect();
        assert!(messages.contains(
            &"`Goblin.hp` is a float now, so the 2 Goblin modules made so far were given its \
              starting value again."
        ));
        assert!(
            messages.contains(&"`score` is a float now, so it was given its starting value again.")
        );
        assert_eq!(
            report.summary(),
            "The new code is in: 4 changed, 2 started again, 3 taken out. Everything else kept \
             its value."
        );
    }

    #[test]
    fn the_same_program_changes_nothing() {
        let old = shape("module Goblin { int hp: 1; }\nGoblin g: new Goblin;\nend");
        let plan = Plan::between(&old, &old);
        assert!(plan.fresh.is_empty() && plan.dropped.is_empty() && plan.fields.is_empty());
        let report = plan.report(&Counts::default(), &old, &old);
        assert!(report.changed.is_empty() && report.reset.is_empty());
        assert!(report
            .summary()
            .starts_with("The new code is in. Nothing changed"));
    }

    #[test]
    fn one_module_is_spoken_of_as_one() {
        assert_eq!(
            singular("the 1 Goblin module made so far were given its starting value.".into()),
            "the 1 Goblin module made so far was given its starting value."
        );
        assert_eq!(list(&["A".into(), "B".into(), "C".into()]), "A, B and C");
        assert_eq!(a_type("int"), "an int");
    }
}
