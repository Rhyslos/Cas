//! Work the engine does, added in 0.37 (docs/host-api.md, "Work the engine does: async methods
//! answered later"): the host's version of an `async` method, marked with `Hosted::later`,
//! starts work and gets a `Pending`; the game's code awaits it, and goes on as the next frame
//! begins once the host answers with `Hosted::finish` or `Hosted::fail`. Calls Cas stops
//! waiting for come back through `Hosted::take_cancelled`, each once.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use cas::debug::{Debugger, Go, Reason, Steer};
use cas::host::{Hosted, Module, Options, Pending, Reload, Status, Value};
use cas::luau::Editing;
use cas::mlua::{Lua, MultiValue, Table};
use cas::project::{translate_hosted_for_editor, Built, Host, InMemory};
use cas::run::Stop;

/// The host's library: a world that finds paths, plans and counts, answered later, and tells
/// the time at once.
const LIBRARY: &str = "\
export data Route {
    int steps;
    float length;
}

export module Entity {
    string name: \"\";
    async method Entity nearest(float range) {
        return nothing;
    }
}

export single module World {
    async method Array(Vector3) findPath(Vector3 from, Vector3 to) {
        return [];
    }
    async method Route plan(int steps) {
        return { steps: steps, length: 0 };
    }
    async method int count() {
        return 0;
    }
    async method clear() {
    }
    method int now() {
        return 0;
    }
}
end
";

type Calls = Rc<RefCell<Vec<(Pending, String)>>>;

/// What the host gives for `World`: each `async` method answered later, its calls kept in
/// order in `calls` for the test to answer, and `now` answered at once.
fn set_up_world(game: &Hosted, calls: Calls) {
    let lua = game.lua();
    let calls_here = calls.clone();
    let world = lua.create_table().unwrap();
    for name in ["findPath", "plan", "count", "clear"] {
        let calls = calls_here.clone();
        let f = lua
            .create_function(move |_, (pending, _, _): (Pending, Table, MultiValue)| {
                calls.borrow_mut().push((pending, name.to_string()));
                Ok(())
            })
            .unwrap();
        world.set(name, game.later(f).unwrap()).unwrap();
    }
    world
        .set("now", lua.create_function(|_, _: Table| Ok(7)).unwrap())
        .unwrap();
    let hosted = lua.create_table().unwrap();
    hosted.set("World", world).unwrap();
    game.helpers().set("hosted", hosted).unwrap();
    // The host's entities: stand-ins named in its own table, which find the nearest later.
    game.lua()
        .load(
            "local V, nearest = ...
             names = setmetatable({}, { __mode = 'k' })
             V.hosted.Entity = {
                 fields = { name = {
                     get = function(e) return names[e] end,
                     set = function(e, v) names[e] = v end,
                 } },
                 nearest = nearest,
             }",
        )
        .call::<()>((game.helpers().clone(), {
            let f = lua
                .create_function(move |_, (pending, _, _): (Pending, Table, f64)| {
                    calls.borrow_mut().push((pending, "nearest".to_string()));
                    Ok(())
                })
                .unwrap();
            game.later(f).unwrap()
        }))
        .unwrap();
}

struct Game {
    hosted: Hosted,
    printed: Rc<RefCell<String>>,
    problems: Rc<RefCell<Vec<Stop>>>,
    calls: Calls,
}

impl Game {
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.hosted.frame(0.25).unwrap();
        }
    }

    fn take_printed(&self) -> String {
        std::mem::take(&mut self.printed.borrow_mut())
    }

    fn take_problems(&self) -> Vec<String> {
        std::mem::take(&mut *self.problems.borrow_mut())
            .into_iter()
            .map(|p| match p {
                Stop::Problem {
                    line: Some(line),
                    message,
                    ..
                } => format!("line {line}: {message}"),
                Stop::Problem { message, .. } => message,
                other => format!("{other:?}"),
            })
            .collect()
    }

    fn take_calls(&self) -> Vec<(Pending, String)> {
        std::mem::take(&mut self.calls.borrow_mut())
    }

    /// The one call made since last asked.
    fn one_call(&self, name: &str) -> Pending {
        let calls = self.take_calls();
        assert_eq!(calls.len(), 1, "one call: {calls:?}");
        assert_eq!(calls[0].1, name);
        calls[0].0
    }

    fn make(&self, module: &str) -> Module {
        let fields = self.hosted.lua().create_table().unwrap();
        self.hosted.attach(module, fields).unwrap()
    }

    /// Calls `module`'s method between frames, as the host's own code would.
    fn call(&self, module: &Module, method: &str, values: &[i64]) {
        self.hosted
            .lua()
            .load(
                "local V, m, key, values = ... \
                 V.begin(function() m[key](m, table.unpack(values)) end)",
            )
            .call::<()>((
                self.hosted.helpers().clone(),
                module.table().clone(),
                format!("v_{method}"),
                values.to_vec(),
            ))
            .unwrap();
    }
}

fn host() -> Host {
    Host {
        library: "game".to_string(),
        fields: vec![("entity".to_string(), "Entity".to_string())],
    }
}

fn built(source: &str, debug: bool, reload: bool) -> Built {
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIBRARY.to_string());
    translate_hosted_for_editor(
        "main.cas",
        "main",
        source,
        &mut files,
        &host(),
        &Editing {
            debug: debug.then(Vec::new),
            reload,
        },
    )
}

fn start(source: &str) -> Game {
    start_with(source, None, |_| {})
}

fn start_with(
    source: &str,
    steer: Option<Box<dyn Steer>>,
    before: impl FnOnce(&mut Hosted),
) -> Game {
    let built = built(source, steer.is_some(), false);
    let program = built.result.as_ref().unwrap_or_else(|m| {
        panic!(
            "mistakes: {:?}",
            m.iter().map(|m| &m.message).collect::<Vec<_>>()
        )
    });
    let printed: Rc<RefCell<String>> = Rc::default();
    let problems: Rc<RefCell<Vec<Stop>>> = Rc::default();
    let into = printed.clone();
    let told = problems.clone();
    let options = Options {
        print: Box::new(move |text| into.borrow_mut().push_str(text)),
        problem: Some(Box::new(move |stop| told.borrow_mut().push(stop))),
        steer,
        ..Options::default()
    };
    let mut hosted = Hosted::new(Lua::new(), program, &built.names, options).unwrap();
    let calls: Calls = Rc::default();
    set_up_world(&hosted, calls.clone());
    before(&mut hosted);
    hosted.start().unwrap();
    Game {
        hosted,
        printed,
        problems,
        calls,
    }
}

fn v3(x: f64, y: f64, z: f64) -> Value {
    Value::Vector3([x, y, z])
}

fn path(points: &[[f64; 3]]) -> Value {
    Value::Array(
        points
            .iter()
            .enumerate()
            .map(|(i, p)| (Value::Int(i as i64), v3(p[0], p[1], p[2])))
            .collect(),
    )
}

fn route(steps: i64, length: f64) -> Value {
    Value::Data {
        name: "Route".to_string(),
        values: vec![
            ("steps".to_string(), Value::Int(steps)),
            ("length".to_string(), Value::Float(length)),
        ],
    }
}

/// The game's code awaits the engine's work, and only that code waits: the rest goes on, and
/// the waiting code goes on as the frame after the answer begins, with the value.
#[test]
fn awaited_work_goes_on_with_the_engines_answer() {
    let mut game = start(
        "\
import World from \"game\";
print(\"asking\");
Array(Vector3) path: await World.findPath([0, 0, 0], [3, 0, 4]);
print(\"path of {path.count()}: {path}\");
end
",
    );
    assert_eq!(game.take_printed(), "asking\n");
    let pending = game.one_call("findPath");
    assert!(game.hosted.is_waiting(pending));
    assert_eq!(game.hosted.status().unwrap(), Status::Busy);
    game.frames(3);
    assert_eq!(game.take_printed(), "");
    assert!(game
        .hosted
        .finish(pending, &path(&[[0.0, 0.0, 0.0], [3.0, 0.0, 4.0]])));
    assert!(!game.hosted.is_waiting(pending));
    // Not yet: the waiting code goes on as the next frame begins.
    assert_eq!(game.take_printed(), "");
    game.frames(1);
    assert_eq!(
        game.take_printed(),
        "path of 2: [[0.0, 0.0, 0.0], [3.0, 0.0, 4.0]]\n"
    );
    assert_eq!(game.hosted.status().unwrap(), Status::Done);
    assert!(game.take_problems().is_empty());
    assert!(game.hosted.take_cancelled().is_empty());
}

/// Data blocks, numbers, `nothing` and a method that gives nothing back, each answered with its
/// own type; calls answered together go on in the order the host answered them, not the order
/// they were made.
#[test]
fn answers_of_every_kind_go_on_in_the_order_given() {
    let mut game = start(
        "\
import World, Route from \"game\";

async method planIt() {
    Route r: await World.plan(3);
    print(\"plan: {r.steps} steps, {r.length} long\");
}
async method countIt() {
    int n: await World.count();
    print(\"count: {n}\");
}
async method clearIt() {
    await World.clear();
    print(\"cleared\");
}
async method noPath() {
    Array(Vector3) p: await World.findPath([0, 0, 0], [9, 9, 9]);
    is p == nothing? then {
        print(\"no path\");
    }
}
planIt();
countIt();
clearIt();
noPath();
print(\"now {World.now()}\");
end
",
    );
    assert_eq!(game.take_printed(), "now 7\n");
    let calls = game.take_calls();
    let names: Vec<&str> = calls.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(names, ["plan", "count", "clear", "findPath"]);
    // Answered last to first.
    assert!(game.hosted.finish(calls[3].0, &Value::Nothing));
    assert!(game.hosted.finish(calls[2].0, &Value::Nothing));
    assert!(game.hosted.finish(calls[1].0, &Value::Int(12)));
    assert!(game.hosted.finish(calls[0].0, &route(3, 4.5)));
    game.frames(1);
    assert_eq!(
        game.take_printed(),
        "no path\ncleared\ncount: 12\nplan: 3 steps, 4.5 long\n"
    );
    assert!(game.take_problems().is_empty());
    assert_eq!(game.hosted.status().unwrap(), Status::Done);
}

/// Finishing twice, after a cancel, or a call never made changes nothing and says so.
#[test]
fn finishing_twice_after_a_cancel_or_never_made_is_passed_over() {
    let mut game = start(
        "\
import World from \"game\";
Task t: World.count();
Task u: World.count();
t.stop();
await u;
print(\"u is done\");
end
",
    );
    let calls = game.take_calls();
    let (t, u) = (calls[0].0, calls[1].0);
    assert_eq!(game.hosted.take_cancelled(), [t]);
    assert!(game.hosted.take_cancelled().is_empty(), "told once");
    assert!(!game.hosted.finish(t, &Value::Int(1)));
    assert!(!game.hosted.fail(t, "too late"));
    assert!(game.hosted.finish(u, &Value::Int(2)));
    assert!(!game.hosted.finish(u, &Value::Int(3)));
    assert!(!game.hosted.finish(Pending(999), &Value::Int(4)));
    game.frames(1);
    assert_eq!(game.take_printed(), "u is done\n");
    assert!(game.take_problems().is_empty());
    assert!(game.hosted.take_cancelled().is_empty());
}

const UNITS: &str = "\
import World from \"game\";

state Mood = [Calm, Hunting];

module Unit {
    state: Mood.Calm;
    Task job: nothing;
    enter Hunting {
        Array(Vector3) p: await World.findPath([0, 0, 0], [1, 0, 0]);
        print(\"found {p.count()}\");
    }
    async method think() {
        int n: await World.count();
        print(\"counted {n}\");
    }
    method begin() {
        job: think();
    }
    method halt() {
        job.stop();
    }
    method hunt() {
        state: Hunting;
    }
    method calm() {
        state: Calm;
    }
    method leave() {
        destroy self;
    }
}
end
";

/// Every way Cas stops waiting tells the host, once: the waiting code stopped, its state left,
/// its module destroyed, and the program quitting.
#[test]
fn every_way_of_stopping_tells_the_host_once() {
    let mut game = start(UNITS);
    let unit = game.make("Unit");

    game.call(&unit, "begin", &[]);
    let p = game.one_call("count");
    game.call(&unit, "halt", &[]);
    assert_eq!(game.hosted.take_cancelled(), [p]);

    game.call(&unit, "hunt", &[]);
    let p = game.one_call("findPath");
    game.frames(2);
    assert!(game.hosted.take_cancelled().is_empty());
    game.call(&unit, "calm", &[]);
    assert_eq!(game.hosted.take_cancelled(), [p]);

    game.call(&unit, "begin", &[]);
    let p = game.one_call("count");
    game.call(&unit, "leave", &[]);
    assert_eq!(game.hosted.take_cancelled(), [p]);

    let other = game.make("Unit");
    game.call(&other, "begin", &[]);
    game.call(&other, "hunt", &[]);
    let calls = game.take_calls();
    game.hosted.quit();
    let mut cancelled = game.hosted.take_cancelled();
    cancelled.sort();
    assert_eq!(cancelled, [calls[0].0, calls[1].0]);
    assert!(game.hosted.take_cancelled().is_empty());
    assert_eq!(game.hosted.status().unwrap(), Status::Quit);

    assert!(!game.hosted.finish(p, &Value::Int(1)));
    game.frames(1);
    assert_eq!(game.take_printed(), "");
    assert!(game.take_problems().is_empty());
}

/// A reload that takes away the state the waiting code was started in drops it, and tells the
/// host; waiting code the new code keeps goes on with its answer.
#[test]
fn a_reload_that_drops_waiting_code_tells_the_host() {
    let mut game = start(UNITS);
    let hunter = game.make("Unit");
    let thinker = game.make("Unit");
    game.call(&hunter, "hunt", &[]);
    let hunting = game.one_call("findPath");
    game.call(&thinker, "begin", &[]);
    let thinking = game.one_call("count");
    let new_code = UNITS
        .replace("[Calm, Hunting]", "[Calm, Resting]")
        .replace("enter Hunting", "enter Resting")
        .replace("state: Hunting;", "state: Resting;");
    let built = built(&new_code, false, true);
    match game.hosted.reload(&built).unwrap() {
        Reload::In { .. } => {}
        Reload::Mistakes { message, .. } => panic!("{message}"),
    }
    assert_eq!(game.hosted.take_cancelled(), [hunting]);
    assert!(game.hosted.finish(thinking, &Value::Int(5)));
    game.frames(1);
    assert_eq!(game.take_printed(), "counted 5\n");
    assert!(game.take_problems().is_empty());
}

/// An answer arriving while the waiting code's module is held is kept, and goes on once it's
/// let go.
#[test]
fn an_answer_for_held_code_waits_until_it_is_let_go() {
    let mut game = start(UNITS);
    let unit = game.make("Unit");
    game.call(&unit, "begin", &[]);
    let p = game.one_call("count");
    game.hosted.hold(unit.table(), true).unwrap();
    assert!(game.hosted.finish(p, &Value::Int(9)));
    game.frames(4);
    assert_eq!(game.take_printed(), "");
    assert_eq!(game.hosted.status().unwrap(), Status::Busy);
    game.hosted.hold(unit.table(), false).unwrap();
    game.frames(1);
    assert_eq!(game.take_printed(), "counted 9\n");
    assert!(game.hosted.take_cancelled().is_empty());
}

/// `await all` and `await first` wait for the engine's work like any task, and kept tasks are
/// awaited later.
#[test]
fn all_first_and_kept_tasks_work_with_the_engines_work() {
    let mut game = start(
        "\
import World from \"game\";
Task a: World.count();
Task b: World.plan(2);
await all(a, b);
print(\"both done\");
await first(World.count(), World.clear());
print(\"one done\");
await a;
print(\"a was done\");
end
",
    );
    let calls = game.take_calls();
    assert!(game.hosted.finish(calls[1].0, &route(2, 1.0)));
    game.frames(1);
    assert_eq!(game.take_printed(), "");
    assert!(game.hosted.finish(calls[0].0, &Value::Int(4)));
    game.frames(1);
    assert_eq!(game.take_printed(), "both done\n");
    let calls = game.take_calls();
    assert_eq!(calls.len(), 2);
    assert!(game.hosted.finish(calls[1].0, &Value::Nothing));
    game.frames(1);
    assert_eq!(game.take_printed(), "one done\na was done\n");
    // The other keeps going, as `first` leaves it, and can still be answered.
    assert!(game.hosted.is_waiting(calls[0].0));
    assert_eq!(game.hosted.status().unwrap(), Status::Busy);
    assert!(game.hosted.finish(calls[0].0, &Value::Int(1)));
    game.frames(1);
    assert_eq!(game.hosted.status().unwrap(), Status::Done);
    assert!(game.take_problems().is_empty());
}

/// A failure is a problem on the line of the code waiting for it, which stops as for any
/// problem in it: a `try` catches it, and other code goes on.
#[test]
fn a_failure_is_a_problem_on_the_waiting_line() {
    let mut game = start(
        "\
import World from \"game\";
async method careful() {
    try {
        int n: await World.count();
        print(\"never {n}\");
    } error (string message) {
        print(\"caught: {message}\");
    }
}
async method careless() {
    Array(Vector3) p: await World.findPath([0, 0, 0], [1, 1, 1]);
    print(\"never {p}\");
}
careful();
careless();
World.clear();
print(\"going on\");
end
",
    );
    assert_eq!(game.take_printed(), "going on\n");
    let calls = game.take_calls();
    assert!(game
        .hosted
        .fail(calls[0].0, "The world isn't ready: load a level first."));
    assert!(game.hosted.fail(
        calls[1].0,
        "There's no way there: the target is inside a wall."
    ));
    assert!(game.hosted.fail(calls[2].0, "Nothing to clear."));
    game.frames(1);
    assert_eq!(
        game.take_printed(),
        "caught: `World.count` couldn't finish: The world isn't ready: load a level first.\n"
    );
    assert_eq!(
        game.take_problems(),
        [
            "line 11: `World.findPath` couldn't finish: There's no way there: the target is \
             inside a wall.",
            "line 16: `World.clear` couldn't finish: Nothing to clear."
        ]
    );
    assert_eq!(game.hosted.status().unwrap(), Status::Done);
    assert!(game.hosted.take_cancelled().is_empty());
}

/// An answer that clearly isn't what the method gives back is a plain problem on the waiting
/// line, saying what it should be and where to put it right.
#[test]
fn answers_of_the_wrong_kind_are_plain_problems() {
    let mut game = start(
        "\
import World, Route from \"game\";
async method one() {
    Array(Vector3) p: await World.findPath([0, 0, 0], [1, 1, 1]);
}
async method two() {
    int n: await World.count();
}
async method three() {
    Route r: await World.plan(1);
}
async method four() {
    await World.clear();
}
one();
two();
three();
four();
end
",
    );
    let calls = game.take_calls();
    assert!(game.hosted.finish(calls[0].0, &Value::Int(3)));
    assert!(game.hosted.finish(calls[1].0, &Value::Float(2.5)));
    assert!(game.hosted.finish(
        calls[2].0,
        &Value::Data {
            name: "Route".into(),
            values: vec![("steps".into(), Value::Int(1))]
        }
    ));
    assert!(game.hosted.finish(calls[3].0, &Value::Text("done".into())));
    game.frames(1);
    let from_host = " The answer came from the host (the engine), so it's put right there.";
    assert_eq!(
        game.take_problems(),
        [
            format!(
                "line 3: `World.findPath`'s answer is an `Array(Vector3)`, so it can't hold 3, an \
                 `int`. Give it an array whose items are each a `Vector3`, like [1, 2, 3].\
                 {from_host}"
            ),
            format!(
                "line 6: `World.count`'s answer is an `int`, a whole number, so it can't hold \
                 2.5, a `float`. Give it a whole number, like 3.{from_host}"
            ),
            format!(
                "line 9: `World.plan`'s answer needs every value of a `Route`, and `length` is \
                 missing. Give it all of them: `steps` and `length`.{from_host}"
            ),
            format!(
                "line 12: `World.clear` gives nothing back, so the host finishes it with \
                 nothing, and it was given the text \"done\".{from_host}"
            ),
        ]
    );
}

/// A host in Luau marks its method with `V.later` and answers with `V.finish` and `V.fail`,
/// checked the same way; an answer given while the call starts needs no wait at all.
#[test]
fn a_host_in_luau_answers_with_v_finish() {
    let mut game = start_with(
        "\
import World from \"game\";
int n: await World.count();
print(\"at once: {n}\");
Array(Vector3) p: await World.findPath([0, 0, 0], [1, 2, 3]);
print(\"later: {p}\");
Array(Vector3) q: await World.findPath([0, 0, 0], [1, 2, 3]);
end
",
        None,
        |hosted| {
            hosted
                .lua()
                .load(
                    "local V = ...
                     local world = V.hosted.World
                     waiting = {}
                     world.count = V.later(function(pending, self) V.finish(pending, 5) end)
                     world.findPath = V.later(function(pending, self, from, to)
                         table.insert(waiting, { pending, to })
                     end)",
                )
                .call::<()>(hosted.helpers())
                .unwrap();
        },
    );
    assert_eq!(game.take_printed(), "at once: 5\n");
    let answer = |game: &Game, value: &str| -> bool {
        game.hosted
            .lua()
            .load(format!(
                "local V = ... local w = table.remove(waiting, 1) return V.finish(w[1], {value})"
            ))
            .call(game.hosted.helpers())
            .unwrap()
    };
    assert!(answer(&game, "V.list({ w[2] }, 'Vector3')"));
    game.frames(1);
    assert_eq!(game.take_printed(), "later: [[1.0, 2.0, 3.0]]\n");
    assert!(answer(&game, "\"no path\""));
    game.frames(1);
    assert_eq!(
        game.take_problems(),
        [
            "line 6: `World.findPath`'s answer is an `Array(Vector3)`, so it can't hold the text \
             \"no path\". Give it an array whose items are each a `Vector3`, like [1, 2, 3]. \
             The answer came from the host (the engine), so it's put right there."
        ]
    );
}

/// What `V.hosted` gives is checked as the program starts: `V.later` only for an `async`
/// method, and only around a function.
#[test]
fn v_later_is_checked_as_the_program_starts() {
    let built = built(
        "import World from \"game\";\nprint(World.now());\nend\n",
        false,
        false,
    );
    let program = built.result.as_ref().unwrap();
    let mut game = Hosted::new(Lua::new(), program, &built.names, Options::default()).unwrap();
    set_up_world(&game, Rc::default());
    game.lua()
        .load("local V = ... V.hosted.World.now = V.later(function() end)")
        .call::<()>(game.helpers())
        .unwrap();
    let Err(Stop::Problem { message, .. }) = game.start() else {
        panic!("a problem");
    };
    assert_eq!(
        message,
        "`V.hosted.World.now` is answered later (`V.later`), and only an `async` method can be, \
         since the game's code waits for it with `await`. Write it `async method` in the \
         library's `World`, or give a function that answers at once: `now = function(self, …) \
         … end`."
    );

    let game = Hosted::new(Lua::new(), program, &built.names, Options::default()).unwrap();
    let refused = game
        .lua()
        .load("local V = ... V.later(3)")
        .call::<()>(game.helpers())
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains(
            "`V.later` takes the host's version of an `async` method, a function given the \
             call's `Pending` first, then the module and what the method takes, like `findPath \
             = V.later(function(pending, self, from, to) engine.find_path(pending, from, to) \
             end)`, and was given the number 3"
        ),
        "{refused}"
    );
}

/// The engine's worker threads carry a `Pending` and send back what they found; the host
/// answers on its own thread, between frames.
#[test]
fn worker_threads_carry_pending_calls() {
    use std::sync::mpsc;
    use std::thread;

    let mut game = start(
        "\
import World from \"game\";
module Walker {
    async method walk(int i) {
        Array(Vector3) p: await World.findPath([0, 0, 0], [i, 0, 0]);
        print(\"walker {i}: {p.count()} steps\");
    }
}
loop (int i: 0; i < 4; i +: 1) {
    Walker w: new Walker;
    w.walk(i);
}
end
",
    );
    let (send, found) = mpsc::channel::<(Pending, usize)>();
    let workers: Vec<_> = game
        .take_calls()
        .into_iter()
        .enumerate()
        .map(|(i, (pending, _))| {
            let send = send.clone();
            thread::spawn(move || send.send((pending, i + 1)).unwrap())
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    drop(send);
    let mut answers: Vec<(Pending, usize)> = found.iter().collect();
    answers.sort();
    for (pending, steps) in answers {
        let points: Vec<[f64; 3]> = (0..steps).map(|s| [s as f64, 0.0, 0.0]).collect();
        assert!(game.hosted.finish(pending, &path(&points)));
    }
    game.frames(1);
    assert_eq!(
        game.take_printed(),
        "walker 0: 1 steps\nwalker 1: 2 steps\nwalker 2: 3 steps\nwalker 3: 4 steps\n"
    );
}

#[derive(Default)]
struct Seen {
    pauses: Vec<(Reason, usize)>,
    waiting: Vec<(String, usize)>,
}

struct Stepper {
    answers: Vec<Go>,
    seen: Rc<RefCell<Seen>>,
}

impl Steer for Stepper {
    fn paused(&mut self, d: &mut Debugger<'_>) -> Go {
        let info = d.pause_info().unwrap();
        let line = info.frames.first().map_or(0, |f| f.line);
        self.seen.borrow_mut().pauses.push((info.reason, line));
        if self.answers.is_empty() {
            Go::Continue
        } else {
            self.answers.remove(0)
        }
    }

    fn waiting(&mut self, file: &str, line: usize) {
        self.seen
            .borrow_mut()
            .waiting
            .push((file.to_string(), line));
    }
}

/// Stepping over a line that awaits the engine's work: the host is told the code is waiting,
/// and the step ends on the next line once the answer has come.
#[test]
fn the_debugger_steps_over_waiting_for_the_engine() {
    let seen: Rc<RefCell<Seen>> = Rc::default();
    let steer = Stepper {
        answers: vec![Go::StepOver, Go::StepOver, Go::Continue],
        seen: seen.clone(),
    };
    let mut game = start_with(
        "\
import World from \"game\";
print(\"one\");
int n: await World.count();
print(\"counted {n}\");
end
",
        Some(Box::new(steer)),
        |hosted| {
            hosted.debugger(|d| d.set_breakpoints("main.cas", &[2]));
        },
    );
    assert_eq!(
        seen.borrow().pauses,
        [(Reason::Breakpoint, 2), (Reason::Step, 3)]
    );
    let p = game.one_call("count");
    game.frames(2);
    assert_eq!(seen.borrow().waiting, [("main.cas".to_string(), 3)]);
    assert_eq!(game.take_printed(), "one\n");
    assert!(game.hosted.finish(p, &Value::Int(8)));
    game.frames(1);
    assert_eq!(
        seen.borrow().pauses,
        [
            (Reason::Breakpoint, 2),
            (Reason::Step, 3),
            (Reason::Step, 4)
        ]
    );
    assert_eq!(game.take_printed(), "counted 8\n");
}

/// A small random number maker, so the fuzz test is the same every run.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

const FUZZ: &str = "\
import World from \"game\";

state Mood = [Calm, Hunting];

module Unit {
    state: Mood.Calm;
    Task job: nothing;
    enter Hunting {
        Array(Vector3) p: await World.findPath([0, 0, 0], [1, 0, 0]);
    }
    async method think() {
        int n: await World.count();
    }
    async method both() {
        await all(World.count(), World.plan(2));
    }
    async method race() {
        await first(World.count(), World.clear());
    }
    method start(int how) {
        is how == 0? then { job: think(); }
        is how == 1? then { state: Hunting; }
        is how == 2? then { job: both(); }
        is how == 3? then { job: race(); }
        is how == 4? then { World.count(); }
    }
    method halt(int how) {
        is how == 0 && job != nothing? then { job.stop(); }
        is how == 1? then { state: Calm; }
        is how == 2? then { destroy self; }
    }
}
end
";

/// Random orders of starting, answering, failing and stopping, with holds: nothing breaks, no
/// waiting code is left stuck, and every call is either answered or told cancelled, exactly
/// once.
#[test]
fn random_orders_never_leave_waiting_code_stuck() {
    for seed in 1..=40u64 {
        let mut random = Random(seed * 7919 + 1);
        let mut game = start(FUZZ);
        let mut units: Vec<Module> = (0..4).map(|_| game.make("Unit")).collect();
        let mut made: Vec<(Pending, String)> = Vec::new();
        let mut answered: HashSet<Pending> = HashSet::new();
        let mut cancelled: Vec<Pending> = Vec::new();
        for _ in 0..120 {
            let unit = units[random.below(units.len())].clone();
            match random.below(9) {
                0 | 1 => game.call(&unit, "start", &[random.below(5) as i64]),
                2 => game.call(&unit, "halt", &[random.below(3) as i64]),
                3..=5 => {
                    if !made.is_empty() {
                        let (p, name) = made[random.below(made.len())].clone();
                        let value = match (name.as_str(), random.below(4)) {
                            (_, 0) => Value::Nothing,
                            ("count", _) => Value::Int(3),
                            ("plan", _) => route(2, 1.0),
                            ("findPath", _) => path(&[[1.0, 0.0, 0.0]]),
                            _ => Value::Nothing,
                        };
                        let took = if random.below(5) == 0 {
                            game.hosted.fail(p, "It went wrong.")
                        } else {
                            game.hosted.finish(p, &value)
                        };
                        if took {
                            assert!(answered.insert(p), "{p:?} answered twice");
                        }
                    }
                }
                6 => {
                    let held = random.below(2) == 0;
                    // A destroyed unit can't be held: refused plainly, which is fine here.
                    let _ = game.hosted.hold(unit.table(), held);
                }
                7 => units.push(game.make("Unit")),
                _ => game.frames(1),
            }
            made.extend(game.take_calls());
            cancelled.extend(game.hosted.take_cancelled());
        }
        // Let everything go, answer everything still waiting, and run on.
        for unit in &units {
            let _ = game.hosted.hold(unit.table(), false);
        }
        for (p, _) in &made {
            if game.hosted.is_waiting(*p) {
                assert!(game.hosted.finish(*p, &Value::Nothing));
                answered.insert(*p);
            }
        }
        game.frames(2);
        made.extend(game.take_calls());
        cancelled.extend(game.hosted.take_cancelled());
        assert_eq!(game.hosted.status().unwrap(), Status::Done, "seed {seed}");
        let told: HashSet<Pending> = cancelled.iter().copied().collect();
        assert_eq!(
            told.len(),
            cancelled.len(),
            "seed {seed}: a cancel told twice"
        );
        for (p, _) in &made {
            assert!(
                answered.contains(p) != told.contains(p),
                "seed {seed}: {p:?} is answered {} and cancelled {}",
                answered.contains(p),
                told.contains(p)
            );
        }
        game.hosted.quit();
        assert!(game.hosted.take_cancelled().is_empty(), "seed {seed}");
    }
}

/// A stand-in's own `async` method is answered later too, with a module of the kind it gives
/// back; another kind is a plain problem.
#[test]
fn a_stand_ins_method_is_answered_with_a_module() {
    let mut game = start(
        "\
import Entity from \"game\";
module Looker {
    async method look() {
        Entity e: await entity.nearest(5);
        print(\"nearest is {e.name}\");
    }
}
end
",
    );
    let stand_in = |name: &str| -> Table {
        game.hosted
            .lua()
            .load(format!(
                "local V = ... local e = V.stand_in('Entity') names[e] = '{name}' return e"
            ))
            .call(game.hosted.helpers())
            .unwrap()
    };
    let me = stand_in("me");
    let them = stand_in("them");
    let fields = game.hosted.lua().create_table().unwrap();
    fields.set("entity", me).unwrap();
    let looker = game.hosted.attach("Looker", fields).unwrap();
    game.call(&looker, "look", &[]);
    let p = game.one_call("nearest");
    assert!(game.hosted.finish(p, &Value::Module(Module(them))));
    game.frames(1);
    assert_eq!(game.take_printed(), "nearest is them\n");

    game.call(&looker, "look", &[]);
    let p = game.one_call("nearest");
    assert!(game.hosted.finish(p, &Value::Module(looker.clone())));
    game.frames(1);
    assert_eq!(
        game.take_problems(),
        [
            "line 4: `Entity.nearest`'s answer is an `Entity`, so it can't hold a `Looker`. Give \
             it an `Entity`, or a module built on one. The answer came from the host (the \
             engine), so it's put right there."
        ]
    );
}

/// Work started from code that isn't awaiting it (an `update`, alongside) that fails is shown
/// on the line that called it; a host's function that goes wrong as it starts the work is a
/// problem on that line too, and the host is told to drop it.
#[test]
fn problems_without_awaiting_code_name_the_calling_line() {
    let mut game = start_with(
        "\
import World from \"game\";
module Ticker {
    bool asked: false;
    update {
        is not asked? then {
            asked: true;
            World.count();
        }
    }
}
Ticker t: new Ticker;
World.plan(1);
end
",
        None,
        |hosted| {
            hosted
                .lua()
                .load(
                    "local V = ...
                     V.hosted.World.plan = V.later(function(pending, self, steps)
                         error('The planner is switched off: turn it on in the settings.', 0)
                     end)",
                )
                .call::<()>(hosted.helpers())
                .unwrap();
        },
    );
    let planned = game.hosted.take_cancelled();
    assert_eq!(planned.len(), 1);
    assert_eq!(
        game.take_problems(),
        ["line 12: The planner is switched off: turn it on in the settings."]
    );
    game.frames(1);
    let p = game.one_call("count");
    assert!(game.hosted.fail(p, "No world loaded yet."));
    game.frames(1);
    assert_eq!(
        game.take_problems(),
        ["line 7: `World.count` couldn't finish: No world loaded yet."]
    );
    assert_eq!(game.hosted.status().unwrap(), Status::Busy);
}

/// `Hosted::finish_lua` answers with Cas's own Luau value, made with the stable helpers, checked
/// for what it is as `V.finish` checks it.
#[test]
fn finish_lua_answers_with_cas_own_values() {
    let mut game = start(
        "\
import World from \"game\";
Array(Vector3) p: await World.findPath([0, 0, 0], [1, 2, 3]);
print(\"got {p}\");
int n: await World.count();
end
",
    );
    let p = game.one_call("findPath");
    let made: cas::mlua::Value = game
        .hosted
        .lua()
        .load("local V = ... return V.list({ V.vector3(1, 2, 3) }, 'Vector3')")
        .call(game.hosted.helpers())
        .unwrap();
    assert!(game.hosted.finish_lua(p, made));
    game.frames(1);
    assert_eq!(game.take_printed(), "got [[1.0, 2.0, 3.0]]\n");
    let p = game.one_call("count");
    let answers = game.hosted.answers();
    assert!(answers.finish_lua(p, cas::mlua::Value::Number(2.5)));
    assert!(!answers.finish_lua(p, cas::mlua::Value::Number(2.0)));
    game.frames(1);
    assert_eq!(
        game.take_problems(),
        [
            "line 4: `World.count`'s answer is an `int`, a whole number, so it can't hold 2.5, a \
             `float`. Give it a whole number, like 3. The answer came from the host (the \
             engine), so it's put right there."
        ]
    );
}

/// Under `strict;`, a failure stops the whole program, as any problem does there.
#[test]
fn under_strict_a_failure_stops_the_program() {
    let mut game = start(
        "\
strict;
import World from \"game\";
int n: await World.count();
print(\"never {n}\");
end
",
    );
    let p = game.one_call("count");
    assert!(game
        .hosted
        .fail(p, "The world isn't ready: load a level first."));
    let Err(Stop::Problem { line, message, .. }) = game.hosted.frame(0.25) else {
        panic!("the program stops");
    };
    assert_eq!(line, Some(3));
    assert_eq!(
        message,
        "`World.count` couldn't finish: The world isn't ready: load a level first."
    );
    assert_eq!(game.take_printed(), "");
}
