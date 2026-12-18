//! Reaching a single module by its name from a host (0.40, decision 216): `Fields::single`
//! (and `V.single` in Luau) gives the single module itself, so every call on a module works
//! on it, listing and reading, setting and checking, its state, and a snapshot; every refusal
//! word for word; before the program starts and while single modules are being made; a
//! program translated plainly, for an editor, and of several files; a single module in the
//! host's library; one destroyed; and through a reload, a single kept and one new.

use std::cell::RefCell;
use std::rc::Rc;

use cas::host::{Hosted, Options, Refused, Reload, Value};
use cas::luau::Editing;
use cas::mlua::{Function, Lua};
use cas::project::{
    translate_for_editor, translate_hosted, translate_hosted_for_editor, Built, Host, InMemory,
};

const GAME: &str = "\
state Phase = [Menu, Playing, Over];

single module Game {
    int money: 5;
    private string secret: \"x\";
    Array(int) scores: [];
    state: Phase.Menu;
    enter Playing {
        print(\"playing with {money}\");
    }
    exit Menu {
        print(\"menu closed\");
    }
    update {
        is money > 100? then {
            print(\"rich: {money}\");
        }
    }
}

single module World {
    float day: 1;
}

module Goblin {
    int hp: 3;
}

print(\"started with {Game.money}\");
end
";

fn editing(reload: bool) -> Editing {
    Editing {
        debug: None,
        reload,
    }
}

fn built(source: &str, editing: &Editing) -> Built {
    let mut files = InMemory::default();
    translate_for_editor("main.cas", "main", source, &mut files, editing)
}

/// The program, made and started, with what it prints.
fn made(built: &Built) -> (Hosted, Rc<RefCell<String>>) {
    let program = built.result.as_ref().unwrap_or_else(|m| {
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
    let hosted = Hosted::new(Lua::new(), program, &built.names, options).expect("loads");
    (hosted, printed)
}

fn started(source: &str) -> (Hosted, Rc<RefCell<String>>) {
    let (mut hosted, printed) = made(&built(source, &editing(false)));
    hosted.start().expect("runs");
    (hosted, printed)
}

fn take(printed: &Rc<RefCell<String>>) -> String {
    std::mem::take(&mut printed.borrow_mut())
}

fn refused(text: &str) -> Refused {
    Refused(text.to_string())
}

/// `Fields::single` gives the single module, the very one game code uses: its fields listed
/// (private ones too), read, set (game code sees the new value) and checked; its state put in
/// another option, with `exit` and `enter` or quietly; a snapshot and putting it back.
#[test]
fn a_single_module_is_reached_by_its_name() {
    let (mut hosted, printed) = started(GAME);
    assert_eq!(take(&printed), "started with 5\n");
    let fields = hosted.fields();
    let game = fields.single("Game").unwrap();
    assert_eq!(game.name().as_deref(), Some("Game"));
    let listed = fields.list(&game).unwrap();
    let names: Vec<&str> = listed.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["money", "secret", "scores"]);
    assert!(listed[1].private);
    assert_eq!(fields.get(&game, "money").unwrap(), Value::Int(5));
    fields.set(&game, "money", &Value::Int(250)).unwrap();
    assert_eq!(
        fields.check(&game, "money", &Value::Float(2.5)),
        Err(refused(
            "`money` is an `int`, a whole number, so it can't hold 2.5, a `float`. Give it a \
             whole number, like 3."
        ))
    );
    // The same module every time it's asked for.
    assert_eq!(fields.single("Game").unwrap(), game);
    assert_eq!(
        fields.state(&game).unwrap(),
        Some(Value::Option {
            state: "Phase".into(),
            option: "Menu".into()
        })
    );
    fields
        .set_state(
            &game,
            &Value::Option {
                state: "Phase".into(),
                option: "Playing".into(),
            },
        )
        .unwrap();
    assert_eq!(take(&printed), "menu closed\nplaying with 250\n");
    hosted.frame(0.25).unwrap();
    assert_eq!(take(&printed), "rich: 250\n");
    // A snapshot of it, put back after a change, quietly.
    let fields = hosted.fields();
    let saved = fields.snapshot(&game).unwrap();
    assert_eq!(saved.module, "Game");
    fields.set(&game, "money", &Value::Int(1)).unwrap();
    fields
        .load_state(
            &game,
            &Value::Option {
                state: "Phase".into(),
                option: "Over".into(),
            },
        )
        .unwrap();
    fields.restore(&game, &saved).unwrap();
    assert_eq!(fields.get(&game, "money").unwrap(), Value::Int(250));
    assert_eq!(fields.state(&game).unwrap(), saved.state);
    assert_eq!(
        take(&printed),
        "",
        "putting it back quietly runs no `exit` or `enter`"
    );
    // The names of every single module, for an editor's list.
    assert_eq!(fields.singles().unwrap(), ["Game", "World"]);
}

/// Every refusal, word for word: a name that isn't a single module's (with those there are),
/// a template's name, a program with none, and a single module that was destroyed.
#[test]
fn reaching_a_single_module_and_its_refusals() {
    let (hosted, _) = started(GAME);
    let fields = hosted.fields();
    assert_eq!(
        fields.single("Gaem").unwrap_err(),
        refused("There's no single module called `Gaem`. Single modules: `Game` and `World`.")
    );
    assert_eq!(
        fields.single("Goblin").unwrap_err(),
        refused(
            "`Goblin` isn't a single module: it's a template, made with `new` as many times as \
             the game needs, so there's no one `Goblin` to reach. Reach each copy through what \
             holds it, and its static fields by the module's name."
        )
    );
    assert_eq!(
        fields.single("game").unwrap_err(),
        refused("There's no single module called `game`. Single modules: `Game` and `World`.")
    );
    let (none, _) = started("module Goblin { int hp: 3; }\nend\n");
    assert_eq!(
        none.fields().single("Game").unwrap_err(),
        refused(
            "There's no single module called `Game`: the program has none. A single module is \
             written `single module Game { … }`."
        )
    );
    assert_eq!(none.fields().singles().unwrap(), Vec::<String>::new());
    let (gone, _) = started("single module Game { int money: 5; }\ndestroy Game;\nend\n");
    assert_eq!(
        gone.fields().single("Game").unwrap_err(),
        refused("`Game` was destroyed, so its fields can't be read or changed.")
    );
}

/// Before `start()`, nothing is made yet, and asking says when it will be. While the single
/// modules are being made, one not made yet says so too (a host's method called from the
/// first one's `init`).
#[test]
fn a_single_module_before_it_is_made() {
    let (hosted, _) = made(&built(GAME, &editing(false)));
    assert_eq!(
        hosted.fields().single("Game").unwrap_err(),
        refused(
            "`Game` can't be reached yet: single modules are made as the program starts \
             (`start()`), before its first line runs. Ask for it after `start()`."
        )
    );
    // `Early` is made first; in its `init`, `Late` isn't made yet.
    const LIB: &str = "export module Probe { method string ask() { return \"\"; } }\nend\n";
    const CODE: &str = "\
import Probe from \"game\";
single module Early {
    init {
        Probe p: new Probe;
        print(p.ask());
    }
}
single module Late {
    int n: 1;
}
end
";
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIB.to_string());
    let host = Host {
        library: "game".to_string(),
        fields: Vec::new(),
    };
    let built =
        translate_hosted_for_editor("main.cas", "main", CODE, &mut files, &host, &editing(false));
    let (mut hosted, printed) = made(&built);
    let ask: Function = hosted
        .lua()
        .load(
            "local V = ... V.hosted = { Probe = { ask = function() \
             local ok, why = pcall(V.single, 'Late') \
             local early = pcall(V.single, 'Early') \
             return why .. ' / Early made: ' .. tostring(early) end } }",
        )
        .into_function()
        .unwrap();
    ask.call::<()>(hosted.helpers().clone()).unwrap();
    hosted.start().unwrap();
    assert_eq!(
        take(&printed),
        "`Late` isn't made yet: single modules are made as the program starts (`start()`), one \
         after another before its first line runs, and `Late` comes later. Ask for it after \
         `start()`. / Early made: false\n"
    );
    assert_eq!(
        hosted
            .fields()
            .get(&hosted.fields().single("Late").unwrap(), "n"),
        Ok(Value::Int(1))
    );
}

/// A host in Luau: `V.single(name)` gives the module, for `V.field_get` and the rest, with
/// the same refusals; `V.single_names()` lists them.
#[test]
fn a_host_in_luau_reaches_a_single_module() {
    let (hosted, printed) = started(GAME);
    take(&printed);
    let run: Function = hosted
        .lua()
        .load(
            "local V = ... return function() \
             local game = V.single('Game') \
             V.field_set(game, 'money', 12) \
             local names = V.single_names() \
             local ok, why = pcall(V.single, 'Goblin') \
             local ok2, why2 = pcall(V.single, 3) \
             return V.field_get(game, 'money'), table.concat(names, ','), why, why2 end",
        )
        .call(hosted.helpers().clone())
        .unwrap();
    let (money, names, why, why2): (i64, String, String, String) = run.call(()).unwrap();
    assert_eq!(money, 12);
    assert_eq!(names, "Game,World");
    assert!(why.starts_with("`Goblin` isn't a single module"), "{why}");
    assert_eq!(
        why2,
        "A single module is reached by its name, as text, like \"Game\", and this was given a \
         number."
    );
    assert_eq!(
        hosted
            .fields()
            .get(&hosted.fields().single("Game").unwrap(), "money"),
        Ok(Value::Int(12))
    );
}

/// The same in a program translated plainly (its single modules held in Luau's locals), in a
/// host's library, and in a program of several files.
#[test]
fn single_modules_in_every_kind_of_program() {
    const LIB: &str = "export single module World { int day: 1; }\nend\n";
    const CODE: &str = "\
import World from \"game\";
import Shop from \"shop\";
single module Game { int money: 5; }
print(World.day, Shop.stock, Game.money);
end
";
    const SHOP: &str = "export single module Shop { int stock: 9; }\nend\n";
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIB.to_string());
    files.files.insert("shop".to_string(), SHOP.to_string());
    let host = Host {
        library: "game".to_string(),
        fields: Vec::new(),
    };
    for for_editor in [false, true] {
        let built = if for_editor {
            translate_hosted_for_editor(
                "main.cas",
                "main",
                CODE,
                &mut files,
                &host,
                &editing(false),
            )
        } else {
            translate_hosted("main.cas", "main", CODE, &mut files, false, &host)
        };
        let (mut hosted, printed) = made(&built);
        hosted.start().unwrap();
        assert_eq!(take(&printed), "1 9 5\n");
        let fields = hosted.fields();
        for (name, field, value) in [
            ("World", "day", 1),
            ("Shop", "stock", 9),
            ("Game", "money", 5),
        ] {
            let single = fields.single(name).unwrap();
            assert_eq!(fields.get(&single, field), Ok(Value::Int(value)), "{name}");
        }
        assert_eq!(fields.singles().unwrap(), ["Game", "Shop", "World"]);
    }
    // A single module of one file only (not exported) is reached by its name as written.
    const ALONE: &str = "single module Game { int money: 5; }\nend\n";
    let mut files = InMemory::default();
    let built = translate_hosted(
        "main.cas",
        "main",
        ALONE,
        &mut files,
        false,
        &Host::default(),
    );
    let (mut hosted, _) = made(&built);
    hosted.start().unwrap();
    let game = hosted.fields().single("Game").unwrap();
    assert_eq!(hosted.fields().get(&game, "money"), Ok(Value::Int(5)));
}

/// Through a reload, a single module is the same one, keeping its values, and a single module
/// the new code adds can be reached at once.
#[test]
fn a_single_module_through_a_reload() {
    let (mut hosted, printed) = made(&built(GAME, &editing(false)));
    hosted.start().unwrap();
    take(&printed);
    let before = hosted.fields().single("Game").unwrap();
    hosted
        .fields()
        .set(&before, "money", &Value::Int(40))
        .unwrap();
    let changed = GAME.replace(
        "module Goblin {",
        "single module Bank {\n    int gold: 7;\n}\n\nmodule Goblin {",
    );
    let built = built(&changed, &hosted.reload_editing());
    let Reload::In { .. } = hosted.reload(&built).unwrap() else {
        panic!("no mistakes")
    };
    let fields = hosted.fields();
    let after = fields.single("Game").unwrap();
    assert_eq!(after, before);
    assert_eq!(fields.get(&after, "money"), Ok(Value::Int(40)));
    let bank = fields.single("Bank").unwrap();
    assert_eq!(fields.get(&bank, "gold"), Ok(Value::Int(7)));
}
