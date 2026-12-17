//! Work the engine does: `async` methods of the host's library answered later, on the host's
//! own time (docs/host-api.md, "Work the engine does"). Since 0.37.
//!
//! The host marks its version of an `async` method with [`Hosted::later`] (`V.later` in Luau).
//! Each call then gets a [`Pending`], which the host hands to its worker threads; the call's
//! waiting code waits. The host answers on its own thread with [`Hosted::finish`] or
//! [`Hosted::fail`] (or the same on an [`Answers`] it keeps), and the waiting code goes on as
//! the next frame begins, in the order the host answered. Calls Cas stops waiting for are
//! listed by [`Hosted::take_cancelled`], each once, so the engine can drop their work.

use mlua::{FromLua, Function, IntoLua, Lua, Table};

use super::{Hosted, Value};
use crate::run::{problem, Stop};

/// One call of an `async` method that the host answers later: a small number, new for each
/// call, that the engine's worker threads can carry (`Send` and `Copy`). Given to the host's
/// function marked with [`Hosted::later`]; answered with [`Hosted::finish`] or
/// [`Hosted::fail`]. In Luau it's a plain number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pending(pub u64);

impl FromLua for Pending {
    fn from_lua(value: mlua::Value, lua: &Lua) -> mlua::Result<Pending> {
        let n = f64::from_lua(value, lua)?;
        if n >= 1.0 && n.fract() == 0.0 && n <= 9_007_199_254_740_991.0 {
            Ok(Pending(n as u64))
        } else {
            Err(mlua::Error::runtime(format!(
                "A `Pending` is a whole number from 1 up, as `V.later` gives one, and this was \
                 {n}."
            )))
        }
    }
}

impl IntoLua for Pending {
    fn into_lua(self, _: &Lua) -> mlua::Result<mlua::Value> {
        Ok(mlua::Value::Number(self.0 as f64))
    }
}

/// Answers the host's calls of `async` methods marked with [`Hosted::later`]: the same as
/// [`Hosted::finish`] and [`Hosted::fail`], for keeping where the host has no [`Hosted`] at
/// hand, such as its own Rust functions called while a frame runs. Cheap to clone; never
/// `Send`, as Cas's values aren't: the host answers on its own thread.
#[derive(Clone)]
pub struct Answers {
    lua: Lua,
    finish: Function,
    finish_lua: Function,
    fail: Function,
}

impl Answers {
    pub(super) fn new(lua: &Lua, helpers: &Table) -> mlua::Result<Answers> {
        Ok(Answers {
            lua: lua.clone(),
            finish: helpers.get("host_finish")?,
            finish_lua: helpers.get("finish")?,
            fail: helpers.get("fail")?,
        })
    }

    /// The call's answer: `value`, of the type its method gives back (`Value::Nothing` is
    /// always allowed, and is the only answer for a method that gives nothing back). Whether
    /// Cas was waiting for it: finishing a call already finished, cancelled, or never made
    /// changes nothing and gives `false`, since races with worker threads are normal. A value
    /// that doesn't fit the method's type is a problem on the waiting code's line, in
    /// [`super::Fields::set`]'s words.
    pub fn finish(&self, pending: Pending, value: &Value) -> bool {
        let ran = (|| -> mlua::Result<bool> {
            let plain = value.to_plain(&self.lua)?;
            self.finish.call((pending, plain))
        })();
        ran.unwrap_or(false)
    }

    /// [`Answers::finish`] with Cas's own Luau value, as `V.finish` takes it: made with the
    /// stable helpers (`V.vector3`, `V.list`, …; docs/host-api.md), or `nil` for `nothing`.
    /// Quicker than a [`Value`] for many answers a frame, since nothing is made twice: only
    /// what it is gets checked (an array, a `Vector3`, a module of the right kind), not what's
    /// inside, as for what the host's methods give back.
    pub fn finish_lua(&self, pending: Pending, value: mlua::Value) -> bool {
        self.finish_lua
            .call::<bool>((pending, value))
            .unwrap_or(false)
    }

    /// The call couldn't be done: `message` is shown as a problem on the line of the code
    /// waiting for it, after "`World.findPath` couldn't finish: ", and that code stops as for
    /// any problem in it (a `try` catches it). Write it as Cas's messages are: what's wrong,
    /// and how to put it right. Whether Cas was waiting for it, as for [`Answers::finish`].
    pub fn fail(&self, pending: Pending, message: &str) -> bool {
        self.fail.call::<bool>((pending, message)).unwrap_or(false)
    }
}

impl Hosted {
    /// Marks `f`, the host's version of an `async` method, as answered later: put what this
    /// gives in `V.hosted` in place of the function (`V.later(f)` in Luau). Each call of the
    /// method then calls `f` with a new [`Pending`] first, then the module and what the method
    /// takes; `f` starts the work and gives back nothing, and the code calling waits until the
    /// host answers with [`Hosted::finish`] or [`Hosted::fail`]. As the program starts, a
    /// method that isn't `async` given this is a problem naming it.
    pub fn later(&self, f: Function) -> Result<Table, Stop> {
        let made = (|| -> mlua::Result<Table> {
            let later: Function = self.helpers.get("later")?;
            later.call(f)
        })();
        made.map_err(|e| problem(e, &self.renamed.borrow()))
    }

    /// Answers a call of an `async` method marked with [`Hosted::later`], with a value of the
    /// type the method gives back. See [`Answers::finish`]. The waiting code goes on as the
    /// next frame begins (at the start of [`Hosted::frame`]), the calls answered since the last
    /// frame in the order they were answered; one whose code is held ([`Hosted::hold`]) goes
    /// on once it's let go.
    pub fn finish(&self, pending: Pending, value: &Value) -> bool {
        self.answers.finish(pending, value)
    }

    /// Answers with Cas's own Luau value. See [`Answers::finish_lua`].
    pub fn finish_lua(&self, pending: Pending, value: mlua::Value) -> bool {
        self.answers.finish_lua(pending, value)
    }

    /// The call couldn't be done. See [`Answers::fail`].
    pub fn fail(&self, pending: Pending, message: &str) -> bool {
        self.answers.fail(pending, message)
    }

    /// The calls marked with [`Hosted::later`] that Cas stopped waiting for since this was last
    /// asked, in the order it stopped, each once: their code was stopped (`task.stop()`, a
    /// problem), the state it was started in was left, its module was destroyed, a reload
    /// dropped it, or the program quit. The engine drops their work. Ask once a frame.
    pub fn take_cancelled(&self) -> Vec<Pending> {
        let taken = (|| -> mlua::Result<Vec<Pending>> {
            let take: Function = self.helpers.get("take_cancelled")?;
            take.call(())
        })();
        taken.unwrap_or_default()
    }

    /// Whether Cas is waiting for the host's answer to `pending`: not yet answered, and not
    /// cancelled.
    pub fn is_waiting(&self, pending: Pending) -> bool {
        self.helpers
            .get::<Function>("is_waiting")
            .and_then(|f| f.call::<bool>(pending))
            .unwrap_or(false)
    }

    /// [`Hosted::finish`] and [`Hosted::fail`], to keep where the host has no [`Hosted`] at
    /// hand.
    pub fn answers(&self) -> Answers {
        self.answers.clone()
    }
}
