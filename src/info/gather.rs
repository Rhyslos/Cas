//! Works out every name in a checked program: where each is defined, and every place it's
//! used, pointing at its definition.
//!
//! It goes through the program twice. The first time it notes every name made at the top of
//! a file, and everything inside modules, data blocks, states and methods' heads, so a use can
//! come before what it uses. The second time it goes through every statement and value, with
//! the variables each block makes, and links each name to its definition. What a name means
//! follows the checker: a block's own variables first, then the module's fields and methods
//! (with those it gets through `like`), then the names at the top of the files. A name after a
//! `.` is looked up in the type the checker gave the value before it.
//!
//! A use is only kept when the word written at its place is the definition's name, so a place
//! the checker made up (to say a value only once) never shows up as a use.

use std::collections::{HashMap, HashSet};

use crate::ast::{
    Arg, Block, BlockBody, Callee, Expr, ExprKind, LinkDef, LoopKind, Method, ModuleDef, OptionDef,
    Param, Statement, TextPiece, Type, WaitKind,
};
use crate::mistake::{Mistakes, Pos};
use crate::project::{as_written, Checked};
use crate::token::{Kind, Piece, Token};

use super::{Definition, Info, LinkInfo, Member, Use};

/// Where a name can be seen: in a file, from one line to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visible {
    pub file: usize,
    pub from: usize,
    pub to: usize,
}

pub fn gather(c: &Checked) -> Info {
    let mut g = Gather::new(c);
    g.first_pass();
    for s in &c.program.statements {
        g.statement(s);
    }
    g.imports();
    g.members();
    g.uses.sort_by_key(|u| u.at);
    g.links.sort_by_key(|l| l.at);
    super::about::give(&mut g.defs, &c.texts, &g.tokens, &g.comments);
    Info {
        files: c.shown.clone(),
        definitions: g.defs,
        uses: g.uses,
        links: g.links,
        mistakes: c.mistakes.clone(),
        hints: c.hints.clone(),
    }
}

struct Gather<'c> {
    c: &'c Checked,
    /// Each file's tokens, with the tokens of values in text in their place.
    tokens: Vec<Vec<Token>>,
    comments: Vec<Vec<crate::lexer::Comment>>,
    /// For each file, where each token starts (line, column), and its number.
    at: Vec<HashMap<(usize, usize), usize>>,
    /// Each file's number of lines.
    lines: Vec<usize>,
    defs: Vec<Definition>,
    uses: Vec<Use>,
    used: HashSet<Pos>,
    /// Names made at the top of the files, by their inside names.
    top: HashMap<String, usize>,
    /// Names made at the top, by file and name as written: for `import`.
    by_file: HashMap<(usize, String), usize>,
    /// A module's own fields, methods and events.
    members: HashMap<(String, String), usize>,
    /// Each module's own members, in the order written.
    member_list: HashMap<String, Vec<usize>>,
    /// The module each is built on with `like`.
    likes: HashMap<String, String>,
    /// Each module filled in from one that takes types (`Pool(Bullet)`), with that one's name.
    filled: HashMap<String, String>,
    /// Fields given a new starting value written short (`cost: 7;`), by module and field.
    regiven: HashMap<(String, String), super::Regiven>,
    /// The abilities each module, and each ability, names after `can`.
    cans: HashMap<String, Vec<String>>,
    /// Every ability's name.
    abilities: HashSet<String>,
    /// The state a module has of its own.
    module_states: HashMap<String, String>,
    /// A data block's values.
    values: HashMap<(String, String), usize>,
    value_list: HashMap<String, Vec<usize>>,
    /// A state's options, by their paths (`Awake.Alert`).
    options: HashMap<(String, String), usize>,
    option_list: HashMap<String, Vec<usize>>,
    /// The values each method takes, by its module (none for a method at the top) and name.
    params: HashMap<(Option<String>, String), Vec<usize>>,
    /// The values each event carries, the same way.
    event_params: HashMap<(Option<String>, String), Vec<usize>>,
    /// Variables of the blocks being gone through, innermost last.
    scopes: Vec<HashMap<String, usize>>,
    /// The last line of each block being gone through, innermost last.
    ends: Vec<usize>,
    /// The module being gone through.
    module: Option<String>,
    /// Every `link` and `unlink`, as gone through.
    links: Vec<LinkInfo>,
    /// Each module's parts (fields written with no value), by its inside name and the field's.
    parts: HashSet<(String, String)>,
}

impl<'c> Gather<'c> {
    fn new(c: &'c Checked) -> Gather<'c> {
        let mut tokens = Vec::new();
        let mut comments = Vec::new();
        let mut at = Vec::new();
        let mut lines = Vec::new();
        for (number, text) in c.texts.iter().enumerate() {
            let mut quiet = Mistakes::default();
            let mut flat = Vec::new();
            let (read, said) = crate::lexer::lex_with_comments(text, number, &mut quiet);
            flatten(read, &mut flat);
            comments.push(said);
            let places = flat
                .iter()
                .enumerate()
                .map(|(i, t)| ((t.pos.line, t.pos.column), i))
                .collect();
            tokens.push(flat);
            at.push(places);
            lines.push(text.lines().count().max(1));
        }
        Gather {
            c,
            tokens,
            comments,
            at,
            lines,
            defs: Vec::new(),
            uses: Vec::new(),
            used: HashSet::new(),
            top: HashMap::new(),
            by_file: HashMap::new(),
            members: HashMap::new(),
            member_list: HashMap::new(),
            likes: HashMap::new(),
            filled: HashMap::new(),
            regiven: HashMap::new(),
            cans: HashMap::new(),
            abilities: HashSet::new(),
            module_states: HashMap::new(),
            values: HashMap::new(),
            value_list: HashMap::new(),
            options: HashMap::new(),
            option_list: HashMap::new(),
            params: HashMap::new(),
            event_params: HashMap::new(),
            scopes: Vec::new(),
            ends: Vec::new(),
            module: None,
            links: Vec::new(),
            parts: c
                .program
                .statements
                .iter()
                .filter_map(|s| match s {
                    Statement::Module(d) => Some(d),
                    _ => None,
                })
                .flat_map(|d| {
                    d.has.iter().flat_map(move |h| {
                        h.fields
                            .iter()
                            .filter(|f| f.value.is_none())
                            .map(move |f| (d.name.clone(), f.name.clone()))
                    })
                })
                .collect(),
        }
    }

    // ----- places and words -----

    /// The number of the token starting at `pos`.
    fn token_at(&self, pos: Pos) -> Option<usize> {
        self.at.get(pos.file)?.get(&(pos.line, pos.column)).copied()
    }

    /// The word written at `pos`, if a word starts there.
    fn word_at(&self, pos: Pos) -> Option<&str> {
        let t = &self.tokens[pos.file][self.token_at(pos)?];
        match &t.kind {
            Kind::Word(w) => Some(w),
            _ => None,
        }
    }

    /// A type as Cas writes it, with any inside name as written.
    fn type_word(&self, ty: &Type) -> String {
        as_written(&ty.word(), &self.c.renamed)
    }

    /// A file's whole length.
    fn whole_file(&self, file: usize) -> Visible {
        Visible {
            file,
            from: 1,
            to: self.lines[file],
        }
    }

    // ----- definitions and uses -----

    fn define(
        &mut self,
        pos: Pos,
        fallback: &str,
        kind: &'static str,
        ty: String,
        visible: Visible,
        inside: Option<usize>,
    ) -> usize {
        let name = self
            .word_at(pos)
            .map(str::to_string)
            .unwrap_or_else(|| as_written(fallback, &self.c.renamed));
        let id = self.defs.len();
        self.defs.push(Definition {
            id,
            end_column: pos.column + name.chars().count(),
            name,
            kind,
            ty,
            at: pos,
            visible,
            inside,
            exported: false,
            locked: false,
            private: false,
            is_static: false,
            single: false,
            can: Vec::new(),
            path: None,
            members: Vec::new(),
            start: None,
            about: None,
            hints: super::FieldHints::default(),
        });
        id
    }

    /// Notes a use of definition `def` at `pos`, when the word there is its name.
    fn used(&mut self, pos: Pos, def: Option<usize>) {
        let Some(def) = def else { return };
        if pos == self.defs[def].at || self.used.contains(&pos) {
            return;
        }
        if self.word_at(pos) != Some(self.defs[def].name.as_str()) {
            return;
        }
        self.used.insert(pos);
        self.uses.push(Use {
            at: pos,
            length: self.defs[def].name.chars().count(),
            definition: def,
        });
    }

    /// A name written on its own: a block's variable, the module's field or method, or a
    /// name at the top of a file.
    fn plain(&self, name: &str) -> Option<usize> {
        if let Some(found) = self.scopes.iter().rev().find_map(|s| s.get(name)) {
            return Some(*found);
        }
        if let Some(module) = &self.module {
            if let Some(found) = self.member(module, name) {
                return Some(found);
            }
        }
        self.top.get(name).copied()
    }

    /// A module's field, method or event, its own or from the module it's built on.
    fn member(&self, module: &str, name: &str) -> Option<usize> {
        if self.abilities.contains(module) {
            return self
                .ability_chain(module)
                .iter()
                .find_map(|a| self.members.get(&(a.clone(), name.to_string())).copied());
        }
        let mut at = module.to_string();
        for _ in 0..=self.likes.len() {
            if let Some(found) = self.members.get(&(at.clone(), name.to_string())) {
                return Some(*found);
            }
            at = self.likes.get(&at)?.clone();
        }
        None
    }

    /// An ability and every ability it builds on, nearest first, each once.
    fn ability_chain(&self, ability: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut todo = vec![ability.to_string()];
        while let Some(a) = todo.pop() {
            if out.contains(&a) {
                continue;
            }
            for parent in self.cans.get(&a).into_iter().flatten().rev() {
                todo.push(parent.clone());
            }
            out.push(a);
        }
        out
    }

    /// Every ability a module has: those it and the modules it's built on name, with those
    /// they build on.
    fn abilities_of(&self, module: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut at = Some(module.to_string());
        let mut steps = 0;
        while let Some(m) = at {
            for a in self.cans.get(&m).into_iter().flatten() {
                for b in self.ability_chain(a) {
                    if !out.contains(&b) {
                        out.push(b);
                    }
                }
            }
            steps += 1;
            at = self
                .likes
                .get(&m)
                .cloned()
                .filter(|_| steps <= self.likes.len());
        }
        out
    }

    /// The module whose method `name` is, for its values: `module` or one it's built on.
    fn method_owner(&self, module: &str, name: &str) -> Option<String> {
        if self.abilities.contains(module) {
            return self.ability_chain(module).into_iter().find(|a| {
                self.params
                    .contains_key(&(Some(a.clone()), name.to_string()))
            });
        }
        let mut at = module.to_string();
        for _ in 0..=self.likes.len() {
            if self
                .params
                .contains_key(&(Some(at.clone()), name.to_string()))
            {
                return Some(at);
            }
            at = self.likes.get(&at)?.clone();
        }
        None
    }

    /// The state a module has of its own, its own or from the module it's built on.
    fn state_of_module(&self, module: &str) -> Option<String> {
        let mut at = module.to_string();
        for _ in 0..=self.likes.len() {
            if let Some(state) = self.module_states.get(&at) {
                return Some(state.clone());
            }
            at = self.likes.get(&at)?.clone();
        }
        None
    }

    /// Uses of a state's options along a path written at `pos`: `Awake.Alert`, each part an
    /// option.
    fn path(&mut self, state: Option<&str>, pos: Pos, path: &[String]) {
        let Some(state) = state else { return };
        let Some(start) = self.token_at(pos) else {
            return;
        };
        for k in 0..path.len() {
            let Some(t) = self.tokens[pos.file].get(start + 2 * k) else {
                return;
            };
            let at = t.pos;
            let option = self
                .options
                .get(&(state.to_string(), path[..=k].join(".")))
                .copied();
            self.used(at, option);
        }
    }

    /// Uses of the modules, data blocks and states named in a type written from `from` up to
    /// (not including) `to`: `Array(Item)`, `method(Dog d)`.
    fn type_uses(&mut self, from: Pos, to: Pos) {
        let Some(start) = self.token_at(from) else {
            return;
        };
        let mut i = start;
        while let Some(t) = self.tokens[from.file].get(i) {
            if t.pos >= to || i > start + 200 {
                break;
            }
            if let Kind::Word(w) = &t.kind {
                // A method's `Blueprint K`, written as a type in its head or inside it.
                let kind_param = self
                    .scopes
                    .iter()
                    .rev()
                    .find_map(|s| s.get(w.as_str()))
                    .copied()
                    .filter(|&d| {
                        self.defs[d].kind == "parameter" && self.defs[d].ty.starts_with("Blueprint")
                    });
                let found = kind_param.or_else(|| {
                    self.written_in(from.file, w).filter(|&d| {
                        matches!(
                            self.defs[d].kind,
                            "module" | "assembly" | "ability" | "data" | "state"
                        )
                    })
                });
                let at = t.pos;
                self.used(at, found);
            }
            i += 1;
        }
    }

    /// Where the module named after `like` (at `from`) ends: the `can` or `{` after it.
    fn like_end(&self, from: Pos) -> Pos {
        let Some(start) = self.token_at(from) else {
            return from;
        };
        self.tokens[from.file]
            .iter()
            .skip(start + 1)
            .find(|t| t.is_sign("{") || t.is_word("can"))
            .map_or(from, |t| t.pos)
    }

    /// A module's name as written: a filled-in one (`Pool(Bullet)`) is written as the module
    /// it's filled in from.
    fn as_written_module<'n>(&'n self, name: &'n str) -> &'n str {
        self.filled.get(name).map_or(name, String::as_str)
    }

    /// A name made at the top of a file, as written in file `file`: made there, or imported.
    fn written_in(&self, file: usize, name: &str) -> Option<usize> {
        if let Some(found) = self.by_file.get(&(file, name.to_string())) {
            return Some(*found);
        }
        for (import, from) in self.c.imports.get(file)? {
            let Some(from) = *from else { continue };
            if import.all || import.names.iter().any(|(n, _)| n == name) {
                if let Some(found) = self.by_file.get(&(from, name.to_string())) {
                    return Some(*found);
                }
            }
        }
        None
    }

    // ----- the first time through: what's made where -----

    fn first_pass(&mut self) {
        let statements = &self.c.program.statements;
        for s in statements {
            match s {
                Statement::Declare(d) => {
                    let id = self.define(
                        d.name_pos,
                        &d.name,
                        "variable",
                        self.type_word(&d.ty),
                        self.whole_file(d.pos.file),
                        None,
                    );
                    self.defs[id].locked = d.lock;
                    self.defs[id].start =
                        Some(super::start::start_of(&d.ty, &d.value, &self.c.renamed));
                    self.top_name(&d.name, id);
                }
                Statement::Method(m) => {
                    let id = self.method_def(m, None, None);
                    self.top_name(&m.name, id);
                }
                Statement::State(st) => {
                    let id = self.define(
                        st.name_pos,
                        &st.name,
                        "state",
                        "state".to_string(),
                        self.whole_file(st.pos.file),
                        None,
                    );
                    self.top_name(&st.name, id);
                    let visible = self.whole_file(st.pos.file);
                    let mut list = Vec::new();
                    self.options_of(&st.name, &st.options, "", id, visible, &mut list);
                    self.option_list.insert(st.name.clone(), list);
                }
                // A module filled in from one that takes types (`Pool(Bullet)`) shares the
                // other's places: its members are found through it.
                Statement::Module(m) if m.filled.is_some() => {
                    if let Some(f) = &m.filled {
                        self.likes.insert(m.name.clone(), f.from.clone());
                        self.filled.insert(m.name.clone(), f.from.clone());
                    }
                }
                Statement::Module(m) => self.module_def(m),
                Statement::Ability(a) => self.ability_def(a),
                Statement::Data(d) => {
                    let id = self.define(
                        d.name_pos,
                        &d.name,
                        "data",
                        "data".to_string(),
                        self.whole_file(d.pos.file),
                        None,
                    );
                    self.top_name(&d.name, id);
                    let mut list = Vec::new();
                    for v in &d.values {
                        let value = self.define(
                            v.name_pos,
                            &v.name,
                            "value",
                            self.type_word(&v.ty),
                            self.whole_file(d.pos.file),
                            Some(id),
                        );
                        self.values.insert((d.name.clone(), v.name.clone()), value);
                        list.push(value);
                    }
                    self.value_list.insert(d.name.clone(), list);
                }
                Statement::Event(ev) => {
                    let visible = self.whole_file(ev.pos.file);
                    let id = self.event_def(ev, None, visible);
                    self.top_name(&ev.name, id);
                }
                _ => {}
            }
        }
        // Exported names.
        for d in &mut self.defs {
            if d.inside.is_some() {
                continue;
            }
            if let Some((names, all)) = self.c.exports.get(d.at.file) {
                d.exported = *all || names.contains(&d.name);
            }
        }
    }

    fn top_name(&mut self, name: &str, id: usize) {
        self.top.entry(name.to_string()).or_insert(id);
        let key = (self.defs[id].at.file, self.defs[id].name.clone());
        self.by_file.entry(key).or_insert(id);
    }

    fn options_of(
        &mut self,
        state: &str,
        options: &[OptionDef],
        outer: &str,
        inside: usize,
        visible: Visible,
        list: &mut Vec<usize>,
    ) {
        for o in options {
            let path = if outer.is_empty() {
                o.name.clone()
            } else {
                format!("{outer}.{}", o.name)
            };
            let ty = as_written(state, &self.c.renamed);
            let id = self.define(o.pos, &o.name, "option", ty, visible, Some(inside));
            self.defs[id].path = Some(path.clone());
            self.options.insert((state.to_string(), path.clone()), id);
            list.push(id);
            self.options_of(state, &o.inner, &path, inside, visible, list);
        }
    }

    /// A method's definition and its values'.
    fn method_def(&mut self, m: &Method, module: Option<&str>, inside: Option<usize>) -> usize {
        let file = m.pos.file;
        let visible = match module.and_then(|name| self.top.get(name)) {
            Some(&module_id) => self.defs[module_id].visible,
            None => self.whole_file(file),
        };
        let gives = m.gives.as_ref().map(|(ty, _)| self.type_word(ty));
        let params: Vec<String> = m
            .params
            .iter()
            .map(|p| format!("{} {}", self.type_word(&p.ty), p.name))
            .collect();
        let a = if m.is_async { "async " } else { "" };
        let ty = match gives {
            Some(gives) => format!("{a}method {gives}({})", params.join(", ")),
            None => format!("{a}method({})", params.join(", ")),
        };
        let kind = "method";
        let id = self.define(m.name_pos, &m.name, kind, ty, visible, inside);
        let inner = Visible {
            file,
            from: m.pos.line,
            to: m.body.close.line,
        };
        let ids = self.param_defs(&m.params, inner, id);
        self.params
            .insert((module.map(str::to_string), m.name.clone()), ids);
        id
    }

    fn param_defs(&mut self, params: &[Param], visible: Visible, inside: usize) -> Vec<usize> {
        params
            .iter()
            .map(|p| {
                self.define(
                    p.pos,
                    &p.name,
                    "parameter",
                    self.type_word(&p.ty),
                    visible,
                    Some(inside),
                )
            })
            .collect()
    }

    fn event_def(
        &mut self,
        ev: &crate::ast::EventDef,
        module: Option<&str>,
        visible: Visible,
    ) -> usize {
        let params: Vec<String> = ev
            .params
            .iter()
            .map(|p| format!("{} {}", self.type_word(&p.ty), p.name))
            .collect();
        let ty = format!("event({})", params.join(", "));
        let id = self.define(ev.name_pos, &ev.name, "event", ty, visible, None);
        let line = Visible {
            file: ev.pos.file,
            from: ev.pos.line,
            to: ev.pos.line,
        };
        let ids = self.param_defs(&ev.params, line, id);
        self.event_params
            .insert((module.map(str::to_string), ev.name.clone()), ids);
        id
    }

    fn module_def(&mut self, m: &ModuleDef) {
        let kind = if m.assembly { "assembly" } else { "module" };
        let id = self.define(
            m.name_pos,
            &m.name,
            kind,
            kind.to_string(),
            self.whole_file(m.pos.file),
            None,
        );
        self.top_name(&m.name, id);
        self.defs[id].single = m.single.is_some();
        if !m.can.is_empty() {
            self.cans.insert(
                m.name.clone(),
                m.can.iter().map(|(n, _)| n.clone()).collect(),
            );
        }
        if let Some((like, _)) = &m.like {
            if *like != m.name {
                self.likes.insert(m.name.clone(), like.clone());
            }
        }
        let inner = Visible {
            file: m.pos.file,
            from: m.pos.line,
            to: m.close.line,
        };
        let mut list = Vec::new();
        if let Some(has) = &m.has {
            for f in &has.fields {
                if f.short {
                    // The same field as the one it's built on has: its name is a use of that
                    // definition (found in `module_body`), and the starting value it gives is
                    // shown on the module's member.
                    self.regiven.insert(
                        (m.name.clone(), f.name.clone()),
                        super::Regiven {
                            module: as_written(&m.name, &self.c.renamed),
                            start: f
                                .value
                                .as_ref()
                                .and_then(|v| super::start::start_of(&f.ty, v, &self.c.renamed)),
                            hints: field_hints(f),
                        },
                    );
                    continue;
                }
                let field = self.define(
                    f.name_pos,
                    &f.name,
                    "field",
                    self.type_word(&f.ty),
                    inner,
                    Some(id),
                );
                self.defs[field].locked = f.lock;
                self.defs[field].private = f.private;
                self.defs[field].is_static = f.is_static;
                self.defs[field].start = Some(
                    f.value
                        .as_ref()
                        .and_then(|v| super::start::start_of(&f.ty, v, &self.c.renamed)),
                );
                self.defs[field].hints = field_hints(f);
                self.members.insert((m.name.clone(), f.name.clone()), field);
                list.push(field);
            }
            if let Some((_, state)) = &has.state {
                if let Type::State(s) = &state.ty {
                    self.module_states.insert(m.name.clone(), s.to_string());
                }
            }
        }
        for method in &m.methods {
            let mid = self.method_def(method, Some(&m.name), Some(id));
            self.defs[mid].visible = inner;
            self.defs[mid].private = method.private;
            self.defs[mid].is_static = method.is_static;
            self.members
                .entry((m.name.clone(), method.name.clone()))
                .or_insert(mid);
            list.push(mid);
        }
        for ev in &m.events {
            let eid = self.event_def(ev, Some(&m.name), inner);
            self.defs[eid].inside = Some(id);
            self.members
                .entry((m.name.clone(), ev.name.clone()))
                .or_insert(eid);
            list.push(eid);
        }
        self.member_list.insert(m.name.clone(), list);
    }

    fn ability_def(&mut self, a: &crate::ast::AbilityDef) {
        let id = self.define(
            a.name_pos,
            &a.name,
            "ability",
            "ability".to_string(),
            self.whole_file(a.pos.file),
            None,
        );
        self.top_name(&a.name, id);
        self.abilities.insert(a.name.clone());
        if !a.can.is_empty() {
            self.cans.insert(
                a.name.clone(),
                a.can.iter().map(|(n, _)| n.clone()).collect(),
            );
        }
        let inner = Visible {
            file: a.pos.file,
            from: a.pos.line,
            to: a.close.line,
        };
        let mut list = Vec::new();
        for method in &a.methods {
            let mid = self.method_def(method, Some(&a.name), Some(id));
            self.defs[mid].visible = inner;
            self.members
                .entry((a.name.clone(), method.name.clone()))
                .or_insert(mid);
            list.push(mid);
        }
        self.member_list.insert(a.name.clone(), list);
    }

    // ----- the second time through: every use -----

    fn block(&mut self, block: &Block) {
        self.scopes.push(HashMap::new());
        self.ends.push(block.close.line);
        for s in &block.statements {
            self.statement(s);
        }
        self.ends.pop();
        self.scopes.pop();
    }

    /// Makes a variable of the block being gone through, seen from its line to the block's end.
    fn local(&mut self, pos: Pos, name: &str, ty: &Type, kind: &'static str) -> usize {
        let to = self.ends.last().copied().unwrap_or(pos.line).max(pos.line);
        let visible = Visible {
            file: pos.file,
            from: pos.line,
            to,
        };
        let ty = self.type_word(ty);
        let id = self.define(pos, name, kind, ty, visible, None);
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), id);
        }
        id
    }

    fn statement(&mut self, s: &Statement) {
        match s {
            Statement::Print { values, .. } => values.iter().for_each(|v| self.expr(v)),
            Statement::Declare(d) => {
                self.type_uses(d.ty_pos, d.name_pos);
                self.expr(&d.value);
                if !self.scopes.is_empty() {
                    let id = self.local(d.name_pos, &d.name, &d.ty, "variable");
                    self.defs[id].locked = d.lock;
                }
            }
            Statement::Set {
                pos, name, value, ..
            } => {
                let found = self.plain(name);
                self.used(*pos, found);
                self.expr(value);
            }
            Statement::Call(e) | Statement::Destroy { value: e, .. } => self.expr(e),
            Statement::Question {
                asks, otherwise, ..
            } => {
                for (question, block) in asks {
                    self.expr(question);
                    self.block(block);
                }
                if let Some(block) = otherwise {
                    self.block(block);
                }
            }
            Statement::Loop { kind, body, .. } => {
                self.scopes.push(HashMap::new());
                self.ends.push(body.close.line);
                match kind {
                    LoopKind::Forever => {}
                    LoopKind::Times(e) | LoopKind::While(e) => self.expr(e),
                    LoopKind::Count {
                        start,
                        keep_going,
                        change,
                    } => {
                        self.statement(&Statement::Declare((**start).clone()));
                        self.expr(keep_going);
                        self.statement(change);
                    }
                    LoopKind::In { vars, over } => {
                        self.expr(over);
                        for v in vars {
                            self.type_uses(v.ty_pos, v.name_pos);
                            self.local(v.name_pos, &v.name, &v.ty, "variable");
                        }
                    }
                }
                self.block(body);
                self.ends.pop();
                self.scopes.pop();
            }
            Statement::Stop(_) | Statement::Skip(_) | Statement::Quit(_) | Statement::Strict(_) => {
            }
            Statement::Return { value, .. } => {
                if let Some(v) = value {
                    self.expr(v);
                }
            }
            Statement::Method(m) => self.method_body(m, None),
            Statement::State(_) => {}
            Statement::Check { subject, whens, .. } => {
                self.expr(subject);
                let state = state_name(&subject.ty);
                for w in whens {
                    self.path(state.as_deref(), w.path_pos, &w.path);
                    for (path, pos) in &w.also {
                        self.path(state.as_deref(), *pos, path);
                    }
                    self.block(&w.body);
                }
            }
            Statement::Choose {
                subject, cases, or, ..
            } => {
                if let Some(subject) = subject {
                    self.expr(subject);
                }
                for c in cases {
                    c.tests.iter().for_each(|t| self.expr(t));
                    self.block(&c.then);
                }
                if let Some((_, block)) = or {
                    self.block(block);
                }
            }
            Statement::Module(m) if m.filled.is_some() => {}
            Statement::Module(m) => self.module_body(m),
            Statement::Ability(a) => {
                for (name, pos) in &a.can {
                    let found = self.top.get(name).copied();
                    self.used(*pos, found);
                }
                for method in &a.methods {
                    self.method_body(method, Some(&a.name));
                }
            }
            Statement::SetField { target, value, .. }
            | Statement::SetIndex { target, value, .. } => {
                self.expr(target);
                self.expr(value);
            }
            Statement::Data(d) => {
                for v in &d.values {
                    self.type_uses(v.ty_pos, v.name_pos);
                }
            }
            Statement::Attach(a) => {
                let data = self.top.get(&a.data).copied();
                self.used(a.data_pos, data);
                let state = self.top.get(&a.state).copied();
                self.used(a.state_pos, state);
                for entry in &a.entries {
                    self.path(Some(&a.state), entry.pos, &entry.path);
                    self.data_values(&a.data, &entry.value);
                }
            }
            Statement::Event(ev) => {
                for p in &ev.params {
                    self.type_uses(p.ty_pos, p.pos);
                }
            }
            Statement::Send {
                name,
                name_pos,
                args,
                wide,
                ..
            } => {
                let module = self.module.clone();
                let event = match (&module, wide) {
                    (Some(m), false) => self.member(m, name),
                    _ => self.top.get(name).copied(),
                };
                self.used(*name_pos, event);
                let owner = match (&module, wide) {
                    (Some(m), false) => self.event_owner(m, name).map(Some),
                    _ => Some(None),
                };
                let params = owner.and_then(|o| self.event_params.get(&(o, name.clone())).cloned());
                self.args(args, params);
            }
            Statement::Link(l) => self.link(l),
            Statement::Wait { kind, .. } => match kind {
                WaitKind::Seconds(e) => self.expr(e),
                WaitKind::Until {
                    question, limit, ..
                } => {
                    self.expr(question);
                    if let Some(limit) = limit {
                        self.expr(limit);
                    }
                }
            },
            Statement::Tween(t) => self.tween(t),
            Statement::Try(t) => {
                self.block(&t.body);
                self.scopes.push(HashMap::new());
                self.ends.push(t.handler.close.line);
                self.type_uses(t.ty_pos, t.name_pos);
                self.local(t.name_pos, &t.name, &t.ty, "variable");
                self.block(&t.handler);
                self.ends.pop();
                self.scopes.pop();
            }
            Statement::Assert { value, message, .. } => {
                self.expr(value);
                if let Some(m) = message {
                    self.expr(m);
                }
            }
            Statement::Test(t) => self.block(&t.body),
        }
    }

    /// The module (`module` or one it's built on) whose event `name` is.
    fn event_owner(&self, module: &str, name: &str) -> Option<String> {
        let mut at = module.to_string();
        for _ in 0..=self.likes.len() {
            if self
                .event_params
                .contains_key(&(Some(at.clone()), name.to_string()))
            {
                return Some(at);
            }
            at = self.likes.get(&at)?.clone();
        }
        None
    }

    fn method_body(&mut self, m: &Method, module: Option<&str>) {
        let ids = self
            .params
            .get(&(module.map(str::to_string), m.name.clone()))
            .cloned()
            .unwrap_or_default();
        self.scopes.push(HashMap::new());
        self.ends.push(m.body.close.line);
        // Its values first, so a `Blueprint K` it takes is found where `K` is written as a type in
        // its head, before or after it (decision 162).
        for (p, id) in m.params.iter().zip(&ids) {
            if self.defs[*id].at == p.pos {
                if let Some(scope) = self.scopes.last_mut() {
                    scope.insert(p.name.clone(), *id);
                }
            }
        }
        if let Some((_, at)) = &m.gives {
            self.type_uses(*at, m.name_pos);
        }
        for p in &m.params {
            self.type_uses(p.ty_pos, p.pos);
            if let Some(d) = &p.default {
                self.expr(d);
            }
        }
        self.block(&m.body);
        self.ends.pop();
        self.scopes.pop();
    }

    fn module_body(&mut self, m: &ModuleDef) {
        let outer = self.module.replace(m.name.clone());
        if let Some((_, pos)) = &m.like {
            // `like Hero`, or `like Pool(Bullet)`: the module and the types given it.
            let end = self.like_end(*pos);
            self.type_uses(*pos, end);
        }
        for p in &m.takes {
            if let Some((limit, pos)) = &p.limit {
                let found = self.top.get(limit).copied();
                self.used(*pos, found);
            }
        }
        for (name, pos) in &m.can {
            let found = self.top.get(name).copied();
            self.used(*pos, found);
        }
        if let Some(has) = &m.has {
            for f in &has.fields {
                if f.short {
                    let found = self
                        .likes
                        .get(&m.name)
                        .and_then(|parent| self.member(parent, &f.name));
                    self.used(f.name_pos, found);
                } else {
                    self.type_uses(f.ty_pos, f.name_pos);
                }
                if let Some(v) = &f.value {
                    self.expr(v);
                }
            }
            if let Some((_, state)) = &has.state {
                self.expr(state);
            }
        }
        for method in &m.methods {
            self.method_body(method, Some(&m.name));
        }
        let state = self.state_of_module(&m.name);
        for r in &m.reactions {
            self.path(state.as_deref(), r.path_pos, &r.path);
            self.block(&r.body);
        }
        for ev in &m.events {
            for p in &ev.params {
                self.type_uses(p.ty_pos, p.pos);
            }
        }
        for l in &m.links {
            self.link(l);
        }
        if let Some((_, init)) = &m.init {
            self.block(init);
        }
        self.module = outer;
    }

    /// Whether `module`'s field `name` (or one it gets through `like`) is a part.
    fn is_part(&self, module: &str, name: &str) -> bool {
        let mut at = Some(module.to_string());
        let mut seen = 0;
        while let Some(m) = at {
            if self.parts.contains(&(m.clone(), name.to_string())) {
                return true;
            }
            seen += 1;
            if seen > 64 {
                break;
            }
            at = self.likes.get(&m).cloned();
        }
        false
    }

    /// A link as an editor's list of links shows it (see [`LinkInfo`]).
    fn link_info(&self, l: &LinkDef) -> LinkInfo {
        let written = |e: &Expr| match &e.kind {
            ExprKind::Name(name) => Some(name.clone()),
            ExprKind::Field { name, .. } => Some(name.clone()),
            _ => None,
        };
        let module = self.module.as_ref().map(|m| as_written(m, &self.c.renamed));
        let unknown = || LinkInfo {
            unlink: l.unlink,
            event: written(&l.event).unwrap_or_else(|| "unknown".to_string()),
            from: "unknown",
            from_name: None,
            sender: Some("unknown".to_string()),
            method: written(&l.method).unwrap_or_else(|| "unknown".to_string()),
            receiver: Some("unknown".to_string()),
            module: module.clone(),
            at: l.pos,
        };
        let Some(found) = &l.found else {
            return unknown();
        };
        let known = |ty: &Type| match ty {
            Type::Unknown => "unknown".to_string(),
            other => self.type_word(other),
        };
        let (from, from_name, sender) = match &found.source {
            None => ("game", None, None),
            Some(e) => {
                let sender = Some(known(&e.ty));
                match &e.kind {
                    ExprKind::Me | ExprKind::SelfWord => ("self", None, sender),
                    ExprKind::FieldOf { of, name }
                        if matches!(of.kind, ExprKind::Me | ExprKind::SelfWord) =>
                    {
                        let host = self.c.program.host_fields.iter().any(|(n, _)| n == name);
                        let owner = module_name(&of.ty).unwrap_or_default();
                        let from = if host {
                            "host"
                        } else if self.is_part(&owner, name) {
                            "part"
                        } else {
                            "field"
                        };
                        (from, Some(name.clone()), sender)
                    }
                    ExprKind::Name(name) => ("variable", Some(name.clone()), sender),
                    ExprKind::ModuleName(name) => {
                        ("single", Some(as_written(name, &self.c.renamed)), sender)
                    }
                    _ => ("value", Some(crate::ast::shown(e)), sender),
                }
            }
        };
        LinkInfo {
            unlink: l.unlink,
            event: found.event.clone(),
            from,
            from_name,
            sender,
            method: found.method.clone(),
            receiver: found.target.as_ref().map(|t| known(&t.ty)),
            module,
            at: l.pos,
        }
    }

    /// `link front.Opened: alarm.ring;`: the event, and the method it's linked to.
    fn link(&mut self, l: &LinkDef) {
        let info = self.link_info(l);
        self.links.push(info);
        for (e, is_event) in [(&l.event, true), (&l.method, false)] {
            match &e.kind {
                ExprKind::Name(name) => {
                    let module = self.module.clone();
                    let found = module
                        .and_then(|m| self.member(&m, name))
                        .or_else(|| self.top.get(name).copied())
                        .filter(|&d| (self.defs[d].kind == "event") == is_event);
                    self.used(e.pos, found);
                }
                ExprKind::Field { of, name, name_pos } => {
                    self.expr(of);
                    let found = module_name(&of.ty).and_then(|m| self.member(&m, name));
                    self.used(*name_pos, found);
                }
                _ => self.expr(e),
            }
        }
    }

    /// A data block's values written in braces, `{ speed: 9 }`, for data block `data`.
    fn data_values(&mut self, data: &str, e: &Expr) {
        if let ExprKind::DataValue(fields) = &e.kind {
            for (name, pos, value) in fields {
                let found = self.values.get(&(data.to_string(), name.clone())).copied();
                self.used(*pos, found);
                self.expr(value);
            }
        } else {
            self.expr(e);
        }
    }

    /// Values in a call, each named one pointing at the value of the method it's for.
    fn args(&mut self, args: &[Arg], params: Option<Vec<usize>>) {
        for a in args {
            if let (Some((name, pos)), Some(params)) = (&a.written_name, &params) {
                let found = params.iter().copied().find(|&p| self.defs[p].name == *name);
                self.used(*pos, found);
            }
            self.expr(&a.value);
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Text(_)
            | ExprKind::Bool(_)
            | ExprKind::Nothing
            | ExprKind::Me
            | ExprKind::SelfWord
            | ExprKind::Held(_)
            | ExprKind::Library(_)
            | ExprKind::LibValue { .. }
            | ExprKind::Delta => {}
            ExprKind::Template(pieces) => {
                for p in pieces {
                    if let TextPiece::Value(v, _) = p {
                        self.expr(v);
                    }
                }
            }
            ExprKind::Name(name) => {
                let found = self.plain(name);
                self.used(e.pos, found);
            }
            ExprKind::Call {
                name, args, callee, ..
            } => {
                let module = self.module.clone();
                let (found, params) = match (callee, &module) {
                    (Callee::Method, _) => (
                        self.top.get(name).copied(),
                        self.params.get(&(None, name.clone())).cloned(),
                    ),
                    (Callee::Own, Some(m)) => {
                        let owner = self.method_owner(m, name);
                        (
                            self.member(m, name),
                            owner.and_then(|o| self.params.get(&(Some(o), name.clone())).cloned()),
                        )
                    }
                    _ => (self.plain(name), None),
                };
                self.used(e.pos, found);
                self.args(args, params);
            }
            ExprKind::CallValue { of, args, .. } => {
                self.expr(of);
                self.args(args, None);
            }
            ExprKind::Tool { of, name, args } => {
                self.expr(of);
                if let Some(m) = module_name(&of.ty) {
                    let found = self.member(&m, name);
                    self.used(e.name_at, found);
                }
                self.args(args, None);
            }
            ExprKind::ModuleCall {
                of,
                name,
                args,
                field,
                base,
                ..
            } => {
                self.expr(of);
                // `base.attack()` means the version in the module it's built on.
                let module = base
                    .clone()
                    .or_else(|| module_name(&of.ty))
                    .or_else(|| self.module.clone());
                let mut params = None;
                if let Some(m) = &module {
                    let found = self.member(m, name);
                    self.used(e.name_at, found);
                    if !field {
                        params = self
                            .method_owner(m, name)
                            .and_then(|o| self.params.get(&(Some(o), name.clone())).cloned());
                    }
                }
                self.args(args, params);
            }
            ExprKind::New {
                module,
                module_pos,
                fields,
                kind,
            } => {
                match kind {
                    // Made from a kind: its fields are those of the module the kind names.
                    Some(kind) => self.expr(kind),
                    None => {
                        let found = self.top.get(self.as_written_module(module)).copied();
                        self.used(*module_pos, found);
                    }
                }
                for (name, pos, value) in fields {
                    let field = self.member(module, name);
                    self.used(*pos, field);
                    self.expr(value);
                }
            }
            ExprKind::FieldOf { of, name } | ExprKind::Field { of, name, .. } => {
                if matches!(of.kind, ExprKind::Held(_)) {
                    return;
                }
                self.expr(of);
                let found = match (&of.kind, &of.ty) {
                    (_, Type::Data(d)) => self.values.get(&(d.to_string(), name.clone())).copied(),
                    (ExprKind::Me | ExprKind::SelfWord, ty) => module_name(ty)
                        .or_else(|| self.module.clone())
                        .and_then(|m| self.member(&m, name)),
                    (_, ty) => module_name(ty).and_then(|m| self.member(&m, name)),
                };
                self.used(e.name_at, found);
            }
            ExprKind::ModuleName(name) | ExprKind::BlueprintValue(name) => {
                let found = self.top.get(name).copied();
                self.used(e.pos, found);
            }
            ExprKind::MethodValue { of, name } => match of {
                None => {
                    let found = self.top.get(name).copied();
                    self.used(e.pos, found);
                }
                Some(of) => {
                    self.expr(of);
                    let module = module_name(&of.ty).or_else(|| self.module.clone());
                    let found = module.and_then(|m| self.member(&m, name));
                    self.used(e.name_at, found);
                }
            },
            ExprKind::Like {
                value,
                module,
                module_pos,
                kind,
                ..
            } => {
                self.expr(value);
                // `is c like K?` names a value holding a blueprint; otherwise a module.
                let found = if *kind {
                    self.scopes
                        .iter()
                        .rev()
                        .find_map(|s| s.get(module.as_str()))
                        .copied()
                        .or_else(|| self.top.get(module).copied())
                } else {
                    self.top.get(module).copied()
                };
                self.used(*module_pos, found);
            }
            ExprKind::Block { params, body } => {
                let to = match body {
                    BlockBody::Statements(b) => b.close.line,
                    BlockBody::Value(v) => last_line(v).max(e.pos.line),
                };
                self.scopes.push(HashMap::new());
                self.ends.push(to);
                for p in params {
                    self.type_uses(p.ty_pos, p.pos);
                    self.local(p.pos, &p.name, &p.ty, "parameter");
                }
                match body {
                    BlockBody::Statements(b) => self.block(b),
                    BlockBody::Value(v) => self.expr(v),
                }
                self.ends.pop();
                self.scopes.pop();
            }
            ExprKind::Unary { value, .. }
            | ExprKind::Brackets(value)
            | ExprKind::ToBig(value)
            | ExprKind::Convert(value)
            | ExprKind::Await(value)
            | ExprKind::Part { of: value, .. } => self.expr(value),
            ExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::Either { question, yes, no } => {
                self.expr(question);
                self.expr(yes);
                self.expr(no);
            }
            ExprKind::Range { from, to, by } => {
                self.expr(from);
                self.expr(to);
                if let Some(by) = by {
                    self.expr(by);
                }
            }
            ExprKind::In { value, range } => {
                self.expr(value);
                self.expr(range);
            }
            ExprKind::StateOption {
                state,
                path,
                bare: true,
            } => {
                // `mood: Awake.Alert;`: the parts start where the value does.
                let parts: Vec<String> = path.split('.').map(str::to_string).collect();
                self.path(Some(state), e.pos, &parts);
            }
            ExprKind::StateOption { state, path, .. } => {
                let found = self.top.get(state).copied();
                self.used(e.pos, found);
                let parts: Vec<String> = path.split('.').map(str::to_string).collect();
                if let Some(start) = self.token_at(e.pos) {
                    // `Mood.Awake.Alert`: the parts come after the state's name and a `.`.
                    if let Some(next) = self.tokens[e.pos.file].get(start + 2) {
                        let at = next.pos;
                        self.path(Some(state), at, &parts);
                    }
                }
            }
            ExprKind::Pick { subject, branches } => {
                self.expr(subject);
                let state = state_name(&subject.ty);
                for b in branches {
                    self.path(state.as_deref(), b.pos, &b.path);
                    for (path, pos) in &b.also {
                        self.path(state.as_deref(), *pos, path);
                    }
                    self.expr(&b.value);
                }
            }
            ExprKind::Choose { subject, cases, or } => {
                if let Some(subject) = subject {
                    self.expr(subject);
                }
                for c in cases {
                    c.tests.iter().for_each(|t| self.expr(t));
                    self.expr(&c.then);
                }
                if let Some((_, value)) = or {
                    self.expr(value);
                }
            }
            ExprKind::List(items) => {
                for item in items {
                    if let Some(k) = &item.key {
                        self.expr(k);
                    }
                    self.expr(&item.value);
                }
            }
            ExprKind::Index { of, keys } => {
                self.expr(of);
                keys.iter().for_each(|k| self.expr(k));
            }
            ExprKind::DataValue(_) => match &e.ty {
                Type::Data(d) => {
                    let d = d.to_string();
                    self.data_values(&d, e);
                }
                _ => {
                    if let ExprKind::DataValue(fields) = &e.kind {
                        fields.iter().for_each(|(_, _, v)| self.expr(v));
                    }
                }
            },
            ExprKind::DataField { of, name } => {
                self.expr(of);
                if let Type::Data(d) = &of.ty {
                    let found = self.values.get(&(d.to_string(), name.clone())).copied();
                    self.used(e.name_at, found);
                }
            }
            ExprKind::Attached { of, data, name, .. } => {
                self.expr(of);
                let found = self.values.get(&(data.clone(), name.clone())).copied();
                self.used(e.name_at, found);
            }
            ExprKind::Together { tasks, .. } => tasks.iter().for_each(|t| self.expr(t)),
            ExprKind::Timer { seconds, body, .. } => {
                self.expr(seconds);
                self.block(body);
            }
            ExprKind::Tween(t) => self.tween(t),
        }
    }

    fn tween(&mut self, t: &crate::ast::TweenDef) {
        self.expr(&t.target);
        self.expr(&t.value);
        self.expr(&t.over);
        if let Some(count) = t.count() {
            self.expr(count);
        }
    }

    /// `import Goblin, Mood from "enemies";`: each name a use of what the other file made.
    fn imports(&mut self) {
        for imports in &self.c.imports {
            for (import, from) in imports {
                let Some(from) = *from else { continue };
                for (name, pos) in &import.names {
                    let found = self.by_file.get(&(from, name.clone())).copied();
                    self.used(*pos, found);
                }
            }
        }
    }

    /// What follows a `.` after a module, data block or state: for suggestions.
    fn members(&mut self) {
        let mut tops: Vec<(String, usize)> =
            self.top.iter().map(|(n, &d)| (n.clone(), d)).collect();
        tops.sort_by_key(|(_, d)| *d);
        for (name, id) in tops {
            let members = match self.defs[id].kind {
                "module" | "assembly" => {
                    self.defs[id].can = self.written_names(self.abilities_of(&name));
                    self.module_members(&name)
                }
                "ability" => {
                    let chain = self.ability_chain(&name);
                    self.defs[id].can = self.written_names(chain[1..].to_vec());
                    self.ability_members(&chain)
                }
                "data" => self.listed(self.value_list.get(&name), &name),
                "state" => self.listed(self.option_list.get(&name), &name),
                _ => continue,
            };
            self.defs[id].members = members;
        }
    }

    fn listed(&self, list: Option<&Vec<usize>>, from: &str) -> Vec<Member> {
        list.into_iter()
            .flatten()
            .map(|&d| Member {
                name: self.defs[d]
                    .path
                    .clone()
                    .unwrap_or(self.defs[d].name.clone()),
                kind: self.defs[d].kind,
                ty: self.defs[d].ty.clone(),
                definition: Some(d),
                from: as_written(from, &self.c.renamed),
                private: self.defs[d].private,
                is_static: self.defs[d].is_static,
                regiven: None,
            })
            .collect()
    }

    fn written_names(&self, names: Vec<String>) -> Vec<String> {
        names
            .iter()
            .filter(|n| self.abilities.contains(*n))
            .map(|n| as_written(n, &self.c.renamed))
            .collect()
    }

    /// An ability's methods, with those of the abilities it builds on (unless it lists one of
    /// the same name itself).
    fn ability_members(&self, chain: &[String]) -> Vec<Member> {
        let mut members: Vec<Member> = Vec::new();
        let mut names = HashSet::new();
        for a in chain {
            for member in self.listed(self.member_list.get(a), a) {
                if names.insert(member.name.clone()) {
                    members.push(member);
                }
            }
        }
        members
    }

    /// A module's fields, methods and events, with those it gets through `like` (unless it
    /// has its own of the same name), and the state Cas keeps for it.
    fn module_members(&self, module: &str) -> Vec<Member> {
        let mut members: Vec<Member> = Vec::new();
        let mut names = HashSet::new();
        let mut at = Some(module.to_string());
        let mut steps = 0;
        // The modules looked at so far, nearest first: a field from further up may be given a
        // new starting value, written short, in one of them.
        let mut below: Vec<String> = Vec::new();
        while let Some(m) = at {
            for mut member in self.listed(self.member_list.get(&m), &m) {
                if member.kind == "field" {
                    member.regiven = below
                        .iter()
                        .find_map(|b| self.regiven.get(&(b.clone(), member.name.clone())))
                        .cloned();
                }
                if names.insert(member.name.clone()) {
                    members.push(member);
                }
            }
            below.push(m.clone());
            steps += 1;
            at = self
                .likes
                .get(&m)
                .cloned()
                .filter(|_| steps <= self.likes.len());
        }
        if let Some(state) = self.state_of_module(module) {
            let state = as_written(&state, &self.c.renamed);
            for (name, ty) in [
                ("state", state.clone()),
                ("stateTime", "float".to_string()),
                ("stateOrigin", state),
            ] {
                members.push(Member {
                    name: name.to_string(),
                    kind: "kept",
                    ty,
                    definition: None,
                    from: as_written(module, &self.c.renamed),
                    private: false,
                    is_static: false,
                    regiven: None,
                });
            }
        }
        members
    }
}

/// Tokens with the tokens of each value in text put in their place.
fn flatten(tokens: Vec<Token>, into: &mut Vec<Token>) {
    for t in tokens {
        if let Kind::Template(pieces) = &t.kind {
            let inner: Vec<Vec<Token>> = pieces
                .iter()
                .filter_map(|p| match p {
                    Piece::Value(ts, _, _) => Some(ts.clone()),
                    Piece::Text(_) => None,
                })
                .collect();
            into.push(t);
            for ts in inner {
                flatten(ts, into);
            }
        } else {
            into.push(t);
        }
    }
}

fn module_name(ty: &Type) -> Option<String> {
    match ty {
        Type::Module(m) => Some(m.to_string()),
        // A `K` has the fields and methods of what it fits.
        Type::BlueprintOf(k) => k.bound.as_ref().map(|b| b.to_string()),
        _ => None,
    }
}

fn state_name(ty: &Type) -> Option<String> {
    match ty {
        Type::State(s) => Some(s.to_string()),
        _ => None,
    }
}

/// The last line any part of a value starts on.
fn last_line(e: &Expr) -> usize {
    let mut last = e.pos.line.max(e.name_at.line);
    crate::walk::expr(e, &mut |inner: &Expr| {
        last = last.max(inner.pos.line).max(inner.name_at.line);
    });
    last
}

/// A field's hints for the JSON: a range's ends as the field's type writes numbers (an `int`'s
/// digits, a `float` always with its point, a `bigInt`'s digits as text).
fn field_hints(f: &crate::ast::FieldDef) -> super::FieldHints {
    let end = |n: &crate::ast::HintNumber| match &f.ty {
        Type::BigInt => format!("\"{}\"", n.text),
        Type::Float if n.whole => format!("{}.0", n.text),
        _ => n.text.clone(),
    };
    super::FieldHints {
        range: f.hints.range.as_ref().map(|r| (end(&r.low), end(&r.high))),
        tip: match &f.hints.tip {
            Some((tip, _, false)) => Some(tip.clone()),
            _ => None,
        },
        group: f.group.as_ref().map(|(g, _)| g.clone()),
    }
}
