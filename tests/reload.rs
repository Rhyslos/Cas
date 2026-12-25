//! Changing a program's code while it runs (`cas run --reload`, and `reload` in
//! `cas run --debug`), driven as an editor drives it: messages sent on standard input, and
//! Cas's replies read from standard output (docs/reload-json.md). Each program in
//! `tests/reload` sits beside `name.after.cas`, the code it's changed to; the new code is sent as
//! an unsaved file, so nothing on the disk changes.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use cas::debug::json::{parse, text, Json};

struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    /// Each line the program printed so far.
    printed: Vec<String>,
    heard: Vec<Json>,
}

fn tests_folder() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

impl Session {
    /// Starts `cas run` with `options` on a file in `tests`.
    fn new(options: &[&str], file: &str) -> Session {
        let mut args = vec!["run"];
        args.extend(options);
        args.push(file);
        let mut child = Command::new(env!("CARGO_BIN_EXE_cas"))
            .args(&args)
            .current_dir(tests_folder())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("cas runs");
        let stdout = child.stdout.take().unwrap();
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let stdin = child.stdin.take();
        let mut session = Session {
            child,
            stdin,
            lines,
            printed: Vec::new(),
            heard: Vec::new(),
        };
        let ready = session.until("ready");
        assert_eq!(ready.get("format").and_then(Json::count), Some(1));
        session
    }

    /// `cas run --reload` on a file in `tests`, started.
    fn reloading(file: &str) -> Session {
        let mut session = Session::new(&["--reload"], file);
        session.send(r#"{"command": "start"}"#);
        session.until("started");
        session
    }

    fn send(&mut self, message: &str) {
        let stdin = self.stdin.as_mut().expect("still talking");
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    fn next(&mut self) -> Json {
        let line = self
            .lines
            .recv_timeout(Duration::from_secs(60))
            .unwrap_or_else(|_| panic!("Cas said nothing more; heard {:?}", self.heard));
        let json = parse(&line).unwrap_or_else(|e| panic!("not JSON ({e}): {line}"));
        if event(&json) == "output" {
            let printed = json.get("text").and_then(Json::text).unwrap();
            self.printed.extend(printed.lines().map(str::to_string));
        }
        self.heard.push(json.clone());
        json
    }

    fn until(&mut self, wanted: &str) -> Json {
        loop {
            let json = self.next();
            if event(&json) == wanted {
                return json;
            }
            assert!(
                event(&json) != "ended" || wanted == "ended",
                "the program ended while waiting for {wanted}: {:?}",
                self.heard
            );
        }
    }

    /// Waits until the program has printed `count` lines starting with `start`.
    fn printed_until(&mut self, start: &str, count: usize) {
        while self.printed.iter().filter(|l| l.starts_with(start)).count() < count {
            let json = self.next();
            assert!(
                event(&json) != "ended",
                "the program ended before printing {start}: {:?}",
                self.printed
            );
        }
    }

    /// Asks for a reload with `file` (in `tests`) given the text of `after` (in `tests`),
    /// unsaved.
    fn reload(&mut self, file: &str, after: &str) {
        let new = std::fs::read_to_string(tests_folder().join(after)).unwrap();
        self.reload_text(file, &new);
    }

    fn reload_text(&mut self, file: &str, new: &str) {
        self.send(&format!(
            r#"{{"command": "reload", "id": 1, "files": {{{}: {}}}}}"#,
            text(file),
            text(new)
        ));
    }

    /// Stops the program, giving back how it ended.
    fn stop(mut self) -> (Json, Session) {
        self.send(r#"{"command": "stop"}"#);
        let ended = self.until("ended");
        drop(self.stdin.take());
        let _ = self.child.wait();
        (ended, self)
    }
}

fn event(json: &Json) -> &str {
    json.get("event").and_then(Json::text).unwrap_or("")
}

/// The messages of a list in `reloaded` (`changed`, `kept`, `reset` or `dropped`).
fn messages(reloaded: &Json, list: &str) -> Vec<String> {
    reloaded
        .get(list)
        .and_then(Json::list)
        .unwrap_or_else(|| panic!("no {list} in {reloaded:?}"))
        .iter()
        .map(|e| e.get("message").and_then(Json::text).unwrap().to_string())
        .collect()
}

fn has(list: &[String], part: &str) -> bool {
    list.iter().any(|m| m.contains(part))
}

/// The number at the end of a printed line: `old 3` is 3.
fn number(line: &str) -> i64 {
    line.rsplit(' ').next().unwrap().parse().unwrap()
}

#[test]
fn a_changed_method_runs_with_the_values_kept() {
    let mut s = Session::reloading("reload/counter.cas");
    s.printed_until("old", 3);
    s.reload("reload/counter.cas", "reload/counter.after.cas");
    let reloaded = s.until("reloaded");
    assert!(
        has(
            &messages(&reloaded, "changed"),
            "`Counter.tick` changed: from now on, it runs the new code."
        ),
        "{reloaded:?}"
    );
    assert!(has(&messages(&reloaded, "kept"), "`c` kept its value."));
    let message = reloaded.get("message").and_then(Json::text).unwrap();
    assert!(
        message.starts_with("The new code is in: 1 changed."),
        "{message}"
    );
    s.printed_until("new", 3);
    let (ended, s) = s.stop();
    assert_eq!(ended.get("stopped").and_then(Json::as_bool), Some(true));
    // The count goes on from where it was: 1, 2, 3 … then 10 more each time.
    let mut last = 0;
    for line in &s.printed {
        let n = number(line);
        let step = if line.starts_with("old") { 1 } else { 10 };
        assert_eq!(n, last + step, "{:?}", s.printed);
        last = n;
    }
}

#[test]
fn a_new_lock_is_ready_for_new_fields_and_single_modules() {
    let mut s = Session::reloading("reload/locks.cas");
    s.printed_until("old", 1);
    s.reload("reload/locks.cas", "reload/locks.after.cas");
    s.until("reloaded");
    s.printed_until("new", 1);
    let (_, s) = s.stop();
    assert!(s.printed.iter().any(|l| l == "chest 42"), "{:?}", s.printed);
    assert!(s.printed.iter().any(|l| l == "new 41"), "{:?}", s.printed);
}

#[test]
fn fields_added_taken_out_and_changed_in_type() {
    let mut s = Session::reloading("reload/fields.cas");
    s.printed_until("old", 2);
    s.reload("reload/fields.cas", "reload/fields.after.cas");
    let reloaded = s.until("reloaded");
    let changed = messages(&reloaded, "changed");
    assert!(
        has(
            &changed,
            "`Goblin.speed` is new: the 1 Goblin module made so far was given its starting value."
        ),
        "{changed:?}"
    );
    assert!(has(
        &changed,
        "`lives` is new, and was given its starting value."
    ));
    assert!(has(
        &messages(&reloaded, "reset"),
        "`Goblin.hp` is a float now, so the 1 Goblin module made so far was given its starting \
         value again."
    ));
    assert!(has(
        &messages(&reloaded, "dropped"),
        "`Goblin.name` was taken out of the 1 Goblin module made so far."
    ));
    assert!(has(
        &messages(&reloaded, "kept"),
        "`score` kept its value. Its new starting value is only used when the program starts \
         again."
    ));
    s.printed_until("new", 1);
    let (_, s) = s.stop();
    let first_new = s.printed.iter().find(|l| l.starts_with("new")).unwrap();
    // hp starts again as a float, speed and lives get theirs, score keeps 7.
    assert_eq!(first_new, "new 2.5 4 7 3");
    assert!(s
        .printed
        .iter()
        .all(|l| l == "old 10 Grub" || l == "new 2.5 4 7 3"));
}

#[test]
fn options_taken_out_of_a_state_go_back_to_the_first() {
    let mut s = Session::reloading("reload/states.cas");
    s.printed_until("old", 1);
    s.reload("reload/states.cas", "reload/states.after.cas");
    let reloaded = s.until("reloaded");
    let reset = messages(&reloaded, "reset");
    assert!(
        has(
            &reset,
            "`Mood.Sleepy` was taken out, so the 1 module in it went back to `Mood.Calm`, the \
             first option."
        ),
        "{reset:?}"
    );
    assert!(has(
        &reset,
        "`Mood.Sleepy` was taken out, so the 1 value holding it went back to `Mood.Calm`"
    ));
    assert!(has(
        &messages(&reloaded, "changed"),
        "`Mood` changed: Sleepy taken out."
    ));
    s.printed_until("new", 1);
    let (_, s) = s.stop();
    // `enter` runs as the cat comes into its new option, before it prints again.
    let at = s.printed.iter().position(|l| l == "enter Calm").unwrap();
    assert_eq!(s.printed[at + 1], "new Calm Calm Angry", "{:?}", s.printed);
}

#[test]
fn new_code_with_mistakes_leaves_the_old_code_running() {
    let mut s = Session::reloading("reload/counter.cas");
    s.printed_until("old", 1);
    s.reload_text("reload/counter.cas", "int x: \"no\";\nend\n");
    let mistakes = s.until("reloadMistakes");
    assert_eq!(mistakes.get("id").and_then(Json::count), Some(1));
    let list = mistakes.get("mistakes").and_then(Json::list).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].get("line").and_then(Json::count), Some(1));
    assert_eq!(
        mistakes.get("message").and_then(Json::text),
        Some(
            "The new code has 1 mistake, so the game goes on with the code it had. Put it \
             right, then reload again."
        )
    );
    let before = s.printed.len();
    s.printed_until("old", before + 2);
    let (_, s) = s.stop();
    assert!(s.printed.iter().all(|l| l.starts_with("old")));
    assert!(s.heard.iter().all(|m| event(m) != "reloaded"));
}

#[test]
fn waiting_code_finishes_the_old_code_and_calls_the_new() {
    let mut s = Session::reloading("reload/waiting.cas");
    s.printed_until("walk starts", 1);
    s.reload("reload/waiting.cas", "reload/waiting.after.cas");
    let reloaded = s.until("reloaded");
    assert!(has(
        &messages(&reloaded, "changed"),
        "`speed` changed: from now on, it runs the new code."
    ));
    s.printed_until("walk ends", 1);
    s.printed_until("tick 2", 1);
    let (_, s) = s.stop();
    // The walk under way goes on with the code it started with, calling the new `speed`; the
    // top of the file doesn't run again, so no new walk starts.
    assert!(
        s.printed.contains(&"walk ends 2".to_string()),
        "{:?}",
        s.printed
    );
    assert!(!s.printed.iter().any(|l| l.starts_with("a new walk")));
    // The `every` timer's block is the old one, but it calls the new `speed` too.
    let first = s.printed.iter().position(|l| l == "tick 2").unwrap();
    assert!(s.printed[first..]
        .iter()
        .all(|l| l == "tick 2" || l == "walk ends 2"));
}

#[test]
fn reloading_while_paused_waits_for_the_frame_to_end() {
    let mut s = Session::new(
        &["--debug", "--step", "0.1", "--frames", "8"],
        "reload/paused.cas",
    );
    s.send(r#"{"command": "setBreakpoints", "file": "reload/paused.cas", "lines": [4]}"#);
    s.until("breakpoints");
    s.send(r#"{"command": "start"}"#);
    s.until("paused");
    s.reload("reload/paused.cas", "reload/paused.after.cas");
    let waiting = s.until("reloadWaiting");
    assert_eq!(waiting.get("id").and_then(Json::count), Some(1));
    s.send(r#"{"command": "continue"}"#);
    // The breakpoint is put on the new code's line: line 4 is blank now, so it's on 5.
    let placed = s.until("breakpoints");
    let lines = placed.get("lines").and_then(Json::list).unwrap();
    assert_eq!(lines[0].get("line").and_then(Json::count), Some(4));
    assert_eq!(lines[0].get("at").and_then(Json::count), Some(5));
    s.until("reloaded");
    let paused = s.until("paused");
    assert_eq!(paused.get("line").and_then(Json::count), Some(5));
    assert_eq!(
        paused
            .get("frames")
            .and_then(Json::list)
            .and_then(|f| f[0].get("name"))
            .and_then(Json::text),
        Some("Goblin.tick")
    );
    s.send(r#"{"command": "setBreakpoints", "file": "reload/paused.cas", "lines": []}"#);
    s.until("breakpoints");
    s.send(r#"{"command": "continue"}"#);
    let ended = s.until("ended");
    assert_eq!(ended.get("code").and_then(Json::count), Some(0));
    // The frame paused in finished with the old code; the next ones ran the new, from 11.
    assert_eq!(
        s.printed,
        ["old 11", "new 16", "new 21", "new 26", "new 31", "new 36", "new 41", "new 46"]
    );
}

#[test]
fn imported_files_are_reloaded_too() {
    let mut s = Session::reloading("reload/project/main.cas");
    s.printed_until("old", 2);
    // The editor names the file by its path from where Cas runs.
    s.reload("reload/project/enemies.cas", "reload/enemies.after.cas");
    let reloaded = s.until("reloaded");
    assert!(
        has(
            &messages(&reloaded, "dropped"),
            "`Ghost` was taken out, so the 1 made from it was destroyed."
        ),
        "{reloaded:?}"
    );
    let changed = reloaded.get("changed").and_then(Json::list).unwrap();
    let hello = changed
        .iter()
        .find(|e| e.get("name").and_then(Json::text) == Some("hello"))
        .unwrap();
    assert!(hello
        .get("file")
        .and_then(Json::text)
        .unwrap()
        .ends_with("enemies.cas"));
    s.printed_until("new", 2);
    s.printed_until("hello from now", 1);
    let (_, s) = s.stop();
    // A method at the top of a file, linked to an event, is linked as its new self.
    let first = s.printed.iter().position(|l| l.starts_with("new")).unwrap();
    assert!(s.printed[first..]
        .iter()
        .all(|l| l.starts_with("new") || l == "hello from now"));
    let last_old = number(
        s.printed[..first]
            .iter()
            .rev()
            .find(|l| l.starts_with("old"))
            .unwrap(),
    );
    assert_eq!(s.printed[first], format!("new {} true", last_old + 1));
}

#[test]
fn reload_answers_plainly_what_it_cannot_do() {
    let mut s = Session::new(&["--reload"], "reload/counter.cas");
    s.send(r#"{"command": "reload"}"#);
    let error = s.until("error");
    assert!(error
        .get("message")
        .and_then(Json::text)
        .unwrap()
        .starts_with("The program hasn't started yet"));
    s.send(r#"{"command": "start"}"#);
    s.until("started");
    s.send(r#"{"command": "pause", "id": 5}"#);
    let error = s.until("error");
    assert_eq!(error.get("id").and_then(Json::count), Some(5));
    assert!(error
        .get("message")
        .and_then(Json::text)
        .unwrap()
        .contains("works only with the debugger: start Cas with `cas run --debug`"));
    s.send(r#"{"command": "reload", "files": [1]}"#);
    let error = s.until("error");
    assert!(error
        .get("message")
        .and_then(Json::text)
        .unwrap()
        .contains("\"files\" holds the files not saved yet"));
    s.send(r#"{"command": "reload", "files": {"reload/counter.cas": 3}}"#);
    let error = s.until("error");
    assert!(error
        .get("message")
        .and_then(Json::text)
        .unwrap()
        .contains("isn't one"));
    // With no files given, every file is read from the disk again: nothing changed.
    s.send(r#"{"command": "reload"}"#);
    let reloaded = s.until("reloaded");
    assert_eq!(
        reloaded.get("message").and_then(Json::text),
        Some("The new code is in. Nothing changed that the running game uses, so it goes on as it was.")
    );
    let (ended, _) = s.stop();
    assert_eq!(ended.get("code").and_then(Json::count), Some(0));
}

/// A small random number maker, from a fixed seed, so a failure repeats.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn chance(&mut self, in_ten: usize) -> bool {
        self.below(10) < in_ten
    }
}

/// A random program: a module with random fields, a state with random options, methods and
/// variables at the top, all printed every frame. Sometimes it's broken.
fn random_program(r: &mut Random) -> String {
    let types = [
        ("int", "3"),
        ("float", "1.5"),
        ("string", "\"a\""),
        ("bool", "true"),
    ];
    let options = ["Calm", "Angry", "Sleepy", "Busy"];
    let mut chosen: Vec<&str> = options.iter().copied().filter(|_| r.chance(6)).collect();
    if chosen.is_empty() {
        chosen.push("Calm");
    }
    let mut p = format!("state Mood = [{}];\n", chosen.join(", "));
    if r.chance(3) {
        p.push_str("data Item { int weight; }\n");
    }
    p.push_str("module Goblin {\n    \n");
    let mut shown = Vec::new();
    for name in ["hp", "mana", "speed", "tag"] {
        if r.chance(6) {
            let (ty, value) = types[r.below(types.len())];
            p.push_str(&format!("        {ty} {name}: {value};\n"));
            shown.push(name);
        }
    }
    if r.chance(7) {
        let first = chosen[r.below(chosen.len())];
        p.push_str(&format!("        state: Mood.{first};\n"));
        shown.push("state");
    }
    p.push_str("    \n");
    p.push_str(&format!(
        "    method tick() {{ print({}); }}\n",
        if shown.is_empty() {
            "\"tick\"".to_string()
        } else {
            shown.join(", ")
        }
    ));
    if r.chance(5) {
        p.push_str("    update { }\n");
    }
    if r.chance(3) {
        p.push_str(&format!(
            "    enter {} {{ print(\"enter\"); }}\n",
            chosen[0]
        ));
    }
    p.push_str("}\n");
    if r.chance(5) {
        p.push_str("module Ghost { int n: 0; update { n +: 1; } }\nGhost ghost: new Ghost;\n");
    }
    let (ty, value) = types[r.below(types.len())];
    p.push_str(&format!("{ty} score: {value};\n"));
    if r.chance(5) {
        p.push_str(&format!("Mood mood: Mood.{};\n", chosen[chosen.len() - 1]));
    }
    p.push_str("Goblin g: new Goblin;\nevery 0.01 { g.tick(); }\n");
    if r.chance(2) {
        // Broken: a mistake somewhere.
        let broken = [
            "int x: \"no\";\n",
            "g.nothere();\n",
            "print(;\n",
            "Goblin h: 3;\n",
        ];
        p.push_str(broken[r.below(broken.len())]);
    }
    p.push_str("end\n");
    p
}

/// Random changes reloaded one after another never crash Cas: each is reloaded or turned
/// down with its mistakes, the game goes on, and every problem shown is a plain one.
#[test]
fn random_edits_and_reloads_never_crash() {
    let file = "reload/counter.cas";
    let mut r = Random(0x5eed_1234_abcd);
    let mut s = Session::reloading(file);
    let mut answered = 0;
    for _ in 0..40 {
        let program = random_program(&mut r);
        s.reload_text(file, &program);
        loop {
            let json = s.next();
            match event(&json) {
                "reloaded" | "reloadMistakes" => break,
                "ended" | "error" => panic!("{json:?} after reloading:\n{program}"),
                _ => {}
            }
        }
        answered += 1;
    }
    assert_eq!(answered, 40);
    let (ended, s) = s.stop();
    assert_eq!(ended.get("stopped").and_then(Json::as_bool), Some(true));
    for m in &s.heard {
        if event(m) == "problem" {
            let message = m.get("message").and_then(Json::text).unwrap();
            assert!(
                !message.contains("attempt to") && !message.contains("nil value"),
                "not a plain message: {message}"
            );
        }
    }
    let reloads = s.heard.iter().filter(|m| event(m) == "reloaded").count();
    assert!(reloads > 5, "too few reloads went in: {reloads}");
}

#[test]
fn static_fields_keep_their_values_and_new_ones_start() {
    let mut s = Session::reloading("reload/statics.cas");
    s.printed_until("old", 3);
    s.reload("reload/statics.cas", "reload/statics.after.cas");
    let reloaded = s.until("reloaded");
    assert!(
        has(
            &messages(&reloaded, "kept"),
            "`Goblin.count` kept its value. Its new starting value is only used when the program \
             starts again."
        ),
        "{reloaded:?}"
    );
    let changed = messages(&reloaded, "changed");
    assert!(
        has(
            &changed,
            "`Goblin.wave` is new, and was given its starting value."
        ),
        "{changed:?}"
    );
    assert!(has(
        &changed,
        "`Troll.made` is new, and was given its starting value."
    ));
    assert!(has(
        &messages(&reloaded, "reset"),
        "`Goblin.tag` is a float now, so it was given its starting value again."
    ));
    assert!(has(
        &messages(&reloaded, "dropped"),
        "`Goblin.gone` was taken out, so its value is gone."
    ));
    s.printed_until("new", 2);
    let (_, s) = s.stop();
    // The count goes on from where it was, one more each tick, across the reload.
    let counts: Vec<i64> = s
        .printed
        .iter()
        .map(|l| l.split(' ').nth(1).unwrap().parse().unwrap())
        .collect();
    assert!(
        counts.windows(2).all(|w| w[1] == w[0] + 1),
        "{:?}",
        s.printed
    );
    let first_new = s.printed.iter().find(|l| l.starts_with("new")).unwrap();
    assert!(first_new.ends_with(" 0.5 3 7"), "{first_new}");
}

#[test]
fn a_module_given_an_ability_has_it_at_once_and_one_that_no_longer_keeps_it_is_turned_down() {
    let mut s = Session::reloading("reload/abilities.cas");
    s.printed_until("old", 2);
    s.reload("reload/abilities.cas", "reload/abilities.after.cas");
    s.until("reloaded");
    s.printed_until("new", 3);
    // A module that says `can Hittable` but no longer has `hit`: a mistake, so the game goes
    // on with the code it had.
    let broken = std::fs::read_to_string(tests_folder().join("reload/abilities.after.cas"))
        .unwrap()
        .replace(
            "    method hit(int damage) {\n        size -: damage;\n    }\n",
            "",
        );
    s.reload_text("reload/abilities.cas", &broken);
    let mistakes = s.until("reloadMistakes");
    let list = mistakes.get("mistakes").and_then(Json::list).unwrap();
    assert_eq!(list.len(), 1, "{mistakes:?}");
    assert!(
        list[0]
            .get("message")
            .and_then(Json::text)
            .unwrap()
            .starts_with("`Rock` can `Hittable`, so it needs this method"),
        "{mistakes:?}"
    );
    let before = s.printed.len();
    s.printed_until("new", before + 2);
    let (_, s) = s.stop();
    // Once reloaded, the rock is hit too, every tick, as the crate is.
    let sizes: Vec<i64> = s
        .printed
        .iter()
        .filter(|l| l.starts_with("new"))
        .map(|l| l.split(' ').nth(2).unwrap().parse().unwrap())
        .collect();
    assert!(
        sizes.windows(2).all(|w| w[1] == w[0] - 1),
        "{:?}",
        s.printed
    );
    assert!(s
        .printed
        .iter()
        .filter(|l| l.starts_with("old"))
        .all(|l| l.ends_with(" 3")));
}

/// A library's file (0.25) changed while the game runs: the module filled in from it
/// (`Counter(int)`) takes the new code, keeping its values.
#[test]
fn a_librarys_files_are_reloaded_too() {
    let mut s = Session::reloading("reload/library/main.cas");
    s.printed_until("old", 2);
    s.reload(
        "reload/library/libraries/kit/main.cas",
        "reload/kit.after.cas",
    );
    s.until("reloaded");
    s.printed_until("new", 2);
    let (_, s) = s.stop();
    let first = s.printed.iter().position(|l| l.starts_with("new")).unwrap();
    let last_old = number(s.printed[first - 1].as_str());
    assert_eq!(
        number(s.printed[first].as_str()),
        last_old + 1,
        "{:?}",
        s.printed
    );
}
