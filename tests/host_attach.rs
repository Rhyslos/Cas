//! Putting a module on a host's thing from Rust with starting values for its fields
//! (`Hosted::attach_with`, docs/host-api.md): every kind of `Value` a host can give, given
//! before `init` runs; every refusal, each in exactly `Fields::set`'s words, and each making
//! nothing; and the host's own fields given beside them.

use std::cell::RefCell;
use std::rc::Rc;

use cas::host::{Hosted, Module, Options, Value};
use cas::mlua::{Lua, Table};
use cas::project::{translate_hosted, Host, InMemory};
use cas::run::Stop;

const LIBRARY: &str =
    "export module Entity {\n    \n        Vector2 position: [0, 0];\n    \n}\nend\n";

const GAME: &str = "\
state Mood = [Calm, Angry, Combat [Melee, Ranged]];
state Weather = [Sunny, Rainy];
data Move {
    float speed;
    string clip;
}
module Crate {
    
        int hp: 3;
    
}
module Barrel {
    
        int hp: 1;
    
}
module BigCrate like Crate {
    
        hp: 9;
    
}
module Depot {
    
        Blueprint(Crate) kind: BigCrate;
        Crate made: nothing;
    
    init {
        made: new kind;
        print(\"made\", made, made.hp);
    }
}
single module Score {
    
        int points: 0;
    
}
module Goblin {
    
        int hp: 10;
        bigInt gold: 5;
        float speed: 1.5;
        bool angry: false;
        string name: \"Grub\";
        Vector2 spot: [1, 2];
        Vector3 place: [1, 2, 3];
        Rotation turn: [0, 90, 0];
        Colour tint: [1, 0.5, 0];
        Mood mood: Mood.Calm;
        Move move: { speed: 2.5, clip: \"walk\" };
        Array(int) loot: [1, 2, 3];
        Array bag: [1, \"two\"];
        Array(int) prices: [\"sword\": 10];
        Grid(int) tiles: Grid.filled(2, 2, 0);
        Crate box: nothing;
        Blueprint(Crate) next: Crate;
        string note: \"none\";
        private int rage: 0;
        lock int id: 7;
        static int count: 0;
        Cooldown reload: 0.5;
    
    init {
        Goblin.count +: 1;
        print(\"init\", hp, gold, speed, angry, name, spot, place, turn, tint, mood, move);
        print(\"init\", loot, bag, prices, tiles, box == nothing, next, note, rage, id, entity.position);
    }
    method string later() { return \"later \" + hp; }
}
assembly Camp {
    
        Crate store;
        int fires: 1;
    
}
print(\"ready\");
end
";

struct Game {
    hosted: Hosted,
    printed: Rc<RefCell<String>>,
}

fn host() -> Host {
    Host {
        library: "game".to_string(),
        fields: vec![("entity".to_string(), "Entity".to_string())],
    }
}

impl Game {
    fn start() -> Game {
        let mut files = InMemory::default();
        files.files.insert("game".to_string(), LIBRARY.to_string());
        let built = translate_hosted("main.cas", "main", GAME, &mut files, false, &host());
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
        hosted.start().unwrap();
        assert_eq!(printed.borrow_mut().split_off(0), "ready\n");
        Game { hosted, printed }
    }

    /// The host's fields for a new thing: an `Entity` at `[x, 0]`.
    fn entity(&self, x: f64) -> Table {
        self.hosted
            .lua()
            .load(
                "local V, x = ... local e = V.new(V.modules.Entity) e.v_position = V.vector2(x, 0) \
                 return { entity = e }",
            )
            .call((self.hosted.helpers(), x))
            .unwrap()
    }

    fn take_printed(&self) -> String {
        std::mem::take(&mut self.printed.borrow_mut())
    }

    fn goblins(&self) -> Value {
        self.hosted.fields().get_static("Goblin", "count").unwrap()
    }

    /// Why `attach_with` refused, checking it made nothing: no `init` ran.
    fn refused(&self, module: &str, values: &[(&str, Value)]) -> String {
        let count = self.goblins();
        let why = match self
            .hosted
            .attach_with(module, self.entity(0.0), values)
            .expect_err("refused")
        {
            Stop::Problem { message, .. } => message,
            Stop::Mistakes(m) => panic!("mistakes: {m:?}"),
        };
        assert_eq!(self.take_printed(), "", "a refused attach makes nothing");
        assert_eq!(self.goblins(), count, "a refused attach makes nothing");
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
fn every_kind_of_value_is_given_before_init_runs() {
    let game = Game::start();
    let crate_ = game
        .hosted
        .attach_with("Crate", game.entity(0.0), &[("hp", Value::Int(9))])
        .unwrap();
    let values: Vec<(&str, Value)> = vec![
        ("hp", Value::Int(4)),
        ("gold", Value::BigInt("123456789012345678901".into())),
        ("speed", Value::Int(3)),
        ("angry", Value::Bool(true)),
        ("name", text("Snag")),
        ("spot", Value::Vector2([5.0, 6.0])),
        ("place", Value::Vector3([7.0, 8.0, 9.5])),
        ("turn", Value::Rotation([0.0, 45.0, 0.0])),
        ("tint", Value::Colour([0.0, 1.0, 0.25, 0.5])),
        ("mood", option("Mood", "Combat.Melee")),
        ("move", move_(4.5, "run")),
        (
            "loot",
            Value::Array(vec![
                (Value::Int(0), Value::Int(7)),
                (Value::Int(1), Value::Int(8)),
            ]),
        ),
        (
            "bag",
            Value::Array(vec![
                (Value::Int(0), Value::Float(2.5)),
                (Value::Int(1), option("Weather", "Rainy")),
                (Value::Int(2), Value::Vector2([1.0, 1.0])),
            ]),
        ),
        (
            "prices",
            Value::Array(vec![
                (text("apple"), Value::Int(2)),
                (option("Mood", "Angry"), Value::Int(5)),
            ]),
        ),
        (
            "tiles",
            Value::Grid {
                width: 2,
                height: 1,
                squares: vec![Value::Int(1), Value::Int(2)],
            },
        ),
        ("box", Value::Module(crate_.clone())),
        ("next", Value::Blueprint("Crate".into())),
        ("note", Value::Nothing),
        ("rage", Value::Int(3)),
        ("id", Value::Int(70)),
    ];
    let goblin = game
        .hosted
        .attach_with("Goblin", game.entity(12.0), &values)
        .unwrap();
    // `init` saw every value given, and the host's own field.
    assert_eq!(
        game.take_printed(),
        "init 4 123456789012345678901 3.0 true Snag [5.0, 6.0] [7.0, 8.0, 9.5] [0.0, 45.0, 0.0] \
         [0.0, 1.0, 0.25, 0.5] Combat.Melee Move { speed: 4.5, clip: \"run\" }\n\
         init [7, 8] [2.5, Rainy, [1.0, 1.0]] [\"apple\": 2, Angry: 5] [[1, 2]] false Crate \
         nothing 3 70 [12.0, 0.0]\n"
    );
    let fields = game.hosted.fields();
    for (name, given) in &values {
        let got = fields.get(&goblin, name).unwrap();
        let want = match (name, given) {
            // An `int` given for a `float` field is a float in it.
            (&"speed", Value::Int(n)) => Value::Float(*n as f64),
            _ => given.clone(),
        };
        assert_eq!(&got, &want, "{name}");
    }
    assert_eq!(fields.get(&goblin, "box").unwrap(), Value::Module(crate_));
    assert_eq!(game.goblins(), Value::Int(1));
    // Fields not given keep their starting values, and the module's methods work.
    let goblin2 = game
        .hosted
        .attach_with("Goblin", game.entity(0.0), &[])
        .unwrap();
    assert!(game.take_printed().starts_with("init 10 5 1.5 false Grub"));
    let later: cas::mlua::Function = goblin2.table().get("v_later").unwrap();
    assert_eq!(
        later.call::<String>(goblin2.table().clone()).unwrap(),
        "later 10"
    );
    assert_eq!(game.goblins(), Value::Int(2));
}

#[test]
fn attach_with_and_attach_make_the_same_module() {
    let game = Game::start();
    game.hosted.attach("Goblin", game.entity(3.0)).unwrap();
    let plain = game.take_printed();
    game.hosted
        .attach_with("Goblin", game.entity(3.0), &[])
        .unwrap();
    assert_eq!(game.take_printed(), plain);
    // An assembly is put on a thing with its parts made, and a value for its own field.
    let camp = game
        .hosted
        .attach_with("Camp", game.entity(0.0), &[("fires", Value::Int(3))])
        .unwrap();
    let fields = game.hosted.fields();
    assert_eq!(fields.get(&camp, "fires").unwrap(), Value::Int(3));
    assert!(matches!(
        fields.get(&camp, "store").unwrap(),
        Value::Module(_)
    ));
}

/// Every refusal of a value for a field is `Fields::set`'s own, word for word.
#[test]
fn every_refusal_is_fields_sets_and_makes_nothing() {
    let game = Game::start();
    let other = game
        .hosted
        .attach_with("Goblin", game.entity(0.0), &[])
        .unwrap();
    game.take_printed();
    let barrel = game
        .hosted
        .attach_with("Barrel", game.entity(0.0), &[])
        .unwrap();
    let gone = game
        .hosted
        .attach_with("Crate", game.entity(0.0), &[])
        .unwrap();
    game.hosted
        .lua()
        .load("local V, m = ... V.begin(function() V.destroy(m) end)")
        .call::<()>((game.hosted.helpers(), gone.table().clone()))
        .unwrap();
    let cases: Vec<(&str, Value)> = vec![
        ("hpp", Value::Int(1)),
        ("hp", Value::Float(2.5)),
        ("hp", Value::Int(9_007_199_254_740_992)),
        ("hp", text("ten")),
        ("gold", Value::BigInt("12x".into())),
        ("speed", Value::Float(f64::NAN)),
        ("speed", Value::Bool(true)),
        ("name", Value::Int(1)),
        ("spot", Value::Vector3([1.0, 2.0, 3.0])),
        ("place", Value::Vector3([1.0, f64::INFINITY, 3.0])),
        ("turn", Value::Vector3([0.0, 90.0, 0.0])),
        ("tint", Value::Colour([1.0, 2.0, 0.0, 1.0])),
        ("mood", option("Weather", "Rainy")),
        ("mood", option("Mood", "Sleepy")),
        ("mood", option("Mood", "Combat")),
        (
            "move",
            Value::Data {
                name: "Move".into(),
                values: vec![("speed".into(), Value::Float(1.0))],
            },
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
            Value::Array(vec![(Value::Int(0), Value::Float(1.5))]),
        ),
        (
            "tiles",
            Value::Grid {
                width: 2,
                height: 2,
                squares: vec![Value::Int(1)],
            },
        ),
        ("box", Value::Module(barrel)),
        ("box", Value::Module(gone)),
        ("next", Value::Blueprint("Barrel".into())),
        ("next", Value::Blueprint("Nope".into())),
        ("reload", Value::Float(1.0)),
        ("count", Value::Int(1)),
        ("state", option("Mood", "Angry")),
    ];
    for (name, value) in cases {
        let by_set = game
            .hosted
            .fields()
            .set(&other, name, &value)
            .expect_err("set refuses it")
            .0;
        let by_attach = game.refused("Goblin", &[("angry", Value::Bool(true)), (name, value)]);
        assert_eq!(by_attach, by_set, "{name}");
    }
}

#[test]
fn what_only_attach_with_refuses_is_plain_too() {
    let game = Game::start();
    type Case<'a> = (&'a str, Vec<(&'a str, Value)>, &'a str);
    let cases: Vec<Case> = vec![
        (
            "Goblin",
            vec![("hp", Value::Int(1)), ("hp", Value::Int(2))],
            "`hp` was given twice. Give each field one starting value.",
        ),
        (
            "Goblin",
            vec![("entity", Value::Nothing)],
            "`Goblin` has no field called `entity`. Its fields are `hp`, `gold`, `speed`, \
             `angry`, `name`, `spot`, `place`, `turn`, `tint`, `mood`, `move`, `loot`, `bag`, \
             `prices`, `tiles`, `box`, `next`, `note`, `rage`, `id` and `reload`.",
        ),
        (
            "Camp",
            vec![("store", Value::Nothing)],
            "`store` is a part of `Camp`, made and destroyed with it, so it can't be swapped for \
             another. Change the part's own fields instead.",
        ),
        (
            "Gobblin",
            vec![("hp", Value::Int(1))],
            "There's no module called `Gobblin` to put on this.",
        ),
        (
            "Score",
            vec![],
            "`Score` is a single module, so it can't be put on this: a module the host puts on \
             its things is a template, one for each thing. Take `single` out of `single module \
             Score`.",
        ),
    ];
    for (module, values, want) in cases {
        assert_eq!(game.refused(module, &values), want, "{module} {values:?}");
    }
}

/// A module given as a value is held by reference: the very one, not a copy.
#[test]
fn a_module_given_is_the_very_one() {
    let game = Game::start();
    let crate_: Module = game
        .hosted
        .attach_with("Crate", game.entity(0.0), &[("hp", Value::Int(2))])
        .unwrap();
    let goblin = game
        .hosted
        .attach_with(
            "Goblin",
            game.entity(0.0),
            &[("box", Value::Module(crate_.clone()))],
        )
        .unwrap();
    game.hosted
        .fields()
        .set(&crate_, "hp", &Value::Int(40))
        .unwrap();
    let Value::Module(held) = game.hosted.fields().get(&goblin, "box").unwrap() else {
        panic!("a module")
    };
    assert_eq!(held, crate_);
    assert_eq!(
        game.hosted.fields().get(&held, "hp").unwrap(),
        Value::Int(40)
    );
}

/// A module built on another, giving a field a new starting value written short, and a module
/// making one from a kind in its `init` (0.23): put on a host's thing as any other module.
#[test]
fn short_fields_and_new_from_a_kind_attach_as_ever() {
    let game = Game::start();
    let big = game.hosted.attach("BigCrate", game.entity(0.0)).unwrap();
    let given = game
        .hosted
        .attach_with("BigCrate", game.entity(0.0), &[("hp", Value::Int(4))])
        .unwrap();
    let fields = game.hosted.fields();
    assert_eq!(fields.get(&big, "hp").unwrap(), Value::Int(9));
    assert_eq!(fields.get(&given, "hp").unwrap(), Value::Int(4));
    game.hosted.attach("Depot", game.entity(0.0)).unwrap();
    assert_eq!(game.take_printed(), "made BigCrate { hp: 9 } 9\n");
}
