//! The stable host tools added in 0.20.3 (docs/host-api.md): a thing's event sent by the host
//! (`Hosted::send` from Rust, `V.send_from` from Luau), heard at once between frames and as
//! the running code ends inside it, every refusal word for word; a module of the host's
//! library made with values (`V.attach_with`); going through an array given to a host's call
//! (`V.each`); and stopping with a plain message and the caller's file and line (`V.stop`).

use std::cell::RefCell;
use std::rc::Rc;

use cas::host::{Hosted, Module, Options, Value};
use cas::mlua::{Function, Lua, Table};
use cas::project::{translate_hosted, Host, InMemory};
use cas::run::Stop;

/// The host's library: an entity with events of its own, and a `Hit` its calls give back.
const LIBRARY: &str = "\
export state FrameEvent = [Step, Swing];
export module Hit {
    
        Vector2 point: [0, 0];
        float distance: 0;
    
}
export module Entity {
    event Landed();
    event Frame(FrameEvent which);
    event Pushed(Vector2 by, int times);
    method move() { }
    method Hit trace() { return nothing; }
    method int total(Array(int) numbers) { return 0; }
    method bool tileAt(Vector2 cell) { return false; }
}
end
";

const GAME: &str = "\
import Entity, FrameEvent, Hit from \"game\";

module Walker {
    link entity.Landed: landed;
    link entity.Frame: frame;
    link entity.Pushed: pushed;
    method landed() {
        print(\"landed\");
    }
    method frame(FrameEvent which) {
        print(\"frame {which}\");
    }
    method pushed(Vector2 by, int times) {
        print(\"pushed {by} {times}\");
    }
    update {
        print(\"update starts\");
        entity.move();
        print(\"update ends\");
    }
}

module Probe {
    init {
        Hit hit: entity.trace();
        print(hit.point, hit.distance, hit.entity == entity);
        print(entity.total([1, 2, 3]), entity.total([]));
    }
}

module Tiler {
    init {
        print(entity.tileAt(nothing));
    }
}

module Quiet {
    
        int hp: 3;
    
}

module Door {
    event Opened(string by);
    link Opened: ring;
    method ring(string by) {
        print(\"ring, opened by {by}\");
    }
}

module Gate like Door {
}
end
";

/// The host's side, using the stable tools only: an entity is the host's own stand-in for
/// the library's `Entity`, named by its metatable's `__shown`, as Cascade Engine's are.
const HOST_LUAU: &str = r#"
local V, say = ...
local methods = {}
local meta = { __shown = "Entity" }
meta.__index = function(_, key)
	return methods[key]
end
-- Its move lands it: sent from inside running code, so heard as that code ends.
methods.v_move = function(e)
	V.send_from(e, "Landed")
	say("moved")
end
methods.v_trace = function(e)
	return V.attach_with("Hit", { entity = e }, { point = V.vector2(1, 2), distance = 2.5 })
end
methods.v_total = function(_, numbers)
	local sum = 0
	for _, n in V.each(numbers) do
		sum += n
	end
	return sum
end
methods.v_tileAt = function(_, cell)
	if cell == nil then
		V.stop("entity.tileAt( … ) was given nothing: give it a cell, like `[3, 0]`.")
	end
	return false
end
return setmetatable({}, meta)
"#;

struct Game {
    hosted: Hosted,
    printed: Rc<RefCell<String>>,
    /// The host's entity.
    thing: Table,
    /// Prints a host's line where Cas's `print` goes.
    say: Function,
}

impl Game {
    fn put_on(&self, module: &str) -> Module {
        let fields = self.hosted.lua().create_table().unwrap();
        fields.set("entity", self.thing.clone()).unwrap();
        self.hosted.attach(module, fields).unwrap()
    }

    fn take_printed(&self) -> String {
        std::mem::take(&mut self.printed.borrow_mut())
    }

    /// Runs Luau with `V` and the host's entity, giving its error's plain message.
    fn refusal(&self, code: &str) -> String {
        let f: Function = self
            .hosted
            .lua()
            .load(format!("local V, thing = ... {code}"))
            .into_function()
            .unwrap();
        let error = f
            .call::<()>((self.hosted.helpers(), &self.thing))
            .expect_err(code);
        let text = match error {
            cas::mlua::Error::RuntimeError(text) => text,
            other => other.to_string(),
        };
        text.split("\nstack traceback:").next().unwrap().to_string()
    }
}

fn start() -> Game {
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIBRARY.to_string());
    let host = Host {
        library: "game".to_string(),
        fields: vec![("entity".to_string(), "Entity".to_string())],
    };
    let built = translate_hosted("main.cas", "main", GAME, &mut files, false, &host);
    let program = built.result.unwrap_or_else(|m| {
        panic!(
            "mistakes: {:?}",
            m.iter().map(|m| &m.message).collect::<Vec<_>>()
        )
    });
    let printed: Rc<RefCell<String>> = Rc::default();
    let into = printed.clone();
    let options = Options {
        print: Box::new(move |text| into.borrow_mut().push_str(text)),
        ..Options::default()
    };
    let mut hosted = Hosted::new(Lua::new(), &program, &built.names, options).unwrap();
    // The host's own lines go where Cas's `print` does, so their order shows.
    let into = printed.clone();
    let say = hosted
        .lua()
        .create_function(move |_, text: String| {
            into.borrow_mut().push_str(&format!("{text}\n"));
            Ok(())
        })
        .unwrap();
    let thing: Table = hosted
        .lua()
        .load(HOST_LUAU)
        .call((hosted.helpers(), say.clone()))
        .unwrap();
    hosted.start().unwrap();
    Game {
        hosted,
        printed,
        thing,
        say,
    }
}

fn message(stop: Stop) -> String {
    match stop {
        Stop::Problem { message, .. } => message,
        Stop::Mistakes(m) => panic!("mistakes: {}", m.len()),
    }
}

/// Between frames, the host's event is heard at once, as one sent at the top of a file is.
#[test]
fn an_event_sent_from_rust_between_frames_is_heard_at_once() {
    let mut game = start();
    game.put_on("Walker");
    game.hosted
        .send(
            &game.thing,
            "Frame",
            &[Value::Option {
                state: "FrameEvent".into(),
                option: "Step".into(),
            }],
        )
        .unwrap();
    assert_eq!(game.take_printed(), "frame Step\n");
    game.hosted
        .send(
            &game.thing,
            "Pushed",
            &[Value::Vector2([1.0, -2.0]), Value::Int(3)],
        )
        .unwrap();
    game.hosted.send(&game.thing, "Landed", &[]).unwrap();
    assert_eq!(game.take_printed(), "pushed [1.0, -2.0] 3\nlanded\n");
    assert!(game.hosted.take_problems().is_empty());
}

/// From Luau, `V.send_from` between frames is heard at once too; inside running code (a host's
/// call from `update`), it's heard as that code ends, as Cas's own `send` is.
#[test]
fn v_send_from_is_heard_at_once_between_frames_and_as_running_code_ends_inside_it() {
    let mut game = start();
    game.put_on("Walker");
    let send: Function = game
        .hosted
        .lua()
        .load(r#"local V, thing, say = ... return function() V.send_from(thing, "Frame", V.option("FrameEvent", "Swing")) say("sent") end"#)
        .call((game.hosted.helpers(), &game.thing, game.say.clone()))
        .unwrap();
    send.call::<()>(()).unwrap();
    assert_eq!(game.take_printed(), "frame Swing\nsent\n");
    game.hosted.frame(1.0 / 60.0).unwrap();
    assert_eq!(
        game.take_printed(),
        "update starts\nmoved\nupdate ends\nlanded\n"
    );
    assert!(game.hosted.take_problems().is_empty());
}

/// A module of the program sends its own events from Rust too, and one with no events says so.
#[test]
fn a_programs_own_module_sends_its_events_and_one_without_events_says_so() {
    let game = start();
    let quiet = game.put_on("Quiet");
    let stop = game
        .hosted
        .send(quiet.table(), "Opened", &[])
        .expect_err("Quiet has no events");
    assert_eq!(
        message(stop),
        "`Quiet` has no events, so it has none called `Opened`. A module's events are written in \
         it, like `event Landed();`."
    );
}

/// Every refusal from Rust, word for word: nothing is sent.
#[test]
fn hosted_send_refuses_plainly_and_sends_nothing() {
    let game = start();
    game.put_on("Walker");
    let step = || Value::Option {
        state: "FrameEvent".into(),
        option: "Step".into(),
    };
    let cases: Vec<(&str, Vec<Value>)> = vec![
        ("Fram", vec![]),
        ("Frame", vec![]),
        ("Frame", vec![step(), step()]),
        ("Frame", vec![Value::Int(3)]),
        (
            "Frame",
            vec![Value::Option {
                state: "FrameEvent".into(),
                option: "Jump".into(),
            }],
        ),
        (
            "Pushed",
            vec![Value::Vector2([0.0, 1.0]), Value::Float(1.5)],
        ),
    ];
    let mut out = String::new();
    for (event, values) in cases {
        let stop = game
            .hosted
            .send(&game.thing, event, &values)
            .expect_err(event);
        out.push_str(&message(stop));
        out.push('\n');
    }
    let plain = game.hosted.lua().create_table().unwrap();
    let stop = game.hosted.send(&plain, "Landed", &[]).expect_err("plain");
    out.push_str(&message(stop));
    out.push('\n');
    assert_eq!(
        out,
        "`Entity` has no event called `Fram`. Its events are `Landed`, `Frame` and `Pushed`.\n\
         `Entity.Frame` carries 1 value (`event Frame(FrameEvent which);`), and was sent with \
         no values. Send it with exactly what it carries.\n\
         `Entity.Frame` carries 1 value (`event Frame(FrameEvent which);`), and was sent with 2 \
         values. Send it with exactly what it carries.\n\
         `Entity.Frame`'s `which` is a `FrameEvent`, so it can't hold 3, an `int`. Give it one \
         of `FrameEvent`'s options: `Step` or `Swing`.\n\
         `FrameEvent` has no option `Jump`, so `Entity.Frame`'s `which` can't be given it. Its \
         options are `Step` and `Swing`.\n\
         `Entity.Pushed`'s `times` is an `int`, a whole number, so it can't hold 1.5, a \
         `float`. Give it a whole number, like 2.\n\
         `send` sends an event of one of the game's things: a module Cas made, or the host's \
         own stand-in for a module of its library, with the module's name in its metatable's \
         `__shown`. This was a table.\n"
    );
    assert_eq!(game.take_printed(), "", "nothing was heard");
}

/// The same refusals from Luau, and what only Luau can get wrong.
#[test]
fn v_send_from_refuses_plainly() {
    let game = start();
    let cases = [
        r#"V.send_from(nil, "Landed")"#,
        r#"V.send_from(thing, 42)"#,
        r#"V.send_from(thing, "Frame", "Step")"#,
        r#"V.send_from(thing, "Landed", 1)"#,
    ];
    let mut out = String::new();
    for case in cases {
        out.push_str(&game.refusal(case));
        out.push('\n');
    }
    assert_eq!(
        out,
        "`V.send_from` sends an event of one of the game's things, and was given nothing \
         instead. Give it the thing, like `V.send_from(entity, \"Landed\")`.\n\
         `V.send_from` takes the event's name as text, like `\"Landed\"`, and was given the \
         number 42.\n\
         `Entity.Frame`'s `which` is a `FrameEvent`, so it can't hold the text \"Step\". Give \
         it one of `FrameEvent`'s options: `Step` or `Swing`.\n\
         `Entity.Landed` carries no values (`event Landed();`), and was sent with 1 value. Send \
         it with exactly what it carries.\n"
    );
}

/// A host's call gives back a module of its library made with values, and goes through an
/// array it was given.
#[test]
fn a_hosts_call_makes_a_module_with_values_and_goes_through_an_array() {
    let game = start();
    game.put_on("Probe");
    assert_eq!(game.take_printed(), "[1.0, 2.0] 2.5 true\n6 0\n");
}

/// `V.attach_with` refuses plainly, as `V.field_set` does, and `V.each` anything not an array.
#[test]
fn v_attach_with_and_v_each_refuse_plainly() {
    let game = start();
    let cases = [
        r#"V.attach_with("Hit", {}, { pointy = V.vector2(1, 2) })"#,
        r#"V.attach_with("Hit", {}, { distance = "far" })"#,
        r#"V.attach_with("Hit", {}, 3)"#,
        r#"V.attach_with("Nobody", {}, {})"#,
        r#"for _ in V.each(nil) do end"#,
        r#"for _ in V.each(V.vector2(1, 2)) do end"#,
        r#"V.stop(7)"#,
    ];
    let mut out = String::new();
    for case in cases {
        out.push_str(&game.refusal(case));
        out.push('\n');
    }
    assert_eq!(
        out,
        "`Hit` has no field called `pointy`. Its fields are `point` and `distance`.\n\
         `distance` is a `float`, so it can't hold the text \"far\". Give it a number, like \
         2.5.\n\
         `V.attach_with` takes the starting values as a table of fields by name, like `{ hp = \
         4 }`, and was given the number 3.\n\
         There's no module called `Nobody` to put on this.\n\
         `V.each` goes through an array's keys and items, and was given nothing. Give it an \
         array, like `for key, item in V.each(list) do … end`; ask whether a value is nothing \
         first.\n\
         `V.each` goes through an array's keys and items, and was given a `Vector2`. Give it an \
         array, like `for key, item in V.each(list) do … end`; ask whether a value is nothing \
         first.\n\
         `V.stop` takes the message to show, as text, like `V.stop(\"entity.tileAt( … ) was \
         given nothing.\")`, and was given a number.\n"
    );
}

/// `V.stop` in a host's call stops the code that called it, shown like Cas's own problems,
/// with the caller's file and line.
#[test]
fn v_stop_names_the_callers_file_and_line() {
    let mut game = start();
    game.put_on("Tiler");
    let problems = game.hosted.take_problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    match &problems[0] {
        Stop::Problem {
            file,
            line,
            message,
        } => {
            assert_eq!((*file, *line), (0, Some(33)));
            assert_eq!(
                message,
                "entity.tileAt( … ) was given nothing: give it a cell, like `[3, 0]`."
            );
        }
        other => panic!("{other:?}"),
    }
}

/// A module of the program sends its own events from Rust, and those of the module it's
/// built on.
#[test]
fn a_programs_module_sends_its_own_events_and_those_it_is_built_on() {
    let game = start();
    let door = game.put_on("Door");
    let gate = game.put_on("Gate");
    game.hosted
        .send(door.table(), "Opened", &[Value::Text("the wind".into())])
        .unwrap();
    game.hosted
        .send(gate.table(), "Opened", &[Value::Text("a goat".into())])
        .unwrap();
    assert_eq!(
        game.take_printed(),
        "ring, opened by the wind\nring, opened by a goat\n"
    );
}
