//! Reading and writing a module's fields from a host, by name, with Cas's types
//! (docs/host-api.md): every type, every refusal's message, saving a module and loading it
//! back, and random values that must never corrupt anything. The program is
//! `tests/host/goblin.cas`.

use std::cell::RefCell;
use std::rc::Rc;

use cas::host::{Hosted, Module, Options, Refused, Snapshot, Value};
use cas::luau::Editing;
use cas::mlua::{Lua, Table};
use cas::project::{translate_for_editor, InMemory};

/// The program, started, with what it prints so far.
struct Game {
    hosted: Hosted,
    printed: Rc<RefCell<String>>,
}

fn start(source: &str) -> Game {
    let mut files = InMemory::default();
    let editing = Editing {
        debug: None,
        reload: false,
    };
    let built = translate_for_editor("goblin.cas", "main", source, &mut files, &editing);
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
    let mut hosted = Hosted::new(Lua::new(), &program, &built.names, options).expect("starts");
    hosted.start().expect("runs");
    Game { hosted, printed }
}

fn goblin_source() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/host/goblin.cas"
    ))
    .unwrap()
}

impl Game {
    fn goblin() -> (Game, Module) {
        let game = start(&goblin_source());
        let g = game.top("g");
        (game, g)
    }

    /// The module held by the top of the file's variable `name`.
    fn top(&self, name: &str) -> Module {
        let top: Table = self
            .hosted
            .lua()
            .load("local V = ... return V.top_table()")
            .call(self.hosted.helpers())
            .unwrap();
        Module(top.get(format!("v_{name}")).unwrap())
    }

    /// What `g.show()` prints now.
    fn shown(&self, m: &Module) -> String {
        self.printed.borrow_mut().clear();
        let show: cas::mlua::Function = m.table().get("v_show").unwrap();
        show.call::<()>(m.table().clone()).unwrap();
        self.printed.borrow().clone()
    }

    fn set(&self, m: &Module, name: &str, value: Value) -> Result<(), Refused> {
        self.hosted.fields().set(m, name, &value)
    }

    fn refused(&self, m: &Module, name: &str, value: Value) -> String {
        let before = self.shown(m);
        let why = self.set(m, name, value).expect_err("refused").0;
        assert_eq!(self.shown(m), before, "a refused write changes nothing");
        why
    }
}

fn text(s: &str) -> Value {
    Value::Text(s.to_string())
}

fn option(state: &str, option: &str) -> Value {
    Value::Option {
        state: state.to_string(),
        option: option.to_string(),
    }
}

fn move_(speed: f64, clip: &str) -> Value {
    Value::Data {
        name: "Move".to_string(),
        values: vec![
            ("speed".to_string(), Value::Float(speed)),
            ("clip".to_string(), text(clip)),
        ],
    }
}

#[test]
fn fields_are_listed_with_their_types_marks_and_values() {
    let (game, g) = Game::goblin();
    let fields = game.hosted.fields().list(&g).unwrap();
    let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "hp", "gold", "speed", "angry", "name", "spot", "place", "turn", "tint", "mood",
            "move", "loot", "path", "bag", "prices", "tiles", "friend", "target", "rage", "id",
            "reload"
        ]
    );
    let field = |n: &str| fields.iter().find(|f| f.name == n).unwrap();
    assert_eq!(field("hp").ty, "int");
    assert_eq!(field("hp").value, Value::Int(10));
    assert_eq!(field("gold").value, Value::BigInt("5".into()));
    assert_eq!(field("speed").value, Value::Float(1.5));
    assert_eq!(field("angry").value, Value::Bool(false));
    assert_eq!(field("name").value, text("Grub"));
    assert_eq!(field("spot").value, Value::Vector2([1.0, 2.0]));
    assert_eq!(field("place").value, Value::Vector3([1.0, 2.0, 3.0]));
    assert_eq!(field("turn").value, Value::Rotation([0.0, 90.0, 0.0]));
    assert_eq!(field("tint").value, Value::Colour([1.0, 0.5, 0.0, 1.0]));
    assert_eq!(field("mood").ty, "Mood");
    assert_eq!(field("mood").value, option("Mood", "Calm"));
    assert_eq!(field("move").value, move_(2.5, "walk"));
    assert_eq!(field("loot").ty, "Array(int)");
    assert_eq!(
        field("loot").value,
        Value::Array(vec![
            (Value::Int(0), Value::Int(1)),
            (Value::Int(1), Value::Int(2)),
            (Value::Int(2), Value::Int(3))
        ])
    );
    assert_eq!(
        field("bag").value,
        Value::Array(vec![
            (Value::Int(0), Value::Int(1)),
            (Value::Int(1), text("two")),
            (Value::Int(2), Value::Float(3.5))
        ])
    );
    assert_eq!(
        field("prices").value,
        Value::Array(vec![
            (text("sword"), Value::Int(10)),
            (text("apple"), Value::Int(2))
        ])
    );
    assert_eq!(
        field("tiles").value,
        Value::Grid {
            width: 2,
            height: 2,
            squares: vec![Value::Int(0); 4]
        }
    );
    assert_eq!(field("friend").value, Value::Nothing);
    assert!(field("rage").private && !field("hp").private);
    assert!(field("id").locked);
    assert!(matches!(field("reload").value, Value::Other { ref kind, .. } if kind == "Cooldown"));
    assert_eq!(
        game.hosted.fields().state(&g).unwrap(),
        Some(option("Mood", "Calm"))
    );
    let statics = game.hosted.fields().statics("Goblin").unwrap();
    assert_eq!(statics.len(), 1);
    assert_eq!(
        (statics[0].name.as_str(), &statics[0].value),
        ("count", &Value::Int(0))
    );
    assert!(statics[0].is_static);
}

#[test]
fn every_type_can_be_written_and_read_back() {
    let (game, g) = Game::goblin();
    let crate_ = {
        let lua = game.hosted.lua();
        let made: Table = lua
            .load("local V = ... return V.new(V.modules.Crate)")
            .call(game.hosted.helpers())
            .unwrap();
        Module(made)
    };
    let writes = [
        ("hp", Value::Int(42)),
        ("gold", Value::BigInt("-123456789012345678901".into())),
        ("speed", Value::Float(3.25)),
        ("angry", Value::Bool(true)),
        ("name", text("Snag")),
        ("spot", Value::Vector2([5.0, 6.0])),
        ("place", Value::Vector3([7.0, 8.0, 9.5])),
        ("turn", Value::Rotation([10.0, 20.0, 30.0])),
        ("tint", Value::Colour([0.25, 0.5, 0.75, 0.5])),
        ("mood", option("Mood", "Combat.Melee")),
        ("move", move_(9.0, "run")),
        ("loot", Value::Array(vec![(Value::Int(0), Value::Int(7))])),
        (
            "path",
            Value::Array(vec![(Value::Int(0), Value::Vector3([1.0, 1.0, 1.0]))]),
        ),
        (
            "bag",
            Value::Array(vec![
                (Value::Int(0), Value::Float(2.0)),
                (Value::Int(1), option("Weather", "Rainy")),
                (Value::Int(2), Value::Module(g.clone())),
            ]),
        ),
        (
            "prices",
            Value::Array(vec![
                (option("Mood", "Angry"), Value::Int(1)),
                (Value::Int(5), Value::Int(2)),
            ]),
        ),
        (
            "tiles",
            Value::Grid {
                width: 3,
                height: 1,
                squares: vec![Value::Int(1), Value::Nothing, Value::Int(3)],
            },
        ),
        ("friend", Value::Module(g.clone())),
        ("target", Value::Module(crate_.clone())),
        ("rage", Value::Int(99)),
        ("id", Value::Int(8)),
    ];
    for (name, value) in &writes {
        game.set(&g, name, value.clone())
            .unwrap_or_else(|r| panic!("{name}: {r}"));
        assert_eq!(
            &game.hosted.fields().get(&g, name).unwrap(),
            value,
            "{name}"
        );
    }
    // An int goes where a float or a bigInt goes, as in Cas.
    game.set(&g, "speed", Value::Int(2)).unwrap();
    assert_eq!(
        game.hosted.fields().get(&g, "speed").unwrap(),
        Value::Float(2.0)
    );
    game.set(&g, "gold", Value::Int(12)).unwrap();
    assert_eq!(
        game.hosted.fields().get(&g, "gold").unwrap(),
        Value::BigInt("12".into())
    );
    // Any field may be nothing.
    game.set(&g, "name", Value::Nothing).unwrap();
    let shown = game.shown(&g);
    assert!(
        shown.starts_with(
            "42 12 2.0 true nothing [5.0, 6.0] [7.0, 8.0, 9.5] [10.0, 20.0, 30.0] \
             [0.25, 0.5, 0.75, 0.5] Combat.Melee Move { speed: 9.0, clip: \"run\" } [7] \
             [[1.0, 1.0, 1.0]] [2.0, Rainy, Goblin { state: Calm, hp: 42,"
        ),
        "{shown}"
    );
    assert!(shown.ends_with("Crate { hp: 3 } 99 8 Calm\n"), "{shown}");
    // Statics.
    game.hosted
        .fields()
        .set_static("Goblin", "count", &Value::Int(4))
        .unwrap();
    assert_eq!(
        game.hosted.fields().get_static("Goblin", "count").unwrap(),
        Value::Int(4)
    );
}

#[test]
fn every_refusal_says_why_and_how_to_put_it_right() {
    let (game, g) = Game::goblin();
    let crate_ = Value::Module(Module(
        game.hosted
            .lua()
            .load("local V = ... return V.new(V.modules.Crate)")
            .call::<Table>(game.hosted.helpers())
            .unwrap(),
    ));
    let cases: Vec<(&str, Value)> = vec![
        ("hpp", Value::Int(1)),
        ("hp", Value::Float(2.5)),
        ("hp", Value::Int(9_007_199_254_740_992)),
        ("hp", text("ten")),
        ("gold", text("lots")),
        ("gold", Value::BigInt("12x".into())),
        ("speed", Value::Float(f64::NAN)),
        ("speed", Value::Bool(true)),
        ("angry", Value::Int(1)),
        ("name", Value::Int(1)),
        ("spot", Value::Vector3([1.0, 2.0, 3.0])),
        ("place", Value::Vector3([1.0, f64::INFINITY, 3.0])),
        ("turn", Value::Vector3([1.0, 2.0, 3.0])),
        ("tint", Value::Colour([1.0, 2.0, 0.0, 1.0])),
        ("tint", text("#ff0000")),
        ("mood", option("Weather", "Rainy")),
        ("mood", option("Mood", "Sleepy")),
        ("mood", option("Mood", "Combat")),
        ("mood", text("Calm")),
        ("move", option("Mood", "Calm")),
        (
            "move",
            Value::Data {
                name: "Move".into(),
                values: vec![("speed".into(), Value::Float(1.0))],
            },
        ),
        (
            "move",
            Value::Data {
                name: "Move".into(),
                values: vec![
                    ("speed".into(), Value::Float(1.0)),
                    ("clip".into(), text("x")),
                    ("loud".into(), Value::Bool(true)),
                ],
            },
        ),
        (
            "move",
            Value::Data {
                name: "Move".into(),
                values: vec![("speed".into(), text("fast")), ("clip".into(), text("x"))],
            },
        ),
        (
            "move",
            Value::Data {
                name: "Jump".into(),
                values: vec![],
            },
        ),
        (
            "loot",
            Value::Array(vec![(Value::Int(0), Value::Float(1.5))]),
        ),
        (
            "loot",
            Value::Array(vec![
                (Value::Int(0), Value::Int(1)),
                (Value::Int(0), Value::Int(2)),
            ]),
        ),
        (
            "loot",
            Value::Array(vec![(Value::Float(0.5), Value::Int(1))]),
        ),
        ("loot", Value::Int(3)),
        ("bag", Value::Array(vec![(Value::Int(0), move_(1.0, "x"))])),
        (
            "tiles",
            Value::Grid {
                width: 2,
                height: 2,
                squares: vec![Value::Int(1)],
            },
        ),
        (
            "tiles",
            Value::Grid {
                width: 1,
                height: 1,
                squares: vec![text("x")],
            },
        ),
        ("friend", crate_.clone()),
        ("friend", Value::Int(3)),
        ("target", Value::Module(g.clone())),
        ("reload", Value::Float(1.0)),
        ("count", Value::Int(1)),
        ("state", option("Mood", "Angry")),
    ];
    let mut out = String::new();
    for (name, value) in cases {
        out.push_str(&format!("{name}: {}\n", game.refused(&g, name, value)));
    }
    let expected = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/host/refusals.txt"
    ))
    .unwrap_or_default()
    .replace("\r\n", "\n");
    if std::env::var_os("CAS_BLESS").is_some() {
        std::fs::write(
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/host/refusals.txt"),
            &out,
        )
        .unwrap();
    } else {
        assert_eq!(out, expected);
    }
}

#[test]
fn a_module_saved_and_loaded_back_prints_the_same() {
    let (game, g) = Game::goblin();
    for (name, value) in [
        ("hp", Value::Int(3)),
        ("speed", Value::Float(4.0)),
        ("mood", option("Mood", "Angry")),
        ("rage", Value::Int(12)),
        ("move", move_(1.0, "limp")),
        ("friend", Value::Module(g.clone())),
    ] {
        game.set(&g, name, value).unwrap();
    }
    game.hosted
        .fields()
        .load_state(&g, &option("Mood", "Combat.Ranged"))
        .unwrap();
    let before = game.shown(&g);
    let saved: Snapshot = game.hosted.fields().snapshot(&g).unwrap();
    assert_eq!(saved.module, "Goblin");
    assert_eq!(saved.state, Some(option("Mood", "Combat.Ranged")));
    // A fresh goblin, given the snapshot, is the same.
    let fresh = Module(
        game.hosted
            .lua()
            .load("local V = ... return V.new(V.modules.Goblin)")
            .call::<Table>(game.hosted.helpers())
            .unwrap(),
    );
    assert_ne!(game.shown(&fresh), before);
    game.printed.borrow_mut().clear();
    game.hosted.fields().restore(&fresh, &saved).unwrap();
    // Loading is quiet: no `exit` or `enter` ran.
    assert_eq!(*game.printed.borrow(), "");
    assert_eq!(game.shown(&fresh), before);
    assert_eq!(game.hosted.fields().snapshot(&fresh).unwrap(), saved);
}

#[test]
fn a_snapshot_that_does_not_fit_changes_nothing() {
    let (game, g) = Game::goblin();
    let mut saved = game.hosted.fields().snapshot(&g).unwrap();
    saved.fields[0].1 = Value::Int(77);
    saved.fields.push(("gone".into(), Value::Int(1)));
    let before = game.shown(&g);
    let why = game.hosted.fields().restore(&g, &saved).unwrap_err();
    assert!(
        why.0.starts_with("`Goblin` has no field called `gone`."),
        "{why}"
    );
    assert_eq!(
        game.shown(&g),
        before,
        "the hp before it wasn't written either"
    );
    // A snapshot of another module.
    let mut other = game.hosted.fields().snapshot(&g).unwrap();
    other.module = "Crate".into();
    assert_eq!(
        game.hosted.fields().restore(&g, &other).unwrap_err().0,
        "This snapshot is of a `Crate`, and the module given is a `Goblin`, so it can't be put \
         back into it. Give it a `Crate`."
    );
    // A state that doesn't fit.
    let mut wrong = game.hosted.fields().snapshot(&g).unwrap();
    wrong.state = Some(option("Weather", "Sunny"));
    assert!(game.hosted.fields().restore(&g, &wrong).is_err());
    assert_eq!(game.shown(&g), before);
}

#[test]
fn a_hosts_state_change_runs_exit_and_enter_and_loading_does_not() {
    let (game, g) = Game::goblin();
    game.printed.borrow_mut().clear();
    game.hosted
        .fields()
        .set_state(&g, &option("Mood", "Angry"))
        .unwrap();
    assert_eq!(*game.printed.borrow(), "Grub exit Calm\nGrub enter Angry\n");
    game.printed.borrow_mut().clear();
    game.hosted
        .fields()
        .load_state(&g, &option("Mood", "Calm"))
        .unwrap();
    assert_eq!(*game.printed.borrow(), "");
    assert_eq!(
        game.hosted.fields().state(&g).unwrap(),
        Some(option("Mood", "Calm"))
    );
    // And `exit` runs for the option it was loaded into, as it leaves.
    game.hosted
        .fields()
        .set_state(&g, &option("Mood", "Angry"))
        .unwrap();
    assert_eq!(*game.printed.borrow(), "Grub exit Calm\nGrub enter Angry\n");
    let fields = game.hosted.fields();
    assert_eq!(
        fields
            .set_state(&g, &option("Mood", "Combat"))
            .unwrap_err()
            .0,
        "`Mood.Combat` holds options of its own, and a value is always one of them, so give \
         `Goblin`'s state one of `Combat.Melee` or `Combat.Ranged`."
    );
    assert_eq!(
        fields.set_state(&g, &Value::Nothing).unwrap_err().0,
        "A Goblin is always in one of its options, never in nothing. Give it one of `Mood`'s \
         options: `Calm`, `Angry`, `Combat.Melee` or `Combat.Ranged`."
    );
    let crate_ = Module(
        game.hosted
            .lua()
            .load("local V = ... return V.new(V.modules.Crate)")
            .call::<Table>(game.hosted.helpers())
            .unwrap(),
    );
    assert_eq!(fields.state(&crate_).unwrap(), None);
    assert_eq!(
        fields
            .set_state(&crate_, &option("Mood", "Calm"))
            .unwrap_err()
            .0,
        "`Crate` has no state of its own, so it can't be put in an option. Give it one, written \
         straight in the module, like `state: DoorState.Locked;`."
    );
}

#[test]
fn statics_destroyed_modules_and_things_that_are_not_modules() {
    let (game, g) = Game::goblin();
    let fields = game.hosted.fields();
    assert_eq!(
        fields.get_static("Goblin", "hp").unwrap_err().0,
        "`hp` isn't a static field of `Goblin`: each Goblin has its own. Read and change it on \
         one of them."
    );
    assert_eq!(
        fields
            .set_static("Goblin", "count", &Value::Float(1.5))
            .unwrap_err()
            .0,
        "`Goblin.count` is an `int`, a whole number, so it can't hold 1.5, a `float`. Give it a \
         whole number, like 2."
    );
    assert_eq!(
        fields.statics("Orc").unwrap_err().0,
        "There's no module called `Orc`. Check its name as it's written in the program."
    );
    let plain = Module(game.hosted.lua().create_table().unwrap());
    assert_eq!(
        fields.get(&plain, "hp").unwrap_err().0,
        "That isn't a module: a host reads and writes the fields of modules Cas made, like \
         the one `V.attach` gives back."
    );
    game.hosted
        .lua()
        .load("local V, g = ... V.destroy(g)")
        .call::<()>((game.hosted.helpers(), g.table().clone()))
        .unwrap();
    assert_eq!(
        fields.set(&g, "hp", &Value::Int(1)).unwrap_err().0,
        "This module was destroyed, so its fields can't be read or changed. Ask whether it's \
         still there first."
    );
}

#[test]
fn a_host_in_luau_reads_and_writes_with_cas_own_values() {
    let (game, g) = Game::goblin();
    let out: String = game
        .hosted
        .lua()
        .load(
            r#"
            local V, g = ...
            local said = {}
            V.field_set(g, "hp", 4)
            V.field_set(g, "place", V.v3(4, 5, 6))
            V.field_set(g, "loot", V.list({ 9, 8 }, "int"))
            local ok, why = pcall(V.field_set, g, "hp", 2.5)
            table.insert(said, why)
            ok, why = pcall(V.field_set, g, "mood", V.states.Weather.Sunny)
            table.insert(said, why)
            V.state_set(g, V.states.Mood.Angry)
            V.static_set("Goblin", "count", 3)
            table.insert(said, tostring(V.field_get(g, "hp")) .. " " .. tostring(V.static_get("Goblin", "count")))
            table.insert(said, V.state_get(g).path)
            table.insert(said, tostring(#V.field_list(g)) .. " " .. V.field_list(g)[1].name)
            return table.concat(said, "\n")
        "#,
        )
        .call((game.hosted.helpers(), g.table().clone()))
        .unwrap();
    assert_eq!(
        out,
        "`hp` is an `int`, a whole number, so it can't hold 2.5, a `float`. Give it a whole \
         number, like 3.\n`mood` holds one of `Mood`'s options, so it can't hold \
         `Weather.Sunny`. Give it one of `Mood`'s options: `Calm`, `Angry`, `Combat.Melee` or \
         `Combat.Ranged`.\n4 3\nAngry\n21 hp"
    );
    assert!(game
        .shown(&g)
        .starts_with("4 5 1.5 false Grub [1.0, 2.0] [4.0, 5.0, 6.0]"));
}

#[test]
fn an_assemblys_parts_are_saved_inside_it_and_never_swapped() {
    let source = "state DoorState = [Shut, Open];\n\
                  module Door {\n    \n        string where: \"front\";\n        state: DoorState.Shut;\n    \n}\n\
                  assembly House {\n    \n        Door front;\n        int visitors: 0;\n    \n    \
                  method show() { print(visitors, front.where, front.state); }\n}\n\
                  House h: new House;\nend";
    let game = start(source);
    let h = game.top("h");
    let fields = game.hosted.fields();
    let list = fields.list(&h).unwrap();
    assert!(list[0].part && list[0].name == "front");
    let Value::Module(front) = list[0].value.clone() else {
        panic!("a part is a module")
    };
    fields.set(&front, "where", &text("back")).unwrap();
    fields
        .load_state(&front, &option("DoorState", "Open"))
        .unwrap();
    fields.set(&h, "visitors", &Value::Int(2)).unwrap();
    let saved = fields.snapshot(&h).unwrap();
    assert_eq!(saved.parts.len(), 1);
    assert_eq!(saved.parts[0].1.state, Some(option("DoorState", "Open")));
    let before = game.shown(&h);
    assert_eq!(before, "2 back Open\n");
    let fresh = Module(
        game.hosted
            .lua()
            .load("local V = ... return V.new(V.modules.House)")
            .call::<Table>(game.hosted.helpers())
            .unwrap(),
    );
    assert_eq!(game.shown(&fresh), "0 front Shut\n");
    fields.restore(&fresh, &saved).unwrap();
    assert_eq!(game.shown(&fresh), before);
    assert_eq!(
        fields
            .set(&h, "front", &Value::Module(front))
            .unwrap_err()
            .0,
        "`front` is a part of `House`, made and destroyed with it, so it can't be swapped for \
         another. Change the part's own fields instead."
    );
}

#[test]
fn names_two_files_share_are_shown_as_written() {
    let mut files = InMemory::default();
    files.files.insert(
        "other".into(),
        "state Mood = [Up, Down];\nexport module Thing {\n    Mood mood: Mood.Up;\n}\nend".into(),
    );
    let main = "import Thing from \"other\";\nstate Mood = [Calm, Angry];\n\
                module Goblin {\n    Mood mood: Mood.Calm; Array(Mood) moods: [];\n}\n\
                Goblin g: new Goblin;\nThing t: new Thing;\nend";
    let editing = Editing {
        debug: None,
        reload: false,
    };
    let built = translate_for_editor("main.cas", "main", main, &mut files, &editing);
    let program = built.result.unwrap_or_else(|_| panic!("no mistakes"));
    assert!(
        !program.renamed.is_empty(),
        "the two `Mood`s need inside names"
    );
    let mut hosted = Hosted::new(Lua::new(), &program, &built.names, Options::default()).unwrap();
    hosted.start().unwrap();
    let top: Table = hosted
        .lua()
        .load("local V = ... return V.top_table()")
        .call(hosted.helpers())
        .unwrap();
    let g = Module(top.get("v_g").unwrap());
    let t = Module(top.get("v_t").unwrap());
    let fields = hosted.fields();
    let list = fields.list(&g).unwrap();
    assert_eq!(list[0].ty, "Mood");
    assert_eq!(list[1].ty, "Array(Mood)");
    assert_eq!(list[0].value, option("Mood", "Calm"));
    assert_eq!(fields.get(&t, "mood").unwrap(), option("Mood", "Up"));
    fields.set(&g, "mood", &option("Mood", "Angry")).unwrap();
    fields.set(&t, "mood", &option("Mood", "Down")).unwrap();
    let why = fields
        .set(&g, "mood", &option("Mood", "Down"))
        .unwrap_err()
        .0;
    assert_eq!(
        why,
        "`Mood` has no option `Down`, so `mood` can't be given it. Its options are `Calm` and \
         `Angry`."
    );
}

/// Random numbers that repeat, for the fuzz test.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn number(&mut self) -> f64 {
        match self.below(6) {
            0 => f64::NAN,
            1 => f64::INFINITY,
            2 => -1e300,
            3 => (self.below(2000) as f64 - 1000.0) / 7.0,
            4 => self.below(3) as f64,
            _ => (self.below(100) as f64) / 100.0,
        }
    }

    fn word(&mut self) -> String {
        [
            "Calm",
            "Angry",
            "Combat",
            "Combat.Melee",
            "Mood",
            "Weather",
            "Rainy",
            "speed",
            "clip",
            "",
            "Move",
            "x",
        ][self.below(12) as usize]
            .to_string()
    }

    fn value(&mut self, depth: u32, modules: &[Module]) -> Value {
        let most = if depth > 2 { 9 } else { 16 };
        match self.below(most) {
            0 => Value::Nothing,
            1 => Value::Int(self.next() as i64 >> self.below(64)),
            2 => Value::BigInt(
                ["12", "-5", "x1", "", "99999999999999999999999"][self.below(5) as usize].into(),
            ),
            3 => Value::Float(self.number()),
            4 => Value::Bool(self.below(2) == 0),
            5 => Value::Text(self.word()),
            6 => Value::Vector2([self.number(), self.number()]),
            7 => Value::Vector3([self.number(), self.number(), self.number()]),
            8 => Value::Colour([self.number(), self.number(), self.number(), self.number()]),
            9 => Value::Rotation([self.number(), self.number(), self.number()]),
            10 => Value::Option {
                state: self.word(),
                option: self.word(),
            },
            11 => Value::Data {
                name: self.word(),
                values: (0..self.below(4))
                    .map(|_| (self.word(), self.value(depth + 1, modules)))
                    .collect(),
            },
            12 => Value::Array(
                (0..self.below(4))
                    .map(|_| {
                        (
                            self.value(depth + 1, modules),
                            self.value(depth + 1, modules),
                        )
                    })
                    .collect(),
            ),
            13 => {
                let (width, height) = (self.below(3) as usize, self.below(3) as usize);
                let count = if self.below(4) == 0 {
                    width * height + 1
                } else {
                    width * height
                };
                Value::Grid {
                    width,
                    height,
                    squares: (0..count).map(|_| self.value(depth + 1, modules)).collect(),
                }
            }
            14 => Value::Module(modules[self.below(modules.len() as u64) as usize].clone()),
            _ => Value::Other {
                kind: "Task".into(),
                text: "x".into(),
            },
        }
    }
}

#[test]
fn random_values_never_corrupt_anything() {
    let (game, g) = Game::goblin();
    let fields = game.hosted.fields();
    let names: Vec<String> = fields
        .list(&g)
        .unwrap()
        .into_iter()
        .map(|f| f.name)
        .collect();
    let crate_ = Module(
        game.hosted
            .lua()
            .load("local V = ... return V.new(V.modules.Crate)")
            .call::<Table>(game.hosted.helpers())
            .unwrap(),
    );
    let modules = [g.clone(), crate_];
    let mut dice = Dice(0x5eed_1234_abcd_0001);
    let mut taken = 0;
    for round in 0..4000 {
        let name = if dice.below(20) == 0 {
            "nope".to_string()
        } else {
            names[dice.below(names.len() as u64) as usize].clone()
        };
        let value = dice.value(0, &modules);
        let before = fields.snapshot(&g).unwrap();
        match fields.set(&g, &name, &value) {
            Ok(()) => {
                taken += 1;
                // What was taken reads back, and the goblin still shows.
                fields.get(&g, &name).unwrap();
            }
            Err(why) => {
                assert!(!why.0.is_empty());
                assert!(!why.0.contains("bug in Cas"), "{why}");
                assert_eq!(
                    fields.snapshot(&g).unwrap(),
                    before,
                    "round {round}: {value:?}"
                );
            }
        }
        game.shown(&g);
        if dice.below(10) == 0 {
            let state = dice.value(0, &modules);
            let _ = fields.load_state(&g, &state);
            assert!(matches!(
                fields.state(&g).unwrap(),
                Some(Value::Option { .. })
            ));
        }
    }
    assert!(taken > 100, "only {taken} values fitted");
}

#[test]
fn a_fields_hints_reach_the_host_for_its_properties_panel() {
    let game = start(
        r#"module Hero {
    
        group "Movement";
        float speed: 5 (0..10, "How fast it walks");
        int jumps: 1 (0..3);
        bigInt gold: 5 (0..99999999999999999999);
        group "Looks";
        string name: "Ada" ("Shown above its head");
        private int rage: 0 (-5..5);
        bool brave: true;
    
}
module Plain {
    int hp: 3;
}
Hero h: new Hero;
Plain p: new Plain;
end
"#,
    );
    let fields = game.hosted.fields();
    let list = fields.list(&game.top("h")).unwrap();
    let hints: Vec<(&str, &cas::host::Hints)> =
        list.iter().map(|f| (f.name.as_str(), &f.hints)).collect();
    let none = cas::host::Hints::default();
    let movement = Some("Movement".to_string());
    let looks = Some("Looks".to_string());
    assert_eq!(
        hints,
        vec![
            (
                "speed",
                &cas::host::Hints {
                    range: Some((Value::Float(0.0), Value::Float(10.0))),
                    tip: Some("How fast it walks".to_string()),
                    group: movement.clone(),
                }
            ),
            (
                "jumps",
                &cas::host::Hints {
                    range: Some((Value::Int(0), Value::Int(3))),
                    tip: None,
                    group: movement.clone(),
                }
            ),
            (
                "gold",
                &cas::host::Hints {
                    range: Some((
                        Value::BigInt("0".to_string()),
                        Value::BigInt("99999999999999999999".to_string())
                    )),
                    tip: None,
                    group: movement,
                }
            ),
            (
                "name",
                &cas::host::Hints {
                    range: None,
                    tip: Some("Shown above its head".to_string()),
                    group: looks.clone(),
                }
            ),
            (
                "rage",
                &cas::host::Hints {
                    range: Some((Value::Int(-5), Value::Int(5))),
                    tip: None,
                    group: looks.clone(),
                }
            ),
            (
                "brave",
                &cas::host::Hints {
                    range: None,
                    tip: None,
                    group: looks,
                }
            ),
        ]
    );
    // Cas never clamps to a range: a host may write any number that fits the type.
    fields
        .set(&game.top("h"), "speed", &Value::Float(50.0))
        .unwrap();
    assert_eq!(
        fields.get(&game.top("h"), "speed").unwrap(),
        Value::Float(50.0)
    );
    // A module without hints has none.
    let plain = fields.list(&game.top("p")).unwrap();
    assert_eq!(plain[0].hints, none);
    // A host in Luau gets them too, the range as numbers.
    let out: String = game
        .hosted
        .lua()
        .load(
            r#"
            local V, h = ...
            local f = V.field_list(h)[1]
            return f.name .. " " .. f.range[1] .. ".." .. f.range[2] .. " " .. f.tip .. " " .. f.group
        "#,
        )
        .call((game.hosted.helpers(), game.top("h").table().clone()))
        .unwrap();
    assert_eq!(out, "speed 0..10 How fast it walks Movement");
}
