//! The debugger itself, in Rust, for a host to drive (docs/host-api.md): breakpoints, pausing,
//! stepping, and reading the call stack and values while paused. `cas run --debug`'s JSON
//! messages (`super`) are a thin layer over it, so both always do the same.
//!
//! A program translated for debugging has a mark before each statement (`src/luau/notes.rs`),
//! which calls the debugger only when it must. A pause in the middle of running code can't
//! hand the half-run frame back to the host, so there the host's [`Steer`] is called, and the
//! program stays paused until it answers how to go on; the host keeps drawing and answering
//! its user from inside it. Between frames, a pause is only a state: [`Debugger::is_paused`]
//! says so, and the host stops calling frames until it goes on with [`Debugger::go`].

use std::collections::BTreeSet;
use std::path::PathBuf;

use mlua::{Function, Lua, Table, Thread, Value};

use super::stack;
use crate::luau::notes::DebugNotes;
use crate::project::{as_written, Translated};

/// The most items [`Debugger::expand`] gives at once.
pub const MOST_ITEMS: usize = 1000;

/// How the program goes on from a pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    /// Runs on until a breakpoint, a pause or a problem.
    Continue,
    /// Pauses on the next line of the same call, or, once it has ended, on the next line at its
    /// level or above (its caller, or the next `update`). Waiting code (`await`, `wait`) is
    /// stepped over: the game runs on until that code goes on.
    StepOver,
    /// Pauses on the next line run, anywhere.
    StepInto,
    /// Pauses once the call has ended, on the next line at its level or above.
    StepOut,
    /// Stops the program, as `quit;` does.
    Stop,
}

/// Why the program paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Breakpoint,
    Step,
    /// The host asked ([`Debugger::pause`]).
    Pause,
    /// A problem is about to stop a piece of code: [`Pause::message`] says which.
    Problem,
}

impl Reason {
    /// As `cas run --debug` names it: `breakpoint`, `step`, `pause` or `problem`.
    pub fn word(self) -> &'static str {
        match self {
            Reason::Breakpoint => "breakpoint",
            Reason::Step => "step",
            Reason::Pause => "pause",
            Reason::Problem => "problem",
        }
    }
}

/// Where and why the program is paused.
#[derive(Clone, Debug, PartialEq)]
pub struct Pause {
    pub reason: Reason,
    /// For a problem, the message that will be shown when it goes on.
    pub message: Option<String>,
    /// The call stack, the code running now first. Empty when paused between frames.
    pub frames: Vec<CallFrame>,
}

impl Pause {
    /// Whether it's paused between frames, with nothing running.
    pub fn between_frames(&self) -> bool {
        self.frames.is_empty()
    }
}

/// A frame of the call stack: a piece of Cas code running.
#[derive(Clone, Debug, PartialEq)]
pub struct CallFrame {
    /// As the call stack shows it: `Goblin.hit`, `update Calm in Goblin`, `the top of the file`.
    pub name: String,
    /// `method`, `update`, `enter`, `exit`, `init`, `block`, `after`, `every`, `test` or `top`.
    pub kind: &'static str,
    /// The module it's in, if any.
    pub module: Option<String>,
    /// Its file, by number ([`Debugger::files`]) and as shown.
    pub file: usize,
    pub file_name: String,
    pub line: usize,
}

/// Values seen from a frame, in groups: `variables`, `this` (the module's state and fields)
/// and `top` (the names at the top of the file).
#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub name: &'static str,
    pub values: Vec<Shown>,
}

/// A value, shown for the debugger.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub name: String,
    /// Its type as Cas writes it.
    pub ty: String,
    /// As text: like printing it, but short, with what's deep inside shown as `…`.
    pub text: String,
    /// A number to look inside it with [`Debugger::expand`], when there's something inside.
    /// Numbers last only while the program stays paused.
    pub reference: Option<usize>,
    /// How many things are inside it, when it holds any (items, values, fields).
    pub count: Option<usize>,
}

/// A page of what's inside a value.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub reference: usize,
    pub from: usize,
    /// How many there are in all.
    pub total: usize,
    pub values: Vec<Shown>,
}

/// Where a file's breakpoints went.
#[derive(Clone, Debug, PartialEq)]
pub struct Breakpoints {
    /// The file as the host named it.
    pub file: String,
    /// The file's number and its name as Cas shows it, when it's one of the program's.
    pub cas_file: Option<(usize, String)>,
    /// Each line asked for, and the line its breakpoint went on: the same line, or the next
    /// below it with code on; `None` when there's none.
    pub lines: Vec<(usize, Option<usize>)>,
}

/// What a host gives the debugger, to be told when the program pauses in the middle of running
/// code, and to be heard while it runs.
pub trait Steer {
    /// The program has paused in the middle of running code: at a breakpoint, after a step,
    /// because a pause was asked for, or before a problem stops a piece of code. It stays
    /// paused, inside the frame, until this answers how to go on; meanwhile the host can keep
    /// drawing, and use `debugger` to read the call stack and values, and set breakpoints.
    fn paused(&mut self, debugger: &mut Debugger<'_>) -> Go;

    /// Called every few thousand statements while code runs, so a host can ask to pause or
    /// stop code that runs a long time ([`Debugger::pause`], [`Debugger::stop`]).
    fn running(&mut self, _debugger: &mut Debugger<'_>) {}

    /// Between frames, once for each step: the code being stepped over or out of is waiting
    /// (`await`, `wait`), so the game runs on until it goes on. `file` and `line` are where the
    /// step started.
    fn waiting(&mut self, _file: &str, _line: usize) {}
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum StepKind {
    Over,
    Into,
    Out,
}

/// A step under way: where it started, so the debugger knows when it's done.
struct Step {
    kind: StepKind,
    /// The coroutine it started in, unless it started outside any.
    thread: Option<Thread>,
    /// The call it started in (its `_cas`), and how deep that call is in its coroutine.
    call: u64,
    depth: i32,
    file: usize,
    line: usize,
}

/// A frame of the call stack, with the levels of Luau's stack that are its own (code Cas
/// wrote inside it, like a `try`'s block, has levels of its own).
struct Frame {
    levels: Vec<stack::Level>,
    piece: Option<usize>,
    file: usize,
    line: usize,
}

/// A pause under way.
struct Held {
    info: Pause,
    frames: Vec<Frame>,
}

/// The debugger's state, shared by the marks' calls and the host.
pub(crate) struct Core {
    names: Vec<String>,
    /// Each file's full path, to match a host's names for files.
    real: Vec<Option<PathBuf>>,
    notes: DebugNotes,
    /// Each file's lines with a mark: where a breakpoint can be.
    lines: Vec<BTreeSet<usize>>,
    breaks: Vec<BTreeSet<usize>>,
    renamed: Vec<(String, String)>,
    /// What the runtime gives the debugger to steer with (`V.debugger` in debug.luau).
    pub(crate) control: Option<Table>,
    pause_wanted: bool,
    pub(crate) stop_wanted: bool,
    step: Option<Step>,
    /// Whether the host has been told the code being stepped is waiting.
    waiting_told: bool,
    /// Whether the program's top of the file has begun to run.
    pub(crate) started: bool,
    /// Whether code is running now (the top of the file, or a frame).
    pub(crate) running: bool,
    held: Option<Held>,
    /// The breakpoints the host asked for, by file as it named it, so they're placed again on
    /// the new code's lines after a reload.
    asked: Vec<(String, Vec<usize>)>,
    pub(crate) steer: Option<Box<dyn Steer>>,
}

impl Core {
    pub(crate) fn new(
        names: &[String],
        program: &Translated,
        steer: Option<Box<dyn Steer>>,
    ) -> Core {
        let mut core = Core {
            names: Vec::new(),
            real: Vec::new(),
            notes: DebugNotes::default(),
            lines: Vec::new(),
            breaks: Vec::new(),
            renamed: Vec::new(),
            control: None,
            pause_wanted: false,
            stop_wanted: false,
            step: None,
            waiting_told: false,
            started: false,
            running: false,
            held: None,
            asked: Vec::new(),
            steer,
        };
        core.take(names, program);
        core.breaks = vec![BTreeSet::new(); core.names.len()];
        core
    }

    /// What the debugger knows of the program becomes `program`'s.
    fn take(&mut self, names: &[String], program: &Translated) {
        self.real = names
            .iter()
            .map(|n| std::fs::canonicalize(n).ok())
            .collect();
        self.names = names.to_vec();
        self.renamed = program.renamed.clone();
        if let Some(notes) = &program.debug {
            self.notes = notes.clone();
        }
        self.lines = vec![BTreeSet::new(); self.names.len()];
        for &(file, line) in &self.notes.lines {
            if let Some(set) = self.lines.get_mut(file) {
                set.insert(line);
            }
        }
    }

    /// The new code is in: the breakpoints asked for are put on its lines again. Gives back
    /// where each went.
    pub(crate) fn take_new(&mut self, names: &[String], program: &Translated) -> Vec<Breakpoints> {
        self.take(names, program);
        let files = self.names.len();
        if let Some(breaks) = self.control_fn("breaks") {
            for f in 0..files.max(self.breaks.len()) {
                let _ = breaks.call::<()>((f, Vec::<usize>::new()));
            }
        }
        self.breaks = vec![BTreeSet::new(); files];
        self.asked
            .clone()
            .iter()
            .map(|(name, wanted)| self.place_breakpoints(name, wanted))
            .collect()
    }

    /// The pieces of code noted so far, which new code's notes number on from.
    pub(crate) fn pieces(&self) -> Vec<crate::luau::notes::Piece> {
        self.notes.pieces.clone()
    }

    fn control_fn(&self, name: &str) -> Option<Function> {
        self.control.as_ref().and_then(|c| c.get(name).ok())
    }

    /// The runtime's side is ready: it's given the breakpoints set before.
    pub(crate) fn connect(&mut self, control: Table) -> mlua::Result<()> {
        let breaks: Function = control.get("breaks")?;
        for (file, lines) in self.breaks.iter().enumerate() {
            let lines: Vec<usize> = lines.iter().copied().collect();
            breaks.call::<()>((file, lines))?;
        }
        self.control = Some(control);
        self.set_on();
        Ok(())
    }

    /// Whether every mark should call the debugger, told to the runtime.
    fn set_on(&self) {
        if let Some(on) = self.control_fn("on") {
            let _ = on.call::<()>(self.step.is_some() || self.pause_wanted || self.stop_wanted);
        }
    }

    fn name_of(&self, file: usize) -> String {
        self.names[file.min(self.names.len().saturating_sub(1))].clone()
    }

    /// The number of the file the host means: its name as Cas shows it, or the same file by
    /// another path.
    fn file_named(&self, name: &str) -> Option<usize> {
        if let Some(i) = self.names.iter().position(|n| n == name) {
            return Some(i);
        }
        if let Ok(real) = std::fs::canonicalize(name) {
            if let Some(i) = self.real.iter().position(|r| r.as_ref() == Some(&real)) {
                return Some(i);
            }
        }
        let plain = |s: &str| s.replace('\\', "/");
        let wanted = plain(name);
        self.names.iter().position(|n| {
            plain(n).ends_with(&format!("/{wanted}")) || wanted.ends_with(&format!("/{}", plain(n)))
        })
    }

    /// Puts a file's breakpoints on the lines wanted, or the next line below each with code.
    fn place_breakpoints(&mut self, name: &str, wanted: &[usize]) -> Breakpoints {
        let file = self.file_named(name);
        let mut placed = Vec::new();
        let mut set = BTreeSet::new();
        for &line in wanted {
            let at = file.and_then(|f| self.lines[f].range(line..).next().copied());
            if let Some(at) = at {
                set.insert(at);
            }
            placed.push((line, at));
        }
        if let Some(f) = file {
            if let Some(breaks) = self.control_fn("breaks") {
                let lines: Vec<usize> = set.iter().copied().collect();
                let _ = breaks.call::<()>((f, lines));
            }
            self.breaks[f] = set;
        }
        Breakpoints {
            file: name.to_string(),
            cas_file: file.map(|f| (f, self.names[f].clone())),
            lines: placed,
        }
    }

    /// Whether a step under way has reached the line about to run.
    fn step_reached(&self, lua: &Lua, call: u64) -> bool {
        let Some(step) = &self.step else {
            return false;
        };
        if step.kind == StepKind::Into {
            return true;
        }
        let here = stack::coroutine(lua);
        let same = match (&step.thread, &here) {
            (Some(a), Some(b)) => a.to_pointer() == b.to_pointer(),
            (None, None) => true,
            _ => false,
        };
        if !same {
            // The code being stepped has ended: the next line run anywhere is next.
            return step.thread.as_ref().is_some_and(|t| {
                matches!(
                    t.status(),
                    mlua::thread::ThreadStatus::Finished | mlua::thread::ThreadStatus::Error
                )
            });
        }
        if step.kind == StepKind::Over && call == step.call {
            return true;
        }
        // Another call at the step's level or above: the call stepped in has ended.
        call != step.call && stack::depth_here(lua) <= step.depth
    }

    /// Lets the host's steer be heard while code runs.
    fn hear(&mut self, lua: &Lua) {
        if let Some(mut steer) = self.steer.take() {
            steer.running(&mut Debugger { core: self, lua });
            self.steer = Some(steer);
        }
    }

    /// A mark called the debugger: line `line` of file `file` is about to run, in call `call`.
    /// Gives back whether to stop the program.
    pub(crate) fn hit(&mut self, lua: &Lua, file: usize, line: usize, call: u64) -> bool {
        self.hear(lua);
        if self.stop_wanted {
            return true;
        }
        let reason = if self.pause_wanted {
            Some(Reason::Pause)
        } else if self.breaks.get(file).is_some_and(|b| b.contains(&line)) {
            Some(Reason::Breakpoint)
        } else if self.step_reached(lua, call) {
            Some(Reason::Step)
        } else {
            None
        };
        match reason {
            Some(reason) => self.pause_here(lua, reason, None),
            None => false,
        }
    }

    /// Pauses the program here, in the middle of running code, and asks the host's steer how
    /// to go on. Gives back whether to stop the program.
    pub(crate) fn pause_here(&mut self, lua: &Lua, reason: Reason, message: Option<&str>) -> bool {
        self.pause_wanted = false;
        self.step = None;
        let frames = frames_of(stack::levels(lua));
        let info = Pause {
            reason,
            message: message.map(|m| as_written(m, &self.renamed)),
            frames: frames.iter().map(|f| self.call_frame(f)).collect(),
        };
        self.held = Some(Held { info, frames });
        let go = match self.steer.take() {
            Some(mut steer) => {
                let go = steer.paused(&mut Debugger { core: self, lua });
                self.steer = Some(steer);
                go
            }
            None => Go::Continue,
        };
        let held = self.held.take();
        self.forget();
        match go {
            Go::Continue => {}
            Go::Stop => self.stop_wanted = true,
            Go::StepOver | Go::StepInto | Go::StepOut => {
                let frames = held.map(|h| h.frames).unwrap_or_default();
                self.step = Some(step_from(lua, kind_of(go), &frames));
                self.waiting_told = false;
            }
        }
        self.set_on();
        self.stop_wanted
    }

    /// Values handed out while paused are forgotten when it goes on.
    fn forget(&self) {
        if let Some(forget) = self.control_fn("forget") {
            let _ = forget.call::<()>(());
        }
    }

    /// Pauses between frames, with nothing running.
    fn pause_between(&mut self) {
        self.pause_wanted = false;
        self.step = None;
        self.held = Some(Held {
            info: Pause {
                reason: Reason::Pause,
                message: None,
                frames: Vec::new(),
            },
            frames: Vec::new(),
        });
        self.set_on();
    }

    /// Before a frame: the host is told when the code being stepped is waiting.
    pub(crate) fn before_frame(&mut self) {
        let Some(step) = &self.step else {
            return;
        };
        let waiting = step
            .thread
            .as_ref()
            .is_some_and(|t| t.status() == mlua::thread::ThreadStatus::Resumable);
        if waiting && !self.waiting_told {
            self.waiting_told = true;
            let (file, line) = (self.name_of(step.file), step.line);
            if let Some(mut steer) = self.steer.take() {
                steer.waiting(&file, line);
                self.steer = Some(steer);
            }
        }
    }

    /// After running code: a pause asked for that found no line to pause on pauses between
    /// frames.
    pub(crate) fn after_running(&mut self) {
        self.running = false;
        if self.pause_wanted && !self.stop_wanted {
            self.pause_between();
        }
    }

    pub(crate) fn is_paused(&self) -> bool {
        self.held.is_some()
    }

    /// The name, kind and place of a frame.
    fn call_frame(&self, frame: &Frame) -> CallFrame {
        let piece = frame.piece.and_then(|p| self.notes.pieces.get(p));
        let (name, kind, module) = match piece {
            Some(p) => (
                as_written(&p.label, &self.renamed),
                p.kind,
                p.module.as_deref().map(|m| as_written(m, &self.renamed)),
            ),
            None => ("the program".to_string(), "block", None),
        };
        CallFrame {
            name,
            kind,
            module,
            file: frame.file,
            file_name: self.name_of(frame.file),
            line: frame.line,
        }
    }

    /// A value shown: its name, type, text, and a number to ask for what's inside it.
    fn shown(&self, name: &str, value: Value, float: bool, ty: Option<&str>) -> Shown {
        let described = self.control_fn("describe").and_then(|f| {
            f.call::<(String, String, usize, Option<usize>)>((value, float, ty))
                .ok()
        });
        let (text, word, reference, count) =
            described.unwrap_or_else(|| ("?".to_string(), "value".to_string(), 0, None));
        Shown {
            name: name.to_string(),
            ty: as_written(&word, &self.renamed),
            text: as_written(&text, &self.renamed),
            reference: (reference > 0).then_some(reference),
            count,
        }
    }

    /// What's inside the value numbered `reference`, from item `from`, at most `count`, and
    /// how many there are in all.
    fn entries(&self, reference: usize, from: usize, count: usize) -> (Vec<Shown>, usize) {
        let Some(expand) = self.control_fn("expand") else {
            return (Vec::new(), 0);
        };
        let Ok((list, total)) = expand.call::<(Option<Table>, usize)>((reference, from, count))
        else {
            return (Vec::new(), 0);
        };
        let Some(list) = list else {
            return (Vec::new(), 0);
        };
        let mut out = Vec::new();
        for entry in list.sequence_values::<Table>().flatten() {
            let name: String = entry.get(1).unwrap_or_default();
            let text: String = entry.get(2).unwrap_or_default();
            let word: String = entry.get(3).unwrap_or_default();
            let reference: usize = entry.get(4).unwrap_or(0);
            let inside: Option<usize> = entry.get(5).unwrap_or(None);
            out.push(Shown {
                name: as_written(&name, &self.renamed),
                ty: as_written(&word, &self.renamed),
                text: as_written(&text, &self.renamed),
                reference: (reference > 0).then_some(reference),
                count: inside,
            });
        }
        (out, total)
    }

    /// A module's state and fields, each shown.
    fn inside_of(&self, module: &Table) -> Vec<Shown> {
        let Some(describe) = self.control_fn("describe") else {
            return Vec::new();
        };
        let Ok((_, _, reference, _)) = describe.call::<(String, String, usize, Option<usize>)>((
            module.clone(),
            false,
            None::<String>,
        )) else {
            return Vec::new();
        };
        if reference == 0 {
            return Vec::new();
        }
        self.entries(reference, 0, MOST_ITEMS).0
    }
}

fn kind_of(go: Go) -> StepKind {
    match go {
        Go::StepOver => StepKind::Over,
        Go::StepOut => StepKind::Out,
        _ => StepKind::Into,
    }
}

/// The debugger, as a host drives it: while the program runs, and while it's paused (in the
/// middle of running code, inside [`Steer::paused`], or between frames).
pub struct Debugger<'a> {
    pub(crate) core: &'a mut Core,
    pub(crate) lua: &'a Lua,
}

impl Debugger<'_> {
    /// Each file of the program as shown, by its number; the first is the one given.
    pub fn files(&self) -> &[String] {
        &self.core.names
    }

    /// Sets a file's breakpoints, all at once (an empty list clears them). `file` is its name
    /// as Cas shows it, or another path to the same file. Each goes on the line given, or the
    /// next line below it with code on. They're kept, and put on the new code's lines after a
    /// reload.
    pub fn set_breakpoints(&mut self, file: &str, lines: &[usize]) -> Breakpoints {
        if let Some(i) = self.core.asked.iter().position(|(n, _)| n == file) {
            self.core.asked.remove(i);
        }
        self.core.asked.push((file.to_string(), lines.to_vec()));
        self.core.place_breakpoints(file, lines)
    }

    /// Asks the program to pause: between frames, it pauses now, so the host stops calling
    /// frames until it goes on; while code runs (or before it starts), on the next line run.
    pub fn pause(&mut self) {
        if self.core.held.is_some() {
            return;
        }
        if self.core.running || !self.core.started {
            self.pause_on_next_line();
        } else {
            self.core.pause_between();
        }
    }

    /// Asks the program to pause on the next line it runs; if a frame runs no line at all
    /// (the game is only waiting, say for a timer), it pauses once that frame has ended.
    pub fn pause_on_next_line(&mut self) {
        if self.core.held.is_some() {
            return;
        }
        self.core.pause_wanted = true;
        self.core.set_on();
    }

    /// Asks the program to stop, as `quit;` does: at once between frames, or on the next line
    /// while code runs.
    pub fn stop(&mut self) {
        self.core.stop_wanted = true;
        self.core.set_on();
    }

    /// Whether the program is paused.
    pub fn is_paused(&self) -> bool {
        self.core.is_paused()
    }

    /// Where and why it's paused, while it is.
    pub fn pause_info(&self) -> Option<&Pause> {
        self.core.held.as_ref().map(|h| &h.info)
    }

    /// Goes on from a pause between frames, as `how` says; stepping from there pauses on the
    /// next line run anywhere. A pause in the middle of running code goes on when
    /// [`Steer::paused`] answers instead.
    pub fn go(&mut self, how: Go) -> Result<(), String> {
        match &self.core.held {
            None => Err(
                "The program isn't paused, so it can't go on. Pause it first, or set a breakpoint."
                    .to_string(),
            ),
            Some(held) if !held.frames.is_empty() || self.core.running => Err(
                "The program is paused in the middle of running code: it goes on when the steer's \
                 `paused` gives back how."
                    .to_string(),
            ),
            Some(_) => {
                self.core.held = None;
                self.core.forget();
                match how {
                    Go::Continue => {}
                    Go::Stop => self.core.stop_wanted = true,
                    _ => {
                        self.core.step = Some(step_from(self.lua, StepKind::Into, &[]));
                        self.core.waiting_told = false;
                    }
                }
                self.core.set_on();
                Ok(())
            }
        }
    }

    /// The values seen from frame `frame` of the call stack (counted from 0, the code running
    /// now): its `variables`, `this` (the module's state and fields, when it's a module's
    /// code) and `top` (the names at the top of its file). Without a frame, only the names at
    /// the top of every file: all there is when paused between frames. Only while paused.
    pub fn values(&mut self, frame: Option<usize>) -> Result<Vec<Scope>, String> {
        let core = &*self.core;
        let Some(held) = &core.held else {
            return Err(
                "\"values\" works only while the program is paused, when its values hold still."
                    .to_string(),
            );
        };
        let frames = &held.frames;
        if let Some(i) = frame {
            if i >= frames.len() {
                return Err(format!(
                    "There's no frame {i} in the call stack: it has {} (counted from 0).",
                    frames.len()
                ));
            }
        }
        let mut scopes = Vec::new();
        if let Some(i) = frame {
            let frame = &frames[i];
            let head = frame
                .piece
                .and_then(|p| core.notes.pieces.get(p))
                .map_or(1, |p| p.head);
            // The piece's own level first, then the code Cas wrote inside it, so the
            // variables made innermost win.
            let mut found: Vec<(String, Value)> = Vec::new();
            let mut this = None;
            for (n, level) in frame.levels.iter().rev().enumerate() {
                for (name, value) in stack::variables(self.lua, level.level, n == 0) {
                    if name == "self" {
                        this = Some(value);
                        continue;
                    }
                    let Some(name) = name.strip_prefix("v_") else {
                        continue;
                    };
                    match found.iter_mut().find(|(n, _)| n == name) {
                        Some(slot) => slot.1 = value,
                        None => found.push((name.to_string(), value)),
                    }
                }
            }
            let shown: Vec<Shown> = found
                .into_iter()
                .map(|(name, value)| {
                    let noted = core.notes.type_of(frame.file, head, frame.line, &name);
                    core.shown(
                        &as_written(&name, &core.renamed),
                        value,
                        noted.is_some_and(|v| v.float),
                        noted.map(|v| v.ty.as_str()),
                    )
                })
                .collect();
            scopes.push(Scope {
                name: "variables",
                values: shown,
            });
            if let Some(Value::Table(me)) = &this {
                scopes.push(Scope {
                    name: "this",
                    values: core.inside_of(me),
                });
            }
        }
        let top = core
            .control_fn("top")
            .and_then(|f| f.call::<Option<Table>>(()).ok())
            .flatten();
        if let Some(top) = top {
            let file = frame.map(|i| frames[i].file);
            let shown: Vec<Shown> = core
                .notes
                .tops
                .iter()
                .filter(|t| file.is_none_or(|f| t.file == f))
                .map(|t| {
                    let key = format!("v_{}", t.inside);
                    let (name, value) = match &t.module {
                        Some(module) => (
                            format!("{}.{}", as_written(module, &core.renamed), t.inside),
                            core.control_fn("static")
                                .and_then(|f| f.call::<Value>((module.as_str(), key)).ok())
                                .unwrap_or(Value::Nil),
                        ),
                        None => (
                            as_written(&t.inside, &core.renamed),
                            top.get(key).unwrap_or(Value::Nil),
                        ),
                    };
                    core.shown(&name, value, t.float, Some(&t.ty))
                })
                .collect();
            scopes.push(Scope {
                name: "top",
                values: shown,
            });
        }
        Ok(scopes)
    }

    /// The module whose code frame `frame` of the call stack is running (counted from 0, the
    /// code running now), the very one, so a host can say which of its things it's on and read
    /// or set its fields ([`crate::host::Hosted::fields`]). `None` when the frame isn't a
    /// module's code, or the program isn't paused in the middle of running code.
    pub fn module(&self, frame: usize) -> Option<crate::host::Module> {
        let held = self.core.held.as_ref()?;
        let frame = held.frames.get(frame)?;
        frame.levels.iter().find_map(|level| {
            stack::variables(self.lua, level.level, true)
                .into_iter()
                .find_map(|(name, value)| match value {
                    Value::Table(me) if name == "self" => Some(crate::host::Module(me)),
                    _ => None,
                })
        })
    }

    /// What's inside a value [`Debugger::values`] gave a `reference` for, a page at a time:
    /// from item `from`, at most `count` (no more than [`MOST_ITEMS`]). Only while paused.
    pub fn expand(&mut self, reference: usize, from: usize, count: usize) -> Result<Page, String> {
        if self.core.held.is_none() {
            return Err(
                "\"expand\" works only while the program is paused, when its values hold still."
                    .to_string(),
            );
        }
        let (values, total) = self.core.entries(reference, from, count.min(MOST_ITEMS));
        if reference == 0 || (values.is_empty() && total == 0) {
            return Err(format!(
                "There's no value {reference} to look inside. Values are numbered afresh each \
                 time the program pauses: ask for \"values\" again."
            ));
        }
        Ok(Page {
            reference,
            from,
            total,
            values,
        })
    }

    /// The pieces of code noted so far, for translating new code for a reload.
    pub(crate) fn pieces(&self) -> Vec<crate::luau::notes::Piece> {
        self.core.pieces()
    }
}

/// The levels of the stack grouped into frames, each piece of Cas code with the levels of
/// code Cas wrote inside it, the one running now first.
fn frames_of(levels: Vec<stack::Level>) -> Vec<Frame> {
    let mut frames = Vec::new();
    let mut group: Vec<stack::Level> = Vec::new();
    for level in levels {
        let starts = level.cas.is_some();
        group.push(level);
        if starts {
            let top = &group[0];
            frames.push(Frame {
                file: top.file,
                line: top.line,
                piece: group.last().and_then(stack::Level::piece),
                levels: std::mem::take(&mut group),
            });
        }
    }
    // Levels below the last piece of Cas code are only Cas's way in (`V.begin`), unless
    // nothing else is there.
    if let Some(top) = group.first().filter(|_| frames.is_empty()) {
        frames.push(Frame {
            file: top.file,
            line: top.line,
            piece: None,
            levels: group,
        });
    }
    frames
}

/// A step starting from where the program is paused.
fn step_from(lua: &Lua, kind: StepKind, frames: &[Frame]) -> Step {
    let start = frames.first().and_then(|f| f.levels.last().map(|l| (f, l)));
    match start {
        Some((frame, level)) => Step {
            kind,
            thread: stack::coroutine(lua),
            call: level.cas.unwrap_or(0),
            depth: level.depth,
            file: frame.file,
            line: frame.line,
        },
        // Paused between frames: the next line run anywhere.
        None => Step {
            kind: StepKind::Into,
            thread: None,
            call: 0,
            depth: 0,
            file: 0,
            line: 0,
        },
    }
}
