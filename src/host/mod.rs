//! Tools for hosts: a program running inside a game engine, steered from Rust
//! (docs/host-api.md).
//!
//! - [`Hosted`] runs a translated program in the host's own Luau, on the host's own frame
//!   loop: the host calls [`Hosted::frame`] once a frame.
//! - A program translated for an editor's session (with [`crate::project::translate_hosted_for_editor`])
//!   can have new code put in while it runs, at a frame boundary the host picks
//!   ([`Hosted::reload`]), and be debugged from Rust ([`Hosted::debugger`]): breakpoints,
//!   pausing, stepping, and reading values while paused. `cas run --debug` and
//!   `cas run --reload` are a thin layer of JSON messages over the same calls.
//! - [`Hosted::attach_with`] puts a module on a host's thing with starting values for its
//!   fields, checked as [`Fields::set`] checks them, before its `init` runs.
//! - [`Hosted::link`] links one thing's event to another's method from the host, as `link`
//!   written in the receiver's code does, checked first and kept through reloads while it fits.
//! - [`Hosted::later`] marks the host's version of an `async` method as answered later: the
//!   engine does the work on its own threads, carrying a [`Pending`], and answers with
//!   [`Hosted::finish`] or [`Hosted::fail`]; [`Hosted::take_cancelled`] lists the calls Cas
//!   stopped waiting for. Since 0.37.
//! - [`Fields`] reads and writes a module's fields by name, with Cas's types ([`Value`]), for
//!   a Properties panel and for saving a game ([`Snapshot`]).

mod compiled;
mod fields;
mod later;
mod value;

pub use compiled::Compiled;
pub use fields::{Field, Fields, Hints, Refused, Snapshot};
pub use later::{Answers, Pending};
pub use value::{Handle, Module, Value};

use std::cell::RefCell;
use std::rc::Rc;

use mlua::chunk::Compiler;
use mlua::{Function, Lua, Table};

use crate::debug::core::{Breakpoints, Core, Debugger, Reason, Steer};
use crate::luau::{DEBUG_RUNTIME, RELOAD_RUNTIME};
use crate::mistake::Mistake;
use crate::project::{Built, Translated};
use crate::reload::{LinkDropped, Report, Shape};

pub use crate::reload::LinkId;
use crate::run::{load, load_runtime, problem, shown_problem, store, stuck, Saves, Stop};

/// What a host gives a program it runs.
pub struct Options {
    /// Where what the program prints goes.
    pub print: Box<dyn FnMut(&str)>,
    /// Told of each problem shown while the game carries on (a program without `strict;`: a
    /// problem stops only the piece of code it happened in). Without it, problems are kept
    /// for [`Hosted::take_problems`].
    pub problem: Option<Box<dyn FnMut(Stop)>>,
    /// Where `Save` keeps saves.
    pub saves: Saves,
    /// The host's own random numbers, so a game plays the same every run: without it, Luau's
    /// are used, started from the clock.
    pub chance: Option<Box<dyn Chance>>,
    /// Told when a program translated for debugging pauses in the middle of running code, and
    /// heard while it runs (see [`Steer`]). Without it, such a pause goes straight on.
    pub steer: Option<Box<dyn Steer>>,
    /// Whether the code that runs often is made native code as it loads: quicker once it runs,
    /// for a slower start and some memory. True unless changed; never while debugging. Since
    /// 0.43.
    pub native: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            print: Box::new(|_| {}),
            problem: None,
            saves: Saves::Memory,
            chance: None,
            steer: None,
            native: true,
        }
    }
}

/// A host's random numbers, which `Random` uses.
pub trait Chance {
    /// A number from 0 up to (not including) 1.
    fn float(&mut self) -> f64;
    /// Makes the numbers from here on repeat, the same every run (`Random.seed(42);`).
    fn seed(&mut self, seed: f64);
}

/// Whether anything is left to happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Something will: an `update`, a timer, a tween or waiting code.
    Busy,
    /// Nothing can.
    Done,
    /// The program said `quit;`, or was stopped.
    Quit,
}

/// What came of a reload.
#[derive(Debug)]
pub enum Reload {
    /// The new code is in, from the next frame: what happened to each thing, and where the
    /// breakpoints asked for went on the new code's lines (when debugging).
    In {
        report: Report,
        breakpoints: Vec<Breakpoints>,
    },
    /// The new code has mistakes, so the game goes on with the code it had: the mistakes,
    /// hints, and a message saying so.
    Mistakes {
        mistakes: Vec<Mistake>,
        hints: Vec<Mistake>,
        message: String,
    },
}

/// The message for new code with mistakes.
pub fn reload_mistakes_message(count: usize) -> String {
    let (s, them) = if count == 1 {
        ("", "it")
    } else {
        ("s", "them")
    };
    format!(
        "The new code has {count} mistake{s}, so the game goes on with the code it had. Put \
         {them} right, then reload again."
    )
}

/// A program running inside a host, on the host's frame loop.
///
/// Made with [`Hosted::new`], which loads Cas's runtime into the host's Luau; the host then
/// sets up its side with [`Hosted::helpers`] (`V.hosted`, say), and [`Hosted::start`] runs the
/// top of the program. After that, the host calls [`Hosted::frame`] once a frame, unless
/// [`Hosted::is_paused`].
pub struct Hosted {
    lua: Lua,
    helpers: Table,
    frame: Function,
    status: Function,
    names: Vec<String>,
    /// Inside names given to names that would clash, as the code running has them.
    renamed: Rc<RefCell<Vec<(String, String)>>>,
    /// Problems kept when the host gave no `problem`.
    problems: Rc<RefCell<Vec<Stop>>>,
    shape: Option<Shape>,
    program: Translated,
    debug: Option<Rc<RefCell<Core>>>,
    started: bool,
    /// Answers to calls marked with [`Hosted::later`].
    answers: later::Answers,
}

impl Hosted {
    /// Loads Cas's runtime into `lua` for `program` (its files' names as shown are `names`),
    /// with reloading's side when it was translated for an editor's session, and the
    /// debugger's when for debugging. Nothing of the program runs yet.
    pub fn new(
        lua: Lua,
        program: &Translated,
        names: &[String],
        options: Options,
    ) -> Result<Hosted, Stop> {
        let debugging = program.debug.is_some();
        let native = options.native && !debugging;
        if debugging {
            // Keep variables' names, which the debugger reads. Luau leaves out a variable that
            // never changes from its first value (`int n: nothing;`) when it optimises, even
            // with every name kept, so a debugger's run isn't optimised: every variable shows.
            lua.set_compiler(Compiler::new().set_debug_level(2).set_optimization_level(0));
        }
        let renamed = Rc::new(RefCell::new(program.renamed.clone()));
        let problems: Rc<RefCell<Vec<Stop>>> = Rc::default();
        let debug =
            debugging.then(|| Rc::new(RefCell::new(Core::new(names, program, options.steer))));
        let made = (|| -> mlua::Result<(Table, Function, Function, later::Answers)> {
            let mut print = options.print;
            let write = lua.create_function_mut(move |_, text: mlua::LuaString| {
                print(&text.to_string_lossy());
                Ok(())
            })?;
            let r = renamed.clone();
            let kept = problems.clone();
            let mut told = options.problem;
            let shown = lua.create_function_mut(move |_, text: String| {
                let stop = shown_problem(&text, &r.borrow());
                match told.as_mut() {
                    Some(told) => told(stop),
                    None => kept.borrow_mut().push(stop),
                }
                Ok(())
            })?;
            let chance = match options.chance {
                Some(chance) => {
                    let chance = Rc::new(RefCell::new(chance));
                    let t = lua.create_table()?;
                    let c = chance.clone();
                    t.set(
                        "float",
                        lua.create_function(move |_, ()| Ok(c.borrow_mut().float()))?,
                    )?;
                    t.set(
                        "seed",
                        lua.create_function(move |_, n: f64| {
                            chance.borrow_mut().seed(n);
                            Ok(())
                        })?,
                    )?;
                    Some(t)
                }
                None => None,
            };
            let (helpers, inside): (Table, Table) = load_runtime(
                &lua,
                debugging,
                native,
                (write, store(&lua, &options.saves)?, shown, chance),
            )?;
            if program.shape.is_some() {
                lua.load(RELOAD_RUNTIME)
                    .set_name("=reloading")
                    .call::<()>((&helpers, &inside))?;
            }
            if let Some(core) = &debug {
                lua.load(DEBUG_RUNTIME)
                    .set_name("=debugger")
                    .call::<()>((&helpers, inside))?;
                let c = core.clone();
                let hit =
                    lua.create_function(move |lua, (file, line, call): (usize, usize, f64)| {
                        // Code run while paused (by the host) never pauses again.
                        Ok(match c.try_borrow_mut() {
                            Ok(mut core) => core.hit(lua, file, line, call as u64),
                            Err(_) => false,
                        })
                    })?;
                let c = core.clone();
                let on_problem = lua.create_function(move |lua, message: String| {
                    Ok(match c.try_borrow_mut() {
                        Ok(mut core) => core.pause_here(lua, Reason::Problem, Some(&message)),
                        Err(_) => false,
                    })
                })?;
                let start: Function = helpers.get("debugger")?;
                let control: Table = start.call((hit, on_problem))?;
                core.borrow_mut().connect(control)?;
            }
            // The thread frames run on, where a call of the host's `async` methods answered
            // later finds the line that called it (host.luau).
            helpers.raw_set("main_thread", lua.current_thread())?;
            let answers = later::Answers::new(&lua, &helpers)?;
            Ok((
                helpers.clone(),
                helpers.get("frame")?,
                helpers.get("status")?,
                answers,
            ))
        })();
        let (helpers, frame, status, answers) = made.map_err(|e| problem(e, &program.renamed))?;
        // The program, and code loaded after (a reload's, the host's own), is native code,
        // unless debugging: the debugger reads each piece of code's place on the call stack,
        // which only plain Luau keeps exactly.
        lua.enable_jit(native);
        let hosted = Hosted {
            lua,
            helpers,
            frame,
            status,
            names: names.to_vec(),
            renamed,
            problems,
            shape: program.shape.clone(),
            program: program.clone(),
            debug,
            started: false,
            answers,
        };
        hosted.know_host_modules(program)?;
        hosted
            .fields()
            .know_names(&program.renamed)
            .map_err(|r| Stop::Problem {
                file: 0,
                line: None,
                message: r.0,
            })?;
        Ok(hosted)
    }

    /// [`Hosted::new`] for a program compiled ahead ([`Compiled`]): nothing is translated, and
    /// neither its source nor its Luau is needed. It can't be reloaded or debugged. Since 0.43.
    pub fn from_compiled(lua: Lua, program: &Compiled, options: Options) -> Result<Hosted, Stop> {
        Hosted::new(lua, &program.program, program.names(), options)
    }

    /// Tells the runtime every module the host's library writes (`V.host_modules`), so
    /// `V.hosted` can give one the program never loaded.
    fn know_host_modules(&self, program: &Translated) -> Result<(), Stop> {
        let told = (|| -> mlua::Result<()> {
            let modules = match &program.host_modules {
                Some(names) => {
                    let t = self.lua.create_table()?;
                    for name in names {
                        t.raw_set(name.as_str(), true)?;
                    }
                    Some(t)
                }
                None => None,
            };
            self.helpers.raw_set("host_modules", modules)
        })();
        told.map_err(|e| self.problem(e))
    }

    /// The host's Luau.
    pub fn lua(&self) -> &Lua {
        &self.lua
    }

    /// The runtime's helpers (`V`): `V.attach`, `V.hosted`, and the field calls a host in
    /// Luau uses.
    pub fn helpers(&self) -> &Table {
        &self.helpers
    }

    /// Each file of the program as shown, by its number.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Reads and writes modules' fields by name.
    pub fn fields(&self) -> Fields<'_> {
        Fields::new(&self.lua, &self.helpers)
    }

    /// Puts a module of the template `module` on one of the host's things, with the host's
    /// fields given in `fields` ({ entity = … }), as `V.attach` does: its `init` runs.
    pub fn attach(&self, module: &str, fields: Table) -> Result<Module, Stop> {
        let attach: Function = self.helpers.get("attach").map_err(|e| self.problem(e))?;
        let made: Table = attach.call((module, fields)).map_err(|e| self.problem(e))?;
        Ok(Module(made))
    }

    /// [`Hosted::attach`], with starting values for the module's own fields, by name: each
    /// checked as [`Fields::set`] checks it, and given before its `init` runs, as the host's
    /// fields are. Every value is checked before anything is made, so a value that doesn't fit
    /// its field, or a field the module doesn't have, makes nothing: the `Stop` says why, naming
    /// the field, in [`Fields::set`]'s words.
    pub fn attach_with(
        &self,
        module: &str,
        fields: Table,
        values: &[(&str, Value)],
    ) -> Result<Module, Stop> {
        let made = (|| -> mlua::Result<Table> {
            let list = self.lua.create_table()?;
            for (name, value) in values {
                let pair = self.lua.create_table()?;
                pair.raw_push(*name)?;
                pair.raw_push(value.to_plain(&self.lua)?)?;
                list.raw_push(pair)?;
            }
            let attach: Function = self.helpers.get("host_attach")?;
            attach.call((module, fields, list))
        })();
        made.map(Module).map_err(|e| self.problem(e))
    }

    /// `thing` sends its event called `event`, carrying `values`, as if its own code had sent
    /// it: what is linked to the event hears it at once, as an event sent at the top of a file
    /// is (or, from inside running code, as that code ends, as Cas's own `send` is). `thing` is
    /// one of the program's modules ([`Module::table`]), or the host's own stand-in for a
    /// module of its library: a table whose metatable's `__shown` names the module, as Cas
    /// Game Engine's entities are. The event and each value are checked first, against what the
    /// event is written to carry, as [`Fields::set`] checks a field's value: a thing with no
    /// such event, too many or too few values, or one of the wrong type is a `Stop::Problem`
    /// naming it, and nothing is sent.
    pub fn send(&self, thing: &Table, event: &str, values: &[Value]) -> Result<(), Stop> {
        let sent = (|| -> mlua::Result<()> {
            let list = self.lua.create_table()?;
            for value in values {
                list.raw_push(value.to_plain(&self.lua)?)?;
            }
            let send: Function = self.helpers.get("host_send")?;
            send.call((thing, event, list))
        })();
        self.after_running();
        sent.map_err(|e| self.problem(e))
    }

    /// Holds `module`, one of the program's modules ([`Module::table`]), still (`held` true),
    /// or lets it go (`held` false): while held, its time stands still. Its `update` doesn't
    /// run, its tweens don't slide, and its timers, waiting code and `wait { … }` don't come
    /// due; let go, they carry on as if no time had passed for it. It still hears events, and
    /// its methods still run when called. Holding one already held, or letting go of one that
    /// isn't, changes nothing. Anything but a module is a `Stop::Problem`. Since 0.34.
    pub fn hold(&self, module: &Table, held: bool) -> Result<(), Stop> {
        let ran = (|| -> mlua::Result<()> {
            let hold: Function = self.helpers.get("hold")?;
            hold.call((module, held))
        })();
        ran.map_err(|e| self.problem(e))
    }

    /// Whether `module` is held still ([`Hosted::hold`]).
    pub fn is_held(&self, module: &Table) -> bool {
        self.helpers
            .get::<Function>("module_held")
            .and_then(|f| f.call::<bool>(module))
            .unwrap_or(false)
    }

    /// Links `sender`'s event called `event` to `receiver`'s method called `method`, exactly as
    /// `link` written in the receiver's code does: from now on, each time `sender` sends the
    /// event, the method runs on `receiver` with what it carries. Each end is one of the
    /// program's modules ([`Module::table`]) or one of the host's stand-ins (`V.stand_in`).
    ///
    /// Everything is checked first, and nothing is linked when anything's wrong: an end that
    /// isn't a thing or is gone, an event the sender doesn't have (listing those it has), a
    /// method the receiver doesn't have (listing its methods), or a method that doesn't take
    /// exactly what the event carries ("`Door.open` takes nothing, but `Entered` carries an
    /// `Entity`: write `method open(Entity who)`."). That's a `Stop::Problem`.
    ///
    /// The link goes when either end is destroyed, as written links do, and through a reload
    /// it's kept while its event and method still fit; otherwise it's cut, and the reload's
    /// [`Report::links`] says which and why. Linking what's linked already changes nothing, as
    /// in Cas; its [`LinkId`] then unlinks nothing the code made.
    pub fn link(
        &self,
        sender: &Table,
        event: &str,
        receiver: &Table,
        method: &str,
    ) -> Result<LinkId, Stop> {
        let linked = (|| -> mlua::Result<u64> {
            let link: Function = self.helpers.get("host_link")?;
            link.call((sender, event, receiver, method))
        })();
        linked.map(LinkId).map_err(|e| self.problem(e))
    }

    /// Cuts a link [`Hosted::link`] made, as `unlink` written in the receiver's code does.
    /// Whether there was one to cut: a link already cut (by the host, the code or a reload),
    /// gone with one of its ends, or the code's own to begin with, changes nothing.
    pub fn unlink(&self, id: LinkId) -> bool {
        let cut = (|| -> mlua::Result<bool> {
            let unlink: Function = self.helpers.get("host_unlink")?;
            unlink.call(id.0)
        })();
        cut.unwrap_or(false)
    }

    /// After a reload: the host's links that no longer fit, cut, each with why.
    fn check_links(&self) -> Result<Vec<LinkDropped>, Stop> {
        let checked = (|| -> mlua::Result<Vec<LinkDropped>> {
            let check: Function = self.helpers.get("host_links_check")?;
            let list: Table = check.call(())?;
            let mut dropped = Vec::new();
            for entry in list.sequence_values::<Table>() {
                let entry = entry?;
                dropped.push(LinkDropped {
                    id: LinkId(entry.get("id")?),
                    message: entry.get("message")?,
                });
            }
            Ok(dropped)
        })();
        checked.map_err(|e| self.problem(e))
    }

    fn problem(&self, error: mlua::Error) -> Stop {
        problem(error, &self.renamed.borrow())
    }

    /// Runs the top of the program, until it ends or first waits. Breakpoints and pauses asked
    /// for before it work in it.
    pub fn start(&mut self) -> Result<(), Stop> {
        if self.started {
            return Ok(());
        }
        self.started = true;
        if let Some(core) = &self.debug {
            let mut core = core.borrow_mut();
            core.started = true;
            core.running = true;
        }
        let loaded = load(&self.lua, &self.helpers, &self.program);
        self.after_running();
        loaded.map_err(|e| self.problem(e))
    }

    fn after_running(&self) {
        if let Some(core) = &self.debug {
            let mut core = core.borrow_mut();
            core.after_running();
            if core.stop_wanted {
                drop(core);
                self.quit();
            }
        }
    }

    /// Stops the program, as `quit;` does: nothing more happens in it.
    pub fn quit(&self) {
        let _ = self
            .lua
            .load("local V = ... pcall(V.quit)")
            .set_name("=host")
            .call::<()>(&self.helpers);
    }

    /// One frame of the game, `delta` seconds after the last: `update` blocks, timers,
    /// waiting code and tweens move on. Does nothing while the program is paused or stopped.
    pub fn frame(&mut self, delta: f64) -> Result<(), Stop> {
        if let Some(core) = &self.debug {
            let mut core = core.borrow_mut();
            if core.stop_wanted {
                drop(core);
                self.quit();
                return Ok(());
            }
            if core.is_paused() {
                return Ok(());
            }
            core.before_frame();
            core.running = true;
        }
        let ran = self.frame.call::<()>(delta);
        self.after_running();
        ran.map_err(|e| self.problem(e))
    }

    /// Whether anything is left to happen. Waiting code stuck for good is a problem.
    pub fn status(&self) -> Result<Status, Stop> {
        let (state, message): (String, Option<String>) =
            self.status.call(()).map_err(|e| self.problem(e))?;
        match state.as_str() {
            "done" => Ok(Status::Done),
            "quit" => Ok(Status::Quit),
            "stuck" => Err(stuck(&message.unwrap_or_default(), &self.renamed.borrow())),
            _ => Ok(Status::Busy),
        }
    }

    /// The problems shown since this was last asked, when the host gave no `problem`.
    pub fn take_problems(&mut self) -> Vec<Stop> {
        std::mem::take(&mut self.problems.borrow_mut())
    }

    /// Whether the program is paused (by the debugger): the host stops calling frames until it
    /// goes on, and may still draw and read values meanwhile.
    pub fn is_paused(&self) -> bool {
        self.debug.as_ref().is_some_and(|c| c.borrow().is_paused())
    }

    /// Whether the debugger was asked to stop the program.
    pub fn stop_wanted(&self) -> bool {
        self.debug.as_ref().is_some_and(|c| c.borrow().stop_wanted)
    }

    /// The debugger, when the program was translated for debugging: breakpoints, pausing,
    /// going on, and values while paused between frames. `then` is given it, since it holds
    /// the program's state while in use.
    pub fn debugger<R>(&mut self, then: impl FnOnce(&mut Debugger<'_>) -> R) -> Option<R> {
        let core = self.debug.as_ref()?;
        let mut core = core.borrow_mut();
        Some(then(&mut Debugger {
            core: &mut core,
            lua: &self.lua,
        }))
    }

    /// How to translate new code for [`Hosted::reload`]: as new code for a program that's
    /// running, with the debugger's marks when this one has them.
    pub fn reload_editing(&self) -> crate::luau::Editing {
        crate::luau::Editing {
            debug: self.debug.as_ref().map(|c| c.borrow().pieces()),
            reload: true,
        }
    }

    /// Puts the new code of `built` (translated with
    /// [`crate::project::translate_hosted_for_editor`] and [`Hosted::reload_editing`]) into the
    /// running program, keeping its values. Call it between frames: the host picks the frame
    /// boundary. With mistakes, nothing changes and the game goes on with the code it had.
    /// `Err` only when the new code couldn't be loaded, which leaves the program partly
    /// changed.
    pub fn reload(&mut self, built: &Built) -> Result<Reload, Stop> {
        match &built.result {
            Err(mistakes) => Ok(Reload::Mistakes {
                mistakes: mistakes.clone(),
                hints: built.hints.clone(),
                message: reload_mistakes_message(mistakes.len()),
            }),
            Ok(program) => self.reload_translated(&built.names, program),
        }
    }

    /// [`Hosted::reload`], for new code already translated without mistakes.
    pub fn reload_translated(
        &mut self,
        names: &[String],
        program: &Translated,
    ) -> Result<Reload, Stop> {
        if self.shape.is_none() || program.shape.is_none() {
            return Err(Stop::Problem {
                file: 0,
                line: None,
                message: "Only a program translated for an editor's session can be reloaded: \
                          translate it with `translate_hosted_for_editor`, and the new code too."
                    .to_string(),
            });
        }
        if self.debug.as_ref().is_some_and(|c| c.borrow().running) {
            return Err(Stop::Problem {
                file: 0,
                line: None,
                message: "New code can only go in between frames, never in the middle of one: \
                          reload once the frame has ended."
                    .to_string(),
            });
        }
        let old = self.shape.clone().unwrap_or_default();
        self.know_host_modules(program)?;
        let mut report = crate::reload::apply(&self.lua, &self.helpers, &old, program)?;
        report.links = self.check_links()?;
        *self.renamed.borrow_mut() = program.renamed.clone();
        self.names = names.to_vec();
        self.shape = program.shape.clone();
        self.program = program.clone();
        let _ = self.fields().know_names(&program.renamed);
        let breakpoints = match &self.debug {
            Some(core) => core.borrow_mut().take_new(names, program),
            None => Vec::new(),
        };
        Ok(Reload::In {
            report,
            breakpoints,
        })
    }
}
