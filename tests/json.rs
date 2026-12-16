//! `Json` (0.36, decision 203), beyond the programs in `run/` and `mistakes/`: warnings as a
//! host and an engine get them, random text read as every kind of value (never a crash, never
//! a raw Luau message), and random values written and read back unchanged. Made from fixed
//! seeds, so any failure repeats.

use std::cell::RefCell;
use std::rc::Rc;

use cas::host::{Hosted, Options};
use cas::mlua::Lua;
use cas::project::{translate, InMemory};
use cas::run::{run, Clock, Game, Stop};

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, in_ten: usize) -> bool {
        self.below(10) < in_ten
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

fn printed(source: &str) -> String {
    let mut out = Vec::new();
    let result = run(source, &mut out, Clock::fixed(0.25, Some(4)));
    let text = String::from_utf8_lossy(&out).to_string();
    match result {
        Ok(()) => text,
        Err(Stop::Mistakes(m)) => panic!(
            "mistakes: {:?}\n{source}",
            m.iter()
                .map(|m| format!("line {}: {}", m.pos.line, m.message))
                .collect::<Vec<_>>()
        ),
        Err(stop) => panic!("stopped: {stop:?}\n{text}\n{source}"),
    }
}

const PROGRAM: &str = "\
data Item { int price; }
Item a: Json.read('\\{\"price\": \"ten\"\\}');
int x: nothing;
method broken() { print(x + 1); }
broken();
print(a);
end
";

/// A host told of problems gets a warning through the same `problem`, marked as one, and the
/// game goes on; without `problem`, warnings are kept for `take_problems`, as problems are.
#[test]
fn hosts_get_warnings_marked_as_warnings() {
    let mut files = InMemory::default();
    let built = translate("main.cas", "main", PROGRAM, &mut files, false);
    let program = built.result.expect("no mistakes");
    let told: Rc<RefCell<Vec<Stop>>> = Rc::default();
    let into = told.clone();
    let printed: Rc<RefCell<String>> = Rc::default();
    let out = printed.clone();
    let options = Options {
        print: Box::new(move |text| out.borrow_mut().push_str(text)),
        problem: Some(Box::new(move |stop| into.borrow_mut().push(stop))),
        ..Options::default()
    };
    let mut hosted = Hosted::new(Lua::new(), &program, &built.names, options).unwrap();
    hosted.start().unwrap();
    let told = told.borrow();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[0].is_warning());
    assert_eq!(
        told[0],
        Stop::Problem {
            file: 0,
            line: Some(2),
            message: "Warning: Json.read gave nothing: `price` should be a whole number (int), \
                      but the text has \"ten\". Check the text, or ask `is a != nothing?` \
                      before using it."
                .to_string()
        }
    );
    assert!(!told[1].is_warning());
    assert!(matches!(&told[1], Stop::Problem { line: Some(4), .. }));
    assert_eq!(*printed.borrow(), "nothing\n");

    // Kept for `take_problems` when the host gives no `problem`.
    let options = Options::default();
    let mut hosted = Hosted::new(Lua::new(), &program, &built.names, options).unwrap();
    hosted.start().unwrap();
    let kept = hosted.take_problems();
    assert_eq!(
        kept.iter().map(Stop::is_warning).collect::<Vec<_>>(),
        [true, false]
    );

    // And an engine running a `Game`.
    let mut game = Game::start(PROGRAM, |_| {}).unwrap();
    let kept = game.take_problems();
    assert_eq!(
        kept.iter().map(Stop::is_warning).collect::<Vec<_>>(),
        [true, false]
    );
}

/// Random JSON: values of every kind, nested, with names a type has and names it hasn't.
fn json_value(r: &mut Random, depth: usize) -> String {
    let names = [
        "price",
        "name",
        "hp",
        "x",
        "y",
        "z",
        "r",
        "g",
        "b",
        "a",
        "state",
        "items",
        "front",
        "tags",
        "volume",
        "extra",
        "0",
        "1",
        "Mood.Calm",
        "",
        "é",
    ];
    match r.below(if depth > 3 { 7 } else { 9 }) {
        0 => "null".to_string(),
        1 => r.pick(&["true", "false"]).to_string(),
        2 => r
            .pick(&[
                "0",
                "-0",
                "1",
                "-12",
                "2.5",
                "1e3",
                "1E-2",
                "9007199254740991",
                "9007199254740993",
                "1e400",
                "-1e400",
                "0.1",
                "255",
                "3.0",
                "-0.0",
                "123456789012345678901234",
            ])
            .to_string(),
        3 => format!(
            "\"{}\"",
            r.pick(&[
                "",
                "Calm",
                "Awake.Wary",
                "Awake",
                "Door",
                "Hero",
                "ten",
                "12",
                "-5",
                "a\\\"b",
                "line\\nbreak",
                "\\u00e9",
                "\\ud83d\\ude00",
                "\\ud83d",
                "tab\\t",
                "slash\\/",
                "\\\\",
                "é✓",
            ])
        ),
        4 => format!("{}", r.below(1000) as f64 / 8.0),
        5 | 6 => {
            let count = r.below(4);
            format!(
                "{{{}}}",
                (0..count)
                    .map(|_| format!("\"{}\": {}", r.pick(&names), json_value(r, depth + 1)))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
        _ => {
            let count = r.below(4);
            format!(
                "[{}]",
                (0..count)
                    .map(|_| json_value(r, depth + 1))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    }
}

/// Text that is, or nearly is, JSON: a random value, sometimes broken at random.
fn json_text(r: &mut Random) -> String {
    let mut text = json_value(r, 0);
    if r.chance(3) && !text.is_empty() {
        let mut letters: Vec<char> = text.chars().collect();
        let at = r.below(letters.len() + 1);
        match r.below(4) {
            0 => letters.truncate(at),
            1 if at < letters.len() => {
                letters.remove(at);
            }
            _ => {
                let extra = [
                    '{', '}', '[', ']', ',', ':', '"', '\\', 'x', '1', ' ', '\n', '\u{1}',
                ];
                letters.insert(at, extra[r.below(extra.len())]);
            }
        }
        text = letters.into_iter().collect();
    }
    if r.chance(1) {
        text = "[".repeat(600) + &"]".repeat(600);
    }
    text
}

/// JSON text written as Cas text in single quotes: braces, backslashes, quotes and new lines
/// taken as they are.
fn as_cas_text(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\n"),
            '\u{1}' => out.push_str("\\n\\n"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

const SHAPES: &str = "\
state Mood = [Calm, Awake [Wary, Bold]];
data Item { string name; int price; Array(string) tags; }
data Shop { Array(Item) items; Colour sign; Vector2 at; Mood mood; }
module Door { int strength: 3; }
assembly Hero {
    int hp: 10;
    private int secret: 4;
    string name: \"Ann\";
    Door front;
    Goblin target: nothing;
    Blueprint(Door) kind: Door;
    Array(float) items: [];
    state: Mood.Calm;
}
module Goblin { int hp: 2; }
";

const TYPES: &[&str] = &[
    "int",
    "float",
    "bigInt",
    "bool",
    "string",
    "key",
    "Vector2",
    "Vector3",
    "Rotation",
    "Colour",
    "Mood",
    "Item",
    "Shop",
    "Hero",
    "Array(int)",
    "Array(Item)",
    "Array(Array(float))",
    "Grid(int)",
    "Grid(Mood)",
    "Blueprint(Door)",
];

/// Random text read as every kind of value never crashes and never shows Luau's own words:
/// each read gives a value or nothing, and every warning is one of Json's own.
#[test]
fn random_text_never_breaks_json_read() {
    let mut r = Random(0x5eed_1500);
    for round in 0..40 {
        let mut source = String::from(SHAPES);
        let mut reads = 0;
        for i in 0..60 {
            let ty = r.pick(TYPES);
            let text = json_text(&mut r);
            source.push_str(&format!(
                "{ty} v{i}: Json.read({});\nprint(\"read {i}\");\n",
                as_cas_text(&text)
            ));
            if r.chance(2) {
                source.push_str(&format!(
                    "Hero h{i}: new Hero;\nJson.read({}, h{i});\nprint(\"into {i}\");\n",
                    as_cas_text(&text)
                ));
            }
            reads += 1;
        }
        source.push_str("print(\"done\");\nend\n");
        let out = printed(&source);
        assert!(out.ends_with("done\n"), "round {round}:\n{out}");
        assert_eq!(
            out.lines().filter(|l| l.starts_with("read ")).count(),
            reads,
            "round {round}:\n{out}"
        );
        for line in out.lines() {
            if line.starts_with("read ") || line.starts_with("into ") || line == "done" {
                continue;
            }
            assert!(
                line.contains(": Warning: Json.read gave nothing: ")
                    || line.contains(": Warning: Json.read changed nothing in `"),
                "round {round}: not one of Json's own: {line}\n{source}"
            );
            for raw in [
                "attempt to",
                "runtime:",
                "stack",
                "nil",
                "table:",
                "bug in Cas",
            ] {
                assert!(!line.contains(raw), "round {round}: {line}");
            }
        }
    }
}

/// A random Cas value of a data block holding every kind Json writes, as Cas code.
fn cas_text(r: &mut Random) -> String {
    let letters = [
        "a", "Z", " ", "\\\"", "\\\\", "\\n", "\\{", "\\}", "é", "✓", "😀", "'", "/", "1", "-",
    ];
    let count = r.below(6);
    let mut out = String::from("\"");
    for _ in 0..count {
        out.push_str(r.pick(&letters));
    }
    out.push('"');
    out
}

fn float_text(r: &mut Random) -> String {
    match r.below(6) {
        0 => format!("{}", r.below(100)),
        1 => format!("-{}.{}", r.below(1000), r.below(1000)),
        2 => format!("0.{:03}", r.below(1000)),
        3 => format!("{}.5", r.below(10_000_000)),
        4 => "0.1".to_string(),
        _ => format!("{}.{}", r.below(10), r.below(1_000_000_007)),
    }
}

fn maybe(value: String, r: &mut Random) -> String {
    if r.chance(1) {
        "nothing".to_string()
    } else {
        value
    }
}

fn thing(r: &mut Random, depth: usize) -> String {
    let int = maybe(
        format!("{}", r.below(2_000_000_000) as i64 - 1_000_000_000),
        r,
    );
    let float = maybe(float_text(r), r);
    let text = maybe(cas_text(r), r);
    let yes = maybe(r.pick(&["true", "false"]).to_string(), r);
    let mood = maybe(
        r.pick(&["Mood.Calm", "Mood.Awake.Wary", "Mood.Awake.Bold"])
            .to_string(),
        r,
    );
    let at = maybe(format!("[{}, {}]", float_text(r), float_text(r)), r);
    let at3 = maybe(
        format!("[{}, {}, {}]", float_text(r), float_text(r), float_text(r)),
        r,
    );
    let turn = maybe(format!("[0, {}, {}]", r.below(360), r.below(90)), r);
    let tint = maybe(
        format!(
            "[{}, 0.{}, 1, 0.{}]",
            r.below(2),
            r.below(1000),
            r.below(100)
        ),
        r,
    );
    let big = maybe(format!("{}{}", 1 + r.below(9), "0".repeat(r.below(30))), r);
    let count = r.below(4);
    let list: Vec<String> = (0..count).map(|_| format!("{}", r.below(100))).collect();
    let keyed: Vec<String> = (0..r.below(4))
        .map(|i| {
            let key = match r.below(3) {
                0 => format!("\"k{}\"", i),
                1 => format!("{}", i * 3 + 1),
                _ => r.pick(&["Mood.Calm", "Mood.Awake.Bold"]).to_string(),
            };
            format!("{key}: {}", cas_text(r))
        })
        .collect();
    // Keys of one kind each, so none is said twice.
    let keyed = if keyed.is_empty() {
        "[]".to_string()
    } else {
        let mut seen = std::collections::HashSet::new();
        let kept: Vec<String> = keyed
            .into_iter()
            .filter(|k| seen.insert(k.split(':').next().unwrap().to_string()))
            .collect();
        format!("[{}]", kept.join(", "))
    };
    let rows = r.below(3);
    let nested: Vec<String> = (0..rows)
        .map(|_| {
            let n: Vec<String> = (0..r.below(3)).map(|_| float_text(r)).collect();
            format!("[{}]", n.join(", "))
        })
        .collect();
    let inner = if depth < 2 && r.chance(6) {
        thing(r, depth + 1)
    } else {
        "nothing".to_string()
    };
    let (w, h) = (r.below(4), r.below(3) + 1);
    format!(
        "{{ a: {int}, b: {float}, c: {text}, d: {yes}, e: {mood}, f: {at}, g: {at3}, \
         h: {tint}, i: [{}], j: {keyed}, k: Grid.filled({w}, {h}, {}), l: {big}, m: {turn}, \
         n: [{}], o: {inner} }}",
        list.join(", "),
        r.below(50),
        nested.join(", "),
    )
}

const THING: &str = "\
state Mood = [Calm, Awake [Wary, Bold]];
data Thing {
    int a;
    float b;
    string c;
    bool d;
    Mood e;
    Vector2 f;
    Vector3 g;
    Colour h;
    Array(int) i;
    Array(string) j;
    Grid(int) k;
    bigInt l;
    Rotation m;
    Array(Array(float)) n;
    Thing o;
}
module Holder {
    method go(Mood to) { state: to; }
    Thing kept: nothing;
    float speed: 1;
    private string secret: \"s\";
    state: Mood.Calm;
}
";

/// Random values written and read back come back exactly as they were: shown the same, and
/// written the same again. Modules too, their public fields and state.
#[test]
fn random_values_round_trip() {
    let mut r = Random(0x0036_0036);
    for round in 0..30 {
        let mut source = String::from(THING);
        for i in 0..25 {
            let value = thing(&mut r, 0);
            source.push_str(&format!(
                "Thing t{i}: {value};\nThing b{i}: Json.read(Json.write(t{i}));\n\
                 print(\"{{t{i}}}\" == \"{{b{i}}}\", Json.write(b{i}) == Json.write(t{i}), \
                 b{i} == t{i});\n"
            ));
            let option = r.pick(&["Mood.Calm", "Mood.Awake.Wary", "Mood.Awake.Bold"]);
            source.push_str(&format!(
                "Holder m{i}: new Holder {{ kept: t{i}, speed: {} }};\n\
                 m{i}.go({option});\n\
                 Holder n{i}: Json.read(Json.write(m{i}));\n\
                 print(Json.write(n{i}) == Json.write(m{i}), n{i}.kept == m{i}.kept, \
                 n{i}.state == m{i}.state, n{i}.speed == m{i}.speed);\n",
                float_text(&mut r)
            ));
        }
        source.push_str("end\n");
        let out = printed(&source);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 25 * 2, "round {round}:\n{out}");
        for (i, pair) in lines.chunks(2).enumerate() {
            assert_eq!(
                pair[0], "true true true",
                "round {round}, value {i}:\n{source}"
            );
            assert_eq!(pair[1], "true true true true", "round {round}, module {i}");
        }
    }
}
