//! Links made by the host, added in 0.20.4 (docs/host-api.md, "Linking from the host"):
//! `Hosted::link` links one thing's event to another's method, as `link` written in the
//! receiver's code does, after checking everything, each refusal word for word; `Hosted::unlink`
//! cuts it; it goes when either end is destroyed; and through a reload it's kept while its event
//! and method still fit, or cut with the reason in the reload's report.

use std::cell::RefCell;
use std::rc::Rc;

use cas::host::{Hosted, LinkId, Module, Options, Reload, Value};
use cas::luau::Editing;
use cas::mlua::{Function, Lua, Table};
use cas::project::{translate_hosted_for_editor, Built, Host, InMemory};
use cas::run::Stop;

/// The host's library: an entity whose events the host sends.
const LIBRARY: &str = "\
export module Entity {
    event Entered(Entity who);
    
        string name: \"\";
    
}
end
";

const GAME: &str = "\
import Entity from \"game\";

module Door {
    event Opened(string by);
    event Slammed();
    link Slammed: echo;
    method open() {
        print(\"the door opens\");
    }
    method echo() {
        print(\"echo\");
    }
    method shut() {
        send Opened(\"the wind\");
    }
}

module Bell {
    method ring(string by) {
        print(\"ring for {by}\");
    }
    method welcome(Entity who) {
        print(\"welcome, {who.name}\");
    }
    async method slowly(string by) {
        wait 1;
        print(\"slowly, for {by}\");
    }
}
end
";

/// The host's side: entities are stand-ins, named by the host.
const HOST_LUAU: &str = r#"
local V = ...
local names = setmetatable({}, { __mode = "k" })
V.hosted = { Entity = { fields = { name = {
    get = function(self) return names[self] end,
    set = function(self, v) names[self] = v end,
} } } }
return function(name) local e = V.stand_in("Entity"); names[e] = name; return e end
"#;

struct Game {
    hosted: Hosted,
    printed: Rc<RefCell<String>>,
    entity: Function,
}

impl Game {
    fn make(&self, module: &str) -> Module {
        let fields = self.hosted.lua().create_table().unwrap();
        self.hosted.attach(module, fields).unwrap()
    }

    fn entity(&self, name: &str) -> Table {
        self.entity.call(name).unwrap()
    }

    fn take_printed(&self) -> String {
        std::mem::take(&mut self.printed.borrow_mut())
    }

    fn refused(&self, sender: &Table, event: &str, receiver: &Table, method: &str) -> String {
        message(
            self.hosted
                .link(sender, event, receiver, method)
                .expect_err("refused"),
        )
    }

    fn destroy(&self, thing: &Table) {
        let destroy: Function = self.hosted.helpers().get("destroy").unwrap();
        destroy.call::<()>(thing).unwrap();
    }
}

fn host() -> Host {
    Host {
        library: "game".to_string(),
        fields: vec![("entity".to_string(), "Entity".to_string())],
    }
}

fn build(game: &str, editing: &Editing) -> Built {
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIBRARY.to_string());
    translate_hosted_for_editor("main.cas", "main", game, &mut files, &host(), editing)
}

fn start() -> Game {
    let built = build(
        GAME,
        &Editing {
            debug: None,
            reload: false,
        },
    );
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
    let mut hosted = Hosted::new(Lua::new(), program, &built.names, options).unwrap();
    let entity: Function = hosted.lua().load(HOST_LUAU).call(hosted.helpers()).unwrap();
    hosted.start().unwrap();
    Game {
        hosted,
        printed,
        entity,
    }
}

fn message(stop: Stop) -> String {
    match stop {
        Stop::Problem { message, .. } => message,
        Stop::Mistakes(m) => panic!("mistakes: {}", m.len()),
    }
}

fn text(s: &str) -> Value {
    Value::Text(s.to_string())
}

/// A host's link works as one written in the receiver's code: heard each time the event is
/// sent (by the host or by Cas's own `send`), until it's unlinked.
#[test]
fn a_hosts_link_is_heard_until_its_unlinked() {
    let mut game = start();
    let door = game.make("Door");
    let bell = game.make("Bell");
    let id = game
        .hosted
        .link(door.table(), "Opened", bell.table(), "ring")
        .unwrap();
    game.hosted
        .send(door.table(), "Opened", &[text("Ada")])
        .unwrap();
    assert_eq!(game.take_printed(), "ring for Ada\n");
    // Cas's own `send`, from the door's code.
    let shut: Function = door.table().get("v_shut").unwrap();
    shut.call::<()>(door.table()).unwrap();
    assert_eq!(game.take_printed(), "ring for the wind\n");
    assert!(game.hosted.unlink(id));
    game.hosted
        .send(door.table(), "Opened", &[text("Bo")])
        .unwrap();
    assert_eq!(game.take_printed(), "");
    assert!(!game.hosted.unlink(id), "already cut");
    assert!(game.hosted.take_problems().is_empty());
}

/// Linking the same two again links them once, as in Cas; a link the code made is the code's,
/// so the host's id for it cuts nothing.
#[test]
fn linking_what_is_linked_already_changes_nothing() {
    let game = start();
    let door = game.make("Door");
    let bell = game.make("Bell");
    let first = game
        .hosted
        .link(door.table(), "Opened", bell.table(), "ring")
        .unwrap();
    let second = game
        .hosted
        .link(door.table(), "Opened", bell.table(), "ring")
        .unwrap();
    assert_ne!(first, second);
    game.hosted
        .send(door.table(), "Opened", &[text("Ada")])
        .unwrap();
    assert_eq!(game.take_printed(), "ring for Ada\n");
    // The door's own `link Slammed: echo;`.
    let code = game
        .hosted
        .link(door.table(), "Slammed", door.table(), "echo")
        .unwrap();
    assert!(
        !game.hosted.unlink(code),
        "the code's link isn't the host's to cut"
    );
    game.hosted.send(door.table(), "Slammed", &[]).unwrap();
    assert_eq!(game.take_printed(), "echo\n");
    assert!(game.hosted.unlink(first));
    assert!(!game.hosted.unlink(second), "the same link, already cut");
}

/// A stand-in can be either end, and what an event carries; an `async` method runs alongside.
#[test]
fn stand_ins_and_async_methods() {
    let mut game = start();
    let zone = game.entity("the cave");
    let ada = game.entity("Ada");
    let bell = game.make("Bell");
    game.hosted
        .link(&zone, "Entered", bell.table(), "welcome")
        .unwrap();
    game.hosted
        .send(&zone, "Entered", &[Value::Module(Module(ada.clone()))])
        .unwrap();
    assert_eq!(game.take_printed(), "welcome, Ada\n");
    let door = game.make("Door");
    game.hosted
        .link(door.table(), "Opened", bell.table(), "slowly")
        .unwrap();
    game.hosted
        .send(door.table(), "Opened", &[text("Bo")])
        .unwrap();
    assert_eq!(game.take_printed(), "");
    game.hosted.frame(1.0).unwrap();
    assert_eq!(game.take_printed(), "slowly, for Bo\n");
}

/// Everything is checked first, and nothing is linked when anything's wrong.
#[test]
fn a_link_that_cant_be_is_refused_plainly() {
    let game = start();
    let door = game.make("Door");
    let bell = game.make("Bell");
    let zone = game.entity("the cave");
    assert_eq!(
        game.refused(door.table(), "Opend", bell.table(), "ring"),
        "`Door` has no event called `Opend`. Its events are `Opened` and `Slammed`."
    );
    assert_eq!(
        game.refused(bell.table(), "Rang", door.table(), "open"),
        "`Bell` has no events, so it has none called `Rang`. A module's events are written in \
         it, like `event Landed();`."
    );
    assert_eq!(
        game.refused(door.table(), "Opened", bell.table(), "rnig"),
        "`Bell` has no method called `rnig`. Its methods are `ring`, `welcome` and `slowly`."
    );
    assert_eq!(
        game.refused(&zone, "Entered", door.table(), "open"),
        "`Door.open` takes nothing, but `Entered` carries an `Entity`: write `method \
         open(Entity who)`."
    );
    assert_eq!(
        game.refused(door.table(), "Opened", bell.table(), "welcome"),
        "`Bell.welcome` takes an `Entity`, but `Opened` carries a `string`: write `method \
         welcome(string by)`."
    );
    assert_eq!(
        game.refused(door.table(), "Slammed", bell.table(), "ring"),
        "`Bell.ring` takes a `string`, but `Slammed` carries nothing: write `method ring()`."
    );
    let plain = game.hosted.lua().create_table().unwrap();
    assert_eq!(
        game.refused(&plain, "Opened", bell.table(), "ring"),
        "A link joins two of the game's things, and the one sending the event was a table: \
         give it a module Cas made, or a host's stand-in for a module of its library."
    );
    game.destroy(bell.table());
    assert_eq!(
        game.refused(door.table(), "Opened", bell.table(), "ring"),
        "A link joins two of the game's things, and the one hearing it is gone. Ask whether \
         it's still there first."
    );
    game.hosted
        .send(door.table(), "Opened", &[text("Ada")])
        .unwrap();
    assert_eq!(game.take_printed(), "", "nothing was linked");
}

/// When either end is destroyed, the link goes, as written links do.
#[test]
fn a_link_goes_when_either_end_is_destroyed() {
    let game = start();
    let door = game.make("Door");
    let bell = game.make("Bell");
    let other = game.make("Bell");
    let to_bell = game
        .hosted
        .link(door.table(), "Opened", bell.table(), "ring")
        .unwrap();
    let to_other = game
        .hosted
        .link(door.table(), "Opened", other.table(), "ring")
        .unwrap();
    game.destroy(bell.table());
    game.hosted
        .send(door.table(), "Opened", &[text("Ada")])
        .unwrap();
    assert_eq!(game.take_printed(), "ring for Ada\n");
    assert!(!game.hosted.unlink(to_bell));
    game.destroy(door.table());
    assert!(!game.hosted.unlink(to_other));
}

/// Through a reload, a host's link is kept while its event and method still fit; otherwise
/// it's cut, and the report says which and why, in `Hosted::link`'s words.
#[test]
fn a_reload_keeps_the_links_that_still_fit_and_says_why_it_cut_the_others() {
    let mut game = start();
    let door = game.make("Door");
    let bell = game.make("Bell");
    let ring = game
        .hosted
        .link(door.table(), "Opened", bell.table(), "ring")
        .unwrap();
    let slowly = game
        .hosted
        .link(door.table(), "Opened", bell.table(), "slowly")
        .unwrap();
    let open = game
        .hosted
        .link(door.table(), "Slammed", door.table(), "open")
        .unwrap();
    // `ring` now takes a number, `slowly` waits no more, and `Slammed` is taken out.
    let changed = GAME
        .replace(
            "method ring(string by) {\n        print(\"ring for {by}\");",
            "method ring(int times) {\n        print(\"ring {times} times\");",
        )
        .replace(
            "async method slowly(string by) {\n        wait 1;",
            "method slowly(string by) {",
        )
        .replace("    event Slammed();\n    link Slammed: echo;\n", "");
    let built = build(&changed, &game.hosted.reload_editing());
    let Reload::In { report, .. } = game.hosted.reload(&built).unwrap() else {
        panic!("the new code has no mistakes");
    };
    let cut: Vec<(LinkId, String)> = report
        .links
        .iter()
        .map(|l| (l.id, l.message.clone()))
        .collect();
    assert_eq!(
        cut,
        vec![
            (
                ring,
                "`Bell.ring` takes an `int`, but `Opened` carries a `string`: write `method \
                 ring(string by)`."
                    .to_string()
            ),
            (
                open,
                "`Door` has no event called `Slammed`. Its events are `Opened`.".to_string()
            ),
        ]
    );
    assert!(
        report.summary().contains("2 of the host's links cut"),
        "{}",
        report.summary()
    );
    // The link kept runs the new code, no longer alongside.
    game.hosted
        .send(door.table(), "Opened", &[text("Ada")])
        .unwrap();
    assert_eq!(game.take_printed(), "slowly, for Ada\n");
    assert!(!game.hosted.unlink(ring), "cut by the reload");
    assert!(game.hosted.unlink(slowly));
    assert!(game.hosted.take_problems().is_empty());
}
