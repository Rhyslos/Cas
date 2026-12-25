//! Random and broken programs must never crash the translator: whatever comes in, Cas either
//! lists mistakes or writes Luau, and Luau it writes always runs.
//!
//! The random numbers come from a fixed seed, so a failure happens again on every run.

/// Frames of a quarter of a second, and never more than a few hundred, so every run ends.
const CLOCK: cas::run::Clock = cas::run::Clock {
    step: Some(0.25),
    frames: Some(400),
};

use std::fs;
use std::path::Path;

/// A small, repeatable random number maker (xorshift).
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
}

/// Pieces that look like Cas, and pieces that are meant to break it.
const PIECES: &[&str] = &[
    "print",
    "end",
    "(",
    ")",
    ";",
    ",",
    "\"",
    "\\",
    "{",
    "}",
    "--",
    "\n",
    "\r\n",
    " ",
    "\t",
    "1",
    "2.5",
    "-",
    ".",
    "..",
    "é",
    "🎮",
    "x",
    "int",
    "true",
    "+",
    "+:",
    "==",
    "'",
    "@",
    "0.",
    "99999999999999999999999",
    "9007199254740992",
    "\u{feff}",
    "\0",
    "Print",
    "\"a\"",
    "print(\"hi\");",
    "print(1, 2.0);",
    // New in 0.2.
    "is",
    "?",
    "then",
    "or",
    "loop",
    "stop;",
    "skip;",
    "return",
    "method",
    "lock",
    "float",
    "string",
    "bool",
    "bigInt",
    "nothing",
    "either",
    "??",
    "by",
    "in",
    "not",
    "&&",
    "||",
    ":",
    "-:",
    "*",
    "/",
    "%",
    "<",
    ">=",
    "!=",
    "=",
    "x: 1;",
    "int x: 1;",
    "x +: 1;",
    "\"{x}\"",
    "\"{\"",
    "\"}\"",
    "\"\\{\"",
    "\"{1 +}\"",
    "x.round()",
    ".upper()",
    "0..3",
    "f(",
    "f()",
    "method f() { }",
    "method int g(int a: 1) { return a; }",
    "g(a: 2)",
    "is x == 1? then { }",
    "or { }",
    "Array",
    "state",
    "[",
    "]",
    "=>",
    "|",
    "if",
    "while",
    // New in 0.3.
    "check",
    "when",
    "Mood",
    "Mood.Calm",
    "Mood.Angry.Red",
    "is?",
    "Calm:",
    "state Mood = [Calm, Angry [Red]];",
    "Mood m: Mood.Calm;",
    "check m { when Calm { } when Angry { } }",
    "m is? Calm: 1 | Angry: 2",
    "m in Mood.Angry",
    "loop (Mood k in Mood) { }",
    // New in 0.4.
    // New in 0.17.
    "single",
    "private",
    "static",
    "base",
    "can",
    "ability",
    "single module Game { int n: 1; method go() { n +: 1; } }",
    "Game.go();",
    "Game.n",
    "module Gob { static int count: 0; private int rage: 1; static method spawn() { \
     count +: 1; } private method growl() { rage +: 1; } method hit() { growl(); } }",
    "module Hob like Gob { method hit() { base.hit(); } init { base.init(); } }",
    "Gob.count",
    "Gob.count +: 1;",
    "Gob.spawn();",
    "Hob.spawn();",
    "base.hit();",
    "base.init();",
    "base.rage",
    "private method secret() { }",
    "static method shared() { }",
    "private static int n: 1;",
    // New in 0.18.
    "ability Hittable { method hit(int damage: 1); }",
    "ability Burnable can Hittable { async method burn(); }",
    "module Box can Hittable { method hit(int damage: 1) { } }",
    "module Hay like Box can Burnable { async method burn() { wait 1; } }",
    "Hittable h: new Box;",
    "Array(Hittable) hs: [new Box, new Hay];",
    "h.hit(2);",
    "is h can Burnable? then { h.burn(); }",
    "h can Hittable",
    "can Hittable, Burnable",
    "method hit(int damage);",
    "module",
    "assembly",
    "has",
    "new",
    "like",
    "destroy",
    "Dog",
    "module Dog { int hp: 3; method bark() { print(hp); } }",
    "module Pup like Dog { method bark() { print(1); } }",
    "assembly Home { Dog dog; int n: 1; }",
    "int hp: 3; state: Mood.Calm;",
    "Dog d: new Dog;",
    "new Dog { hp: 1 }",
    "d.hp",
    "d.hp: 2;",
    "d.hp +: 1;",
    "d.bark()",
    "Dog.bark()",
    "destroy d;",
    "d like Pup",
    "state: Mood.Angry;",
    "int n => n",
    "(int n) { return n; }",
    "method int(int n) f: int n => n * 2;",
    "f(2)",
    "method(int n)",
    // New in 0.5.
    "Array",
    "Array(int)",
    "key",
    "Grid",
    "Vector3",
    "Rotation",
    "Colour",
    "Maths",
    "Random",
    "[1, 2]",
    "[\"a\": 1]",
    "[]",
    "Array(int) a: [1, 2];",
    "Array stuff: [1, \"x\", 2.5];",
    "a[0]",
    "a[\"k\"]: 3;",
    "a.add(3);",
    "a.remove(0);",
    "a.remove(key: 0);",
    "a.remove(value: 2);",
    "a.remove(key: 0, value: 2);",
    "stuff.remove(value: nothing);",
    "a.has(key: 1)",
    "a.has(value: 2)",
    "a.has(item: 2)",
    "stuff.has(value: \"x\")",
    "a.find(int n => n > 1)",
    "a.sortBy(int x, int y => x < y)",
    "stuff[1]",
    "loop (key k, int n in a) { print(k, n); }",
    "loop (int n in stuff) { }",
    "Grid(int) g: Grid.filled(2, 2, 0);",
    "g[1, 1]",
    "g[0, 0]: 4;",
    "Vector3 v: [0, 1, 2];",
    "v.x",
    "v.y: 3;",
    "v +: Vector3.up;",
    "Rotation r: [0, 90, 0];",
    "r.forward()",
    "Colour c: \"#ffffff\";",
    "Maths.sqrt(4)",
    "Random.int(1, 6)",
    "\"a,b\".split(\",\")",
    // New in 0.6.
    "data",
    "attach",
    "Move",
    "data Move { float speed; string clip; }",
    "data Pack { Move move; int n; }",
    "Move w: { speed: 1, clip: \"a\" };",
    "{ speed: 2, clip: \"b\" }",
    "{ speed: }",
    "{ }",
    "w.speed",
    "w.speed +: 1;",
    "w.clip: \"c\";",
    "w == w",
    "attach Move: Mood { Calm: { speed: 1, clip: \"x\" }; Angry: { speed: 2, clip: \"y\" }; }",
    "m.speed",
    "Mood.Calm.clip",
    "Array(Move) ms: [w, { speed: 3, clip: \"z\" }];",
    "ms[0].speed -: 1;",
    // New in 0.7.
    "update",
    "enter",
    "exit",
    "event",
    "send",
    "link",
    "unlink",
    "async",
    "await",
    "wait",
    "after",
    "every",
    "tween",
    "over",
    "ease",
    "Ease.Out",
    "delta",
    "dt",
    "Task",
    "Timer",
    "Cooldown",
    "all(",
    "first(",
    "module Gate { state: Mood.Calm; int n: 0; event Opened(int k); \
     update Calm { n +: 1; } enter Angry { wait 1; } exit Angry { } \
     method open() { send Opened(n); state: Mood.Angry; } \
     async method later() { wait 0.5; } }",
    "Gate gt: new Gate;",
    "event Paused();",
    "send Paused();",
    "link Paused: f;",
    "link gt.Opened: g;",
    "unlink gt.Opened: g;",
    "async method h() { wait 1; print(1); }",
    "h();",
    "await h();",
    "Task tk: h();",
    "tk.stop();",
    "await all(tk, h());",
    "await first(tk);",
    "wait 0.5;",
    "wait 0;",
    "wait { is x == 1? } or after 1;",
    "after 1 { print(2); }",
    "Timer tm: every 0.5 { print(3); };",
    "tm.stop();",
    "tm.left()",
    "Cooldown cd: 0.5;",
    "cd.ready()",
    "cd.start();",
    "float fl: 0;",
    "tween fl: 1 over 1 ease Ease.Bounce;",
    "await tween fl: 2 over 0.5;",
    "gt.open();",
    "gt.later();",
    "destroy gt;",
    // New in 0.8.
    "try {",
    "} error (string m) {",
    "try { print(1); } error (string m) { print(m); }",
    "error",
    "assert",
    "assert x == 1;",
    "assert true, \"m\";",
    "test \"t\" {",
    "test \"u\" { wait 1; assert 1 == 1; }",
    "export",
    "export all;",
    "export int ex: 1;",
    "import",
    "import a from \"b\";",
    "import all from \"b\";",
    "from",
    "Save",
    "Save.write(\"s\", 1);",
    "Save.read(\"s\")",
    "Save.has(\"s\")",
    "Save.delete(\"s\");",
    "int sv: Save.read(\"s\");",
    "data Pr { int n; Vector3 at; }",
    "Pr pr: Save.read(\"p\") ?? { n: 1, at: [0, 0, 0] };",
    "Save.write(\"p\", pr);",
    "Save.write(\"bad name\", 1);",
    // New in 0.10.
    "strict;",
    "quit;",
    "init",
    "init { print(1); }",
    "module Hp { int hp: 1; int most: hp * 2; init { print(most); } }",
    "Hp hp: new Hp { hp: 4 };",
    "\"a\\nb\"",
    "Random.seed(7);",
    "Random.seed(nothing);",
    // New in 0.13.
    "*:",
    "/:",
    "x *: 2;",
    "x /: 2;",
    "stateTime",
    "stateOrigin",
    "Maths.noise(1.5, 2)",
    "Random.weighted([\"a\": 1, \"b\": 2])",
    "10..1",
    "loop (int i in 3..-3) { print(i); }",
    "loop (int i in 1..3 by -1) { }",
    "state Gs = [A, B [C, D]];",
    "Gs gs: Gs.B.C;",
    "Gs bad: Gs.B;",
    "check gs { when A, B.C { } when B.D { } }",
    "print(gs is? A, B: 1 | B.D: 2);",
    "when A, B",
    "async method wt() { wait 1; }",
    "async method() av: wt;",
    "await av();",
    "data Bg { Array(int) ns; Grid(int) g; }",
    "Bg bg: { ns: [1], g: Grid.filled(1, 1, 0) };",
    "bg.ns.add(2);",
    "bg.ns[0] +: 1;",
    "bg.g[0, 0]: 3;",
    "tween bg.ns[0]: 9 over 1;",
    "tween gs.x: 1 over 1;",
    // New in 0.26: game extras.
    "back",
    "and forth",
    "forever",
    "repeat",
    "tween x: 1 over 0.5 back and forth forever;",
    "tween x: 2 over 1 ease Ease.InOut back and forth repeat 2;",
    "Tween tw: tween x: 1 over 1;",
    "tw.stop();",
    "await tw;",
    "Ease.Out(0.5)",
    "Random dice: 4;",
    "dice.int(1, 6)",
    "Spring sp: 0.3;",
    "sp.follow(1, 2, delta)",
    "Maths.bezier(0, 1, 2, 0.5)",
    "\"Å\" < \"b\"",
    "\"æøå\".upper()",
    "is h like Hp? then { h.hp +: 1; }",
    "destroy hp;",
    // New in 0.10.2: a `;` after a block's `}` is free; a second, or one before `or`, isn't.
    "};",
    "};;",
    "} ; or { }",
    "wait { is x? };",
    "after 1 { };",
    "Timer t: every 1 { }",
    // New in 0.10.3: words from other languages, as keywords and as names.
    "class",
    "object",
    "struct",
    "enum",
    "interface",
    "trait",
    "public",
    "extends",
    "implements",
    "void",
    "else",
    "elif",
    "switch",
    "match",
    "case",
    "catch",
    "throw",
    "this",
    "self",
    "and",
    "===",
    "!==",
    "++",
    "<",
    "[]",
    "()",
    "class Pet { }",
    "module Dog extends Pet { }",
    "module Dog : Pet { }",
    "} else { }",
    "switch (x) { case 1: }",
    "int match: 3;",
    "match +: 1;",
    "this.hp -: 1;",
    "new Pet()",
    "int[] xs: [1];",
    "Array<int> xs: [1];",
    "try { } catch (e) { }",
    // 0.20: kinds (blueprints since 0.24), field hints, words freed outside their place, and keys that must be there.
    "Kind",
    "Kind(",
    "Kind(Pet) k: Pet;",
    "method K get(Kind K) { return nothing; }",
    // 0.24: `Kind` is written `Blueprint`, and is a name again.
    "Blueprint",
    "Blueprint(",
    "Blueprint(Pet) b: Pet;",
    "method K get(Blueprint K) { return nothing; }",
    "state Kind = [A, B];",
    "Kind k: Kind.A;",
    "Array(Kind(Pet)) old: [Pet];",
    "module Pet {  int hp: 1 (0..3, \"tip\");  }",
    "group \"g\";",
    "has",
    "(0..10)",
    "(\"tip\")",
    "from",
    "by",
    "then",
    "when",
    "error",
    "all",
    "first",
    "strict",
    "can",
    "int first: 1;",
    "Array(int) xs: [1];",
    "xs[9]",
    "xs.get(9)",
    "xs.get(9, 0)",
    "self",
    "self.",
    "destroy self;",
    "this",
    // New in 0.23: `new` from a kept blueprint, and short re-given fields.
    "Array(Blueprint(Dog)) ks: [Pup];",
    "Blueprint(Dog) kd: Pup;",
    "new ks[0]",
    "new kd { hp: 2 }",
    "new (ks.first())",
    "new (",
    "new kd {",
    "module Pup2 like Dog { hp: 4; }",
    "hp: 4;",
    "hp: 4;",
    "cots: 1;",
    "group \"G\";",
    "lock int k: 1;",
    "static int c: 0;",
    "has {",
    "init { print(hp); }",
];

/// Whether a translated program ran, or stopped with one of Cas's own plain messages. A
/// message from inside Luau ("attempt to call a nil value") means Cas wrote something wrong.
fn ran_or_stopped_plainly(source: &str, luau: &str) {
    let mut out = Vec::new();
    let program = cas::project::Translated {
        ready: Vec::new(),
        chunks: vec![luau.to_string()],
        several: false,
        order: vec![0],
        tests: Vec::new(),
        renamed: Vec::new(),
        debug: None,
        shape: None,
        host_modules: None,
    };
    // Problems shown while the game carried on must be plain too.
    let mut shown = Vec::new();
    let result = cas::run::run_translated(
        &program,
        &mut out,
        &mut |stop| shown.push(stop),
        CLOCK,
        &cas::run::Saves::Memory,
    );
    for stop in &shown {
        let cas::run::Stop::Problem { message, .. } = stop else {
            panic!("{source:?}: {stop:?}");
        };
        for inside in ["attempt to", "bug in Cas", "nil", "invalid"] {
            assert!(
                !message.contains(inside),
                "{source:?} showed Luau's own message: {message}\n{luau}"
            );
        }
    }
    match result {
        Ok(()) => {}
        Err(cas::run::Stop::Problem { message, .. }) => {
            for inside in ["attempt to", "bug in Cas", "nil", "invalid"] {
                assert!(
                    !message.contains(inside),
                    "{source:?} stopped with Luau's own message: {message}\n{luau}"
                );
            }
        }
        Err(other) => panic!("{source:?}: {other:?}"),
    }
}

fn check_never_panics(source: &str) {
    let mistakes = cas::check(source);
    match cas::translate(source) {
        Ok(luau) => {
            assert!(mistakes.is_empty());
            // A loop with no way out would run forever, so programs with loops aren't run.
            if !source.contains("loop") {
                ran_or_stopped_plainly(source, &luau);
            }
        }
        Err(found) => {
            assert!(!found.is_empty());
            assert_eq!(found, mistakes);
            for m in &found {
                assert!(m.pos.line >= 1 && m.pos.column >= 1, "{source:?}: {m:?}");
                assert!(!m.message.is_empty());
            }
        }
    }
}

#[test]
fn random_pieces_never_crash() {
    let mut random = Random(0x5eed_1234_abcd_0001);
    for _ in 0..4000 {
        let count = random.below(30);
        let source: String = (0..count)
            .map(|_| PIECES[random.below(PIECES.len())])
            .collect();
        check_never_panics(&source);
    }
}

/// `self` (0.21) in random places: in a module's methods, static or not, `init`, a block made
/// on the spot, a timer, and the top of the file; right or wrong, before or after `destroy
/// self;`. Each must be a plain mistake, or run (or stop) plainly.
#[test]
fn random_self_uses_never_crash() {
    const LINES: &[&str] = &[
        "print(self.hp);",
        "self.hp -: 1;",
        "self.hp: hp;",
        "destroy self;",
        "World.all.add(self);",
        "send Hurt(self);",
        "print(self == other);",
        "self.poke();",
        "is self like Goblin? then { print(self.hp); }",
        "method() later: () { destroy self; print(1); }; later();",
        "after 0.25 { destroy self; }",
        "self: nothing;",
        "print(self.count);",
        "loop 2 { destroy self; }",
        "try { destroy self; } error (string m) { print(m); }",
        "print(this.hp);",
        "Goblin g: self;",
    ];
    const PLACES: &[&str] = &["method", "static method", "init", "top"];
    let mut random = Random(0x5eed_5e1f_0021_0001);
    for _ in 0..600 {
        let mut code = [String::new(), String::new(), String::new(), String::new()];
        for _ in 0..random.below(6) + 1 {
            let place = random.below(PLACES.len());
            code[place].push_str(LINES[random.below(LINES.len())]);
            code[place].push('\n');
        }
        let source = format!(
            "single module World {{ Array(Goblin) all: []; }}\n\
             event Hurt(Goblin who);\n\
             module Goblin {{\n\
             int hp: 3; static int count: 0; Goblin other: nothing;\n\
             init {{\n{}}}\n\
             method poke() {{ print(\"poked\"); }}\n\
             method go(int hp) {{\n{}}}\n\
             static method make() {{\n{}}}\n\
             }}\n\
             Goblin g: new Goblin;\ng.go(2);\ng.go(1);\n{}end\n",
            code[2], code[0], code[1], code[3]
        );
        check_never_panics(&source);
    }
}

#[test]
fn random_letters_never_crash() {
    let mut random = Random(0x0dd_ba11_cafe_f00d);
    for _ in 0..2000 {
        let count = random.below(60);
        let source: String = (0..count)
            .map(|_| char::from_u32(random.below(0x3000) as u32).unwrap_or('?'))
            .collect();
        check_never_panics(&source);
    }
}

/// Types followed by `?` in every place a type is written, each followed by whatever comes
/// next: Cas has no `?` after a type, and saying so must never crash.
#[test]
fn random_question_marks_after_types_never_crash() {
    const TYPES: &[&str] = &[
        "int",
        "Node",
        "Array(int)",
        "Grid(Node)",
        "Blueprint(Node)",
        "Kind(Node)",
        "method(int)",
    ];
    const AFTER: &[&str] = &[
        "",
        " n",
        " n;",
        " n: nothing;",
        " n: 3;",
        " then",
        " after()",
        "(",
        ")",
        " n,",
        " n)",
        " n in [1]",
        " ?",
    ];
    const SHAPES: &[&str] = &[
        "{t}{a}\nend\n",
        "lock {t}{a}\nend\n",
        "module Node {{ {t}{a} }}\nend\n",
        "module Node {{ method {t}{a} {{ }} }}\nend\n",
        "method f({t}{a}) {{ }}\nend\n",
        "data D {{ {t}{a} }}\nend\n",
        "Array({t}{a} xs: [];\nend\n",
        "loop ({t}{a}) {{ }}\nend\n",
        "is {t}{a} {{ }}\nend\n",
    ];
    let mut random = Random(0x90e5_7105_0000_0207);
    for _ in 0..1500 {
        let ty = format!("{}?", TYPES[random.below(TYPES.len())]);
        let after = AFTER[random.below(AFTER.len())];
        let shape = SHAPES[random.below(SHAPES.len())];
        let source = shape.replace("{t}", &ty).replace("{a}", after);
        let source = source.replace("{{", "{").replace("}}", "}");
        check_never_panics(&source);
    }
}

/// Every test program, broken in small random ways: letters dropped, doubled or swapped.
#[test]
fn broken_test_programs_never_crash() {
    let mut random = Random(0xbad_c0de_0000_0042);
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for folder in ["run", "mistakes"] {
        for entry in fs::read_dir(tests.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "cas") {
                continue;
            }
            let original: Vec<char> = fs::read_to_string(&path).unwrap().chars().collect();
            check_never_panics(&original.iter().collect::<String>());
            for _ in 0..150 {
                let mut chars = original.clone();
                for _ in 0..=random.below(4) {
                    if chars.is_empty() {
                        break;
                    }
                    let at = random.below(chars.len());
                    match random.below(3) {
                        0 => {
                            chars.remove(at);
                        }
                        1 => chars.insert(at, chars[at]),
                        _ => {
                            let other = random.below(chars.len());
                            chars.swap(at, other);
                        }
                    }
                }
                check_never_panics(&chars.iter().collect::<String>());
            }
        }
    }
}

/// Random values built from Cas's own pieces, right or wrong, so the checker and the Luau
/// writer see every mix of types and signs.
fn random_value(random: &mut Random, depth: usize) -> String {
    const SINGLE: &[&str] = &[
        "1",
        "0",
        "2.5",
        "\"a\"",
        "true",
        "nothing",
        "i",
        "f",
        "s",
        "b",
        "big",
        "g()",
        "h(1)",
        "\"{i}\"",
        "99999999999999999999",
        "Mood.Calm",
        "Mood.Angry.Red",
        "m",
        "Mood",
        "(m is? Calm: 1 | Angry: 2)",
        "(m is? Calm: \"a\" | Angry: nothing)",
        "d",
        "d.hp",
        "d.age()",
        "new Dog",
        "new Dog { hp: 2 }",
        "(d like Pup)",
        "Game.score",
        "rule(2)",
        "rule",
        "d.state",
        "a[0]",
        "a[\"x\"]",
        "a.count()",
        "a.sum()",
        "a.first()",
        "a.find(int n => n > 1)",
        "a.contains(2)",
        "a.has(2)",
        "a.has(key: 1)",
        "a.has(value: 2)",
        "stuff.has(value: nothing)",
        "[1, 2]",
        "[\"k\": 1]",
        "stuff[0]",
        "stuff[1]",
        "stuff.count()",
        "k",
        "gr[1, 0]",
        "gr.width()",
        "v",
        "v.y",
        "v.length()",
        "v * 2",
        "Vector3.up",
        "Maths.sqrt(f)",
        "Maths.pow(i, 2)",
        "Maths.clamp(i, 0, 5)",
        "Random.float()",
        "Random.pick(a)",
        "Random.weighted(a)",
        "Maths.noise(f)",
        "Maths.noise(i, f)",
        "Maths.noise(f, f, i)",
        "Maths.remap(f, 0, 1, 0, i)",
        "Maths.inverseLerp(0, i, f)",
        "Maths.smoothStep(0, i, f)",
        "Maths.deltaAngle(f, i)",
        "Maths.lerpAngle(f, i, f)",
        "Maths.moveTowardsAngle(f, i, f)",
        "Maths.bezier(f, i, f, f)",
        "Maths.bezier(v, v, v, v, f)",
        "Ease.Out(f)",
        "Ease.Bounce(i)",
        "v.reflect(v)",
        "v.distanceSquared(v)",
        "v.lengthSquared()",
        "v.limitLength(f)",
        "v.planeProjection(v)",
        "v.signedAngleTo(v, Vector3.up)",
        "rot.right()",
        "rot * v",
        "rot * rot",
        "rot.inverse()",
        "rot.angleTo(rot)",
        "rot.lerp(rot, f)",
        "rot.rotateTowards(rot, f)",
        "Rotation.around(v, f)",
        "Rotation.between(v, v)",
        "Rotation.lookAt(v, v, v)",
        "Maths.snap(f, i)",
        "Maths.snap(v, f)",
        "Maths.tan(f)",
        "Maths.asin(f)",
        "Maths.log(f, i)",
        "Maths.exp(i)",
        "Maths.infinity",
        "s.replace(s, s)",
        "s.indexOf(s)",
        "s.slice(i, i)",
        "s.repeat(i)",
        "s.startsWith(s)",
        "a.convert(int n => n * f)",
        "a.convert(int n => s)",
        "a.reverse()",
        "a.keyOf(i)",
        "a.slice(i, i + 1)",
        "a.slice(1, i)",
        "s.slice(1, i)",
        "a.join(s)",
        "a.sum(int n => f)",
        "a.min(int n => n)",
        "stuff.convert(int n => n)",
        "stuff.join(s)",
        "col.r",
        "col.lerp(col, f)",
        "col.withAlpha(f)",
        "Colour.fromHSV(f, f, f)",
        "Random.range(f, i)",
        "Random.insideCircle()",
        "Vector3.back",
        "d.stateTime",
        "d.stateOrigin",
        "stateTime",
        "rot.forward()",
        "col",
        "s.split(\",\")",
        "w",
        "w.speed",
        "w.clip",
        "w.move.speed",
        "{ speed: 1, clip: \"a\" }",
        "{ speed: i, clip: s }",
        "{ speed: 1 }",
        "m.speed",
        "m.clip",
        "Mood.Angry.Red.speed",
        "ms[0]",
        "ms[0].speed",
        "ms.find(Move x => x.speed > 1)",
    ];
    const SIGNS: &[&str] = &[
        "+", "-", "*", "/", "%", "==", "!=", "<", ">=", "&&", "||", "??", "..",
    ];
    if depth == 0 || random.below(3) == 0 {
        return SINGLE[random.below(SINGLE.len())].to_string();
    }
    let a = random_value(random, depth - 1);
    let b = random_value(random, depth - 1);
    match random.below(8) {
        0 => format!("-{a}"),
        1 => format!("not {a}"),
        2 => format!("({a})"),
        3 => format!("either {a}? {b} or {a}"),
        4 => match random.below(2) {
            0 => format!("{a} in {b}..{a}"),
            _ => format!("{a} in {b}"),
        },
        5 => {
            const TOOLS: &[&str] = &[
                "round()",
                "floor()",
                "upper()",
                "count()",
                "int()",
                "decimals(1)",
            ];
            format!("({a}).{}", TOOLS[random.below(TOOLS.len())])
        }
        _ => format!("{a} {} {b}", SIGNS[random.below(SIGNS.len())]),
    }
}

#[test]
fn random_values_never_crash() {
    let mut random = Random(0x7e57_0f7a_1e00_0002);
    for _ in 0..3000 {
        let mut source = String::from(
            "int i: 3; float f: 1.5; string s: \"x\"; bool b: true; bigInt big: 5;\n\
             state Mood = [Calm, Angry [Red]]; Mood m: Mood.Angry.Red;\n\
             method int g() { return 2; }\nmethod float h(float x) { return x; }\n\
             module Dog { int hp: 3; state: Mood.Calm; method int age() { return hp; } \
             method calm() { state: Mood.Calm; } }\n\
             module Pup like Dog { }\nmodule Game { int score: 1; }\n\
             Dog d: new Pup; method int(int n) rule: int n => n + 1;\n\
             Array(int) a: [1, 2, 3]; Array stuff: [1, \"x\", 2.5, nothing]; key k: \"x\";\n\
             Grid(int) gr: Grid.filled(2, 2, 1); Vector3 v: [1, 2, 3]; Rotation rot: [0, 90, 0];\n\
             Colour col: [1, 0.5, 0];\n\
             data Move { float speed; string clip; } data Pack { Move move; int n; }\n\
             attach Move: Mood { Calm: { speed: 1, clip: \"c\" }; Angry: { speed: 2, clip: \"a\" }; \
             Angry.Red: { speed: 3, clip: \"r\" }; }\n\
             Move w: { speed: 1.5, clip: \"w\" }; Pack pk: { move: w, n: 1 };\n\
             Array(Move) ms: [w, { speed: 3, clip: \"z\" }];\n",
        );
        // The start on its own must be right, so the random lines are what's tested.
        let start = cas::check(&format!("{source}end\n"));
        assert!(start.is_empty(), "{source}\n{start:?}");
        for _ in 0..1 + random.below(3) {
            let value = random_value(&mut random, 3);
            let statement = match random.below(25) {
                21 => format!("i *: {value};"),
                22 => format!("f /: {value};"),
                23 => format!("w.speed *: {value};"),
                24 => format!("d.stateTime: {value};"),
                17 => format!("w: {value};"),
                18 => format!("w.speed +: {value};"),
                19 => format!("pk.move.clip: {value};"),
                20 => format!("ms[0].speed: {value};"),
                11 => format!("a.add({value});"),
                12 => format!("a[{value}]: 1;"),
                13 => format!("stuff[0]: {value};"),
                14 => format!("v: {value};"),
                15 => format!("v.x +: {value};"),
                16 => format!("gr[1, 1]: {value};"),
                8 => format!("d.hp: {value};"),
                9 => "destroy d;".to_string(),
                10 => format!("Game.score +: {value};"),
                6 => format!("m: {value};"),
                7 => format!("check {value} {{ when Calm {{ print(1); }} when Angry {{ }} }}"),
                0 => format!("int r: {value};"),
                1 => format!("is {value}? then {{ print(1); }}"),
                2 => format!("string t: \"{{{value}}}\";"),
                3 => format!("i: {value};"),
                4 => format!("big +: {value};"),
                _ => format!("print({value});"),
            };
            source.push_str(&statement);
            source.push('\n');
        }
        source.push_str("end\n");
        check_never_panics(&source);
    }
}

/// Random calls of methods kept in arrays, right or wrong: called straight from an item
/// (`steps[0]()`), awaited or not, kept or shown, with the right values or the wrong ones, and
/// items that are `nothing`. Each must be a mistake found before running, or run, or stop
/// with one of Cas's own plain messages.
#[test]
fn random_method_items_never_crash() {
    const HOLDERS: &[&str] = &[
        "greetings[0]",
        "greetings[4]",
        "steps[0]",
        "steps[9]",
        "rules[\"triple\"]",
        "rules[\"none\"]",
        "rules[k]",
        "a[0]",
        "stuff[1]",
        "pick()",
        "g()",
        "c.parts[0]",
        "c.parts[2]",
        "rules[\"triple\"](2)",
    ];
    const VALUES: &[&str] = &["", "1", "1, 2", "\"x\"", "n: 1", "greetings[0]()"];
    let start = "async method wave() { wait 0.25; print(\"wave\"); }\n\
                 method hello() { print(\"hello\"); }\n\
                 method int triple(int n) { return n * 3; }\n\
                 method int g() { return 2; }\n\
                 Array(method()) greetings: [hello, hello];\n\
                 Array(async method()) steps: [wave];\n\
                 Array(method int(int n)) rules: [\"triple\": triple];\n\
                 Array(int) a: [1]; Array stuff: [1, \"x\"]; key k: \"triple\";\n\
                 method method int(int n) pick() { return rules[\"triple\"]; }\n\
                 module C { Array(async method()) parts: [wave]; }\n\
                 C c: new C;\n";
    assert!(cas::check(&format!("{start}end\n")).is_empty());
    let mut random = Random(0x3e7a_0d5e_17e5_0003);
    for _ in 0..1500 {
        let mut source = start.to_string();
        for _ in 0..1 + random.below(3) {
            let call = format!(
                "{}({})",
                HOLDERS[random.below(HOLDERS.len())],
                VALUES[random.below(VALUES.len())]
            );
            let statement = match random.below(6) {
                0 => format!("await {call};"),
                1 => format!("print({call});"),
                2 => format!("int r: {call};"),
                3 => format!("Task t: {call};"),
                4 => format!("print(await {call});"),
                _ => format!("{call};"),
            };
            source.push_str(&statement);
            source.push('\n');
        }
        source.push_str("end\n");
        check_never_panics(&source);
    }
}

/// Random states, each option checked with a `check` and a one-line check that name some of
/// its options: every option must go to the most precise one that covers it.
#[test]
fn random_states_pick_the_most_precise_when() {
    let mut random = Random(0x57a7_e5e5_0000_0003);
    for _ in 0..150 {
        let mut paths = Vec::new();
        let options = random_options(&mut random, "", 0, &mut paths);
        // Every top option has a `when`, so all are covered; inner ones sometimes do. A `when`
        // for a group that every option inside it overrides would never run, which is a
        // mistake, so such whens are left out.
        let mut whens: Vec<&String> = paths
            .iter()
            .filter(|p| !p.contains('.') || random.below(2) == 0)
            .collect();
        let named = whens.clone();
        whens.retain(|w| {
            leaves(&paths).iter().any(|leaf| {
                (leaf == w || leaf.starts_with(&format!("{w}.")))
                    && named
                        .iter()
                        .filter(|o| *leaf == **o || leaf.starts_with(&format!("{o}.")))
                        .max_by_key(|o| o.len())
                        == Some(w)
            })
        });
        let mut source = format!("state S = [{options}];\nloop (S s in S) {{\n    check s {{\n");
        for w in &whens {
            source.push_str(&format!("        when {w} {{ print(\"{w}\"); }}\n"));
        }
        let picks: Vec<String> = whens.iter().map(|w| format!("{w}: \"{w}\"")).collect();
        source.push_str(&format!(
            "    }}\n    print(s is? {});\n}}\nend\n",
            picks.join(" | ")
        ));
        // Only the options a value can be in: an option with options inside it is a group.
        let mut expected = String::new();
        for p in leaves(&paths) {
            let best = whens
                .iter()
                .filter(|w| p == **w || p.starts_with(&format!("{w}.")))
                .max_by_key(|w| w.len())
                .unwrap();
            expected.push_str(&format!("{best}\n{best}\n"));
        }
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// The options a value can be in, in the order written: every option that isn't a group (an
/// option with options inside it).
fn leaves(paths: &[String]) -> Vec<&String> {
    paths
        .iter()
        .filter(|p| !paths.iter().any(|q| q.starts_with(&format!("{p}."))))
        .collect()
}

/// Options for a random state, as written between its `[ ]`, adding each one's path to
/// `paths` in the order written.
fn random_options(
    random: &mut Random,
    outer: &str,
    depth: usize,
    paths: &mut Vec<String>,
) -> String {
    let mut written = Vec::new();
    for i in 0..1 + random.below(3) {
        let name = format!("O{depth}x{i}");
        let path = if outer.is_empty() {
            name.clone()
        } else {
            format!("{outer}.{name}")
        };
        paths.push(path.clone());
        if depth < 3 && random.below(2) == 0 {
            let inner = random_options(random, &path, depth + 1, paths);
            written.push(format!("{name} [{inner}]"));
        } else {
            written.push(name);
        }
    }
    written.join(", ")
}

/// Random modules built on one another with `like`: one of each is made, and `like` must say
/// yes exactly when the first is the second, or built on it however far back.
#[test]
fn random_like_trees_answer_like_rightly() {
    let mut random = Random(0x11fe_7ee5_0000_0004);
    for _ in 0..60 {
        let count = 2 + random.below(7);
        // Each module after the first may build on an earlier one.
        let parents: Vec<Option<usize>> = (0..count)
            .map(|i| (i > 0 && random.below(4) != 0).then(|| random.below(i)))
            .collect();
        let mut source = String::new();
        for (i, parent) in parents.iter().enumerate() {
            match parent {
                Some(p) => source.push_str(&format!("module M{i} like M{p} {{ }}\n")),
                None => source.push_str(&format!(
                    "module M{i} {{ int n: {i}; method int which() {{ return {i}; }} }}\n"
                )),
            }
        }
        for i in 0..count {
            source.push_str(&format!("M{i} m{i}: new M{i};\n"));
        }
        let mut expected = String::new();
        let is_like = |mut a: usize, b: usize| loop {
            if a == b {
                return true;
            }
            match parents[a] {
                Some(p) => a = p,
                None => return false,
            }
        };
        for a in 0..count {
            for b in 0..count {
                // Only modules where one could be the other can be asked.
                if is_like(a, b) || is_like(b, a) {
                    source.push_str(&format!("print(m{a} like M{b});\n"));
                    expected.push_str(if is_like(a, b) { "true\n" } else { "false\n" });
                }
            }
        }
        source.push_str("end\n");
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Random modules built on one another, each replacing `which()` or not: a replaced one runs
/// the version it replaced with `base` and adds to it, and every `init` runs the one before
/// it with `base.init()`, counting every module made in a static field of the first. Each
/// answer must be what a model in Rust gives.
#[test]
fn random_base_chains_run_every_version_in_order() {
    let mut random = Random(0xba5e_c4a1_0000_0017);
    for _ in 0..60 {
        let count = 2 + random.below(7);
        let parents: Vec<Option<usize>> = (0..count)
            .map(|i| (i > 0 && random.below(4) != 0).then(|| random.below(i)))
            .collect();
        let replaces: Vec<bool> = (0..count).map(|_| random.below(2) == 0).collect();
        let inits: Vec<bool> = (0..count).map(|_| random.below(2) == 0).collect();
        let mut source = String::new();
        for (i, parent) in parents.iter().enumerate() {
            match parent {
                Some(p) => {
                    source.push_str(&format!("module M{i} like M{p} {{\n"));
                    if replaces[i] {
                        source.push_str(&format!(
                            "    method int which() {{ return base.which() * 2 + {i}; }}\n"
                        ));
                    }
                    if inits[i] {
                        source.push_str("    init { base.init(); }\n");
                    }
                    source.push_str("}\n");
                }
                None => source.push_str(&format!(
                    "module M{i} {{\n    static int made: 0;\n    init {{ made +: 1; }}\n    \
                     method int which() {{ return {i}; }}\n}}\n"
                )),
            }
        }
        let root = |mut a: usize| loop {
            match parents[a] {
                Some(p) => a = p,
                None => return a,
            }
        };
        fn which(a: usize, parents: &[Option<usize>], replaces: &[bool]) -> i64 {
            match parents[a] {
                None => a as i64,
                Some(p) if replaces[a] => which(p, parents, replaces) * 2 + a as i64,
                Some(p) => which(p, parents, replaces),
            }
        }
        let mut expected = String::new();
        let mut made = vec![0; count];
        for i in 0..count {
            let times = 1 + random.below(3);
            for _ in 0..times {
                source.push_str(&format!("print(new M{i}.which());\n"));
                expected.push_str(&format!("{}\n", which(i, &parents, &replaces)));
                made[root(i)] += 1;
            }
        }
        for i in 0..count {
            source.push_str(&format!("print(M{i}.made);\n"));
            expected.push_str(&format!("{}\n", made[root(i)]));
        }
        source.push_str("end\n");
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Random abilities built on one another, and random modules built on one another, each
/// naming some abilities after `can` and writing every method they need: `can` must answer as
/// a model in Rust does for every module and ability, and a call through an ability must run
/// the nearest version of the method; a mistaken program must name a missing method plainly.
#[test]
fn random_abilities_answer_can_rightly() {
    let mut random = Random(0xab11_17e5_0000_0018);
    let mut mistaken = 0;
    for round in 0..60 {
        let abilities = 1 + random.below(5);
        let builds: Vec<Vec<usize>> = (0..abilities)
            .map(|j| (0..j).filter(|_| random.below(3) == 0).collect())
            .collect();
        fn closure(j: usize, builds: &[Vec<usize>], into: &mut Vec<usize>) {
            if !into.contains(&j) {
                into.push(j);
                for &b in &builds[j] {
                    closure(b, builds, into);
                }
            }
        }
        let count = 1 + random.below(6);
        let parents: Vec<Option<usize>> = (0..count)
            .map(|i| (i > 0 && random.below(3) != 0).then(|| random.below(i)))
            .collect();
        let named: Vec<Vec<usize>> = (0..count)
            .map(|_| (0..abilities).filter(|_| random.below(3) == 0).collect())
            .collect();
        // The methods each module writes: every method of every ability it names.
        let writes: Vec<Vec<usize>> = named
            .iter()
            .map(|n| {
                let mut all = Vec::new();
                for &j in n {
                    closure(j, &builds, &mut all);
                }
                all.sort();
                all
            })
            .collect();
        // Every so often a module leaves one out: a mistake naming it.
        let left_out = (round % 7 == 3)
            .then(|| (0..count).find(|&i| !writes[i].is_empty() && parents[i].is_none()))
            .flatten();
        let mut source = String::new();
        for (j, b) in builds.iter().enumerate() {
            let can = if b.is_empty() {
                String::new()
            } else {
                let names: Vec<String> = b.iter().map(|x| format!("A{x}")).collect();
                format!(" can {}", names.join(", "))
            };
            source.push_str(&format!("ability A{j}{can} {{ method int a{j}(); }}\n"));
        }
        for i in 0..count {
            let like = parents[i].map_or(String::new(), |p| format!(" like M{p}"));
            let can = if named[i].is_empty() {
                String::new()
            } else {
                let names: Vec<String> = named[i].iter().map(|x| format!("A{x}")).collect();
                format!(" can {}", names.join(", "))
            };
            source.push_str(&format!("module M{i}{like}{can} {{\n"));
            for &j in &writes[i] {
                if left_out == Some(i) && j == writes[i][0] {
                    continue;
                }
                source.push_str(&format!(
                    "    method int a{j}() {{ return {}; }}\n",
                    i * 10 + j
                ));
            }
            source.push_str("}\n");
        }
        if let Some(i) = left_out {
            source.push_str("end\n");
            let mistakes = cas::check(&source);
            let wanted = format!("`M{i}` can `A");
            assert!(
                mistakes.iter().any(|m| m.message.starts_with(&wanted)
                    && m.message
                        .contains(&format!("method int a{}()", writes[i][0]))),
                "{source}"
            );
            mistaken += 1;
            continue;
        }
        let can = |i: usize, j: usize| {
            let mut at = Some(i);
            while let Some(m) = at {
                let mut all = Vec::new();
                for &n in &named[m] {
                    closure(n, &builds, &mut all);
                }
                if all.contains(&j) {
                    return true;
                }
                at = parents[m];
            }
            false
        };
        let nearest = |i: usize, j: usize| {
            let mut at = Some(i);
            while let Some(m) = at {
                if writes[m].contains(&j) {
                    return m * 10 + j;
                }
                at = parents[m];
            }
            unreachable!("a module that can A{j} has a{j}")
        };
        let mut expected = String::new();
        for i in 0..count {
            source.push_str(&format!("M{i} m{i}: new M{i};\n"));
            for j in 0..abilities {
                source.push_str(&format!("print(m{i} can A{j});\n"));
                expected.push_str(if can(i, j) { "true\n" } else { "false\n" });
                if can(i, j) {
                    source.push_str(&format!("A{j} x{i}x{j}: m{i};\nprint(x{i}x{j}.a{j}());\n"));
                    expected.push_str(&format!("{}\n", nearest(i, j)));
                }
            }
        }
        source.push_str("end\n");
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
    assert!(mistaken > 2, "only {mistaken} programs left a method out");
}

/// Random assemblies with parts inside parts: destroying the outermost makes every part, kept
/// in a variable beforehand, count as nothing.
#[test]
fn random_assemblies_destroy_every_part() {
    let mut random = Random(0xa55e_b1e5_0000_0005);
    for _ in 0..60 {
        let count = 2 + random.below(6);
        // Each assembly's parts are assemblies made later, so there are no loops.
        let mut source = String::from("module Leaf { int n: 1; }\n");
        let mut parts: Vec<Vec<(String, String)>> = Vec::new();
        for i in 0..count {
            let mut own = Vec::new();
            for j in 0..random.below(3) {
                let ty = if i + 1 < count && random.below(2) == 0 {
                    format!("A{}", i + 1 + random.below(count - i - 1))
                } else {
                    "Leaf".to_string()
                };
                own.push((format!("p{j}"), ty));
            }
            let fields: Vec<String> = own.iter().map(|(n, t)| format!("{t} {n};")).collect();
            source.push_str(&format!("assembly A{i} {{ {} }}\n", fields.join(" ")));
            parts.push(own);
        }
        source.push_str("A0 root: new A0;\n");
        // Every path to a part from the root, kept in its own variable.
        let mut paths = vec![("root".to_string(), 0usize)];
        let mut at = 0;
        while at < paths.len() && paths.len() < 200 {
            let (path, i) = paths[at].clone();
            for (name, ty) in &parts[i] {
                if let Some(rest) = ty.strip_prefix('A') {
                    paths.push((format!("{path}.{name}"), rest.parse().unwrap()));
                } else {
                    source.push_str(&format!("Leaf l{at}{name}: {path}.{name};\n"));
                }
            }
            at += 1;
        }
        let mut kept = Vec::new();
        for (k, (path, i)) in paths.iter().enumerate() {
            source.push_str(&format!("A{i} k{k}: {path};\n"));
            kept.push(format!("k{k}"));
        }
        source.push_str("destroy root;\n");
        let mut expected = String::new();
        for k in &kept {
            source.push_str(&format!("print({k} == nothing);\n"));
            expected.push_str("true\n");
        }
        for line in source.clone().lines() {
            if let Some(rest) = line.strip_prefix("Leaf ") {
                let name = rest.split(':').next().unwrap();
                source.push_str(&format!("print({name} == nothing);\n"));
                expected.push_str("true\n");
            }
        }
        source.push_str("end\n");
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// A data block as the Rust model of Cas's rules sees it: copied whenever it's handed over.
#[derive(Clone)]
struct Pair {
    x: i64,
    y: i64,
}

/// Random mixes of handing data blocks over (to variables, an array, a module's field and a
/// method) and changing their values, inside and out: what Cas prints must match a model in
/// Rust where every hand-over is a copy, so no change ever reaches another place.
#[test]
fn random_data_copies_never_share() {
    let mut random = Random(0xda7a_c0b1_e500_0006);
    for _ in 0..80 {
        let mut source = String::from(
            "data Q { int y; }\ndata P { int x; Q q; }\n\
             module H { P p: { x: 0, q: { y: 0 } }; }\n\
             method P bump(P p) { p.x +: 1000; p.q.y +: 1000; return p; }\n\
             method poke(P p) { p.x: -1; }\n\
             H h: new H;\n",
        );
        let mut vars: Vec<Pair> = Vec::new();
        for i in 0..4 {
            source.push_str(&format!("P v{i}: {{ x: {i}, q: {{ y: {} }} }};\n", i * 10));
            vars.push(Pair { x: i, y: i * 10 });
        }
        source.push_str("Array(P) arr: [v0, v1];\n");
        let mut arr = [vars[0].clone(), vars[1].clone()];
        let mut field = Pair { x: 0, y: 0 };
        for _ in 0..30 {
            let (a, b) = (random.below(4), random.below(4));
            let k = random.below(2);
            let n = random.below(9) as i64 + 1;
            match random.below(11) {
                0 => {
                    source.push_str(&format!("v{a}: v{b};\n"));
                    vars[a] = vars[b].clone();
                }
                1 => {
                    source.push_str(&format!("v{a}.x: {n};\n"));
                    vars[a].x = n;
                }
                2 => {
                    source.push_str(&format!("v{a}.q.y +: {n};\n"));
                    vars[a].y += n;
                }
                3 => {
                    source.push_str(&format!("arr[{k}]: v{a};\n"));
                    arr[k] = vars[a].clone();
                }
                4 => {
                    source.push_str(&format!("v{a}: arr[{k}];\n"));
                    vars[a] = arr[k].clone();
                }
                5 => {
                    source.push_str(&format!("arr[{k}].q.y -: {n};\n"));
                    arr[k].y -= n;
                }
                6 => {
                    source.push_str(&format!("h.p: v{a};\n"));
                    field = vars[a].clone();
                }
                7 => {
                    source.push_str(&format!("v{a}: h.p;\n"));
                    vars[a] = field.clone();
                }
                8 => {
                    source.push_str(&format!("h.p.x +: {n};\n"));
                    field.x += n;
                }
                9 => {
                    source.push_str(&format!("v{a}: bump(v{b});\n"));
                    let mut bumped = vars[b].clone();
                    bumped.x += 1000;
                    bumped.y += 1000;
                    vars[a] = bumped;
                }
                _ => source.push_str(&format!("poke(v{a});\n")),
            }
        }
        let mut expected = String::new();
        let shown = |p: &Pair| format!("P {{ x: {}, q: Q {{ y: {} }} }}", p.x, p.y);
        for (i, v) in vars.iter().enumerate() {
            source.push_str(&format!("print(v{i});\n"));
            expected.push_str(&format!("{}\n", shown(v)));
        }
        source.push_str("print(arr[0], arr[1], h.p);\nend\n");
        expected.push_str(&format!(
            "{} {} {}\n",
            shown(&arr[0]),
            shown(&arr[1]),
            shown(&field)
        ));
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Random states with a data block attached, some inner options given values of their own,
/// some only some of them: every option must read each value from the most precise option
/// that gives it.
#[test]
fn random_attach_gives_inner_options_the_nearest_values() {
    let mut random = Random(0xa77a_c4ed_0000_0007);
    for _ in 0..120 {
        let mut paths = Vec::new();
        let options = random_options(&mut random, "", 0, &mut paths);
        // Every top option is given both values; inner ones sometimes give both, sometimes
        // only their name, taking the number from an outer option.
        let mut given: Vec<(&String, bool)> = Vec::new();
        for p in &paths {
            if !p.contains('.') {
                given.push((p, true));
            } else if random.below(2) == 0 {
                given.push((p, random.below(2) == 0));
            }
        }
        let mut source = format!("state S = [{options}];\ndata Tag {{ string name; int n; }}\n");
        source.push_str("attach Tag: S {\n");
        for (i, (g, both)) in given.iter().enumerate() {
            if *both {
                source.push_str(&format!("    {g}: {{ name: \"{g}\", n: {i} }};\n"));
            } else {
                source.push_str(&format!("    {g}: {{ name: \"{g}\" }};\n"));
            }
        }
        source.push_str("}\nloop (S s in S) {\n    print(s.name, s.n);\n}\n");
        let mut expected = String::new();
        for p in leaves(&paths) {
            let covering = |need_n: bool| {
                given
                    .iter()
                    .enumerate()
                    .filter(|(_, (g, both))| {
                        (p == *g || p.starts_with(&format!("{g}."))) && (*both || !need_n)
                    })
                    .max_by_key(|(_, (g, _))| g.len())
                    .unwrap()
            };
            let (_, (name, _)) = covering(false);
            let (n, _) = covering(true);
            expected.push_str(&format!("{name} {n}\n"));
            source.push_str(&format!("print(S.{p}.name, S.{p}.n);\n"));
        }
        expected.push_str(&expected.clone());
        source.push_str("end\n");
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// A time as Cas shows a `float`: `1.0`, `0.25`.
fn shown_seconds(t: f64) -> String {
    if t.fract() == 0.0 {
        format!("{t:.1}")
    } else {
        format!("{t}")
    }
}

/// Random timers, `after` and `every`, some stopped after a few runs: each must run on the
/// frame its time comes, the soonest first, and of two due together the one made first,
/// as a model in Rust says. Every time is a whole number of frames, so nothing is rounded.
#[test]
fn random_timers_run_on_the_right_frame() {
    let mut random = Random(0x71e5_f1e5_0000_0007);
    for _ in 0..60 {
        let mut source = String::from(
            "module Clock {\n    float seconds: 0;\n    update { seconds +: delta; }\n}\n\
             Clock clock: new Clock;\n",
        );
        // (due time, the order it was made, what it prints)
        let mut runs: Vec<(f64, usize, String)> = Vec::new();
        let mut last = 0.0f64;
        for i in 0..1 + random.below(6) {
            let every = random.below(2) == 0;
            let quarters = if every {
                1 + random.below(6)
            } else {
                random.below(9)
            };
            let seconds = quarters as f64 * 0.25;
            if every {
                let times = 1 + random.below(4);
                source.push_str(&format!(
                    "int c{i}: 0;\nTimer t{i}: every {seconds} {{\n    c{i} +: 1;\n    \
                     print(clock.seconds, \"t{i}\", c{i});\n    \
                     is c{i} == {times}? then {{ t{i}.stop(); }}\n}};\n"
                ));
                for n in 1..=times {
                    let due = seconds * n as f64;
                    runs.push((due, i, format!("t{i} {n}")));
                    last = last.max(due);
                }
            } else {
                source.push_str(&format!(
                    "after {seconds} {{ print(clock.seconds, \"t{i}\", 1); }}\n"
                ));
                runs.push((seconds, i, format!("t{i} 1")));
                last = last.max(seconds);
            }
        }
        // Once every timer is done, the clock goes, and nothing is left.
        source.push_str(&format!("after {} {{ destroy clock; }}\nend\n", last + 1.0));
        runs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
        let mut expected = String::new();
        for (due, _, what) in &runs {
            // Runs on the first frame at or after its time; never on the frame it's made.
            let frame = ((due / 0.25).ceil() as i64).max(1);
            expected.push_str(&format!("{} {what}\n", shown_seconds(frame as f64 * 0.25)));
        }
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Random states with options inside options, and random moves between them: `exit` must run
/// for each option left (innermost first), then `enter` for each option come into (outermost
/// first), never for an option the module stays in, as a model in Rust says.
#[test]
fn random_state_changes_enter_and_exit_in_order() {
    let mut random = Random(0xe7e7_e517_0000_0008);
    for _ in 0..80 {
        let mut paths = Vec::new();
        let options = random_options(&mut random, "", 0, &mut paths);
        // A module is always in an option a value can be in, never a group.
        let places = leaves(&paths);
        let mut source = format!(
            "state S = [{options}];\nmodule M {{\n    state: S.{};\n",
            places[0]
        );
        for p in &paths {
            source.push_str(&format!(
                "    enter {p} {{ print(\"enter {p} from {{stateOrigin}}\"); }}\n    \
                 exit {p} {{ print(\"exit {p} to {{state}}\"); }}\n"
            ));
        }
        source.push_str("    method go(S to) { state: to; }\n}\nM m: new M;\n");
        let chain = |p: &str| -> Vec<String> {
            let parts: Vec<&str> = p.split('.').collect();
            (1..=parts.len()).map(|n| parts[..n].join(".")).collect()
        };
        let mut entered = chain(places[0]);
        // `stateOrigin` is nothing before the first change, which joins into text as nothing.
        let mut expected: String = entered
            .iter()
            .map(|p| format!("enter {p} from \n"))
            .collect();
        let mut now = places[0];
        for _ in 0..8 {
            let to = places[random.below(places.len())];
            source.push_str(&format!("m.go(S.{to});\n"));
            let target = chain(to);
            let keep = entered
                .iter()
                .zip(&target)
                .take_while(|(a, b)| a == b)
                .count();
            // Setting the option it's already in changes nothing, so nothing runs.
            for p in entered[keep..].iter().rev() {
                expected.push_str(&format!("exit {p} to {to}\n"));
            }
            for p in &target[keep..] {
                expected.push_str(&format!("enter {p} from {now}\n"));
            }
            entered = target;
            now = to;
        }
        source.push_str("end\n");
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Random waiting code: methods that wait random times, started alongside one another. Each
/// goes on in the frame its time comes, the soonest first, and of two due together, the one
/// that began waiting first, as a model of the frame loop in Rust says.
#[test]
fn random_waits_go_on_in_order() {
    let mut random = Random(0x3a17_0000_0000_0009);
    for _ in 0..60 {
        let mut source = String::from(
            "module Clock {\n    float seconds: 0;\n    update { seconds +: delta; }\n}\n\
             Clock clock: new Clock;\n",
        );
        let count = 1 + random.below(5);
        let mut plans: Vec<Vec<usize>> = Vec::new();
        for i in 0..count {
            let waits: Vec<usize> = (0..1 + random.below(4)).map(|_| random.below(5)).collect();
            source.push_str(&format!("async method w{i}() {{\n"));
            for (n, q) in waits.iter().enumerate() {
                source.push_str(&format!(
                    "    wait {};\n    print(clock.seconds, \"w{i}\", {n});\n",
                    *q as f64 * 0.25
                ));
            }
            source.push_str("}\n");
            plans.push(waits);
        }
        for i in 0..count {
            source.push_str(&format!("w{i}();\n"));
        }
        source.push_str("after 10 { destroy clock; }\nend\n");
        // The model: each task's next wait as (due in quarters, the order it began waiting).
        let mut seq = 1; // the `after 10` timer comes after the tasks' first waits
        let mut waiting: Vec<(usize, usize, usize, usize)> = Vec::new(); // (due, seq, task, step)
        for (i, plan) in plans.iter().enumerate() {
            waiting.push((plan[0], seq, i, 0));
            seq += 1;
        }
        let mut expected = String::new();
        for frame in 1..=40usize {
            let cutoff = seq;
            loop {
                let next = waiting
                    .iter()
                    .enumerate()
                    .filter(|(_, w)| w.0 <= frame && w.1 < cutoff)
                    .min_by_key(|(_, w)| (w.0, w.1))
                    .map(|(k, _)| k);
                let Some(k) = next else { break };
                let (_, _, task, step) = waiting.remove(k);
                expected.push_str(&format!(
                    "{} w{task} {step}\n",
                    shown_seconds(frame as f64 * 0.25)
                ));
                if let Some(q) = plans[task].get(step + 1) {
                    waiting.push((frame + q, seq, task, step + 1));
                    seq += 1;
                }
            }
        }
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Random projects of several files importing from each other, right or wrong: translating
/// never crashes, mistakes name a file that's there, and the Luau written always runs or stops
/// plainly.
#[test]
fn random_projects_never_crash() {
    const LINES: &[&str] = &[
        "import f1v from \"f1\";",
        "import f2v, F2 from \"f2\";",
        "import all from \"f3\";",
        "import all from \"f0\";",
        "import nope from \"f1\";",
        "import f1v from \"missing\";",
        "export int f1v: 1;",
        "export int f2v: 2;",
        "export module F2 { method go() { print(\"go\"); } }",
        "export method int twice(int n) { return n * 2; }",
        "method helper() { print(\"helper\"); }",
        "int count: 3;",
        "helper();",
        "print(count);",
        "print(f1v);",
        "f1v +: 1;",
        "print(twice(2));",
        "F2 g: new F2;",
        "g.go();",
        "export state Mood = [Calm, Angry];",
        "export data Pt { int x; Mood m; }",
        "Pt p: { x: 1, m: Mood.Calm };",
        "Save.write(\"pt\", p);",
        "Pt q: Save.read(\"pt\");",
        "print(q);",
        "export all;",
        "module Helper { }",
        "try { assert count > 5; } error (string m) { print(m); }",
        "print(",
    ];
    let mut random = Random(0x0f11_e5ab_0000_0008);
    for _ in 0..600 {
        let count = 1 + random.below(4);
        let mut files = cas::project::InMemory::default();
        let mut texts = Vec::new();
        for n in 0..count {
            let lines = random.below(8);
            let mut text: String = (0..lines)
                .map(|_| LINES[random.below(LINES.len())])
                .collect::<Vec<_>>()
                .join("\n");
            text.push_str("\nend\n");
            files.files.insert(format!("f{n}"), text.clone());
            texts.push(text);
        }
        let built = cas::project::translate("f0.cas", "f0", &texts[0], &mut files, false);
        match built.result {
            Ok(program) => {
                let mut out = Vec::new();
                let mut shown = Vec::new();
                let result = cas::run::run_translated(
                    &program,
                    &mut out,
                    &mut |stop| shown.push(stop),
                    CLOCK,
                    &cas::run::Saves::Memory,
                );
                // Problems shown while the game carried on must be plain too.
                for stop in &shown {
                    let cas::run::Stop::Problem { message, .. } = stop else {
                        panic!("{texts:?}: {stop:?}");
                    };
                    for inside in ["attempt to", "bug in Cas", "nil", "invalid", "__"] {
                        assert!(!message.contains(inside), "{texts:?} showed: {message}");
                    }
                }
                match result {
                    Ok(()) => {}
                    Err(cas::run::Stop::Problem { message, .. }) => {
                        for inside in ["attempt to", "bug in Cas", "nil", "invalid", "__"] {
                            assert!(
                                !message.contains(inside),
                                "{texts:?} stopped with: {message}"
                            );
                        }
                    }
                    Err(other) => panic!("{texts:?}: {other:?}"),
                }
            }
            Err(mistakes) => {
                assert!(!mistakes.is_empty());
                for m in &mistakes {
                    assert!(m.pos.file < built.names.len(), "{texts:?}: {m:?}");
                    assert!(m.pos.line >= 1, "{texts:?}: {m:?}");
                    assert!(!m.message.contains("__f"), "an inside name showed: {m:?}");
                }
            }
        }
    }
}

/// Random text and numbers, saved and read back, come back exactly as they were.
#[test]
fn random_saves_come_back_the_same() {
    const LETTERS: &[&str] = &[
        "a", "Z", " ", "\\\"", "\\\\", "é", "🎮", "\t", "\\{", "\\}", "0", "/", ":", ",", "[", "]",
    ];
    let mut random = Random(0x5a7e_0000_1234_5678);
    for _ in 0..200 {
        let text: String = (0..random.below(12))
            .map(|_| LETTERS[random.below(LETTERS.len())])
            .collect();
        let whole = random.next() % 9_007_199_254_740_991;
        let minus = if random.below(2) == 0 { "-" } else { "" };
        let float = format!("{}.{}", random.below(100_000), random.below(1_000_000));
        let source = format!(
            "data D {{ string s; int n; float f; Vector2 v; }}\n\
             D d: {{ s: \"{text}\", n: {minus}{whole}, f: {minus}{float}, v: [{float}, -0.1] }};\n\
             Save.write(\"d\", d);\n\
             D back: Save.read(\"d\");\n\
             print(back == d, back.s == d.s);\n\
             Array(float) fs: [{float}, 1.0 / 3.0, 0.1 + 0.2];\n\
             Save.write(\"fs\", fs);\n\
             Array(float) fs2: Save.read(\"fs\");\n\
             print(fs2.sum() == fs.sum());\n\
             end\n"
        );
        let mut out = Vec::new();
        let result = cas::run::run(&source, &mut out, CLOCK);
        assert!(result.is_ok(), "{source}\n{result:?}");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "true true\ntrue\n",
            "{source}"
        );
    }
}

/// Where a line of code ends, leaving out a comment after it: the `--` outside text (in
/// double quotes or single quotes).
fn code_end(line: &str) -> usize {
    let mut in_text: Option<char> = None;
    let mut chars = line.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' if in_text.is_some() => {
                chars.next();
            }
            '"' | '\'' if in_text.is_none() => in_text = Some(c),
            c if in_text == Some(c) => in_text = None,
            '-' if in_text.is_none() && chars.peek().is_some_and(|(_, n)| *n == '-') => return i,
            _ => {}
        }
    }
    line.len()
}

/// Every program in `tests/run`, with a `;` put after some of its blocks' closing `}` (each
/// line ending with `}`, picked at random), must print exactly what it printed before:
/// that `;` is allowed and means nothing (decision 136). A `}` followed by `or`, `error` or
/// the rest of a value on the next line is left alone, as the `;` there would cut a
/// statement in two.
#[test]
fn random_semicolons_after_blocks_change_nothing() {
    let mut random = Random(0x5e31_c010_0000_0136);
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/run");
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "cas"))
        .collect();
    files.sort();
    let printed = |source: &str| {
        // Only programs on the test clock: a quarter of a second each frame.
        let clock = cas::run::Clock::fixed(0.25, Some(2000));
        let mut out = Vec::new();
        let result = cas::run::run(source, &mut out, clock);
        (String::from_utf8(out).unwrap(), format!("{result:?}"))
    };
    let mut changed = 0;
    for path in files {
        let source = fs::read_to_string(&path).unwrap();
        // Programs with clocks of their own, or that run in real time, are left out.
        if source.starts_with("-- cas run") || source.contains("quit") {
            continue;
        }
        let lines: Vec<&str> = source.lines().collect();
        let mut with = String::new();
        let mut added = 0;
        for (n, line) in lines.iter().enumerate() {
            let code = line[..code_end(line)].trim_end();
            let next = lines[n + 1..]
                .iter()
                .map(|l| l[..code_end(l)].trim())
                .find(|l| !l.is_empty())
                .unwrap_or("");
            let goes_on = ["or", "error", "]", ")", ".", ",", ";"]
                .iter()
                .any(|w| next.starts_with(w));
            if code.ends_with('}') && !goes_on && random.below(2) == 0 {
                with.push_str(code);
                with.push(';');
                with.push_str(&line[code.len()..]);
                added += 1;
            } else {
                with.push_str(line);
            }
            with.push('\n');
        }
        if added == 0 {
            continue;
        }
        changed += 1;
        assert_eq!(
            printed(&with),
            printed(&source),
            "{} with a `;` after some blocks:\n{with}",
            path.display()
        );
    }
    assert!(changed > 50, "only {changed} programs had blocks to try");
}

/// A random value nested about `depth` deep, built from every kind of nesting: brackets, `-`,
/// `not`, calls, tools after `.`, items, `either`, lists and text with values in it, with
/// long sums along the way.
fn deep_value(random: &mut Random, depth: usize) -> String {
    if depth == 0 {
        return ["1", "n", "f(1)", "\"t\".count()"][random.below(4)].to_string();
    }
    let inner = deep_value(random, depth - 1);
    match random.below(10) {
        0 => format!("({inner})"),
        1 => format!("- {inner}"),
        2 => format!("f({inner})"),
        3 => format!("({inner}).round()"),
        4 => format!("[{inner}][0]"),
        5 => format!("(either n > 0? {inner} or 2)"),
        6 => format!("\"{{{inner}}}\".count()"),
        7 => format!("(either not (({inner}) > 0)? 1 or 0)"),
        8 => {
            let long = vec!["n"; 1 + random.below(40)].join(" + ");
            format!("{inner} + {long} + 1")
        }
        _ => format!("{inner} * 1"),
    }
}

#[test]
fn random_deep_nesting_never_crashes() {
    // Around the most Cas allows, under and over: each must run, or be a plain mistake.
    let mut random = Random(0x5eed_dee9_0000_0001);
    let most = cas::parser::MOST_NESTED;
    for _ in 0..60 {
        let depth = random.below(most + 40) / 2 + random.below(most / 2);
        let value = deep_value(&mut random, depth);
        let blocks = random.below(most + 20);
        let source = format!(
            "int n: 1;\nmethod int f(int x) {{ return x; }}\n{}print({value});\n{}end",
            "is n > 0? then {\n".repeat(blocks),
            "}\n".repeat(blocks)
        );
        check_never_panics(&source);
    }
    // And cut short anywhere: a deep program left unclosed.
    for _ in 0..60 {
        let depth = most + random.below(50);
        let value = deep_value(&mut random, depth);
        let cut = random.below(value.len());
        let cut = (0..=cut)
            .rev()
            .find(|&i| value.is_char_boundary(i))
            .unwrap_or(0);
        check_never_panics(&format!("int n: 1;\nprint({});\nend", &value[..cut]));
    }
}

/// Random state changes at random times: `stateTime` read just before each must be the
/// seconds since the last real change (setting the option it's already in isn't one), and
/// `stateOrigin` the option before it, as a model in Rust says.
#[test]
fn random_state_changes_keep_state_time_and_origin() {
    let mut random = Random(0x57a7_e717_0000_0013);
    for _ in 0..60 {
        let names = ["A", "B", "C"];
        let mut source = String::from(
            "state S = [A, B, C];\nmodule M {\n    state: S.A;\n    \
             method go(S to) { print(stateTime, stateOrigin); state: to; }\n}\nM m: new M;\n",
        );
        let mut expected = String::new();
        let (mut now, mut origin, mut since) = ("A", "nothing", 0usize);
        let mut quarter = 0usize;
        for _ in 0..1 + random.below(10) {
            quarter += random.below(6);
            let to = names[random.below(3)];
            source.push_str(&format!(
                "after {} {{ m.go(S.{to}); }}\n",
                quarter as f64 * 0.25
            ));
            // `after 0` runs on the first frame, a quarter of a second in.
            let at = quarter.max(1);
            expected.push_str(&format!(
                "{} {origin}\n",
                shown_seconds((at - since) as f64 * 0.25)
            ));
            if to != now {
                origin = now;
                now = to;
                since = at;
            }
        }
        source.push_str("end\n");
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Smooth noise at random places, from random seeds: always from -1 to 1, the same for the
/// same place and seed (even after other random numbers are drawn), and smooth: places a
/// thousandth apart give numbers close together.
#[test]
fn random_noise_stays_in_range_smooth_and_repeatable() {
    let mut random = Random(0x0015_e000_0000_0013);
    for _ in 0..20 {
        let seed = random.below(100_000);
        let mut source = format!("Random.seed({seed});\n");
        let mut calls = Vec::new();
        for _ in 0..40 {
            let x = (random.below(2_000_000) as f64 - 1_000_000.0) / 997.0;
            let y = (random.below(20_000) as f64 - 10_000.0) / 101.0;
            let z = random.below(500) as f64 / 7.0;
            let parts = [x, y, z];
            let count = 1 + random.below(3);
            let way = random.below(count);
            let written = |p: &[f64]| {
                p[..count]
                    .iter()
                    .map(|n| format!("{n:.6}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let call = written(&parts);
            let mut moved = parts;
            moved[way] += 0.001;
            let near = written(&moved);
            source.push_str(&format!(
                "print(Maths.noise({call}), Maths.noise({near}));\n"
            ));
            calls.push(call);
        }
        // Drawing random numbers between changes nothing; seeding again gives the same.
        source.push_str("print(Random.int(1, 1000));\n");
        source.push_str(&format!("Random.seed({seed});\n"));
        for call in &calls {
            source.push_str(&format!("print(Maths.noise({call}));\n"));
        }
        source.push_str("end\n");
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        let out = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2 * calls.len() + 1, "{source}\n{out}");
        for (i, line) in lines[..calls.len()].iter().enumerate() {
            let pair: Vec<f64> = line.split(' ').map(|n| n.parse().unwrap()).collect();
            for n in &pair {
                assert!((-1.0..=1.0).contains(n), "{n} out of range\n{source}");
            }
            assert!(
                (pair[0] - pair[1]).abs() < 0.02,
                "not smooth: {line}\n{source}"
            );
            let again: f64 = lines[calls.len() + 1 + i].parse().unwrap();
            assert_eq!(again, pair[0], "not repeatable\n{source}");
        }
    }
}

/// Random hints on random fields: a mistake comes exactly when a model in Rust says one must
/// (a range on something that isn't a number, a point in a whole number's range, the ends the
/// wrong way round, or a start written outside the range), and a program without one runs.
#[test]
fn random_field_hints_are_checked_as_a_model_says() {
    let mut random = Random(0x4147_5e00_0020_0001);
    let types = ["int", "float", "bigInt", "string", "bool"];
    let ends = ["0", "-3", "10", "2.5", "-0.5", "7"];
    for _ in 0..300 {
        let ty = types[random.below(types.len())];
        let (low, high) = (
            ends[random.below(ends.len())],
            ends[random.below(ends.len())],
        );
        let start = match ty {
            "string" => "\"a\"".to_string(),
            "bool" => "true".to_string(),
            "float" => ["1.5", "-2", "8", "0"][random.below(4)].to_string(),
            _ => ["1", "-2", "8", "0"][random.below(4)].to_string(),
        };
        let tip = if random.below(2) == 0 {
            ", \"a tip\""
        } else {
            ""
        };
        let source = format!(
            "module M {{\n    \n        group \"G\";\n        {ty} v: {start} ({low}..{high}{tip});\n    \n}}\nM m: new M;\nprint(m.v);\nend\n"
        );
        let number = |s: &str| s.parse::<f64>().unwrap();
        let whole = |s: &str| !s.contains('.');
        let wrong = !matches!(ty, "int" | "float" | "bigInt")
            || (ty != "float" && (!whole(low) || !whole(high)))
            || number(low) > number(high)
            || number(&start) < number(low)
            || number(&start) > number(high);
        let mistakes = cas::check(&source);
        assert_eq!(!mistakes.is_empty(), wrong, "{source}{mistakes:?}");
        if !wrong {
            let mut out = Vec::new();
            cas::run::run(&source, &mut out, CLOCK).unwrap_or_else(|e| panic!("{source}{e:?}"));
        }
    }
}

/// Random reads of keys that may not be there: a key that's there gives its item, one that
/// isn't stops that piece of code with a plain message naming the array and `get`, and `get`
/// gives the item or its fallback, as a model in Rust says.
#[test]
fn random_missing_keys_stop_or_get_as_a_model_says() {
    let mut random = Random(0x6e7e_0000_0020_0002);
    for _ in 0..60 {
        let count = random.below(5);
        let items: Vec<i64> = (0..count).map(|i| (i as i64 + 1) * 10).collect();
        let listed: Vec<String> = items.iter().map(i64::to_string).collect();
        let mut source = format!(
            "Array(int) xs: [{}];\nmethod read(int k) {{ print(xs[k]); }}\n",
            listed.join(", ")
        );
        let mut expected = String::new();
        // A problem is shown once for each line: later ones on the same line stop quietly.
        let mut problem_shown = false;
        for _ in 0..6 {
            let k = random.below(7);
            let item = items.get(k);
            match random.below(3) {
                0 => {
                    source.push_str(&format!("read({k});\n"));
                    match item {
                        Some(v) => expected.push_str(&format!("{v}\n")),
                        None if problem_shown => {}
                        None => {
                            problem_shown = true;
                            expected.push_str(&format!(
                                "line X: `xs` has no key `{k}`. Use `xs.get(k)` when it might be \
                                 missing, or `xs.get(k, 0)` for a fallback.\n"
                            ));
                        }
                    }
                }
                1 => {
                    source.push_str(&format!("print(xs.get({k}, -1));\n"));
                    expected.push_str(&format!("{}\n", item.copied().unwrap_or(-1)));
                }
                _ => {
                    source.push_str(&format!("print(xs.get({k}));\n"));
                    match item {
                        Some(v) => expected.push_str(&format!("{v}\n")),
                        None => expected.push_str("nothing\n"),
                    }
                }
            }
        }
        source.push_str("end\n");
        let mut out = Vec::new();
        let mut shown = Vec::new();
        let luau = cas::translate(&source).unwrap_or_else(|m| panic!("{source}{m:?}"));
        let program = cas::project::Translated {
            ready: Vec::new(),
            chunks: vec![luau],
            several: false,
            order: vec![0],
            tests: Vec::new(),
            renamed: Vec::new(),
            debug: None,
            shape: None,
            host_modules: None,
        };
        cas::run::run_translated(
            &program,
            &mut out,
            &mut |stop| shown.push(stop),
            CLOCK,
            &cas::run::Saves::Memory,
        )
        .unwrap_or_else(|e| panic!("{source}{e:?}"));
        // Problems are shown apart from what's printed: put each back in its place by order.
        let printed = String::from_utf8(out).unwrap();
        let mut got = String::new();
        let mut problems = shown.into_iter();
        let mut lines = printed.lines();
        for want in expected.lines() {
            if want.starts_with("line X: ") {
                let Some(cas::run::Stop::Problem { message, .. }) = problems.next() else {
                    panic!("{source}: a problem was due");
                };
                got.push_str(&format!("line X: {message}\n"));
            } else {
                got.push_str(lines.next().unwrap_or("(missing)"));
                got.push('\n');
            }
        }
        assert_eq!(got, expected, "{source}");
    }
}

/// A random `check` on a whole number (decision 174): random values, lists and ranges, with or
/// without an `or`. With values answered twice or no `or`, it must be a mistake, as a model
/// says; otherwise each number from -3 to 12 runs the first `when` answering to it, or `or`.
#[test]
fn random_value_checks_pick_as_a_model_says() {
    let mut random = Random(0x0c4e_c400_0022_0001);
    for _ in 0..200 {
        let mut whens: Vec<Vec<(i64, i64)>> = Vec::new();
        for _ in 0..1 + random.below(4) {
            let mut answers = Vec::new();
            for _ in 0..1 + random.below(2) {
                let low = random.below(14) as i64 - 3;
                let high = if random.below(2) == 0 {
                    low
                } else {
                    low + random.below(4) as i64
                };
                answers.push((low, high));
            }
            whens.push(answers);
        }
        let or = random.below(4) != 0;
        let all: Vec<(i64, i64)> = whens.iter().flatten().copied().collect();
        let overlap =
            (0..all.len()).any(|i| (0..i).any(|j| all[i].0 <= all[j].1 && all[j].0 <= all[i].1));
        let mut source = String::from("loop (int n in -3..12) {\n    check n {\n");
        for (i, answers) in whens.iter().enumerate() {
            let written: Vec<String> = answers
                .iter()
                .map(|(l, h)| {
                    if l == h {
                        format!("{l}")
                    } else {
                        format!("{l}..{h}")
                    }
                })
                .collect();
            source.push_str(&format!(
                "        when {} => print(\"{i}\");\n",
                written.join(", ")
            ));
        }
        if or {
            source.push_str("        or => print(\"or\");\n");
        }
        source.push_str("    }\n}\nend\n");
        let mistakes = cas::check(&source);
        if overlap || !or {
            assert!(!mistakes.is_empty(), "{source}");
            continue;
        }
        assert!(mistakes.is_empty(), "{source}\n{mistakes:?}");
        let mut expected = String::new();
        for n in -3..=12i64 {
            let found = whens
                .iter()
                .position(|a| a.iter().any(|(l, h)| *l <= n && n <= *h));
            match found {
                Some(i) => expected.push_str(&format!("{i}\n")),
                None => expected.push_str("or\n"),
            }
        }
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Random goblins as keys (decision 173): items given, removed and goblins destroyed at
/// random must leave the keys a model in Rust says, in the order added.
#[test]
fn random_module_keys_leave_with_their_module() {
    let mut random = Random(0x6e75_0b1e_0022_0002);
    for _ in 0..60 {
        let mut source =
            String::from("module G {\n    \n        int id: 0;\n    \n}\nArray(int) loot: [];\n");
        for i in 0..5 {
            source.push_str(&format!("G g{i}: new G {{ id: {i} }};\n"));
        }
        let mut model: Vec<(usize, i64)> = Vec::new();
        let mut alive = [true; 5];
        for step in 0..20 {
            let g = random.below(5);
            match random.below(4) {
                0 | 1 if alive[g] => {
                    let v = step as i64;
                    source.push_str(&format!("loot[g{g}]: {v};\n"));
                    match model.iter_mut().find(|(k, _)| *k == g) {
                        Some(item) => item.1 = v,
                        None => model.push((g, v)),
                    }
                }
                2 if alive[g] => {
                    source.push_str(&format!("loot.remove(key: g{g});\n"));
                    model.retain(|(k, _)| *k != g);
                }
                3 if alive[g] => {
                    source.push_str(&format!("destroy g{g};\n"));
                    alive[g] = false;
                    model.retain(|(k, _)| *k != g);
                }
                _ => {}
            }
        }
        source.push_str(
            "loop (G g, int v in loot) {\n    print(g.id, v);\n}\nprint(loot.count());\nend\n",
        );
        let mut expected = String::new();
        for (k, v) in &model {
            expected.push_str(&format!("{k} {v}\n"));
        }
        expected.push_str(&format!("{}\n", model.len()));
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Random modules with random fields saved and read back (decision 172) must print the same
/// values, but for fields holding other modules, which come back as nothing.
#[test]
fn random_saved_modules_come_back_the_same() {
    let mut random = Random(0x5a7e_d00d_0022_0003);
    const FIELDS: &[(&str, &[&str])] = &[
        ("int", &["0", "-7", "123456"]),
        ("float", &["0.5", "-2.25", "3"]),
        ("string", &["\"\"", "\"a b\"", "\"é\\\"q\""]),
        ("bool", &["true", "false"]),
        ("Vector3", &["[1, 2, 3]", "[0, -1.5, 2]"]),
        ("Array(int)", &["[]", "[1, 2, 3]", "[\"a\": 1, \"b\": 2]"]),
        ("Mood", &["Mood.Calm", "Mood.Angry"]),
    ];
    for _ in 0..60 {
        let mut has = String::new();
        let mut given = Vec::new();
        let mut shown = Vec::new();
        for i in 0..1 + random.below(6) {
            let (ty, values) = FIELDS[random.below(FIELDS.len())];
            let start = values[random.below(values.len())];
            let value = values[random.below(values.len())];
            has.push_str(&format!("        {ty} f{i}: {start};\n"));
            given.push(format!("f{i}: {value}"));
            shown.push(format!("m.f{i}"));
        }
        let source = format!(
            "state Mood = [Calm, Angry];\nmodule M {{\n    \n{has}        M other: nothing;\n    \n}}\n\
             M m: new M {{ {} }};\nm.other: m;\nprint({});\nSave.write(\"m\", m);\nm: Save.read(\"m\");\n\
             print({});\nprint(m.other);\nend\n",
            given.join(", "),
            shown.join(", "),
            shown.join(", ")
        );
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        let printed = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = printed.lines().collect();
        assert_eq!(lines.len(), 3, "{source}\n{printed}");
        assert_eq!(lines[0], lines[1], "{source}");
        assert_eq!(lines[2], "nothing", "{source}");
    }
}

/// Random goblins sending events and destroyed by their own code or another's (0.22.1): every
/// event sent before a goblin went is heard, in the order sent, with the goblin still whole,
/// before its `exit`; as a model says.
#[test]
fn random_last_events_are_heard_before_destroy() {
    let mut random = Random(0x6e75_0b1e_0022_0101);
    for _ in 0..40 {
        let mut source = String::from(
            "state Mood = [Calm];\nevent Note(G who, int n);\n\
             module G {\n    \n        int id: 0;\n        state: Mood.Calm;\n    \n    event Ping(int n);\n\
             \x20   method act(int k, bool die) {\n        loop (int i in 1..k) {\n            \
             is i % 2 == 0? then {\n                send Ping(i);\n            } or {\n                \
             send Note(self, i);\n            }\n        }\n        is die? then {\n            \
             destroy self;\n        }\n        print(\"done \" + id);\n    }\n\
             \x20   exit Calm {\n        print(\"exit \" + id);\n    }\n}\n\
             module Hunter {\n    method kill(G g, int n) {\n        send Note(g, n);\n        \
             destroy g;\n        print(\"hunter \" + (g == nothing));\n    }\n}\n\
             method onNote(G who, int n) {\n    print(\"note \" + who.id + \" \" + n);\n}\n\
             method onPing(int n) {\n    print(\"ping \" + n);\n}\n\
             link Note: onNote;\nHunter h: new Hunter;\n",
        );
        for i in 0..4 {
            source.push_str(&format!(
                "G g{i}: new G {{ id: {i} }};\nlink g{i}.Ping: onPing;\n"
            ));
        }
        let mut expected = String::new();
        let mut alive = [true; 4];
        for _ in 0..8 {
            let g = random.below(4);
            if !alive[g] {
                continue;
            }
            if random.below(3) == 0 {
                let n = random.below(9);
                source.push_str(&format!("h.kill(g{g}, {n});\n"));
                expected.push_str(&format!("note {g} {n}\nexit {g}\nhunter true\n"));
                alive[g] = false;
                continue;
            }
            let k = 1 + random.below(4);
            let die = random.below(2) == 0;
            source.push_str(&format!("g{g}.act({k}, {die});\n"));
            let mut heard = String::new();
            for i in 1..=k {
                if i % 2 == 0 {
                    heard.push_str(&format!("ping {i}\n"));
                } else {
                    heard.push_str(&format!("note {g} {i}\n"));
                }
            }
            if die {
                expected.push_str(&heard);
                expected.push_str(&format!("exit {g}\n"));
                alive[g] = false;
            } else {
                expected.push_str(&format!("done {g}\n"));
                expected.push_str(&heard);
            }
        }
        source.push_str("end\n");
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Random modules built on one another from one root, each giving `n` a new starting value
/// written short (`n: 7;`) or not, made from blueprints picked from an `Array(Blueprint(M0))`: each must
/// have the `n` of the nearest module up its chain that gives one, as a model in Rust says, and
/// `is m like` must answer for the blueprint it was made from (decision 175 and 176).
#[test]
fn random_blueprints_make_modules_with_their_nearest_starting_values() {
    let mut random = Random(0x0023_0000_c0de_0175);
    for _ in 0..40 {
        let count = 2 + random.below(7);
        let parents: Vec<Option<usize>> = (0..count)
            .map(|i| (i > 0).then(|| random.below(i)))
            .collect();
        let gives: Vec<Option<usize>> = (0..count)
            .map(|i| (i == 0 || random.below(2) == 0).then(|| 10 + random.below(90)))
            .collect();
        let mut source = String::new();
        for (i, parent) in parents.iter().enumerate() {
            match (parent, gives[i]) {
                (None, n) => {
                    source.push_str(&format!("module M0 {{ int n: {}; }}\n", n.unwrap_or(1)))
                }
                (Some(p), Some(n)) => {
                    source.push_str(&format!("module M{i} like M{p} {{ n: {n}; }}\n"))
                }
                (Some(p), None) => source.push_str(&format!("module M{i} like M{p} {{ }}\n")),
            }
        }
        let all: Vec<String> = (0..count).map(|i| format!("M{i}")).collect();
        source.push_str(&format!(
            "Array(Blueprint(M0)) blueprints: [{}];\n",
            all.join(", ")
        ));
        let nearest = |mut a: usize| loop {
            if let Some(n) = gives[a] {
                return n;
            }
            a = parents[a].expect("the root gives n");
        };
        let mut expected = String::new();
        for _ in 0..count * 2 {
            let pick = random.below(count);
            source.push_str(&format!(
                "M0 m: new blueprints[{pick}];\nprint(m.n);\nprint(m like M{pick});\n"
            ));
            expected.push_str(&format!("{}\ntrue\n", nearest(pick)));
        }
        source.push_str("end\n");
        // One variable per pick: wrap each in a block of its own.
        let source = fix_blocks(&source.replace("M0 m: new", "loop 1 {\nM0 m: new"));
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");
    }
}

/// Closes each `loop 1 {` opened before a `print(m like …)` line, after that line.
fn fix_blocks(source: &str) -> String {
    let mut out = String::new();
    for line in source.lines() {
        out.push_str(line);
        out.push('\n');
        if line.starts_with("print(m like M") {
            out.push_str("}\n");
        }
    }
    out
}

/// What a number's pattern in text gives (decision 180), as a small model: the sign first, the
/// whole part filled with zeros, decimals rounded as Rust rounds them (as Luau's `%.Nf` does),
/// then spaces in front to the width.
fn pattern_model(n: f64, plus: bool, zeros: usize, width: usize, decimals: usize) -> String {
    let mut digits = format!("{:.*}", decimals, n.abs());
    let minus = n < 0.0 && digits.chars().any(|c| c != '0' && c != '.');
    let whole = digits.find('.').unwrap_or(digits.len());
    if whole < zeros {
        digits = "0".repeat(zeros - whole) + &digits;
    }
    let sign = if minus {
        "-"
    } else if plus {
        "+"
    } else {
        ""
    };
    format!("{:>width$}", format!("{sign}{digits}"))
}

/// Random numbers with random patterns (`"{x:+000.00}"`) print what the model says, and
/// random broken patterns are plain mistakes.
#[test]
fn random_number_patterns_show_as_a_model_says() {
    let mut random = Random(0x0a77_e125_0025_0001);
    for _ in 0..40 {
        let mut source = String::new();
        let mut want = String::new();
        for _ in 0..30 {
            let float = random.below(2) == 0;
            // Quarters only, so a float's decimals are exact and round the same everywhere.
            let quarters = random.below(8001) as i64 - 4000;
            let n = if float {
                quarters as f64 / 4.0
            } else {
                quarters as f64
            };
            let plus = random.below(3) == 0;
            let (zeros, width) = if random.below(2) == 0 {
                (1 + random.below(6), 0)
            } else {
                (0, 1 + random.below(9))
            };
            let decimals = if random.below(2) == 0 {
                None
            } else {
                Some(1 + random.below(4))
            };
            let mut pattern = String::new();
            if plus {
                pattern.push('+');
            }
            if zeros > 0 {
                pattern.push_str(&"0".repeat(zeros));
            } else {
                pattern.push_str(&width.to_string());
            }
            if let Some(d) = decimals {
                pattern.push('.');
                pattern.push_str(&"0".repeat(d));
            }
            let value = if float {
                format!("{n:?}")
            } else {
                format!("{}", n as i64)
            };
            let value = if value.starts_with('-') {
                format!("({value})")
            } else {
                value
            };
            source.push_str(&format!("print(\"[{{{value}:{pattern}}}]\");\n"));
            let shown = pattern_model(n, plus, zeros.max(1), width, decimals.unwrap_or(0));
            want.push_str(&format!("[{shown}]\n"));
        }
        source.push_str("end\n");
        let luau = cas::translate(&source).unwrap_or_else(|m| panic!("{source}\n{m:?}"));
        let mut out = Vec::new();
        let program = cas::project::Translated {
            ready: Vec::new(),
            chunks: vec![luau],
            several: false,
            order: vec![0],
            tests: Vec::new(),
            renamed: Vec::new(),
            debug: None,
            shape: None,
            host_modules: None,
        };
        cas::run::run_translated(
            &program,
            &mut out,
            &mut |_| {},
            CLOCK,
            &cas::run::Saves::Memory,
        )
        .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), want, "{source}");
    }
    // Broken patterns: each a mistake, never a crash.
    const BITS: &[&str] = &[
        "0", "1", "9", ".", "+", "-", "#", ",", "a", " ", ":", "?", "\"",
    ];
    for _ in 0..400 {
        let count = random.below(7);
        let pattern: String = (0..count).map(|_| BITS[random.below(BITS.len())]).collect();
        check_never_panics(&format!("int x: 7;\nprint(\"{{x:{pattern}}}\");\nend\n"));
    }
}

/// Random modules that take types, used right and wrong, never crash the translator, and what
/// it writes runs or stops plainly.
#[test]
fn random_typed_modules_never_crash() {
    const LINES: &[&str] = &[
        "module Bullet { int speed: 3; }",
        "module Card { int cost: 1; }",
        "module Imp like Card { }",
        "ability Hittable { method hit(); }",
        "module Crate can Hittable { method hit() { print(\"hit\"); } }",
        "module Pool(T) { Array(T) free: []; method add(T t) { free.add(t); } method T last() { return free.last(); } }",
        "module Pair(K, V) { K k: nothing; V v: nothing; }",
        "module Deck(T like Card) { Array(T) cards: []; method int total() { int s: 0; loop (T c in cards) { s +: c.cost; } return s; } }",
        "module Hits(T can Hittable) { method go(T t) { t.hit(); } }",
        "module Stack(T) like Pool(T) { method T top() { return free.last(); } }",
        "module Grow(T) { Grow(Array(T)) g: nothing; }",
        "module Bad(T like Hittable) { }",
        "Pool(Bullet) p: new Pool;",
        "Pool(int) q: new Pool;",
        "Pool p2: new Pool;",
        "print(new Pool);",
        "Pool(Bulet) p3: new Pool;",
        "Deck(Imp) d: new Deck { cards: [new Imp] };",
        "Deck(Crate) d2: new Deck;",
        "Hits(Crate) h: new Hits;",
        "Pair(string, Card) pr: new Pair;",
        "Stack(string) s: new Stack;",
        "Grow(int) g: new Grow;",
        "p.add(new Bullet);",
        "q.add(4);",
        "q.add(\"x\");",
        "print(p, q);",
        "print(d.total());",
        "h.go(new Crate);",
        "s.add(\"a\"); print(s.top());",
        "Array(Pool(int)) ps: [new Pool];",
        "Pool(Bullet) p4: new Pool(Bullet);",
        "Card(int) c: new Card;",
        "module Up like Pool(Bullet) { }",
        "Up u: new Up;",
    ];
    let mut random = Random(0x7e9e_0025_0000_0002);
    for _ in 0..300 {
        let count = 1 + random.below(10);
        let mut source: String = (0..count)
            .map(|_| LINES[random.below(LINES.len())])
            .collect::<Vec<_>>()
            .join("\n");
        source.push_str("\nend\n");
        check_never_panics(&source);
    }
}

/// Random games with random libraries (some using each other, some missing, some without
/// `main.cas`, some clashing with a file) never crash, and every mistake names a file that's
/// there.
#[test]
fn random_libraries_never_crash() {
    const LINES: &[&str] = &[
        "import A from \"ka\";",
        "import all from \"kb\";",
        "import B, A from \"kb\";",
        "import nope from \"ka\";",
        "import x from \"missing-kit\";",
        "import P from \"parts/p\";",
        "import G from \"game\";",
        "import A from \"libraries/ka/main\";",
        "export module A { method go() { print(\"a\"); } }",
        "export module B { }",
        "export module P { }",
        "module Hidden { }",
        "strict;",
        "print(\"top\");",
        "A a: new A; a.go();",
    ];
    let mut random = Random(0x11b2_a21e_0025_0003);
    for _ in 0..300 {
        let mut files = cas::project::InMemory::default();
        let text_of = |random: &mut Random| {
            let lines = random.below(5);
            let mut text: String = (0..lines)
                .map(|_| LINES[random.below(LINES.len())])
                .collect::<Vec<_>>()
                .join("\n");
            text.push_str("\nend\n");
            text
        };
        let main = text_of(&mut random);
        for name in [
            "libraries/ka/main",
            "libraries/kb/main",
            "libraries/kb/parts/p",
            "libraries/kc/other",
            "ka",
            "parts/p",
            "game",
        ] {
            if random.below(2) == 0 {
                files.files.insert(name.to_string(), text_of(&mut random));
            }
        }
        let host = cas::project::Host {
            library: if random.below(2) == 0 {
                "game".into()
            } else {
                String::new()
            },
            fields: Vec::new(),
        };
        let built =
            cas::project::translate_hosted("main.cas", "main", &main, &mut files, false, &host);
        if let Err(mistakes) = built.result {
            assert!(!mistakes.is_empty());
            for m in &mistakes {
                assert!(m.pos.file < built.names.len(), "{main:?}: {m:?}");
                assert!(m.pos.line >= 1, "{m:?}");
                assert!(!m.message.is_empty());
            }
        }
    }
}

/// Runs a program that must run, and gives back the numbers it printed, line by line.
fn printed_numbers(source: &str) -> Vec<Vec<f64>> {
    let mut out = Vec::new();
    if let Err(stop) = cas::run::run(source, &mut out, CLOCK) {
        panic!("{source}\n{stop:?}");
    }
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|line| {
            line.split([' ', ',', '[', ']'])
                .filter(|n| !n.is_empty())
                .map(|n| n.parse().unwrap_or_else(|_| panic!("{n}\n{source}")))
                .collect()
        })
        .collect()
}

/// The maths extras at random numbers (0.26): `Maths.deltaAngle` always from -180 to 180 and
/// the same direction as the turn it measures; `Maths.moveTowardsAngle` never further from its
/// target; `Maths.smoothStep` always from 0 to 1, 0 at the start and 1 at the end; and
/// `Maths.bezier` starting at its start and ending at its end, for numbers and vectors.
#[test]
fn random_angles_steps_and_curves_stay_in_bounds() {
    let mut random = Random(0x0a26_1e50_0000_0026);
    let number = |random: &mut Random| (random.below(2_000_001) as f64 - 1_000_000.0) / 977.0;
    for _ in 0..20 {
        let mut source = String::new();
        let mut cases = Vec::new();
        for _ in 0..30 {
            let (a, b, c, d) = (
                number(&mut random),
                number(&mut random),
                number(&mut random),
                number(&mut random),
            );
            let step = random.below(400) as f64 / 3.0;
            let t = random.below(3001) as f64 / 1000.0 - 1.0;
            source.push_str(&format!(
                "print(Maths.deltaAngle({a:.6}, {b:.6}), Maths.deltaAngle(Maths.moveTowardsAngle({a:.6}, {b:.6}, {step:.6}), {b:.6}));\n\
                 print(Maths.smoothStep({a:.6}, {b:.6}, {c:.6}), Maths.smoothStep({a:.6}, {b:.6}, {a:.6}), Maths.smoothStep({a:.6}, {b:.6}, {b:.6}));\n\
                 print(Maths.bezier({a:.6}, {c:.6}, {b:.6}, 0), Maths.bezier({a:.6}, {c:.6}, {b:.6}, 1), Maths.bezier({a:.6}, {c:.6}, {d:.6}, {b:.6}, 0), Maths.bezier({a:.6}, {c:.6}, {d:.6}, {b:.6}, 1), Maths.bezier({a:.6}, {c:.6}, {b:.6}, {t:.3}));\n\
                 Vector2 p{i}: [{a:.6}, {b:.6}];\nVector2 q{i}: [{c:.6}, {d:.6}];\n\
                 print(Maths.bezier(p{i}, q{i}, [0, 1], q{i}, 0), Maths.bezier(p{i}, q{i}, [0, 1], q{i}, 1));\n",
                i = cases.len()
            ));
            let round = |n: f64| format!("{n:.6}").parse::<f64>().unwrap();
            cases.push((round(a), round(b), round(c), round(d)));
        }
        source.push_str("end\n");
        let lines = printed_numbers(&source);
        assert_eq!(lines.len(), 4 * cases.len(), "{source}");
        for (i, &(a, b, c, d)) in cases.iter().enumerate() {
            let near = |x: f64, y: f64| (x - y).abs() <= 1e-6 * (1.0 + x.abs().max(y.abs()));
            let turn = &lines[4 * i];
            assert!((-180.0..=180.0).contains(&turn[0]), "{turn:?}\n{source}");
            let landed = (a + turn[0] - b).rem_euclid(360.0);
            assert!(!(1e-6..=360.0 - 1e-6).contains(&landed), "{a} {b} {turn:?}");
            assert!(turn[1].abs() <= turn[0].abs() + 1e-9, "{a} {b} {turn:?}");
            let smooth = &lines[4 * i + 1];
            assert!((0.0..=1.0).contains(&smooth[0]), "{smooth:?}\n{source}");
            if a != b {
                assert_eq!((smooth[1], smooth[2]), (0.0, 1.0), "{a} {b}");
            }
            let curve = &lines[4 * i + 2];
            assert!(near(curve[0], a) && near(curve[1], b), "{curve:?} {a} {b}");
            assert!(near(curve[2], a) && near(curve[3], b), "{curve:?} {a} {b}");
            let vectors = &lines[4 * i + 3];
            assert!(near(vectors[0], a) && near(vectors[1], b), "{vectors:?}");
            assert!(near(vectors[2], c) && near(vectors[3], d), "{vectors:?}");
        }
    }
}

/// A game's own generators from random seeds (0.26): two from the same seed give the same
/// numbers, whatever the shared `Random` does between them; whole numbers stay in their range;
/// and a generator's numbers aren't the shared ones' from the same seed.
#[test]
fn random_own_generators_repeat_and_stand_apart() {
    let mut random = Random(0x5eed_0000_0026_0001);
    for _ in 0..20 {
        let seed = random.below(2_000_000) as i64 - 1_000_000;
        let (low, high) = (
            random.below(50) as i64 - 25,
            25 + random.below(1_000_000) as i64,
        );
        let mut source = format!(
            "Random first: {seed};\nRandom second: {seed};\nRandom.seed({seed});\n\
             Array(int) shared: [];\nloop 12 {{ shared.add(Random.int({low}, {high})); }}\n"
        );
        for _ in 0..12 {
            let call = match random.below(4) {
                0 => format!("int({low}, {high})"),
                1 => "float()".to_string(),
                2 => format!("range({low}, {high})"),
                _ => "chance(0.5)".to_string(),
            };
            source.push_str(&format!(
                "print(first.{call});\nfloat noise{}: Random.float();\nprint(second.{call});\n",
                random.next()
            ));
        }
        source.push_str(&format!(
            "Array(int) own: [];\nloop 12 {{ own.add(first.int({low}, {high})); }}\n\
             bool alike: true;\nloop (key k, int n in own) {{ is shared[k] != n? then {{ alike: false; }} }}\n\
             print(alike);\nend\n"
        ));
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        let out = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 25, "{source}\n{out}");
        for pair in lines[..24].chunks(2) {
            assert_eq!(pair[0], pair[1], "{source}\n{out}");
            if let Ok(n) = pair[0].parse::<i64>() {
                assert!((low..=high).contains(&n), "{n}\n{source}");
            }
        }
        assert_eq!(lines[24], "false", "{source}\n{out}");
    }
}

/// Options written without their state's name (0.27): random states, and random uses of
/// their options in every place Cas knows the state, each written short or in full at
/// random. Every mix must print exactly what the program written all in full prints. Random
/// broken uses (options the state doesn't have, groups, places that can't tell the state)
/// must be plain mistakes, never a crash.
#[test]
fn random_bare_options_mean_the_full_ones() {
    let mut random = Random(0xba2e_0b71_0000_0027);
    for _ in 0..80 {
        let mut paths = Vec::new();
        let options = random_options(&mut random, "", 0, &mut paths);
        let values: Vec<String> = leaves(&paths).into_iter().cloned().collect();
        let groups: Vec<String> = paths
            .iter()
            .filter(|p| !values.contains(p))
            .cloned()
            .collect();
        // Each use, with `{}` where the option goes and whether it's a group (after `in`).
        let mut uses: Vec<(String, String, bool)> = Vec::new();
        for _ in 0..12 {
            let v = values[random.below(values.len())].clone();
            let (shape, option, group) = match random.below(10) {
                0 => ("s: {};\nprint(s);", v, false),
                1 => ("print(s == {});", v, false),
                2 => ("print({} != s);", v, false),
                3 if !groups.is_empty() => (
                    "print(s in {});",
                    groups[random.below(groups.len())].clone(),
                    true,
                ),
                3 => ("print(s in {});", v, true),
                4 => ("print(give({}));", v, false),
                5 => ("list.add({});\nprint(list);", v, false),
                6 => ("s: either list.count() > 2? {} or s;\nprint(s);", v, false),
                7 => ("g.set({});\nprint(g.state);", v, false),
                8 => ("b: { held: {} };\nprint(b.held);", v, false),
                _ => ("s: same(s) ?? {};\nprint(s);", v, false),
            };
            uses.push((shape.to_string(), option, group));
        }
        let first = &values[0];
        let program = |short: &dyn Fn(usize) -> bool| {
            let written = |i: usize, path: &str| {
                if short(i) {
                    path.to_string()
                } else {
                    format!("S.{path}")
                }
            };
            let mut source = format!(
                "state S = [{options}];\ndata Box {{ S held; }}\n\
                 method S give(S x) {{ return x; }}\n\
                 method S same(S x) {{ return x; }}\n\
                 module G {{\n    state: S.{first};\n    \
                 method set(S to) {{ state: to; }}\n}}\n\
                 S s: {};\nArray(S) list: [{}];\nG g: new G;\nBox b: {{ held: {} }};\n",
                written(1000, first),
                written(1001, first),
                written(1002, first)
            );
            for (i, (shape, option, _)) in uses.iter().enumerate() {
                source.push_str(&shape.replace("{}", &written(i, option)));
                source.push('\n');
            }
            source.push_str("end\n");
            source
        };
        let full = program(&|_| false);
        let mut expected = Vec::new();
        if let Err(stop) = cas::run::run(&full, &mut expected, CLOCK) {
            panic!("{full}\n{stop:?}");
        }
        let coin: Vec<bool> = (0..1003).map(|_| random.below(2) == 0).collect();
        let mixed = program(&|i| coin[i]);
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&mixed, &mut out, CLOCK) {
            panic!("{mixed}\n{stop:?}");
        }
        assert_eq!(
            String::from_utf8(out).unwrap(),
            String::from_utf8(expected).unwrap(),
            "{mixed}"
        );
        // Broken: a name no option has, a group where a value goes, an inner option without
        // its outer one, and an option where nothing says the state.
        let inner = paths.iter().find(|p| p.contains('.'));
        let mut broken = vec![
            "s: Nope;".to_string(),
            format!("print({first});"),
            format!("Array loose: [{first}];"),
            format!("s: {first}x;"),
        ];
        if let Some(group) = groups.first() {
            broken.push(format!("s: {group};"));
            broken.push(format!("print(s == {group});"));
        }
        if let Some(inner) = inner {
            broken.push(format!("s: {};", inner.rsplit('.').next().unwrap()));
        }
        let pick = &broken[random.below(broken.len())];
        let source = mixed.replace("end\n", &format!("{pick}\nend\n"));
        let found = cas::check(&source);
        assert!(!found.is_empty(), "{source}");
        check_never_panics(&source);
    }
}

/// Fields written straight in a module (0.28), at random places among its methods, `init` and
/// events, a few static and a few given with `new`: each field starts from the one written
/// before it, `init` sees them all, and what's printed is what a model in Rust says. A loose
/// line of code or an old `has { }` put in at a random place is always one plain mistake.
#[test]
fn random_fields_anywhere_in_a_module_start_as_a_model_says() {
    let mut random = Random(0x0028_f1e1_d500_0193);
    for _ in 0..60 {
        let count = 1 + random.below(8);
        let first = random.below(50) as i64;
        let fields: Vec<String> = (0..count)
            .map(|i| match i {
                0 => format!("int f0: {first};"),
                _ => format!("int f{i}: f{} + {i};", i - 1),
            })
            .collect();
        let statics = random.below(3);
        let mut others: Vec<String> = (0..statics)
            .map(|k| format!("static int s{k}: {};", 7 * (k + 1)))
            .collect();
        let shown: Vec<String> = (0..count).map(|i| format!("{{f{i}}}")).collect();
        others.push(format!("init {{ print(\"{}\"); }}", shown.join(" ")));
        let methods = 1 + random.below(3);
        let asked: Vec<usize> = (0..methods).map(|_| random.below(count)).collect();
        for (j, k) in asked.iter().enumerate() {
            others.push(format!("method int m{j}() {{ return f{k}; }}"));
        }
        others.push("event Ping();".to_string());
        // Fields stay in their order, as do the others; the two are shuffled together.
        let (mut f, mut o) = (fields.iter().peekable(), others.iter().peekable());
        let mut body: Vec<&String> = Vec::new();
        while f.peek().is_some() || o.peek().is_some() {
            let take_field = match (f.peek(), o.peek()) {
                (Some(_), None) => true,
                (None, _) => false,
                _ => random.below(2) == 0,
            };
            body.push(if take_field { f.next() } else { o.next() }.unwrap());
        }
        let module: String = body.iter().map(|l| format!("    {l}\n")).collect();
        // Sometimes one field is given with `new`, and those after it start from it.
        let given = (random.below(2) == 0).then(|| random.below(count));
        let mut values: Vec<i64> = Vec::new();
        for i in 0..count {
            let v = match (i, given) {
                (_, Some(g)) if g == i => 1000,
                (0, _) => first,
                _ => values[i - 1] + i as i64,
            };
            values.push(v);
        }
        let made = match given {
            Some(g) => format!("new M {{ f{g}: 1000 }}"),
            None => "new M".to_string(),
        };
        let mut source = format!("module M {{\n{module}}}\nM m: {made};\n");
        let mut expected = values
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(" ")
            + "\n";
        for (j, k) in asked.iter().enumerate() {
            source.push_str(&format!("print(m.m{j}());\n"));
            expected.push_str(&format!("{}\n", values[*k]));
        }
        for k in 0..statics {
            source.push_str(&format!("print(M.s{k});\n"));
            expected.push_str(&format!("{}\n", 7 * (k + 1)));
        }
        source.push_str("end\n");
        let mut out = Vec::new();
        if let Err(stop) = cas::run::run(&source, &mut out, CLOCK) {
            panic!("{source}\n{stop:?}");
        }
        assert_eq!(String::from_utf8(out).unwrap(), expected, "{source}");

        // The same module with a loose line or an old `has` put in somewhere.
        let (wrong, says) = match random.below(4) {
            0 => ("print(\"made\");", "is code straight inside the module"),
            1 => ("f0 +: 1;", "is code straight inside the module"),
            2 => ("has { int z: 1; }", "with no `has { }` around them"),
            _ => ("zz: 1;", "needs its type"),
        };
        let mut lines: Vec<String> = body.iter().map(|l| format!("    {l}")).collect();
        let at = random.below(lines.len() + 1);
        lines.insert(at, format!("    {wrong}"));
        let broken = format!("module M {{\n{}\n}}\nM m: new M;\nend\n", lines.join("\n"));
        let found = cas::check(&broken);
        assert_eq!(found.len(), 1, "{broken}\n{found:?}");
        assert!(found[0].message.contains(says), "{broken}\n{found:?}");
        assert_eq!(found[0].pos.line, at + 2, "{broken}\n{found:?}");
    }
}

/// Every program in `tests/run` (0.29), changed at random in ways that mean nothing: a
/// `--[[ … ]]` put between some of the tokens on a line, some `--` comments written as
/// `--[[ … ]]` (two in a row as one over both lines), and some texts in double quotes
/// written in single quotes. Each must print exactly what it printed before, problems and
/// their lines too. And random pieces of comments and quotes put anywhere never crash Cas.
#[test]
fn random_block_comments_and_single_quotes_change_nothing() {
    let mut random = Random(0x0029_c033_e475_0029);
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/run");
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "cas"))
        .collect();
    files.sort();
    let printed = |source: &str| {
        let clock = cas::run::Clock::fixed(0.25, Some(2000));
        let mut out = Vec::new();
        let result = cas::run::run(source, &mut out, clock);
        let stop = match result {
            Ok(()) => String::new(),
            Err(stop) => cas::run::report("program.cas", &stop),
        };
        (String::from_utf8(out).unwrap(), stop)
    };
    let mut changed = 0;
    for path in files {
        let source = fs::read_to_string(&path).unwrap();
        // Programs with clocks of their own, or that run in real time, are left out.
        if source.starts_with("-- cas run") || source.contains("quit") {
            continue;
        }
        let mut mistakes = cas::mistake::Mistakes::default();
        let (tokens, comments) = cas::lexer::lex_with_comments(&source, 0, &mut mistakes);
        let lines: Vec<Vec<char>> = source.lines().map(|l| l.chars().collect()).collect();
        // What goes in at each place (line, column), and what's swapped for what.
        let mut inserts: Vec<(usize, usize, String)> = Vec::new();
        let mut swaps: Vec<(usize, usize, char)> = Vec::new();
        for pair in tokens.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if a.last.line == b.pos.line && random.below(6) == 0 {
                inserts.push((b.pos.line, b.pos.column - 1, " --[[ x ]] ".to_string()));
            }
        }
        for t in &tokens {
            let written = &lines[t.pos.line - 1][t.pos.column - 1..t.last.column];
            let plain = written.first() == Some(&'"')
                && !written.contains(&'\'')
                && matches!(
                    t.kind,
                    cas::token::Kind::Text(_) | cas::token::Kind::Template(_)
                );
            if plain && random.below(2) == 0 {
                swaps.push((t.pos.line, t.pos.column - 1, '\''));
                swaps.push((t.last.line, t.last.column - 1, '\''));
            }
        }
        let mut c = 0;
        while c < comments.len() {
            let comment = comments[c];
            let text: String = lines[comment.pos.line - 1][comment.pos.column - 1..]
                .iter()
                .collect();
            let plain = !comment.block && !text.contains("]]") && !text.starts_with("--[");
            if plain && random.below(3) == 0 {
                // `-- a` becomes `--[[ a`, closed at the end of its line or the next one's.
                let next = comments.get(c + 1).filter(|n| {
                    let t: String = lines[n.pos.line - 1][n.pos.column - 1..].iter().collect();
                    n.pos.line == comment.pos.line + 1
                        && n.pos.column == 1
                        && !n.block
                        && !t.contains("]]")
                });
                inserts.push((comment.pos.line, comment.pos.column + 1, "[[".to_string()));
                let closes = next.map_or(comment.pos.line, |n| n.pos.line);
                let end = lines[closes - 1].len();
                inserts.push((closes, end, " ]]".to_string()));
                c += if next.is_some() { 2 } else { 1 };
            } else {
                c += 1;
            }
        }
        if inserts.is_empty() && swaps.is_empty() {
            continue;
        }
        let mut with = String::new();
        for (n, line) in lines.iter().enumerate() {
            let number = n + 1;
            for (column, ch) in line.iter().enumerate().chain([(line.len(), &'\n')]) {
                for (_, _, text) in inserts
                    .iter()
                    .filter(|(l, c, _)| *l == number && *c == column)
                {
                    with.push_str(text);
                }
                let swapped = swaps
                    .iter()
                    .find(|(l, c, _)| *l == number && *c == column)
                    .map(|s| s.2);
                with.push(swapped.unwrap_or(*ch));
            }
        }
        changed += 1;
        assert_eq!(
            printed(&with),
            printed(&source),
            "{} with comments and quotes changed:\n{with}",
            path.display()
        );
    }
    assert!(changed > 150, "only {changed} programs were changed");

    // Pieces of comments and quotes anywhere: never a crash.
    let pieces = [
        "--[[",
        "]]",
        "--[[ a\nb ]]",
        "'",
        "\"",
        "'{x}'",
        "\\'",
        "--",
        "\n",
        "x",
        "{",
        "}",
        "print(",
        ");",
        "end",
        " ",
        "-",
        "[[",
        "--[==[",
        "'{'a'}'",
    ];
    for _ in 0..2000 {
        let mut source = String::new();
        for _ in 0..random.below(30) {
            source.push_str(pieces[random.below(pieces.len())]);
        }
        let _ = cas::check(&source);
        let _ = cas::format::format(&source);
    }
}

/// Random maths on vectors with `nothing` in a part (`at.y: maybe;`), each in a method of its
/// own (0.32): every one stops with Cas's own message naming the part, never Luau's own
/// ("attempt to perform arithmetic on nil"), and the vectors without one still work.
#[test]
fn random_vector_maths_with_nothing_parts_stop_plainly() {
    // A vector written out (`[1, 2, 3]`) is an array until it meets a vector, so it only
    // comes second.
    const VECTORS3: &[&str] = &["v", "ok", "d.at", "(-ok)", "v", "[1, 2, 3]"];
    const VECTORS2: &[&str] = &["p", "q", "p", "[0, 1]"];
    const MATHS: &[&str] = &[
        "{a} + {b}",
        "{a} - {b}",
        "{a} * f",
        "f * {a}",
        "{a} / 2",
        "{a} / f",
        "-{a}",
        "{a}.length()",
        "{a}.normalized()",
        "{a}.dot({b})",
        "{a}.distanceTo({b})",
        "{a}.lerp({b}, 0.5)",
        "{a}.angleTo({b})",
        "{a}.moveTowards({b}, 0.5)",
        "{a}.reflect({b})",
        "{a} + {b} * f",
        "{a} - {b} * 2",
        "{a} + f * {b}",
        "sp.follow({a}, {b}, 0.1)",
        "Maths.bezier({a}, {b}, {a}, 0.5)",
        "Maths.bezier({a}, {b}, {b}, {a}, f)",
        "{a}.distanceSquared({b})",
        "{a}.lengthSquared()",
        "{a}.limitLength(2)",
        "{a}.planeProjection({b})",
        "Maths.snap({a}, 0.5)",
    ];
    const ONLY3: &[&str] = &[
        "{a}.cross({b})",
        "Rotation.lookAt({a}, {b})",
        "Rotation.lookAt({a}, {b}, {a})",
        "{a}.signedAngleTo({b}, {a})",
        "Rotation.around({a}, 90)",
        "Rotation.between({a}, {b})",
        "rot * {a}",
    ];
    const ONLY2: &[&str] = &[
        "{a}.rotated(90)",
        "{a}.perpendicular()",
        "{a}.signedAngleTo({b})",
    ];
    let mut random = Random(0x7e57_0032_0000_0010);
    let mut ran = 0;
    for _ in 0..400 {
        let mut source = String::from(
            "float maybe: nothing; float f: 1.5; Rotation rot: [0, 90, 0];\n\
             Vector3 v: [1, 2, 3]; v.y: maybe; Vector3 ok: [1, 1, 1];\n\
             Vector2 p: [1, 2]; p.x: maybe; Vector2 q: [3, 4];\n\
             Spring sp: 0.3;\nmodule D { Vector3 at: [0, 0, 0]; }\nD d: new D; d.at.z: maybe;\n",
        );
        let count = 1 + random.below(5);
        for m in 0..count {
            let three = random.below(2) == 0;
            let (from, extra) = if three {
                (VECTORS3, ONLY3)
            } else {
                (VECTORS2, ONLY2)
            };
            let all: Vec<&str> = MATHS.iter().chain(extra.iter()).copied().collect();
            let shape = all[random.below(all.len())];
            let maths = shape
                .replace("{a}", from[random.below(from.len() - 1)])
                .replace("{b}", from[random.below(from.len())]);
            let statement = match random.below(3) {
                0 if !maths.contains("follow") && !maths.contains("Rotation.") => {
                    let ty = if maths.contains("length()")
                        || maths.contains("Squared")
                        || maths.contains("signedAngleTo(")
                        || maths.contains("dot(")
                        || maths.contains("distanceTo(")
                        || maths.contains("angleTo(")
                    {
                        "float"
                    } else if three {
                        "Vector3"
                    } else {
                        "Vector2"
                    };
                    format!("{ty} r: {maths}; print(r);")
                }
                _ => format!("print({maths});"),
            };
            source.push_str(&format!("method m{m}() {{ {statement} }}\n"));
        }
        for m in 0..count {
            source.push_str(&format!("m{m}();\n"));
        }
        source.push_str("print(\"the end\");\nend\n");
        let luau = match cas::translate(&source) {
            Ok(luau) => luau,
            // A shape that doesn't fit its vectors (a Vector3 tool on a Vector2) is a mistake
            // found before running, and fine.
            Err(_) => continue,
        };
        ran_or_stopped_plainly(&source, &luau);
        ran += 1;
    }
    assert!(
        ran > 300,
        "only {ran} of 400 random programs had no mistakes"
    );
}
