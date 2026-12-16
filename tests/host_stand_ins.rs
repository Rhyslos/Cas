//! The host tools added in 0.20.4 for a host's own things (docs/host-api.md): reading an option
//! a host's call is given (`V.option_path`, `V.option_state`), and fields on a host's stand-in
//! (`fields` in `V.hosted`, `V.stand_in`), read and set as game code uses them, read-only ones
//! refused before running, and `V.hosted` checked against the library as the program starts,
//! every problem word for word.

use std::cell::RefCell;
use std::rc::Rc;

use cas::host::{Hosted, Options};
use cas::mlua::{Function, Lua, Table};
use cas::project::{translate_hosted, Host, InMemory};
use cas::run::Stop;

/// The host's library: an entity with fields the host keeps (one it only lets game code read),
/// methods, an event, and a state game code hands it.
const LIBRARY: &str = "\
export state Clip = [Idle, Run [Fast, Slow]];
export module Entity {
    event Landed();
    
        Vector2 position: [0, 0];
        Array(int) layers: [1];
        lock bool isOnGround: false;
        Clip clip: nothing;
    
    method move(Vector2 by) { }
    method string clipName(Clip which) { return \"\"; }
}
end
";

const GAME: &str = "\
import Entity, Clip from \"game\";

module Walker {
    link entity.Landed: landed;
    method landed() {
        print(\"landed on the ground: {entity.isOnGround}\");
    }
    init {
        print(entity.position, entity.isOnGround, entity.layers);
        entity.position: [3, 4];
        entity.position +: [1, 1];
        entity.layers: [1, 3];
        print(entity.position, entity.layers);
        entity.move([1, 0]);
        print(entity.position);
        print(entity.clipName(Clip.Run.Fast));
        entity.clip: Clip.Run.Slow;
        print(entity.clip, entity.clip == Clip.Run.Slow);
        print(entity like Entity);
    }
}

module Watcher {
    
        Entity seen: nothing;
    
}
end
";

/// The host's side, with the stable tools only: its entities are stand-ins made with
/// `V.stand_in`, their fields and methods given in `V.hosted`, kept in the host's own table.
const HOST_LUAU: &str = r#"
local V, say = ...
local data = setmetatable({}, { __mode = "k" })
local alive = {}
V.hosted = {
    Entity = {
        fields = {
            position = {
                get = function(self) local d = data[self]; return V.vector2(d.x, d.y) end,
                set = function(self, v) local d = data[self]; d.x, d.y = v.x, v.y end,
            },
            layers = {
                get = function(self) return V.list(data[self].layers, "int") end,
                set = function(self, list)
                    local layers = {}
                    for _, n in V.each(list) do table.insert(layers, n) end
                    data[self].layers = layers
                end,
            },
            isOnGround = {
                get = function(self) return data[self].ground end,
            },
            clip = {
                get = function(self)
                    local path = data[self].clip
                    return if path == nil then nil else V.option("Clip", path)
                end,
                set = function(self, value)
                    data[self].clip = if value == nil then nil else V.option_path(value)
                    say("the engine plays " .. data[self].clip)
                end,
            },
        },
        move = function(self, by)
            local d = data[self]
            d.x += by.x
            d.y += by.y
            d.ground = true
            V.send_from(self, "Landed")
        end,
        clipName = function(_, which)
            return V.option_state(which) .. " " .. V.option_path(which)
        end,
    },
}
-- An entity for the host's number `id`, gone once `remove(id)` is called.
local function make(id)
    local e = V.stand_in("Entity", function(e) return not alive[data[e].id] end)
    data[e] = { id = id, x = 0, y = 0, layers = { 1 }, ground = false }
    alive[id] = true
    return e
end
local function remove(id)
    alive[id] = nil
end
return make, remove
"#;

struct Game {
    hosted: Hosted,
    printed: Rc<RefCell<String>>,
    make: Function,
    remove: Function,
}

impl Game {
    fn entity(&self, id: i64) -> Table {
        self.make.call(id).unwrap()
    }

    fn put_on(&self, module: &str, entity: &Table) -> cas::host::Module {
        let fields = self.hosted.lua().create_table().unwrap();
        fields.set("entity", entity.clone()).unwrap();
        self.hosted.attach(module, fields).unwrap()
    }

    fn take_printed(&self) -> String {
        std::mem::take(&mut self.printed.borrow_mut())
    }

    /// Runs Luau with `V`, giving its error's plain message.
    fn refusal(&self, code: &str) -> String {
        let f: Function = self
            .hosted
            .lua()
            .load(format!("local V = ... {code}"))
            .into_function()
            .unwrap();
        plain(f.call::<()>(self.hosted.helpers()).expect_err(code))
    }
}

fn plain(error: cas::mlua::Error) -> String {
    let text = match error {
        cas::mlua::Error::RuntimeError(text) => text,
        cas::mlua::Error::CallbackError { cause, .. } => cause.to_string(),
        other => other.to_string(),
    };
    text.split("\nstack traceback:").next().unwrap().to_string()
}

fn host() -> Host {
    Host {
        library: "game".to_string(),
        fields: vec![("entity".to_string(), "Entity".to_string())],
    }
}

fn translated(library: &str, game: &str) -> (cas::project::Translated, Vec<String>) {
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), library.to_string());
    let built = translate_hosted("main.cas", "main", game, &mut files, false, &host());
    let program = built.result.unwrap_or_else(|m| {
        panic!(
            "mistakes: {:?}",
            m.iter().map(|m| &m.message).collect::<Vec<_>>()
        )
    });
    (program, built.names)
}

/// The program with `host_luau` set up before it starts: what `start` gave back.
fn starting(
    library: &str,
    game: &str,
    host_luau: &str,
) -> (Hosted, Rc<RefCell<String>>, Result<(), Stop>, Table) {
    let (program, names) = translated(library, game);
    let printed: Rc<RefCell<String>> = Rc::default();
    let into = printed.clone();
    let options = Options {
        print: Box::new(move |text| into.borrow_mut().push_str(text)),
        ..Options::default()
    };
    let mut hosted = Hosted::new(Lua::new(), &program, &names, options).unwrap();
    let into = printed.clone();
    let say = hosted
        .lua()
        .create_function(move |_, text: String| {
            into.borrow_mut().push_str(&format!("{text}\n"));
            Ok(())
        })
        .unwrap();
    let back: Table = hosted
        .lua()
        .load(format!(
            "local made = table.pack((function(...) {host_luau} end)(...)) return made"
        ))
        .call((hosted.helpers(), say))
        .unwrap();
    let started = hosted.start();
    (hosted, printed, started, back)
}

fn start() -> Game {
    let (hosted, printed, started, back) = starting(LIBRARY, GAME, HOST_LUAU);
    started.unwrap();
    Game {
        hosted,
        printed,
        make: back.get(1).unwrap(),
        remove: back.get(2).unwrap(),
    }
}

fn message(stop: Stop) -> String {
    match stop {
        Stop::Problem { message, .. } => message,
        Stop::Mistakes(m) => panic!("mistakes: {}", m.len()),
    }
}

/// Game code reads and sets a stand-in's fields as any other, through the host's `get` and
/// `set`; its methods are the host's; options come and go by their path and state's name. The
/// event its `move` sends is heard as `init` ends, as Cas's own `send` is.
#[test]
fn a_stand_ins_fields_and_methods_are_the_hosts() {
    let mut game = start();
    let e = game.entity(1);
    game.put_on("Walker", &e);
    assert_eq!(
        game.take_printed(),
        "[0.0, 0.0] false [1]\n\
         [4.0, 5.0] [1, 3]\n\
         [5.0, 5.0]\n\
         Clip Run.Fast\n\
         the engine plays Run.Slow\n\
         Run.Slow true\n\
         true\n\
         landed on the ground: true\n"
    );
    assert!(game.hosted.take_problems().is_empty());
}

/// A stand-in the host says is gone counts as nothing: game code asking finds nothing, and
/// what's linked to it no longer hears it.
#[test]
fn a_stand_in_the_host_says_is_gone_counts_as_nothing() {
    let game = start();
    let e = game.entity(7);
    let watcher = game.put_on("Watcher", &e);
    game.take_printed();
    let gone: Function = game
        .hosted
        .lua()
        .load("local V, e = ... return function() return V.gone(e) end")
        .call((game.hosted.helpers(), e.clone()))
        .unwrap();
    assert!(!gone.call::<bool>(()).unwrap());
    game.remove.call::<()>(7).unwrap();
    assert!(gone.call::<bool>(()).unwrap());
    // A stand-in is one of the library's modules, so a field can hold one.
    game.hosted
        .fields()
        .set(&watcher, "seen", &cas::host::Value::Nothing)
        .unwrap();
}

/// A stand-in can be what an event carries, as a module Cas made can (`V.send_from`).
#[test]
fn a_stand_in_can_be_what_an_event_carries() {
    const LIB: &str = "\
export module Entity {
    event Entered(Entity who);
    
        string name: \"\";
    
}
end
";
    const CODE: &str = "\
import Entity from \"game\";
module Zone {
    link entity.Entered: entered;
    method entered(Entity who) {
        print(\"{who.name} came into {entity.name}\");
    }
}
end
";
    const LUAU: &str = r#"
local V = ...
local names = setmetatable({}, { __mode = "k" })
V.hosted = { Entity = { fields = { name = {
    get = function(self) return names[self] end,
    set = function(self, v) names[self] = v end,
} } } }
return function(name) local e = V.stand_in("Entity"); names[e] = name; return e end
"#;
    let (hosted, printed, started, back) = starting(LIB, CODE, LUAU);
    started.unwrap();
    let make: Function = back.get(1).unwrap();
    let zone: Table = make.call("the cave").unwrap();
    let hero: Table = make.call("Ada").unwrap();
    let fields = hosted.lua().create_table().unwrap();
    fields.set("entity", zone.clone()).unwrap();
    hosted.attach("Zone", fields).unwrap();
    let send: Function = hosted
        .lua()
        .load(
            "local V, zone, hero = ... return function() V.send_from(zone, \"Entered\", hero) end",
        )
        .call((hosted.helpers(), zone, hero))
        .unwrap();
    send.call::<()>(()).unwrap();
    assert_eq!(printed.borrow().as_str(), "Ada came into the cave\n");
}

/// `V.option_path` and `V.option_state` read an option given to a host's call; given anything
/// else, each says what it takes.
#[test]
fn reading_an_option_and_its_refusals() {
    let game = start();
    let read: Function = game
        .hosted
        .lua()
        .load("local V = ... return function() local o = V.option(\"Clip\", \"Run.Fast\") return V.option_path(o), V.option_state(o) end")
        .call(game.hosted.helpers())
        .unwrap();
    assert_eq!(
        read.call::<(String, String)>(()).unwrap(),
        ("Run.Fast".to_string(), "Clip".to_string())
    );
    assert_eq!(
        game.refusal("V.option_path(nil)"),
        "`V.option_path` takes one of a state's options, as a host's call is given it, like \
         `V.option_path(V.option(\"Mood\", \"Awake.Wary\"))`, and was given nothing."
    );
    assert_eq!(
        game.refusal("V.option_state(\"Run.Fast\")"),
        "`V.option_state` takes one of a state's options, as a host's call is given it, like \
         `V.option_state(V.option(\"Mood\", \"Awake.Wary\"))`, and was given the text \
         \"Run.Fast\"."
    );
    assert_eq!(
        game.refusal("V.option_path(V.vector2(1, 2))"),
        "`V.option_path` takes one of a state's options, as a host's call is given it, like \
         `V.option_path(V.option(\"Mood\", \"Awake.Wary\"))`, and was given a `Vector2`."
    );
}

/// `V.stand_in` refuses plainly what it can't make.
#[test]
fn v_stand_in_refusals() {
    let game = start();
    assert_eq!(
        game.refusal("V.stand_in(3)"),
        "`V.stand_in` takes the name of a module of the host's library, as text, like \
         `V.stand_in(\"Entity\")`, and was given the number 3."
    );
    assert_eq!(
        game.refusal("V.stand_in(\"Entty\")"),
        "There's no module called `Entty` for `V.stand_in` to stand in for. Check its name as \
         it's written in the library."
    );
    assert_eq!(
        game.refusal("V.stand_in(\"Walker\")"),
        "`V.stand_in` makes stand-ins for a module the host gives in `V.hosted`, and it gives \
         no `Walker`. Give its methods and fields there first: `V.hosted = { Walker = { fields \
         = { … }, … } }`."
    );
    assert_eq!(
        game.refusal("V.stand_in(\"Entity\", 5)"),
        "`V.stand_in`'s second value says whether the thing is gone: a function given the \
         stand-in, like `V.stand_in(\"Entity\", function(e) return not engine.exists(ids[e]) \
         end)`, and it was the number 5."
    );
}

/// A stand-in's module with fields, given no `fields` in `V.hosted`, can't have stand-ins.
#[test]
fn a_stand_in_needs_its_fields_from_the_host() {
    let luau = "V = ... V.hosted = { Entity = { move = function() end, clipName = function() return \"\" end } } \
                return function() return V.stand_in(\"Entity\") end";
    let (_hosted, _printed, started, back) =
        starting(LIBRARY, GAME, &luau.replace("V = ...", "local V = ..."));
    started.unwrap();
    let make: Function = back.get(1).unwrap();
    assert_eq!(
        plain(make.call::<Table>(()).unwrap_err()),
        "`Entity` has fields (`position`, `layers`, `isOnGround` and `clip`), and a stand-in's \
         fields come from the host: give them in `V.hosted.Entity.fields`, each `{ get = …, set \
         = … }`."
    );
}

/// Setting a field the library writes `lock` is a mistake before running, where the checker
/// sees it: setting it, `+:`, a part of it, and a tween.
#[test]
fn a_field_the_host_keeps_can_only_be_read() {
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIBRARY.to_string());
    let game = "\
import Entity from \"game\";
module Jumper {
    init {
        entity.isOnGround: true;
    }
}
end
";
    let built = translate_hosted("main.cas", "main", game, &mut files, false, &host());
    let mistakes: Vec<String> = built
        .result
        .err()
        .expect("a mistake")
        .iter()
        .map(|m| format!("{}: {}", m.pos.line, m.message))
        .collect();
    assert_eq!(
        mistakes,
        vec![
            "4: `entity.isOnGround` can only be read: the host keeps it, so game code reads it \
             but never sets it. To change it, look in the host's documents for a method of \
             `Entity` that does."
        ]
    );
    // The library's own `lock` field, a vector: a part of it, and a tween.
    let library = LIBRARY.replace(
        "lock bool isOnGround: false;",
        "lock bool isOnGround: false;\n        lock Vector2 velocity: [0, 0];",
    );
    files.files.insert("game".to_string(), library);
    let game = "\
import Entity from \"game\";
module Jumper {
    init {
        entity.velocity.x: 2;
        tween entity.velocity: [1, 1] over 2;
    }
}
end
";
    let built = translate_hosted("main.cas", "main", game, &mut files, false, &host());
    let mistakes: Vec<String> = built
        .result
        .err()
        .expect("mistakes")
        .iter()
        .map(|m| format!("{}: {}", m.pos.line, m.message))
        .collect();
    assert_eq!(
        mistakes,
        vec![
            "4: `entity.velocity` can only be read: the host keeps it, so `entity.velocity.x` \
             can't change. Keep a copy to change: `Vector2 v: entity.velocity; v.x: …;`.",
            "5: `entity.velocity` can only be read: the host keeps it, so it can't slide. Tween \
             a field of the module's own instead."
        ]
    );
    // A program's own `lock` field keeps its own message.
    let game = "\
module Rock {
    
        lock int weight: 3;
    
    init {
        weight: 4;
    }
}
end
";
    let built = translate_hosted("main.cas", "main", game, &mut files, false, &host());
    let first = built.result.err().expect("a mistake")[0].message.clone();
    assert!(first.starts_with("`weight` is locked:"), "{first}");
}

/// The fields and methods `V.hosted` gives for each module, checked against the library when
/// the program starts: every problem, word for word, and the program doesn't start.
#[test]
fn v_hosted_is_checked_against_the_library_as_the_program_starts() {
    const METHODS: &str = "move = function() end, clipName = function() return \"\" end";
    const FIELDS: &str = "position = { get = function() end, set = function() end }, \
                          layers = { get = function() end, set = function() end }, \
                          isOnGround = { get = function() end }, \
                          clip = { get = function() end, set = function() end }";
    let cases: Vec<(String, &str)> = vec![
        (
            format!("{{ Entity = {{ fields = {{ {FIELDS} }}, {METHODS}, jump = function() end }} }}"),
            "`Entity` has no method called `jump`, so `V.hosted.Entity` can't give it. Its methods \
             are `move` and `clipName`.",
        ),
        (
            format!("{{ Entity = {{ fields = {{ {FIELDS} }}, move = function() end }} }}"),
            "`V.hosted.Entity` doesn't give `clipName`, which the library's `Entity` has. Give the \
             host's version of every one of its methods: `clipName = function(self, …) … end`.",
        ),
        (
            format!("{{ Entity = {{ fields = {{ {FIELDS} }}, move = 3, clipName = function() end }} }}"),
            "`V.hosted.Entity.move` is the host's version of the method, a function given the \
             module and what the method takes, like `move = function(self, …) … end`, and it was \
             the number 3.",
        ),
        (
            format!("{{ Entity = {{ fields = {{ {FIELDS}, speed = {{ get = function() end }} }}, {METHODS} }} }}"),
            "`Entity` has no field called `speed`, so `V.hosted.Entity.fields` can't give it. Its \
             fields are `position`, `layers`, `isOnGround` and `clip`.",
        ),
        (
            format!("{{ Entity = {{ fields = {{ position = {{ get = function() end, set = function() end }} }}, {METHODS} }} }}"),
            "`V.hosted.Entity.fields` doesn't give `layers`, which the library's `Entity` has. \
             Give every one of its fields: `layers = { get = function(self) … end, set = \
             function(self, value) … end }`.",
        ),
        (
            format!("{{ Entity = {{ fields = {{ {} }}, {METHODS} }} }}", FIELDS.replace("isOnGround = { get = function() end }", "isOnGround = { get = function() end, set = function() end }")),
            "`Entity.isOnGround` is written `lock` in the library, so game code only reads it, and \
             `V.hosted.Entity.fields.isOnGround` can't give it a `set`. Leave its `set` out.",
        ),
        (
            format!("{{ Entity = {{ fields = {{ {} }}, {METHODS} }} }}", FIELDS.replace("layers = { get = function() end, set = function() end }", "layers = { get = function() end }")),
            "`V.hosted.Entity.fields.layers` gives only `get`, so `layers` could only be read, but \
             the library lets game code set it. Write it `lock` in `Entity` (`lock \
             Array(int) layers: …;`), or give it a `set` too.",
        ),
        (
            format!("{{ Entity = {{ fields = {{ {} }}, {METHODS} }} }}", FIELDS.replace("clip = { get = function() end, set = function() end }", "clip = function() end")),
            "`V.hosted.Entity.fields.clip` gives the field's `get` and `set`, each a function: \
             `clip = { get = function(self) … end, set = function(self, value) … end }`.",
        ),
        (
            format!("{{ Entity = {{ fields = 5, {METHODS} }} }}"),
            "`V.hosted.Entity.fields` holds each field's `get` and `set`, by the field's name, \
             like `{ hp = { get = function(self) … end, set = function(self, value) … end } }`, \
             and it was the number 5.",
        ),
        (
            "{ Entty = {} }".to_string(),
            "`V.hosted` gives `Entty`, and the program has no module called that. Check its name \
             as it's written in the library.",
        ),
        (
            "{ Entity = true }".to_string(),
            "`V.hosted.Entity` holds the host's versions of `Entity`'s methods, by name, with its \
             fields under `fields`, like `{ fields = { … }, move = function(self, by) … end }`, \
             and it was `true`.",
        ),
    ];
    for (hosted, wanted) in cases {
        let luau = format!("local V = ... V.hosted = {hosted}");
        let (_, _, started, _) = starting(LIBRARY, GAME, &luau);
        assert_eq!(message(started.expect_err(&hosted)), wanted, "{hosted}");
    }
}

/// A host's library of three modules, for a host that gives modules no fields of its own, so
/// the library is loaded only when the game imports from it.
const SMALL_LIBRARY: &str = "\
export module Entity {
    
        Vector2 position: [0, 0];
    
    method move(Vector2 by) { }
}
export single module Camera {
    method shake(float strength) { }
}
export single module Input {
    method bool isPressed(string action) { return false; }
}
end
";

/// The host's versions of all three, as Cascade Engine gives them whatever the game imports.
const SMALL_HOSTED: &str = r#"
local V, say = ...
V.hosted = {
    Entity = {
        fields = { position = { get = function() return V.vector2(0, 0) end, set = function() end } },
        move = function() end,
    },
    Camera = { shake = function(_, strength) say("the camera shakes " .. strength) end },
    Input = { isPressed = function() return false end },
}
"#;

/// The program `game` with `host_luau` set up, run inside a host with no fields of its own:
/// what `start` gave back, and what was printed.
fn start_without_fields(game: &str, host_luau: &str) -> (Result<(), Stop>, String) {
    let mut files = InMemory::default();
    files
        .files
        .insert("game".to_string(), SMALL_LIBRARY.to_string());
    let host = Host {
        library: "game".to_string(),
        fields: Vec::new(),
    };
    let built = translate_hosted("main.cas", "main", game, &mut files, false, &host);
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
    let into = printed.clone();
    let say = hosted
        .lua()
        .create_function(move |_, text: String| {
            into.borrow_mut().push_str(&format!("{text}\n"));
            Ok(())
        })
        .unwrap();
    hosted
        .lua()
        .load(host_luau)
        .call::<()>((hosted.helpers(), say))
        .unwrap();
    let started = hosted.start();
    let printed = printed.borrow().clone();
    (started, printed)
}

/// A game that imports nothing from the host's library starts: the library's modules the host
/// gives are passed over quietly, as nothing can call them. One the library doesn't have is
/// still a plain problem.
#[test]
fn a_game_importing_nothing_from_the_library_starts() {
    let game = "\
event Scored();
module Coin {
    link Scored: counted;
    method counted() {
        print(\"counted\");
    }
}
module Crowd { }
Coin coin: new Coin;
send Scored();
end
";
    let (started, printed) = start_without_fields(game, SMALL_HOSTED);
    started.unwrap();
    assert_eq!(printed, "counted\n");
    let misspelt = SMALL_HOSTED.replace("    Camera = {", "    Camra = {");
    let (started, _) = start_without_fields(game, &misspelt);
    assert_eq!(
        message(started.unwrap_err()),
        "`V.hosted` gives `Camra`, and the program has no module called that. Check its name \
         as it's written in the library."
    );
}

/// A game that imports only some of the library starts too, and what it imports is checked as
/// before: a method left out of one it loaded is still a plain problem.
#[test]
fn a_game_importing_some_of_the_library_starts_and_what_it_loads_is_checked() {
    let game = "\
import Camera from \"game\";
Camera.shake(2.5);
end
";
    let (started, printed) = start_without_fields(game, SMALL_HOSTED);
    started.unwrap();
    assert_eq!(printed, "the camera shakes 2.5\n");
    let missing = SMALL_HOSTED.replace(
        "Camera = { shake = function(_, strength) say(\"the camera shakes \" .. strength) end },",
        "Camera = { },",
    );
    let (started, _) = start_without_fields(game, &missing);
    assert_eq!(
        message(started.unwrap_err()),
        "`V.hosted.Camera` doesn't give `shake`, which the library's `Camera` has. Give the \
         host's version of every one of its methods: `shake = function(self, …) … end`."
    );
}

/// What translating `game`, as the file `shown` named `name`, inside the host says first.
fn first_mistake(shown: &str, name: &str, game: &str, host: &Host) -> String {
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIBRARY.to_string());
    let built = translate_hosted(shown, name, game, &mut files, false, host);
    let Err(mistakes) = built.result else {
        panic!("the file is named like the library, so it can't be translated");
    };
    assert_eq!(mistakes.len(), 1, "only the one mistake: {mistakes:?}");
    mistakes[0].message.clone()
}

#[test]
fn a_game_file_named_like_the_library_is_a_plain_mistake() {
    let game = "module Coin { int worth: 5; }\nend\n";
    let said = "`game.cas` has the same name as the library it's run with, `game`, so \
                `import … from \"game\"` couldn't tell them apart. Rename the file, like `main.cas`.";
    // With the host's fields and without: the program's own file is never taken for the library.
    assert_eq!(first_mistake("game.cas", "game", game, &host()), said);
    let no_fields = Host {
        library: "game".to_string(),
        fields: Vec::new(),
    };
    assert_eq!(first_mistake("game.cas", "game", game, &no_fields), said);
    // Importing from the library in it changes nothing.
    let importing = "import Entity from \"game\";\nmodule Coin { }\nend\n";
    assert_eq!(first_mistake("game.cas", "game", importing, &host()), said);
    // Checking for an editor says the same.
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIBRARY.to_string());
    let info = cas::info::gather_hosted("game.cas", "game", game, &mut files, &host());
    assert!(
        info.mistakes.iter().any(|m| m.message == said),
        "{:?}",
        info.mistakes
    );
}

#[test]
fn a_game_file_with_another_name_beside_the_library_is_fine() {
    // The same game, named `main`, with the library read as the library.
    let game = "module Coin { int worth: 5; }\nend\n";
    let (program, _) = translated(LIBRARY, game);
    assert_eq!(
        program
            .host_modules
            .as_deref()
            .map(|m| m.contains(&"Entity".to_string())),
        Some(true)
    );
}
