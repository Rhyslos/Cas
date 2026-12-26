//! The Luau writer turns a checked program into Luau.
//!
//! Each statement goes on the same line number it had in the Cas file, so when Luau stops
//! with a problem, the line it names is the Cas line.
//!
//! The written program has this shape, so a method can be called above the line it's written
//! on, and can use variables made anywhere at the top of the file:
//!
//! ```text
//! local V = ...; local v_lives, v_greet; local P = {}; P[#P + 1] = function()
//!   …the top of the file, up to the first method…
//! end; v_greet = function(v_who)
//!   …the method…
//! end; P[#P + 1] = function()
//!   …the top of the file again…
//! end; for _, p in P do p() end
//! ```
//!
//! States are made the same way as methods, between the pieces (`end; v_Mood = V.state(…);
//! P[#P + 1] = function()`), so every line can use them, wherever they're written. Each option
//! is a table of its own, found by its path: `v_GameState["ActiveGame.Combat"]`.
//!
//! Modules are made the same way too, each a table in `C` (`C.Dog`) holding its methods, with
//! the code that gives a new one its fields. Once every module is made, `V.ready(C)` joins each
//! to the module it's built on, then static fields get their starting values and the single
//! modules are made, before the pieces run.
//!
//! Every name from the Cas program gets `v_` in front, so none can clash with Luau's own
//! words or the runtime's `V`. `statements.rs` writes statements; `values.rs` writes values;
//! `modules.rs` writes modules and what's done with them; `data.rs` writes data blocks and
//! `attach`; `time.rs` writes what reacts over time.
//!
//! The pieces of top-level code run inside `V.begin(…)`, as the game's first task, so the top
//! of the file can wait: `end; V.ready(C); V.begin(function() for _, p in P do p() end end)`.
//!
//! Data blocks' shapes are made at the very start (`local D = {}; D.Move = V.shape(…);`), and
//! each `attach` between the pieces, like a state, into `A`.

mod arrays;
mod choose;
mod data;
mod maths;
mod modules;
pub mod notes;
mod problems;
mod statements;
mod time;
mod values;

use std::collections::HashSet;
use std::fmt::Write as _;

use crate::ast::{Program, Statement};

/// The helpers a translated program needs, as Luau. Run it first, giving it a function that
/// shows text; it gives back the helpers, which the program takes as its one value.
///
/// It's kept in fourteen files, joined into one by `build.rs` before Cas is built (which also
/// turns it into Luau's bytecode for `cas run`, 0.32): `runtime.luau` (nothing, numbers, text, states
/// and modules), `letters.luau` (capitals, small letters and alphabetical order), `arrays.luau`
/// (arrays and grids), `maths.luau` (vectors, rotations, colours, `Maths` and `Random`),
/// `data.luau` (data blocks), `kinds.luau` (showing, comparing and checking values of any type),
/// `work.luau` (waiting code, where work belongs, `destroy self;`, problems and `quit;`), `events.luau` (events
/// and links), `react.luau` (`update`, `enter`, `exit` and state changes), `time.luau` (timers,
/// cooldowns, tweens and the frame loop), `problems.luau` (`try` and tests), `saves.luau`
/// (`Save`), `json.luau` (`Json`, 0.36), and `host.luau` (what a host uses: `V.attach` puts a module on one of its things,
/// and `V.hosted` fills in its library's methods). The debugger's side ([`DEBUG_RUNTIME`]) and
/// reloading's ([`RELOAD_RUNTIME`]) are kept apart, loaded only when wanted, so a plain run
/// loads nothing of theirs. It's given three values: a function that shows text, the store `Save` keeps saves
/// in, and a function told of each problem shown while the game carries on; an engine may give
/// a fourth, `chance`, its own random numbers (`float()` and `seed(n)`), so a game plays the
/// same every run.
///
/// The program runs its top-level code when called (until that code first waits). After
/// that, each frame of the game is `V.frame(delta)`, with `delta` the seconds since the last
/// one, and `V.status()` says whether anything is left to happen: `"busy"`, `"done"`, `"quit"`
/// after `quit;`, or `"stuck"` with a message. `cas run` does this; an engine calls `V.frame` once a frame.
pub const RUNTIME: &str = include_str!(concat!(env!("OUT_DIR"), "/runtime.luau"));

/// The debugger's side of the runtime (`cas run --debug`), loaded only by the debugger, after
/// [`RUNTIME`]: it's given the helpers and the inside table [`RUNTIME`] gives back second, so a
/// plain run never loads it.
pub const DEBUG_RUNTIME: &str = include_str!("debug.luau");

/// Reloading's side of the runtime (`cas run --reload` and `--debug`): new code put into a
/// program while it runs. Loaded like [`DEBUG_RUNTIME`], only for an editor's session.
pub const RELOAD_RUNTIME: &str = include_str!("reload.luau");

/// Luau keeps the values it's working on in at most 255 places (registers) for each function,
/// and every value inside another, and every block inside another, takes some. So every this
/// many values deep, and every [`ROOM_BLOCKS`] blocks deep, the writer starts a function of
/// its own, with room of its own: `(function() return … end)()`. A sum or joined text longer
/// than [`ROOM_LINKS`] signs is written a step at a time, keeping its value so far in one local.
const ROOM_VALUES: usize = 24;
const ROOM_BLOCKS: usize = 16;
const ROOM_LINKS: usize = 12;
/// Past this many values, `print` is handed them in a list.
const MOST_HANDED: usize = 50;

/// Luau lets a function see at most 200 variables from outside it. Past this many names at
/// the top of a file, they're kept in a table instead (`T.v_lives`), which has no limit.
const MOST_TOP_LOCALS: usize = 150;

/// See [`write_checks_as_calls`].
static CHECKS_AS_CALLS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// For tests only: from now on, write every check as a call to the runtime, as Cas did
/// before 0.30 (`V.n(x, "…")`, `V.whole(a + b)`, `V.remainder(a, 7, "…")`), rather than
/// asking in the program's own code (decision 197); and, since 0.32, every loop through an array
/// or grid through `V.each` or `V.grid_each`, and every `has(value: …)` and `remove(value: …)`
/// the general way. A program must do exactly the same either
/// way: `tests/speed.rs` runs random programs both ways and compares. It's one switch for the
/// whole process (translating may happen on a thread of its own), so a test using it keeps
/// other translations from running meanwhile.
#[doc(hidden)]
pub fn write_checks_as_calls(on: bool) {
    CHECKS_AS_CALLS.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// Whether checks are written as calls (see [`write_checks_as_calls`]).
pub(crate) fn checks_as_calls() -> bool {
    CHECKS_AS_CALLS.load(std::sync::atomic::Ordering::Relaxed)
}

/// See [`native_everywhere`].
static NATIVE_EVERYWHERE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// For tests only: from now on, write no `@native` marks, and make every piece of a program
/// native code as it loads, loading each afresh on a reload, as Cas did before 0.33 (decision
/// 200), rather than only the code that runs often, and only what changed. A program must do
/// exactly the same either way: `tests/speed.rs` runs programs both ways and compares. It's one
/// switch for the whole process, read as a program is translated and as it's loaded, so a test
/// using it keeps other programs from being translated or loaded meanwhile.
#[doc(hidden)]
pub fn native_everywhere(on: bool) {
    NATIVE_EVERYWHERE.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// Whether every piece of a program is made native code (see [`native_everywhere`]).
pub(crate) fn native_everywhere_on() -> bool {
    NATIVE_EVERYWHERE.load(std::sync::atomic::Ordering::Relaxed)
}

/// What marks a Luau function as one to make native code (`@native function(…)`): the pieces
/// of a program that run often (methods, `update`, `enter` and `exit`, timers' blocks, blocks
/// made on the spot, and pieces of the top of the file with a loop). When a chunk has any,
/// Luau makes only those native code (a chunk with none is given an empty one as it loads, so
/// the same holds), and setting up (the top of the file, `init`, modules' tables) costs no
/// time making native code that would run once (0.33, decision 200).
pub const NATIVE_MARK: &str = "@native function(";

/// The program as Luau. It takes the runtime's helpers as its value (`...`). Tests are left
/// out, as `cas run` wants.
pub fn write(program: &Program) -> String {
    write_with(program, false)
}

/// The program as Luau, with its tests kept for `cas test` when `tests` is set: each is
/// given to the runtime's `V.test`, which keeps it to run later.
pub fn write_with(program: &Program, tests: bool) -> String {
    write_one(program, tests, None, None)
}

/// How a program is written for an editor's session (`cas run --debug` or `--reload`). Its
/// top of the file's names are kept in a table the runtime keeps (`V.top_table()`), so new code
/// put in while it runs sees the same values.
#[derive(Clone, Debug, Default)]
pub struct Editing {
    /// With the debugger's marks. Its notes number their pieces of code on from these (the
    /// pieces written before, when reloading), so code still running from before keeps its
    /// names on the call stack.
    pub debug: Option<Vec<notes::Piece>>,
    /// New code for a program that's running (see `reload.luau`): only its definitions are
    /// made again, and of the top of the file, only the variables the runtime is told are new
    /// (`R`) get their starting values; nothing else there runs again.
    pub reload: bool,
}

/// The program as Luau for an editor's session, with what the debugger needs to know about it
/// when debugging (see [`notes`]).
pub fn write_for_editor(
    program: &Program,
    editing: &Editing,
) -> (String, Option<notes::DebugNotes>) {
    let notes = editing.debug.clone().map(|pieces| {
        Notes::new(std::cell::RefCell::new(notes::DebugNotes {
            pieces,
            ..Default::default()
        }))
    });
    let luau = write_one(program, false, notes.clone(), Some(editing));
    let notes = notes.map(|notes| {
        let mut notes = notes.take();
        notes.tops = tops_of(program);
        notes
    });
    (luau, notes)
}

type Notes = std::rc::Rc<std::cell::RefCell<notes::DebugNotes>>;

/// Whether any of the program's statements, however deep, is `destroy self;`.
/// `self` is only used in a module's own code, so only modules are looked in.
fn ends_self(all: &[&Statement]) -> bool {
    let mut found = false;
    let mut look = |statements: &[Statement]| {
        crate::walk::each_statement(statements, &mut |s| {
            found |= crate::checker::destroys_self(s);
        });
    };
    for s in all {
        if let Statement::Module(d) = s {
            for m in &d.methods {
                look(&m.body.statements);
            }
            for r in &d.reactions {
                look(&r.body.statements);
            }
            if let Some((_, body)) = &d.init {
                look(&body.statements);
            }
        }
    }
    found
}

fn write_one(
    program: &Program,
    tests: bool,
    notes: Option<Notes>,
    editing: Option<&Editing>,
) -> String {
    let all: Vec<&Statement> = program.statements.iter().collect();
    let top = top_names(&all);
    let modules = modules_of(&all);
    // An editor's session reads and keeps the top of the file's names in their table.
    let in_table = top.len() > MOST_TOP_LOCALS || editing.is_some();
    let mut writer = Writer::new(&top, in_table, tests, 0, &all);
    let debugging = notes.is_some();
    let reload = editing.is_some_and(|e| e.reload);
    writer.reload = reload;
    writer.debugging(notes);
    // Tests always run as strict: a problem fails the test either way.
    let strict = program.strict || tests;
    writer.guard = !strict;
    writer.ends_self = ends_self(&all);
    let mut start = String::from("local V = ...;");
    if strict {
        start.push_str(" V.strict = true;");
    }
    if !modules.is_empty() {
        start.push_str(" local C = {};");
    }
    if all.iter().any(|s| matches!(s, Statement::Attach(_))) {
        start.push_str(" local A = {};");
    }
    if editing.is_some() {
        start.push_str(" local T = V.top_table();");
        if reload {
            start.push_str(" local R = V.fresh or {};");
        }
        if debugging {
            start.push_str(" V.debug_top(T); local _L, _K = V.debug_marks(0);");
        }
    } else if writer.in_table {
        start.push_str(" local T = {};");
    } else if !top.is_empty() {
        let names: Vec<String> = top.iter().map(|n| format!("v_{n}")).collect();
        let _ = write!(start, " local {};", names.join(", "));
    }
    // After the top names, which what `Save` needs to know about a shape can name.
    let shapes = writer.shapes(&all);
    if !shapes.is_empty() {
        let _ = write!(start, " local D = {{}}; {shapes}");
    }
    start.push_str(" local P = {}; P[#P + 1] = function()");
    writer.put(1, &start);
    writer.definitions_and_pieces(&all);
    let mut last = String::from("end;");
    if !modules.is_empty() {
        last.push_str(" V.ready(C);");
    }
    last.push_str(&ready_locks(&mut writer, &all, &modules, false));
    if reload {
        last.push_str(" V.reload_migrate();");
    }
    last.push_str(" V.begin(function()");
    last.push_str(&start_statics(reload, &modules));
    for d in modules.iter().filter(|d| d.one_of_a_kind) {
        // Kept for a host too, which reaches a single module by its name (`V.host_single`).
        let made = format!(
            "{} = V.made_single({m}, V.new({m}));",
            writer.name(&d.name),
            m = module_ref(&d.name)
        );
        let _ = write!(last, " {}", fresh_only(reload, &d.name, &made));
    }
    last.push_str(" for _, p in P do p() end end)");
    writer.put(program.end_line, &last);
    writer.finished()
}

/// A program joined from several files, as Luau in pieces, each run in turn with the
/// runtime's helpers and the table the pieces share (`S`): first a start that makes that
/// table and every data block's shape, then one piece for each file, in the order the files
/// run (`order`, the files a file imports before it), then an end that runs the top of every
/// file. Each file's piece keeps that file's line numbers, so a problem names the right line.
/// Every name made at the top of a file is kept in the shared `T`, so an exported variable is
/// one value every file sees. `end_lines` holds each file's `end` line, by its number; tests
/// are kept only for file `tests`, when given.
pub fn write_files(
    program: &Program,
    end_lines: &[usize],
    order: &[usize],
    tests: Option<usize>,
    renamed: &[(String, String)],
) -> Vec<String> {
    write_files_with(program, end_lines, order, tests, renamed, None, None)
}

/// [`write_files`] for an editor's session (see [`Editing`]), with what the debugger needs to
/// know about it when debugging.
pub fn write_files_for_editor(
    program: &Program,
    end_lines: &[usize],
    order: &[usize],
    renamed: &[(String, String)],
    editing: &Editing,
) -> (Vec<String>, Option<notes::DebugNotes>) {
    let notes = editing.debug.clone().map(|pieces| {
        Notes::new(std::cell::RefCell::new(notes::DebugNotes {
            pieces,
            ..Default::default()
        }))
    });
    let chunks = write_files_with(
        program,
        end_lines,
        order,
        None,
        renamed,
        notes.clone(),
        Some(editing),
    );
    let notes = notes.map(|notes| {
        let mut notes = notes.take();
        notes.tops = tops_of(program);
        notes
    });
    (chunks, notes)
}

fn write_files_with(
    program: &Program,
    end_lines: &[usize],
    order: &[usize],
    tests: Option<usize>,
    renamed: &[(String, String)],
    notes: Option<Notes>,
    editing: Option<&Editing>,
) -> Vec<String> {
    let debugging = notes.is_some();
    let reload = editing.is_some_and(|e| e.reload);
    // The runtime keeps the top of the file's names for an editor's session.
    let kept = if editing.is_some() {
        "V.top_table()"
    } else {
        "{}"
    };
    let fresh = if reload {
        " local R = V.fresh or {};"
    } else {
        ""
    };
    let all: Vec<&Statement> = program.statements.iter().collect();
    let top = top_names(&all);
    let modules = modules_of(&all);
    let renamed = std::rc::Rc::new(renamed.to_vec());
    let host_fields: std::rc::Rc<Vec<String>> =
        std::rc::Rc::new(program.host_fields.iter().map(|(n, _)| n.clone()).collect());
    let mut chunks = Vec::new();
    let mut start = Writer::new(&top, true, false, 0, &all);
    start.renamed = renamed.clone();
    let shapes = start.shapes(&all);
    // The runtime shows inside names as written, in messages a `try` catches.
    let shown: Vec<String> = renamed
        .iter()
        .map(|(inside, written)| format!("{{{}, {}}}", luau_text(inside), luau_text(written)))
        .collect();
    let strict = program.strict || tests.is_some();
    chunks.push(format!(
        "local V = ...; local S = {{ C = {{}}, D = {{}}, A = {{}}, T = {kept}, P = {{}} }}; \
         local D, T = S.D, S.T; V.renamed = {{{}}};{}{} {shapes} return S\n",
        shown.join(", "),
        if strict { " V.strict = true;" } else { "" },
        if debugging { " V.debug_top(T);" } else { "" }
    ));
    // A file's modules filled in from one that takes types (`Pool(Bullet)`) each come in a
    // piece of their own, after the file's, as `pieces_of` lists them: they share the lines of
    // the module they're filled in from, so a problem in one names its real line.
    let mut seen: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for &file in order {
        let time = seen.entry(file).or_insert(0);
        let nth = *time;
        *time += 1;
        let mine: Vec<&Statement> = if nth == 0 {
            all.iter()
                .copied()
                .filter(|s| s.pos().file == file && !is_filled(s))
                .collect()
        } else {
            all.iter()
                .copied()
                .filter(|s| s.pos().file == file && is_filled(s))
                .skip(nth - 1)
                .take(1)
                .collect()
        };
        let mut writer = Writer::new(&top, true, tests == Some(file), file, &all);
        writer.renamed = renamed.clone();
        writer.host_fields = host_fields.clone();
        writer.guard = !strict;
        writer.ends_self = ends_self(&all);
        writer.reload = reload;
        writer.debugging(notes.clone());
        let marks = if debugging {
            format!(" local _L, _K = V.debug_marks({file});")
        } else {
            String::new()
        };
        writer.put(
            1,
            &format!(
                "local V, S = ...; local C, D, A, T = S.C, S.D, S.A, S.T;{fresh}{marks} local P = \
                 {{}}; table.insert(S.P, P); P[#P + 1] = function()"
            ),
        );
        writer.definitions_and_pieces(&mine);
        writer.put(end_lines[file], "end;");
        chunks.push(writer.finished());
    }
    let mut finish = Writer::new(&top, true, false, 0, &all);
    let mut last = format!("local V, S = ...; local C, T = S.C, S.T;{fresh} V.ready(C);");
    last.push_str(&ready_locks(&mut finish, &all, &modules, true));
    if reload {
        last.push_str(" V.reload_migrate();");
    }
    last.push_str(" V.begin(function()");
    last.push_str(&start_statics(reload, &modules));
    for d in modules.iter().filter(|d| d.one_of_a_kind) {
        // Kept for a host too, which reaches a single module by its name (`V.host_single`).
        let made = format!(
            "{} = V.made_single({m}, V.new({m}));",
            finish.name(&d.name),
            m = module_ref(&d.name)
        );
        let _ = write!(last, " {}", fresh_only(reload, &d.name, &made));
    }
    // Each file's top of the file is a piece of its own: a problem in one doesn't stop the next.
    last.push_str(" for _, P in S.P do V.top(function() for _, p in P do p() end end) end end)\n");
    chunks.push(last);
    chunks
}

/// Whether a statement is a module filled in from one that takes types (`Pool(Bullet)`).
fn is_filled(s: &Statement) -> bool {
    matches!(s, Statement::Module(d) if d.filled.is_some())
}

/// The pieces a program of several files is written in, as [`write_files`] takes them: each
/// file in `order`, followed by its number again for each module filled in from one that takes
/// types written in it, which get a piece each.
pub fn pieces_of(program: &Program, order: &[usize]) -> Vec<usize> {
    let mut pieces = Vec::new();
    for &file in order {
        pieces.push(file);
        let filled = program
            .statements
            .iter()
            .filter(|s| s.pos().file == file && is_filled(s))
            .count();
        pieces.extend(std::iter::repeat_n(file, filled));
    }
    pieces
}

/// Every module's static fields given their starting values, in the order the modules are
/// written, as the program starts: before the single modules are made, so their starting values
/// can use them. When reloading, the runtime gives only new ones theirs (`V.reload_migrate`).
fn start_statics(reload: bool, modules: &[&crate::ast::ModuleDef]) -> String {
    if reload {
        return String::new();
    }
    let mut out = String::new();
    for d in modules {
        let has_static = d
            .has
            .as_ref()
            .is_some_and(|h| h.fields.iter().any(|f| f.is_static));
        if has_static {
            let _ = write!(out, " {}.__start_static();", module_ref(&d.name));
        }
    }
    out
}

/// Gives every `lock` that's ready ([`crate::ast::ready_locks`]) its value as the program
/// starts, before static fields and single modules, whose starting values can use them, each
/// after the locks it uses. Each is given it on its own line again, which changes nothing.
fn ready_locks(
    writer: &mut Writer,
    all: &[&Statement],
    modules: &[&crate::ast::ModuleDef],
    several: bool,
) -> String {
    let has_static = |d: &crate::ast::ModuleDef| {
        let fields = d.has.iter().flat_map(|h| &h.fields);
        fields.into_iter().any(|f| f.is_static)
    };
    let mut out = String::new();
    if !modules.iter().any(|d| d.one_of_a_kind || has_static(d)) {
        return out;
    }
    for d in crate::ast::ready_locks(all.iter().copied()) {
        let mut text = writer.declare(d);
        if !crate::ast::is_plain(&d.value) {
            // Worked out from other locks, so it could meet a problem (dividing by 0): shown on
            // the lock's own line.
            let piece = if several {
                format!("program{}", d.pos.file)
            } else {
                "program".to_string()
            };
            text = format!(
                "V.ready_lock(\"{piece}:{}\", function() {text} end);",
                d.pos.line
            );
        }
        let _ = write!(out, " {}", fresh_only(writer.reload, &d.name, &text));
    }
    out
}

/// When reloading, `text` runs only for a name that's new (or given its starting value again),
/// as the runtime's `R` says.
fn fresh_only(reload: bool, name: &str, text: &str) -> String {
    if reload {
        format!("if R.v_{name} then {text} end;")
    } else {
        text.to_string()
    }
}

/// The names made at the top of the program: variables, methods, states and single
/// modules.
fn top_names(all: &[&Statement]) -> Vec<String> {
    all.iter()
        .filter_map(|s| match s {
            Statement::Declare(d) => Some(d.name.clone()),
            Statement::Method(m) => Some(m.name.clone()),
            Statement::State(d) => Some(d.name.clone()),
            Statement::Module(d) if d.one_of_a_kind => Some(d.name.clone()),
            _ => None,
        })
        .collect()
}

fn modules_of<'p>(all: &[&'p Statement]) -> Vec<&'p crate::ast::ModuleDef> {
    all.iter()
        .filter_map(|s| match s {
            Statement::Module(d) => Some(d),
            _ => None,
        })
        .collect()
}

struct Writer {
    lines: Vec<String>,
    /// Names made at the top of the file.
    top: HashSet<String>,
    /// Whether top names are kept in the table `T`.
    in_table: bool,
    /// How many hidden names have been made, so each is new.
    hidden: usize,
    /// How deep in blocks and methods the writer is: 0 at the top of the file.
    depth: usize,
    /// The local holding a module already worked out, for `pet.hp +: 1;`.
    held: Option<String>,
    /// The line the statement being written starts on, so a block made on the spot inside it
    /// can put each of its own statements on its own line.
    line: usize,
    /// Whether the function being written sends events, so it noted where its own start
    /// (`_m`) and has them heard before each `return`.
    marked: bool,
    /// Whether the code being written is a module's, where `self` is that module.
    in_module: bool,
    /// Whether the code being written is inside a function (a method, `update`, a timer's
    /// block…) rather than at the top of the file.
    in_function: bool,
    /// Whether the code being written is inside a `try` block's function.
    in_try: bool,
    /// How many loops the code being written is inside, since the nearest `try`.
    try_loops: usize,
    /// Inside a counting loop (and no loop inside it): the hidden name carrying the counter
    /// from one round to the next, and the counter's own name. Each round has its own copy of
    /// the counter, so `skip` hands the round's copy on before going to the next round.
    count_round: Option<(String, String)>,
    /// A value already worked out into a hidden local, and that local's name: writing that
    /// value gives the name. A long sum is written one step at a time this way (see
    /// `values.rs`).
    preset: Option<(*const crate::ast::Expr, String)>,
    /// A sum of whole numbers about to be set straight into a variable or field, written
    /// without `V.whole`: the statement checks that it fits in an int itself (see
    /// [`Writer::set_to`]). Taken once it's written.
    bare_whole: Option<*const crate::ast::Expr>,
    /// How many values the value being written is inside, so a deep one can be given room of
    /// its own (see `values.rs`).
    value_depth: usize,
    /// How many blocks the code being written is inside, in this function, so deep ones can
    /// be given room of their own (see `statements.rs`).
    block_depth: usize,
    /// Whether tests are written, for `cas test`; `cas run` leaves them out.
    tests: bool,
    /// The number of the file being written, in a program made of several.
    file: usize,
    /// In a program made of several files: inside names, with the names as written.
    renamed: std::rc::Rc<Vec<(String, String)>>,
    /// Set just before writing an array kept in a data block that's only read (`bag.items[0]`,
    /// `bag.items.count()`), so it isn't copied first.
    no_copy: bool,
    /// Whether each method that can't wait is guarded (`V.guard`), so a problem inside it
    /// stops only that method and the game carries on: a program without `strict;`.
    guard: bool,
    /// Whether the program writes `destroy self;` anywhere: then each module's own methods
    /// that can't wait note whose code is running (`V.guard_own`, `V.own`), so `destroy
    /// self;` can end the module's own code running, out to the code that called into it.
    ends_self: bool,
    /// The fields a host gives every module (section 18), for the messages when one is
    /// `nothing`.
    host_fields: std::rc::Rc<Vec<String>>,
    /// Only when debugging: what the debugger is told (see [`notes`]).
    notes: Option<Notes>,
    /// What the next function body is, for the debugger: its kind and its name.
    naming: Option<(&'static str, String)>,
    /// The variable or field the `Json.read` about to be written goes into, as written, for
    /// its warning's fix (`is copy != nothing?`).
    reading_into: Option<String>,
    /// The piece of code being written, as the call stack names it.
    piece: String,
    /// The number of this file's top of the file, as a piece of code.
    top_piece: usize,
    /// The module being written, if any.
    module_name: Option<String>,
    /// Writing new code for a program that's running (see [`Editing::reload`]).
    reload: bool,
    /// Every ability, with the abilities it builds on (`ability Burnable can Hittable`).
    abilities: std::rc::Rc<std::collections::HashMap<String, Vec<String>>>,
    /// Whether functions that run often are marked to be made native code (`@native`): not
    /// when debugging, nor with [`native_everywhere`].
    marks_native: bool,
    /// Whether the code being written runs often: a method, `update`, `enter`, `exit`, a
    /// timer's or other block made on the spot, or a piece of the top of the file with a loop.
    /// The functions written inside it to give values room of their own are marked too.
    hot: bool,
    /// Where the piece of the top of the file being written starts (its line and the place
    /// on it of its `function()`), so a loop in it can mark it native.
    piece_at: Option<(usize, usize)>,
}

impl Writer {
    fn new(top: &[String], in_table: bool, tests: bool, file: usize, all: &[&Statement]) -> Writer {
        Writer {
            lines: Vec::new(),
            in_table,
            top: top.iter().cloned().collect(),
            hidden: 0,
            depth: 0,
            held: None,
            line: 1,
            marked: false,
            in_module: false,
            in_function: false,
            in_try: false,
            try_loops: 0,
            count_round: None,
            preset: None,
            bare_whole: None,
            value_depth: 0,
            block_depth: 0,
            tests,
            file,
            renamed: Default::default(),
            no_copy: false,
            guard: false,
            ends_self: false,
            host_fields: Default::default(),
            notes: None,
            naming: None,
            reading_into: None,
            piece: String::new(),
            top_piece: 0,
            module_name: None,
            reload: false,
            abilities: std::rc::Rc::new(abilities_of(all)),
            marks_native: !native_everywhere_on(),
            hot: false,
            piece_at: None,
        }
    }

    /// `@native ` before a function that runs often, when marking (see [`NATIVE_MARK`]).
    fn native(&self) -> &'static str {
        if self.marks_native {
            "@native "
        } else {
            ""
        }
    }

    /// `@native ` before a function written inside code that runs often, to give a value
    /// room of its own: it runs as often as the code around it.
    fn native_if_hot(&self) -> &'static str {
        if self.hot {
            self.native()
        } else {
            ""
        }
    }

    /// Writes the body of a function that runs often, marked native.
    fn hot_body(&mut self, head: usize, close: usize, statements: &[Statement], may_send: bool) {
        let outer = std::mem::replace(&mut self.hot, true);
        self.function_body(head, close, statements, may_send);
        self.hot = outer;
    }

    /// A loop at the top of the file: the piece of top-level code it's in may run for long,
    /// so it's marked native, as Luau itself would choose for a whole file with a loop.
    fn loop_at_top(&mut self) {
        if self.in_function || self.hot {
            return;
        }
        self.hot = true;
        if let Some((line, at)) = self.piece_at.take() {
            if self.marks_native {
                self.lines[line - 1].insert_str(at, "@native ");
            }
        }
    }

    /// Whether `name` is an ability.
    fn is_ability(&self, name: &str) -> bool {
        self.abilities.contains_key(name)
    }

    /// Turns on the debugger's marks, noting what it needs in `notes`.
    fn debugging(&mut self, notes: Option<Notes>) {
        let Some(notes) = notes else { return };
        // The debugger runs plain Luau: nothing is made native.
        self.marks_native = false;
        let piece = notes::Piece {
            file: self.file,
            kind: "top",
            label: "the top of the file".to_string(),
            name: "top of the file".to_string(),
            module: None,
            head: 1,
            close: usize::MAX,
        };
        self.top_piece = notes.borrow_mut().piece(piece);
        self.piece = "the top of the file".to_string();
        self.notes = Some(notes);
    }

    /// Notes a variable and its type for the debugger. One whose type is an ability is shown
    /// with the module it really holds, which the runtime finds.
    fn note_variable(&self, line: usize, name: &str, ty: &crate::ast::Type) {
        if let Some(notes) = &self.notes {
            let ty = match ty {
                crate::ast::Type::Module(m) if self.is_ability(m) => &crate::ast::Type::Any,
                other => other,
            };
            notes.borrow_mut().variable(self.file, line, name, ty);
        }
    }

    /// The debugger's mark before a statement on `line`, noting the line.
    fn mark(&mut self, line: usize) {
        let Some(notes) = &self.notes else { return };
        notes.borrow_mut().lines.push((self.file, line));
        self.put(line, &format!("_L({line}, _cas);"));
    }

    /// Starts a piece of Cas code for the debugger: `_K[1] += 1; local _cas = _K[1] * … + 7;`
    /// on its head line, counting the call.
    /// Gives back the piece being written before, to put back once this one ends.
    fn start_piece(&mut self, head: usize, close: usize) -> Option<String> {
        let notes = self.notes.clone()?;
        let (kind, name) = self.naming.take().unwrap_or(("block", String::new()));
        let module = self.module_name.clone();
        let label = match kind {
            "method" => match &module {
                Some(m) => format!("{m}.{name}"),
                None => name.clone(),
            },
            "update" | "enter" | "exit" | "init" => match &module {
                Some(m) => format!("{name} in {m}"),
                None => name.clone(),
            },
            "test" => format!("test {name}"),
            "after" | "every" => format!("`{kind}`'s block in {}", self.piece),
            _ => format!("a block made on the spot in {}", self.piece),
        };
        let name = if name.is_empty() {
            kind.to_string()
        } else {
            name
        };
        let id = notes.borrow_mut().piece(notes::Piece {
            file: self.file,
            kind,
            label: label.clone(),
            name,
            module,
            head,
            close,
        });
        self.put(
            head,
            &format!("_K[1] += 1; local _cas = _K[1] * {} + {id};", notes::PIECES),
        );
        Some(std::mem::replace(&mut self.piece, label))
    }

    /// Every data block's shape, made before anything else.
    fn shapes(&mut self, all: &[&Statement]) -> String {
        let shapes: Vec<String> = all
            .iter()
            .filter_map(|s| match s {
                Statement::Data(d) => Some(self.shape(d)),
                _ => None,
            })
            .collect();
        shapes.join(" ")
    }

    /// The statements of a file: methods, states, modules, `attach` and tests between the
    /// pieces of top-level code, and the rest in the pieces.
    fn definitions_and_pieces(&mut self, statements: &[&Statement]) {
        for statement in statements {
            if matches!(
                statement,
                Statement::Method(_)
                    | Statement::State(_)
                    | Statement::Module(_)
                    | Statement::Attach(_)
                    | Statement::Test(_)
            ) {
                // It ends the piece of the top of the file before it.
                self.hot = false;
                self.piece_at = None;
            }
            match statement {
                Statement::Method(m) => self.method(m),
                Statement::State(d) => self.state(d),
                Statement::Module(d) => self.module(d),
                Statement::Attach(a) => self.attach(a),
                Statement::Test(t) => self.test(t),
                // New code for a running program: the top of the file doesn't run again, but a
                // new variable gets its starting value.
                Statement::Declare(d) if self.reload => {
                    self.put(d.pos.line, &format!("if R.v_{} then", d.name));
                    self.statement(statement);
                    let last = self.lines.len().max(d.pos.line);
                    self.put(last, "end;");
                }
                _ if self.reload => {}
                other => self.statement(other),
            }
        }
    }

    fn finished(self) -> String {
        let mut out = self.lines.join("\n");
        out.push('\n');
        out
    }

    /// Adds Luau to a line, after anything already on it. Text running over several lines
    /// (a block made on the spot) goes on to the lines after.
    fn put(&mut self, line: usize, text: &str) {
        // When debugging, each piece of the top of the file starts as every piece of code does.
        let marked;
        let text = if self.notes.is_some() && text.contains(PIECE_START) {
            marked = text.replace(
                PIECE_START,
                &format!(
                    "{PIECE_START} _K[1] += 1; local _cas = _K[1] * {} + {};",
                    notes::PIECES,
                    self.top_piece
                ),
            );
            marked.as_str()
        } else {
            text
        };
        for (i, piece) in text.split('\n').enumerate() {
            let line = line + i;
            if self.lines.len() < line {
                self.lines.resize(line, String::new());
            }
            if piece.is_empty() {
                continue;
            }
            let out = &mut self.lines[line - 1];
            if !out.is_empty() {
                out.push(' ');
            }
            // A new piece of the top of the file starts cold, until a loop in it.
            if let Some(at) = piece.rfind(PIECE_START) {
                let at = out.len() + at + PIECE_START.len() - "function()".len();
                self.piece_at = Some((line, at));
                self.hot = false;
            }
            out.push_str(piece);
        }
    }

    /// A writer for a block made on the spot, sharing this one's names.
    fn inner(&self, line: usize) -> Writer {
        Writer {
            lines: Vec::new(),
            top: self.top.clone(),
            in_table: self.in_table,
            hidden: self.hidden,
            depth: self.depth + 1,
            held: None,
            line,
            marked: false,
            in_module: self.in_module,
            in_function: true,
            in_try: false,
            try_loops: 0,
            count_round: None,
            preset: None,
            bare_whole: None,
            value_depth: 0,
            block_depth: 0,
            tests: self.tests,
            file: self.file,
            renamed: self.renamed.clone(),
            no_copy: false,
            guard: self.guard,
            ends_self: self.ends_self,
            host_fields: self.host_fields.clone(),
            notes: self.notes.clone(),
            naming: None,
            reading_into: None,
            piece: self.piece.clone(),
            top_piece: self.top_piece,
            module_name: self.module_name.clone(),
            reload: self.reload,
            abilities: self.abilities.clone(),
            marks_native: self.marks_native,
            hot: self.hot,
            piece_at: None,
        }
    }

    /// A Cas name as Luau.
    fn name(&self, name: &str) -> String {
        if self.in_table && self.top.contains(name) {
            format!("T.v_{name}")
        } else {
            format!("v_{name}")
        }
    }

    /// A new hidden name, for the writer's own use: `_c1`.
    fn hidden(&mut self, start: &str) -> String {
        self.hidden += 1;
        format!("_{start}{}", self.hidden)
    }
}

/// Every ability in the program, with the abilities it builds on.
fn abilities_of(all: &[&Statement]) -> std::collections::HashMap<String, Vec<String>> {
    all.iter()
        .filter_map(|s| match s {
            Statement::Ability(a) => Some((
                a.name.clone(),
                a.can.iter().map(|(n, _)| n.clone()).collect(),
            )),
            _ => None,
        })
        .collect()
}

/// A module's table in Luau, by its name: `C.Dog`, or `C["Pool(Bullet)"]` for a module filled
/// in from one that takes types, whose name isn't a Luau name.
pub(crate) fn module_ref(name: &str) -> String {
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && name.chars().next().is_some_and(|c| !c.is_ascii_digit());
    if plain {
        format!("C.{name}")
    } else {
        format!("C[{}]", luau_text(name))
    }
}

/// How each piece of the top of the file starts.
const PIECE_START: &str = "P[#P + 1] = function()";

/// The names made at the top of each file, for the debugger: variables and single
/// modules (methods and states aren't values worth showing).
fn tops_of(program: &Program) -> Vec<notes::Top> {
    let all: Vec<&Statement> = program.statements.iter().collect();
    let abilities = abilities_of(&all);
    let mut tops = Vec::new();
    for s in &program.statements {
        let (file, inside, ty) = match s {
            // A variable whose type is an ability is shown with the module it really holds.
            Statement::Declare(d) if matches!(&d.ty, crate::ast::Type::Module(m) if abilities.contains_key(&**m)) => {
                (d.pos.file, d.name.clone(), crate::ast::Type::Any)
            }
            Statement::Declare(d) => (d.pos.file, d.name.clone(), d.ty.clone()),
            Statement::Module(d) if d.one_of_a_kind => (
                d.pos.file,
                d.name.clone(),
                crate::ast::Type::Module(d.name.as_str().into()),
            ),
            _ => continue,
        };
        tops.push(notes::Top {
            file,
            inside,
            float: ty == crate::ast::Type::Float,
            ty: ty.word(),
            module: None,
        });
    }
    // Static fields after the rest, each named with its module.
    for s in &program.statements {
        let Statement::Module(d) = s else { continue };
        for f in d.has.iter().flat_map(|h| &h.fields).filter(|f| f.is_static) {
            tops.push(notes::Top {
                file: d.pos.file,
                inside: f.name.clone(),
                float: f.ty == crate::ast::Type::Float,
                ty: f.ty.word(),
                module: Some(d.name.clone()),
            });
        }
    }
    tops
}

/// Text as a Luau string. Anything but plain printable letters is written as its bytes
/// (`\195\169` for é), which Luau reads back exactly.
fn luau_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for byte in text.bytes() {
        match byte {
            b'"' | b'\\' => {
                out.push('\\');
                out.push(byte as char);
            }
            b' '..=b'~' => out.push(byte as char),
            _ => {
                let _ = write!(out, "\\{byte:03}");
            }
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn statements_keep_their_lines() {
        let luau = crate::translate("\n\nprint(1); print(\"a\");\nend").unwrap();
        let lines: Vec<&str> = luau.lines().collect();
        assert!(lines[0].starts_with("local V = ...;"));
        assert_eq!(lines[2], "V.print(V.int_text(1)); V.print(\"a\");");
        assert_eq!(
            lines[3],
            "end; V.begin(function() for _, p in P do p() end end)"
        );
    }

    #[test]
    fn statements_on_the_first_line_follow_the_start() {
        let luau = crate::translate("print(1.5); end").unwrap();
        assert_eq!(
            luau,
            "local V = ...; local P = {}; P[#P + 1] = function() V.print(V.float_text(1.5)); \
             end; V.begin(function() for _, p in P do p() end end)\n"
        );
    }

    #[test]
    fn awkward_text_is_written_as_bytes() {
        let luau = crate::translate("print(\"é\\\"\\\\\t\");\nend").unwrap();
        assert!(luau.contains(r#""\195\169\"\\\009""#), "{luau}");
    }

    #[test]
    fn names_get_a_mark_in_front() {
        let luau = crate::translate("int end_: 1;\nprint(end_);\nend").unwrap();
        assert!(luau.contains("local v_end_;"), "{luau}");
        assert!(luau.contains("v_end_ = 1;"), "{luau}");
    }

    #[test]
    fn states_are_made_between_the_pieces() {
        let luau =
            crate::translate("state S = [A, B [C]];\nS s: S.B.C;\nprint(s in S.B);\nend").unwrap();
        let lines: Vec<&str> = luau.lines().collect();
        assert!(
            lines[0].ends_with(
                "end; v_S = V.state(\"S\", {\"A\", \"B\", \"B.C\"}); P[#P + 1] = function()"
            ),
            "{luau}"
        );
        assert_eq!(lines[1], "v_s = v_S[\"B.C\"];");
        assert_eq!(lines[2], "V.print(V.bool_text(V.inside((if v_s == nil then V.miss(\"s is nothing, so it isn't any option, and can't be inside S.B. Ask first: `is s != nothing && s in S.B?`.\") else v_s), v_S[\"B\"])));");
    }

    #[test]
    fn a_one_line_check_on_a_name_asks_about_nothing_once() {
        let luau =
            crate::translate("state S = [A, B [C]];\nS s: S.A;\nint n: s is? A: 1 | B: 2;\nend")
                .unwrap();
        let line = luau.lines().nth(2).unwrap();
        assert!(
            line.starts_with("v_n = (if (if v_s == nil then V.miss(")
                && line.contains(" else v_s) == v_S[\"A\"] then 1 else 2);"),
            "{line}"
        );
    }

    #[test]
    fn modules_are_made_between_the_pieces() {
        let source = "module Dog {\n    int hp: 3;\n    method bark() { print(hp); }\n}\n\
                      single module Game { }\nDog d: new Dog;\nend";
        let luau = crate::translate(source).unwrap();
        let lines: Vec<&str> = luau.lines().collect();
        assert!(
            lines[0].starts_with("local V = ...; local C = {}; local v_Game, v_d;"),
            "{luau}"
        );
        assert!(lines[0].ends_with(
            "end; do local M = V.module(\"Dog\", nil); C.Dog = M; M.__methods = \
             {{\"bark\", \"\", {}}};"
        ));
        assert_eq!(
            lines[1],
            "M.__fields = {{\"v_hp\", \"hp\"}}; M.__about = function() return { fields = \
             {{\"v_hp\", \"hp\", \"int\", \"\", \"int\"}} } end; M.__own = function(self, g) if g and g.v_hp then \
             self.v_hp = g.v_hp[1] else self.v_hp = 3; end;"
        );
        // The fields' function ends where the next thing in the module starts.
        assert_eq!(
            lines[2],
            "end; M.v_bark = @native function(self) V.print(V.int_text(self.v_hp)); end; \
             M.v_bark = V.guard(M.v_bark);"
        );
        assert_eq!(lines[5], "v_d = V.new(C.Dog);");
        assert_eq!(
            lines[6],
            "end; V.ready(C); V.begin(function() v_Game = V.made_single(C.Game, V.new(C.Game)); \
             for _, p in P do p() end end)"
        );
    }

    #[test]
    fn a_block_over_several_lines_keeps_its_lines() {
        let source = "method int(int n) f: (int n) {\n    int m: n + 1;\n    return m;\n};\n\
                      print(f(1));\nend";
        let luau = crate::translate(source).unwrap();
        let lines: Vec<&str> = luau.lines().collect();
        assert!(lines[0].ends_with("v_f = @native function(v_n)"), "{luau}");
        assert!(
            lines[1].starts_with("local v_m = V.whole((v_n or V.miss("),
            "{luau}"
        );
        assert_eq!(lines[2], "do return v_m end;");
        assert_eq!(lines[3], "end;");
    }

    #[test]
    fn data_shapes_come_first_and_attach_goes_between_the_pieces() {
        let source = "attach M: S {\n    A: { n: 1 };\n    B: { n: 2 };\n}\nstate S = [A, B];\n\
                      data M { float n; }\nM m: { n: 3 };\nend";
        let luau = crate::translate(source).unwrap();
        let lines: Vec<&str> = luau.lines().collect();
        assert!(
            lines[0].contains("local A = {}; local v_S, v_m; local D = {}; D.M = V.shape(\"M\", {\"n\"}, {\"n\"}, function() return {\"float\"} end);"),
            "{luau}"
        );
        assert!(lines[0].ends_with("end; do local _t1 = {};"), "{luau}");
        assert_eq!(
            lines[1],
            "local _d2 = setmetatable({v_n = 1}, D.M); _t1[\"A\"] = _d2;"
        );
        assert_eq!(lines[3], "A[\"S:M\"] = _t1; end; P[#P + 1] = function()");
        assert_eq!(lines[6], "v_m = setmetatable({v_n = 3}, D.M);");
    }

    #[test]
    fn a_value_deep_inside_is_changed_from_the_inside_out() {
        let source = "data Q { int y; }\ndata P { Q q; }\nP p: { q: { y: 1 } };\np.q.y +: 2;\nend";
        let luau = crate::translate(source).unwrap();
        let line = luau.lines().nth(3).unwrap();
        assert!(line.starts_with("do local _h1 = (v_p or V.miss("), "{line}");
        assert!(line.contains("local _h2 = (_h1.v_q or V.miss("), "{line}");
        assert!(
            line.contains(
                "v_p = V.dwith(_h1, \"v_q\", V.dwith(_h2, \"v_y\", V.whole((_h2.v_y or V.miss("
            ),
            "{line}"
        );
        assert!(line.ends_with(")) + 2))); end;"), "{line}");
    }

    #[test]
    fn many_top_names_go_in_a_table() {
        let mut source = String::new();
        for i in 0..200 {
            source.push_str(&format!("int n{i}: {i};\n"));
        }
        source.push_str("print(n199);\nend");
        let luau = crate::translate(&source).unwrap();
        assert!(luau.contains("local T = {};"), "{luau}");
        assert!(luau.contains("T.v_n199 = 199;"));
    }

    /// The runs of letters `letters.luau` changes between capitals and small letters, worked
    /// out from Rust's own tables, for every letter below U+2000 (Latin, Greek, Cyrillic and
    /// the rest of the long-settled alphabets). `CAS_BLESS=1` writes them into the file.
    fn letter_runs() -> String {
        fn runs(pairs: &[(u32, u32)]) -> Vec<(u32, u32, i64, u32)> {
            let mut out = Vec::new();
            let mut i = 0;
            while i < pairs.len() {
                let (c, m) = pairs[i];
                let delta = i64::from(m) - i64::from(c);
                let mut step = 1;
                if let Some(&(c2, m2)) = pairs.get(i + 1) {
                    if i64::from(m2) - i64::from(c2) == delta && (c2 == c + 1 || c2 == c + 2) {
                        step = c2 - c;
                    }
                }
                let (mut end, mut j) = (c, i + 1);
                while let Some(&(c2, m2)) = pairs.get(j) {
                    if i64::from(m2) - i64::from(c2) != delta || c2 != end + step {
                        break;
                    }
                    end = c2;
                    j += 1;
                }
                out.push((c, end, delta, step));
                i = j;
            }
            out
        }
        let (mut lower, mut upper) = (Vec::new(), Vec::new());
        for code in 0x80u32..0x2000 {
            let Some(c) = char::from_u32(code) else {
                continue;
            };
            let l: Vec<char> = c.to_lowercase().collect();
            if l.len() == 1 && l[0] != c {
                lower.push((code, l[0] as u32));
            }
            let u: Vec<char> = c.to_uppercase().collect();
            if u.len() == 1 && u[0] != c {
                upper.push((code, u[0] as u32));
            }
        }
        let mut text = String::new();
        for (name, pairs) in [("LOWER_RUNS", &lower), ("UPPER_RUNS", &upper)] {
            text.push_str(&format!("local {name} = {{\n"));
            for (from, to, delta, step) in runs(pairs) {
                text.push_str(&format!(
                    "\t{{ 0x{from:04X}, 0x{to:04X}, {delta}, {step} }},\n"
                ));
            }
            text.push_str("}\n");
        }
        text
    }

    #[test]
    fn letters_change_case_as_rust_says() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/luau/letters.luau");
        let file = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let (begin, end) = ("-- The runs begin.\n", "-- The runs end.\n");
        let start = file.find(begin).unwrap() + begin.len();
        let stop = file.find(end).unwrap();
        let runs = letter_runs();
        if std::env::var_os("CAS_BLESS").is_some() {
            let new = format!("{}{runs}{}", &file[..start], &file[stop..]);
            std::fs::write(path, new).unwrap();
            return;
        }
        // Every letter the file changes must change as Rust says. Rust may know a few letters
        // more (a newer Unicode gives some old letters a capital), which the file can do
        // without until it's written again.
        let _ = runs;
        let hex = |s: &str| u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap();
        let mut upper = false;
        let mut checked = 0;
        for line in file[start..stop].lines() {
            if line.contains("UPPER_RUNS") {
                upper = true;
            }
            let Some(inside) = line.trim().strip_prefix("{ ") else {
                continue;
            };
            let parts: Vec<&str> = inside.trim_end_matches(" },").split(", ").collect();
            let (from, to) = (hex(parts[0]), hex(parts[1]));
            let delta: i64 = parts[2].parse().unwrap();
            let step: usize = parts[3].parse().unwrap();
            for code in (from..=to).step_by(step) {
                let c = char::from_u32(code).unwrap();
                let want: Vec<char> = if upper {
                    c.to_uppercase().collect()
                } else {
                    c.to_lowercase().collect()
                };
                assert_eq!(want.len(), 1, "U+{code:04X}");
                assert_eq!(
                    i64::from(want[0] as u32) - i64::from(code),
                    delta,
                    "U+{code:04X}: run CAS_BLESS=1 cargo test letters"
                );
                checked += 1;
            }
        }
        assert!(checked > 1000, "only {checked} letters checked");
    }
}
