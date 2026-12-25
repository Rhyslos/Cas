//! A program compiled ahead and run by a host with no source and no translating
//! (docs/host-api.md, "Running a program with no source").

use cas::host::{Compiled, Hosted, Options, Value};
use cas::luau::Editing;
use cas::mlua::Lua;
use cas::project::{translate_hosted, translate_hosted_for_editor, Built, Host, InMemory};
use cas::run::Stop;
use std::cell::RefCell;
use std::rc::Rc;

/// The first file, using another and a data block, with code that runs often.
const MAIN: &str = r#"import Purse from "code/purse";

module Walker {
    float speed: 2;
    float gone: 0;
    update {
        gone +: speed * delta;
    }
    method fall() {
        Array(int) none: [];
        print(none.first());
        print(none[Purse.zero() + 7]);
    }
}

Walker w: new Walker;
Purse.add(3);
after 0.2 {
    print("{w.gone:0.0} {Purse.coins}");
    w.fall();
}
end
"#;

const PURSE: &str = r#"export single module Purse {
    int coins: 0;
    method add(int more) { coins +: more; }
    method int zero() { return 0; }
}
end
"#;

fn built() -> Built {
    let mut files = InMemory::default();
    files.files.insert("code/purse".into(), PURSE.into());
    let host = Host::default();
    let built = translate_hosted("main.cas", "main", MAIN, &mut files, false, &host);
    if let Err(mistakes) = &built.result {
        let said: Vec<&str> = mistakes.iter().map(|m| m.message.as_str()).collect();
        panic!("{said:?}");
    }
    built
}

/// Runs what `make` gives for half a second: what it printed, and its problems.
fn run(make: impl FnOnce(Lua, Options) -> Result<Hosted, Stop>) -> (String, Vec<Stop>) {
    let printed = Rc::new(RefCell::new(String::new()));
    let out = printed.clone();
    let options = Options {
        print: Box::new(move |text| out.borrow_mut().push_str(text)),
        ..Options::default()
    };
    let mut game = make(Lua::new(), options).unwrap_or_else(|_| panic!("it loads"));
    game.start().unwrap_or_else(|_| panic!("it starts"));
    for _ in 0..30 {
        game.frame(1.0 / 60.0).unwrap_or_else(|_| panic!("it runs"));
    }
    let problems = game.take_problems();
    let printed = printed.borrow().clone();
    (printed, problems)
}

fn compiled(lines: bool) -> Compiled {
    let built = built();
    let program = built.result.unwrap_or_else(|_| panic!("no mistakes"));
    Compiled::new(&program, &built.names, lines).unwrap_or_else(|_| panic!("it compiles"))
}

#[test]
fn a_compiled_program_runs_as_its_source_does() {
    let (plain, problems) = run(|lua, options| {
        let built = built();
        let program = built.result.unwrap_or_else(|_| panic!("no mistakes"));
        Hosted::new(lua, &program, &built.names, options)
    });
    assert!(plain.starts_with("0.4 3\n"), "{plain}");
    let bytes = compiled(true).to_bytes();
    let again = Compiled::from_bytes(&bytes).unwrap();
    assert_eq!(again.names(), ["main.cas", "code/purse.cas"]);
    let (ready, same) = run(|lua, options| Hosted::from_compiled(lua, &again, options));
    assert_eq!(ready, plain);
    assert!(
        matches!(&problems[..], [Stop::Problem { line: Some(12), .. }]),
        "{problems:?}"
    );
    assert_eq!(
        format!("{same:?}"),
        format!("{problems:?}"),
        "on the same line"
    );
}

#[test]
fn neither_the_source_nor_its_names_are_in_it() {
    let bytes = compiled(true).to_bytes();
    let has = |text: &str| bytes.windows(text.len()).any(|w| w == text.as_bytes());
    assert!(!has("float speed"), "no Cas");
    assert!(!has("local V"), "no Luau");
    assert!(
        has("speed"),
        "a field keeps its name, which a host reads it by"
    );
}

#[test]
fn without_lines_it_is_smaller_and_still_says_what_went_wrong() {
    let (small, whole) = (compiled(false), compiled(true));
    assert!(small.to_bytes().len() < whole.to_bytes().len());
    let (printed, problems) = run(|lua, options| Hosted::from_compiled(lua, &small, options));
    assert!(printed.starts_with("0.4 3\n"), "{printed}");
    let (_, with_lines) = run(|lua, options| Hosted::from_compiled(lua, &whole, options));
    assert_eq!(problems.len(), with_lines.len());
    for (small, whole) in problems.iter().zip(&with_lines) {
        let words = |stop: &Stop| match stop {
            Stop::Problem { message, .. } => message.clone(),
            other => format!("{other:?}"),
        };
        assert_eq!(words(small), words(whole));
    }
}

#[test]
fn a_host_reaches_its_fields_and_may_leave_native_code_off() {
    let options = Options {
        native: false,
        ..Options::default()
    };
    let mut game = Hosted::from_compiled(Lua::new(), &compiled(true), options)
        .unwrap_or_else(|_| panic!("it loads"));
    game.start().unwrap_or_else(|_| panic!("it starts"));
    let fields = game.fields();
    let purse = fields.single("Purse").unwrap();
    assert_eq!(fields.get(&purse, "coins").unwrap(), Value::Int(3));
}

#[test]
fn damaged_bytes_and_another_version_are_refused_in_words() {
    let bytes = compiled(true).to_bytes();
    assert!(Compiled::from_bytes(b"not a program").is_err());
    for cut in (0..bytes.len()).step_by(7) {
        assert!(Compiled::from_bytes(&bytes[..cut]).is_err(), "cut at {cut}");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(Compiled::from_bytes(&longer).is_err());
    let version = env!("CARGO_PKG_VERSION").as_bytes();
    let at = bytes
        .windows(version.len())
        .position(|w| w == version)
        .unwrap();
    let mut other = bytes;
    other[at] = b'9';
    let why = Compiled::from_bytes(&other).err().unwrap();
    assert!(why.contains("made by Cas 9"), "{why}");
}

#[test]
fn a_program_for_an_editor_is_not_compiled() {
    let editing = Editing {
        debug: None,
        reload: false,
    };
    let built = translate_hosted_for_editor(
        "main.cas",
        "main",
        "print(1);\nend\n",
        &mut InMemory::default(),
        &Host::default(),
        &editing,
    );
    let program = built.result.unwrap_or_else(|_| panic!("no mistakes"));
    let refused = Compiled::new(&program, &built.names, true).is_err();
    assert_eq!(refused, program.shape.is_some());
}
