//! Programs made of several files: `import` and `export`.
//!
//! The file given to `cas run`, `cas check` or `cas test` comes first; every file it
//! imports is read in turn, by its name from the project folder (`"tools/paths"` is
//! `tools/paths.cas` there), and every file those import. Then:
//!
//! 1. each import is matched up with what the other file exports (`link.rs`), so a name that
//!    isn't there, or isn't exported, is pointed out with the file to add `export` to;
//! 2. a name that two files both use for something of their own gets an inside name in one
//!    of them (`rename.rs`), so the files can be joined;
//! 3. the files are joined into one program, in the order they run (a file's imports before
//!    it), and checked together, each mistake naming its own file;
//! 4. the Luau is written in pieces, one per file, each keeping its own file's lines
//!    ([`crate::luau::write_files`]).
//!
//! Where files come from is up to a [`Files`]: `cas` reads them from the disk
//! (`disk.rs`), and tests and engines can give them from memory.

mod disk;
#[cfg(feature = "run")]
mod host_folder;
mod link;
pub(crate) mod rename;

use std::collections::HashMap;

pub use disk::{project_folder, same_file, shown_folder, Disk, Edited};
#[cfg(feature = "run")]
pub use host_folder::{HostFolder, HostThing, HOST_FOLDER};

use crate::ast::{Program, Statement};
use crate::mistake::{Mistake, Mistakes};

/// Where a program's files come from. It's `Send` because the translator works on a thread
/// of its own (see [`translate`]).
pub trait Files: Send {
    /// The text of the file named `name` from the project folder, without `.cas`
    /// (`"tools/paths"`), and how to show its name in messages; `None` when there's no such
    /// file.
    fn read(&mut self, name: &str) -> Option<(String, String)>;

    /// How to show the project folder in messages.
    fn folder(&self) -> String;

    /// The names of the project's other files, for pointing out where a name Cas doesn't
    /// know is made. None by default.
    fn others(&mut self) -> Vec<String> {
        Vec::new()
    }

    /// Whether there's a folder named `name` from the project folder (`"libraries/cas-kit"`):
    /// how a library is found (RULEBOOK section 17). None by default, so a [`Files`] written
    /// before libraries came has none.
    fn is_folder(&mut self, name: &str) -> bool {
        let _ = name;
        false
    }
}

/// Files kept in memory, by their names from the project folder: for tests and engines.
#[derive(Default)]
pub struct InMemory {
    pub files: HashMap<String, String>,
}

impl Files for InMemory {
    fn read(&mut self, name: &str) -> Option<(String, String)> {
        self.files
            .get(name)
            .map(|text| (format!("{name}.cas"), text.clone()))
    }

    fn folder(&self) -> String {
        "the project".to_string()
    }

    fn others(&mut self) -> Vec<String> {
        let mut names: Vec<String> = self.files.keys().cloned().collect();
        names.sort();
        names
    }

    fn is_folder(&mut self, name: &str) -> bool {
        let inside = format!("{name}/");
        self.files.keys().any(|k| k.starts_with(&inside))
    }
}

/// A program, translated.
#[derive(Clone)]
pub struct Translated {
    /// The Luau to run, in order: one piece for a program of one file; for several, a start,
    /// a piece for each file (in the order they run), and an end. See
    /// [`crate::luau::write_files`].
    pub chunks: Vec<String>,
    /// The same pieces as Luau's bytecode, for a program made ready to run without its source
    /// ([`crate::host::Compiled`]), whose `chunks` are empty. Empty for every other.
    pub ready: Vec<Vec<u8>>,
    /// Whether it's made of several files, so its pieces are run as `write_files` says.
    pub several: bool,
    /// The number of the file each piece after the start is for, in order.
    pub order: Vec<usize>,
    /// The tests in the first file, in order, with their lines: what `cas test` runs.
    pub tests: Vec<(String, usize)>,
    /// Inside names given to names that would clash, with the names as written, so messages
    /// while running can show them as written.
    pub renamed: Vec<(String, String)>,
    /// Only when translated for the debugger ([`translate_for_debugging`]): what it needs to
    /// know. The Luau then has the debugger's marks in it.
    pub debug: Option<crate::luau::notes::DebugNotes>,
    /// Only when translated for an editor's session ([`translate_for_editor`]): the program's
    /// shape, which a reload compares with the new code's.
    pub shape: Option<crate::reload::Shape>,
    /// Only when translated for a host ([`translate_hosted`] and the rest): every module its
    /// library writes, by its name as written, whether the program loaded the library or not.
    /// `V.hosted` is checked against these as the program starts, so a module the library has
    /// but the program never loaded (nothing imports it) is passed over quietly.
    pub host_modules: Option<Vec<String>>,
}

/// The modules written in the host's library `name`, by their names as written: from the file
/// as loaded with the program, or read on its own when nothing loaded it. `None` when there's
/// no host, or its library can't be read (a mistake said elsewhere, when it matters).
fn host_modules(host: &Host, loaded: &link::Loaded, files: &mut dyn Files) -> Option<Vec<String>> {
    if host.library.is_empty() {
        return None;
    }
    let modules = |program: &Program| -> Vec<String> {
        program
            .statements
            .iter()
            .filter_map(|s| match s {
                crate::ast::Statement::Module(d) => Some(d.name.clone()),
                _ => None,
            })
            .collect()
    };
    if let Some(file) = loaded.files.iter().skip(1).find(|f| f.name == host.library) {
        return Some(modules(&file.program));
    }
    let (_, text) = files.read(&host.library)?;
    let mut quiet = Mistakes::default();
    let tokens = crate::lexer::lex_file(&text, 0, &mut quiet);
    Some(modules(&crate::parser::parse_file(&tokens, 0, &mut quiet)))
}

/// What came of translating a program: the files' names, for messages, then the program or
/// its mistakes.
pub struct Built {
    /// Each file's name as shown in messages, by its number; the first is the one given.
    pub names: Vec<String>,
    /// The tests written in the first file, with their lines, even when it has mistakes.
    pub tests: Vec<(String, usize)>,
    /// Hints: things that might be wrong, which don't stop the program from running (a range
    /// worked out that might be meant to count down). `cas check` shows them.
    pub hints: Vec<Mistake>,
    pub result: Result<Translated, Vec<Mistake>>,
}

/// What a host gives a program (RULEBOOK section 18): its library, and the fields it gives
/// every module it puts on its things. A game engine might give every module `entity`, an
/// `Entity` from its library `game`.
#[derive(Debug, Clone, Default)]
pub struct Host {
    /// The host's library: a file read through [`Files`] like any other (`"game"`). It's read
    /// even when no file imports it, and runs first.
    pub library: String,
    /// The fields every module gets: each one's name, and the module in the library that is
    /// its type (`("entity", "Entity")`). The host fills them in when it puts a module on one of
    /// its things; until then they're `nothing`.
    pub fields: Vec<(String, String)>,
}

/// Translates the program whose first file is `text` (shown as `shown`, named `name` from the
/// project folder), reading the files it imports from `files`. With `tests`, the first file's
/// tests are written too, for `cas test`.
///
/// It works on a thread of its own with plenty of room ([`ROOM`]), started and ended here, so
/// a long program never runs out of room on a thread with little, like a Windows program's
/// first thread (1 MB).
pub fn translate(shown: &str, name: &str, text: &str, files: &mut dyn Files, tests: bool) -> Built {
    translate_hosted(shown, name, text, files, tests, &Host::default())
}

/// The same as [`translate`], for a program run inside a host, which gives it `host`.
pub fn translate_hosted(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    tests: bool,
    host: &Host,
) -> Built {
    translate_on_a_thread(shown, name, text, files, tests, host, None, true)
}

/// Checks the program whose first file is `text` for mistakes, as [`translate`] does, finding
/// the very same mistakes and hints, without writing its Luau (0.32): `cas check`, which an
/// editor runs as its user types, needs only the mistakes. When there are none, the result's
/// [`Translated`] holds no Luau to run.
pub fn check(shown: &str, name: &str, text: &str, files: &mut dyn Files) -> Built {
    check_hosted(shown, name, text, files, &Host::default())
}

/// The same as [`check`], for a program run inside a host, which gives it `host`.
pub fn check_hosted(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    host: &Host,
) -> Built {
    translate_on_a_thread(shown, name, text, files, false, host, None, false)
}

/// The same as [`translate`], for the debugger (`cas run --debug`): the Luau has a mark before
/// each statement, and [`Translated::debug`] says what the debugger needs to know. Normal runs
/// never use this, so they have no marks to slow them down.
pub fn translate_for_debugging(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
) -> Built {
    let editing = crate::luau::Editing {
        debug: Some(Vec::new()),
        reload: false,
    };
    translate_for_editor(shown, name, text, files, &editing)
}

/// The same as [`translate`], for an editor's session (`cas run --debug` or `--reload`), as
/// `editing` says: with the debugger's marks, or as new code for a program that's running.
/// [`Translated::shape`] is filled in, for reloading.
pub fn translate_for_editor(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    editing: &crate::luau::Editing,
) -> Built {
    translate_hosted_for_editor(shown, name, text, files, &Host::default(), editing)
}

/// The same as [`translate_for_editor`], for a program run inside a host, which gives it
/// `host`: so a host can reload a program while it runs ([`crate::host::Hosted::reload`]),
/// or debug it.
pub fn translate_hosted_for_editor(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    host: &Host,
    editing: &crate::luau::Editing,
) -> Built {
    translate_on_a_thread(shown, name, text, files, false, host, Some(editing), true)
}

/// The same as [`translate_for_debugging`], for a program run inside a host, which gives it
/// `host`. It can be reloaded too.
pub fn translate_hosted_for_debugging(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    host: &Host,
) -> Built {
    let editing = crate::luau::Editing {
        debug: Some(Vec::new()),
        reload: false,
    };
    translate_hosted_for_editor(shown, name, text, files, host, &editing)
}

#[allow(clippy::too_many_arguments)]
fn translate_on_a_thread(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    tests: bool,
    host: &Host,
    editing: Option<&crate::luau::Editing>,
    write: bool,
) -> Built {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("cas translator".to_string())
            .stack_size(ROOM)
            .spawn_scoped(scope, || {
                translate_here(shown, name, text, files, tests, host, editing, write)
            })
            .map(|worker| worker.join())
    })
    .unwrap_or_else(|_| {
        // No thread could be started (very rare): translate on this one instead.
        Ok(translate_here(
            shown, name, text, files, tests, host, editing, write,
        ))
    })
    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// The room the translator's thread has: enough for the deepest program the parser accepts
/// (values nested [`crate::parser::MOST_NESTED`] deep, or [`crate::parser::MOST_JOINED`]
/// joined in one statement), with plenty to spare. It's only set aside, not used, until needed.
pub const ROOM: usize = 256 * 1024 * 1024;

#[allow(clippy::too_many_arguments)]
fn translate_here(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    tests: bool,
    host: &Host,
    editing: Option<&crate::luau::Editing>,
    write: bool,
) -> Built {
    let mut mistakes = Mistakes::default();
    let mut loaded = link::load(shown, name, text, files, &host.library, &mut mistakes);
    // The program's own file named like the library is the one thing said: whatever else
    // was found follows from it (`import … from "game"` in it imports itself).
    let mut clashing = Mistakes::default();
    let clash = link::clashes_with_host_library(&loaded, &host.library, shown, &mut clashing);
    if clash {
        mistakes = clashing;
    }
    if !host.fields.is_empty() && !clash {
        link::load_host_library(&mut loaded, &host.library, files, &mut mistakes);
    }
    let host_modules = host_modules(host, &loaded, files);
    let names: Vec<String> = loaded.files.iter().map(|f| f.shown.clone()).collect();
    let test_list = tests_in(&loaded.files[0].program);
    let tests_of_first = test_list.clone();
    if mistakes.too_deep || clash {
        // A file couldn't be read to its end, or the program's own file has the library's
        // name: checking the rest would only find knock-on mistakes.
        return Built {
            names,
            tests: tests_of_first,
            hints: Vec::new(),
            result: Err(mistakes.into_sorted()),
        };
    }
    if loaded.files.len() == 1 {
        // One file on its own: written as it always was.
        let facts = link::facts_of(&loaded.files);
        let mut file = loaded.files.into_iter().next().expect("the first file");
        let sources = vec![file.text.clone()];
        file.program.strict_allowed = name == "main";
        file.program.library_files = library_files(&[name.to_string()]);
        crate::checker::check(&mut file.program, &mut mistakes, sources.clone());
        let hints = mistakes.hints();
        if !write && mistakes.is_empty() {
            return Built {
                names,
                tests: tests_of_first,
                hints,
                result: Ok(nothing_written(test_list, Vec::new(), host_modules)),
            };
        }
        let result = if mistakes.is_empty() {
            only_written(&mut file.program);
            let filled = crate::luau::pieces_of(&file.program, &[0]);
            if filled.len() > 1 {
                // Modules filled in from one that takes types are written in pieces of their
                // own, as for a program of several files.
                let end_lines = vec![file.program.end_line];
                let (chunks, notes, shape) = match editing {
                    Some(editing) => {
                        let (chunks, notes) = crate::luau::write_files_for_editor(
                            &file.program,
                            &end_lines,
                            &filled,
                            &[],
                            editing,
                        );
                        let shape = crate::reload::Shape::of(&file.program, &sources, &names, &[]);
                        (chunks, notes, Some(shape))
                    }
                    None => {
                        let chunks = crate::luau::write_files(
                            &file.program,
                            &end_lines,
                            &filled,
                            if tests { Some(0) } else { None },
                            &[],
                        );
                        (chunks, None, None)
                    }
                };
                return Built {
                    names,
                    tests: tests_of_first,
                    hints,
                    result: Ok(Translated {
                        chunks,
                        ready: Vec::new(),
                        several: true,
                        order: filled,
                        tests: test_list,
                        renamed: Vec::new(),
                        debug: notes,
                        shape,
                        host_modules,
                    }),
                };
            }
            let (luau, notes, shape) = match editing {
                Some(editing) => {
                    let (luau, notes) = crate::luau::write_for_editor(&file.program, editing);
                    let shape = crate::reload::Shape::of(&file.program, &sources, &names, &[]);
                    (luau, notes, Some(shape))
                }
                None => (crate::luau::write_with(&file.program, tests), None, None),
            };
            Ok(Translated {
                chunks: vec![luau],
                ready: Vec::new(),
                several: false,
                order: vec![0],
                tests: test_list,
                renamed: Vec::new(),
                debug: notes,
                shape,
                host_modules,
            })
        } else {
            let mut list = mistakes.into_sorted();
            link::point_to_other_files(&mut list, &facts, &names, files);
            Err(list)
        };
        return Built {
            names,
            tests: tests_of_first,
            hints,
            result,
        };
    }
    let sources: Vec<String> = loaded.files.iter().map(|f| f.text.clone()).collect();
    let library = loaded.host_library;
    let file_names: Vec<String> = loaded.files.iter().map(|f| f.name.clone()).collect();
    let joined = link::join(loaded, &mut mistakes);
    let mut program = joined.program;
    program.strict_allowed = name == "main";
    program.library_files = library_files(&file_names);
    if let Some(library) = library {
        program.host_fields = host_fields(&program, library, host, &joined.renamed, &mut mistakes);
        program.host_library = Some(library);
    }
    crate::checker::check(&mut program, &mut mistakes, sources.clone());
    let hints = mistakes.hints();
    if !mistakes.is_empty() {
        let mut list = mistakes.into_sorted();
        link::show_as_written(&mut list, &joined.renamed);
        link::point_to_other_files(&mut list, &joined.files, &names, files);
        return Built {
            names,
            tests: tests_of_first,
            hints,
            result: Err(list),
        };
    }
    if !write {
        return Built {
            names,
            tests: tests_of_first,
            hints,
            result: Ok(nothing_written(test_list, joined.renamed, host_modules)),
        };
    }
    only_written(&mut program);
    let order = crate::luau::pieces_of(&program, &joined.order);
    let (chunks, notes, shape) = match editing {
        Some(editing) => {
            let (chunks, notes) = crate::luau::write_files_for_editor(
                &program,
                &joined.end_lines,
                &order,
                &joined.renamed,
                editing,
            );
            let shape = crate::reload::Shape::of(&program, &sources, &names, &joined.renamed);
            (chunks, notes, Some(shape))
        }
        None => {
            let chunks = crate::luau::write_files(
                &program,
                &joined.end_lines,
                &order,
                if tests { Some(0) } else { None },
                &joined.renamed,
            );
            (chunks, None, None)
        }
    };
    Built {
        names,
        tests: tests_of_first,
        hints,
        result: Ok(Translated {
            chunks,
            ready: Vec::new(),
            several: true,
            order,
            tests: test_list,
            renamed: joined.renamed,
            debug: notes,
            shape,
            host_modules,
        }),
    }
}

/// A program checked with no mistakes, for [`check`]: no Luau is written.
fn nothing_written(
    tests: Vec<(String, usize)>,
    renamed: Vec<(String, String)>,
    host_modules: Option<Vec<String>>,
) -> Translated {
    Translated {
        chunks: Vec::new(),
        ready: Vec::new(),
        several: false,
        order: Vec::new(),
        tests,
        renamed,
        debug: None,
        shape: None,
        host_modules,
    }
}

/// The host's fields, each with its type: the module of that name in the host's library
/// (file number `library`), by its inside name if it has one.
fn host_fields(
    program: &Program,
    library: usize,
    host: &Host,
    renamed: &[(String, String)],
    mistakes: &mut Mistakes,
) -> Vec<(String, crate::ast::Type)> {
    let mut fields = Vec::new();
    for (field, module) in &host.fields {
        let found = program.statements.iter().find_map(|s| match s {
            Statement::Module(d) if d.pos.file == library => {
                let written = renamed
                    .iter()
                    .find(|(inside, _)| *inside == d.name)
                    .map_or(d.name.as_str(), |(_, written)| written.as_str());
                (written == module).then(|| d.name.clone())
            }
            _ => None,
        });
        match found {
            Some(inside) => fields.push((field.clone(), crate::ast::Type::Module(inside.into()))),
            None => mistakes.add(
                crate::mistake::Pos {
                    file: library,
                    line: 1,
                    column: 1,
                },
                format!(
                    "The host's library has no module called `{module}` for the field \
                     `{field}`. This is a mistake in the host, not in your code."
                ),
            ),
        }
    }
    fields
}

/// A program checked for an editor: everything the checker worked out, even when it has
/// mistakes. See [`for_editor`].
pub struct Checked {
    /// Each file's name as shown, by its number; the first is the one given.
    pub shown: Vec<String>,
    /// Each file's name from the project folder, without `.cas`.
    pub names: Vec<String>,
    /// Each file's text.
    pub texts: Vec<String>,
    /// Each file's imports, with the number of the file each brings things in from.
    pub imports: Vec<Vec<(crate::ast::Import, Option<usize>)>>,
    /// Each file's exported names, and whether it says `export all;`.
    pub exports: Vec<(Vec<String>, bool)>,
    /// The program, joined from its files and checked: every value has its type.
    pub program: Program,
    /// Inside names given to names two files share, with the names as written.
    pub renamed: Vec<(String, String)>,
    pub mistakes: Vec<Mistake>,
    pub hints: Vec<Mistake>,
}

/// Reads and checks the program whose first file is `text`, as [`translate`] does, and hands
/// what came of it to `then`, mistakes or not: for an editor, which wants to know what every
/// name is even while the program has mistakes. Like translating, it works on a thread with
/// plenty of room.
pub fn for_editor<R: Send>(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    then: impl FnOnce(&Checked) -> R + Send,
) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("cas for an editor".to_string())
            .stack_size(ROOM)
            .spawn_scoped(scope, || then(&check_here(shown, name, text, files, None)))
            .expect("a thread for the translator")
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// The same as [`for_editor`], for a program run inside a host, which gives it `host`, as
/// [`translate_hosted`] does: the host's library is read and checked with the program, and
/// its fields (`entity`) are known, so a module using them has no false mistakes.
pub fn for_editor_hosted<R: Send>(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    host: &Host,
    then: impl FnOnce(&Checked) -> R + Send,
) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("cas for an editor".to_string())
            .stack_size(ROOM)
            .spawn_scoped(scope, || {
                then(&check_here(shown, name, text, files, Some(host)))
            })
            .expect("a thread for the translator")
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn check_here(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    host: Option<&Host>,
) -> Checked {
    let mut mistakes = Mistakes::default();
    let library = host.map_or("", |h| h.library.as_str());
    let mut loaded = link::load(shown, name, text, files, library, &mut mistakes);
    let mut clashing = Mistakes::default();
    let clash = host.is_some_and(|h| {
        link::clashes_with_host_library(&loaded, &h.library, shown, &mut clashing)
    });
    if clash {
        mistakes = clashing;
    }
    // As when translating: a host with fields has its library read, even when nothing imports it.
    let host = host.filter(|h| !h.fields.is_empty() && !clash);
    if let Some(host) = host {
        link::load_host_library(&mut loaded, &host.library, files, &mut mistakes);
    }
    let shown_names: Vec<String> = loaded.files.iter().map(|f| f.shown.clone()).collect();
    let names: Vec<String> = loaded.files.iter().map(|f| f.name.clone()).collect();
    let texts: Vec<String> = loaded.files.iter().map(|f| f.text.clone()).collect();
    let imports = loaded
        .files
        .iter()
        .map(link::LoadedFile::imports_with_files)
        .collect();
    let exports = loaded
        .files
        .iter()
        .map(|f| {
            let names = f.program.exports.iter().map(|(n, _)| n.clone()).collect();
            (names, f.program.export_all.is_some())
        })
        .collect();
    let deep = mistakes.too_deep;
    let library = loaded.host_library;
    let (mut program, renamed, facts) = if loaded.files.len() == 1 {
        let facts = link::facts_of(&loaded.files);
        let file = loaded.files.into_iter().next().expect("the first file");
        (file.program, Vec::new(), facts)
    } else {
        let joined = link::join(loaded, &mut mistakes);
        (joined.program, joined.renamed, joined.files)
    };
    program.strict_allowed = name == "main";
    program.library_files = library_files(&names);
    if let (Some(host), Some(library)) = (host, library) {
        program.host_fields = host_fields(&program, library, host, &renamed, &mut mistakes);
        program.host_library = Some(library);
    }
    // A file too deep to read to its end isn't checked, as when translating.
    if !deep {
        crate::checker::check(&mut program, &mut mistakes, texts.clone());
    }
    let hints = mistakes.hints();
    let mut list = mistakes.into_sorted();
    link::show_as_written(&mut list, &renamed);
    link::point_to_other_files(&mut list, &facts, &shown_names, files);
    Checked {
        shown: shown_names,
        names,
        texts,
        imports,
        exports,
        program,
        renamed,
        mistakes: list,
        hints,
    }
}

/// Leaves out what's checked but never run: modules that take types (`module Pool(T)`),
/// whose filled-in modules (`Pool(Bullet)`) are what's written as Luau, and those filled in
/// only for checking them.
fn only_written(program: &mut Program) {
    program.statements.retain(|s| match s {
        Statement::Module(d) => {
            d.takes.is_empty() && d.filled.as_ref().is_none_or(|f| !f.checking_only)
        }
        _ => true,
    });
}

/// The numbers of the files that belong to a library, from each file's name.
fn library_files(names: &[String]) -> Vec<usize> {
    names
        .iter()
        .enumerate()
        .filter(|(_, n)| link::library_of(n).is_some())
        .map(|(i, _)| i)
        .collect()
}

/// The tests written in a file, with their lines.
fn tests_in(program: &Program) -> Vec<(String, usize)> {
    program
        .statements
        .iter()
        .filter_map(|s| match s {
            Statement::Test(t) => Some((t.name.clone(), t.pos.line)),
            _ => None,
        })
        .collect()
}

/// Text with every inside name put back as written. Inside names never appear in any file's
/// text, so nothing else can be changed by mistake.
pub fn as_written(text: &str, renamed: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (inside, written) in renamed {
        if out.contains(inside.as_str()) {
            out = out.replace(inside.as_str(), written);
        }
    }
    out
}
