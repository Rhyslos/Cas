//! Running a program: translate it, then run the Luau with Luau itself (through mlua).
//!
//! A program runs its top of the file first, then frame after frame (the game's clock) while
//! anything is left to happen: an `update` that runs, a timer, a tween, or waiting code. A
//! [`Clock`] says how long each frame is, and how many there may be at most.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::{Function, Lua, Table};

use crate::luau::{DEBUG_RUNTIME, RELOAD_RUNTIME, RUNTIME};
use crate::mistake::{as_text_in, Mistake};
use crate::project::{as_written, Translated};

/// Why a program didn't run to its end.
#[derive(Debug, PartialEq)]
pub enum Stop {
    /// Mistakes found before running: nothing was run.
    Mistakes(Vec<Mistake>),
    /// A problem while running, in file number `file` (0 for the first, or only, file), with
    /// the Cas line it happened on when that's known.
    Problem {
        file: usize,
        line: Option<usize>,
        message: String,
    },
}

impl Stop {
    /// Whether it's a warning (0.36): something went wrong that stopped no code, like
    /// `Json.read` given text that doesn't fit. A warning comes to the same places a problem
    /// shown while the game carries on does, as a [`Stop::Problem`] whose message starts with
    /// `Warning: `, so hosts written before warnings show it as they show problems.
    pub fn is_warning(&self) -> bool {
        matches!(self, Stop::Problem { message, .. } if message.starts_with(WARNING))
    }
}

/// How a warning's message starts.
pub const WARNING: &str = "Warning: ";

/// How the game's clock runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    /// Each frame's `delta` in seconds, the same every frame, so a run can be repeated exactly
    /// (`cas run --step 0.016`); or `None` for real time, at about 60 frames a second.
    pub step: Option<f64>,
    /// The most frames to run; `None` runs until nothing is left to happen.
    pub frames: Option<u64>,
}

impl Clock {
    /// Real time, until nothing is left to happen: what `cas run` does on its own.
    pub fn real() -> Clock {
        Clock {
            step: None,
            frames: None,
        }
    }

    /// The same `delta` every frame, for repeatable runs and tests, with at most `frames`.
    pub fn fixed(step: f64, frames: Option<u64>) -> Clock {
        Clock {
            step: Some(step),
            frames,
        }
    }
}

/// Where `Save` keeps saves.
#[derive(Clone, Debug)]
pub enum Saves {
    /// Each save a file in this folder, `<name>.json`: what `cas run` does, with the
    /// project's `saves` folder.
    Folder(PathBuf),
    /// In memory, gone when the program ends: for tests, and anything that shouldn't touch
    /// the disk. Each run starts with none.
    Memory,
}

/// Real time aims for this many frames a second.
const FRAMES_A_SECOND: f64 = 60.0;

/// Runs a program of one file, sending what it prints to `out`. Saves are kept in memory.
/// A problem shown while the game carries on (a program without `strict;`) is written to `out`
/// too, as `program.cas, line 3: …`, where it happened among what was printed.
pub fn run(source: &str, out: &mut dyn Write, clock: Clock) -> Result<(), Stop> {
    let luau = crate::translate(source).map_err(Stop::Mistakes)?;
    run_luau(&luau, out, clock)
}

/// Runs a program already translated to Luau, of one file. Saves are kept in memory, and
/// problems shown while the game carries on are written to `out`, as [`run`] says.
pub fn run_luau(luau: &str, out: &mut dyn Write, clock: Clock) -> Result<(), Stop> {
    let translated = Translated {
        chunks: vec![luau.to_string()],
        ready: Vec::new(),
        several: false,
        order: vec![0],
        tests: Vec::new(),
        renamed: Vec::new(),
        debug: None,
        shape: None,
        host_modules: None,
    };
    let out = std::cell::RefCell::new(out);
    let names = ["program.cas".to_string()];
    run_translated(
        &translated,
        &mut Shared(&out),
        &mut |stop| {
            let _ = out
                .borrow_mut()
                .write_all(shown_line(&names, &stop).as_bytes());
        },
        clock,
        &Saves::Memory,
    )
}

/// Writes to a writer shared with something else that writes to it too.
pub struct Shared<'a, 'w>(pub &'a std::cell::RefCell<&'w mut dyn Write>);

impl Write for Shared<'_, '_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.borrow_mut().flush()
    }
}

/// A problem shown while the game carries on, as one line: `hero.cas, line 3: …`.
pub fn shown_line(names: &[String], stop: &Stop) -> String {
    match stop {
        Stop::Problem {
            file,
            line: Some(line),
            message,
        } => format!("{}, line {line}: {message}\n", name_of(names, *file)),
        Stop::Problem { file, message, .. } => {
            format!("{}: {message}\n", name_of(names, *file))
        }
        Stop::Mistakes(mistakes) => as_text_in(names, mistakes),
    }
}

/// Runs a translated program (of one file or several), keeping saves where `saves` says.
/// Without `strict;`, a problem stops only the piece of code it happened in, and is given to
/// `problems` as it happens, while the game carries on; `Ok` then means the program ran to
/// its end, with or without problems along the way. With `strict;`, the first problem stops
/// the program, given back as `Err`.
pub fn run_translated(
    program: &Translated,
    out: &mut dyn Write,
    problems: &mut dyn FnMut(Stop),
    clock: Clock,
    saves: &Saves,
) -> Result<(), Stop> {
    let lua = Lua::new();
    let renamed = &program.renamed;
    let result = lua.scope(|scope| {
        let write = scope.create_function_mut(|_, text: mlua::LuaString| {
            out.write_all(&text.as_bytes())
                .map_err(mlua::Error::external)
        })?;
        let shown = scope.create_function_mut(|_, text: String| {
            problems(shown_problem(&text, renamed));
            Ok(())
        })?;
        let helpers = runtime(&lua, program, (write, store(&lua, saves)?, shown))?;
        load(&lua, &helpers, program)?;
        frames(&helpers, clock, &program.renamed)
    });
    let flushed = out.flush();
    result.map_err(|e| problem(e, &program.renamed))??;
    flushed.map_err(|e| Stop::Problem {
        file: 0,
        line: None,
        message: format!("What the program printed couldn't be shown: {e}."),
    })
}

/// The runtime's helpers, given `values` (see [`RUNTIME`]), with the debugger's or reloading's
/// side too when `program` was written for an editor's session and needs it.
pub(crate) fn runtime(
    lua: &Lua,
    program: &Translated,
    values: impl mlua::IntoLuaMulti,
) -> mlua::Result<Table> {
    let debugging = program.debug.is_some();
    if !debugging {
        fast_builtins(lua);
    }
    let (helpers, inside): (Table, Table) = load_runtime(lua, debugging, true, values)?;
    if program.shape.is_some() {
        lua.load(RELOAD_RUNTIME)
            .set_name("=reloading")
            .call::<()>((&helpers, &inside))?;
    }
    if debugging {
        lua.load(DEBUG_RUNTIME)
            .set_name("=debugger")
            .call::<()>((&helpers, &inside))?;
    }
    lua.enable_jit(!debugging);
    Ok(helpers)
}

/// Cas's runtime, turned into Luau's bytecode once, when Cas was built (build.rs), at
/// optimisation level 2.
const RUNTIME_BYTECODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/runtime.luauc"));

/// Loads Cas's runtime into `lua` and runs it with `values`, giving back what it gives (0.32,
/// decision 199). It's loaded ready-made, as the bytecode made when Cas was built, and with
/// `native`, its busiest helpers, marked `@native` in it, are made native code as it's loaded:
/// only those, since making all of it native would add about 86 ms to every start. `cas test`
/// leaves that out, as each test starts the runtime afresh and runs only briefly. When debugging, it's
/// read from its text instead, with the `Lua`'s own compiler (optimisation level 0, which the
/// debugger sets) and nothing made native, as the debugger reads each piece of code's place on
/// the call stack, which only plain Luau keeps exactly. Native code is left off, for the
/// debugger's and reloading's sides loaded next: the caller turns it on for the program.
pub(crate) fn load_runtime<R: mlua::FromLuaMulti>(
    lua: &Lua,
    debugging: bool,
    native: bool,
    values: impl mlua::IntoLuaMulti,
) -> mlua::Result<R> {
    if debugging {
        lua.enable_jit(false);
        return lua.load(RUNTIME).set_name("=runtime").call(values);
    }
    lua.enable_jit(native);
    let runtime = lua
        .load(RUNTIME_BYTECODE)
        .set_name("=runtime")
        .set_mode(mlua::chunk::ChunkMode::Binary)
        .into_function();
    lua.enable_jit(false);
    runtime?.call(values)
}

/// Lets Luau take its own tools (`math.sqrt`, `setmetatable`, `table.insert` …) as fixed
/// (0.31): it then finds each once, as the code is loaded, and runs the simplest ones in place
/// rather than calling them. Only for a Luau that Cas made itself, whose globals nothing
/// changes after loading: a host's Luau is left as it is (docs/host-api.md), and so is a
/// debugger's, so stepping sees every call as before.
pub(crate) fn fast_builtins(lua: &Lua) {
    lua.globals().set_safeenv(true);
}

/// Loads a translated program's pieces into `lua`, which runs its top of the file until it
/// ends or first waits.
///
/// Only the code marked to run often ([`crate::luau::NATIVE_MARK`]) is made native code as it
/// loads (0.33, decision 200), when native code is on: a piece with none is given one empty
/// marked function, so nothing else in it is. Native code is left on or off as it was, so a
/// host that turned it off gets plain Luau, as before. In an editor's
/// session, a piece whose Luau is exactly what was loaded last time (a file that didn't change)
/// isn't turned into Luau's bytecode and native code again on a reload: the function loaded
/// then is run again, which does exactly what loading the same text again would. Never when
/// debugging, where nothing is native and each reload's pieces are numbered anew.
pub(crate) fn load(lua: &Lua, helpers: &Table, program: &Translated) -> mlua::Result<()> {
    let debugging = program.debug.is_some();
    let everywhere = crate::luau::native_everywhere_on();
    let keep = program.shape.is_some() && !debugging && !everywhere;
    let before = if keep {
        lua.remove_app_data::<Loaded>().unwrap_or_default()
    } else {
        Loaded::default()
    };
    let mut now = Loaded::default();
    let mut compile = |chunk: &String, name: String| -> mlua::Result<Function> {
        let key = (name, chunk.clone());
        if let Some(f) = before.0.get(&key) {
            now.0.insert(key, f.clone());
            return Ok(f.clone());
        }
        let f = if debugging || everywhere || chunk.contains(crate::luau::NATIVE_MARK) {
            lua.load(chunk).set_name(&key.0).into_function()?
        } else {
            // A piece with nothing that runs often gets an empty function marked native on
            // its first line, so Luau makes only that native, not the whole piece.
            lua.load(format!("{NOTHING_NATIVE}{chunk}"))
                .set_name(&key.0)
                .into_function()?
        };
        if keep {
            now.0.insert(key, f.clone());
        }
        Ok(f)
    };
    let loaded = (|| {
        let mut piece = |n: usize, name: String| match program.ready.get(n) {
            // Made bytecode already ([`crate::host::Compiled`]).
            Some(bytes) => lua
                .load(bytes)
                .set_name(name)
                .set_mode(mlua::chunk::ChunkMode::Binary)
                .into_function(),
            None => compile(&program.chunks[n], name),
        };
        if !program.several {
            return piece(0, "=program".to_string())?.call::<()>(helpers);
        }
        let shared: Table = piece(0, "=cas".to_string())?.call(helpers)?;
        for (i, file) in program.order.iter().enumerate() {
            piece(i + 1, format!("=program{file}"))?.call::<()>((helpers, &shared))?;
        }
        piece(program.order.len() + 1, "=cas".to_string())?.call::<()>((helpers, &shared))
    })();
    if keep {
        lua.set_app_data(now);
    }
    loaded
}

/// Put before a piece of a program with nothing marked to be made native (see [`load`]): on
/// the same line, so every line keeps its number.
pub(crate) const NOTHING_NATIVE: &str = "do local _ = @native function() end end; ";

/// The pieces of a program last loaded in an editor's session, by their name and Luau, so a
/// reload loads again only those that changed (see [`load`]).
#[derive(Default)]
struct Loaded(HashMap<(String, String), Function>);

/// The table of what `Save` uses to keep saves (see `saves.luau`).
pub(crate) fn store(lua: &Lua, saves: &Saves) -> mlua::Result<Table> {
    let store = lua.create_table()?;
    store.set(
        "name_problem",
        lua.create_function(|_, name: mlua::LuaString| {
            Ok(match name.to_str() {
                Ok(name) if crate::checker::saves::good_save_name(&name) => None,
                Ok(name) => Some(crate::checker::saves::bad_name_message(&name)),
                Err(_) => Some(crate::checker::saves::bad_name_message("\u{fffd}")),
            })
        })?,
    )?;
    match saves {
        Saves::Folder(folder) => {
            let at = |folder: &PathBuf, name: &str| folder.join(format!("{name}.json"));
            let f = folder.clone();
            store.set(
                "read",
                lua.create_function(move |_, name: String| {
                    Ok(std::fs::read(at(&f, &name))
                        .ok()
                        .and_then(|b| String::from_utf8(b).ok()))
                })?,
            )?;
            let f = folder.clone();
            store.set(
                "write",
                lua.create_function(move |_, (name, text): (String, String)| {
                    Ok(write_safely(&f, &at(&f, &name), &text).err())
                })?,
            )?;
            let f = folder.clone();
            store.set(
                "has",
                lua.create_function(move |_, name: String| Ok(at(&f, &name).is_file()))?,
            )?;
            let f = folder.clone();
            store.set(
                "delete",
                lua.create_function(move |_, name: String| {
                    Ok(match std::fs::remove_file(at(&f, &name)) {
                        Ok(()) => None,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                        Err(e) => Some(format!("{e}.")),
                    })
                })?,
            )?;
        }
        Saves::Memory => {
            let kept: Rc<RefCell<HashMap<String, String>>> = Rc::default();
            let k = kept.clone();
            store.set(
                "read",
                lua.create_function(move |_, name: String| Ok(k.borrow().get(&name).cloned()))?,
            )?;
            let k = kept.clone();
            store.set(
                "write",
                lua.create_function(move |_, (name, text): (String, String)| {
                    k.borrow_mut().insert(name, text);
                    Ok(None::<String>)
                })?,
            )?;
            let k = kept.clone();
            store.set(
                "has",
                lua.create_function(move |_, name: String| Ok(k.borrow().contains_key(&name)))?,
            )?;
            let k = kept;
            store.set(
                "delete",
                lua.create_function(move |_, name: String| {
                    k.borrow_mut().remove(&name);
                    Ok(None::<String>)
                })?,
            )?;
        }
    }
    Ok(store)
}

/// Writes a save so it's never left half written: into a file beside it first, then put in
/// its place in one go.
fn write_safely(folder: &Path, path: &Path, text: &str) -> Result<(), String> {
    let plain = |e: std::io::Error| format!("{e}.");
    std::fs::create_dir_all(folder).map_err(plain)?;
    let fresh = path.with_extension("json.new");
    std::fs::write(&fresh, text).map_err(plain)?;
    std::fs::rename(&fresh, path).map_err(plain)
}

/// Runs frame after frame until nothing is left to happen, or `clock.frames` have run. Gives
/// `Err` inside `Ok` when waiting code is stuck for good.
fn frames(
    helpers: &Table,
    clock: Clock,
    renamed: &[(String, String)],
) -> mlua::Result<Result<(), Stop>> {
    let frame: Function = helpers.get("frame")?;
    let status: Function = helpers.get("status")?;
    let gap = Duration::from_secs_f64(1.0 / FRAMES_A_SECOND);
    let mut last = Instant::now();
    let mut count = 0u64;
    loop {
        let (state, message): (String, Option<String>) = status.call(())?;
        match state.as_str() {
            "done" | "quit" => return Ok(Ok(())),
            "stuck" => return Ok(Err(stuck(&message.unwrap_or_default(), renamed))),
            _ => {}
        }
        if clock.frames.is_some_and(|most| count >= most) {
            return Ok(Ok(()));
        }
        let delta = match clock.step {
            Some(step) => step,
            None => {
                let next = last + gap;
                let now = Instant::now();
                if next > now {
                    std::thread::sleep(next - now);
                }
                let now = Instant::now();
                let delta = now.duration_since(last).as_secs_f64();
                last = now;
                delta
            }
        };
        frame.call::<()>(delta)?;
        count += 1;
    }
}

/// A problem shown while the game carries on, from the runtime's `program:3: …`.
pub(crate) fn shown_problem(text: &str, renamed: &[(String, String)]) -> Stop {
    let (file, line, message) = split_line(text);
    Stop::Problem {
        file,
        line,
        message: as_written(message, renamed),
    }
}

/// The problem for waiting code stuck for good, with its file and line taken out of the
/// message.
pub(crate) fn stuck(message: &str, renamed: &[(String, String)]) -> Stop {
    let (file, line, message) = split_line(message);
    Stop::Problem {
        file,
        line,
        message: as_written(message, renamed),
    }
}

/// A game an engine runs: its own Luau, with the program's top of the file already run.
/// The engine calls [`Game::frame`] once for each frame it draws.
pub struct Game {
    // Kept so the functions below stay alive.
    _lua: Lua,
    frame: Function,
    status: Function,
    renamed: Vec<(String, String)>,
    /// Problems shown while the game carries on (a program without `strict;`), not yet taken.
    problems: Rc<RefCell<Vec<Stop>>>,
}

impl Game {
    /// Translates and starts a program of one file: its top of the file runs until it ends or
    /// first waits. What it prints goes to `write`; saves are kept in memory.
    pub fn start(source: &str, write: impl FnMut(&str) + 'static) -> Result<Game, Stop> {
        let luau = crate::translate(source).map_err(Stop::Mistakes)?;
        let program = Translated {
            chunks: vec![luau],
            ready: Vec::new(),
            several: false,
            order: vec![0],
            tests: Vec::new(),
            renamed: Vec::new(),
            debug: None,
            shape: None,
            host_modules: None,
        };
        Game::start_translated(&program, write, &Saves::Memory)
    }

    /// Starts a translated program (of one file or several), keeping saves where `saves`
    /// says.
    pub fn start_translated(
        program: &Translated,
        write: impl FnMut(&str) + 'static,
        saves: &Saves,
    ) -> Result<Game, Stop> {
        let lua = Lua::new();
        let mut write = write;
        let problems: Rc<RefCell<Vec<Stop>>> = Rc::default();
        let kept = problems.clone();
        let renamed = program.renamed.clone();
        let started = (|| {
            let show = lua.create_function_mut(move |_, text: mlua::LuaString| {
                write(&text.to_str()?);
                Ok(())
            })?;
            let shown = lua.create_function(move |_, text: String| {
                kept.borrow_mut().push(shown_problem(&text, &renamed));
                Ok(())
            })?;
            let helpers = runtime(&lua, program, (show, store(&lua, saves)?, shown))?;
            load(&lua, &helpers, program)?;
            Ok::<_, mlua::Error>((helpers.get("frame")?, helpers.get("status")?))
        })();
        let (frame, status) = started.map_err(|e| problem(e, &program.renamed))?;
        Ok(Game {
            _lua: lua,
            frame,
            status,
            renamed: program.renamed.clone(),
            problems,
        })
    }

    /// The problems shown since this was last asked, in the order they happened: without
    /// `strict;`, a problem stops only the piece of code it happened in, and the game carries
    /// on.
    pub fn take_problems(&mut self) -> Vec<Stop> {
        std::mem::take(&mut self.problems.borrow_mut())
    }

    /// One frame of the game, `delta` seconds after the last: `update` blocks, timers,
    /// waiting code and tweens move on.
    pub fn frame(&mut self, delta: f64) -> Result<(), Stop> {
        self.frame
            .call::<()>(delta)
            .map_err(|e| problem(e, &self.renamed))
    }

    /// Whether anything is left to happen. Waiting code stuck for good is a problem.
    pub fn busy(&self) -> Result<bool, Stop> {
        let (state, message): (String, Option<String>) = self
            .status
            .call(())
            .map_err(|e| problem(e, &self.renamed))?;
        match state.as_str() {
            "done" | "quit" => Ok(false),
            "stuck" => Err(stuck(&message.unwrap_or_default(), &self.renamed)),
            _ => Ok(true),
        }
    }
}

/// How one test went.
#[derive(Debug, PartialEq)]
pub struct TestResult {
    pub name: String,
    pub line: usize,
    /// What it printed.
    pub printed: String,
    /// `None` when it passed; otherwise why it failed.
    pub failed: Option<Stop>,
    /// The warnings shown while it ran (0.36), in the order they happened: they don't fail
    /// it.
    pub warnings: Vec<Stop>,
}

/// The longest a test may run, in seconds of game time, before it counts as failed.
pub const MOST_TEST_SECONDS: f64 = 600.0;

/// Runs each of a program's tests, each in a fresh copy of the program: the top of every file
/// runs first, as `cas run` would (frames don't run yet), then the test, frame after frame
/// with every frame `step` seconds long, until it ends. Saves are kept in memory, starting
/// with none for each test.
pub fn run_tests(program: &Translated, step: f64) -> Vec<TestResult> {
    (0..program.tests.len())
        .map(|i| {
            let (name, line) = program.tests[i].clone();
            let printed = Rc::new(RefCell::new(String::new()));
            let into = printed.clone();
            // Only what's printed once the test begins: the top of the file is only setting up.
            let begun = Rc::new(std::cell::Cell::new(false));
            let listening = begun.clone();
            let warnings: Rc<RefCell<Vec<Stop>>> = Rc::default();
            let failed = run_test(program, i, step, begun, warnings.clone(), move |text| {
                if listening.get() {
                    into.borrow_mut().push_str(text)
                }
            })
            .err();
            let printed = printed.borrow().clone();
            let warnings = std::mem::take(&mut *warnings.borrow_mut());
            TestResult {
                name,
                line,
                printed,
                failed,
                warnings,
            }
        })
        .collect()
}

fn run_test(
    program: &Translated,
    i: usize,
    step: f64,
    begun: Rc<std::cell::Cell<bool>>,
    warnings: Rc<RefCell<Vec<Stop>>>,
    write: impl FnMut(&str) + 'static,
) -> Result<(), Stop> {
    let lua = Lua::new();
    fast_builtins(&lua);
    let mut write = write;
    let renamed = &program.renamed;
    let result = (|| {
        let show = lua.create_function_mut(move |_, text: mlua::LuaString| {
            write(&text.to_str()?);
            Ok(())
        })?;
        // Tests run as strict, so the only thing told this way is a warning, which fails
        // nothing.
        // Only once the test begins, as for what's printed.
        let r = renamed.clone();
        let since = begun.clone();
        let warned = lua.create_function(move |_, text: String| {
            if since.get() {
                warnings.borrow_mut().push(shown_problem(&text, &r));
            }
            Ok(())
        })?;
        let helpers: Table = load_runtime(
            &lua,
            false,
            false,
            (show, store(&lua, &Saves::Memory)?, warned),
        )?;
        // The program is native code, as for `cas run`.
        lua.enable_jit(true);
        // Tests run as strict, so a problem fails the test: none is shown on the way.
        load(&lua, &helpers, program)?;
        let start: Function = helpers.get("start_test")?;
        begun.set(true);
        start.call::<()>(i + 1)?;
        let done: Function = helpers.get("test_done")?;
        let frame: Function = helpers.get("frame")?;
        let status: Function = helpers.get("status")?;
        let most = if step > 0.0 {
            (MOST_TEST_SECONDS / step).ceil() as u64
        } else {
            100_000
        };
        let mut count = 0u64;
        loop {
            if done.call::<bool>(())? {
                return Ok(Ok(()));
            }
            let (state, message): (String, Option<String>) = status.call(())?;
            match state.as_str() {
                "stuck" => return Ok(Err(stuck(&message.unwrap_or_default(), renamed))),
                "done" => {
                    return Ok(Err(Stop::Problem {
                        file: 0,
                        line: None,
                        message: "The test is waiting for something that can never happen \
                                  now, so it can't finish. Look at what it waits for."
                            .to_string(),
                    }))
                }
                _ => {}
            }
            if count >= most {
                return Ok(Err(Stop::Problem {
                    file: 0,
                    line: None,
                    message: format!(
                        "The test was still running after {MOST_TEST_SECONDS} seconds of game \
                         time, so it was stopped. Make sure what it waits for can happen \
                         sooner."
                    ),
                }));
            }
            frame.call::<()>(step)?;
            count += 1;
        }
    })();
    result.map_err(|e| problem(e, renamed))?
}

/// What `cas run` shows when a program of one file doesn't run to its end.
pub fn report(file: &str, stop: &Stop) -> String {
    report_in(&[file.to_string()], stop)
}

/// What `cas run` shows when a program doesn't run to its end, with each file's name by its
/// number.
pub fn report_in(names: &[String], stop: &Stop) -> String {
    match stop {
        Stop::Mistakes(mistakes) => format!("{}Nothing was run.\n", as_text_in(names, mistakes)),
        Stop::Problem {
            file,
            line: Some(line),
            message,
        } => format!(
            "{}, line {line}: {message}\nThe program stopped.\n",
            name_of(names, *file)
        ),
        Stop::Problem {
            file,
            line: None,
            message,
        } => format!(
            "{}: {message}\nThe program stopped.\n",
            name_of(names, *file)
        ),
    }
}

fn name_of(names: &[String], file: usize) -> &str {
    names
        .get(file)
        .or(names.first())
        .map(String::as_str)
        .unwrap_or_default()
}

/// A problem Luau found, with the file and line taken out of its message (`program:3: …`).
pub(crate) fn problem(error: mlua::Error, renamed: &[(String, String)]) -> Stop {
    let text = match &error {
        mlua::Error::RuntimeError(text) => text.clone(),
        mlua::Error::CallbackError { cause, .. } => cause.to_string(),
        mlua::Error::SyntaxError { message, .. } => {
            format!("Cas wrote Luau that Luau couldn't read, which is a bug in Cas: {message}")
        }
        other => other.to_string(),
    };
    // Luau adds where in its own workings it was; only the message matters to a Cas user.
    let text = text.split("\nstack traceback:").next().unwrap_or_default();
    let (file, line, message) = split_line(text);
    let message = if message.contains("stack overflow") {
        "A method kept calling itself and never stopped, so the program ran out of room. Make \
         sure a question in it leads to a `return` without calling itself again."
    } else {
        message
    };
    Stop::Problem {
        file,
        line,
        message: as_written(message, renamed),
    }
}

/// `program:3: …` or `program2:3: …` as file 0 or 2, line 3, and the rest.
fn split_line(text: &str) -> (usize, Option<usize>, &str) {
    let Some(rest) = text.strip_prefix("program") else {
        return (0, None, text);
    };
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let file = rest[..digits].parse().unwrap_or(0);
    let Some(rest) = rest[digits..].strip_prefix(':') else {
        return (0, None, text);
    };
    let Some((number, message)) = rest.split_once(": ") else {
        return (0, None, text);
    };
    match number.parse() {
        Ok(line) => (file, Some(line), message),
        Err(_) => (0, None, text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printed(source: &str) -> String {
        let mut out = Vec::new();
        run(source, &mut out, Clock::fixed(0.25, Some(100))).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn floats_always_show_their_point() {
        assert_eq!(printed("print(3.0, 0.5, -2.0);\nend"), "3.0 0.5 -2.0\n");
    }

    #[test]
    fn floats_show_up_to_15_digits() {
        assert_eq!(
            printed("print(0.333333333333333333);\nend"),
            "0.333333333333333\n"
        );
        assert_eq!(printed("print(0.1);\nend"), "0.1\n");
    }

    #[test]
    fn huge_floats_use_an_exponent_with_a_point() {
        assert_eq!(printed("print(100000000000000000000.0);\nend"), "1.0e+20\n");
    }

    #[test]
    fn the_biggest_ints_show_every_digit() {
        assert_eq!(
            printed("print(9007199254740991, -9007199254740991);\nend"),
            "9007199254740991 -9007199254740991\n"
        );
    }

    /// Runs Luau with the runtime's helpers as `V`, giving back what it returns.
    fn with_runtime(code: &str) -> bool {
        let lua = Lua::new();
        let write = lua.create_function(|_, _: mlua::LuaString| Ok(())).unwrap();
        let helpers: Table = lua.load(RUNTIME).call(write).unwrap();
        lua.globals().set("V", helpers).unwrap();
        lua.load(code).eval().unwrap()
    }

    #[test]
    fn arrays_stay_plain_lists_until_they_need_more() {
        // Adding, setting the next position and removing the last item keep a plain list.
        assert!(with_runtime(
            "local a = V.list({10, 20, 30}, 'int'); V.add(a, 40); V.set(a, 4, 50); \
             V.set(a, 0, 5); V.remove(a, 4); V.remove(a, 3); \
             return V.is_plain_list(a) and V.size(a) == 3 and V.get(a, 0) == 5"
        ));
        // Keys that are just the positions, written out, make a plain list too.
        assert!(with_runtime(
            "return V.is_plain_list(V.map({0, 'a', 1, 'b'}, 'string'))"
        ));
        assert!(with_runtime(
            "return not V.is_plain_list(V.map({1, 'a'}, 'string'))"
        ));
    }

    #[test]
    fn arrays_switch_in_place_for_everything_holding_them() {
        // Removing from the middle switches the same table, so another holder sees it.
        assert!(with_runtime(
            "local a = V.list({10, 20, 30}, 'int'); local held = a; V.remove(a, 1); \
             return held == a and not V.is_plain_list(held) and V.size(held) == 2 \
             and V.get(held, 2) == 30 and V.get(held, 1) == nil"
        ));
        // So does a chosen key.
        assert!(with_runtime(
            "local a = V.list({1}, 'int'); local held = a; V.set(a, 'x', 2); \
             return not V.is_plain_list(held) and V.get(held, 'x') == 2 and V.get(held, 0) == 1"
        ));
        // Clearing makes it a plain list again.
        assert!(with_runtime(
            "local a = V.list({1}, 'int'); V.set(a, 'x', 2); V.clear(a); V.add(a, 3); \
             return V.is_plain_list(a) and V.get(a, 0) == 3"
        ));
    }

    #[test]
    fn an_engine_moves_the_frames_itself() {
        use std::cell::RefCell;
        use std::rc::Rc;
        let printed = Rc::new(RefCell::new(String::new()));
        let into = printed.clone();
        let source = "module Spinner {\n    int n: 0;\n    update { n +: 1; print(n); }\n}\n\
                      Spinner s: new Spinner;\nprint(\"made\");\nafter 0.5 { print(\"half\"); }\nend";
        let mut game = Game::start(source, move |text| into.borrow_mut().push_str(text)).unwrap();
        assert_eq!(*printed.borrow(), "made\n");
        assert!(game.busy().unwrap());
        for _ in 0..3 {
            game.frame(0.25).unwrap();
        }
        assert_eq!(*printed.borrow(), "made\n1\n2\nhalf\n3\n");
    }

    #[test]
    fn an_engine_hears_of_problems_and_stuck_waits() {
        let source = "async method f() { wait 1; int x: nothing; print(x + 1); }\nf();\nend";
        // Without `strict;`, the game carries on, and the engine hears of the problem.
        let mut game = Game::start(source, |_| {}).unwrap();
        game.frame(1.0).unwrap();
        let problems = game.take_problems();
        assert!(
            matches!(problems.as_slice(), [Stop::Problem { line: Some(1), .. }]),
            "{problems:?}"
        );
        assert!(game.take_problems().is_empty());
        // With it, the problem stops the game.
        let mut game = Game::start(&format!("strict;\n{source}"), |_| {}).unwrap();
        let stop = game.frame(1.0).unwrap_err();
        assert!(
            matches!(stop, Stop::Problem { line: Some(2), .. }),
            "{stop:?}"
        );
        let game = Game::start("bool b: false;\nwait { is b? }\nend", |_| {}).unwrap();
        let stop = game.busy().unwrap_err();
        assert!(
            matches!(stop, Stop::Problem { line: Some(2), .. }),
            "{stop:?}"
        );
        let game = Game::start("print(1);\nend", |_| {}).unwrap();
        assert!(!game.busy().unwrap());
    }

    #[test]
    fn real_time_waits_for_real() {
        let start = std::time::Instant::now();
        let mut out = Vec::new();
        run("after 0.05 { print(1); }\nend", &mut out, Clock::real()).unwrap();
        assert_eq!(out, b"1\n");
        assert!(start.elapsed().as_secs_f64() >= 0.05);
    }

    #[test]
    fn a_problem_while_running_names_the_cas_line() {
        let mut out = Vec::new();
        let stop = run_luau(
            "local V = ...;\n\nerror(\"boom\")\n",
            &mut out,
            Clock::fixed(0.25, Some(1)),
        )
        .unwrap_err();
        assert_eq!(
            stop,
            Stop::Problem {
                file: 0,
                line: Some(3),
                message: "boom".into()
            }
        );
        assert_eq!(
            report("a.cas", &stop),
            "a.cas, line 3: boom\nThe program stopped.\n"
        );
    }

    #[test]
    fn problems_name_their_file() {
        assert_eq!(split_line("program:3: boom"), (0, Some(3), "boom"));
        assert_eq!(split_line("program2:14: boom"), (2, Some(14), "boom"));
        assert_eq!(split_line("programme"), (0, None, "programme"));
        assert_eq!(split_line("cas:1: x"), (0, None, "cas:1: x"));
    }
}
