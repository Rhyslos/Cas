//! The `cas` command: `cas run`, `cas check`, `cas test`, `cas format`, `cas info` and
//! `cas --version`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cas::debug::Session;
use cas::luau::Editing;
use cas::mistake::Mistake;
use cas::mistake::{as_text_in, hints_as_text, with_hints_as_json};
use cas::project::{project_folder, translate_hosted, Built, Disk, Edited, Host, HostFolder};
use cas::run::{report_in, run_tests, run_translated, shown_line, Clock, Saves, Stop, TestResult};

const HELP: &str = "\
Cas, a game-first scripting language.

  cas run <file.cas>            runs a program, in real time, until nothing is left to happen
  cas run --step 0.016 <file>   every frame takes 0.016 seconds, so runs repeat exactly
  cas run --frames 600 <file>   stops after 600 frames at most
  cas run --debug <file>        runs it for an editor's debugger, talking JSON on standard
                                input and output (docs/debug-json.md)
  cas run --reload <file>       runs it for an editor that changes its code while it runs,
                                keeping its values, talking JSON (docs/reload-json.md)
  cas check <file.cas>          looks for mistakes, without running
  cas check --json <file.cas>   the same, written as JSON for editors
  cas test <file.cas or folder> runs the tests in a file, or in every file in a folder
  cas test --step 0.1 <file>    every frame of a test takes 0.1 seconds (1/64 unless given)
  cas format <file or folder>   lays out Cas code in the standard way, without changing
                                what it does
  cas format --check <place>    lists the files that would change, without changing them
  cas format --stdin            lays out the code given on standard input, onto standard output
  cas info <file.cas>           what every name in a program is, as JSON for editors
  cas info --stdin <file.cas>   the same, with the file's text given on standard input
  cas --version                 shows which version of Cas this is
";

/// Exit codes: 0 when all went well, 1 when the program has mistakes or stopped with a problem,
/// 2 when the command itself couldn't be carried out (a missing file, a misspelt command).
const MISTAKES: u8 = 1;
const TROUBLE: u8 = 2;

/// How long each frame of a test is, unless `--step` says: 1/64 of a second, about 60 frames
/// a second, and a number a computer holds exactly, so waits in tests add up exactly.
const TEST_STEP: f64 = 1.0 / 64.0;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version"] | ["-v"] => {
            println!("Cas {}", cas::VERSION);
            ExitCode::SUCCESS
        }
        [] | ["--help"] | ["-h"] | ["help"] => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        ["run", rest @ ..] if rest.contains(&"--debug") || rest.contains(&"--reload") => {
            // `--debug` can reload too, so with both it's a debugger.
            let debugging = rest.contains(&"--debug");
            let rest: Vec<&str> = rest
                .iter()
                .copied()
                .filter(|a| *a != "--debug" && *a != "--reload")
                .collect();
            match run_options(&rest) {
                Ok((file, clock)) => session_file(file, clock, debugging),
                Err(message) => {
                    eprintln!("{message}\n\n{HELP}");
                    ExitCode::from(TROUBLE)
                }
            }
        }
        ["run", rest @ ..] => match run_options(rest) {
            Ok((file, clock)) => run_file(file, clock),
            Err(message) => {
                eprintln!("{message}\n\n{HELP}");
                ExitCode::from(TROUBLE)
            }
        },
        ["format", rest @ ..] => format_command(rest),
        ["info", rest @ ..] => info_command(rest),
        ["check", file] => check_file(file, false),
        ["check", "--json", file] | ["check", file, "--json"] => check_file(file, true),
        ["test", rest @ ..] => {
            match run_options(rest) {
                Ok((place, clock)) if clock.frames.is_none() => {
                    test_place(place, clock.step.unwrap_or(TEST_STEP))
                }
                Ok(_) => {
                    eprintln!("`cas test` doesn't take `--frames`: each test runs until it ends.\n\n{HELP}");
                    ExitCode::from(TROUBLE)
                }
                Err(message) => {
                    eprintln!("{}\n\n{HELP}", message.replace("cas run", "cas test"));
                    ExitCode::from(TROUBLE)
                }
            }
        }
        _ => {
            eprintln!("Cas doesn't know that command.\n\n{HELP}");
            ExitCode::from(TROUBLE)
        }
    }
}

/// The file and the clock from what follows `cas run`: `--step` and `--frames` may come
/// before or after the file.
fn run_options<'a>(args: &[&'a str]) -> Result<(&'a str, Clock), String> {
    let mut clock = Clock::real();
    let mut file = None;
    let mut at = 0;
    while at < args.len() {
        match args[at] {
            "--step" => {
                let value = args.get(at + 1).copied().unwrap_or("");
                match value.parse::<f64>() {
                    Ok(step) if step.is_finite() && step >= 0.0 => clock.step = Some(step),
                    _ => {
                        return Err(format!(
                            "`--step` takes the seconds each frame lasts, 0 or more, like \
                             `--step 0.016`; `{value}` isn't one."
                        ))
                    }
                }
                at += 2;
            }
            "--frames" => {
                let value = args.get(at + 1).copied().unwrap_or("");
                match value.parse::<u64>() {
                    Ok(frames) => clock.frames = Some(frames),
                    Err(_) => {
                        return Err(format!(
                            "`--frames` takes the most frames to run, a whole number like \
                             `--frames 600`; `{value}` isn't one."
                        ))
                    }
                }
                at += 2;
            }
            other if file.is_none() && !other.starts_with("--") => {
                file = Some(other);
                at += 1;
            }
            other => return Err(format!("Cas doesn't know `{other}` after `cas run`.")),
        }
    }
    match file {
        Some(file) => Ok((file, clock)),
        None => Err("`cas run` needs the file to run: `cas run game.cas`.".to_string()),
    }
}

/// The program whose first file is `file`, with every file it imports, translated.
fn build(file: &str, tests: bool) -> Result<(Built, PathBuf), ExitCode> {
    let source = read(file)?;
    let (folder, name) = project_folder(Path::new(file));
    let host = hosted_by(&folder)?;
    let mut disk = Disk {
        folder: folder.clone(),
    };
    let given = given_to(host.as_ref(), file);
    let mut built = translate_hosted(file, &name, &source, &mut disk, tests, &given);
    if let Err(mistakes) = &mut built.result {
        in_the_hosts_words(host.as_ref(), mistakes, &built.names);
    }
    Ok((built, folder))
}

/// What the program running this project's code has left in its folder (docs/host-api.md), if
/// one does.
fn hosted_by(folder: &Path) -> Result<Option<HostFolder>, ExitCode> {
    HostFolder::read(folder).map_err(|message| {
        eprintln!("{message}");
        ExitCode::from(TROUBLE)
    })
}

fn given_to(host: Option<&HostFolder>, file: &str) -> Host {
    host.map(|h| h.host_for(Path::new(file)))
        .unwrap_or_default()
}

fn in_the_hosts_words(host: Option<&HostFolder>, mistakes: &mut [Mistake], names: &[String]) {
    if let Some(host) = host {
        host.in_its_words(mistakes, names);
    }
}

/// Code another program runs can't be run by `cas run`, which has only stand-ins for that
/// program's things: says so, and where to run it instead.
fn runs_elsewhere(file: &str) -> Result<(), ExitCode> {
    let (folder, _) = project_folder(Path::new(file));
    let Some(host) = hosted_by(&folder)? else {
        return Ok(());
    };
    eprintln!(
        "{file} is part of a game that {0} runs, so `cas run` can't run it: open the game in {0} \
         and play it there. `cas check` and `cas test` work here.",
        host.program
    );
    Err(ExitCode::from(TROUBLE))
}

fn run_file(file: &str, clock: Clock) -> ExitCode {
    if let Err(code) = runs_elsewhere(file) {
        return code;
    }
    let (built, folder) = match build(file, false) {
        Ok(built) => built,
        Err(code) => return code,
    };
    let program = match built.result {
        Ok(program) => program,
        Err(mistakes) => {
            eprint!("{}", report_in(&built.names, &Stop::Mistakes(mistakes)));
            return ExitCode::from(MISTAKES);
        }
    };
    let stdout = std::io::stdout();
    let saves = Saves::Folder(folder.join("saves"));
    // Without `strict;`, problems are shown as they happen while the game carries on; the run
    // still ends with 1 when there were any, so scripts and editors know. Warnings are shown
    // the same way, but stopped nothing, so they don't count.
    let mut problems = 0usize;
    let mut show = |stop: Stop| {
        use std::io::Write as _;
        let _ = std::io::stdout().flush();
        eprint!("{}", shown_line(&built.names, &stop));
        if !stop.is_warning() {
            problems += 1;
        }
    };
    match run_translated(&program, &mut stdout.lock(), &mut show, clock, &saves) {
        Ok(()) if problems == 0 => ExitCode::SUCCESS,
        Ok(()) => ExitCode::from(MISTAKES),
        Err(stop) => {
            eprint!("{}", report_in(&built.names, &stop));
            ExitCode::from(MISTAKES)
        }
    }
}

/// `cas run --debug` and `cas run --reload`: the program runs while an editor steers it,
/// one JSON message to a line on standard input and output (docs/debug-json.md and
/// docs/reload-json.md). What the program prints comes as messages too, so standard output
/// carries nothing else.
fn session_file(file: &str, clock: Clock, debugging: bool) -> ExitCode {
    if let Err(code) = runs_elsewhere(file) {
        return code;
    }
    let source = match read(file) {
        Ok(source) => source,
        Err(code) => return code,
    };
    let (folder, name) = project_folder(Path::new(file));
    let mut disk = Disk {
        folder: folder.clone(),
    };
    let editing = Editing {
        debug: debugging.then(Vec::new),
        reload: false,
    };
    let built = cas::project::translate_for_editor(file, &name, &source, &mut disk, &editing);
    // A reload reads every file again, taking the editor's unsaved ones in their place.
    let shown = file.to_string();
    let project = folder.clone();
    let rebuild = move |texts: &[(String, String)], editing: &Editing| {
        let mut files = Edited {
            disk: Disk {
                folder: project.clone(),
            },
            texts: texts.to_vec(),
        };
        let source = match files.given(Path::new(&shown)) {
            Some(text) => text.to_string(),
            None => std::fs::read(&shown)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .map_err(|e| {
                    format!(
                        "Cas couldn't read {shown} again ({e}), so the game goes on with the code \
                         it had. Give its text in \"files\", or put the file back."
                    )
                })?,
        };
        Ok(cas::project::translate_for_editor(
            &shown, &name, &source, &mut files, editing,
        ))
    };
    let (send, commands) = std::sync::mpsc::channel();
    // The editor's messages are read on a thread of their own, so the program can be paused
    // while it runs.
    std::thread::spawn(move || {
        use std::io::BufRead as _;
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let saves = Saves::Folder(folder.join("saves"));
    let session = Session {
        debugging,
        rebuild: Some(Box::new(rebuild)),
    };
    let code = cas::debug::session_run(
        &built,
        &saves,
        clock,
        commands,
        Box::new(std::io::stdout()),
        session,
    );
    ExitCode::from(code)
}

fn check_file(file: &str, json: bool) -> ExitCode {
    // Only the mistakes are wanted, so no Luau is written (0.32).
    let source = match read(file) {
        Ok(source) => source,
        Err(code) => return code,
    };
    let (folder, name) = project_folder(Path::new(file));
    let host = match hosted_by(&folder) {
        Ok(host) => host,
        Err(code) => return code,
    };
    let given = given_to(host.as_ref(), file);
    let mut disk = Disk { folder };
    let built = cas::project::check_hosted(file, &name, &source, &mut disk, &given);
    let mut mistakes = built.result.err().unwrap_or_default();
    in_the_hosts_words(host.as_ref(), &mut mistakes, &built.names);
    let hints = &built.hints;
    if json {
        print!("{}", with_hints_as_json(&built.names, &mistakes, hints));
    } else if mistakes.is_empty() {
        print!("{}", hints_as_text(&built.names, hints));
        println!("No mistakes found in {file}.");
    } else {
        print!("{}", as_text_in(&built.names, &mistakes));
        print!("{}", hints_as_text(&built.names, hints));
        let s = if mistakes.len() == 1 { "" } else { "s" };
        println!("{} mistake{s} found.", mistakes.len());
    }
    if mistakes.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(MISTAKES)
    }
}

/// `cas format`: on files and folders, `--check` to only list what would change, or
/// `--stdin` for an editor, which hands the text over and takes it back laid out.
fn format_command(args: &[&str]) -> ExitCode {
    let check = args.contains(&"--check");
    let stdin = args.contains(&"--stdin");
    let places: Vec<&str> = args
        .iter()
        .copied()
        .filter(|a| !a.starts_with("--"))
        .collect();
    if let Some(unknown) = args
        .iter()
        .find(|a| a.starts_with("--") && **a != "--check" && **a != "--stdin")
    {
        eprintln!("Cas doesn't know `{unknown}` after `cas format`.\n\n{HELP}");
        return ExitCode::from(TROUBLE);
    }
    if stdin {
        if !places.is_empty() || check {
            eprintln!(
                "`cas format --stdin` reads the code from standard input, so it takes no file \
                 and no `--check`.\n\n{HELP}"
            );
            return ExitCode::from(TROUBLE);
        }
        return format_stdin();
    }
    if places.is_empty() {
        eprintln!(
            "`cas format` needs a file or a folder to lay out: `cas format game.cas`.\n\n{HELP}"
        );
        return ExitCode::from(TROUBLE);
    }
    let mut files = Vec::new();
    for place in &places {
        let path = Path::new(place);
        if path.is_dir() {
            let mut found = Vec::new();
            vr_files_in(path, &mut found);
            found.sort();
            files.extend(found);
        } else {
            files.push(place.to_string());
        }
    }
    let mut changed = 0;
    let mut broken = 0;
    for file in &files {
        let source = match read(file) {
            Ok(source) => source,
            Err(code) => return code,
        };
        match cas::format::format(&source) {
            Ok(formatted) if formatted.text == source => {}
            Ok(formatted) => {
                changed += 1;
                if check {
                    println!("{file} would change.");
                } else if let Err(e) = std::fs::write(file, &formatted.text) {
                    eprintln!("{file} couldn't be written: {e}.");
                    return ExitCode::from(TROUBLE);
                } else {
                    println!("{file} laid out.");
                }
            }
            Err(mistakes) => {
                broken += 1;
                print!("{}", as_text_in(std::slice::from_ref(file), &mistakes));
                println!("{file} has mistakes, so it was left as it is.");
            }
        }
    }
    let files_word = |n: usize| if n == 1 { "file" } else { "files" };
    if check && changed > 0 {
        println!(
            "{changed} {} would change. `cas format` without `--check` lays them out.",
            files_word(changed)
        );
    } else if changed == 0 && broken == 0 {
        println!("Every file is laid out already.");
    }
    if (check && changed > 0) || broken > 0 {
        ExitCode::from(MISTAKES)
    } else {
        ExitCode::SUCCESS
    }
}

/// `cas format --stdin`: the code laid out on standard output, or its mistakes on standard
/// error (and nothing on standard output) when it can't be read.
fn format_stdin() -> ExitCode {
    use std::io::{Read as _, Write as _};
    let mut bytes = Vec::new();
    if std::io::stdin().read_to_end(&mut bytes).is_err() {
        eprintln!("Standard input couldn't be read.");
        return ExitCode::from(TROUBLE);
    }
    let Ok(source) = String::from_utf8(bytes) else {
        eprintln!("The code given couldn't be read as text. Give it as UTF-8 text.");
        return ExitCode::from(TROUBLE);
    };
    match cas::format::format(&source) {
        Ok(formatted) => {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(formatted.text.as_bytes());
            let _ = out.flush();
            ExitCode::SUCCESS
        }
        Err(mistakes) => {
            eprint!(
                "{}",
                as_text_in(&["(standard input)".to_string()], &mistakes)
            );
            eprintln!("It has mistakes, so it was left as it is.");
            ExitCode::from(MISTAKES)
        }
    }
}

/// `cas info <file>`: every name in the program the file starts, as JSON for an editor.
/// `--json` may be written, as with `cas check`, and changes nothing: it's always JSON. With
/// `--stdin`, the file's text comes from standard input (what's in the editor, not yet
/// saved), and the files it imports from the disk.
fn info_command(args: &[&str]) -> ExitCode {
    let stdin = args.contains(&"--stdin");
    if let Some(unknown) = args
        .iter()
        .find(|a| a.starts_with("--") && **a != "--json" && **a != "--stdin")
    {
        eprintln!("Cas doesn't know `{unknown}` after `cas info`.\n\n{HELP}");
        return ExitCode::from(TROUBLE);
    }
    let files: Vec<&str> = args
        .iter()
        .copied()
        .filter(|a| !a.starts_with("--"))
        .collect();
    let [file] = files.as_slice() else {
        eprintln!("`cas info` needs one Cas file: `cas info game.cas`.\n\n{HELP}");
        return ExitCode::from(TROUBLE);
    };
    let source = if stdin {
        use std::io::Read as _;
        let mut bytes = Vec::new();
        if std::io::stdin().read_to_end(&mut bytes).is_err() {
            eprintln!("Standard input couldn't be read.");
            return ExitCode::from(TROUBLE);
        }
        match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => {
                eprintln!("The code given couldn't be read as text. Give it as UTF-8 text.");
                return ExitCode::from(TROUBLE);
            }
        }
    } else {
        match read(file) {
            Ok(source) => source,
            Err(code) => return code,
        }
    };
    let (folder, name) = project_folder(Path::new(file));
    let host = match hosted_by(&folder) {
        Ok(host) => host,
        Err(code) => return code,
    };
    let given = given_to(host.as_ref(), file);
    let mut disk = Disk { folder };
    let mut info = cas::info::gather_hosted(file, &name, &source, &mut disk, &given);
    in_the_hosts_words(host.as_ref(), &mut info.mistakes, &info.files);
    print!("{}", cas::info::as_json(&info));
    ExitCode::SUCCESS
}

/// `cas test` on a file, or on every Cas file in a folder (and the folders in it) that has
/// tests.
fn test_place(place: &str, step: f64) -> ExitCode {
    let path = Path::new(place);
    let files: Vec<String> = if path.is_dir() {
        let mut found = Vec::new();
        vr_files_in(path, &mut found);
        found.sort();
        found
    } else {
        vec![place.to_string()]
    };
    let mut passed = 0;
    let mut failed = 0;
    let mut broken = 0;
    let mut any = false;
    for file in &files {
        let (built, _) = match build(file, true) {
            Ok(built) => built,
            Err(code) => return code,
        };
        if built.tests.is_empty() && path.is_dir() {
            continue;
        }
        any = true;
        println!("{file}:");
        let program = match built.result {
            Ok(program) => program,
            Err(mistakes) => {
                for line in as_text_in(&built.names, &mistakes).lines() {
                    println!("  {line}");
                }
                println!("  Nothing was run.");
                broken += 1;
                continue;
            }
        };
        if program.tests.is_empty() {
            println!(
                "  No tests here. Write one with `test \"what it shows\" {{ … }}`, then run \
                 `cas test` again."
            );
            continue;
        }
        for result in run_tests(&program, step) {
            show_test(&built.names, &result);
            if result.failed.is_none() {
                passed += 1;
            } else {
                failed += 1;
            }
        }
    }
    if !any {
        println!(
            "No tests found in {place}. Write one in any Cas file with \
             `test \"what it shows\" {{ … }}`."
        );
        return ExitCode::SUCCESS;
    }
    let total = passed + failed;
    let tests = if total == 1 { "test" } else { "tests" };
    let mut summary = format!("{total} {tests}: {passed} passed");
    if failed > 0 {
        summary.push_str(&format!(", {failed} failed"));
    }
    if broken > 0 {
        let files = if broken == 1 { "file" } else { "files" };
        summary.push_str(&format!(", and {broken} {files} with mistakes didn't run"));
    }
    println!("\n{summary}.");
    if failed + broken == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(MISTAKES)
    }
}

/// One test's result: passed or failed, what it printed, and why it failed.
fn show_test(names: &[String], result: &TestResult) {
    let word = if result.failed.is_none() {
        "passed"
    } else {
        "failed"
    };
    println!("  {word}: {} (line {})", result.name, result.line);
    for line in result.printed.lines() {
        println!("    | {line}");
    }
    for warning in &result.warnings {
        print!("    {}", shown_line(names, warning));
    }
    if let Some(stop) = &result.failed {
        let report = report_in(names, stop);
        for line in report.lines().filter(|l| *l != "The program stopped.") {
            println!("    {line}");
        }
    }
}

/// Every `.cas` file in a folder and the folders inside it, leaving out hidden folders and
/// `saves`.
fn vr_files_in(folder: &Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            if name != "saves" && name != "target" {
                vr_files_in(&path, found);
            }
        } else if name.ends_with(".cas") {
            found.push(path.display().to_string());
        }
    }
}

/// A Cas file's text, or a plain message saying why it couldn't be read.
fn read(file: &str) -> Result<String, ExitCode> {
    let trouble = |message: String| {
        eprintln!("{message}");
        Err(ExitCode::from(TROUBLE))
    };
    if !file.ends_with(".cas") {
        return trouble(format!(
            "{file} isn't a Cas file: Cas files end in .cas, like hero.cas."
        ));
    }
    match std::fs::read(file) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(source) => Ok(source),
            Err(_) => trouble(format!(
                "{file} couldn't be read as text. Save it as UTF-8 text and try again."
            )),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            trouble(format!("There's no file called {file}."))
        }
        Err(e) => trouble(format!("{file} couldn't be opened: {e}.")),
    }
}
