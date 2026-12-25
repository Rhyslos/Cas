//! The debugger: `cas run --debug`, which runs a program while an editor watches and steers
//! it over standard input and output, one JSON message to a line (docs/debug-json.md).
//!
//! The program is translated with a mark before each statement (`src/luau/notes.rs`). A mark
//! calls the debugger only when it must: on a line with a breakpoint, while stepping or when a
//! pause is wanted, and every few thousand statements so the editor is heard while code runs.
//! When the program pauses, the debugger waits right there, inside the mark, reading the
//! editor's messages: it reads the call stack and variables straight from Luau's stack, and
//! goes on when told. Between frames it listens too, so a program that's only waiting can be
//! paused, stopped or given breakpoints.
//!
//! Stepping, with each piece of code's call told apart by its `_cas`:
//!
//! - **into:** pauses on the next line run, anywhere.
//! - **over:** pauses on the next line of the same call, or once that call has ended, on the
//!   next line at its level or above in the same code (its caller, or the next `update`).
//! - **out:** pauses once the call has ended, on the next line at its level or above.
//!
//! Over and out keep to the coroutine (the waiting code) they started in, so stepping over an
//! `await` or a `wait` lets the game run on until that code goes on, and the editor is told
//! it's waiting. If that code ends, the next line run anywhere pauses.
//!
//! The same session runs `cas run --reload` too: the program is translated without the
//! debugger's marks, so it runs at full speed, and only `reload` and `stop` steer it. Both
//! take `reload` (see [`crate::reload`]): the new code is translated at once, and put in at
//! the next frame boundary, never in the middle of a frame.
//!
//! Everything here is a thin layer of JSON over the debugger and reloading as a host uses them
//! from Rust ([`crate::host::Hosted`], [`core::Debugger`]), so both always do the same.

pub mod core;
pub mod json;
mod stack;

use std::cell::{Cell, RefCell};
use std::io::Write;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use mlua::Lua;

pub use self::core::{
    Breakpoints, CallFrame, Debugger, Go, Page, Pause, Reason, Scope, Shown, Steer, MOST_ITEMS,
};
use self::json::{Json, Object};
use crate::host::{Hosted, Options, Reload, Status};
use crate::luau::Editing;
use crate::mistake::with_hints_as_json;
use crate::project::{Built, Translated};
use crate::run::{Clock, Saves, Stop};
/// Translates the program again for a reload: given the editor's unsaved files (each file's
/// name as the editor gives it, and its text), and how to write it. `Err` when the program's
/// first file can't be read, in plain words.
pub type Rebuild = Box<dyn FnMut(&[(String, String)], &Editing) -> Result<Built, String>>;

/// What kind of session the editor started.
pub struct Session {
    /// `cas run --debug`: the debugger's marks are in, and every command works. Otherwise
    /// `cas run --reload`: only `start`, `reload` and `stop`.
    pub debugging: bool,
    /// How to translate the program again for `reload`; without it, `reload` isn't possible.
    pub rebuild: Option<Rebuild>,
}

/// The shape of the messages: it only goes up when something is taken away or changes meaning.
pub const FORMAT: u32 = 1;

/// How many items `expand` gives when it isn't told.
const ITEMS: usize = 100;

/// Real time aims for this many frames a second, as in `cas run`.
const FRAMES_A_SECOND: f64 = 60.0;

/// Runs a program translated for debugging ([`crate::project::translate_for_debugging`]),
/// reading the editor's messages, one to a line, from `commands`, and writing its own to `out`.
/// Gives back the exit code: 0 when the program ran to its end (or was stopped), 1 when it had
/// mistakes or problems.
pub fn debug(
    built: &Built,
    saves: &Saves,
    clock: Clock,
    commands: Receiver<String>,
    out: Box<dyn Write>,
) -> u8 {
    let session = Session {
        debugging: true,
        rebuild: None,
    };
    session_run(built, saves, clock, commands, out, session)
}

/// Runs a program translated for an editor's session ([`crate::project::translate_for_editor`]),
/// as `session` says: for the debugger, or only to reload its code while it runs. Otherwise as
/// [`debug`].
pub fn session_run(
    built: &Built,
    saves: &Saves,
    clock: Clock,
    commands: Receiver<String>,
    out: Box<dyn Write>,
    session: Session,
) -> u8 {
    let out = Rc::new(RefCell::new(out));
    let send = {
        let out = out.clone();
        move |line: String| {
            let mut out = out.borrow_mut();
            let _ = out.write_all(line.as_bytes());
            let _ = out.write_all(b"\n");
            let _ = out.flush();
        }
    };
    let ready = Object::new()
        .text("event", "ready")
        .number("format", FORMAT)
        .text("cas", crate::VERSION)
        .text("mode", if session.debugging { "debug" } else { "reload" })
        .raw(
            "files",
            &json::list(
                &built
                    .names
                    .iter()
                    .map(|n| json::text(n))
                    .collect::<Vec<_>>(),
            ),
        )
        .done();
    send(ready);
    let program = match &built.result {
        Ok(program) => program,
        Err(mistakes) => {
            let list = with_hints_as_json(&built.names, mistakes, &built.hints).replace('\n', "");
            send(
                Object::new()
                    .text("event", "mistakes")
                    .raw("mistakes", &list)
                    .done(),
            );
            send(ended(1, false));
            return 1;
        }
    };
    if session.debugging && program.debug.is_none() {
        send(
            Object::new()
                .text("event", "error")
                .text(
                    "message",
                    "This program wasn't translated for debugging, which is a bug in Cas.",
                )
                .done(),
        );
        send(ended(1, false));
        return 1;
    }
    let send: Rc<dyn Fn(String)> = Rc::new(send);
    let talk = Rc::new(RefCell::new(Talk {
        commands,
        send: send.clone(),
        debugging: session.debugging,
        rebuild: session.rebuild,
        started: false,
        pending: None,
        resumed: false,
    }));
    let names = Rc::new(RefCell::new(built.names.clone()));
    let problems = Rc::new(Cell::new(0usize));
    let options = Options {
        print: {
            let send = send.clone();
            Box::new(move |text: &str| {
                send(
                    Object::new()
                        .text("event", "output")
                        .text("text", text)
                        .done(),
                )
            })
        },
        problem: Some({
            let (send, names, problems) = (send.clone(), names.clone(), problems.clone());
            Box::new(move |stop: Stop| {
                if stop.is_warning() {
                    send(warning_json(&names.borrow(), &stop));
                    return;
                }
                problems.set(problems.get() + 1);
                send(problem_json(&names.borrow(), &stop, false));
            })
        }),
        saves: saves.clone(),
        chance: None,
        steer: Some(Box::new(Listener { talk: talk.clone() })),
        native: false,
    };
    let lua = Lua::new();
    if program.debug.is_none() {
        // A `--reload` session: the Luau is Cas's own, as for `cas run`.
        crate::run::fast_builtins(&lua);
    }
    let mut hosted = Hosted::new(lua, program, &built.names, options);
    // Before starting: breakpoints, a pause, and `start`.
    loop {
        let message = talk.borrow().commands.recv();
        let Ok(message) = message else {
            return 0;
        };
        let mut t = talk.borrow_mut();
        let flow = match hosted.as_mut() {
            Ok(h) => h
                .debugger(|d| t.handle(Some(d), &message, false))
                .unwrap_or_else(|| t.handle(None, &message, false)),
            Err(_) => t.handle(None, &message, false),
        };
        match flow {
            Flow::Start => break,
            Flow::Quit => {
                send(ended(0, true));
                return 0;
            }
            _ => {}
        }
    }
    let run = Run {
        talk,
        send,
        names,
        problems,
    };
    match hosted {
        Ok(hosted) => run.run(hosted, clock),
        Err(stop) => run.finish(Some(stop), false),
    }
}

fn ended(code: u8, stopped: bool) -> String {
    Object::new()
        .text("event", "ended")
        .number("code", code)
        .boolean("stopped", stopped)
        .done()
}

/// What a message from the editor leads to.
#[derive(PartialEq)]
enum Flow {
    /// Nothing changes: keep doing what was being done.
    Stay,
    /// `start`, before the program has started.
    Start,
    /// Go on from a pause.
    Go(Go),
    /// Stop the program.
    Quit,
}

/// New code waiting for the next frame boundary to go in.
struct Pending {
    names: Vec<String>,
    program: Translated,
    id: Option<Json>,
}

/// The editor's side of the session: its messages, and what they've asked for.
struct Talk {
    commands: Receiver<String>,
    send: Rc<dyn Fn(String)>,
    /// Whether the debugger's marks are in (`--debug`), or only reloading is (`--reload`).
    debugging: bool,
    rebuild: Option<Rebuild>,
    started: bool,
    pending: Option<Pending>,
    /// Whether the program has just gone on from a pause, so real time starts again from now.
    resumed: bool,
}

impl Talk {
    fn tell(&self, message: String) {
        (self.send)(message);
    }

    /// Tells the editor something went wrong with its message.
    fn complain(&self, id: Option<&Json>, message: &str) {
        self.tell(
            with_id(Object::new().text("event", "error"), id)
                .text("message", message)
                .done(),
        );
    }

    /// Does what one message from the editor asks, with the debugger when debugging. A
    /// `pause` while code waits to run pauses on its next line when `next_line`, otherwise
    /// at once.
    fn handle(&mut self, d: Option<&mut Debugger<'_>>, message: &str, next_line: bool) -> Flow {
        let command = match json::parse(message) {
            Ok(command) => command,
            Err(why) => {
                self.complain(
                    None,
                    &format!(
                        "Cas couldn't read that message as JSON ({why}). Send one JSON object to \
                         a line, like {{\"command\": \"continue\"}}."
                    ),
                );
                return Flow::Stay;
            }
        };
        let id = command.get("id");
        let Some(name) = command.get("command").and_then(Json::text) else {
            self.complain(
                id,
                "Each message needs a \"command\", like {\"command\": \"continue\"}.",
            );
            return Flow::Stay;
        };
        let debugging_only = [
            "setBreakpoints",
            "pause",
            "continue",
            "stepOver",
            "stepInto",
            "stepOut",
            "values",
            "expand",
        ];
        let d = match d {
            Some(d) if self.debugging => Some(d),
            _ if debugging_only.contains(&name) => {
                self.complain(
                    id,
                    &format!(
                        "\"{name}\" works only with the debugger: start Cas with `cas run --debug` \
                         instead of `--reload`. Reloading works with both."
                    ),
                );
                return Flow::Stay;
            }
            _ => None,
        };
        let paused = d.as_ref().is_some_and(|d| d.is_paused());
        match name {
            "start" if !self.started => {
                self.started = true;
                Flow::Start
            }
            "start" => {
                self.complain(id, "The program has started already.");
                Flow::Stay
            }
            "stop" => Flow::Quit,
            "reload" => {
                let pieces = d.as_ref().map(|d| d.pieces());
                self.reload(&command, id, paused, pieces);
                Flow::Stay
            }
            _ => {
                let d = d.expect("the debugger's commands come with it");
                self.debugger_command(d, name, &command, id, paused, next_line)
            }
        }
    }

    fn debugger_command(
        &mut self,
        d: &mut Debugger<'_>,
        name: &str,
        command: &Json,
        id: Option<&Json>,
        paused: bool,
        next_line: bool,
    ) -> Flow {
        match name {
            "setBreakpoints" => {
                let Some(file) = command.get("file").and_then(Json::text) else {
                    self.complain(
                        id,
                        "\"setBreakpoints\" needs the \"file\" and its \"lines\": {\"command\": \
                         \"setBreakpoints\", \"file\": \"hero.cas\", \"lines\": [12]}.",
                    );
                    return Flow::Stay;
                };
                let wanted: Vec<usize> = match command.get("lines").map(|l| l.list()) {
                    Some(Some(list)) => list.iter().filter_map(Json::count).collect(),
                    None => Vec::new(),
                    Some(None) => {
                        self.complain(id, "\"lines\" is a list of line numbers, like [12, 30].");
                        return Flow::Stay;
                    }
                };
                let placed = d.set_breakpoints(file, &wanted);
                self.tell(breakpoints_json(&placed, id));
                Flow::Stay
            }
            "pause" if paused => {
                self.complain(
                    id,
                    "The program is paused already. Send \"continue\" to go on.",
                );
                Flow::Stay
            }
            "pause" => {
                if next_line {
                    d.pause_on_next_line();
                } else {
                    d.pause();
                }
                Flow::Stay
            }
            "continue" | "stepOver" | "stepInto" | "stepOut" if !paused => {
                self.complain(
                    id,
                    &format!(
                        "\"{name}\" works only while the program is paused. Send \"pause\" first, \
                         or set a breakpoint."
                    ),
                );
                Flow::Stay
            }
            "continue" => Flow::Go(Go::Continue),
            "stepOver" => Flow::Go(Go::StepOver),
            "stepInto" => Flow::Go(Go::StepInto),
            "stepOut" => Flow::Go(Go::StepOut),
            "values" | "expand" if !paused => {
                self.complain(
                    id,
                    &format!("\"{name}\" works only while the program is paused, when its values hold still."),
                );
                Flow::Stay
            }
            "values" => {
                let frame = match command.get("frame") {
                    None | Some(Json::Null) => None,
                    Some(n) => match n.count() {
                        Some(i) => Some(i),
                        None => {
                            let count = d.pause_info().map_or(0, |p| p.frames.len());
                            self.complain(
                                id,
                                &format!(
                                    "There's no frame {} in the call stack: it has {count} \
                                     (counted from 0).",
                                    write_json(n)
                                ),
                            );
                            return Flow::Stay;
                        }
                    },
                };
                match d.values(frame) {
                    Ok(scopes) => {
                        let o = with_id(Object::new().text("event", "values"), id);
                        let o = match frame {
                            Some(i) => o.number("frame", i),
                            None => o.raw("frame", "null"),
                        };
                        let scopes: Vec<String> = scopes
                            .iter()
                            .map(|s| {
                                Object::new()
                                    .text("name", s.name)
                                    .raw("values", &shown_list(&s.values))
                                    .done()
                            })
                            .collect();
                        self.tell(o.raw("scopes", &json::list(&scopes)).done());
                    }
                    Err(why) => self.complain(id, &why),
                }
                Flow::Stay
            }
            "expand" => {
                let Some(reference) = command.get("ref").and_then(Json::count).filter(|r| *r > 0)
                else {
                    self.complain(
                        id,
                        "\"expand\" needs the \"ref\" of a value, as \"values\" gave it: {\"command\": \
                         \"expand\", \"ref\": 3}.",
                    );
                    return Flow::Stay;
                };
                let from = command.get("from").and_then(Json::count).unwrap_or(0);
                let count = command
                    .get("count")
                    .and_then(Json::count)
                    .unwrap_or(ITEMS)
                    .min(MOST_ITEMS);
                match d.expand(reference, from, count) {
                    Ok(page) => self.tell(
                        with_id(Object::new().text("event", "values"), id)
                            .number("ref", page.reference)
                            .number("from", page.from)
                            .number("total", page.total)
                            .raw("values", &shown_list(&page.values))
                            .done(),
                    ),
                    Err(why) => self.complain(id, &why),
                }
                Flow::Stay
            }
            other => {
                self.complain(
                    id,
                    &format!(
                        "Cas doesn't know the command \"{other}\". The commands are start, \
                         setBreakpoints, continue, pause, stepOver, stepInto, stepOut, values, \
                         expand, reload and stop."
                    ),
                );
                Flow::Stay
            }
        }
    }

    /// `reload`: the program is translated again, with the editor's unsaved files. With
    /// mistakes, the old code goes on running and the editor is told them; otherwise the new
    /// code waits for the next frame boundary.
    fn reload(
        &mut self,
        command: &Json,
        id: Option<&Json>,
        paused: bool,
        pieces: Option<Vec<crate::luau::notes::Piece>>,
    ) {
        if !self.started {
            self.complain(
                id,
                "The program hasn't started yet, so there's nothing to reload: send \"start\", \
                 which reads the files as they are now.",
            );
            return;
        }
        let texts: Vec<(String, String)> = match command.get("files") {
            None | Some(Json::Null) => Vec::new(),
            Some(Json::Object(files)) => {
                let mut texts = Vec::new();
                for (name, text) in files {
                    let Some(text) = text.text() else {
                        self.complain(
                            id,
                            &format!(
                                "Each of \"files\" is a file's text, as a string: \"{name}\" \
                                 isn't one. Like {{\"files\": {{\"hero.cas\": \"…\"}}}}."
                            ),
                        );
                        return;
                    };
                    texts.push((name.clone(), text.to_string()));
                }
                texts
            }
            Some(_) => {
                self.complain(
                    id,
                    "\"files\" holds the files not saved yet, each name with its text: \
                     {\"files\": {\"hero.cas\": \"…\"}}. Leave it out to read every file \
                     from the disk.",
                );
                return;
            }
        };
        let editing = Editing {
            debug: if self.debugging {
                Some(pieces.unwrap_or_default())
            } else {
                None
            },
            reload: true,
        };
        let Some(rebuild) = self.rebuild.as_mut() else {
            self.complain(id, "This session can't reload its code.");
            return;
        };
        let built = match rebuild(&texts, &editing) {
            Ok(built) => built,
            Err(why) => {
                self.complain(id, &why);
                return;
            }
        };
        match built.result {
            Err(mistakes) => {
                let list =
                    with_hints_as_json(&built.names, &mistakes, &built.hints).replace('\n', "");
                self.tell(
                    with_id(Object::new().text("event", "reloadMistakes"), id)
                        .raw("mistakes", &list)
                        .text(
                            "message",
                            &crate::host::reload_mistakes_message(mistakes.len()),
                        )
                        .done(),
                );
            }
            Ok(program) => {
                if paused {
                    self.tell(
                        with_id(Object::new().text("event", "reloadWaiting"), id)
                            .text(
                                "message",
                                "The new code is ready. It goes in when the program goes on, \
                                 once the frame it's paused in has ended.",
                            )
                            .done(),
                    );
                }
                self.pending = Some(Pending {
                    names: built.names,
                    program,
                    id: id.cloned(),
                });
            }
        }
    }
}

/// The steer the JSON session gives the debugger: a pause in the middle of running code tells
/// the editor and waits for its messages; while code runs, the editor's messages are heard.
struct Listener {
    talk: Rc<RefCell<Talk>>,
}

impl Steer for Listener {
    fn paused(&mut self, d: &mut Debugger<'_>) -> Go {
        let mut talk = self.talk.borrow_mut();
        if let Some(info) = d.pause_info() {
            talk.tell(paused_json(info));
        }
        let go = loop {
            let Ok(message) = talk.commands.recv() else {
                break Go::Stop;
            };
            match talk.handle(Some(d), &message, false) {
                Flow::Go(go) => break go,
                Flow::Quit => break Go::Stop,
                _ => {}
            }
        };
        if go != Go::Stop {
            talk.tell(Object::new().text("event", "continued").done());
        }
        talk.resumed = true;
        go
    }

    fn running(&mut self, d: &mut Debugger<'_>) {
        let mut talk = self.talk.borrow_mut();
        loop {
            match talk.commands.try_recv() {
                Ok(message) => {
                    if talk.handle(Some(d), &message, true) == Flow::Quit {
                        d.stop();
                        return;
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    // The editor has gone: nobody can steer the program now.
                    d.stop();
                    return;
                }
            }
        }
    }

    fn waiting(&mut self, file: &str, line: usize) {
        self.talk.borrow().tell(
            Object::new()
                .text("event", "waiting")
                .text("file", file)
                .number("line", line)
                .done(),
        );
    }
}

/// The program running in the session.
struct Run {
    talk: Rc<RefCell<Talk>>,
    send: Rc<dyn Fn(String)>,
    names: Rc<RefCell<Vec<String>>>,
    problems: Rc<Cell<usize>>,
}

/// What hearing the editor between frames led to.
enum Heard {
    Nothing,
    Quit,
}

impl Run {
    /// Tells the editor how the program ended, giving back the exit code.
    fn finish(&self, stop: Option<Stop>, stopped: bool) -> u8 {
        let code = match &stop {
            Some(stop) => {
                (self.send)(problem_json(&self.names.borrow(), stop, true));
                1
            }
            None if self.problems.get() > 0 && !stopped => 1,
            None => 0,
        };
        (self.send)(ended(code, stopped));
        code
    }

    /// Does what one message heard between frames asks. Gives back whether to stop.
    fn heard(&self, hosted: &mut Hosted, message: &str, next_line: bool) -> bool {
        let mut talk = self.talk.borrow_mut();
        let flow = hosted
            .debugger(|d| talk.handle(Some(d), message, next_line))
            .unwrap_or_else(|| talk.handle(None, message, next_line));
        match flow {
            Flow::Quit => true,
            Flow::Go(how) => {
                if hosted.debugger(|d| d.go(how)) == Some(Ok(())) && how != Go::Stop {
                    talk.tell(Object::new().text("event", "continued").done());
                    talk.resumed = true;
                }
                how == Go::Stop
            }
            _ => false,
        }
    }

    /// Hears every message the editor has sent, without waiting.
    fn listen(&self, hosted: &mut Hosted) -> Heard {
        loop {
            let message = self.talk.borrow().commands.try_recv();
            match message {
                Ok(message) => {
                    if self.heard(hosted, &message, false) {
                        return Heard::Quit;
                    }
                }
                Err(TryRecvError::Empty) => return Heard::Nothing,
                Err(TryRecvError::Disconnected) => return Heard::Quit,
            }
        }
    }

    /// Puts in the new code waiting, if there is some: between frames only.
    fn apply_pending(&self, hosted: &mut Hosted) -> Result<(), Stop> {
        let Some(pending) = self.talk.borrow_mut().pending.take() else {
            return Ok(());
        };
        let Reload::In {
            report,
            breakpoints,
        } = hosted.reload_translated(&pending.names, &pending.program)?
        else {
            return Ok(());
        };
        *self.names.borrow_mut() = pending.names;
        for placed in &breakpoints {
            (self.send)(breakpoints_json(placed, None));
        }
        let entries = |list: &[crate::reload::Entry]| -> String {
            json::list(
                &list
                    .iter()
                    .map(|e| {
                        Object::new()
                            .text("name", &e.name)
                            .text("file", &e.place.file)
                            .number("line", e.place.line)
                            .text("message", &e.message)
                            .done()
                    })
                    .collect::<Vec<_>>(),
            )
        };
        (self.send)(
            with_id(Object::new().text("event", "reloaded"), pending.id.as_ref())
                .text("message", &report.summary())
                .raw("changed", &entries(&report.changed))
                .raw("kept", &entries(&report.kept))
                .raw("reset", &entries(&report.reset))
                .raw("dropped", &entries(&report.dropped))
                .done(),
        );
        Ok(())
    }

    /// Runs the program until it ends or is stopped, hearing the editor between frames.
    fn run(&self, mut hosted: Hosted, clock: Clock) -> u8 {
        (self.send)(Object::new().text("event", "started").done());
        if let Err(stop) = hosted.start() {
            return self.finish(Some(stop), hosted.stop_wanted());
        }
        let gap = Duration::from_secs_f64(1.0 / FRAMES_A_SECOND);
        let mut last = Instant::now();
        let mut count = 0u64;
        let mut told = false;
        loop {
            if matches!(self.listen(&mut hosted), Heard::Quit) || hosted.stop_wanted() {
                return self.finish(None, true);
            }
            if hosted.is_paused() {
                if !told {
                    told = true;
                    if let Some(Some(info)) = hosted.debugger(|d| d.pause_info().cloned()) {
                        (self.send)(paused_json(&info));
                    }
                }
                let message = self.talk.borrow().commands.recv();
                match message {
                    Ok(message) if !self.heard(&mut hosted, &message, false) => continue,
                    _ => return self.finish(None, true),
                }
            }
            told = false;
            // New code goes in here, between two frames.
            if let Err(stop) = self.apply_pending(&mut hosted) {
                return self.finish(Some(stop), false);
            }
            match hosted.status() {
                Ok(Status::Busy) => {}
                Ok(Status::Done | Status::Quit) => return self.finish(None, hosted.stop_wanted()),
                Err(stop) => return self.finish(Some(stop), false),
            }
            if clock.frames.is_some_and(|most| count >= most) {
                return self.finish(None, false);
            }
            if std::mem::take(&mut self.talk.borrow_mut().resumed) {
                last = Instant::now();
            }
            let delta = match clock.step {
                Some(step) => step,
                None => {
                    // Wait for the next frame, hearing the editor meanwhile.
                    let next = last + gap;
                    loop {
                        let now = Instant::now();
                        if now >= next || hosted.is_paused() {
                            break;
                        }
                        let message = self.talk.borrow().commands.recv_timeout(next - now);
                        match message {
                            Ok(message) => {
                                if self.heard(&mut hosted, &message, true) {
                                    return self.finish(None, true);
                                }
                            }
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => return self.finish(None, true),
                        }
                    }
                    if hosted.is_paused() {
                        continue;
                    }
                    if std::mem::take(&mut self.talk.borrow_mut().resumed) {
                        last = Instant::now() - gap;
                    }
                    let now = Instant::now();
                    let delta = now.duration_since(last).as_secs_f64();
                    last = now;
                    delta
                }
            };
            if let Err(stop) = hosted.frame(delta) {
                let stopped = hosted.stop_wanted();
                return self.finish(Some(stop), stopped);
            }
            count += 1;
        }
    }
}

/// `"id"` echoed back, when the editor gave one.
fn with_id(o: Object, id: Option<&Json>) -> Object {
    match id {
        Some(id) => o.raw("id", &write_json(id)),
        None => o,
    }
}

/// Where a file's breakpoints went, as the `breakpoints` event.
fn breakpoints_json(placed: &Breakpoints, id: Option<&Json>) -> String {
    let lines: Vec<String> = placed
        .lines
        .iter()
        .map(|(line, at)| {
            Object::new()
                .number("line", line)
                .raw("at", &at.map_or("null".to_string(), |a| a.to_string()))
                .done()
        })
        .collect();
    with_id(Object::new().text("event", "breakpoints"), id)
        .text("file", &placed.file)
        .maybe_text("casFile", placed.cas_file.as_ref().map(|(_, n)| n.as_str()))
        .raw("lines", &json::list(&lines))
        .done()
}

/// The `paused` event.
fn paused_json(info: &Pause) -> String {
    let frames: Vec<String> = info
        .frames
        .iter()
        .enumerate()
        .map(|(i, f)| {
            Object::new()
                .number("id", i)
                .text("name", &f.name)
                .text("kind", f.kind)
                .maybe_text("module", f.module.as_deref())
                .text("file", &f.file_name)
                .number("line", f.line)
                .done()
        })
        .collect();
    let mut o = Object::new()
        .text("event", "paused")
        .text("reason", info.reason.word());
    match info.frames.first() {
        Some(f) => o = o.text("file", &f.file_name).number("line", f.line),
        None => o = o.raw("file", "null").raw("line", "null"),
    }
    if let Some(message) = &info.message {
        o = o.text("message", message);
    }
    o.raw("frames", &json::list(&frames)).done()
}

/// Values shown, as a JSON list.
fn shown_list(values: &[Shown]) -> String {
    let items: Vec<String> = values
        .iter()
        .map(|v| {
            let mut o = Object::new()
                .text("name", &v.name)
                .text("type", &v.ty)
                .text("value", &v.text);
            if let Some(r) = v.reference {
                o = o.number("ref", r);
            }
            if let Some(c) = v.count {
                o = o.number("count", c);
            }
            o.done()
        })
        .collect();
    json::list(&items)
}

/// A JSON value written back as JSON (for an `id`, echoed as it came).
fn write_json(value: &Json) -> String {
    match value {
        Json::Null => "null".to_string(),
        Json::Bool(b) => b.to_string(),
        Json::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", *n as i64),
        Json::Number(n) => n.to_string(),
        Json::Text(t) => json::text(t),
        Json::List(items) => json::list(&items.iter().map(write_json).collect::<Vec<_>>()),
        Json::Object(fields) => format!(
            "{{{}}}",
            fields
                .iter()
                .map(|(k, v)| format!("{}: {}", json::text(k), write_json(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// A warning as JSON for the editor (0.36): `{"event": "warning", "file", "line", "message"}`,
/// the message without its `Warning: `, since the event says so.
fn warning_json(names: &[String], stop: &Stop) -> String {
    let Stop::Problem {
        file,
        line,
        message,
    } = stop
    else {
        return problem_json(names, stop, false);
    };
    Object::new()
        .text("event", "warning")
        .text("file", &names[(*file).min(names.len() - 1)])
        .raw("line", &line.map_or("null".to_string(), |l| l.to_string()))
        .text(
            "message",
            message.strip_prefix(crate::run::WARNING).unwrap_or(message),
        )
        .done()
}

/// A problem as JSON for the editor. `stopped` says whether it stopped the whole program (with
/// `strict;`, say), rather than only the piece of code it happened in.
fn problem_json(names: &[String], stop: &Stop, stopped: bool) -> String {
    match stop {
        Stop::Problem {
            file,
            line,
            message,
        } => Object::new()
            .text("event", "problem")
            .text("file", &names[(*file).min(names.len() - 1)])
            .raw("line", &line.map_or("null".to_string(), |l| l.to_string()))
            .text("message", message)
            .boolean("stopped", stopped)
            .done(),
        Stop::Mistakes(mistakes) => {
            let list = with_hints_as_json(names, mistakes, &[]).replace('\n', "");
            Object::new()
                .text("event", "mistakes")
                .raw("mistakes", &list)
                .done()
        }
    }
}
