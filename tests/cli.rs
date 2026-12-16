//! The `cas` command itself, run as a user would.

use std::path::Path;
use std::process::{Command, Output};

fn cas(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cas"))
        .args(args)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"))
        .output()
        .expect("cas runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

#[test]
fn version() {
    let out = cas(&["--version"]);
    assert!(out.status.success());
    assert_eq!(
        text(&out.stdout),
        format!("Cas {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn run_prints_to_the_screen() {
    let out = cas(&["run", "run/hello.cas"]);
    assert!(out.status.success());
    assert_eq!(text(&out.stdout), "Hello\n");
    assert!(out.stderr.is_empty());
}

#[test]
fn run_with_mistakes_runs_nothing() {
    let out = cas(&["run", "mistakes/missing_semicolon.cas"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = text(&out.stderr);
    assert!(
        err.starts_with("mistakes/missing_semicolon.cas, line 1: "),
        "{err}"
    );
    assert!(err.ends_with("Nothing was run.\n"), "{err}");
}

#[test]
fn check_with_no_mistakes() {
    let out = cas(&["check", "run/hello.cas"]);
    assert!(out.status.success());
    assert_eq!(text(&out.stdout), "No mistakes found in run/hello.cas.\n");
}

#[test]
fn check_lists_mistakes_and_counts_them() {
    let out = cas(&["check", "mistakes/after_end.cas"]);
    assert_eq!(out.status.code(), Some(1));
    let printed = text(&out.stdout);
    assert!(
        printed.starts_with("mistakes/after_end.cas, line 3: "),
        "{printed}"
    );
    assert!(printed.ends_with("1 mistake found.\n"), "{printed}");
}

#[test]
fn check_json_gives_file_line_column_and_message() {
    let out = cas(&["check", "--json", "mistakes/missing_semicolon.cas"]);
    assert_eq!(out.status.code(), Some(1));
    let printed = text(&out.stdout);
    assert!(printed.starts_with("[\n  {\"kind\": \"mistake\", \"file\": \"mistakes/missing_semicolon.cas\", \"line\": 1, \"column\": 13, \"message\": \"A `;` is missing"), "{printed}");
    assert!(printed.ends_with("}\n]\n"), "{printed}");
}

#[test]
fn check_json_flag_can_come_last() {
    let out = cas(&["check", "run/hello.cas", "--json"]);
    assert!(out.status.success());
    assert_eq!(text(&out.stdout), "[]\n");
}

#[test]
fn a_missing_file_is_said_plainly() {
    let out = cas(&["run", "no-such-file.cas"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        text(&out.stderr),
        "There's no file called no-such-file.cas.\n"
    );
}

#[test]
fn only_vr_files_are_cas_files() {
    let out = cas(&["run", "README.md"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("Cas files end in .cas"));
}

#[test]
fn an_unknown_command_shows_the_help() {
    let out = cas(&["fly", "hero.cas"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("cas run <file.cas>"));
}

#[test]
fn no_command_shows_the_help() {
    let out = cas(&[]);
    assert!(out.status.success());
    assert!(text(&out.stdout).contains("cas check --json <file.cas>"));
}

#[test]
fn run_with_a_fixed_step_and_a_frame_limit() {
    // Three frames of half a second each, whichever side of the file the options are.
    for args in [
        [
            "run",
            "--step",
            "0.5",
            "--frames",
            "3",
            "run/frames_limit.cas",
        ],
        [
            "run",
            "run/frames_limit.cas",
            "--frames",
            "3",
            "--step",
            "0.5",
        ],
    ] {
        let out = cas(&args);
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(
            text(&out.stdout),
            "turned 45.0\nturned 90.0\nturned 135.0\n"
        );
    }
}

#[test]
fn run_in_real_time_ends_when_nothing_is_left() {
    // A timer waits a tenth of a second of real time, then nothing is left to happen.
    let out = cas(&["run", "run/real_time.cas"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "start\nlater\n");
}

#[test]
fn run_options_that_make_no_sense_are_explained() {
    let out = cas(&["run", "--step", "fast", "run/hello.cas"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).starts_with("`--step` takes the seconds each frame lasts"));
    let out = cas(&["run", "--frames", "-1", "run/hello.cas"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).starts_with("`--frames` takes the most frames to run"));
    let out = cas(&["run", "--frames", "3"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).starts_with("`cas run` needs the file to run"));
    let out = cas(&["run", "run/hello.cas", "--fast"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).starts_with("Cas doesn't know `--fast` after `cas run`."));
}

#[test]
fn stuck_waiting_code_stops_the_program() {
    let out = cas(&["run", "run/stops_stuck_wait.cas"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).starts_with("run/stops_stuck_wait.cas, line 10: This waits for"));
}

/// A new, empty folder for one test, in the computer's place for temporary files.
fn fresh_folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("cas-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn cas_in(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cas"))
        .args(args)
        .current_dir(folder)
        .output()
        .expect("cas runs")
}

#[test]
fn saves_are_kept_between_runs_in_the_saves_folder() {
    let folder = fresh_folder("saves");
    std::fs::write(
        folder.join("main.cas"),
        "data Progress { int level; }\n\
         Progress p: Save.read(\"slot1\") ?? { level: 0 };\n\
         p.level +: 1;\n\
         Save.write(\"Slot1\", p);\n\
         print(p.level);\n\
         end\n",
    )
    .unwrap();
    for expected in ["1\n", "2\n", "3\n"] {
        let out = cas_in(&folder, &["run", "main.cas"]);
        assert_eq!(text(&out.stdout), expected, "{}", text(&out.stderr));
    }
    let saved = std::fs::read_to_string(folder.join("saves").join("slot1.json")).unwrap();
    assert_eq!(saved, "{\"cas\": 1, \"value\": {\"level\": 3}}\n");
    // Nothing half written is left behind.
    let files: Vec<_> = std::fs::read_dir(folder.join("saves")).unwrap().collect();
    assert_eq!(files.len(), 1);
    // A broken save reads as no save at all.
    std::fs::write(
        folder.join("saves").join("slot1.json"),
        "{\"cas\": 1, \"value\": {\"lev",
    )
    .unwrap();
    let out = cas_in(&folder, &["run", "main.cas"]);
    assert_eq!(text(&out.stdout), "1\n");
    // A save whose values don't fit reads as no save too.
    std::fs::write(
        folder.join("saves").join("slot1.json"),
        "{\"cas\": 1, \"value\": {\"level\": 2.5}}",
    )
    .unwrap();
    let out = cas_in(&folder, &["run", "main.cas"]);
    assert_eq!(text(&out.stdout), "1\n");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_file_inside_a_project_is_checked_with_the_project() {
    let folder = fresh_folder("project");
    std::fs::create_dir_all(folder.join("enemies")).unwrap();
    std::fs::create_dir_all(folder.join("tools")).unwrap();
    std::fs::write(
        folder.join("main.cas"),
        "import Goblin from \"enemies/goblin\";\nend\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("enemies").join("goblin.cas"),
        "import walk from \"tools/paths\";\nexport module Goblin { }\nprint(walk(1));\nend\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("tools").join("paths.cas"),
        "export method int walk(int n) { return n + \"x\"; }\nend\n",
    )
    .unwrap();
    // As an editor would: from inside a folder of the project, on one file.
    let out = cas_in(&folder.join("enemies"), &["check", "--json", "goblin.cas"]);
    assert_eq!(out.status.code(), Some(1));
    let json = text(&out.stdout);
    assert!(
        json.starts_with("[\n  {\"kind\": \"mistake\", \"file\": \""),
        "{json}"
    );
    assert!(
        json.contains("paths.cas\", \"line\": 1, \"column\": "),
        "{json}"
    );
    assert_eq!(json.matches("\"file\"").count(), 1, "{json}");
    // The file's own mistakes name it as it was given.
    std::fs::write(
        folder.join("enemies").join("goblin.cas"),
        "import walk from \"tools/paths\";\nexport module Goblin { }\nprint(nope);\nend\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("tools").join("paths.cas"),
        "export method int walk(int n) { return n; }\nend\n",
    )
    .unwrap();
    let out = cas_in(&folder.join("enemies"), &["check", "--json", "goblin.cas"]);
    let json = text(&out.stdout);
    assert!(
        json.starts_with(
            "[\n  {\"kind\": \"mistake\", \"file\": \"goblin.cas\", \"line\": 3, \"column\": 7"
        ),
        "{json}"
    );
    let out = cas_in(&folder, &["check", "main.cas"]);
    assert_eq!(text(&out.stdout), "enemies/goblin.cas, line 3: Cas doesn't know `nope`. A variable is made with its type first, as in `int nope: 0;`.\n1 mistake found.\n".replace('/', std::path::MAIN_SEPARATOR_STR));
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn cas_test_lists_each_test() {
    let folder = fresh_folder("tests");
    std::fs::write(
        folder.join("hero.cas"),
        "module Hero {\n\
         \x20   int hp: 10;\n\
         \x20   method hit(int n) { hp: Maths.max(hp - n, 0); }\n\
         }\n\
         print(\"the game starts\");\n\
         test \"a hero can't go below 0 hp\" {\n\
         \x20   Hero h: new Hero;\n\
         \x20   h.hit(99);\n\
         \x20   assert h.hp == 0;\n\
         }\n\
         test \"a hit takes hp away\" {\n\
         \x20   Hero h: new Hero;\n\
         \x20   h.hit(3);\n\
         \x20   print(\"hp is\", h.hp);\n\
         \x20   assert h.hp == 6;\n\
         }\n\
         test \"time moves in a test\" {\n\
         \x20   wait 1;\n\
         \x20   Save.write(\"t\", 1);\n\
         \x20   assert Save.has(\"t\");\n\
         }\n\
         end\n",
    )
    .unwrap();
    let out = cas_in(&folder, &["test", "hero.cas"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stdout),
        "hero.cas:\n\
         \x20 passed: a hero can't go below 0 hp (line 6)\n\
         \x20 failed: a hit takes hp away (line 11)\n\
         \x20   | hp is 7\n\
         \x20   hero.cas, line 15: `h.hp == 6` should be true here, but h.hp is 7.\n\
         \x20 passed: time moves in a test (line 17)\n\
         \n\
         3 tests: 2 passed, 1 failed.\n"
    );
    // `cas run` leaves tests out, and saves nothing from them.
    let out = cas_in(&folder, &["run", "hero.cas"]);
    assert_eq!(text(&out.stdout), "the game starts\n");
    assert!(!folder.join("saves").exists());

    // A folder: every file with tests, and the ones with mistakes.
    std::fs::create_dir_all(folder.join("more")).unwrap();
    std::fs::write(
        folder.join("more").join("ok.cas"),
        "test \"sums\" { assert 1 + 1 == 2; }\nend\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("more").join("broken.cas"),
        "test \"broken\" { assert nope; }\nend\n",
    )
    .unwrap();
    std::fs::write(folder.join("more").join("plain.cas"), "print(1);\nend\n").unwrap();
    let out = cas_in(&folder, &["test", "more"]);
    assert_eq!(out.status.code(), Some(1));
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(
        text(&out.stdout),
        format!(
            "more{sep}broken.cas:\n\
             \x20 more{sep}broken.cas, line 1: Cas doesn't know `nope`. A variable is made with its type first, as in `int nope: 0;`.\n\
             \x20 Nothing was run.\n\
             more{sep}ok.cas:\n\
             \x20 passed: sums (line 1)\n\
             \n\
             1 test: 1 passed, and 1 file with mistakes didn't run.\n"
        )
    );

    // No tests at all.
    let out = cas_in(&folder, &["test", "more/plain.cas"]);
    assert!(out.status.success());
    assert!(
        text(&out.stdout).contains("No tests here."),
        "{}",
        text(&out.stdout)
    );
    let out = cas_in(&folder, &["test", "--frames", "3", "hero.cas"]);
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn hints_are_shown_by_check_but_dont_stop_anything() {
    let folder = fresh_folder("hints");
    let file = folder.join("main.cas");
    std::fs::write(
        &file,
        "int n: 3;\nloop (int i in n..0) { print(i); }\nend\n",
    )
    .unwrap();
    let file = file.display().to_string();
    let out = cas(&["check", &file]);
    assert!(out.status.success());
    let printed = text(&out.stdout);
    assert!(
        printed.contains("main.cas, line 2: Hint: `n..0` is worked out"),
        "{printed}"
    );
    assert!(
        printed.ends_with(&format!("No mistakes found in {file}.\n")),
        "{printed}"
    );
    let out = cas(&["check", "--json", &file]);
    assert!(out.status.success());
    let json = text(&out.stdout);
    assert!(
        json.starts_with("[\n  {\"kind\": \"hint\", \"file\": "),
        "{json}"
    );
    assert!(json.contains("\"line\": 2, \"column\": 16"), "{json}");
    // Running isn't held up, and shows no hint.
    let out = cas(&["run", &file]);
    assert!(out.status.success());
    assert_eq!(text(&out.stdout), "");
    assert_eq!(text(&out.stderr), "");
}

#[test]
fn hints_for_a_missing_keys_fallback_and_a_private_fields_hints() {
    let folder = fresh_folder("hints-020");
    let file = folder.join("main.cas");
    std::fs::write(
        &file,
        "module Goblin {\n    \n        private int rage: 0 (0..9);\n    \n}\n\
         Array(int) prices: [\"sword\": 10];\nprint(prices[\"pear\"] ?? 0);\nend\n",
    )
    .unwrap();
    let file = file.display().to_string();
    let out = cas(&["check", &file]);
    assert!(out.status.success());
    let printed = text(&out.stdout);
    assert!(
        printed.contains(
            "main.cas, line 3: Hint: `rage` is private, so a Properties panel doesn't show it"
        ),
        "{printed}"
    );
    assert!(
        printed.contains(
            "main.cas, line 7: Hint: `prices[\"pear\"]` stops this piece of code when it's \
             missing: `??` only gives the fallback for an item that holds `nothing`, not for a \
             key that isn't there. Write `prices.get(\"pear\", 0)` to get the fallback either \
             way."
        ),
        "{printed}"
    );
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn without_strict_problems_are_shown_and_the_game_carries_on() {
    let folder = fresh_folder("carries-on");
    let file = folder.join("main.cas");
    std::fs::write(
        &file,
        "int x: nothing;\nmethod hit() { print(x + 1); }\nhit();\nhit();\nprint(\"still here\");\nend\n",
    )
    .unwrap();
    let out = cas(&["run", &file.display().to_string()]);
    // The run still ends with 1, as a problem happened.
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "still here\n");
    let errors = text(&out.stderr);
    assert_eq!(
        errors.matches("line 2: x is nothing").count(),
        1,
        "{errors}"
    );
    assert!(!errors.contains("The program stopped."), "{errors}");
}

#[test]
fn with_strict_a_problem_stops_the_program() {
    let folder = fresh_folder("strict");
    let file = folder.join("main.cas");
    std::fs::write(
        &file,
        "strict;\nint x: nothing;\nmethod hit() { print(x + 1); }\nhit();\nprint(\"never\");\nend\n",
    )
    .unwrap();
    let out = cas(&["run", &file.display().to_string()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    let errors = text(&out.stderr);
    assert!(
        errors.contains("main.cas, line 3: x is nothing"),
        "{errors}"
    );
    assert!(errors.ends_with("The program stopped.\n"), "{errors}");
    // Anywhere but main.cas, `strict;` is a mistake.
    let other = folder.join("other.cas");
    std::fs::write(&other, "strict;\nend\n").unwrap();
    let out = cas(&["check", &other.display().to_string()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stdout).contains("goes only at the top of `main.cas`"));
}

#[test]
fn quit_ends_the_program() {
    let folder = fresh_folder("quit");
    let file = folder.join("main.cas");
    std::fs::write(
        &file,
        "single module Spinner { update { print(\"spin\"); quit; } }\nend\n",
    )
    .unwrap();
    let out = cas(&["run", &file.display().to_string()]);
    assert!(out.status.success());
    assert_eq!(text(&out.stdout), "spin\n");
}

#[test]
fn tests_fail_at_any_problem_and_end_at_quit() {
    let folder = fresh_folder("test-problems");
    let file = folder.join("hero.cas");
    std::fs::write(
        &file,
        "int x: nothing;\nmethod bad() { print(x + 1); }\n\
         test \"a problem in a method fails\" { bad(); print(\"never\"); }\n\
         test \"quit ends a test\" { print(\"bye\"); wait 0.5; quit; }\nend\n",
    )
    .unwrap();
    let out = cas(&["test", &file.display().to_string()]);
    assert_eq!(out.status.code(), Some(1));
    let printed = text(&out.stdout);
    assert!(
        printed.contains("failed: a problem in a method fails (line 3)"),
        "{printed}"
    );
    assert!(printed.contains("line 2: x is nothing"), "{printed}");
    assert!(!printed.contains("never"), "{printed}");
    assert!(
        printed.contains("passed: quit ends a test (line 4)\n    | bye\n"),
        "{printed}"
    );
    assert!(
        printed.ends_with("2 tests: 1 passed, 1 failed.\n"),
        "{printed}"
    );
}

/// `cas` with `input` on standard input.
fn cas_with_input(args: &[&str], input: &str) -> Output {
    use std::io::Write as _;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_cas"))
        .args(args)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cas runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn format_lays_out_files_and_folders() {
    let folder = fresh_folder("format");
    std::fs::create_dir_all(folder.join("inner")).unwrap();
    std::fs::write(folder.join("a.cas"), "int x:1;print(x);\nend").unwrap();
    std::fs::write(folder.join("inner/b.cas"), "print(1);\nend\n").unwrap();
    std::fs::write(folder.join("broken.cas"), "print(1)\nend\n").unwrap();
    let f = folder.to_string_lossy().into_owned();

    // --check lists what would change, and changes nothing.
    let out = cas_in(&folder, &["format", "--check", &f]);
    assert_eq!(out.status.code(), Some(1));
    let printed = text(&out.stdout);
    assert!(printed.contains("a.cas would change."), "{printed}");
    assert!(!printed.contains("b.cas would change."), "{printed}");
    assert!(
        printed.contains("broken.cas has mistakes, so it was left as it is."),
        "{printed}"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("a.cas")).unwrap(),
        "int x:1;print(x);\nend"
    );

    // Without it, files are laid out, and a file with mistakes is left alone.
    let out = cas_in(&folder, &["format", &f]);
    assert_eq!(out.status.code(), Some(1), "the broken file still counts");
    assert_eq!(
        std::fs::read_to_string(folder.join("a.cas")).unwrap(),
        "int x: 1;\nprint(x);\nend\n"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("broken.cas")).unwrap(),
        "print(1)\nend\n"
    );

    // One file that's laid out already.
    let a = folder.join("a.cas").to_string_lossy().into_owned();
    let out = cas_in(&folder, &["format", "--check", &a]);
    assert!(out.status.success());
    assert_eq!(text(&out.stdout), "Every file is laid out already.\n");
}

#[test]
fn format_stdin_writes_the_layout_out() {
    let out = cas_with_input(&["format", "--stdin"], "print( 1 ) ;\nend");
    assert!(out.status.success());
    assert_eq!(text(&out.stdout), "print(1);\nend\n");

    let out = cas_with_input(&["format", "--stdin"], "print(1)\nend");
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = text(&out.stderr);
    assert!(
        err.starts_with("(standard input), line 1: A `;` is missing"),
        "{err}"
    );

    let out = cas(&["format"]);
    assert_eq!(out.status.code(), Some(2));
    let out = cas(&["format", "--stdin", "run/hello.cas"]);
    assert_eq!(out.status.code(), Some(2));
    let out = cas(&["format", "--sideways", "run/hello.cas"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn info_gives_json_for_editors() {
    let out = cas(&["info", "run/hello.cas"]);
    assert!(out.status.success());
    let json = text(&out.stdout);
    assert!(json.starts_with("{\n  \"format\": 1,\n"), "{json}");
    assert!(json.contains("\"file\": \"run/hello.cas\""), "{json}");
    assert!(json.contains("\"tools\": ["), "{json}");

    // --json is allowed, as with `cas check`, and a program with mistakes still gives JSON.
    let out = cas(&["info", "--json", "mistakes/after_end.cas"]);
    assert!(out.status.success());
    assert!(text(&out.stdout).contains("\"kind\": \"mistake\""));

    // --stdin: what's in the editor, not yet saved.
    let out = cas_with_input(
        &["info", "--stdin", "run/hello.cas"],
        "int lives: 3;\nprint(lives);\nend",
    );
    assert!(out.status.success());
    let json = text(&out.stdout);
    assert!(json.contains("\"name\": \"lives\", \"kind\": \"variable\", \"type\": \"int\""));
    assert!(json.contains(
        "{\"file\": \"run/hello.cas\", \"line\": 2, \"column\": 7, \"length\": 5, \"definition\": 0}"
    ));

    let out = cas(&["info"]);
    assert_eq!(out.status.code(), Some(2));
    let out = cas(&["info", "nowhere.cas"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn a_line_after_destroy_self_gets_a_hint() {
    let folder = fresh_folder("hints-021");
    let file = folder.join("main.cas");
    std::fs::write(
        &file,
        "module Goblin {\n    method die() {\n        destroy self;\n        print(\"gone\");\n    \
         }\n}\nend\n",
    )
    .unwrap();
    let file = file.display().to_string();
    let out = cas(&["check", &file]);
    assert!(out.status.success());
    let printed = text(&out.stdout);
    assert!(
        printed.contains(
            "main.cas, line 4: Hint: This line never runs: `destroy self;` above it (line 3) ends \
             this code. Move it above `destroy self;`, or take it out."
        ),
        "{printed}"
    );
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn saving_a_module_names_the_fields_it_leaves_out() {
    let folder = fresh_folder("hints-022");
    let file = folder.join("main.cas");
    std::fs::write(
        &file,
        "module Goblin { }\nassembly Door {\n    \n        Goblin owner: nothing;\n    \n}\n\
         assembly Hero {\n    \n        int hp: 3;\n        Goblin target: nothing;\n        \
         Array(Goblin) foes: [];\n        Door front;\n    \n}\nHero h: new Hero;\n\
         Save.write(\"hero\", h);\nend\n",
    )
    .unwrap();
    let file = file.display().to_string();
    let out = cas(&["check", &file]);
    assert!(out.status.success());
    let printed = text(&out.stdout);
    assert!(
        printed.contains(
            "main.cas, line 16: Hint: `target`, `front.owner` and `foes` hold other modules, so \
             they aren't saved: `target` and `front.owner` come back as nothing, and `foes` comes \
             back empty."
        ),
        "{printed}"
    );
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_module_read_from_an_older_save_gets_its_new_fields_starting_values() {
    let folder = fresh_folder("saves-022");
    let file = folder.join("main.cas");
    let before = "module Hero {\n    \n        int hp: 3;\n        int gone: 1;\n    \n}\n\
                  Hero h: new Hero { hp: 7 };\nSave.write(\"hero\", h);\nend\n";
    std::fs::write(&file, before).unwrap();
    let file_name = file.display().to_string();
    let out = cas(&["run", &file_name]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let saved = std::fs::read_to_string(folder.join("saves").join("hero.json")).unwrap();
    assert!(saved.contains("\"module\": \"Hero\""), "{saved}");
    // The module gains a field and loses one: the new one starts as written, the old one is
    // left out, quietly.
    let after = "module Hero {\n    \n        int hp: 3;\n        string name: \"Bo\";\n    \n\
                 }\nHero h: Save.read(\"hero\");\nprint(h.hp, h.name);\nend\n";
    std::fs::write(&file, after).unwrap();
    let out = cas(&["run", &file_name]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "7 Bo\n");
    let _ = std::fs::remove_dir_all(&folder);
}

/// A game with a library in its `libraries/` folder (0.25): `cas test` and `cas format` on
/// the game's folder go through the library's files too, each checked as part of the game,
/// `cas check` on a library's own file finds the game around it, and a library's `strict;`
/// is a hint.
#[test]
fn libraries_work_with_test_format_and_check() {
    let folder = fresh_folder("libraries");
    let kit = folder.join("libraries").join("kit");
    std::fs::create_dir_all(kit.join("parts")).unwrap();
    std::fs::write(
        folder.join("main.cas"),
        "import twice from \"kit\";\nprint(twice(2));\nend\n",
    )
    .unwrap();
    std::fs::write(
        kit.join("main.cas"),
        "strict;\nimport half from \"parts/half\";\nexport method int twice(int n) { return n * 2; }\n\ntest \"twice doubles\" {\n    assert twice(3) == 6;\n    assert half(6) == 3;\n}\nend\n",
    )
    .unwrap();
    std::fs::write(
        kit.join("parts").join("half.cas"),
        "export method int half(int n) {\n    return (n / 2).floor();\n}\nend\n",
    )
    .unwrap();
    let out = cas_in(&folder, &["run", "main.cas"]);
    assert_eq!(text(&out.stdout), "4\n", "{}", text(&out.stderr));
    let out = cas_in(&folder, &["test", "."]);
    let shown = text(&out.stdout);
    assert!(shown.contains("passed: twice doubles"), "{shown}");
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let out = cas_in(&folder, &["format", "."]);
    let shown = text(&out.stdout);
    assert!(shown.contains("main.cas laid out."), "{shown}");
    let laid = std::fs::read_to_string(kit.join("main.cas")).unwrap();
    assert!(
        laid.contains("export method int twice(int n) {\n    return n * 2;\n}"),
        "{laid}"
    );
    let part = kit.join("parts").join("half.cas").display().to_string();
    let out = cas_in(&folder, &["check", &part]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let out = cas_in(&folder, &["check", "main.cas"]);
    assert!(
        text(&out.stdout).contains("Hint: `strict;` in a library has no effect"),
        "{}",
        text(&out.stdout)
    );
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn warnings_are_shown_but_stop_nothing_and_fail_nothing() {
    // `cas run`: on the error output, with its file and line, and the run still ends with 0.
    let folder = fresh_folder("warnings");
    let file = folder.join("main.cas");
    std::fs::write(
        &file,
        "data Item { int price; }\nItem a: Json.read('\\{\"price\": \"ten\"\\}');\nprint(a);\nend\n",
    )
    .unwrap();
    let out = cas(&["run", &file.display().to_string()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "nothing\n");
    assert_eq!(
        text(&out.stderr),
        format!(
            "{}, line 2: Warning: Json.read gave nothing: `price` should be a whole number \
             (int), but the text has \"ten\". Check the text, or ask `is a != nothing?` before \
             using it.\n",
            file.display()
        )
    );
    // `cas test`: shown with the test's output, and the test still passes.
    std::fs::write(
        folder.join("main.cas"),
        "data Item { int price; }\ntest \"reads\" {\n    print(\"before\");\n    Item a: Json.read('[1]');\n    assert a == nothing;\n}\nend\n",
    )
    .unwrap();
    let out = cas_in(&folder, &["test", "main.cas"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let shown = text(&out.stdout);
    assert!(
        shown.contains(
            "  passed: reads (line 2)\n    | before\n    main.cas, line 4: Warning: Json.read gave \
             nothing: the text should be an object of an `Item`'s values, but it has a list, \
             `[…]`."
        ),
        "{shown}"
    );
    assert!(shown.contains("1 test: 1 passed."), "{shown}");
    let _ = std::fs::remove_dir_all(&folder);
}
