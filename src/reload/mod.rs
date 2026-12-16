//! Reloading: putting new code into a program while it runs, keeping its values
//! (`cas run --reload` and `cas run --debug`, docs/reload-json.md).
//!
//! The program is translated for an editor's session ([`crate::luau::Editing`]), so its top of
//! the file's names live in one table the runtime keeps. When the editor asks for a reload, the
//! project is translated again; with mistakes, the old code goes on running. Otherwise, between
//! two frames, the old program's [`Shape`] is compared with the new one's ([`Plan`]), the
//! runtime is told what's new, gone or changed type, and the new code is loaded: its
//! definitions replace the old ones in the same tables, and only new variables run their
//! starting values (`src/luau/reload.luau` has the runtime's side). Then the editor is told
//! what happened, in plain words ([`Report`]).

mod plan;
mod shape;

#[cfg(feature = "run")]
use mlua::{Function, Lua, Table, Value};

pub use plan::{Counts, Entry, LinkDropped, LinkId, Moved, Plan, Report};
pub use shape::{Place, Shape, TopKind};

#[cfg(feature = "run")]
use crate::project::Translated;
#[cfg(feature = "run")]
use crate::run::{load, problem, Stop};

/// Puts the new program `new` into the running one, whose shape is `old`, between two frames.
/// `helpers` are the runtime's, with reloading's side loaded (`RELOAD_RUNTIME`). Gives back
/// what happened; `Err` only when the new code couldn't be loaded, which leaves the program
/// partly changed.
#[cfg(feature = "run")]
pub fn apply(lua: &Lua, helpers: &Table, old: &Shape, new: &Translated) -> Result<Report, Stop> {
    let new_shape = new.shape.clone().unwrap_or_default();
    let plan = Plan::between(old, &new_shape);
    let finish: Function = helpers
        .get("reload_finish")
        .map_err(|e| problem(e, &new.renamed))?;
    let loaded = (|| -> mlua::Result<Counts> {
        let prepare: Function = helpers.get("reload_prepare")?;
        prepare.call::<()>(plan_table(lua, &plan)?)?;
        load(lua, helpers, new)?;
        let report: Option<Table> = finish.call(())?;
        Ok(report.map(|r| counts_of(&r)).unwrap_or_default())
    })();
    match loaded {
        Ok(counts) => Ok(plan.report(&counts, old, &new_shape)),
        Err(e) => {
            let _ = finish.call::<Value>(());
            Err(problem(e, &new.renamed))
        }
    }
}

/// The plan as the Luau table `V.reload_prepare` takes.
#[cfg(feature = "run")]
fn plan_table(lua: &Lua, plan: &Plan) -> mlua::Result<Table> {
    let set = |names: &[String]| -> mlua::Result<Table> {
        let t = lua.create_table()?;
        for name in names {
            t.set(name.as_str(), true)?;
        }
        Ok(t)
    };
    let t = lua.create_table()?;
    t.set("fresh", set(&plan.fresh)?)?;
    t.set("dropped", plan.dropped.clone())?;
    t.set("methods", plan.methods.clone())?;
    let fields = lua.create_table()?;
    for (module, (start, drop)) in &plan.fields {
        let f = lua.create_table()?;
        f.set("start", set(start)?)?;
        f.set("drop", drop.clone())?;
        fields.set(module.as_str(), f)?;
    }
    t.set("fields", fields)?;
    let statics = lua.create_table()?;
    for (module, (start, drop)) in &plan.statics {
        let f = lua.create_table()?;
        f.set("start", set(start)?)?;
        f.set("drop", drop.clone())?;
        statics.set(module.as_str(), f)?;
    }
    t.set("statics", statics)?;
    let states = lua.create_table()?;
    for (module, again) in &plan.states {
        states.set(module.as_str(), *again)?;
    }
    t.set("states", states)?;
    t.set("rebuilt", set(&plan.rebuilt)?)?;
    t.set("relink", set(&plan.relink)?)?;
    t.set("dropped_modules", set(&plan.dropped_modules)?)?;
    t.set("dropped_states", plan.dropped_states.clone())?;
    t.set("dropped_states_set", set(&plan.dropped_states)?)?;
    let data = lua.create_table()?;
    for (name, keys) in &plan.data {
        data.set(name.as_str(), keys.clone())?;
    }
    t.set("data", data)?;
    Ok(t)
}

/// The runtime's counts, from the table `V.reload_finish` gives back.
#[cfg(feature = "run")]
fn counts_of(report: &Table) -> Counts {
    let by_name = |key: &str| -> std::collections::HashMap<String, usize> {
        report
            .get::<Table>(key)
            .ok()
            .map(|t| t.pairs::<String, usize>().flatten().collect())
            .unwrap_or_default()
    };
    let moved = report
        .get::<Table>("moved")
        .ok()
        .map(|t| {
            t.sequence_values::<Table>()
                .flatten()
                .map(|m| Moved {
                    state: m.get("state").unwrap_or_default(),
                    from: m.get("from").unwrap_or_default(),
                    to: m.get("to").unwrap_or_default(),
                    own: m.get("own").unwrap_or_default(),
                    count: m.get("count").unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    Counts {
        live: by_name("live"),
        destroyed: by_name("destroyed"),
        moved,
    }
}
