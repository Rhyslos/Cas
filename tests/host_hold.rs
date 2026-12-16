//! Holding a module still, added in 0.34 (docs/host-api.md, "Holding a module still"):
//! `Hosted::hold` stops a module's time: its `update`, tweens, timers, waiting code and
//! `wait { … }` stand still until it's let go, then carry on as if no time had passed for it,
//! while other modules go on, and it still hears events and runs its methods.

use std::cell::RefCell;
use std::rc::Rc;

use veer::host::{Hosted, Module, Options};
use veer::luau::Editing;
use veer::mlua::{Function, Lua};
use veer::project::{translate_hosted_for_editor, Built, Host, InMemory};
use veer::run::Stop;

const LIBRARY: &str = "\
export module Entity {
    string name: \"\";
}
end
";

const GAME: &str = "\
event Rang();

module Walker {
    float walked: 0;
    float glow: 0;
    int ticks: 0;
    link Rang: heard;
    init {
        tween glow: 1 over 1;
        after 0.5 {
            print(\"after half a second, walked {walked}\");
        }
        every 1 {
            print(\"a second, walked {walked}\");
        }
        waitForIt();
    }
    async method waitForIt() {
        wait { is walked >= 1.5? } or after 10;
        print(\"walked far enough\");
    }
    async method later() {
        wait 0.5;
        print(\"waited half a second, walked {walked}\");
    }
    method heard() {
        print(\"heard, walked {walked}\");
        later();
    }
    update {
        ticks +: 1;
        walked +: delta;
    }
}

module Clock {
    float time: 0;
    update {
        time +: delta;
    }
}
end
";

struct Game {
    hosted: Hosted,
    printed: Rc<RefCell<String>>,
}

impl Game {
    fn make(&self, module: &str) -> Module {
        let fields = self.hosted.lua().create_table().unwrap();
        self.hosted.attach(module, fields).unwrap()
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.hosted.frame(0.25).unwrap();
        }
    }

    fn take_printed(&self) -> String {
        std::mem::take(&mut self.printed.borrow_mut())
    }
}

fn number(module: &Module, field: &str) -> f64 {
    module.table().get(format!("v_{field}")).unwrap()
}

fn host() -> Host {
    Host {
        library: "game".to_string(),
        fields: vec![("entity".to_string(), "Entity".to_string())],
    }
}

fn start() -> Game {
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), LIBRARY.to_string());
    let built: Built = translate_hosted_for_editor(
        "main.vr",
        "main",
        GAME,
        &mut files,
        &host(),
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
    hosted.start().unwrap();
    Game { hosted, printed }
}

/// A held module stands still, every part of its time, while another goes on; let go, it
/// carries on from exactly where it stopped.
#[test]
fn a_held_module_stands_still_and_carries_on_where_it_stopped() {
    let mut game = start();
    let walker = game.make("Walker");
    let clock = game.make("Clock");
    // A quarter second: nothing due yet.
    game.frames(1);
    assert_eq!(number(&walker, "walked"), 0.25);
    game.hosted.hold(walker.table(), true).unwrap();
    assert!(game.hosted.is_held(walker.table()));
    // Four seconds held: no update, no timer, no tween, no question asked.
    game.frames(16);
    assert_eq!(number(&walker, "walked"), 0.25);
    assert_eq!(number(&walker, "ticks"), 1.0);
    assert_eq!(number(&walker, "glow"), 0.25);
    assert_eq!(game.take_printed(), "");
    // The other module went on.
    assert_eq!(number(&clock, "time"), 4.25);
    // Let go: half a second in, as if no time had passed.
    game.hosted.hold(walker.table(), false).unwrap();
    assert!(!game.hosted.is_held(walker.table()));
    game.frames(1);
    assert_eq!(number(&walker, "walked"), 0.5);
    assert_eq!(number(&walker, "glow"), 0.5);
    assert_eq!(game.take_printed(), "after half a second, walked 0.5\n");
    game.frames(2);
    assert_eq!(game.take_printed(), "a second, walked 1.0\n");
    game.frames(2);
    assert_eq!(game.take_printed(), "walked far enough\n");
}

/// While held, it still hears events and runs its methods, and waiting code its methods start
/// stands still with it.
#[test]
fn a_held_module_still_hears_events_and_its_methods_still_run() {
    let mut game = start();
    let walker = game.make("Walker");
    game.hosted.hold(walker.table(), true).unwrap();
    // A game-wide event, sent between frames as a host would.
    let ring: Function = game
        .hosted
        .lua()
        .load("local V = ... return function() V.begin(function() V.send(nil, 'Rang') end) end")
        .call(game.hosted.helpers())
        .unwrap();
    ring.call::<()>(()).unwrap();
    assert_eq!(game.take_printed(), "heard, walked 0.0\n");
    // The waiting code the method started stands still with it.
    game.frames(8);
    assert_eq!(game.take_printed(), "");
    game.hosted.hold(walker.table(), false).unwrap();
    game.frames(2);
    assert_eq!(
        game.take_printed(),
        "after half a second, walked 0.5\nwaited half a second, walked 0.5\n"
    );
}

/// Holding twice, or letting go of one not held, changes nothing; anything but a module is
/// refused in plain words.
#[test]
fn holding_twice_changes_nothing_and_only_modules_are_held() {
    let mut game = start();
    let walker = game.make("Walker");
    game.hosted.hold(walker.table(), false).unwrap();
    game.hosted.hold(walker.table(), true).unwrap();
    game.frames(4);
    game.hosted.hold(walker.table(), true).unwrap();
    game.frames(4);
    game.hosted.hold(walker.table(), false).unwrap();
    game.frames(2);
    assert_eq!(game.take_printed(), "after half a second, walked 0.5\n");
    let plain = game.hosted.lua().create_table().unwrap();
    match game.hosted.hold(&plain, true) {
        Err(Stop::Problem { message, .. }) => {
            assert!(
                message.contains("holds one of the program's modules"),
                "{message}"
            );
        }
        other => panic!("not refused: {other:?}"),
    }
}
