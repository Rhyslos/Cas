//! The shape of a program, as reloading compares it: what's made at the top of each file, each
//! module's fields and pieces of code, each state's options and each data block's values, with
//! the text each piece of code is written with, so a change can be told.

use crate::ast::{ModuleDef, OptionDef, Program, Statement, Type};

/// A program's shape, by its inside names (see [`crate::project`]); names are shown as written.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    /// Each file's name as shown in messages, by its number.
    pub names: Vec<String>,
    /// Inside names given to names that would clash, with the names as written.
    pub renamed: Vec<(String, String)>,
    pub tops: Vec<Top>,
    pub modules: Vec<ModuleShape>,
    pub states: Vec<StateShape>,
    pub data: Vec<DataShape>,
    /// Every piece of code: methods, `init`, `update`, `enter` and `exit` blocks.
    pub code: Vec<Code>,
}

/// Where something is written: its file (by name) and line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub file: String,
    pub line: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopKind {
    Variable,
    Method,
    State,
    /// A single module, which the top of the file holds by its name.
    Module,
}

/// A name made at the top of a file.
#[derive(Clone, Debug)]
pub struct Top {
    pub name: String,
    pub kind: TopKind,
    /// A variable's type, as Cas writes it.
    pub ty: String,
    /// A variable's statement as written, to tell when its starting value changed.
    pub text: String,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct ModuleShape {
    pub name: String,
    pub like: Option<String>,
    pub fields: Vec<FieldShape>,
    /// Its static fields, kept apart: each is one value, belonging to the module.
    pub statics: Vec<FieldShape>,
    /// The type of its own state, if it has one.
    pub state: Option<String>,
    /// Its links, as written, to tell when they change.
    pub links: String,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct FieldShape {
    pub name: String,
    pub ty: String,
    pub text: String,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct StateShape {
    pub name: String,
    /// Its options a value can be in (not groups), as paths, in order.
    pub options: Vec<String>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct DataShape {
    pub name: String,
    /// Each value's name and type.
    pub values: Vec<(String, String)>,
    pub place: Place,
}

/// A piece of code, named as the call stack names it (`Goblin.hit`, `update Angry in Goblin`).
#[derive(Clone, Debug)]
pub struct Code {
    pub name: String,
    /// The module it's written in, if any.
    pub module: Option<String>,
    pub text: String,
    pub place: Place,
}

impl Shape {
    /// The shape of a checked program, whose files' texts are `sources` and names `names`.
    pub fn of(
        program: &Program,
        sources: &[String],
        names: &[String],
        renamed: &[(String, String)],
    ) -> Shape {
        let lines: Vec<Vec<&str>> = sources.iter().map(|s| s.lines().collect()).collect();
        let text = |file: usize, from: usize, to: usize| -> String {
            let Some(lines) = lines.get(file) else {
                return String::new();
            };
            let from = from.max(1);
            let to = to.max(from).min(lines.len());
            lines
                .get(from - 1..to)
                .unwrap_or_default()
                .iter()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let place = |file: usize, line: usize| Place {
            file: names
                .get(file)
                .or(names.first())
                .cloned()
                .unwrap_or_default(),
            line,
        };
        let mut shape = Shape {
            names: names.to_vec(),
            renamed: renamed.to_vec(),
            ..Shape::default()
        };
        for s in &program.statements {
            match s {
                Statement::Declare(d) => shape.tops.push(Top {
                    name: d.name.clone(),
                    kind: TopKind::Variable,
                    ty: d.ty.word(),
                    text: text(d.pos.file, d.pos.line, d.pos.line),
                    place: place(d.pos.file, d.pos.line),
                }),
                Statement::Method(m) => {
                    shape.tops.push(Top {
                        name: m.name.clone(),
                        kind: TopKind::Method,
                        ty: String::new(),
                        text: String::new(),
                        place: place(m.pos.file, m.pos.line),
                    });
                    shape.code.push(Code {
                        name: m.name.clone(),
                        module: None,
                        text: text(m.pos.file, m.pos.line, m.body.close.line),
                        place: place(m.pos.file, m.pos.line),
                    });
                }
                Statement::State(d) => {
                    shape.tops.push(Top {
                        name: d.name.clone(),
                        kind: TopKind::State,
                        ty: String::new(),
                        text: String::new(),
                        place: place(d.pos.file, d.pos.line),
                    });
                    let mut options = Vec::new();
                    option_paths("", &d.options, &mut options);
                    shape.states.push(StateShape {
                        name: d.name.clone(),
                        options,
                        place: place(d.pos.file, d.pos.line),
                    });
                }
                Statement::Data(d) => shape.data.push(DataShape {
                    name: d.name.clone(),
                    values: d
                        .values
                        .iter()
                        .map(|v| (v.name.clone(), v.ty.word()))
                        .collect(),
                    place: place(d.pos.file, d.pos.line),
                }),
                Statement::Module(d) => {
                    if d.one_of_a_kind {
                        shape.tops.push(Top {
                            name: d.name.clone(),
                            kind: TopKind::Module,
                            ty: d.name.clone(),
                            text: String::new(),
                            place: place(d.pos.file, d.pos.line),
                        });
                    }
                    shape.module(d, &text, &place);
                }
                _ => {}
            }
        }
        shape
    }

    fn module(
        &mut self,
        d: &ModuleDef,
        text: &dyn Fn(usize, usize, usize) -> String,
        place: &dyn Fn(usize, usize) -> Place,
    ) {
        let file = d.pos.file;
        let field_shape = |f: &crate::ast::FieldDef| FieldShape {
            name: f.name.clone(),
            ty: f.ty.word(),
            text: text(file, f.pos.line, f.pos.line),
            line: f.pos.line,
        };
        let statics = d
            .has
            .iter()
            .flat_map(|h| &h.fields)
            .filter(|f| f.is_static)
            .map(field_shape)
            .collect();
        let fields = d
            .has
            .iter()
            .flat_map(|h| &h.fields)
            .filter(|f| !f.is_static)
            .map(|f| FieldShape {
                name: f.name.clone(),
                // A part is told from a field holding a module of the same type.
                ty: if f.value.is_none() {
                    format!("part {}", f.ty.word())
                } else {
                    f.ty.word()
                },
                text: text(file, f.pos.line, f.pos.line),
                line: f.pos.line,
            })
            .collect();
        let state = d
            .has
            .as_ref()
            .and_then(|h| h.state.as_ref())
            .map(|(_, value)| match &value.ty {
                Type::State(name) => name.to_string(),
                other => other.word(),
            });
        let links = d
            .links
            .iter()
            .map(|l| text(file, l.pos.line, l.pos.line))
            .collect::<Vec<_>>()
            .join("\n");
        let code = |name: String, from: usize, to: usize| Code {
            name,
            module: Some(d.name.clone()),
            text: text(file, from, to),
            place: place(file, from),
        };
        if let Some((pos, body)) = &d.init {
            self.code.push(code(
                format!("init in {}", d.name),
                pos.line,
                body.close.line,
            ));
        }
        for m in &d.methods {
            self.code.push(code(
                format!("{}.{}", d.name, m.name),
                m.pos.line,
                m.body.close.line,
            ));
        }
        for r in &d.reactions {
            let word = r.kind.word();
            let name = if r.path.is_empty() {
                format!("{word} in {}", d.name)
            } else {
                format!("{word} {} in {}", r.path.join("."), d.name)
            };
            self.code.push(code(name, r.pos.line, r.body.close.line));
        }
        self.modules.push(ModuleShape {
            name: d.name.clone(),
            like: d.like.as_ref().map(|(name, _)| name.clone()),
            fields,
            statics,
            state,
            links,
            place: place(file, d.pos.line),
        });
    }

    /// A name as written, for messages.
    pub fn shown(&self, name: &str) -> String {
        crate::project::as_written(name, &self.renamed)
    }
}

/// The paths of a state's options a value can be in, in order: `Calm`, `Busy.Eating`.
fn option_paths(before: &str, options: &[OptionDef], out: &mut Vec<String>) {
    for o in options {
        let path = if before.is_empty() {
            o.name.clone()
        } else {
            format!("{before}.{}", o.name)
        };
        if o.inner.is_empty() {
            out.push(path);
        } else {
            option_paths(&path, &o.inner, out);
        }
    }
}
