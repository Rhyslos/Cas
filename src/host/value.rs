//! Cas's values as a host reads and writes them: [`Value`], and how each goes to and from the
//! plain tables the runtime's host side takes and gives (`src/luau/host.luau`), where every
//! value has its type spelled out (`{ t = "float", v = 2.5 }`), since Luau can't tell 3.0 from 3.

use mlua::{Lua, Table, Value as Lua_};

/// A Cas value, as a host reads and writes it: the same values `print` shows, each with its
/// type, so an `int` and a `float` are never mixed up.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `nothing`, which any field may hold.
    Nothing,
    /// A whole number, from -9007199254740991 to 9007199254740991.
    Int(i64),
    /// A `bigInt`, as its digits (`"-123456789012345678901"`).
    BigInt(String),
    Float(f64),
    Bool(bool),
    /// Text: a `string`.
    Text(String),
    Vector2([f64; 2]),
    Vector3([f64; 3]),
    /// A `Rotation`: its turns about x, y and z, in degrees, as written in Cas.
    Rotation([f64; 3]),
    /// A `Colour`: red, green, blue and how see-through (alpha), each from 0 to 1.
    Colour([f64; 4]),
    /// One of a state's options: `Mood.Calm` is state `Mood`, option `Calm`; an option inside
    /// another is named by its path (`Combat.Melee`).
    Option {
        state: String,
        option: String,
    },
    /// A data block, by its name, with every one of its values by name, in the order written.
    Data {
        name: String,
        values: Vec<(String, Value)>,
    },
    /// An array: each item with its key (an `Int` for the positions 0, 1, 2…, `Text`, or an
    /// `Option`), in order.
    Array(Vec<(Value, Value)>),
    /// A grid, its squares row by row: the square at x, y is `squares[y * width + x]`.
    Grid {
        width: usize,
        height: usize,
        squares: Vec<Value>,
    },
    /// A module, by reference: the very one the game holds, never a copy.
    Module(Module),
    /// One of the host's own things, standing in for a module of its library (`V.stand_in`,
    /// docs/host-api.md, "A host's own things"), since 0.40: the library module's name as
    /// written (`"Entity"`), the host's own handle for it as given to `V.stand_in` (such as
    /// the entity's ID), and the stand-in itself, by reference, so a host that keys its own
    /// tables by the stand-in still finds it. A stand-in the host says is gone is `Nothing`,
    /// as game code sees it. Written back (`Fields::set`, `restore`, `Hosted::finish`, …), the
    /// `thing` is what's given; `module` and `handle` only describe it.
    StandIn {
        module: String,
        handle: Option<Handle>,
        thing: Module,
    },
    /// A `Blueprint`: the name of one of the program's modules, as written (decision 162).
    /// Called `Value::Kind` until 0.24, when the type was renamed (decision 177).
    Blueprint(String),
    /// What a host can read but never give: a method kept as a value, a `Task`, a `Timer`, a
    /// `Cooldown`, a `Spring`, a `Tween` or a game's own `Random`. Its type as Cas writes it, and how `print` shows it.
    Other {
        kind: String,
        text: String,
    },
}

/// The host's own handle for one of its stand-ins, as it gave it to `V.stand_in` (0.40): a
/// number or text, kept by Cas for the host and never used. A whole number comes back as
/// `Int`, any other number as `Float`.
#[derive(Clone, Debug, PartialEq)]
pub enum Handle {
    Int(i64),
    Float(f64),
    Text(String),
}

/// A module made by the game, by reference: the same one the program holds. Two are equal only
/// when they're the very same module.
#[derive(Clone)]
pub struct Module(pub Table);

impl Module {
    /// The module's Luau table, as `V.attach` gave it back.
    pub fn table(&self) -> &Table {
        &self.0
    }

    /// Its module's name, as written (`Goblin`), or `None` when it isn't one Cas made.
    pub fn name(&self) -> Option<String> {
        let meta = self.0.metatable()?;
        meta.raw_get::<Option<String>>("__shown").ok().flatten()
    }
}

impl From<Table> for Module {
    fn from(table: Table) -> Module {
        Module(table)
    }
}

impl PartialEq for Module {
    fn eq(&self, other: &Module) -> bool {
        self.0.to_pointer() == other.0.to_pointer()
    }
}

impl std::fmt::Debug for Module {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Module({} at {:?})",
            self.name().unwrap_or_else(|| "?".to_string()),
            self.0.to_pointer()
        )
    }
}

impl Value {
    /// The value as the runtime's plain table.
    pub(crate) fn to_plain(&self, lua: &Lua) -> mlua::Result<Table> {
        let t = lua.create_table_with_capacity(0, 3)?;
        let numbers = |list: &[f64]| lua.create_sequence_from(list.iter().copied());
        match self {
            Value::Nothing => t.raw_set("t", "nothing")?,
            Value::Int(n) => {
                t.raw_set("t", "int")?;
                t.raw_set("v", *n as f64)?;
            }
            Value::BigInt(digits) => {
                t.raw_set("t", "bigInt")?;
                t.raw_set("v", digits.as_str())?;
            }
            Value::Float(x) => {
                t.raw_set("t", "float")?;
                t.raw_set("v", *x)?;
            }
            Value::Bool(b) => {
                t.raw_set("t", "bool")?;
                t.raw_set("v", *b)?;
            }
            Value::Text(s) => {
                t.raw_set("t", "string")?;
                t.raw_set("v", s.as_str())?;
            }
            Value::Vector2(v) => {
                t.raw_set("t", "Vector2")?;
                t.raw_set("v", numbers(v)?)?;
            }
            Value::Vector3(v) => {
                t.raw_set("t", "Vector3")?;
                t.raw_set("v", numbers(v)?)?;
            }
            Value::Rotation(v) => {
                t.raw_set("t", "Rotation")?;
                t.raw_set("v", numbers(v)?)?;
            }
            Value::Colour(v) => {
                t.raw_set("t", "Colour")?;
                t.raw_set("v", numbers(v)?)?;
            }
            Value::Option { state, option } => {
                t.raw_set("t", "option")?;
                t.raw_set("state", state.as_str())?;
                t.raw_set("v", option.as_str())?;
            }
            Value::Data { name, values } => {
                t.raw_set("t", "data")?;
                t.raw_set("name", name.as_str())?;
                let list = lua.create_table_with_capacity(0, 0)?;
                for (name, value) in values {
                    let pair = lua.create_table_with_capacity(2, 0)?;
                    pair.raw_push(name.as_str())?;
                    pair.raw_push(value.to_plain(lua)?)?;
                    list.raw_push(pair)?;
                }
                t.raw_set("v", list)?;
            }
            Value::Array(items) => {
                t.raw_set("t", "array")?;
                let list = lua.create_table_with_capacity(0, 0)?;
                for (key, item) in items {
                    let pair = lua.create_table_with_capacity(2, 0)?;
                    pair.raw_push(key.to_plain(lua)?)?;
                    pair.raw_push(item.to_plain(lua)?)?;
                    list.raw_push(pair)?;
                }
                t.raw_set("v", list)?;
            }
            Value::Grid {
                width,
                height,
                squares,
            } => {
                t.raw_set("t", "grid")?;
                t.raw_set("w", *width as f64)?;
                t.raw_set("h", *height as f64)?;
                let list = lua.create_table_with_capacity(0, 0)?;
                for square in squares {
                    list.raw_push(square.to_plain(lua)?)?;
                }
                t.raw_set("v", list)?;
            }
            Value::Module(m) => {
                t.raw_set("t", "module")?;
                t.raw_set("v", m.0.clone())?;
            }
            Value::StandIn { thing, .. } => {
                t.raw_set("t", "stand_in")?;
                t.raw_set("v", thing.0.clone())?;
            }
            Value::Blueprint(name) => {
                t.raw_set("t", "kind")?;
                t.raw_set("v", name.as_str())?;
            }
            Value::Other { kind, text } => {
                t.raw_set("t", "other")?;
                t.raw_set("kind", kind.as_str())?;
                t.raw_set("v", text.as_str())?;
            }
        }
        Ok(t)
    }

    /// The value from the runtime's plain table.
    pub(crate) fn from_plain(t: &Table) -> mlua::Result<Value> {
        let kind: String = t.get("t")?;
        let numbers = |count: usize| -> mlua::Result<Vec<f64>> {
            let list: Vec<f64> = t
                .get::<Table>("v")?
                .sequence_values::<f64>()
                .collect::<mlua::Result<_>>()?;
            if list.len() == count {
                Ok(list)
            } else {
                Err(mlua::Error::runtime(
                    "a vector with the wrong count of numbers",
                ))
            }
        };
        let pairs = || -> mlua::Result<Vec<(Table, Table)>> {
            t.get::<Table>("v")?
                .sequence_values::<Table>()
                .map(|pair| {
                    let pair = pair?;
                    Ok((pair.raw_get(1)?, pair.raw_get(2)?))
                })
                .collect()
        };
        Ok(match kind.as_str() {
            "nothing" => Value::Nothing,
            "int" => Value::Int(t.get::<f64>("v")? as i64),
            "bigInt" => Value::BigInt(t.get("v")?),
            "float" => Value::Float(t.get("v")?),
            "bool" => Value::Bool(t.get("v")?),
            "string" => Value::Text(t.get::<mlua::LuaString>("v")?.to_string_lossy()),
            "Vector2" => {
                let v = numbers(2)?;
                Value::Vector2([v[0], v[1]])
            }
            "Vector3" => {
                let v = numbers(3)?;
                Value::Vector3([v[0], v[1], v[2]])
            }
            "Rotation" => {
                let v = numbers(3)?;
                Value::Rotation([v[0], v[1], v[2]])
            }
            "Colour" => {
                let v = numbers(4)?;
                Value::Colour([v[0], v[1], v[2], v[3]])
            }
            "option" => Value::Option {
                state: t.get("state")?,
                option: t.get("v")?,
            },
            "data" => {
                let list: Table = t.get("v")?;
                let mut values = Vec::new();
                for pair in list.sequence_values::<Table>() {
                    let pair = pair?;
                    values.push((pair.raw_get(1)?, Value::from_plain(&pair.raw_get(2)?)?));
                }
                Value::Data {
                    name: t.get("name")?,
                    values,
                }
            }
            "array" => Value::Array(
                pairs()?
                    .iter()
                    .map(|(k, v)| Ok((Value::from_plain(k)?, Value::from_plain(v)?)))
                    .collect::<mlua::Result<_>>()?,
            ),
            "grid" => Value::Grid {
                width: t.get::<f64>("w")? as usize,
                height: t.get::<f64>("h")? as usize,
                squares: t
                    .get::<Table>("v")?
                    .sequence_values::<Table>()
                    .map(|s| Value::from_plain(&s?))
                    .collect::<mlua::Result<_>>()?,
            },
            "kind" => Value::Blueprint(t.get("v")?),
            "module" => match t.get::<Lua_>("v")? {
                Lua_::Table(m) => Value::Module(Module(m)),
                _ => Value::Nothing,
            },
            "stand_in" => match t.get::<Lua_>("v")? {
                Lua_::Table(thing) => Value::StandIn {
                    module: t.get("m")?,
                    handle: match t.get::<Lua_>("h")? {
                        Lua_::Integer(n) => Some(Handle::Int(n)),
                        Lua_::Number(n) if n.fract() == 0.0 && n.abs() <= 9007199254740991.0 => {
                            Some(Handle::Int(n as i64))
                        }
                        Lua_::Number(n) => Some(Handle::Float(n)),
                        Lua_::String(s) => Some(Handle::Text(s.to_string_lossy())),
                        _ => None,
                    },
                    thing: Module(thing),
                },
                _ => Value::Nothing,
            },
            _ => Value::Other {
                kind: t.get::<Option<String>>("kind")?.unwrap_or_default(),
                text: t
                    .get::<Option<mlua::LuaString>>("v")?
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_default(),
            },
        })
    }
}
