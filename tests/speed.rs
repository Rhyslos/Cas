//! Cas 0.30 and 0.31 made programs faster without changing what they do (decisions 197 and
//! 198). These tests keep it that way.
//!
//! Times are too noisy to test on shared computers, so slowdowns are caught by counting
//! instead: the speed programs in `tests/speed` must be translated with no more calls to the
//! runtime's checking helpers than they have now. `tools/speed/speed.sh` times them.
//!
//! What a program does is checked by writing it both ways: with each check asked in the
//! program's own code, as Cas does now, and with each check a call to the runtime and every
//! loop copying its array, as Cas did before 0.30; and since 0.31, with every vector sum asking
//! the vector's size while running, every task its own new coroutine, and every event's links
//! copied before it's heard, as Cas did before 0.31; and since 0.32, with every loop through an
//! array calling `V.each`, `has(value: …)` and `remove(value: …)` comparing the general way, the
//! tools that take a rule copying their array, destroying looking through every array holding
//! the module, each `update` found through the calls it used, and whole numbers and text
//! compared the long way (`V.old_ways_032()`), as Cas did before 0.32. Every program in
//! `tests/run` written the old way must still print its `.out`, and random programs must print
//! exactly the same both ways.

use std::fs;
use std::path::Path;

use cas::run::{run_luau, Clock};

/// Frames of a quarter of a second, and never more than a few hundred, so every run ends.
const CLOCK: Clock = Clock {
    step: Some(0.25),
    frames: Some(400),
};

/// The checking helpers watched, and the most calls to each in each speed program's Luau.
/// `V.as_module(` counts only where it's called straight away, not after the quick question
/// that comes first (`if getmetatable(x) == C.Ball then x else V.as_module(…)`).
const MOST_CALLS: &[(&str, &[(&str, usize)])] = &[
    ("arithmetic", &[]),
    ("arrays", &[]),
    ("events", &[("V.m(", 1), ("V.guard(", 1)]),
    ("game", &[("V.m(", 4), ("V.whole(", 5), ("V.guard(", 1)]),
    ("json", &[("V.whole(", 2), ("V.each(", 0)]),
    ("methods", &[("V.whole(", 1), ("V.guard(", 3)]),
    ("mixed", &[("V.guard(", 1)]),
    ("movement", &[("V.m(", 2)]),
    ("states", &[("V.guard(", 1)]),
    ("timers", &[("V.m(", 1), ("V.guard(", 1)]),
    ("vectors", &[]),
];

const WATCHED: &[&str] = &[
    "V.n(",
    "V.m(",
    "V.whole(",
    "V.remainder(",
    "V.divide(",
    "V.as_module(",
    "V.guard(",
    // The general vector helpers, which ask a vector's size while running (0.31): a vector
    // whose size is known before running uses its size's own (`V.v3add`).
    "V.vadd(",
    "V.vsub(",
    "V.vmul(",
    "V.vdiv(",
    "V.vneg(",
    "V.length(",
    "V.normalized(",
    "V.distance(",
    "V.dot(",
    "V.vlerp(",
    "V.with(",
    // Loops read their arrays in the program's own code (0.32), and `has(value: …)` on an
    // array of numbers, text, options or modules compares them as they are.
    "V.each(",
    "V.grid_each(",
    "V.contains_value(",
    "V.remove_value(",
];

fn calls(luau: &str, helper: &str) -> usize {
    let all = luau.matches(helper).count();
    if helper == "V.as_module(" {
        return all - luau.matches("else V.as_module(").count();
    }
    all
}

#[test]
fn speed_programs_make_no_needless_calls() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/speed");
    let mut seen = 0;
    let mut wrong = Vec::new();
    for entry in fs::read_dir(&folder).expect("tests/speed is there") {
        let path = entry.expect("a file").path();
        if path.extension().is_none_or(|e| e != "cas") {
            continue;
        }
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let most = MOST_CALLS
            .iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| panic!("{name}.cas needs its line in MOST_CALLS"))
            .1;
        let source = fs::read_to_string(&path).unwrap();
        let luau = translate(&source, false).expect("the speed programs have no mistakes");
        for helper in WATCHED {
            let allowed = most
                .iter()
                .find(|(h, _)| h == helper)
                .map_or(0, |(_, n)| *n);
            let found = calls(&luau, helper);
            if found > allowed {
                wrong.push(format!(
                    "{name}.cas calls {helper}…) {found} times, but at most {allowed}"
                ));
            }
        }
        seen += 1;
    }
    assert_eq!(seen, MOST_CALLS.len(), "every speed program is counted");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A loop goes through an array without copying it, unless it's changed during the loop.
#[test]
fn loops_copy_only_arrays_changed_while_looping() {
    // A Windows checkout may end its lines with `\r\n`.
    let luau = include_str!("../src/luau/arrays.luau").replace("\r\n", "\n");
    let each = &luau[luau.find("function V.each(t)").expect("V.each is there")..];
    let each = &each[..each.find("\nend\n").expect("V.each ends")];
    let copies = each.matches("table.clone").count();
    assert_eq!(copies, 0, "V.each copies only through `changing`:\n{each}");
}

/// The part of a runtime file from `start` to the end of that function.
fn runtime_function(file: &str, start: &str) -> String {
    let all = file.replace("\r\n", "\n");
    let from = &all[all
        .find(start)
        .unwrap_or_else(|| panic!("{start} is there"))..];
    let end = from
        .find("\n\tend\n")
        .unwrap_or_else(|| panic!("{start} ends"));
    from[..end].to_string()
}

/// Hearing an event goes through its links without copying them, except the old way
/// (`V.copy_heard_links`, for the tests here): a list being heard is never changed (0.31).
#[test]
fn events_are_heard_without_copying_their_links() {
    let hear = runtime_function(
        include_str!("../src/luau/events.luau"),
        "local function hear(",
    );
    assert_eq!(hear.matches("table.move").count(), 1, "{hear}");
    assert!(hear.contains("if V.copy_heard_links then"), "{hear}");
}

/// A frame makes no new lists of modules with `update`, tweens or waiting code when nothing in
/// them has ended (0.31): `still_going` makes one only when it must.
#[test]
fn frames_make_no_new_lists_when_nothing_ended() {
    let time = include_str!("../src/luau/time.luau");
    let frame = runtime_function(time, "function frame(delta: number)");
    assert!(!frame.contains("local kept = {}"), "{frame}");
    assert!(!frame.contains("local sliding_now = {}"), "{frame}");
    assert!(frame.contains("if conds[1] ~= nil then"), "{frame}");
    let going = runtime_function(time, "local function still_going(");
    assert_eq!(going.matches("{}").count(), 1, "{going}");
}

/// Tasks that run to their end hand their coroutine on to the next task, and none is made for
/// each task, except for the debugger and the old way (`V.fresh_tasks`) (0.31).
#[test]
fn tasks_reuse_their_coroutines() {
    let start = runtime_function(include_str!("../src/luau/work.luau"), "function W.start(");
    assert!(start.contains("table.remove(spare)"), "{start}");
    assert_eq!(start.matches("coroutine.create(").count(), 2, "{start}");
    assert!(start.contains("if V.fresh_tasks then"), "{start}");
}

/// A program as Luau, written the old way (`old`) or the new. Writing the old way is one
/// switch for the whole process, so only one translation happens at a time.
/// The switches for the old way are one for the whole process: one test at a time uses them.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn translate(source: &str, old: bool) -> Result<String, Vec<cas::Mistake>> {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    translate_locked(source, old)
}

fn translate_locked(source: &str, old: bool) -> Result<String, Vec<cas::Mistake>> {
    cas::luau::write_checks_as_calls(old);
    let translated = cas::translate(source);
    cas::luau::write_checks_as_calls(false);
    translated
}

/// What a program prints, written the old way (`old`) or the new. The old way makes every
/// piece of the program native code too, as before 0.33 (`cas::luau::native_everywhere`), so
/// it's held from being translated to the end of its run.
fn printed(source: &str, old: bool) -> Option<String> {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    cas::luau::native_everywhere(old);
    let text = printed_locked(source, old);
    cas::luau::native_everywhere(false);
    text
}

fn printed_locked(source: &str, old: bool) -> Option<String> {
    let mut luau = translate_locked(source, old).ok()?;
    if old {
        let start = "local V = ...;";
        assert!(luau.starts_with(start), "{luau}");
        luau = luau.replacen(start, "local V = ...; V.copy_every_loop = true; V.fresh_tasks = true; V.copy_heard_links = true; V.old_ways_032();", 1);
    }
    let mut out = Vec::new();
    let result = run_luau(&luau, &mut out, CLOCK);
    let mut text = String::from_utf8_lossy(&out).to_string();
    if let Err(stop) = result {
        text.push_str(&format!(
            "(didn't run to its end)\n{}",
            cas::run::report("program.cas", &stop)
        ));
    }
    Some(text)
}

/// Every program in `tests/run`, written the old way, still prints its `.out`: so comparing
/// with the old way compares with what Cas did before.
#[test]
fn run_programs_print_the_same_written_the_old_way() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/run");
    let mut wrong = Vec::new();
    for entry in fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "cas") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        // Programs that want another clock are run by the suite; these compare both ways.
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let (Some(old), Some(new)) = (printed(&source, true), printed(&source, false)) else {
            continue;
        };
        if old != new {
            wrong.push(format!(
                "{name}\n--- old way ---\n{old}--- new way ---\n{new}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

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

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

const INTS: &[&str] = &[
    "nothing",
    "0",
    "1",
    "7",
    "-3",
    "9007199254740990",
    "9007199254740991",
    "-9007199254740991",
];
const FLOATS: &[&str] = &["nothing", "0.0", "1.5", "-2.25", "123456789.5"];
const BOOLS: &[&str] = &["nothing", "true", "false"];
const TEXTS: &[&str] = &["nothing", "\"\"", "\"ab\""];
const DIVISORS: &[&str] = &["1", "2", "7", "-3", "0.5", "a", "b", "f"];

const VECTORS3: &[&str] = &[
    "nothing",
    "[0, 0, 0]",
    "[1, 2, 3]",
    "[-0.5, 0.25, 9007199254740991]",
];
const VECTORS2: &[&str] = &["nothing", "[0, 0]", "[3, 4]", "[-1.5, 0.1]"];

/// One random statement with vectors, events or states (0.31): Vector3s `va` and `vb`, a
/// Vector2 `vc`, and the Box `x`, whose state changes run its `enter` and `exit` and whose
/// links hear `Poked`.
fn statement_031(random: &mut Random) -> String {
    match random.below(20) {
        0 => "va +: vb * f;".to_string(),
        1 => "va: va - vb * 2;".to_string(),
        2 => "va: 0.5 * vb + va;".to_string(),
        3 => "print(va, va.length(), va.normalized(), -va);".to_string(),
        4 => "va.y +: f;".to_string(),
        5 => "print(va.distanceTo(vb), va.dot(vb), va.lerp(vb, 0.25), va == vb);".to_string(),
        6 => "vc: vc + [1, 2] * f; print(vc, -vc, vc.length(), vc.normalized());".to_string(),
        7 => "print(va / f, vc / 2, vc.dot(vc), vc.distanceTo([1, 1]));".to_string(),
        8 => "vb.x: f; print(vb);".to_string(),
        9 => "vc.x -: 1; vc: vc.lerp([0, 1], 0.5); print(vc);".to_string(),
        10 => "print(va + vb, va - vb, vc - vc * 3);".to_string(),
        11 => "x.at +: va * 0.5; x.at.z: f; print(x.at);".to_string(),
        12 => "x.shift();".to_string(),
        13 => "x.shift(); x.shift();".to_string(),
        14 => "send Poked(a);".to_string(),
        15 => "x.poked(); print(x.n);".to_string(),
        16 => "unlink Poked: x.heard; send Poked(b); link Poked: x.heard;".to_string(),
        17 => "destroy x;".to_string(),
        18 => "print(x.state, x.stateTime);".to_string(),
        _ => "x.shift(); send Poked(1); x.shift();".to_string(),
    }
}

/// One random statement with what 0.32 made faster: loops through arrays and grids (with
/// `skip`, `stop`, `return`, and changes inside), modules destroyed while in arrays, `has` and
/// `remove` by value, the tools that take a rule, `sum`, `min`, `max` and `Random.pick`, whole
/// numbers shown, and text compared. Arrays `bs` (of Boxes) and `ts` (of text) and the grid
/// `gr` are the method's, as well as those [`statement`] uses.
fn statement_032(random: &mut Random) -> String {
    const ALL: &[&str] = &[
        "loop (Box y in bs) { print(y.n); is y.n > 2? then { skip; } y.poke(1); }",
        "loop (key k, Box y in bs) { print(k, y.n); is y.n > 1? then { stop; } destroy y; }",
        "loop (Box y in bs) { bs.add(new Box); destroy y; } print(bs.count());",
        "loop (int gx, int gy, int sq in gr) { print(gx, gy, sq); gr[gx, gy]: sq + gx; }",
        "loop (int v in xs) { loop (string s in ts) { is s == \"a\"? then { skip; } print(v, s); } }",
        "loop (int v in xs) { is v == 2? then { return; } print(v); }",
        "bs.add(x); bs.add(x); destroy x; print(bs.count());",
        "destroy bs.first(); print(bs.count(), bs.first());",
        "bs.remove(key: 0); destroy bs.last(); bs.add(new Box); print(bs.count());",
        "print(xs.has(value: 2), ts.has(value: \"a\"), bs.has(value: x));",
        "xs.remove(value: 3); ts.remove(value: \"Å\"); bs.remove(value: x); print(xs, ts, bs.count());",
        "print(ts.min(), ts.max(), ts.sort(), t < \"b\", \"Ab\" < \"ab\", \"é\" < \"f\", t > \"Æ\");",
        "print(a * 1000003, -a * 99991, b * 999999999, a - 9007199254740990, x.n * -1000000000000000);",
        "print(xs.sum(), xs.min(), xs.max(), xs.count(int n => n > 1), xs.find(int n => n != 2));",
        "print(xs.any(int n => n == 3), xs.all(int n => n > 0), xs.first(int n => n > 1));",
        "print(Random.pick(xs), Random.pick(ts), bs.count(Box y => y.n > 1));",
        "bs[\"far\"]: x; print(bs.count()); destroy x; print(bs.count());",
        "gr[0, 0]: a; loop (int gx, int gy, int sq in gr) { is sq > 5? then { stop; } print(sq); }",
        "x.shift(); bs.add(x); x.shift(); loop (Box y in bs) { y.shift(); }",
        "loop (int v in xs) { xs.remove(key: 0); xs.add(v * 2); print(v); }",
        "print(ts.find(string s => s < \"b\"), ts.count(string s => s.count() > 1), ts.sortBy(string s1, string s2 => s1 > s2));",
        "loop (string s in ts) { ts.add(s + \"!\"); ts.remove(key: 0); print(s); } print(ts);",
    ];
    ALL[random.below(ALL.len())].to_string()
}

/// One random statement using 0.38's tools, for the same variables.
fn statement_038(random: &mut Random) -> String {
    const ALL: &[&str] = &[
        "print(va.distanceSquared(vb), vc.distanceSquared(vc), va.lengthSquared(), vc.lengthSquared());",
        "print(va.limitLength(f), vc.limitLength(2), va.planeProjection(vb), vc.planeProjection(vc));",
        "print(vc.signedAngleTo(vc), va.signedAngleTo(vb, Vector3.up));",
        "Rotation r: [a, b, f]; print(r.right(), r.up(), r * va, r * r, r.inverse(), r.angleTo(r));",
        "Rotation r: [a, 90, 0]; print(r.lerp([0, b, 0], f), r.rotateTowards([0, 0, 0], a), Rotation.around(va, b));",
        "print(Rotation.between(va, vb), Rotation.lookAt(va, vb, Vector3.up), Maths.snap(va, 0.5), Maths.snap(f, 0.25));",
        "print(t.replace(\"a\", \"x\"), t.startsWith(\"a\"), t.endsWith(\"b\"), t.indexOf(\"b\"), t.slice(a, b), t.repeat(b), t.replaceAll(\"b\", t));",
        "print(xs.convert(int n => n * f), xs.reverse(), xs.keyOf(2), xs.slice(a, b), xs.join(\", \"), ts.join(t));",
        "print(xs.sum(int n => n * 2), xs.min(int n => -n), xs.max(int n => n), bs.convert(Box y => y.n), bs.min(Box y => y.f));",
        "loop (int v in xs) { print(xs.convert(int n => n + v)); xs.add(v); }",
        "print(Maths.tan(f), Maths.asin(f / 4), Maths.acos(0), Maths.atan(f), Maths.log(b), Maths.exp(f), Maths.infinity > f);",
        "Array(Vector3) spots: bs.convert(Box y => y.at); print(spots, bs.max(Box y => y.at.distanceSquared(va)));",
    ];
    ALL[random.below(ALL.len())].to_string()
}

/// One random statement, using the method's variables: ints `a` and `b`, float `f`, bool `q`,
/// text `t`, a `Box` `x`, an `Array(int)` `xs` and a plain `Array` `p`.
fn statement(random: &mut Random) -> String {
    let int = |r: &mut Random| match r.below(4) {
        0 => r.pick(INTS).replace("nothing", "a").to_string(),
        1 => "a".to_string(),
        2 => "b".to_string(),
        _ => "x.n".to_string(),
    };
    match random.below(22) {
        0 => format!("a +: {};", int(random)),
        1 => format!("b -: {};", int(random)),
        2 => format!("a: {} * {};", int(random), int(random)),
        3 => format!("b: {} + {} - {};", int(random), int(random), int(random)),
        4 => format!(
            "print(a % {}, b / {});",
            random.pick(DIVISORS),
            random.pick(DIVISORS)
        ),
        5 => format!("f +: {} * 0.5;", int(random)),
        6 => "print(f > 1, f * 2, a < b);".to_string(),
        7 => "is q? then { print(\"yes\"); } or { print(\"no\"); }".to_string(),
        8 => "print(q && true, q || false, not q);".to_string(),
        9 => "print(t.upper(), t + \"!\", t.count());".to_string(),
        10 => format!("x.poke({});", int(random)),
        11 => "print(x.get(), x.n, x.f);".to_string(),
        12 => format!("x.n +: {};", int(random)),
        13 => "x.other: new Box; x.other.poke(1); print(x.other.n);".to_string(),
        14 => "destroy x.other;".to_string(),
        15 => "print(x.other.get());".to_string(),
        16 => format!(
            "loop (int v in xs) {{ {} print(v); }}",
            random.pick(&[
                "xs.add(v + 1);",
                "xs.remove(key: 0);",
                "xs.clear();",
                "xs[0]: 9;",
                "is v > 1? then { stop; }",
                ""
            ])
        ),
        17 => format!(
            "loop (key k, int v in xs) {{ {} print(k, v); }}",
            random.pick(&["xs.remove(key: k);", "xs[\"k\"]: v;", "xs.add(v);", ""])
        ),
        18 => "bool z: p[0]; print(z, z || true);".to_string(),
        19 => "int w: p[1]; print(w + 1);".to_string(),
        20 => "print(xs, xs.count());".to_string(),
        _ => "x.flip(); print(x.b);".to_string(),
    }
}

/// A random program: a module and several methods, each with random variables (some of them
/// nothing) and random statements, each method called once, so a problem in one stops only it.
fn program(random: &mut Random) -> String {
    let mut out = String::from(
        "state Phase = [Calm, Busy, Gone];\nevent Poked(int by);\n\
         module Box {\n    int n: 1;\n    float f: 0.5;\n    bool b: false;\n    Box other: nothing;\n\
         \x20   Vector3 at: [0, 0, 0];\n    state: Phase.Calm;\n    link Poked: heard;\n\
         \x20   method int get() { return n; }\n    method poke(int by) { n +: by; f *: 2; }\n\
         \x20   method flip() { b: not b; }\n\
         \x20   method heard(int by) { n +: by; print(\"heard\", by, n); }\n\
         \x20   method poked() { send Poked(n); n -: 1; }\n\
         \x20   method shift() { check state { when Calm => state: Phase.Busy; \
         when Busy => state: Phase.Gone; when Gone => state: Phase.Calm; } }\n\
         \x20   enter Busy { print(\"busy\", n, stateOrigin); send Poked(1); n +: other.n; }\n\
         \x20   exit Busy { print(\"not busy\", stateTime); at.x +: 1; }\n\
         \x20   enter Gone { print(\"gone\"); wait 0.25; print(\"gone a while\", n); n *: 2; }\n\
         \x20   exit Gone { print(\"back\"); }\n\
         \x20   update Busy { n +: 1; is n > 50? then { print(\"busy a long time\", f); } }\n}\n",
    );
    let methods = 2 + random.below(4);
    for m in 0..methods {
        out.push_str(&format!("method m{m}() {{\n"));
        out.push_str(&format!("    int a: {};\n", random.pick(INTS)));
        out.push_str(&format!("    int b: {};\n", random.pick(INTS)));
        out.push_str(&format!("    float f: {};\n", random.pick(FLOATS)));
        out.push_str(&format!("    bool q: {};\n", random.pick(BOOLS)));
        out.push_str(&format!("    string t: {};\n", random.pick(TEXTS)));
        out.push_str(&format!(
            "    Box x: {};\n",
            random.pick(&["new Box", "new Box", "nothing"])
        ));
        out.push_str(&format!(
            "    Array(int) xs: {};\n",
            random.pick(&["[1, 2, 3]", "[]", "nothing", "[\"a\": 1, \"b\": 2]"])
        ));
        out.push_str(&format!(
            "    Array p: {};\n",
            random.pick(&["[false, 1]", "[true, nothing]", "[nothing, 2]"])
        ));
        out.push_str(&format!("    Vector3 va: {};\n", random.pick(VECTORS3)));
        out.push_str(&format!("    Vector3 vb: {};\n", random.pick(VECTORS3)));
        out.push_str(&format!("    Vector2 vc: {};\n", random.pick(VECTORS2)));
        out.push_str(&format!(
            "    Array(Box) bs: {};\n",
            random.pick(&["[new Box, new Box, new Box]", "[]", "[new Box]", "nothing"])
        ));
        out.push_str(&format!(
            "    Array(string) ts: {};\n",
            random.pick(&[
                "[\"b\", \"a\", \"Å\", \"ab\", \"B\"]",
                "[\"é\", \"e\", \"ß\", \"ss\", \"E1\", \"e10\", \"e9\"]",
                "[]"
            ])
        ));
        out.push_str("    Grid(int) gr: Grid.filled(3, 2, 1);\n");
        for _ in 0..(2 + random.below(6)) {
            let line = match random.below(4) {
                0 => statement(random),
                1 => statement_031(random),
                2 => statement_032(random),
                _ => statement_038(random),
            };
            out.push_str(&format!("    {line}\n"));
        }
        out.push_str("}\n");
    }
    // Random numbers that come the same both ways.
    out.push_str("Random.seed(30);\n");
    for m in 0..methods {
        out.push_str(&format!("m{m}();\n"));
    }
    out.push_str("wait 1;\nprint(\"the end\");\nend\n");
    out
}

#[test]
fn random_programs_print_the_same_both_ways() {
    let mut random = Random(0x5eed_0030);
    let mut ran = 0;
    for _ in 0..300 {
        let source = program(&mut random);
        let (Some(old), Some(new)) = (printed(&source, true), printed(&source, false)) else {
            continue;
        };
        assert_eq!(old, new, "printed differently:\n{source}");
        ran += 1;
    }
    // Most random programs must have no mistakes, or this tests little.
    if ran <= 200 {
        let source = program(&mut Random(7));
        panic!(
            "only {ran} of 300 random programs ran; this one has mistakes:\n{source}\n{:?}",
            cas::translate(&source).err()
        );
    }
}

/// The runtime's helpers, in a Luau of their own, with Luau code run on them as `V`.
fn with_runtime(code: &str) -> String {
    let lua = cas::mlua::Lua::new();
    let write = lua
        .create_function(|_, _: cas::mlua::LuaString| Ok(()))
        .unwrap();
    let helpers: cas::mlua::Table = lua.load(cas::luau::RUNTIME).call(write).unwrap();
    lua.globals().set("V", helpers).unwrap();
    lua.load(code).eval().unwrap()
}

/// Whole numbers show exactly the digits they showed before 0.32, when `string.format("%.0f")`
/// wrote every one: negative ones, -0, the largest an int holds, either side of 1e15 (where
/// `tostring` stops being used), and many in between (0.32, decision 199).
#[test]
fn whole_numbers_show_the_same_digits_as_before() {
    let bad = with_runtime(
        r#"
        local function before(n)
            if n == 0 then return "0" end
            return string.format("%.0f", n)
        end
        local bad = {}
        local function try(n)
            if V.int_text(n) ~= before(n) then
                table.insert(bad, before(n) .. " showed as " .. V.int_text(n))
            end
        end
        local edges = { 0, -0, 1, -1, 9, -9, 10, 99, 100, 2^31, 2^32, 2^52, 2^53 - 1,
            -(2^53 - 1), 9007199254740991, -9007199254740991, 1e15, -1e15, 1e15 - 1,
            -(1e15 - 1), 1e15 + 1, 1e14, 123456789012345, 999999999999999, 1e16, 1e21 }
        for _, n in edges do try(n) end
        local p = 1
        for _ = 1, 16 do
            for d = -3, 3 do try(p + d); try(-(p + d)) end
            p *= 10
        end
        local x = 12345
        for _ = 1, 200000 do
            x = (x * 48271) % 2147483647
            local size = x % 17
            local n = math.floor((x / 2147483647) * 10 ^ size)
            try(n); try(-n)
        end
        return table.concat(bad, "\n")
        "#,
    );
    assert!(bad.is_empty(), "{bad}");
}

/// Text compares exactly as it did before 0.32, which worked out every letter's weight first:
/// the very same number for random text with capitals, digits, signs, spaces and letters with
/// marks or from other alphabets, and text that's the start of other text.
#[test]
fn text_compares_the_same_letter_by_letter() {
    let bad = with_runtime(
        r#"
        local new = V.text_compare
        V.old_ways_032()
        local old = V.text_compare
        local letters = { "a", "b", "z", "A", "B", "Z", "0", "1", "9", " ", "-", "_", "!",
            "é", "É", "e", "E", "ø", "Ø", "æ", "Æ", "å", "ä", "ö", "ü", "y", "ß", "s", "þ", "t",
            "h", "œ", "ı", "中", "ж", "~", "\t" }
        local bad = {}
        local x = 4242
        local function pick(n)
            x = (x * 48271) % 2147483647
            return x % n
        end
        local function text()
            local out = {}
            for _ = 1, pick(7) do
                table.insert(out, letters[pick(#letters) + 1])
            end
            return table.concat(out)
        end
        for _ = 1, 100000 do
            local a = text()
            local b = if pick(3) == 0 then a .. text() elseif pick(2) == 0 then string.upper(a) else text()
            if new(a, b) ~= old(a, b) or new(b, a) ~= old(b, a) then
                table.insert(bad, string.format("%q %q: %s, before %s", a, b, tostring(new(a, b)), tostring(old(a, b))))
            end
        end
        return table.concat(bad, "\n")
        "#,
    );
    assert!(bad.is_empty(), "{bad}");
}

/// Only the runtime's busiest helpers are made native code as it loads (0.32): each adds to
/// every start, and making the whole runtime native added about 86 ms. A new one must earn
/// its place, and this number then goes up with it. 0.38 added eight, each run for many
/// things a frame: the squared distance and length of each size, turning a direction,
/// turning one turn by another, `convert`, and `min` and `max` with a rule.
#[test]
fn only_a_few_runtime_helpers_are_native() {
    let native = cas::luau::RUNTIME.matches("@native").count();
    assert!(
        (40..=80).contains(&native),
        "{native} of the runtime's helpers are marked @native"
    );
    // Neither the debugger's side nor reloading's has any: they're loaded as plain Luau.
    assert!(!cas::luau::DEBUG_RUNTIME.contains("@native"));
    assert!(!cas::luau::RELOAD_RUNTIME.contains("@native"));
}

/// Only the code that runs often is made native code (0.33, decision 200): methods, `update`,
/// `enter`, `exit`, timers' and other blocks made on the spot, and pieces of the top of the
/// file with a loop. Setting up (the top of the file without a loop, `init`, a module's fields'
/// starting values, its table and the shapes of data blocks) never is, as it runs once and
/// making it native would only make starting slower.
#[test]
fn setting_up_is_never_made_native() {
    let source = "\
data Move { float speed; }
state Mood = [Calm, Angry];
module Goblin {
    state: Mood.Calm;
    int hp: 3;
    Move move: { speed: 2 };
    link Hurt: ouch;
    init { print(\"made\"); every 1 { hp -: 1; } }
    method ouch(int n) { hp -: n; }
    update Calm { hp +: 0; }
    enter Angry { print(\"angry\"); }
    exit Calm { print(\"calm no more\"); }
}
event Hurt(int n);
Goblin g: new Goblin;
print(g.hp);
method int twice(int n) { return n * 2; }
print(twice(2));
loop 3 { send Hurt(1); }
print(g.hp);
end
";
    let luau = {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        translate_locked(source, false).unwrap()
    };
    let marked = |text: &str| luau.contains(&format!("{text}@native function("));
    for hot in [
        "M.v_ouch = ",
        "M[\"update:Calm\"] = ",
        "M[\"enter:Angry\"] = ",
        "M[\"exit:Calm\"] = ",
        "V.every(self, 1, ",
        "v_twice = ",
    ] {
        assert!(marked(hot), "{hot} isn't marked native:\n{luau}");
    }
    for setting_up in [
        "M.__init = ",
        "M.__own = ",
        "M.__about = ",
        "M.__linking = ",
        "V.begin(",
    ] {
        assert!(
            !marked(setting_up),
            "{setting_up} is marked native:\n{luau}"
        );
    }
    assert!(
        !luau.contains("V.shape(\"Move\", {\"speed\"}, {\"speed\"}, @native"),
        "{luau}"
    );
    // Of the pieces of the top of the file, only the one with the loop.
    assert_eq!(
        luau.matches("P[#P + 1] = @native function()").count(),
        1,
        "{luau}"
    );
    assert!(
        luau.matches("P[#P + 1] = function()").count() >= 2,
        "{luau}"
    );
    // As many marks as the code that runs often: no more.
    assert_eq!(luau.matches("@native").count(), 7, "{luau}");
    // Before 0.33, nothing was marked: every piece was made native.
    let before = {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        cas::luau::native_everywhere(true);
        let luau = translate_locked(source, false).unwrap();
        cas::luau::native_everywhere(false);
        luau
    };
    assert!(!before.contains("@native"), "{before}");
    assert_eq!(printed(source, false), printed(source, true));
}

/// The engine's waits (0.37, docs/host-api.md, "Work the engine does"): `tests/speed/host` is a
/// frame of an RTS where every unit asks the engine for a path at once, and the engine answers
/// them all before the next frame. Each test hosts it with `count` units: the time to start
/// their waits and to answer them, and the memory each wait takes while it waits.
struct EngineWaits {
    game: cas::host::Hosted,
    commander: cas::host::Module,
    asked: std::rc::Rc<std::cell::RefCell<Vec<cas::host::Pending>>>,
}

impl EngineWaits {
    fn start() -> EngineWaits {
        use cas::host::{Hosted, Options, Pending};
        use cas::mlua::{Lua, Table};
        use cas::project::{translate_hosted_for_editor, Host, InMemory};

        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/speed/host");
        let mut files = InMemory::default();
        files.files.insert(
            "game".to_string(),
            fs::read_to_string(folder.join("game.cas")).unwrap(),
        );
        let main = fs::read_to_string(folder.join("main.cas")).unwrap();
        let host = Host {
            library: "game".to_string(),
            fields: Vec::new(),
        };
        let editing = cas::luau::Editing {
            debug: None,
            reload: false,
        };
        let built =
            translate_hosted_for_editor("main.cas", "main", &main, &mut files, &host, &editing);
        let program = built
            .result
            .as_ref()
            .expect("the speed program has no mistakes");
        let mut game = Hosted::new(Lua::new(), program, &built.names, Options::default()).unwrap();
        let asked: std::rc::Rc<std::cell::RefCell<Vec<Pending>>> = Default::default();
        let keep = asked.clone();
        let find_path = game
            .lua()
            .create_function(
                move |_, (pending, _, _, _): (Pending, Table, Table, Table)| {
                    keep.borrow_mut().push(pending);
                    Ok(())
                },
            )
            .unwrap();
        let world = game.lua().create_table().unwrap();
        world
            .set("findPath", game.later(find_path).unwrap())
            .unwrap();
        let hosted = game.lua().create_table().unwrap();
        hosted.set("World", world).unwrap();
        game.helpers().set("hosted", hosted).unwrap();
        game.start().unwrap();
        let commander = game
            .attach("Commander", game.lua().create_table().unwrap())
            .unwrap();
        EngineWaits {
            game,
            commander,
            asked,
        }
    }

    /// Every unit asks: `count` new units, each starting its wait.
    fn ask(&self, count: usize) {
        self.call("askAll", count);
    }

    fn call(&self, method: &str, count: usize) {
        self.game
            .lua()
            .load("local V, m, key, n = ... V.begin(function() m[key](m, n) end)")
            .call::<()>((
                self.game.helpers().clone(),
                self.commander.table().clone(),
                format!("v_{method}"),
                count,
            ))
            .unwrap();
    }

    /// The memory `count` calls of `method` take while their code waits, in bytes each,
    /// counted with Luau's collector stopped.
    fn bytes_each(&self, method: &str, count: usize) -> usize {
        let lua = self.game.lua();
        lua.gc_collect().unwrap();
        lua.gc_stop();
        let before = lua.used_memory();
        self.call(method, count);
        let each = (lua.used_memory() - before) / count;
        lua.gc_restart();
        each
    }

    /// The engine answers every wait with a path of two points, then the frame runs.
    fn answer_all(&mut self) {
        use cas::host::Value;
        let path = Value::Array(vec![
            (Value::Int(0), Value::Vector3([0.0, 0.0, 0.0])),
            (Value::Int(1), Value::Vector3([1.0, 0.0, 1.0])),
        ]);
        for pending in std::mem::take(&mut *self.asked.borrow_mut()) {
            assert!(self.game.finish(pending, &path));
        }
        self.game.frame(0.016).unwrap();
    }
}

/// The most memory a wait for the engine may take beyond the same code waiting a second
/// (`wait 1;`), in bytes: the call's task and its place in the scopes it belongs to, what's
/// kept about the call, and the `Vector3` it's given. Counted with Luau's collector stopped,
/// so it's the same every run; a wait that made needless tables, functions or a coroutine of
/// its own would take more. About 1,950 when written, on top of about 3,950 for the unit and
/// its waiting code.
const MOST_BYTES_MORE_A_WAIT: usize = 2_200;

#[test]
fn engine_waits_take_little_more_memory_than_waiting_a_second() {
    let mut waits = EngineWaits::start();
    // Once first, so what's made only once is made.
    waits.ask(50);
    waits.answer_all();
    waits.call("sleepAll", 50);
    let host = waits.bytes_each("askAll", 1000);
    let plain = waits.bytes_each("sleepAll", 1000);
    assert_eq!(waits.asked.borrow().len(), 1000);
    let more = host.saturating_sub(plain);
    assert!(
        more <= MOST_BYTES_MORE_A_WAIT,
        "each wait for the engine takes {host} bytes, {more} more than waiting a second, but at \
         most {MOST_BYTES_MORE_A_WAIT} more"
    );
    waits.answer_all();
    assert!(waits.game.take_cancelled().is_empty());
}

/// A Luau function answering a call with a path made from the engine's numbers, three to a
/// point, as docs/host-api.md shows for many answers a frame.
fn path_maker(game: &cas::host::Hosted) -> cas::mlua::Function {
    game.lua()
        .load(
            "local V = ...
             local finish, vector3, list = V.finish, V.vector3, V.list
             return function(pending, numbers)
                 local points = table.create(#numbers // 3)
                 for i = 1, #numbers, 3 do
                     points[#points + 1] = vector3(numbers[i], numbers[i + 1], numbers[i + 2])
                 end
                 return finish(pending, list(points, 'Vector3'))
             end",
        )
        .call(game.helpers().clone())
        .unwrap()
}

/// Times starting and answering 1,000 and 5,000 waits in one frame, for a pull request's
/// numbers: `cargo test --release --test speed engine_waits_timed -- --ignored --nocapture`.
#[test]
#[ignore = "times, for a pull request's numbers"]
fn engine_waits_timed() {
    use std::time::Instant;
    for count in [1000, 5000] {
        let mut best = (f64::MAX, f64::MAX, f64::MAX);
        let mut fast = f64::MAX;
        for _ in 0..7 {
            let mut waits = EngineWaits::start();
            let began = Instant::now();
            waits.ask(count);
            let asked = began.elapsed().as_secs_f64() * 1000.0;
            let began = Instant::now();
            let path = cas::host::Value::Array(vec![
                (
                    cas::host::Value::Int(0),
                    cas::host::Value::Vector3([0.0, 0.0, 0.0]),
                ),
                (
                    cas::host::Value::Int(1),
                    cas::host::Value::Vector3([1.0, 0.0, 1.0]),
                ),
            ]);
            for pending in std::mem::take(&mut *waits.asked.borrow_mut()) {
                waits.game.finish(pending, &path);
            }
            let finished = began.elapsed().as_secs_f64() * 1000.0;
            let began = Instant::now();
            waits.game.frame(0.016).unwrap();
            let frame = began.elapsed().as_secs_f64() * 1000.0;
            // Again, answered with paths made in Luau from the engine's numbers.
            waits.ask(count);
            let answer = path_maker(&waits.game);
            let flat = [0.0, 0.0, 0.0, 1.0, 0.0, 1.0];
            let began = Instant::now();
            for pending in std::mem::take(&mut *waits.asked.borrow_mut()) {
                let numbers = waits
                    .game
                    .lua()
                    .create_sequence_from(flat.iter().copied())
                    .unwrap();
                assert!(answer.call::<bool>((pending, numbers)).unwrap());
            }
            fast = fast.min(began.elapsed().as_secs_f64() * 1000.0);
            best = (best.0.min(asked), best.1.min(finished), best.2.min(frame));
        }
        let mut sleeping = f64::MAX;
        let mut napping = f64::MAX;
        for _ in 0..7 {
            let waits = EngineWaits::start();
            let began = Instant::now();
            waits.call("sleepAll", count);
            sleeping = sleeping.min(began.elapsed().as_secs_f64() * 1000.0);
            let began = Instant::now();
            waits.call("napAll", count);
            napping = napping.min(began.elapsed().as_secs_f64() * 1000.0);
        }
        println!(
            "{count} units instead waiting a second: {sleeping:.2} ms; awaiting a method of \
             their own that waits a second: {napping:.2} ms"
        );
        println!(
            "{count} waits: starting {:.2} ms, answering {:.2} ms (with paths made in Luau: \
             {fast:.2} ms), the frame they go on in {:.2} ms",
            best.0, best.1, best.2
        );
    }
}

/// 0.38's tools against the loops written by hand that they replace, and the squared distance
/// against the distance: each pair is the same work, so the tool must take no longer than its
/// loop. Ignored unless asked for, and run with `--release`, for a pull request's numbers:
/// `cargo test --release --test speed new_tools_timed -- --ignored --nocapture`.
#[test]
#[ignore = "times, for a pull request's numbers"]
fn new_tools_timed() {
    // A thousand units, set up the same way before each pair.
    const SETUP: &str = "module Unit { Vector3 at: [0, 0, 0]; int cost: 1; Rotation facing: [0, 0, 0]; Vector3 degrees: [0, 0, 0]; }\n\
        Array(Unit) units: [];\n\
        loop (int i in 0..999) { Unit u: new Unit; u.at: [i % 37, 0, i % 91]; u.cost: i % 7; u.degrees: [i % 30, i % 360, i % 20]; u.facing: [i % 30, i % 360, i % 20]; units.add(u); }\n\
        Array(Vector3) spots: units.convert(Unit u => u.at);\n\
        Vector3 here: [10, 0, 20];\n\
        Rotation facing: [10, 35, 5];\n\
        Array(string) words: []; loop (int i in 0..999) { words.add(\"w{i}\"); }\n";
    // (what's timed, the tool, the loop it replaces)
    const PAIRS: &[(&str, &str, &str)] = &[
        (
            "1,000 x 1,000 range checks",
            "method go() { int n: 0; loop (Vector3 a in spots) { loop (Vector3 b in spots) { is a.distanceSquared(b) < 100? then { n +: 1; } } } print(n); }",
            "method go() { int n: 0; loop (Vector3 a in spots) { loop (Vector3 b in spots) { is a.distanceTo(b) < 10? then { n +: 1; } } } print(n); }",
        ),
        (
            "1,000,000 directions turned, each by its own facing",
            "method go() { Vector3 sum: [0, 0, 0]; loop 1000 { loop (Unit u in units) { sum +: u.facing * u.at; } } print(sum.x > 0); }",
            "method go() { Vector3 sum: [0, 0, 0]; loop 1000 { loop (Unit u in units) { Vector3 d: u.degrees; Vector3 v: u.at; float cx: Maths.cos(d.x); float sx: Maths.sin(d.x); float cy: Maths.cos(d.y); float sy: Maths.sin(d.y); float cz: Maths.cos(d.z); float sz: Maths.sin(d.z);\n\
             float x1: v.x * cz - v.y * sz; float y1: v.x * sz + v.y * cz; float y2: y1 * cx - v.z * sx; float z2: y1 * sx + v.z * cx; sum +: [x1 * cy + z2 * sy, y2, z2 * cy - x1 * sy]; } } print(sum.x > 0); }",
        ),
        (
            "1,000,000 directions turned by one facing, its sines worked out once by hand",
            "method go() { Vector3 sum: [0, 0, 0]; loop 1000 { loop (Vector3 v in spots) { sum +: facing * v; } } print(sum.x > 0); }",
            "method go() { Vector3 sum: [0, 0, 0]; float cx: Maths.cos(10); float sx: Maths.sin(10); float cy: Maths.cos(35); float sy: Maths.sin(35); float cz: Maths.cos(5); float sz: Maths.sin(5);\n\
             loop 1000 { loop (Vector3 v in spots) { float x1: v.x * cz - v.y * sz; float y1: v.x * sz + v.y * cz; float y2: y1 * cx - v.z * sx; float z2: y1 * sx + v.z * cx; sum +: [x1 * cy + z2 * sy, y2, z2 * cy - x1 * sy]; } } print(sum.x > 0); }",
        ),
        (
            "1,000,000 turns put together",
            "method go() { Rotation r: [0, 0, 0]; Rotation step: [0, 1, 0]; loop 1000000 { r: r * step; } print(r); }",
            "method go() { Rotation r: [0, 0, 0]; float yaw: 0; loop 1000000 { yaw +: 1; r: [0, yaw % 360, 0]; } print(r); }",
        ),
        // A turn changed every frame and then used, against keeping its degrees by hand and
        // turning with the sines, as the tools' first pair does.
        (
            "1,000,000 turns changed and then used, as a unit spinning every frame does",
            "method go() { Vector3 sum: [0, 0, 0]; Rotation step: [0, 1, 0]; loop 1000 { loop (Unit u in units) { u.facing: u.facing * step; sum +: u.facing * u.at; } } print(sum.x > -1000000000); }",
            "method go() { Vector3 sum: [0, 0, 0]; loop 1000 { loop (Unit u in units) { Vector3 d: u.degrees; d.y +: 1; u.degrees: d; float cx: Maths.cos(d.x); float sx: Maths.sin(d.x); float cy: Maths.cos(d.y); float sy: Maths.sin(d.y); float cz: Maths.cos(d.z); float sz: Maths.sin(d.z);\n\
             Vector3 v: u.at; float x1: v.x * cz - v.y * sz; float y1: v.x * sz + v.y * cz; float y2: y1 * cx - v.z * sx; float z2: y1 * sx + v.z * cx; sum +: [x1 * cy + z2 * sy, y2, z2 * cy - x1 * sy]; } } print(sum.x > -1000000000); }",
        ),
        (
            "1,000,000 turns towards a target, each then used",
            "method go() { Vector3 sum: [0, 0, 0]; Rotation target: [0, 90, 0]; loop 1000 { loop (Unit u in units) { u.facing: u.facing.rotateTowards(target, 0.01); sum +: u.facing * u.at; } } print(sum.x > -1000000000); }",
            "method go() { Vector3 sum: [0, 0, 0]; loop 1000 { loop (Unit u in units) { Vector3 d: u.degrees; d.y: d.y + Maths.clamp(90 - d.y, -0.01, 0.01); u.degrees: d; float cx: Maths.cos(d.x); float sx: Maths.sin(d.x); float cy: Maths.cos(d.y); float sy: Maths.sin(d.y); float cz: Maths.cos(d.z); float sz: Maths.sin(d.z);\n\
             Vector3 v: u.at; float x1: v.x * cz - v.y * sz; float y1: v.x * sz + v.y * cz; float y2: y1 * cx - v.z * sx; float z2: y1 * sx + v.z * cx; sum +: [x1 * cy + z2 * sy, y2, z2 * cy - x1 * sy]; } } print(sum.x > -1000000000); }",
        ),
        (
            "10,000 x keyOf in 1,000 numbers",
            "method go() { Array(int) ns: []; loop (int i in 0..999) { ns.add(i * 3); } key found: nothing; loop 10000 { found: ns.keyOf(2997); } print(found); }",
            "method go() { Array(int) ns: []; loop (int i in 0..999) { ns.add(i * 3); } key found: nothing; loop 10000 { found: nothing; loop (key k, int n in ns) { is n == 2997? then { found: k; stop; } } } print(found); }",
        ),
        (
            "1,000 x convert of 1,000 units",
            "method go() { int n: 0; loop 1000 { Array(Vector3) at: units.convert(Unit u => u.at); n +: at.count(); } print(n); }",
            "method go() { int n: 0; loop 1000 { Array(Vector3) at: []; loop (Unit u in units) { at.add(u.at); } n +: at.count(); } print(n); }",
        ),
        (
            "1,000 x nearest of 1,000 units",
            "method go() { Unit best: nothing; loop 1000 { best: units.min(Unit u => u.at.distanceSquared(here)); } print(best.at); }",
            "method go() { Unit best: nothing; loop 1000 { float closest: Maths.infinity; loop (Unit u in units) { float d: u.at.distanceSquared(here); is d < closest? then { closest: d; best: u; } } } print(best.at); }",
        ),
        (
            "1,000 x sum of 1,000 units",
            "method go() { int n: 0; loop 1000 { n: units.sum(Unit u => u.cost); } print(n); }",
            "method go() { int n: 0; loop 1000 { n: 0; loop (Unit u in units) { n +: u.cost; } } print(n); }",
        ),
        (
            "1,000 x join of 1,000 words",
            "method go() { string all: \"\"; loop 1000 { all: words.join(\", \"); } print(all.count()); }",
            "method go() { string all: \"\"; loop 1000 { all: \"\"; loop (key k, string w in words) { is k == 0? then { all: w; } or { all: all + \", \" + w; } } } print(all.count()); }",
        ),
        (
            "1,000 x keyOf in 1,000 words",
            "method go() { key found: nothing; loop 1000 { found: words.keyOf(\"w999\"); } print(found); }",
            "method go() { key found: nothing; loop 1000 { found: nothing; loop (key k, string w in words) { is w == \"w999\"? then { found: k; stop; } } } print(found); }",
        ),
        (
            "1,000 x reverse of 1,000 units",
            "method go() { int n: 0; loop 1000 { n +: units.reverse().count(); } print(n); }",
            "method go() { int n: 0; loop 1000 { Array(Unit) back: []; loop (int i in units.count() - 1..0 by -1) { back.add(units[i]); } n +: back.count(); } print(n); }",
        ),
        (
            "1,000 x slice of 100 from 1,000 units",
            "method go() { int n: 0; loop 1000 { n +: units.slice(450, 549).count(); } print(n); }",
            "method go() { int n: 0; loop 1000 { Array(Unit) piece: []; loop (int i in 450..549) { piece.add(units[i]); } n +: piece.count(); } print(n); }",
        ),
    ];
    let once = |luau: &str| -> (f64, String) {
        let mut out = Vec::new();
        let start = std::time::Instant::now();
        run_luau(luau, &mut out, CLOCK).expect("runs");
        let took = start.elapsed().as_secs_f64() * 1000.0;
        (took, String::from_utf8_lossy(&out).to_string())
    };
    let luau =
        |source: &str| translate(source, false).unwrap_or_else(|m| panic!("{m:?}\n{source}"));
    // The quickest of seven runs of each, taking turns, so the computer being busier at one
    // moment slows neither more than the other.
    let both = |tool: &str, by_hand: &str| -> ((f64, String), (f64, String)) {
        let (a, b) = (luau(tool), luau(by_hand));
        let (mut best_a, mut best_b) = ((f64::MAX, String::new()), (f64::MAX, String::new()));
        for round in 0..14 {
            let (which, best) = if round % 2 == 0 {
                (&a, &mut best_a)
            } else {
                (&b, &mut best_b)
            };
            let (took, printed) = once(which);
            if took < best.0 {
                *best = (took, printed);
            }
        }
        (best_a, best_b)
    };
    // Setting up alone, taken away from each time.
    let setup_only = format!("{SETUP}end\n");
    let ((setup, _), _) = both(&setup_only, &setup_only);
    println!("| What | The tool | By hand | |\n| --- | ---: | ---: | --- |");
    let mut slower = Vec::new();
    for (what, tool, by_hand) in PAIRS {
        let ((t, out_t), (h, out_h)) = both(
            &format!("{SETUP}{tool}\ngo();\nend\n"),
            &format!("{SETUP}{by_hand}\ngo();\nend\n"),
        );
        let (t, h) = (t - setup, h - setup);
        println!(
            "| {what} | {t:.1} ms | {h:.1} ms | {:.2} times as quick |",
            h / t
        );
        // The same answer both ways (putting turns together is compared with making each
        // turn from its degrees, which shows the last digits differently).
        if !what.contains("put together") {
            assert_eq!(out_t, out_h, "{what}");
        }
        assert!(
            !out_t.contains("line ") && !out_h.contains("line "),
            "{out_t}{out_h}"
        );
        if t > h * 1.05 {
            slower.push(format!("{what}: {t:.1} ms, by hand {h:.1} ms"));
        }
    }
    assert!(
        slower.is_empty(),
        "slower than by hand:\n{}",
        slower.join("\n")
    );
}
