//! Reading and writing a module's fields by name, with Cas's types: for a host's Properties
//! panel, and for saving a game and loading it again (docs/host-api.md).
//!
//! Every write is checked against the field's type before anything changes, and a value that
//! doesn't fit changes nothing: the [`Refused`] says why in plain words, and how to put it
//! right. The checks are the runtime's own (`src/luau/host.luau`), so a host written in Luau
//! gets the same ones.

use mlua::{Function, Lua, Table, Value as LuaValue};

use super::value::{Module, Value};

/// Why a host's read or write was refused, in plain words with the way forward: "`hp` is an
/// `int`, a whole number, so it can't hold 2.5, a `float`. Give it a whole number, like 3."
#[derive(Clone, Debug, PartialEq)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

impl From<mlua::Error> for Refused {
    fn from(error: mlua::Error) -> Refused {
        Refused(message_of(&error))
    }
}

/// The plain message inside an error from Luau.
fn message_of(error: &mlua::Error) -> String {
    let text = match error {
        mlua::Error::RuntimeError(text) => text.clone(),
        mlua::Error::CallbackError { cause, .. } => message_of(cause),
        other => other.to_string(),
    };
    text.split("\nstack traceback:")
        .next()
        .unwrap_or_default()
        .to_string()
}

/// One of a module's fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    /// Its type as Cas writes it: `int`, `Array(Vector3)`, `Mood`, `Goblin`.
    pub ty: String,
    /// Written `private`. A host may still read and write it.
    pub private: bool,
    /// Written `static`: one value, shared by every copy (see [`Fields::statics`]).
    pub is_static: bool,
    /// Written `lock`. A host may still write it, as when loading a save.
    pub locked: bool,
    /// A part of an assembly, made and destroyed with it: it can be read, and its own fields
    /// changed, but it can't be swapped for another.
    pub part: bool,
    pub value: Value,
    /// Hints for a Properties panel, written after the field's value (decision 163): the
    /// range its number should stay in (`Int`s for an `int`, `Float`s for a `float`, `BigInt`s
    /// for a `bigInt`), a tip saying what it's for, and the `group` heading it's under. Cas
    /// never clamps a value to its range: a host showing a slider keeps it there itself.
    pub hints: Hints,
}

/// What a Properties panel shows beside a field: `float speed: 5 (0..10, "How fast it
/// walks");` under `group "Movement";`. Each is `None` when it isn't written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hints {
    pub range: Option<(Value, Value)>,
    pub tip: Option<String>,
    pub group: Option<String>,
}

/// Everything one module holds, as plain values: its state, every field (private and locked
/// ones too, but not what only the program's own code makes: methods kept as values, tasks,
/// timers and cooldowns), and each of its parts, the same way. What a host keeps to save the module, and
/// gives [`Fields::restore`] to load it again.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// The module's name, as written.
    pub module: String,
    /// Its own state's option, when it has a state.
    pub state: Option<Value>,
    /// Its fields but parts, in the order written (those it gets with `like` first).
    pub fields: Vec<(String, Value)>,
    /// Its parts, each by its field's name.
    pub parts: Vec<(String, Snapshot)>,
}

/// A running program's fields, reached by a host: given the program's Luau and the runtime's
/// helpers (`V`). [`crate::host::Hosted::fields`] gives one; a host that loads the runtime
/// itself makes its own with [`Fields::new`].
pub struct Fields<'a> {
    lua: &'a Lua,
    helpers: &'a Table,
}

impl<'a> Fields<'a> {
    pub fn new(lua: &'a Lua, helpers: &'a Table) -> Fields<'a> {
        Fields { lua, helpers }
    }

    /// Tells the runtime the names written for inside names (a program of several files gives
    /// one of two names written alike another inside name: [`crate::project::Translated`]'s
    /// `renamed`), so values and messages show them as written. `Hosted` does this itself.
    pub fn know_names(&self, renamed: &[(String, String)]) -> Result<(), Refused> {
        let names = self.lua.create_table()?;
        for (inside, written) in renamed {
            names.set(inside.as_str(), written.as_str())?;
        }
        self.helpers.set("host_names", names)?;
        Ok(())
    }

    fn call<R: mlua::FromLuaMulti>(
        &self,
        name: &str,
        args: impl mlua::IntoLuaMulti,
    ) -> Result<R, Refused> {
        let f: Function = self.helpers.get(name)?;
        Ok(f.call(args)?)
    }

    /// Every field of a module (but its static ones), in the order written, those it gets with
    /// `like` first, each with its current value.
    pub fn list(&self, module: &Module) -> Result<Vec<Field>, Refused> {
        let (list, _, _): (Table, LuaValue, String) = self.call("host_list", module.0.clone())?;
        fields_of(&list)
    }

    /// The value of a module's field called `name`.
    pub fn get(&self, module: &Module, name: &str) -> Result<Value, Refused> {
        let plain: Table = self.call("host_read", (module.0.clone(), name))?;
        Ok(Value::from_plain(&plain)?)
    }

    /// Gives a module's field called `name` a value, checked first: a value that doesn't fit
    /// its type changes nothing.
    pub fn set(&self, module: &Module, name: &str, value: &Value) -> Result<(), Refused> {
        let plain = value.to_plain(self.lua)?;
        self.call("host_write", (module.0.clone(), name, plain, false))
    }

    /// Whether [`Fields::set`] would take this value, without changing anything: for a
    /// Properties panel checking what's typed in.
    pub fn check(&self, module: &Module, name: &str, value: &Value) -> Result<(), Refused> {
        let plain = value.to_plain(self.lua)?;
        self.call("host_write", (module.0.clone(), name, plain, true))
    }

    /// The option a module's own state is in, or `None` when it has no state.
    pub fn state(&self, module: &Module) -> Result<Option<Value>, Refused> {
        let (_, state, _): (Table, Option<Table>, String) =
            self.call("host_list", module.0.clone())?;
        state
            .map(|s| Value::from_plain(&s))
            .transpose()
            .map_err(Refused::from)
    }

    /// Puts a module in another of its state's options, as its own code would: `exit` runs for
    /// the options it leaves and `enter` for those it comes into. `option` is a
    /// [`Value::Option`].
    pub fn set_state(&self, module: &Module, option: &Value) -> Result<(), Refused> {
        let plain = option.to_plain(self.lua)?;
        self.call("host_set_state", (module.0.clone(), plain, false, false))
    }

    /// Puts a module in another of its state's options quietly, as when a save is loaded: no
    /// `exit` or `enter` runs, and what the options it leaves had started (timers, waiting
    /// code) stops. `stateTime` counts from now.
    pub fn load_state(&self, module: &Module, option: &Value) -> Result<(), Refused> {
        let plain = option.to_plain(self.lua)?;
        self.call("host_set_state", (module.0.clone(), plain, true, false))
    }

    /// The static fields of the module called `module` (as written), with those of the modules
    /// it's built on, each with its value: one value each, shared by every copy.
    pub fn statics(&self, module: &str) -> Result<Vec<Field>, Refused> {
        let list: Table = self.call("host_statics", module)?;
        fields_of(&list)
    }

    /// The value of a static field.
    pub fn get_static(&self, module: &str, name: &str) -> Result<Value, Refused> {
        let plain: Table = self.call("host_read_static", (module, name))?;
        Ok(Value::from_plain(&plain)?)
    }

    /// Gives a static field a value, checked first as [`Fields::set`] does.
    pub fn set_static(&self, module: &str, name: &str, value: &Value) -> Result<(), Refused> {
        let plain = value.to_plain(self.lua)?;
        self.call("host_write_static", (module, name, plain, false))
    }

    /// The single module called `module` (as written: `"Game"`), since 0.40: a module like
    /// any other, for [`Fields::list`], [`Fields::get`], [`Fields::set`], [`Fields::check`],
    /// [`Fields::set_state`], [`Fields::load_state`] and [`Fields::snapshot`]. Single modules
    /// are made as the program starts (`Hosted::start`), before its first line runs; before
    /// that, a name that isn't a single module's, and a template's name are each refused, in
    /// plain words.
    pub fn single(&self, module: &str) -> Result<Module, Refused> {
        let table: Table = self.call("host_single", module)?;
        Ok(Module(table))
    }

    /// The names of the program's single modules, as written, in alphabetical order (0.40).
    pub fn singles(&self) -> Result<Vec<String>, Refused> {
        let names: Table = self.call("single_names", ())?;
        Ok(names
            .sequence_values::<String>()
            .collect::<mlua::Result<_>>()?)
    }

    /// Everything a module holds, to save it: see [`Snapshot`].
    pub fn snapshot(&self, module: &Module) -> Result<Snapshot, Refused> {
        let (list, state, name): (Table, Option<Table>, String) =
            self.call("host_list", module.0.clone())?;
        let mut snapshot = Snapshot {
            module: name,
            state: state.map(|s| Value::from_plain(&s)).transpose()?,
            fields: Vec::new(),
            parts: Vec::new(),
        };
        for field in fields_of(&list)? {
            match (field.part, field.value) {
                (true, Value::Module(part)) => {
                    snapshot.parts.push((field.name, self.snapshot(&part)?));
                }
                // What only the program's own code makes (a method kept as a value, a
                // `Task`, a `Timer`, a `Cooldown`, a `Spring`, a `Tween`, a `Random`) can't be
                // given back by a host.
                (true, _) | (false, Value::Other { .. }) => {}
                (false, value) => snapshot.fields.push((field.name, value)),
            }
        }
        Ok(snapshot)
    }

    /// Gives a module back everything a [`Snapshot`] holds: every field, its parts' fields, and
    /// its state, put in quietly as [`Fields::load_state`] does. Everything is checked before
    /// anything changes, so a snapshot that doesn't fit (a field that's gone, a value of
    /// another type) changes nothing, and the [`Refused`] names the first thing that didn't
    /// fit. Fields the snapshot doesn't name keep their values.
    pub fn restore(&self, module: &Module, snapshot: &Snapshot) -> Result<(), Refused> {
        self.restoring(module, snapshot, true)?;
        self.restoring(module, snapshot, false)
    }

    fn restoring(&self, module: &Module, snapshot: &Snapshot, check: bool) -> Result<(), Refused> {
        let (list, _, name): (Table, LuaValue, String) =
            self.call("host_list", module.0.clone())?;
        if name != snapshot.module {
            return Err(Refused(format!(
                "This snapshot is of {}, and the module given is {}, so it can't be put back \
                 into it. Give it a `{}`.",
                crate::ast::a(&snapshot.module),
                crate::ast::a(&name),
                snapshot.module
            )));
        }
        for (field, value) in &snapshot.fields {
            let plain = value.to_plain(self.lua)?;
            self.call::<()>(
                "host_write",
                (module.0.clone(), field.as_str(), plain, check),
            )?;
        }
        let fields = fields_of(&list)?;
        for (part_name, part) in &snapshot.parts {
            let Some(Value::Module(held)) = fields
                .iter()
                .find(|f| f.part && f.name == *part_name)
                .map(|f| f.value.clone())
            else {
                return Err(Refused(format!(
                    "`{name}` has no part called `{part_name}`, so the snapshot's `{part_name}` \
                     can't be put back. Take it out of the snapshot."
                )));
            };
            self.restoring(&held, part, check)?;
        }
        if let Some(state) = &snapshot.state {
            let plain = state.to_plain(self.lua)?;
            self.call::<()>("host_set_state", (module.0.clone(), plain, true, check))?;
        }
        Ok(())
    }
}

/// The fields in a list the runtime gave.
/// A range's ends, from `{ type, low, high }` with the ends as written.
fn range_of(r: &Table) -> Result<(Value, Value), Refused> {
    let ty: String = r.get(1)?;
    let end = |i: usize| -> Result<Value, Refused> {
        let text: String = r.get(i)?;
        let bad = || Refused(format!("A range's end `{text}` isn't a number."));
        Ok(match ty.as_str() {
            "int" => Value::Int(text.parse().map_err(|_| bad())?),
            "bigInt" => Value::BigInt(text),
            _ => Value::Float(text.parse().map_err(|_| bad())?),
        })
    };
    Ok((end(2)?, end(3)?))
}

fn fields_of(list: &Table) -> Result<Vec<Field>, Refused> {
    let mut out = Vec::new();
    for entry in list.sequence_values::<Table>() {
        let entry = entry?;
        out.push(Field {
            name: entry.get("name")?,
            ty: entry.get("type")?,
            private: entry.get("private")?,
            is_static: entry.get("static")?,
            locked: entry.get("lock")?,
            part: entry.get("part")?,
            value: Value::from_plain(&entry.get::<Table>("value")?)?,
            hints: Hints {
                range: entry
                    .get::<Option<Table>>("range")?
                    .map(|r| range_of(&r))
                    .transpose()?,
                tip: entry.get("tip")?,
                group: entry.get("group")?,
            },
        });
    }
    Ok(out)
}
