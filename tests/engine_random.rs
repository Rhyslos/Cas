//! An engine may give the runtime its own random numbers, so a game plays the same every run.
//! Every random number a program asks for must then come from the engine's, and the runtime
//! must never reach for Luau's own, or the computer's clock.

use cas::mlua::{Lua, Table, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Runs `source` the way an engine would: Luau without the clock or its own random numbers,
/// and the engine's random numbers given as `chance`. Gives what it printed and the seeds it
/// was given.
fn run_in_engine(source: &str, start: u64) -> (String, Vec<f64>) {
    let program = cas::translate(source).expect("the program has no mistakes");
    let lua = Lua::new();
    let globals = lua.globals();
    globals.set("os", Value::Nil).unwrap();
    let math: Table = globals.get("math").unwrap();
    math.set("random", Value::Nil).unwrap();
    math.set("randomseed", Value::Nil).unwrap();

    let printed = Rc::new(RefCell::new(String::new()));
    let seeds = Rc::new(RefCell::new(Vec::new()));
    let state = Rc::new(Cell::new(start));
    let write = {
        let printed = Rc::clone(&printed);
        lua.create_function(move |_, text: String| {
            printed.borrow_mut().push_str(&text);
            Ok(())
        })
        .unwrap()
    };
    let chance = lua.create_table().unwrap();
    {
        let state = Rc::clone(&state);
        chance
            .set(
                "float",
                lua.create_function(move |_, ()| {
                    let mut n = state.get();
                    n ^= n << 13;
                    n ^= n >> 7;
                    n ^= n << 17;
                    state.set(n);
                    Ok((n >> 11) as f64 / (1u64 << 53) as f64)
                })
                .unwrap(),
            )
            .unwrap();
    }
    {
        let seeds = Rc::clone(&seeds);
        chance
            .set(
                "seed",
                lua.create_function(move |_, n: f64| {
                    seeds.borrow_mut().push(n);
                    Ok(())
                })
                .unwrap(),
            )
            .unwrap();
    }
    let store = lua.create_table().unwrap();
    let helpers: Table = lua
        .load(cas::luau::RUNTIME)
        .call((write, store, Value::Nil, chance))
        .expect("the runtime loads without the clock or Luau's random numbers");
    lua.load(&program)
        .call::<()>(helpers)
        .expect("the program runs");
    let printed = printed.borrow().clone();
    let seeds = seeds.borrow().clone();
    (printed, seeds)
}

const PROGRAM: &str = r#"
Array(int) loot: [1, 2, 3, 4, 5, 6, 7, 8];
print(Random.int(1, 1000));
print(Random.pick(loot));
print(Random.chance(0.5));
print(loot.shuffle());
Random.seed(42);
end
"#;

#[test]
fn every_random_number_comes_from_the_engine() {
    let (first, seeds) = run_in_engine(PROGRAM, 7);
    let (again, _) = run_in_engine(PROGRAM, 7);
    let (other, _) = run_in_engine(PROGRAM, 99);
    assert_eq!(first, again, "the same engine numbers give the same game");
    assert_ne!(
        first, other,
        "the numbers come from the engine, not elsewhere"
    );
    assert_eq!(seeds, vec![42.0], "Random.seed reaches the engine");
}

/// A game's own generators (`Random dice: 42;`, 0.26) are Cas's own: they never ask the
/// engine for a number, so they give the same numbers whatever the engine's are, and the
/// engine's own numbers go on as if they weren't there.
#[test]
fn a_games_own_generators_never_ask_the_engine() {
    const OWN: &str = r#"
Random dice: 42;
Array(int) loot: [1, 2, 3, 4, 5, 6, 7, 8];
print(dice.int(1, 1000), dice.float(), dice.range(1, 2), dice.chance(0.5));
print(dice.pick(loot), dice.weighted([1, 2, 3]), loot.shuffle(dice));
print(dice.direction().length() > 0.99, dice.insideCircle().length() <= 1);
end
"#;
    let (first, seeds) = run_in_engine(OWN, 7);
    let (other, _) = run_in_engine(OWN, 99);
    assert_eq!(
        first, other,
        "a game's own numbers don't come from the engine"
    );
    assert!(
        seeds.is_empty(),
        "a game's own seed never reaches the engine"
    );
    // The engine's numbers are drawn exactly as they would be without the generator.
    let shared = "Random dice: 1;\nprint(dice.int(1, 6));\nprint(Random.int(1, 1000000));\nend\n";
    let alone = "print(Random.int(1, 1000000));\nend\n";
    let (with_own, _) = run_in_engine(shared, 5);
    let (without, _) = run_in_engine(alone, 5);
    assert_eq!(with_own.lines().nth(1), without.lines().next());
}
