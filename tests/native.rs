//! Only the code that runs often is made native code, and a reload makes again only what
//! changed (0.33, decision 200). These tests keep that from changing what a program does.
//!
//! Everything here is run two ways: as Veer does now, and with
//! `veer::luau::native_everywhere`, which makes every piece of a program native code and loads
//! every piece afresh on a reload, as Veer did before 0.33. Both must print exactly the same,
//! show the same problems on the same lines, and give the same reports when new code goes in.
//!
//! `big_project` writes the big programs this is measured on (`tools/speed/big.sh`): many
//! files, each full of modules with states, methods, `update`, `enter` and `exit`, events,
//! timers and setting up at the top of the file.

use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::Mutex;

use veer::host::{Hosted, Options, Reload};
use veer::luau::Editing;
use veer::mlua::Lua;
use veer::project::{translate, translate_for_editor, Built, InMemory};
use veer::run::{run_translated, shown_line, Clock, Saves, Stop};

/// The switch is one for the whole process: one test at a time uses it.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Runs `f` with every piece native, as before 0.33 (`everywhere`), or only the code that runs
/// often, as now.
fn with_native<R>(everywhere: bool, f: impl FnOnce() -> R) -> R {
    veer::luau::native_everywhere(everywhere);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    veer::luau::native_everywhere(false);
    result.unwrap_or_else(|e| std::panic::resume_unwind(e))
}

/// One part of a big program: a state, an event, a module with fields, a link, a timer in its
/// `init`, methods, `update` in each option, `enter` and `exit`, then setting up at the top of
/// the file (an array of a few made in a loop), a method at the top of the file going through
/// them, one counting with a rule, and a timer printing about them.
fn unit(name: &str, workers: usize) -> String {
    format!(
        "state Mood{name} = [Calm, Busy, Tired];
event Ping{name}(int amount);

module Worker{name} {{
    state: Mood{name}.Calm;
    float x: 0;
    float speed: 1.5;
    int heard: 0;
    int ticks: 0;
    Vector3 at: [0, 0, 0];
    link Ping{name}: hear;

    init {{
        every 0.1 {{ ticks +: 1; }}
    }}
    method hear(int amount) {{ heard +: amount; }}
    method float score() {{
        float s: x * speed + heard;
        is s > 100? then {{ s: 100; }}
        return s;
    }}
    method step(float d) {{
        x +: speed * d;
        at +: [d, 0, d * 0.5];
    }}
    update Calm {{
        step(delta);
        is x > 3? then {{ state: Mood{name}.Busy; }}
    }}
    update Busy {{
        step(delta * 2);
        is x > 6? then {{ state: Mood{name}.Tired; }}
    }}
    update Tired {{
        x -: delta * 4;
        is x <= 0? then {{ x: 0; state: Mood{name}.Calm; }}
    }}
    enter Busy {{ send Ping{name}(1); }}
    exit Tired {{ speed +: 0.01; }}
}}

Array(Worker{name}) workers{name}: [];
loop (int i in 1..{workers}) {{
    Worker{name} w: new Worker{name};
    w.x: i * 0.1;
    workers{name}.add(w);
}}
export method float total{name}() {{
    float t: 0;
    loop (Worker{name} w in workers{name}) {{
        t +: w.score();
    }}
    return t;
}}
export method int busy{name}() {{
    return workers{name}.count(Worker{name} w => w.state == Mood{name}.Busy);
}}
after 0.5 {{ print(\"{name}\", workers{name}.count(), workers{name}[0].heard, at{name}()); }}
method Vector3 at{name}() {{ return workers{name}[0].at; }}
"
    )
}

/// A big program of `files` files of `units` parts each, and a `main.vr` that adds up what
/// they hold every second: each file as its name and its text. A part is 61 lines, so 5 files
/// of 11 parts are about 3,500 lines, and 20 files of 11 about 14,000.
pub fn big_project(files: usize, units: usize) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut main = String::new();
    let mut sums = String::new();
    for k in 1..=files {
        let names: Vec<String> = (1..=units).map(|u| format!("K{k}U{u}")).collect();
        let mut text: String = names.iter().map(|n| unit(n, 3)).collect();
        text.push_str("end\n");
        out.push((format!("part{k}"), text));
        let imported: Vec<String> = names
            .iter()
            .flat_map(|n| [format!("total{n}"), format!("busy{n}")])
            .collect();
        main.push_str(&format!(
            "import {} from \"part{k}\";\n",
            imported.join(", ")
        ));
        for n in &names {
            sums.push_str(&format!("    t +: total{n}();\n    busy +: busy{n}();\n"));
        }
    }
    main.push_str("every 1 {\n    float t: 0;\n    int busy: 0;\n");
    main.push_str(&sums);
    main.push_str("    print(\"total {t:0.0}, busy {busy}\");\n}\nend\n");
    out.push(("main".to_string(), main));
    out
}

fn files_of(project: &[(String, String)]) -> InMemory {
    let mut files = InMemory::default();
    for (name, text) in project {
        files.files.insert(name.clone(), text.clone());
    }
    files
}

fn main_of(project: &[(String, String)]) -> &str {
    &project.iter().find(|(n, _)| n == "main").unwrap().1
}

/// What a program prints in `frames` frames of 1/60 of a second, with the problems shown
/// where they happened, then what it stopped with.
fn printed(built: &Built, frames: u64) -> String {
    let program = match &built.result {
        Ok(program) => program,
        Err(mistakes) => panic!("mistakes: {mistakes:?}"),
    };
    let out = RefCell::new(Vec::new());
    let mut shown = |stop: Stop| {
        out.borrow_mut()
            .extend(shown_line(&built.names, &stop).into_bytes())
    };
    let mut printed = Vec::new();
    let result = run_translated(
        program,
        &mut printed,
        &mut shown,
        Clock {
            step: Some(1.0 / 60.0),
            frames: Some(frames),
        },
        &Saves::Memory,
    );
    let mut text = String::from_utf8_lossy(&printed).to_string();
    text.push_str("-- problems shown --\n");
    text.push_str(&String::from_utf8_lossy(&out.borrow()));
    if let Err(stop) = result {
        text.push_str(&format!("(didn't run to its end)\n{stop:?}\n"));
    }
    text
}

fn printed_project(project: &[(String, String)], frames: u64) -> String {
    let built = translate(
        "main.vr",
        "main",
        main_of(project),
        &mut files_of(project),
        false,
    );
    printed(&built, frames)
}

/// A big program prints exactly the same when only its code that runs often is native code
/// as when all of it is, and its Luau marks only that code.
#[test]
fn big_programs_print_the_same_either_way() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let project = big_project(3, 4);
    let now = with_native(false, || printed_project(&project, 200));
    let before = with_native(true, || printed_project(&project, 200));
    assert_eq!(now, before);
    assert!(now.contains("total "), "{now}");
    assert!(now.contains("K3U4 3 "), "{now}");
    assert!(!now.contains("didn't run"), "{now}");

    // Each part's methods, `update`, `enter`, `exit`, timers and rule are marked, never its
    // setting up.
    let built = translate(
        "main.vr",
        "main",
        main_of(&project),
        &mut files_of(&project),
        false,
    );
    let program = built.result.unwrap();
    let part = &program.chunks[1];
    for marked in [
        "M.v_hear = @native function(",
        "M[\"update:Calm\"] = @native function(",
        "M[\"enter:Busy\"] = @native function(",
        "M[\"exit:Tired\"] = @native function(",
        "V.every(self, 0.1, @native function(",
        "V.after(nil, 0.5, @native function(",
        "T.v_totalK1U1 = @native function(",
        "@native function(v_w) return",
    ] {
        assert!(part.contains(marked), "{marked} isn't marked:\n{part}");
    }
    for plain in [
        "M.__init = function(",
        "M.__own = function(",
        "M.__about = function(",
        "M.__linking = function(",
    ] {
        assert!(part.contains(plain), "{plain} is marked:\n{part}");
    }
    // The setting up at the top of each part is in a piece of its own, with a loop: marked,
    // as the loop may run for long. The first piece, before anything is made, isn't.
    assert!(part.contains("P[#P + 1] = @native function()"), "{part}");
    assert!(part.contains("P[#P + 1] = function() end;"), "{part}");
    // The start and the end, which only set up and start the program, have no marks at all,
    // so they're loaded as plain Luau.
    assert!(!program.chunks[0].contains("@native"));
    assert!(!program.chunks.last().unwrap().contains("@native"));
}

/// Every program in `tests/run` and every project in `tests/projects` prints the same either
/// way.
#[test]
fn test_programs_print_the_same_either_way() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut differ = Vec::new();
    let mut run = |name: String, build: &dyn Fn() -> Built| {
        let now = with_native(false, || printed(&build(), 400));
        let before = with_native(true, || printed(&build(), 400));
        if now != before {
            differ.push(format!("{name}:\n{now}\n-- before 0.33 --\n{before}"));
        }
    };
    let mut programs: Vec<_> = fs::read_dir(tests.join("run"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "vr"))
        .collect();
    programs.sort();
    for path in programs {
        let text = fs::read_to_string(&path).unwrap();
        let folder = path.parent().unwrap().to_path_buf();
        run(path.display().to_string(), &|| {
            let mut files = veer::project::Disk {
                folder: folder.clone(),
            };
            translate("program.vr", "main", &text, &mut files, false)
        });
    }
    let mut projects: Vec<_> = fs::read_dir(tests.join("projects"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("main.vr").is_file())
        .collect();
    projects.sort();
    for folder in projects {
        let text = fs::read_to_string(folder.join("main.vr")).unwrap();
        let built = translate(
            "main.vr",
            "main",
            &text,
            &mut veer::project::Disk {
                folder: folder.clone(),
            },
            false,
        );
        if built.result.is_err() {
            continue;
        }
        run(folder.display().to_string(), &|| {
            translate(
                "main.vr",
                "main",
                &text,
                &mut veer::project::Disk {
                    folder: folder.clone(),
                },
                false,
            )
        });
    }
    assert!(differ.is_empty(), "{}", differ.join("\n\n"));
}

/// A problem while running gives the same message, naming the same line, either way: in code
/// made native (a method, `update`, `enter`, `exit`, a timer, a block made on the spot, a piece
/// of the top of the file with a loop) and in code that isn't (`init`, a field's starting
/// value, the top of the file).
#[test]
fn problems_name_the_same_line_either_way() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let source = "\
state Mood = [Calm, Angry];
module Goblin {
    state: Mood.Calm;
    int hp: nothing;
    init { int a: hp + 2; }
    method hit() { int b: hp + 3; }
    update Calm { state: Mood.Angry; int c: hp + 4; }
    enter Angry { int d: hp + 5; }
    exit Calm { int e: hp + 6; }
}
module Broken { int none: nothing; int start: none + 1; }
Goblin g: new Goblin;
g.hit();
after 0.1 { int f: g.hp + 7; }
method rule() { Array(int) xs: [1]; print(xs.count(int x => x + g.hp > 0)); }
method broken() { Broken k: new Broken; }
rule(); broken();
print(\"the end\");
loop 2 { int h: g.hp + 10; }
end
";
    let build = || {
        let mut none = InMemory::default();
        translate("goblin.vr", "main", source, &mut none, false)
    };
    let now = with_native(false, || printed(&build(), 30));
    let before = with_native(true, || printed(&build(), 30));
    assert_eq!(now, before);
    for line in [5, 6, 7, 8, 9, 11, 14, 15, 19] {
        assert!(
            now.contains(&format!("goblin.vr, line {line}:")),
            "no problem shown on line {line}:\n{now}"
        );
    }
    assert!(now.contains("the end"), "{now}");
}

/// A host's game, as `Hosted` runs it: every frame's printing, then each reload's report.
struct Session {
    hosted: Hosted,
    printed: Rc<RefCell<String>>,
    log: String,
}

impl Session {
    fn start(project: &[(String, String)]) -> Session {
        let editing = Editing {
            debug: None,
            reload: false,
        };
        let built = translate_for_editor(
            "main.vr",
            "main",
            main_of(project),
            &mut files_of(project),
            &editing,
        );
        let program = built.result.as_ref().expect("no mistakes");
        let printed: Rc<RefCell<String>> = Rc::default();
        let into = printed.clone();
        let options = Options {
            print: Box::new(move |text| into.borrow_mut().push_str(text)),
            ..Options::default()
        };
        let mut hosted = Hosted::new(Lua::new(), program, &built.names, options).unwrap();
        hosted.start().unwrap();
        Session {
            hosted,
            printed,
            log: String::new(),
        }
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.hosted.frame(1.0 / 60.0).unwrap();
        }
        self.log
            .push_str(&std::mem::take(&mut *self.printed.borrow_mut()));
        for problem in self.hosted.take_problems() {
            self.log.push_str(&format!("problem: {problem:?}\n"));
        }
    }

    fn reload(&mut self, project: &[(String, String)]) {
        let built = translate_for_editor(
            "main.vr",
            "main",
            main_of(project),
            &mut files_of(project),
            &self.hosted.reload_editing(),
        );
        match self.hosted.reload(&built).unwrap() {
            Reload::In { report, .. } => {
                self.log
                    .push_str(&format!("reloaded: {}\n{report:#?}\n", report.summary()));
            }
            Reload::Mistakes { message, .. } => {
                self.log.push_str(&format!("mistakes: {message}\n"));
            }
        }
    }
}

/// The project with `part` changed by `change`.
fn changed(
    project: &[(String, String)],
    part: &str,
    change: impl Fn(&str) -> String,
) -> Vec<(String, String)> {
    project
        .iter()
        .map(|(n, t)| (n.clone(), if n == part { change(t) } else { t.clone() }))
        .collect()
}

/// A session of reloads on a big project: one method changed, a whole file changed, nothing
/// changed, back to code loaded before, a field added and a method taken out, new code with a
/// mistake, and a problem in new code. Gives the log of what was printed and reported.
fn reload_session(project: &[(String, String)]) -> String {
    let one_method = changed(project, "part1", |t| {
        t.replacen("at +: [d, 0, d * 0.5];", "at +: [d, 0, d * 0.7];", 1)
    });
    let whole_file = changed(&one_method, "part2", |t| {
        t.replace("x -: delta * 4;", "x -: delta * 5;")
    });
    let field_added = changed(&whole_file, "part2", |t| {
        t.replace("int ticks: 0;", "int ticks: 0;\n    int extra: 7;")
            .replace("    method hear(int amount) { heard +: amount; }\n", "")
            .replace("link PingK2U1: hear;", "")
            .replace("link PingK2U2: hear;", "")
            .replace("link PingK2U3: hear;", "")
            .replace("link PingK2U4: hear;", "")
    });
    let mistake = changed(&field_added, "part3", |t| {
        t.replacen("float x: 0;", "float x: \"no\";", 1)
    });
    let problem = changed(&field_added, "part3", |t| {
        t.replacen(
            "x +: speed * d;",
            "x +: speed * d; int oops: nothing; oops +: 1;",
            1,
        )
    });
    let mut s = Session::start(project);
    s.frames(40);
    for next in [
        &one_method,
        &whole_file,
        &whole_file,
        &one_method,
        &one_method,
        &field_added,
        &mistake,
        &problem,
        &field_added,
        &field_added,
    ] {
        s.reload(next);
        s.frames(40);
    }
    s.log
}

/// Reloading a big project gives the same reports, and the game goes on printing the same,
/// whether only what changed is loaded again (as now) or everything is (as before 0.33).
#[test]
fn reloads_report_and_print_the_same_either_way() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let project = big_project(3, 4);
    let now = with_native(false, || reload_session(&project));
    let before = with_native(true, || reload_session(&project));
    assert_eq!(now, before);
    // It did reload, more than once, and showed the problem in the new code.
    assert_eq!(now.matches("reloaded: ").count(), 9, "{now}");
    assert!(now.contains("mistakes: "), "{now}");
    assert!(now.contains("oops is nothing"), "{now}");
}

/// Writes the big programs `tools/speed/big.sh` times into the folder named by
/// `VEER_BIG_PROJECTS`: `small` (about 3,500 lines) and `large` (about 14,000).
#[test]
#[ignore = "only for tools/speed/big.sh"]
fn write_big_projects() {
    let Ok(folder) = std::env::var("VEER_BIG_PROJECTS") else {
        panic!("give the folder to write them in as VEER_BIG_PROJECTS");
    };
    for (name, files) in [("small", 5), ("large", 20)] {
        let at = Path::new(&folder).join(name);
        fs::create_dir_all(&at).unwrap();
        for (file, text) in big_project(files, 11) {
            fs::write(at.join(format!("{file}.vr")), text).unwrap();
        }
    }
}
