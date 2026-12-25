//! A small host, as a game engine would be (docs/host-api.md): it runs a program on its own
//! frame loop, puts modules on its things, puts new code in while the game runs, and debugs it
//! from Rust, pausing and stepping without `cas run`'s JSON.

use std::cell::RefCell;
use std::rc::Rc;

use cas::debug::{Debugger, Go, Reason, Steer};
use cas::host::{Hosted, Module, Options, Reload, Status, Value};
use cas::luau::Editing;
use cas::mlua::{Function, Lua, Table};
use cas::project::{translate_hosted_for_editor, Built, Host, InMemory};

/// The host's library: every module it puts on a thing gets `entity`.
const LIBRARY: &str =
    "export module Entity {\n    \n        Vector2 position: [0, 0];\n    \n}\nend\n";

/// The host's side in Luau: puts a module on a new thing.
const HOST_LUAU: &str = "local V = ...\nreturn function(name) return V.attach(name, { entity = V.new(V.modules.Entity) }) end";

const GAME: &str = "\
module Spinner {
    
        int turns: 0;
    

    update {
        turns +: 1;
        entity.position +: [1, 0];
        print(\"turn\", turns);
    }
}
int made: 0;
print(\"ready\");
end
";

fn host() -> Host {
    Host {
        library: "game".to_string(),
        fields: vec![("entity".to_string(), "Entity".to_string())],
    }
}

fn build(main: &str, editing: &Editing) -> Built {
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIBRARY.to_string());
    translate_hosted_for_editor("main.cas", "main", main, &mut files, &host(), editing)
}

/// The engine: the program, its way of putting modules on things, and what it printed.
struct Engine {
    hosted: Hosted,
    attach: Function,
    printed: Rc<RefCell<String>>,
}

impl Engine {
    fn start(main: &str, debugging: bool, steer: Option<Box<dyn Steer>>) -> Engine {
        let editing = Editing {
            debug: debugging.then(Vec::new),
            reload: false,
        };
        let built = build(main, &editing);
        let program = built
            .result
            .as_ref()
            .unwrap_or_else(|_| panic!("no mistakes"));
        let printed: Rc<RefCell<String>> = Rc::default();
        let into = printed.clone();
        let options = Options {
            print: Box::new(move |text| into.borrow_mut().push_str(text)),
            steer,
            ..Options::default()
        };
        let mut hosted = Hosted::new(Lua::new(), program, &built.names, options).unwrap();
        let attach: Function = hosted.lua().load(HOST_LUAU).call(hosted.helpers()).unwrap();
        hosted.start().unwrap();
        Engine {
            hosted,
            attach,
            printed,
        }
    }

    fn attach(&self, name: &str) -> Module {
        Module(self.attach.call::<Table>(name).unwrap())
    }

    /// The host's frame loop: a frame, unless the game is paused.
    fn tick(&mut self) {
        if !self.hosted.is_paused() {
            self.hosted.frame(0.1).unwrap();
        }
    }

    fn take_printed(&self) -> String {
        std::mem::take(&mut self.printed.borrow_mut())
    }
}

#[test]
fn new_code_goes_in_while_the_game_runs_and_values_are_kept() {
    let mut engine = Engine::start(GAME, false, None);
    let spinner = engine.attach("Spinner");
    for _ in 0..3 {
        engine.tick();
    }
    assert_eq!(engine.take_printed(), "ready\nturn 1\nturn 2\nturn 3\n");
    // The host picks the frame boundary: here, between two of its frames.
    let changed = GAME.replace(
        "print(\"turn\", turns);",
        "print(\"spin\", turns, entity.position);",
    );
    let built = build(&changed, &engine.hosted.reload_editing());
    let Reload::In { report, .. } = engine.hosted.reload(&built).unwrap() else {
        panic!("no mistakes")
    };
    assert_eq!(
        report.summary(),
        "The new code is in: 1 changed. Everything else kept its value."
    );
    assert_eq!(report.changed[0].name, "update in Spinner");
    assert_eq!(
        engine.take_printed(),
        "",
        "the top of the file doesn't run again"
    );
    engine.tick();
    assert_eq!(engine.take_printed(), "spin 4 [4.0, 0.0]\n");
    // The fields can still be read by name.
    assert_eq!(
        engine.hosted.fields().get(&spinner, "turns").unwrap(),
        Value::Int(4)
    );
    // New code with a mistake changes nothing.
    let broken = GAME.replace("turns +: 1;", "turns +: \"one\";");
    let built = build(&broken, &engine.hosted.reload_editing());
    let Reload::Mistakes {
        mistakes, message, ..
    } = engine.hosted.reload(&built).unwrap()
    else {
        panic!("the mistake is found")
    };
    assert_eq!(mistakes.len(), 1);
    assert_eq!(
        message,
        "The new code has 1 mistake, so the game goes on with the code it had. Put it right, \
         then reload again."
    );
    engine.tick();
    assert_eq!(engine.take_printed(), "spin 5 [5.0, 0.0]\n");
    assert_eq!(engine.hosted.status().unwrap(), Status::Busy);
}

/// One pause: why, the call stack (each frame's name and line), and the values there (each
/// scope and name, and its text).
type OnePause = (Reason, Vec<(String, usize)>, Vec<(String, String)>);

/// What the test's steer saw at each pause.
#[derive(Default)]
struct Seen {
    pauses: Vec<OnePause>,
}

/// A steer that answers each pause from a list, noting what it saw.
struct Script {
    answers: Vec<Go>,
    seen: Rc<RefCell<Seen>>,
}

impl Steer for Script {
    fn paused(&mut self, debugger: &mut Debugger<'_>) -> Go {
        let info = debugger.pause_info().unwrap().clone();
        let frames = info
            .frames
            .iter()
            .map(|f| (f.name.clone(), f.line))
            .collect();
        let scopes = debugger.values(Some(0)).unwrap();
        let mut values = Vec::new();
        for scope in &scopes {
            for v in &scope.values {
                values.push((format!("{}.{}", scope.name, v.name), v.text.clone()));
            }
        }
        // The module is the one the code runs on, and there's none past the call stack.
        let whose = debugger.module(0).and_then(|m| m.name());
        assert_eq!(
            whose.is_some(),
            scopes.iter().any(|s| s.name == "this"),
            "{whose:?}"
        );
        assert_eq!(
            whose.as_ref(),
            info.frames[0].module.as_ref().filter(|_| whose.is_some())
        );
        assert!(debugger.module(info.frames.len()).is_none());
        // A pause can't be gone on from with `go`: the steer answers instead.
        assert!(debugger.go(Go::Continue).is_err());
        self.seen
            .borrow_mut()
            .pauses
            .push((info.reason, frames, values));
        if self.answers.is_empty() {
            Go::Continue
        } else {
            self.answers.remove(0)
        }
    }
}

#[test]
fn a_host_debugs_from_rust_with_breakpoints_and_steps() {
    let seen: Rc<RefCell<Seen>> = Rc::default();
    let steer = Script {
        answers: vec![Go::StepOver, Go::Continue, Go::Continue],
        seen: seen.clone(),
    };
    let mut engine = Engine::start(GAME, true, Some(Box::new(steer)));
    let placed = engine
        .hosted
        .debugger(|d| d.set_breakpoints("main.cas", &[7, 9]))
        .unwrap();
    assert_eq!(placed.lines, vec![(7, Some(7)), (9, Some(9))]);
    assert_eq!(placed.cas_file, Some((0, "main.cas".to_string())));
    engine.attach("Spinner");
    engine.tick();
    {
        let seen = seen.borrow();
        // The breakpoint on line 7, then a step over to line 8, then on (past line 9's
        // breakpoint, which pauses again).
        assert_eq!(
            seen.pauses.len(),
            3,
            "{:?}",
            seen.pauses.iter().map(|p| p.0).collect::<Vec<_>>()
        );
        assert_eq!(seen.pauses[0].0, Reason::Breakpoint);
        assert_eq!(seen.pauses[0].1, vec![("update in Spinner".to_string(), 7)]);
        assert!(seen.pauses[0]
            .2
            .contains(&("this.turns".to_string(), "0".to_string())));
        assert_eq!(seen.pauses[1].0, Reason::Step);
        assert_eq!(seen.pauses[1].1[0].1, 8);
        assert!(seen.pauses[1]
            .2
            .contains(&("this.turns".to_string(), "1".to_string())));
        assert_eq!(seen.pauses[2].0, Reason::Breakpoint);
        assert_eq!(seen.pauses[2].1[0].1, 9);
    }
    assert_eq!(engine.take_printed(), "ready\nturn 1\n");
    // Breakpoints cleared: frames run on.
    engine
        .hosted
        .debugger(|d| d.set_breakpoints("main.cas", &[]));
    engine.tick();
    assert_eq!(engine.take_printed(), "turn 2\n");
}

#[test]
fn a_host_pauses_between_frames_and_stops_calling_frames() {
    let seen: Rc<RefCell<Seen>> = Rc::default();
    let steer = Script {
        answers: vec![Go::Continue],
        seen: seen.clone(),
    };
    let mut engine = Engine::start(GAME, true, Some(Box::new(steer)));
    engine.attach("Spinner");
    engine.tick();
    engine.hosted.debugger(|d| d.pause());
    assert!(engine.hosted.is_paused());
    let info = engine
        .hosted
        .debugger(|d| d.pause_info().cloned())
        .flatten()
        .unwrap();
    assert_eq!(info.reason, Reason::Pause);
    assert!(info.between_frames());
    // Paused: the host's loop calls no frames, and a frame asked for does nothing.
    for _ in 0..3 {
        engine.tick();
    }
    engine.hosted.frame(0.1).unwrap();
    assert_eq!(engine.take_printed(), "ready\nturn 1\n");
    // It can still read values: the top of the file, and fields by name.
    let top = engine.hosted.debugger(|d| d.values(None)).unwrap().unwrap();
    assert_eq!(top[0].name, "top");
    assert!(top[0]
        .values
        .iter()
        .any(|v| v.name == "made" && v.text == "0"));
    assert!(engine
        .hosted
        .debugger(|d| d.values(Some(0)))
        .unwrap()
        .is_err());
    // Stepping from between frames pauses on the next line run, in the next frame.
    engine
        .hosted
        .debugger(|d| d.go(Go::StepInto))
        .unwrap()
        .unwrap();
    assert!(!engine.hosted.is_paused());
    engine.tick();
    assert_eq!(seen.borrow().pauses[0].0, Reason::Step);
    assert_eq!(seen.borrow().pauses[0].1[0].1, 7);
    assert_eq!(engine.take_printed(), "turn 2\n");
    // Stopping between frames: nothing more happens.
    engine.hosted.debugger(|d| d.pause());
    engine.hosted.debugger(|d| d.go(Go::Stop)).unwrap().unwrap();
    engine.tick();
    assert_eq!(engine.hosted.status().unwrap(), Status::Quit);
    assert_eq!(engine.take_printed(), "");
}

#[test]
fn a_pause_asked_for_while_code_runs_pauses_on_its_next_line() {
    /// Asks for a pause the first time it's heard while code runs.
    struct PauseSoon {
        asked: bool,
        seen: Rc<RefCell<Vec<Reason>>>,
    }
    impl Steer for PauseSoon {
        fn paused(&mut self, d: &mut Debugger<'_>) -> Go {
            self.seen.borrow_mut().push(d.pause_info().unwrap().reason);
            Go::Stop
        }
        fn running(&mut self, d: &mut Debugger<'_>) {
            if !self.asked {
                self.asked = true;
                d.pause();
            }
        }
    }
    let seen: Rc<RefCell<Vec<Reason>>> = Rc::default();
    let forever =
        "int n: 0;\nasync method spin() {\n    loop {\n        n +: 1;\n    }\n}\nspin();\nend";
    let mut engine = Engine::start(
        forever,
        true,
        Some(Box::new(PauseSoon {
            asked: false,
            seen: seen.clone(),
        })),
    );
    // The loop never ends by itself: the steer heard it running, paused it, and stopped it.
    assert_eq!(*seen.borrow(), vec![Reason::Pause]);
    engine.tick();
    assert_eq!(engine.hosted.status().unwrap(), Status::Quit);
}

#[test]
fn breakpoints_go_on_the_new_codes_lines_after_a_reload() {
    let seen: Rc<RefCell<Seen>> = Rc::default();
    let steer = Script {
        answers: vec![],
        seen: seen.clone(),
    };
    let mut engine = Engine::start(GAME, true, Some(Box::new(steer)));
    engine
        .hosted
        .debugger(|d| d.set_breakpoints("main.cas", &[8]));
    engine.attach("Spinner");
    engine.tick();
    assert_eq!(seen.borrow().pauses.len(), 1);
    let changed = GAME.replace("        turns +: 1;\n", "        turns +: 2;\n");
    let built = build(&changed, &engine.hosted.reload_editing());
    let Reload::In { breakpoints, .. } = engine.hosted.reload(&built).unwrap() else {
        panic!("no mistakes")
    };
    assert_eq!(breakpoints[0].lines, vec![(8, Some(8))]);
    engine.tick();
    assert_eq!(seen.borrow().pauses.len(), 2);
    assert!(seen.borrow().pauses[1]
        .2
        .contains(&("this.turns".to_string(), "3".to_string())));
}

#[test]
fn a_hosts_own_random_numbers_are_used() {
    struct Steps(f64);
    impl cas::host::Chance for Steps {
        fn float(&mut self) -> f64 {
            self.0 = (self.0 + 0.25) % 1.0;
            self.0
        }
        fn seed(&mut self, seed: f64) {
            self.0 = seed / 100.0;
        }
    }
    let built = build(
        "print(Random.int(1, 4), Random.int(1, 4));\nRandom.seed(50);\nprint(Random.float());\nend",
        &Editing::default(),
    );
    let printed: Rc<RefCell<String>> = Rc::default();
    let into = printed.clone();
    let options = Options {
        print: Box::new(move |text| into.borrow_mut().push_str(text)),
        chance: Some(Box::new(Steps(0.0))),
        ..Options::default()
    };
    let program = built
        .result
        .as_ref()
        .unwrap_or_else(|_| panic!("no mistakes"));
    let mut hosted = Hosted::new(Lua::new(), program, &built.names, options).unwrap();
    hosted.start().unwrap();
    assert_eq!(*printed.borrow(), "2 3\n0.75\n");
}

/// Cascade Engine's way of reaching a thing's components: its library writes
/// `method K get(Blueprint K)` and the host fills it in, getting each blueprint as the module's template.
#[test]
fn a_hosts_methods_take_blueprints_and_give_back_the_module_named() {
    const BLUEPRINT_LIBRARY: &str = "\
export ability Component {
    method string label();
}
export module Thing {
    method K get(Blueprint(Component) K) { return nothing; }
    method bool has(Blueprint(Component) K) { return false; }
    method Array(K) all(Blueprint(Component) K) { return []; }
    method add(Blueprint(Component) K) { }
}
end
";
    const BLUEPRINT_GAME: &str = "\
import Component, Thing from \"game\";
module Health can Component {
    
        int hp: 10;
    
    method string label() { return \"health \" + hp; }
}
module Mana can Component {
    
        int mp: 4;
        Blueprint(Component) next: Health;
    
    method string label() { return \"mana \" + mp; }
}
Thing thing: new Thing;
thing.add(Health);
thing.add(Mana);
thing.add(Health);
Health h: thing.get(Health);
print(h.hp, h.label(), thing.has(Mana), thing.all(Health).count());
Blueprint(Component) kept: Mana;
Component c: thing.get(kept);
print(c.label(), kept);
Mana m: thing.get(Mana);
print(m.next, thing.get(m.next).label());
end
";
    const BLUEPRINT_HOST: &str = r#"
local V = ...
local held = {}
V.hosted = {
    Thing = {
        -- Each blueprint arrives as the module's template: its name is `__shown`, and
        -- `V.attach` takes it as it is.
        add = function(self, blueprint)
            held[self] = held[self] or {}
            table.insert(held[self], V.attach(blueprint, {}))
        end,
        get = function(self, blueprint)
            for _, m in held[self] or {} do
                if V.like(m, blueprint) then return m end
            end
            return nil
        end,
        has = function(self, blueprint)
            for _, m in held[self] or {} do
                if V.like(m, blueprint) then return true end
            end
            return false
        end,
        all = function(self, blueprint)
            local found = {}
            for _, m in held[self] or {} do
                if V.like(m, blueprint) then table.insert(found, m) end
            end
            return V.list(found, blueprint.__shown)
        end,
    },
}
"#;
    let mut files = InMemory::default();
    files
        .files
        .insert("game".to_string(), BLUEPRINT_LIBRARY.to_string());
    let host = Host {
        library: "game".to_string(),
        fields: Vec::new(),
    };
    let editing = Editing {
        debug: None,
        reload: false,
    };
    let built = translate_hosted_for_editor(
        "main.cas",
        "main",
        BLUEPRINT_GAME,
        &mut files,
        &host,
        &editing,
    );
    let program = built.result.as_ref().unwrap_or_else(|m| {
        panic!(
            "no mistakes: {:?}",
            m.iter().map(|m| &m.message).collect::<Vec<_>>()
        )
    });
    let printed: Rc<RefCell<String>> = Rc::default();
    let into = printed.clone();
    let options = Options {
        print: Box::new(move |text| into.borrow_mut().push_str(text)),
        ..Options::default()
    };
    let mut hosted = Hosted::new(Lua::new(), program, &built.names, options).unwrap();
    hosted
        .lua()
        .load(BLUEPRINT_HOST)
        .call::<()>(hosted.helpers())
        .unwrap();
    hosted.start().unwrap();
    assert_eq!(
        printed.borrow().as_str(),
        "10 health 10 true 2\nmana 4 Mana\nHealth health 10\n"
    );
    // From Rust, a field holding a blueprint is read and written as the module's name, checked.
    let top: Table = hosted
        .lua()
        .load("local V = ... return V.top_table()")
        .call(hosted.helpers())
        .unwrap();
    let m = Module(top.get("v_m").unwrap());
    let fields = hosted.fields();
    assert_eq!(
        fields.get(&m, "next").unwrap(),
        Value::Blueprint("Health".to_string())
    );
    fields
        .set(&m, "next", &Value::Blueprint("Mana".to_string()))
        .unwrap();
    assert_eq!(
        fields.get(&m, "next").unwrap(),
        Value::Blueprint("Mana".to_string())
    );
    assert_eq!(
        fields
            .set(&m, "next", &Value::Blueprint("Thing".to_string()))
            .unwrap_err()
            .0,
        "`next` is a `Blueprint(Component)`, so it can't hold the blueprint `Thing`. Give it the name of a \
         module that can `Component`."
    );
    assert_eq!(
        fields
            .set(&m, "next", &Value::Blueprint("Nope".to_string()))
            .unwrap_err()
            .0,
        "There's no module called `Nope`, so `next` can't name it. Check its name as it's \
         written in the program."
    );
    assert_eq!(
        fields
            .set(&m, "next", &Value::Text("Health".to_string()))
            .unwrap_err()
            .0,
        "`next` is a `Blueprint(Component)`, so it can't hold the text \"Health\". Give it the name of \
         a module that can `Component`."
    );
    // A snapshot keeps the blueprint by name, and puts it back.
    let saved = fields.snapshot(&m).unwrap();
    assert!(saved
        .fields
        .contains(&("next".to_string(), Value::Blueprint("Mana".to_string()))));
    fields
        .set(&m, "next", &Value::Blueprint("Health".to_string()))
        .unwrap();
    fields.restore(&m, &saved).unwrap();
    assert_eq!(
        fields.get(&m, "next").unwrap(),
        Value::Blueprint("Mana".to_string())
    );
}
