//! Saves' names checked while running whatever store an engine gives (0.48). `cas run` and
//! `Hosted` give a store with `name_problem`, Cas's own check in Rust; an engine running the
//! runtime itself may give a store without it, and `saves.luau` then checks names itself, with
//! the same words for every name of plain ASCII, and the names Windows keeps refused too.

use cas::checker::{bad_name_message, good_save_name};
use cas::mlua::{Lua, Table, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Asks `Save.has` about each name with Cas's runtime given a store of the engine's own, with
/// no `name_problem`, and gives for each name `None` if it's taken, or why not. The names come
/// to the program as the save `names`, so any text at all can be tried. Also gives the names
/// the store itself was asked about.
fn ask_engine_store(names: &[String]) -> (Vec<Option<String>>, Vec<String>) {
    let program = cas::translate(
        r#"
Array(string) names: Save.read("names");
loop (string name in names) {
    try {
        bool there: Save.has(name);
        print("@@ok");
    } error (string message) {
        print("@@no {message}");
    }
}
end
"#,
    )
    .expect("the program has no mistakes");
    let lua = Lua::new();
    let printed = Rc::new(RefCell::new(String::new()));
    let asked = Rc::new(RefCell::new(Vec::new()));
    let write = {
        let printed = Rc::clone(&printed);
        lua.create_function(move |_, text: String| {
            printed.borrow_mut().push_str(&text);
            Ok(())
        })
        .unwrap()
    };
    let mut items = Vec::new();
    for name in names {
        items.push(json_text(name));
    }
    let saved: HashMap<String, String> = HashMap::from([(
        "names".to_string(),
        format!("{{\"cas\": 1, \"value\": [{}]}}", items.join(", ")),
    )]);
    let store = lua.create_table().unwrap();
    store
        .set(
            "read",
            lua.create_function(move |_, name: String| Ok(saved.get(&name).cloned()))
                .unwrap(),
        )
        .unwrap();
    {
        let asked = Rc::clone(&asked);
        store
            .set(
                "has",
                lua.create_function(move |_, name: cas::mlua::LuaString| {
                    asked
                        .borrow_mut()
                        .push(String::from_utf8_lossy(&name.as_bytes()).into_owned());
                    Ok(false)
                })
                .unwrap(),
            )
            .unwrap();
    }
    let helpers: Table = lua
        .load(cas::luau::RUNTIME)
        .call((write, store, Value::Nil))
        .expect("the runtime loads");
    lua.load(&program)
        .call::<()>(helpers)
        .expect("the program runs");
    let printed = printed.borrow().clone();
    let answers: Vec<Option<String>> = printed
        .split("@@")
        .skip(1)
        .map(|answer| {
            let answer = answer.strip_suffix('\n').unwrap_or(answer);
            match answer.strip_prefix("no ") {
                Some(why) => Some(why.to_string()),
                None => {
                    assert_eq!(answer, "ok");
                    None
                }
            }
        })
        .collect();
    assert_eq!(answers.len(), names.len(), "{printed}");
    let asked = asked.borrow().clone();
    (answers, asked)
}

/// Text as JSON writes it, every letter outside plain ASCII as `\u` (JSON's way), so a name's
/// letters reach the program exactly.
fn json_text(s: &str) -> String {
    let mut out = String::from("\"");
    for unit in s.encode_utf16() {
        match unit {
            0x22 => out.push_str("\\\""),
            0x5c => out.push_str("\\\\"),
            0x20..=0x7e => out.push(char::from(unit as u8)),
            _ => out.push_str(&format!("\\u{unit:04x}")),
        }
    }
    out.push('"');
    out
}

/// Checks each answer against Cas's own check: for a name of plain ASCII, the very same answer
/// and words; for any other, never refusing what Cas takes, and the same words when it refuses
/// (but for the name it suggests).
fn same_as_rust(names: &[String]) {
    let (answers, asked) = ask_engine_store(names);
    let mut taken = 0;
    for (name, answer) in names.iter().zip(&answers) {
        let rust = (!good_save_name(name)).then(|| bad_name_message(name));
        if name.is_ascii() {
            assert_eq!(answer, &rust, "{name:?}");
        } else if let Some(why) = answer {
            // The way out it shows can differ: only Rust knows which letters from 128 up are
            // signs, to put `_` in their place.
            let before_try = |s: &str| s.split(" Try \"").next().unwrap_or("").to_string();
            let rust = rust.expect("Rust's check refuses it too");
            assert_eq!(before_try(why), before_try(&rust), "{name:?}");
        } else {
            assert!(
                rust.is_none() || !name.chars().all(|c| c.is_ascii() || c.is_alphanumeric()),
                "{name:?} was let through, though only Rust's check could refuse a letter it \
                 lets through: {rust:?}"
            );
        }
        if answer.is_none() {
            taken += 1;
        }
    }
    // Only names that pass reach the engine's store.
    assert_eq!(asked.iter().filter(|n| *n != "names").count(), taken);
}

#[test]
fn an_engines_own_store_gets_names_checked() {
    let names: Vec<String> = [
        "slot1",
        "Day 3",
        "a-b_c",
        "",
        "   ",
        "\t",
        "a/b",
        "../up",
        "a\\b",
        "a.json",
        "C:",
        "a\u{0}b",
        "line\nbreak",
        "my save!",
        &"x".repeat(64),
        &"x".repeat(65),
        "Åses gård",
        "農場 1",
        &"å".repeat(64),
        &"å".repeat(65),
        "con",
        "CON",
        "Nul ",
        "aux",
        "prn   ",
        "com0",
        "COM9",
        "lpt1",
        "com¹",
        "LPT²",
        "lpt³ ",
        "console",
        "com10",
        "lpt",
        " con",
        "lpt⁴",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    same_as_rust(&names);
    let (answers, _) = ask_engine_store(&names);
    let refused = |name: &str| answers[names.iter().position(|n| n == name).unwrap()].clone();
    assert_eq!(
        refused("").as_deref(),
        Some("A save needs a name, so it can be found again: give it one, like \"slot1\".")
    );
    assert!(refused("a/b").unwrap().contains("Try \"a_b\""));
    assert!(refused("../up").unwrap().contains("Try \"___up\""));
    assert!(refused(&"å".repeat(65))
        .unwrap()
        .contains("at most 64 letters"));
    assert!(refused("com¹")
        .unwrap()
        .contains("Windows keeps for itself"));
    for fine in ["Åses gård", "console", "com10", "lpt", "lpt⁴"] {
        assert_eq!(refused(fine), None, "{fine}");
    }
}

#[test]
fn random_names_are_checked_as_cas_checks_them() {
    // Made from a fixed seed, so a failure repeats.
    let mut seed: u64 = 0x5eed_0048;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let pieces = [
        "a", "Z", "0", "9", " ", "_", "-", "/", "\\", ".", ":", "\t", "\u{7f}", "\"", "é", "ß",
        "農", "¹", "²", "³", "⁴", "!", "?", "*", "con", "nul", "com", "lpt", "AUX", "Prn",
        "\u{a0}", "\u{3000}", "🙂", "\u{301}",
    ];
    let mut names = Vec::new();
    for _ in 0..3000 {
        let mut name = String::new();
        let length = next() % 8;
        for _ in 0..length {
            name.push_str(pieces[(next() % pieces.len() as u64) as usize]);
        }
        if next() % 20 == 0 {
            name.push_str(&"x".repeat(60));
        }
        names.push(name);
    }
    same_as_rust(&names);
}
