//! `cas run --debug`, driven as an editor drives it: messages sent on standard input, and
//! Cas's replies read from standard output (docs/debug-json.md). The programs are in
//! `tests/debug`.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use cas::debug::json::{parse, Json};

/// A debugging session with `cas run --debug`.
struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    /// What the program printed so far.
    printed: String,
    /// Every message heard so far, in order.
    heard: Vec<Json>,
}

impl Session {
    /// Starts `cas run --debug` on a file in `tests`, with a fixed frame length unless `real`.
    fn new(file: &str, real: bool) -> Session {
        Session::with(
            file,
            if real {
                &[]
            } else {
                &["--step", "0.1", "--frames", "20"]
            },
        )
    }

    fn with(file: &str, options: &[&str]) -> Session {
        let mut args = vec!["run", "--debug"];
        args.extend(options);
        args.push(file);
        let mut child = Command::new(env!("CARGO_BIN_EXE_cas"))
            .args(&args)
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"))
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
            printed: String::new(),
            heard: Vec::new(),
        };
        let ready = session.until("ready");
        assert_eq!(ready.get("format").and_then(Json::count), Some(1));
        session
    }

    fn send(&mut self, message: &str) {
        let stdin = self.stdin.as_mut().expect("still talking");
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    /// The next message from Cas.
    fn next(&mut self) -> Json {
        let line = self
            .lines
            .recv_timeout(Duration::from_secs(60))
            .unwrap_or_else(|_| panic!("Cas said nothing more; heard {:?}", self.heard));
        let json = parse(&line).unwrap_or_else(|e| panic!("not JSON ({e}): {line}"));
        if event(&json) == "output" {
            self.printed
                .push_str(json.get("text").and_then(Json::text).unwrap());
        }
        self.heard.push(json.clone());
        json
    }

    /// Messages until one of this event, which it gives back.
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

    fn breakpoints(&mut self, file: &str, lines: &[usize]) -> Json {
        let lines: Vec<String> = lines.iter().map(usize::to_string).collect();
        self.send(&format!(
            r#"{{"command": "setBreakpoints", "file": "{file}", "lines": [{}]}}"#,
            lines.join(", ")
        ));
        self.until("breakpoints")
    }

    fn start(&mut self) {
        self.send(r#"{"command": "start"}"#);
        self.until("started");
    }

    /// Sends a command that makes the program go on, then waits for it to pause again.
    fn go(&mut self, command: &str) -> Json {
        self.send(&format!(r#"{{"command": "{command}"}}"#));
        self.until("paused")
    }

    fn values(&mut self, frame: Option<usize>) -> Json {
        let frame = frame.map_or("null".to_string(), |f| f.to_string());
        self.send(&format!(r#"{{"command": "values", "frame": {frame}}}"#));
        self.until("values")
    }

    /// Lets the program run to its end, giving back its exit code.
    fn finish(mut self) -> (Json, Session) {
        let ended = loop {
            self.send(r#"{"command": "continue"}"#);
            let next = loop {
                let json = self.next();
                if matches!(event(&json), "paused" | "ended") {
                    break json;
                }
            };
            if event(&next) == "ended" {
                break next;
            }
        };
        drop(self.stdin.take());
        let status = self.child.wait().unwrap();
        assert_eq!(
            status.code(),
            ended.get("code").and_then(Json::count).map(|c| c as i32)
        );
        (ended, self)
    }
}

fn event(json: &Json) -> &str {
    json.get("event").and_then(Json::text).unwrap_or_default()
}

fn line(json: &Json) -> usize {
    json.get("line").and_then(Json::count).unwrap()
}

fn text<'a>(json: &'a Json, key: &str) -> &'a str {
    json.get(key).and_then(Json::text).unwrap_or_default()
}

/// The frames of a `paused` message, each as (name, file ending, line).
fn frames(paused: &Json) -> Vec<(String, String, usize)> {
    paused
        .get("frames")
        .and_then(Json::list)
        .unwrap()
        .iter()
        .map(|f| {
            let file = text(f, "file").replace('\\', "/");
            let file = file.rsplit('/').next().unwrap().to_string();
            (text(f, "name").to_string(), file, line(f))
        })
        .collect()
}

/// A scope's values from a `values` message, each as (name, type, value).
fn scope(values: &Json, name: &str) -> Vec<(String, String, String)> {
    values
        .get("scopes")
        .and_then(Json::list)
        .unwrap()
        .iter()
        .find(|s| text(s, "name") == name)
        .map(|s| s.get("values").and_then(Json::list).unwrap().to_vec())
        .unwrap_or_default()
        .iter()
        .map(|v| {
            (
                text(v, "name").to_string(),
                text(v, "type").to_string(),
                text(v, "value").to_string(),
            )
        })
        .collect()
}

fn found(values: &Json, scope_name: &str, name: &str) -> Json {
    values
        .get("scopes")
        .and_then(Json::list)
        .unwrap()
        .iter()
        .find(|s| text(s, "name") == scope_name)
        .and_then(|s| s.get("values").and_then(Json::list))
        .and_then(|vs| vs.iter().find(|v| text(v, "name") == name).cloned())
        .unwrap_or_else(|| panic!("no {name} in {scope_name}: {values:?}"))
}

fn named(list: &[(String, String, String)], name: &str) -> (String, String) {
    let (_, ty, value) = list
        .iter()
        .find(|(n, _, _)| n == name)
        .unwrap_or_else(|| panic!("no {name} in {list:?}"));
    (ty.clone(), value.clone())
}

#[test]
fn a_breakpoint_in_a_method_pauses_with_the_stack_in_cas_terms() {
    let mut s = Session::new("debug/goblin.cas", false);
    let placed = s.breakpoints("debug/goblin.cas", &[9]);
    assert_eq!(
        placed.get("lines").unwrap().list().unwrap()[0]
            .get("at")
            .and_then(Json::count),
        Some(9)
    );
    s.start();
    let paused = s.until("paused");
    assert_eq!(text(&paused, "reason"), "breakpoint");
    assert_eq!(line(&paused), 9);
    assert_eq!(
        frames(&paused),
        vec![
            ("Goblin.hit".to_string(), "goblin.cas".to_string(), 9),
            (
                "the top of the file".to_string(),
                "goblin.cas".to_string(),
                25
            ),
        ]
    );
    let values = s.values(Some(0));
    assert_eq!(
        scope(&values, "variables"),
        vec![("damage".into(), "int".into(), "3".into())]
    );
    let this = scope(&values, "this");
    assert_eq!(named(&this, "hp"), ("int".into(), "10".into()));
    assert_eq!(named(&this, "speed"), ("float".into(), "1.5".into()));
    assert_eq!(named(&this, "state"), ("Mood".into(), "Calm".into()));
    assert_eq!(
        named(&this, "stateOrigin"),
        ("nothing".into(), "nothing".into())
    );
    let top = scope(&values, "top");
    assert_eq!(named(&top, "a"), ("int".into(), "4".into()));
    assert_eq!(
        named(&top, "g"),
        (
            "Goblin".into(),
            "Goblin { state: Calm, hp: 10, speed: 1.5 }".into()
        )
    );
    // The goblin can be looked inside.
    let g = found(&values, "top", "g");
    let reference = g.get("ref").and_then(Json::count).unwrap();
    s.send(&format!(
        r#"{{"command": "expand", "ref": {reference}, "id": "g"}}"#
    ));
    let inside = s.until("values");
    assert_eq!(text(&inside, "id"), "g");
    assert_eq!(inside.get("total").and_then(Json::count), Some(5));
    let names: Vec<&str> = inside
        .get("values")
        .and_then(Json::list)
        .unwrap()
        .iter()
        .map(|v| text(v, "name"))
        .collect();
    assert_eq!(names, ["state", "stateTime", "stateOrigin", "hp", "speed"]);
    let (ended, s) = s.finish();
    assert_eq!(ended.get("code").and_then(Json::count), Some(0));
    assert_eq!(s.printed, "a is 4\n");
}

#[test]
fn stepping_into_over_and_out() {
    let mut s = Session::new("debug/goblin.cas", false);
    s.breakpoints("debug/goblin.cas", &[24]);
    s.start();
    let paused = s.until("paused");
    assert_eq!(line(&paused), 24);
    // Into `twice`.
    let paused = s.go("stepInto");
    assert_eq!(text(&paused, "reason"), "step");
    assert_eq!(
        frames(&paused)[0],
        ("twice".into(), "goblin.cas".into(), 20)
    );
    assert_eq!(frames(&paused)[1].2, 24);
    let paused = s.go("stepOver");
    assert_eq!(line(&paused), 21);
    let values = s.values(Some(0));
    assert_eq!(
        scope(&values, "variables"),
        vec![
            ("n".into(), "int".into(), "2".into()),
            ("m".into(), "int".into(), "4".into())
        ]
    );
    // Out of it: the next line after the call, back in the top of the file.
    let paused = s.go("stepOut");
    assert_eq!(
        frames(&paused),
        vec![("the top of the file".into(), "goblin.cas".into(), 25)]
    );
    // Over `g.hit(3)`, which isn't stepped into.
    let paused = s.go("stepOver");
    assert_eq!(line(&paused), 26);
    let paused = s.go("stepInto");
    assert_eq!(
        frames(&paused)[0],
        ("Goblin.hit".into(), "goblin.cas".into(), 9)
    );
    // Over the last lines of the method, and out of it into the line after the call.
    let paused = s.go("stepOver");
    assert_eq!(line(&paused), 10);
    let paused = s.go("stepOver");
    assert_eq!(line(&paused), 11);
    let paused = s.go("stepOver");
    assert_eq!(
        line(&paused),
        12,
        "into the block of `is … ? then`, which is the same call"
    );
    let paused = s.go("stepOver");
    assert_eq!(
        frames(&paused)[0],
        ("the top of the file".into(), "goblin.cas".into(), 27)
    );
    let (_, s) = s.finish();
    assert_eq!(s.printed, "a is 4\n");
}

#[test]
fn a_breakpoint_in_an_update_block() {
    let mut s = Session::new("debug/goblin.cas", false);
    s.breakpoints("debug/goblin.cas", &[16]);
    s.start();
    let paused = s.until("paused");
    assert_eq!(
        frames(&paused),
        vec![("update Angry in Goblin".into(), "goblin.cas".into(), 16)]
    );
    let values = s.values(Some(0));
    assert_eq!(
        named(&scope(&values, "this"), "speed"),
        ("float".into(), "1.5".into())
    );
    assert_eq!(
        named(&scope(&values, "this"), "state"),
        ("Mood".into(), "Angry".into())
    );
    // Stepping over the block's last line: the next `update`, a frame later.
    s.breakpoints("debug/goblin.cas", &[]);
    let paused = s.go("stepOver");
    assert_eq!(text(&paused, "reason"), "step");
    assert_eq!(line(&paused), 16);
    let values = s.values(Some(0));
    assert_eq!(
        named(&scope(&values, "this"), "speed"),
        ("float".into(), "2.5".into())
    );
    assert_eq!(
        named(&scope(&values, "this"), "stateTime"),
        ("float".into(), "0.2".into())
    );
    s.finish();
}

#[test]
fn stepping_over_a_wait_goes_on_when_that_code_does() {
    let mut s = Session::new("debug/tasks.cas", false);
    s.breakpoints("debug/tasks.cas", &[3]);
    s.start();
    let paused = s.until("paused");
    assert_eq!(frames(&paused)[0], ("slow".into(), "tasks.cas".into(), 3));
    s.send(r#"{"command": "stepOver"}"#);
    let waiting = s.until("waiting");
    assert_eq!(line(&waiting), 3);
    let paused = s.until("paused");
    assert_eq!(text(&paused, "reason"), "step");
    assert_eq!(frames(&paused)[0], ("slow".into(), "tasks.cas".into(), 4));
    // Other code ran meanwhile.
    assert_eq!(s.printed, "before 1\nother\n");
    let values = s.values(Some(0));
    assert_eq!(
        named(&scope(&values, "variables"), "k"),
        ("int".into(), "1".into())
    );
    let (_, s) = s.finish();
    assert_eq!(s.printed, "before 1\nother\nafter 1\nend\n");
}

#[test]
fn a_problem_pauses_before_it_is_reported() {
    let mut s = Session::new("debug/problem.cas", false);
    s.start();
    // The first problem is caught by `try`, so it doesn't pause.
    let paused = s.until("paused");
    assert_eq!(text(&paused, "reason"), "problem");
    assert_eq!(line(&paused), 3);
    assert!(
        text(&paused, "message").contains("n is nothing"),
        "{paused:?}"
    );
    assert_eq!(
        frames(&paused)[0],
        ("risky".into(), "problem.cas".into(), 3)
    );
    assert_eq!(frames(&paused)[1].2, 10);
    assert_eq!(s.printed, "caught\n");
    let values = s.values(Some(0));
    assert_eq!(
        scope(&values, "variables"),
        vec![
            ("x".into(), "int".into(), "2".into()),
            ("n".into(), "int".into(), "nothing".into())
        ]
    );
    s.send(r#"{"command": "continue"}"#);
    let problem = s.until("problem");
    assert_eq!(line(&problem), 3);
    let ended = s.until("ended");
    assert_eq!(ended.get("code").and_then(Json::count), Some(1));
    assert_eq!(s.printed, "caught\ncarried on\n");
}

#[test]
fn a_huge_array_is_looked_at_a_page_at_a_time() {
    let mut s = Session::new("debug/big.cas", false);
    s.breakpoints("debug/big.cas", &[3]);
    s.start();
    s.until("paused");
    let started = std::time::Instant::now();
    let values = s.values(Some(0));
    let big = found(&values, "top", "big");
    assert_eq!(big.get("count").and_then(Json::count), Some(100_000));
    assert_eq!(text(&big, "value"), "[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, …]");
    let reference = big.get("ref").and_then(Json::count).unwrap();
    s.send(&format!(
        r#"{{"command": "expand", "ref": {reference}, "from": 99990, "count": 100}}"#
    ));
    let page = s.until("values");
    assert_eq!(page.get("total").and_then(Json::count), Some(100_000));
    let items = page.get("values").and_then(Json::list).unwrap();
    assert_eq!(items.len(), 10);
    assert_eq!(text(&items[9], "name"), "99999");
    assert_eq!(text(&items[9], "value"), "99999");
    // At most 1000 at once.
    s.send(&format!(
        r#"{{"command": "expand", "ref": {reference}, "from": 0, "count": 50000}}"#
    ));
    let page = s.until("values");
    assert_eq!(page.get("values").and_then(Json::list).unwrap().len(), 1000);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    let (_, s) = s.finish();
    assert_eq!(s.printed, "100000\n");
}

#[test]
fn a_program_that_never_stops_can_be_paused_and_stopped() {
    let mut s = Session::new("debug/forever.cas", true);
    s.start();
    std::thread::sleep(Duration::from_millis(100));
    s.send(r#"{"command": "pause"}"#);
    let paused = s.until("paused");
    assert_eq!(text(&paused, "reason"), "pause");
    assert_eq!(frames(&paused)[0].0, "the top of the file");
    let values = s.values(Some(0));
    let n: i64 = named(&scope(&values, "top"), "n").1.parse().unwrap();
    assert!(n > 0);
    s.send(r#"{"command": "stop"}"#);
    let ended = s.until("ended");
    assert_eq!(ended.get("stopped").and_then(Json::as_bool), Some(true));
    assert_eq!(ended.get("code").and_then(Json::count), Some(0));
}

#[test]
fn a_waiting_program_pauses_between_frames() {
    let mut s = Session::new("debug/later.cas", true);
    s.start();
    s.send(r#"{"command": "pause"}"#);
    let paused = s.until("paused");
    assert_eq!(paused.get("file"), Some(&Json::Null));
    assert!(frames(&paused).is_empty());
    let values = s.values(None);
    assert_eq!(
        named(&scope(&values, "top"), "lives"),
        ("int".into(), "3".into())
    );
    // Stepping from here pauses on the next line run anywhere.
    s.send(r#"{"command": "stop"}"#);
    let ended = s.until("ended");
    assert_eq!(ended.get("stopped").and_then(Json::as_bool), Some(true));
}

#[test]
fn pausing_before_starting_pauses_on_the_first_line() {
    let mut s = Session::new("debug/goblin.cas", false);
    s.send(r#"{"command": "pause"}"#);
    s.start();
    let paused = s.until("paused");
    assert_eq!(
        frames(&paused),
        vec![("the top of the file".into(), "goblin.cas".into(), 23)]
    );
    s.finish();
}

#[test]
fn breakpoints_in_another_file() {
    let mut s = Session::new("debug/project/main.cas", false);
    let placed = s.breakpoints("debug/project/enemies.cas", &[2, 4]);
    let at: Vec<Option<usize>> = placed
        .get("lines")
        .and_then(Json::list)
        .unwrap()
        .iter()
        .map(|l| l.get("at").and_then(Json::count))
        .collect();
    // Line 2 has no code to stop on, so its breakpoint goes to the next line that has.
    assert_eq!(at, vec![Some(4), Some(4)]);
    s.start();
    let paused = s.until("paused");
    assert_eq!(
        frames(&paused),
        vec![
            ("Goblin.hit".into(), "enemies.cas".into(), 4),
            ("the top of the file".into(), "main.cas".into(), 3),
        ]
    );
    let values = s.values(Some(0));
    assert_eq!(
        named(&scope(&values, "this"), "hp"),
        ("int".into(), "3".into())
    );
    let values = s.values(Some(1));
    assert_eq!(named(&scope(&values, "top"), "g").0, "Goblin");
    let (_, s) = s.finish();
    assert_eq!(s.printed, "hit 2\n");
}

#[test]
fn breakpoints_by_a_files_full_path_and_stepping_into_another_file() {
    let mut s = Session::new("debug/project/main.cas", false);
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/debug/project/main.cas");
    let full = full.display().to_string().replace('\\', "\\\\");
    let placed = s.breakpoints(&full, &[3]);
    assert!(text(&placed, "casFile").ends_with("main.cas"), "{placed:?}");
    s.start();
    let paused = s.until("paused");
    assert_eq!(line(&paused), 3);
    let paused = s.go("stepInto");
    assert_eq!(
        frames(&paused)[0],
        ("Goblin.hit".into(), "enemies.cas".into(), 4)
    );
    s.finish();
}

#[test]
fn a_program_with_mistakes_says_so_and_ends() {
    let mut s = Session::with("mistakes/missing_semicolon.cas", &[]);
    // The mistakes come straight after `ready`, and nothing runs.
    let mistakes = s.until("mistakes");
    let list = mistakes.get("mistakes").and_then(Json::list).unwrap();
    assert!(!list.is_empty());
    let ended = s.until("ended");
    assert_eq!(ended.get("code").and_then(Json::count), Some(1));
    assert_eq!(text(&list[0], "kind"), "mistake");
}

#[test]
fn messages_it_cannot_follow_get_a_plain_answer() {
    let mut s = Session::new("debug/goblin.cas", false);
    for (message, says) in [
        ("not json", "couldn't read that message as JSON"),
        (r#"{"nope": 1}"#, "needs a \"command\""),
        (r#"{"command": "fly"}"#, "doesn't know the command \"fly\""),
        (
            r#"{"command": "continue"}"#,
            "only while the program is paused",
        ),
        (
            r#"{"command": "values", "frame": 0}"#,
            "only while the program is paused",
        ),
        (r#"{"command": "setBreakpoints"}"#, "needs the \"file\""),
    ] {
        s.send(message);
        let error = s.until("error");
        assert!(
            text(&error, "message").contains(says),
            "{message}: {error:?}"
        );
    }
    s.breakpoints("debug/goblin.cas", &[9]);
    s.start();
    s.until("paused");
    s.send(r#"{"command": "values", "frame": 7, "id": 3}"#);
    let error = s.until("error");
    assert_eq!(error.get("id").and_then(Json::count), Some(3));
    assert!(text(&error, "message").contains("no frame 7"));
    s.send(r#"{"command": "expand", "ref": 999}"#);
    assert!(text(&s.until("error"), "message").contains("no value 999"));
    s.finish();
}

#[test]
fn random_messages_never_crash_it() {
    // A small random-number maker, so the test is the same every run.
    let mut seed: u64 = 0x5eed_1234;
    let mut random = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let commands = [
        "start",
        "continue",
        "pause",
        "stepOver",
        "stepInto",
        "stepOut",
        "values",
        "expand",
        "setBreakpoints",
        "bogus",
    ];
    let pieces = [
        r#""frame": 0"#,
        r#""frame": -1"#,
        r#""frame": "x""#,
        r#""ref": 1"#,
        r#""ref": 2"#,
        r#""from": 99999999"#,
        r#""count": 0"#,
        r#""file": "debug/goblin.cas""#,
        r#""lines": [1, 9, 16, 99999]"#,
        r#""lines": "x""#,
        r#""id": [1, {"a": null}]"#,
        r#""file": 7"#,
    ];
    for round in 0..6 {
        let mut s = Session::new("debug/goblin.cas", false);
        for _ in 0..40 {
            let message = match random(4) {
                0 => {
                    let mut junk = String::new();
                    for _ in 0..random(30) {
                        junk.push(
                            ['{', '}', '"', ':', ',', '[', ']', 'a', '1', '\\', 'é'][random(11)],
                        );
                    }
                    junk
                }
                _ => {
                    let mut fields = vec![format!(
                        r#""command": "{}""#,
                        commands[random(commands.len())]
                    )];
                    for _ in 0..random(3) {
                        fields.push(pieces[random(pieces.len())].to_string());
                    }
                    format!("{{{}}}", fields.join(", "))
                }
            };
            if let Ok(path) = std::env::var("CAS_FUZZ_LOG") {
                use std::io::Write as _;
                let mut f = std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(path)
                    .unwrap();
                writeln!(f, "{message}").unwrap();
            }
            s.send(&message);
        }
        // Whatever state it's in, `stop` ends it, and it never crashed on the way.
        s.send(r#"{"command": "stop"}"#);
        drop(s.stdin.take());
        let ended = s.until("ended");
        assert!(
            ended.get("code").and_then(Json::count).is_some(),
            "round {round}"
        );
        let output = s.child.wait_with_output().unwrap();
        assert!(
            output.status.code().is_some_and(|c| c == 0 || c == 1),
            "round {round}"
        );
        assert!(
            output.stderr.is_empty(),
            "round {round}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn blocks_made_on_the_spot_timers_and_linked_methods_have_their_own_frames() {
    let mut s = Session::new("debug/timers.cas", false);
    s.breakpoints("debug/timers.cas", &[11, 15, 4]);
    s.start();
    let paused = s.until("paused");
    assert_eq!(
        frames(&paused),
        vec![
            (
                "a block made on the spot in the top of the file".into(),
                "timers.cas".into(),
                11
            ),
            ("the top of the file".into(), "timers.cas".into(), 10),
        ]
    );
    let values = s.values(Some(0));
    assert_eq!(
        named(&scope(&values, "variables"), "s"),
        ("int".into(), "3".into())
    );
    // Over the block's lines, three times round: each round is a call of its own.
    s.breakpoints("debug/timers.cas", &[15, 4]);
    let paused = s.go("stepOver");
    assert_eq!(line(&paused), 12);
    let paused = s.go("continue");
    assert_eq!(
        frames(&paused),
        vec![(
            "`after`'s block in the top of the file".into(),
            "timers.cas".into(),
            15
        )]
    );
    let paused = s.go("continue");
    assert_eq!(
        frames(&paused)[0],
        ("Bell.ring".into(), "timers.cas".into(), 4)
    );
    assert_eq!(text(&paused, "reason"), "breakpoint");
    let values = s.values(Some(0));
    assert_eq!(
        named(&scope(&values, "variables"), "times"),
        ("int".into(), "2".into())
    );
    let (_, s) = s.finish();
    assert_eq!(s.printed, "timer 2\nring 2\n");
}

#[test]
fn static_fields_show_at_the_top_with_their_module() {
    let mut s = Session::new("debug/statics.cas", false);
    s.breakpoints("debug/statics.cas", &[13]);
    s.start();
    s.until("paused");
    let values = s.values(Some(0));
    let top = scope(&values, "top");
    assert_eq!(named(&top, "Goblin.count"), ("int".into(), "2".into()));
    assert_eq!(named(&top, "Goblin.speed"), ("float".into(), "1.5".into()));
    let (_, s) = s.finish();
    assert_eq!(s.printed, "made 2\n");
}

#[test]
fn a_value_kept_as_an_ability_shows_the_module_it_really_is() {
    let mut s = Session::new("debug/abilities.cas", false);
    s.breakpoints("debug/abilities.cas", &[14]);
    s.start();
    s.until("paused");
    let values = s.values(Some(0));
    let what = found(&values, "variables", "what");
    assert_eq!(text(&what, "type"), "Goblin", "{what:?}");
    assert!(text(&what, "value").starts_with("Goblin"), "{what:?}");
    let top = scope(&values, "top");
    assert_eq!(named(&top, "top").0, "Goblin");
    let (_, s) = s.finish();
    assert_eq!(s.printed, "hit Goblin { hp: 8 }\n");
}

#[test]
fn a_problem_says_whether_it_stopped_the_whole_program() {
    let mut s = Session::new("debug/problem.cas", false);
    s.start();
    s.until("paused");
    s.send(r#"{"command": "continue"}"#);
    let problem = s.until("problem");
    assert_eq!(problem.get("stopped").and_then(Json::as_bool), Some(false));
    s.until("ended");
    let mut s = Session::new("debug/strict/main.cas", false);
    s.start();
    s.until("paused");
    s.send(r#"{"command": "continue"}"#);
    let problem = s.until("problem");
    assert_eq!(problem.get("stopped").and_then(Json::as_bool), Some(true));
    let ended = s.until("ended");
    assert_eq!(ended.get("code").and_then(Json::count), Some(1));
}

/// A breakpoint in a library's file (0.25), inside a module that takes a type, filled in by
/// the game: it stops there, with the filled-in module's name and the type given.
#[test]
fn breakpoints_in_a_library_and_a_filled_in_module() {
    let mut s = Session::new("debug/library/main.cas", false);
    let placed = s.breakpoints("debug/library/libraries/kit/main.cas", &[4]);
    let at: Vec<Option<usize>> = placed
        .get("lines")
        .and_then(Json::list)
        .unwrap()
        .iter()
        .map(|l| l.get("at").and_then(Json::count))
        .collect();
    assert_eq!(at, vec![Some(4)]);
    s.start();
    let paused = s.until("paused");
    let all = frames(&paused);
    assert_eq!(
        all,
        vec![
            ("Pool(int).add".into(), "main.cas".into(), 4),
            ("the top of the file".into(), "main.cas".into(), 3),
        ]
    );
    let values = s.values(Some(0));
    assert_eq!(
        named(&scope(&values, "this"), "free").0,
        "Array(int)",
        "{values:?}"
    );
    let (_, s) = s.finish();
    assert_eq!(s.printed, "added 1\n");
}

#[test]
fn a_warning_is_its_own_message_and_pauses_nothing() {
    let mut s = Session::new("debug/warning.cas", false);
    s.start();
    let warning = s.until("warning");
    assert_eq!(text(&warning, "file"), "debug/warning.cas");
    assert_eq!(line(&warning), 3);
    assert_eq!(
        text(&warning, "message"),
        "Json.read gave nothing: `price` should be a whole number (int), but the text has \
         \"ten\". Check the text, or ask `is got != nothing?` before using it."
    );
    let ended = s.until("ended");
    // A warning isn't a problem: the run ends with 0, and nothing paused.
    assert_eq!(ended.get("code").and_then(Json::count), Some(0));
    assert!(!s
        .heard
        .iter()
        .any(|m| ["paused", "problem"].contains(&text(m, "event"))));
    assert_eq!(s.printed, "nothing\ncarried on\n");
}
