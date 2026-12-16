//! The stable Luau helpers for a host's own Luau (docs/host-api.md, "Stable Luau helpers"):
//! each documented helper's behaviour is pinned here, what it makes and what it says when
//! given something wrong, so a change to any of them trips a test. Change one only with a line
//! in the changelog saying what changed for hosts.

use std::cell::RefCell;
use std::rc::Rc;

use cas::host::{Hosted, Options};
use cas::mlua::{Function, Lua, Table};
use cas::project::{translate_hosted, Host, InMemory};

/// A library whose methods the host fills in, each giving back a value made with a helper.
const LIBRARY: &str = "\
export state Mood = [Calm, Awake [Alert, Wary]];
export ability Component {
    method string label();
}
export module Entity {
    method Vector2 position() { return [0, 0]; }
    method Vector3 place() { return [0, 0, 0]; }
    method Rotation turn() { return [0, 0, 0]; }
    method Colour tint() { return [0, 0, 0]; }
    method Colour seeThrough() { return [0, 0, 0]; }
    method Colour sky() { return [0, 0, 0]; }
    method Colour skyFaded() { return [0, 0, 0]; }
    method Mood mood() { return Mood.Calm; }
    method Mood calm() { return Mood.Calm; }
    method add(Blueprint(Component) K) { }
    method K get(Blueprint(Component) K) { return nothing; }
    method bool has(Blueprint(Component) K) { return false; }
    method Array(K) all(Blueprint(Component) K) { return []; }
}
end
";

const GAME: &str = "\
import Mood, Component, Entity from \"game\";
module Health can Component {
    
        int hp: 10;
    
    method string label() { return \"health \" + hp; }
}
module Mana can Component {
    
        int mp: 4;
    
    method string label() { return \"mana \" + mp; }
}
module Probe {
    init {
        print(entity.position(), entity.place(), entity.turn());
        print(entity.tint(), entity.seeThrough(), entity.sky(), entity.skyFaded());
        print(entity.mood(), entity.mood() == Mood.Awake.Wary, entity.mood() in Mood.Awake);
        print(entity.calm() == Mood.Calm);
        entity.add(Health);
        entity.add(Mana);
        entity.add(Health);
        Health h: entity.get(Health);
        print(h.label(), entity.has(Mana), entity.all(Health).count(), entity.all(Mana));
    }
}
end
";

/// The host's side: `Entity`'s methods give back values made with the stable helpers only.
const HOST_LUAU: &str = r##"
local V = ...
local held = {}
V.hosted = {
    Entity = {
        position = function() return V.vector2(1.5, -2) end,
        place = function() return V.vector3(1, 2, 3) end,
        turn = function() return V.rotation(0, 90, 0) end,
        tint = function() return V.colour(1, 0.5, 0) end,
        seeThrough = function() return V.colour(0, 0, 1, 0.25) end,
        sky = function() return V.web_colour("#87ceeb") end,
        skyFaded = function() return V.web_colour("#87CEEB80") end,
        mood = function() return V.option("Mood", "Awake.Wary") end,
        calm = function() return V.option("Mood", "Calm") end,
        add = function(self, kind) held[self] = held[self] or {}; table.insert(held[self], V.attach(kind, {})) end,
        get = function(self, kind)
            for _, m in held[self] or {} do if V.like(m, kind) then return m end end
            return nil
        end,
        has = function(self, kind)
            for _, m in held[self] or {} do if V.like(m, kind) then return true end end
            return false
        end,
        all = function(self, kind)
            local found = {}
            for _, m in held[self] or {} do if V.like(m, kind) then table.insert(found, m) end end
            return V.list(found, kind.__shown)
        end,
    },
}
return function()
    return V.attach("Probe", { entity = V.attach("Entity", {}) })
end
"##;

struct Game {
    hosted: Hosted,
    printed: Rc<RefCell<String>>,
    /// Puts a `Probe` on a new thing.
    probe: Function,
}

/// The plain message of an error from Luau.
fn message(error: cas::mlua::Error) -> String {
    let text = match error {
        cas::mlua::Error::RuntimeError(text) => text,
        other => other.to_string(),
    };
    text.split("\nstack traceback:").next().unwrap().to_string()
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
    let probe: Function = hosted.lua().load(HOST_LUAU).call(hosted.helpers()).unwrap();
    // The program's states are made as the top of its files runs.
    hosted.start().unwrap();
    Game {
        hosted,
        printed,
        probe,
    }
}

#[test]
fn a_hosts_calls_give_back_values_made_with_the_helpers() {
    let game = start();
    game.probe.call::<Table>(()).unwrap();
    assert_eq!(
        game.printed.borrow().as_str(),
        "[1.5, -2.0] [1.0, 2.0, 3.0] [0.0, 90.0, 0.0]\n\
         [1.0, 0.5, 0.0, 1.0] [0.0, 0.0, 1.0, 0.25] [0.529411764705882, 0.807843137254902, \
         0.92156862745098, 1.0] [0.529411764705882, 0.807843137254902, 0.92156862745098, \
         0.501960784313725]\n\
         Awake.Wary true true\n\
         true\n\
         health 10 true 2 [Mana { mp: 4 }]\n"
    );
}

/// What each helper gives, read straight in Luau: its Cas type and its parts.
#[test]
fn each_helper_makes_cas_own_value() {
    let game = start();
    let shown: String = game
        .hosted
        .lua()
        .load(
            r##"
local V = ...
local function kind(v) return getmetatable(v).__cas end
local v2, v3, r = V.vector2(1, 2), V.vector3(1, 2, 3), V.rotation(10, 20, 30)
local c, w = V.colour(0.25, 0.5, 0.75), V.web_colour("#ff000080")
local o = V.option("Mood", "Awake.Alert")
return table.concat({
    kind(v2), v2.x, v2.y,
    kind(v3), v3.x, v3.y, v3.z,
    kind(r), r.x, r.y, r.z,
    kind(c), c.r, c.g, c.b, c.a,
    kind(w), w.r, w.g, w.b, string.format("%.4f", w.a),
    o.state, o.path, tostring(o == V.option("Mood", "Awake.Alert")),
}, " ")
"##,
        )
        .call(game.hosted.helpers())
        .unwrap();
    assert_eq!(
        shown,
        "Vector2 1 2 Vector3 1 2 3 Rotation 10 20 30 Colour 0.25 0.5 0.75 1 Colour 1 0 0 0.5020 \
         Mood Awake.Alert true"
    );
}

/// Each helper given something wrong says so plainly, with the right way.
#[test]
fn each_helper_refuses_plainly() {
    let game = start();
    let cases = [
        "V.vector2(1)",
        "V.vector2(1, 'two')",
        "V.vector3(1, 2, 0/0)",
        "V.rotation(0, math.huge, 0)",
        "V.web_colour('blue')",
        "V.web_colour('#12345')",
        "V.web_colour(42)",
        "V.option('Moood', 'Calm')",
        "V.option('Mood', 'Sleepy')",
        "V.option('Mood', 'Awake')",
        "V.attach('Nobody', {})",
    ];
    let mut out = String::new();
    for case in cases {
        let error = game
            .hosted
            .lua()
            .load(format!("local V = ... return {case}"))
            .call::<cas::mlua::Value>(game.hosted.helpers())
            .expect_err(case);
        let message = message(error);
        out.push_str(&format!("{case}: {message}\n"));
    }
    assert_eq!(
        out,
        "V.vector2(1): `V.vector2` takes 2 numbers (x, y), and y was nothing. Give it ordinary \
         numbers, like `V.vector2(1, 2)`.\n\
         V.vector2(1, 'two'): `V.vector2` takes 2 numbers (x, y), and y was the text \"two\". \
         Give it ordinary numbers, like `V.vector2(1, 2)`.\n\
         V.vector3(1, 2, 0/0): `V.vector3` takes 3 numbers (x, y, z), and z was nan. Give it \
         ordinary numbers, like `V.vector3(1, 2, 3)`.\n\
         V.rotation(0, math.huge, 0): `V.rotation` takes 3 numbers (x, y, z), and y was inf. \
         Give it ordinary numbers, like `V.rotation(0, 90, 0)`.\n\
         V.web_colour('blue'): \"blue\" isn't a colour's web code. A web code is `#` and six \
         letters from 0 to 9 and a to f, like \"#87ceeb\", with two more for how see-through.\n\
         V.web_colour('#12345'): \"#12345\" isn't a colour's web code. A web code is `#` and \
         six letters from 0 to 9 and a to f, like \"#87ceeb\", with two more for how \
         see-through.\n\
         V.web_colour(42): `V.web_colour` takes a colour's web code as text, like \
         `V.web_colour(\"#87ceeb\")`, and was given the number 42.\n\
         V.option('Moood', 'Calm'): There's no state called `Moood`. Check its name as it's \
         written in the program, like `V.option(\"Mood\", \"Calm\")`.\n\
         V.option('Mood', 'Sleepy'): `Mood` has no option `Sleepy`. Its options are `Calm`, \
         `Awake.Alert` and `Awake.Wary`, each written as its path from the state, like \
         `V.option(\"Mood\", \"Calm\")`.\n\
         V.option('Mood', 'Awake'): `Mood.Awake` holds options of its own, and a value is \
         always one of them: give `Awake.Alert` or `Awake.Wary`.\n\
         V.attach('Nobody', {}): There's no module called `Nobody` to put on this.\n"
    );
}

/// `V.colour` is the runtime's own, which Cas's code uses too: its numbers go from 0 to 1.
#[test]
fn a_colour_outside_0_to_1_is_refused() {
    let game = start();
    let error = game
        .hosted
        .lua()
        .load("local V = ... return V.colour(2, 0, 0)")
        .call::<cas::mlua::Value>(game.hosted.helpers())
        .expect_err("refused");
    let error = message(error);
    assert!(
        error.contains("A colour's numbers go from 0 to 1, and one of them is 2.0."),
        "{error}"
    );
}

/// The runtime's own short names, which hosts used before 0.20.2, still work.
#[test]
fn the_older_short_names_still_work() {
    let game = start();
    let shown: String = game
        .hosted
        .lua()
        .load(
            "local V = ... local a, b, r = V.v2(1, 2), V.v3(1, 2, 3), V.rot(0, 90, 0) \
             return getmetatable(a).__cas .. getmetatable(b).__cas .. getmetatable(r).__cas \
             .. tostring(V.states.Mood['Awake.Wary'] == V.option('Mood', 'Awake.Wary'))",
        )
        .call(game.hosted.helpers())
        .unwrap();
    assert_eq!(shown, "Vector2Vector3Rotationtrue");
}

#[test]
fn destroy_takes_a_module_away_as_cas_own_destroy_does() {
    let game = start();
    let health: Table = game
        .hosted
        .lua()
        .load("local V = ... return V.attach(\"Health\", {})")
        .call(game.hosted.helpers())
        .unwrap();
    let module = cas::host::Module(health.clone());
    assert!(game.hosted.fields().get(&module, "hp").is_ok());
    let destroy: Function = game.hosted.helpers().get("destroy").unwrap();
    destroy.call::<()>(health.clone()).unwrap();
    // Destroying it again does nothing.
    destroy.call::<()>(health).unwrap();
    let refused = game.hosted.fields().get(&module, "hp").unwrap_err();
    assert!(format!("{refused:?}").contains("destroyed"), "{refused:?}");
}
