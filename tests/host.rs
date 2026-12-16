//! Running inside a host (RULEBOOK section 18): a host gives a program its library, fields
//! every module gets, and methods it fills in itself. These tests are a small game engine's
//! side of it, made here: a library `game` with an `Entity` (its place, turn, size and
//! mirrored), the game's `Action`s and `Input`, and every module given `entity`. The host keeps
//! its things in a Rust table; their parts are read and written as Cas uses them.

use cas::mlua::{Function, Lua, Table, Value};
use cas::project::{translate_hosted, Host, InMemory};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The host's library, as a game engine might write it. The methods are stand-ins for
/// running outside the host: the host fills in its own.
const LIBRARY: &str = r#"
-- A thing in the game. The host fills in a module's `entity` with one.
export module Entity {
    
        Vector2 position: [0, 0];
        float turn: 0;
        float size: 1;
        bool mirrored: false;
    
}

export state Action = [Move, Jump];

export single module Input {
    method bool isPressed(Action action) { return false; }
    method bool isHeld(Action action) { return false; }
    method bool isReleased(Action action) { return false; }
    method Vector2 axis(Action action) { return [0, 0]; }
}
end
"#;

/// The host's side, in Luau: things whose parts go to the host's table, and `Input`'s
/// methods reading the host's actions.
const HOST_LUAU: &str = r#"
local V, host = ...
local ids = setmetatable({}, { __mode = "k" })
local meta = { __shown = "Entity" }
meta.__index = function(e, key)
    local id = ids[e]
    if key == "__gone" then return not host.exists(id) end
    if key == "v_position" then local x, y = host.position(id); return V.v2(x, y) end
    if key == "v_turn" then return math.deg(host.turn(id)) end
    if key == "v_size" then return host.size(id) end
    if key == "v_mirrored" then return host.mirrored(id) end
    return nil
end
meta.__newindex = function(e, key, value)
    local id = ids[e]
    if key == "v_position" then host.set_position(id, value.x, value.y)
    elseif key == "v_turn" then host.set_turn(id, math.rad(value))
    elseif key == "v_size" then host.set_size(id, value)
    elseif key == "v_mirrored" then host.set_mirrored(id, value) end
end
local made = {}
local function entity(id)
    if made[id] == nil then
        local e = setmetatable({}, meta)
        ids[e] = id
        made[id] = e
    end
    return made[id]
end
V.hosted = {
    Input = {
        isPressed = function(_, action) return host.action(action.path, 1) end,
        isHeld = function(_, action) return host.action(action.path, 2) end,
        isReleased = function(_, action) return host.action(action.path, 3) end,
        axis = function(_, action) local x, y = host.axis(action.path); return V.v2(x, y) end,
    },
}
return function(name, id) return V.attach(name, { entity = entity(id) }) end
"#;

/// A thing in the small engine: place, turn (radians, anticlockwise), size and mirrored.
#[derive(Clone, Debug, PartialEq)]
struct Thing {
    x: f64,
    y: f64,
    turn: f64,
    size: f64,
    mirrored: bool,
}

impl Default for Thing {
    fn default() -> Self {
        Thing {
            x: 0.0,
            y: 0.0,
            turn: 0.0,
            size: 1.0,
            mirrored: false,
        }
    }
}

/// The game's actions on one tick: (name, pressed, held, released, axis).
type Actions = Vec<(&'static str, bool, bool, bool, [f64; 2])>;

struct Engine {
    _lua: Lua,
    helpers: Table,
    attach: Function,
    things: Rc<RefCell<HashMap<u32, Thing>>>,
    actions: Rc<RefCell<Actions>>,
    printed: Rc<RefCell<String>>,
    problems: Rc<RefCell<Vec<String>>>,
}

fn host() -> Host {
    Host {
        library: "game".to_string(),
        fields: vec![("entity".to_string(), "Entity".to_string())],
    }
}

/// `main`, translated inside the host, or its mistakes.
fn translate(main: &str) -> Result<cas::project::Translated, Vec<cas::Mistake>> {
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIBRARY.to_string());
    translate_hosted("main.cas", "main", main, &mut files, false, &host()).result
}

impl Engine {
    fn start(main: &str) -> Engine {
        let translated = translate(main).expect("no mistakes");
        assert!(
            translated.several,
            "the host's library is a file of its own"
        );
        let lua = Lua::new();
        let things: Rc<RefCell<HashMap<u32, Thing>>> = Rc::default();
        things.borrow_mut().insert(1, Thing::default());
        let actions: Rc<RefCell<Actions>> = Rc::default();
        let printed: Rc<RefCell<String>> = Rc::default();
        let problems: Rc<RefCell<Vec<String>>> = Rc::default();
        let write = {
            let printed = Rc::clone(&printed);
            lua.create_function(move |_, text: String| {
                printed.borrow_mut().push_str(&text);
                Ok(())
            })
            .unwrap()
        };
        let problem = {
            let problems = Rc::clone(&problems);
            lua.create_function(move |_, text: String| {
                problems.borrow_mut().push(text);
                Ok(())
            })
            .unwrap()
        };
        let helpers: Table = lua
            .load(cas::luau::RUNTIME)
            .call((write, lua.create_table().unwrap(), problem))
            .unwrap();
        let attach: Function = lua
            .load(HOST_LUAU)
            .call((&helpers, host_calls(&lua, &things, &actions)))
            .unwrap();
        let shared: Table = lua.load(&translated.chunks[0]).call(&helpers).unwrap();
        for chunk in &translated.chunks[1..] {
            lua.load(chunk).call::<()>((&helpers, &shared)).unwrap();
        }
        Engine {
            _lua: lua,
            helpers,
            attach,
            things,
            actions,
            printed,
            problems,
        }
    }

    fn attach(&self, name: &str, id: u32) -> cas::mlua::Result<()> {
        self.attach.call::<Value>((name, id)).map(|_| ())
    }

    fn tick(&self, actions: Actions) {
        *self.actions.borrow_mut() = actions;
        let frame: Function = self.helpers.get("frame").unwrap();
        frame.call::<()>(1.0 / 60.0).unwrap();
    }

    fn thing(&self, id: u32) -> Thing {
        self.things.borrow()[&id].clone()
    }

    fn printed(&self) -> String {
        self.printed.borrow().clone()
    }
}

/// The host's calls its Luau uses.
fn host_calls(
    lua: &Lua,
    things: &Rc<RefCell<HashMap<u32, Thing>>>,
    actions: &Rc<RefCell<Actions>>,
) -> Table {
    let calls = lua.create_table().unwrap();
    let t = Rc::clone(things);
    let f = lua
        .create_function(move |_, id: u32| Ok(t.borrow().contains_key(&id)))
        .unwrap();
    calls.set("exists", f).unwrap();
    let t = Rc::clone(things);
    let f = lua
        .create_function(move |_, id: u32| {
            let t = t.borrow();
            Ok((t[&id].x, t[&id].y))
        })
        .unwrap();
    calls.set("position", f).unwrap();
    let t = Rc::clone(things);
    let f = lua
        .create_function(move |_, (id, x, y): (u32, f64, f64)| {
            let mut t = t.borrow_mut();
            let thing = t.get_mut(&id).unwrap();
            thing.x = x;
            thing.y = y;
            Ok(())
        })
        .unwrap();
    calls.set("set_position", f).unwrap();
    macro_rules! part {
        ($get:literal, $set:literal, $field:ident, $ty:ty) => {{
            let t = Rc::clone(things);
            let f = lua
                .create_function(move |_, id: u32| Ok(t.borrow()[&id].$field))
                .unwrap();
            calls.set($get, f).unwrap();
            let t = Rc::clone(things);
            let f = lua
                .create_function(move |_, (id, v): (u32, $ty)| {
                    t.borrow_mut().get_mut(&id).unwrap().$field = v;
                    Ok(())
                })
                .unwrap();
            calls.set($set, f).unwrap();
        }};
    }
    part!("turn", "set_turn", turn, f64);
    part!("size", "set_size", size, f64);
    part!("mirrored", "set_mirrored", mirrored, bool);
    let a = Rc::clone(actions);
    let f = lua
        .create_function(move |_, (name, which): (String, usize)| {
            Ok(a.borrow()
                .iter()
                .find(|x| x.0 == name)
                .is_some_and(|x| [x.1, x.2, x.3][which - 1]))
        })
        .unwrap();
    calls.set("action", f).unwrap();
    let a = Rc::clone(actions);
    let f = lua
        .create_function(move |_, name: String| {
            let axis = a
                .borrow()
                .iter()
                .find(|x| x.0 == name)
                .map_or([0.0, 0.0], |x| x.4);
            Ok((axis[0], axis[1]))
        })
        .unwrap();
    calls.set("axis", f).unwrap();
    calls
}

const WALKER: &str = r#"
import Input, Action from "game";

module Walker {
    init {
        print("on a thing at", entity.position);
    }

    update {
        entity.position +: Input.axis(Action.Move) * 6 * delta;
        is Input.isPressed(Action.Jump)? then {
            entity.turn +: 90;
            entity.size: 2;
            print("jump");
        }
        is Input.isHeld(Action.Jump)? then {
            print("held");
        }
        is Input.isReleased(Action.Jump)? then {
            entity.mirrored: not entity.mirrored;
            print("let go");
        }
    }
}
end
"#;

#[test]
fn a_module_moves_the_thing_it_is_put_on() {
    let game = Engine::start(WALKER);
    game.attach("Walker", 1).unwrap();
    assert_eq!(game.printed(), "on a thing at [0.0, 0.0]\n");
    for _ in 0..60 {
        game.tick(vec![("Move", false, false, false, [1.0, -0.5])]);
    }
    let t = game.thing(1);
    assert!((t.x - 6.0).abs() < 1e-9, "a second at 6 a second: {t:?}");
    assert!((t.y + 3.0).abs() < 1e-9, "{t:?}");
}

#[test]
fn the_hosts_methods_take_the_place_of_the_librarys() {
    let game = Engine::start(WALKER);
    game.attach("Walker", 1).unwrap();
    game.tick(vec![("Jump", true, true, false, [0.0, 0.0])]);
    game.tick(vec![("Jump", false, true, false, [0.0, 0.0])]);
    game.tick(vec![("Jump", false, false, true, [0.0, 0.0])]);
    game.tick(vec![]);
    assert_eq!(
        game.printed(),
        "on a thing at [0.0, 0.0]\njump\nheld\nheld\nlet go\n"
    );
    let t = game.thing(1);
    assert!(
        (t.turn - std::f64::consts::FRAC_PI_2).abs() < 1e-12,
        "{t:?}"
    );
    assert_eq!(t.size, 2.0);
    assert!(t.mirrored);
}

#[test]
fn each_module_has_its_own_thing() {
    let game = Engine::start(WALKER);
    game.things.borrow_mut().insert(
        2,
        Thing {
            x: 10.0,
            ..Thing::default()
        },
    );
    game.attach("Walker", 1).unwrap();
    game.attach("Walker", 2).unwrap();
    game.tick(vec![("Move", false, false, false, [1.0, 0.0])]);
    assert!((game.thing(1).x - 0.1).abs() < 1e-9);
    assert!((game.thing(2).x - 10.1).abs() < 1e-9);
}

#[test]
fn a_thing_gone_counts_as_nothing_and_parts_are_tweened() {
    let game = Engine::start(
        r#"
module Door {
    init {
        print(entity, entity.position.x);
        tween entity.position: [0, 5] over 1;
    }
    update {
        is entity == nothing? then {
            print("gone");
        }
    }
}
end
"#,
    );
    game.attach("Door", 1).unwrap();
    for _ in 0..61 {
        game.tick(vec![]);
    }
    assert!((game.thing(1).y - 5.0).abs() < 1e-9);
    game.things.borrow_mut().remove(&1);
    game.tick(vec![]);
    assert_eq!(game.printed(), "Entity 0.0\ngone\n");
    assert!(game.problems.borrow().is_empty(), "{:?}", game.problems);
}

#[test]
fn only_a_template_is_put_on_a_thing() {
    let game = Engine::start(
        r#"
single module Score {
    int points: 0;
}
end
"#,
    );
    let err = game.attach("Score", 1).unwrap_err().to_string();
    assert!(
        err.contains("`Score` is a single module, so it can't be put on this"),
        "{err}"
    );
    let err = game.attach("Nope", 1).unwrap_err().to_string();
    assert!(err.contains("There's no module called `Nope`"), "{err}");
}

#[test]
fn outside_the_host_the_field_is_nothing() {
    let game = Engine::start(
        r#"
module Hopper {
    method hop() {
        entity.position.y +: 1;
    }
}
Hopper h: new Hopper;
h.hop();
end
"#,
    );
    let problems = game.problems.borrow();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains(
            "entity is nothing, so its position can't be read: the host fills in `entity` when \
             it puts the module on one of its things"
        ),
        "{problems:?}"
    );
}

/// The mistakes in `main`, as text.
fn mistakes(main: &str) -> Vec<String> {
    match translate(main) {
        Ok(_) => Vec::new(),
        Err(list) => list
            .into_iter()
            .map(|m| format!("{}: {}", m.pos.line, m.message))
            .collect(),
    }
}

#[test]
fn the_hosts_fields_and_library_have_plain_mistakes() {
    let found = mistakes(
        r#"import Input, Action from "game";
module Walker {
    int entity: 3;
    method entity() { }
}
module Hopper {
    update {
        entity: nothing;
        entity.speed: 2;
        entity.turn: "left";
        bool a: Input.isHeld(Action.Jumpp);
        bool b: Input.isHeld("Jump");
    }
}
print(entity.position);
print(Hopper.entity);
end
"#,
    );
    let expect = [
        "3: Every module already has `entity`: the host fills it in for each module it puts on \
         its things, so a field of its own can't be called that. Give it another name, like \
         `walkerEntity`.",
        "4: Every module already has `entity`: the host fills it in for each module it puts on \
         its things, so a method can't be called that. Give it another name, like \
         `walkerEntity`.",
        "8: `entity` is filled in by the host for each module it puts on its things, so it \
         can't be given a value here. Its own fields can be changed, like any other module's.",
        "9: An `Entity` has no field or method called `speed`.",
        "10: `entity.turn` is a `float`",
        "11: `Action` has no option called `Jumpp`. Its options are `Move` and `Jump`.",
        "12: `action` in Input.isHeld( … ) is an `Action`, but `\"Jump\"` is text.",
        "15: `entity` is a field the host gives every module it puts on its things, so it's \
         used inside a module",
        "16: `Hopper` is a template, since it uses `entity`, which the host fills in for the \
         modules it puts on its things (line 9), so it can't be used by its name.",
    ];
    assert_eq!(found.len(), expect.len(), "{found:#?}");
    for (found, expect) in found.iter().zip(expect) {
        assert!(found.starts_with(expect), "{found}\nshould start\n{expect}");
    }
}

#[test]
fn a_missing_field_of_the_hosts_own_module_says_it_cant_be_added_to() {
    let found = mistakes(
        "import Input from \"game\";\nmodule A { update { Input.shout(); } }\nmodule C { update { \
         entity.speed: 2; } }\nend\n",
    );
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(
        found[0].contains("comes ready-made from the program running this code")
            && !found[0].contains("write it in"),
        "{}",
        found[0]
    );
    assert!(found[1].contains("comes ready-made"), "{}", found[1]);
    // A program's own module still says how to add one.
    let own = mistakes("module B { }\nmodule A { update { B.x: 1; } }\nend\n");
    assert!(
        own.iter().any(|m| m.contains("write it in `module B`")),
        "{own:#?}"
    );
}

#[test]
fn the_host_library_is_read_even_when_nothing_imports_it() {
    // No import: `entity` still has its type from the library.
    assert_eq!(
        mistakes("module A { update { entity.position.x +: 1; } }\nend\n"),
        Vec::<String>::new()
    );
    // A program with its own `Entity` keeps it: the library's is known by an inside name.
    assert_eq!(
        mistakes(
            "module Entity { int hp: 3; }\nEntity e: new Entity;\nmodule A { update { \
             entity.position.x +: e.hp; } }\nend\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_host_without_its_library_says_so() {
    let mut files = InMemory::default();
    let built = translate_hosted("main.cas", "main", "end\n", &mut files, false, &host());
    let list = built.result.err().expect("a mistake");
    assert!(
        list[0]
            .message
            .contains("The host's library, game.cas, isn't there"),
        "{}",
        list[0].message
    );
}

#[test]
fn self_is_the_module_put_on_a_thing_not_the_thing() {
    // `self` is the Cas module (decision 171); `entity` is the host's thing it's on.
    let game = Engine::start(
        r#"
single module World {
    Array(Spinner) all: [];
}

module Spinner {
    init {
        World.all.add(self);
        print(self.entity == entity, World.all.count());
    }

    update {
        self.entity.turn +: 90;
        is World.all.count() > 1? then {
            destroy self;
        }
    }
}
end
"#,
    );
    game.things.borrow_mut().insert(2, Thing::default());
    game.attach("Spinner", 1).unwrap();
    game.tick(vec![]);
    game.attach("Spinner", 2).unwrap();
    game.tick(vec![]);
    game.tick(vec![]);
    assert_eq!(game.printed(), "true 1\ntrue 2\n");
    // The first turned twice, then saw two and went; the second, made later, turned twice
    // with only itself left in the array.
    assert!((game.thing(1).turn - std::f64::consts::PI).abs() < 1e-12);
    assert!((game.thing(2).turn - std::f64::consts::PI).abs() < 1e-12);
    assert!(game.problems.borrow().is_empty(), "{:?}", game.problems);
}
