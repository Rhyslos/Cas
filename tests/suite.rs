//! Cas's own test programs: every `tests/run/*.cas` must print exactly its `.out`, and every
//! `tests/mistakes/*.cas` must stop with exactly the mistakes in its `.err`. A program in `run/`
//! that stops while running (`stops_….cas`) gives what it printed, then why it stopped.
//!
//! `CAS_BLESS=1 cargo test --test suite` writes the `.out` and `.err` files from what Cas does
//! now, for new tests. Read every one it writes before keeping it.

use std::fs;
use std::path::{Path, PathBuf};

use cas::project::{translate, Disk};
use cas::run::{report, report_in, run, run_translated, Clock, Saves};

/// How a test program's clock runs: a quarter of a second each frame, at most 2000 frames,
/// unless its first line says otherwise, as `cas run` would be told:
/// `-- cas run --step 0.1 --frames 30`.
fn clock_for(source: &str) -> Clock {
    let mut clock = Clock::fixed(0.25, Some(2000));
    let first = source.lines().next().unwrap_or_default();
    if let Some(options) = first.strip_prefix("-- cas run") {
        let words: Vec<&str> = options.split_whitespace().collect();
        for pair in words.chunks(2) {
            match pair {
                ["--step", step] => clock.step = Some(step.parse().expect("a step in seconds")),
                ["--frames", n] => clock.frames = Some(n.parse().expect("a number of frames")),
                _ => panic!("a test's first line has `-- cas run` with options it can't read"),
            }
        }
    }
    clock
}

#[test]
fn run_programs_print_their_out_files() {
    check_folder("run", "out", |name, source| {
        let mut printed = Vec::new();
        let result = run(source, &mut printed, clock_for(source));
        let printed = String::from_utf8(printed).expect("Cas prints text");
        // Problems shown while the game carries on name the program as `program.cas`.
        let printed = printed.replace("program.cas, line ", &format!("{name}, line "));
        match result {
            Ok(()) => printed,
            // What it printed before it stopped, then why it stopped.
            Err(stop) => format!("{printed}(didn't run to its end)\n{}", report(name, &stop)),
        }
    });
}

/// The debugger's marks (`cas run --debug`) never change what a program does: every program
/// written for the debugger, with nobody steering it, prints exactly its `.out` too.
#[test]
fn run_programs_print_the_same_written_for_the_debugger() {
    run_programs_written_for_an_editor(true);
}

/// The same for `cas run --reload`: a program written so its code can be changed while it runs
/// (its top of the file's names kept in the runtime's table) prints exactly its `.out` too.
#[test]
fn run_programs_print_the_same_written_for_reloading() {
    run_programs_written_for_an_editor(false);
}

fn run_programs_written_for_an_editor(debugging: bool) {
    if std::env::var_os("CAS_BLESS").is_some() {
        return;
    }
    check_folder("run", "out", |name, source| {
        let mut none = cas::project::InMemory::default();
        let editing = cas::luau::Editing {
            debug: debugging.then(Vec::new),
            reload: false,
        };
        let built =
            cas::project::translate_for_editor("program.cas", "main", source, &mut none, &editing);
        let program = built
            .result
            .unwrap_or_else(|_| panic!("{name} has mistakes"));
        assert_eq!(program.debug.is_some(), debugging);
        assert!(program.shape.is_some());
        let printed = std::cell::RefCell::new(Vec::new());
        let names = ["program.cas".to_string()];
        let result = run_translated(
            &program,
            &mut Into(&printed),
            &mut |stop| {
                let line = cas::run::shown_line(&names, &stop);
                printed.borrow_mut().extend_from_slice(line.as_bytes());
            },
            clock_for(source),
            &Saves::Memory,
        );
        let printed = String::from_utf8(printed.into_inner()).unwrap();
        let printed = printed.replace("program.cas, line ", &format!("{name}, line "));
        match result {
            Ok(()) => printed,
            Err(stop) => format!("{printed}(didn't run to its end)\n{}", report(name, &stop)),
        }
    });
}

#[test]
fn mistake_programs_stop_with_their_err_files() {
    check_folder("mistakes", "err", |name, source| {
        let mut printed = Vec::new();
        match run(source, &mut printed, clock_for(source)) {
            Ok(()) => "(ran without a mistake)\n".to_string(),
            Err(stop) => report(name, &stop),
        }
    });
}

/// Programs made of several files: each folder in `tests/projects` is a project, run from its
/// `main.cas` as `cas run` would, giving exactly its `main.out`: what it printed, then the
/// problem it stopped with or the mistakes it has.
#[test]
fn projects_print_their_out_files() {
    check_projects(None);
}

/// The same, with each project written for the debugger: its marks change nothing.
#[test]
fn projects_print_the_same_written_for_the_debugger() {
    if std::env::var_os("CAS_BLESS").is_none() {
        check_projects(Some(true));
    }
}

/// The same, with each project written for reloading (`cas run --reload`).
#[test]
fn projects_print_the_same_written_for_reloading() {
    if std::env::var_os("CAS_BLESS").is_none() {
        check_projects(Some(false));
    }
}

/// `editor`: written for an editor's session, with the debugger's marks or not.
fn check_projects(editor: Option<bool>) {
    let bless = std::env::var_os("CAS_BLESS").is_some();
    let projects = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("projects");
    let mut folders: Vec<PathBuf> = fs::read_dir(&projects)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    folders.sort();
    assert!(!folders.is_empty(), "tests/projects has no projects");
    let mut failures = Vec::new();
    for folder in &folders {
        let main = folder.join("main.cas");
        let source = fs::read_to_string(&main).unwrap();
        let mut disk = Disk {
            folder: folder.clone(),
        };
        let shown = main.display().to_string();
        let built = match editor {
            Some(debugging) => {
                let editing = cas::luau::Editing {
                    debug: debugging.then(Vec::new),
                    reload: false,
                };
                cas::project::translate_for_editor(&shown, "main", &source, &mut disk, &editing)
            }
            None => translate(&shown, "main", &source, &mut disk, false),
        };
        let got = match built.result {
            Ok(program) => {
                let printed: Vec<u8> = Vec::new();
                let printed = std::cell::RefCell::new(printed);
                let result = run_translated(
                    &program,
                    &mut Into(&printed),
                    &mut |stop| {
                        let line = cas::run::shown_line(&built.names, &stop);
                        printed.borrow_mut().extend_from_slice(line.as_bytes());
                    },
                    clock_for(&source),
                    &Saves::Memory,
                );
                let printed = String::from_utf8(printed.into_inner()).unwrap();
                match result {
                    Ok(()) => printed,
                    Err(stop) => format!(
                        "{printed}(didn't run to its end)\n{}",
                        report_in(&built.names, &stop)
                    ),
                }
            }
            Err(mistakes) => report_in(&built.names, &cas::run::Stop::Mistakes(mistakes)),
        };
        // Names from where the tests are kept, the same on every computer.
        let real = cas::project::shown_folder(folder);
        let sep = std::path::MAIN_SEPARATOR;
        let got = got
            .replace(&format!("{real}{sep}"), "")
            .replace(&format!("{}{sep}", folder.display()), "")
            .replace(&real, "<project>");
        // Files in folders are shown with `\` between folders on Windows.
        // Folders inside folders too: a library's (`libraries/cas-kit/main.cas`).
        let got = if cfg!(windows) {
            let mut got = got;
            let mut folders = vec![folder.to_path_buf()];
            while let Some(at) = folders.pop() {
                for inner in fs::read_dir(&at).unwrap() {
                    let inner = inner.unwrap().path();
                    if inner.is_dir() {
                        let name = inner.file_name().unwrap().to_string_lossy().into_owned();
                        got = got.replace(&format!("{name}\\"), &format!("{name}/"));
                        folders.push(inner);
                    }
                }
            }
            got
        } else {
            got
        };
        let expected_file = folder.join("main.out");
        let name = folder.file_name().unwrap().to_string_lossy().into_owned();
        if bless {
            fs::write(&expected_file, &got).unwrap();
            continue;
        }
        match fs::read_to_string(&expected_file) {
            Ok(want) if want.replace("\r\n", "\n") == got => {}
            Ok(want) => failures.push(format!(
                "tests/projects/{name}\n--- expected ---\n{want}--- got ---\n{got}"
            )),
            Err(_) => failures.push(format!(
                "tests/projects/{name} has no main.out. It gives:\n{got}"
            )),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Writes into a buffer that problems are written into too, so both come in the order they
/// happened.
struct Into<'a>(&'a std::cell::RefCell<Vec<u8>>);

impl std::io::Write for Into<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Runs `test` on every `.cas` file in `tests/<folder>` and compares what it gives with the
/// file beside it ending in `.<expected>`. Every difference is listed before failing.
fn check_folder(folder: &str, expected: &str, test: impl Fn(&str, &str) -> String) {
    let bless = std::env::var_os("CAS_BLESS").is_some();
    let mut failures = Vec::new();
    let files = vr_files(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join(folder),
    );
    assert!(!files.is_empty(), "tests/{folder} has no .cas files");
    for file in &files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let source = fs::read_to_string(file).unwrap();
        let got = test(&name, &source);
        let expected_file = file.with_extension(expected);
        if bless {
            fs::write(&expected_file, &got).unwrap();
            continue;
        }
        match fs::read_to_string(&expected_file) {
            // A checkout that turned line endings into Windows ones still compares the same.
            Ok(want) if want.replace("\r\n", "\n") == got => {}
            Ok(want) => failures.push(format!(
                "tests/{folder}/{name}\n--- expected ---\n{want}--- got ---\n{got}"
            )),
            Err(_) => failures.push(format!(
                "tests/{folder}/{name} has no .{expected} file beside it. It gives:\n{got}"
            )),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} failed:\n\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
}

fn vr_files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "cas"))
        .collect();
    files.sort();
    files
}

#[test]
fn windows_line_endings_run_the_same() {
    let mut printed = Vec::new();
    run(
        "print(\"a\");\r\nprint(1.5);\r\nend\r\n",
        &mut printed,
        Clock::real(),
    )
    .unwrap();
    assert_eq!(printed, b"a\n1.5\n");
}

#[test]
fn windows_line_endings_give_the_same_lines_and_columns() {
    let mistakes = cas::check("print(\"a\");\r\nprint(1)\r\nend\r\n");
    assert_eq!(mistakes.len(), 1);
    assert_eq!(mistakes[0].pos, cas::Pos::new(2, 9));
}

/// `cas check` checks without writing any Luau (0.32), and must find the very same mistakes
/// and hints as translating does: for every program in `run/` and `mistakes/`, and every
/// project in `projects/`, from its `main.cas`.
#[test]
fn checking_finds_the_same_as_translating() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut wrong = Vec::new();
    let mut compare = |file: &Path| {
        let source = fs::read_to_string(file).unwrap();
        let (folder, name) = cas::project::project_folder(file);
        let shown = file.to_string_lossy().to_string();
        let built = translate(
            &shown,
            &name,
            &source,
            &mut Disk {
                folder: folder.clone(),
            },
            false,
        );
        let checked = cas::project::check(&shown, &name, &source, &mut Disk { folder });
        let mistakes =
            |b: &cas::project::Built| b.result.as_ref().err().cloned().unwrap_or_default();
        if mistakes(&built) != mistakes(&checked) || built.hints != checked.hints {
            wrong.push(shown);
        }
        if let Ok(t) = &checked.result {
            assert!(
                t.chunks.is_empty(),
                "checking wrote Luau for {}",
                file.display()
            );
        }
    };
    for folder in ["run", "mistakes"] {
        for file in vr_files(&root.join(folder)) {
            compare(&file);
        }
    }
    for project in fs::read_dir(root.join("projects")).unwrap() {
        let main = project.unwrap().path().join("main.cas");
        if main.is_file() {
            compare(&main);
        }
    }
    assert!(wrong.is_empty(), "checked differently: {wrong:?}");
}
