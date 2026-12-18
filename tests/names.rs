//! Names and Cas's own words (0.40). Every one of Cas's words written as a name, in every
//! place a name is made, gives exactly one mistake, on its own line, and loses nothing after
//! it (`end` above all, the word that ends a file). Every other spelling of a Cas word (`timer`,
//! `cooldown`, `Base`, `JSON` …) is a name like any other: a field, a variable and a method's
//! value, set with `:` and `+:` and the rest, and read, inside modules and out. Random programs
//! mixing good lines with such names must give one mistake for each bad line, on its line.

use cas::run::{run, Clock};
use cas::words::{CAS_WORDS, PLACE_WORDS};

/// Cas's words that can never be names: those with a job in only one place are names
/// elsewhere (decision 165).
fn reserved() -> Vec<&'static str> {
    CAS_WORDS
        .iter()
        .copied()
        .filter(|w| !PLACE_WORDS.contains(w))
        .collect()
}

/// Every place a name is made, with `W` for the name, and the line the name is on.
const PLACES: &[(&str, &str, usize)] = &[
    (
        "a method",
        "module Door {\n    method W() { print(\"x\"); }\n}\nend\n",
        2,
    ),
    ("a field", "module Door {\n    float W: 0;\n}\nend\n", 2),
    (
        "a method's value",
        "module Door {\n    method go(int W) { print(\"x\"); }\n}\nend\n",
        2,
    ),
    ("a variable", "int W: 3;\nend\n", 1),
    (
        "a method's variable",
        "module Door {\n    method go() {\n        int W: 3;\n    }\n}\nend\n",
        3,
    ),
    ("a module", "module W {\n    int x: 0;\n}\nend\n", 1),
    (
        "a single module",
        "single module W {\n    int x: 0;\n}\nend\n",
        1,
    ),
    ("a state", "state W = [A, B];\nend\n", 1),
    ("an option", "state Mood = [Calm, W];\nend\n", 1),
    (
        "an option inside one",
        "state Mood = [Calm, Up [W, B]];\nend\n",
        1,
    ),
    ("a data block", "data W { int x; }\nend\n", 1),
    ("a data block's value", "data D {\n    int W;\n}\nend\n", 2),
    ("an ability", "ability W {\n    method go();\n}\nend\n", 1),
    (
        "an ability's method",
        "ability A {\n    method W();\n}\nend\n",
        2,
    ),
    ("an event", "module Door {\n    event W();\n}\nend\n", 2),
    (
        "a method at the top",
        "method go(int W) { print(\"x\"); }\nend\n",
        1,
    ),
    (
        "a variable set",
        "module Door {\n    method go() {\n        W +: 1;\n    }\n}\nend\n",
        3,
    ),
    ("a variable read", "print(W);\nend\n", 1),
];

/// The mistakes `source` has, each as its line.
fn mistake_lines(source: &str) -> Vec<(usize, String)> {
    cas::check(source)
        .into_iter()
        .map(|m| (m.pos.line, m.message))
        .collect()
}

#[test]
fn every_cas_word_as_a_name_gives_one_mistake_on_its_line() {
    let mut wrong = Vec::new();
    for (place, template, line) in PLACES {
        for word in reserved() {
            // `print(true)` and `print(delta)` read Cas's own values, rightly.
            let values = ["true", "false", "nothing", "delta", "dt"];
            if *place == "a variable read" && values.contains(&word) {
                continue;
            }
            let source = template.replace('W', word);
            let found = mistake_lines(&source);
            if found.len() != 1 || found[0].0 != *line {
                wrong.push(format!("{word} as {place}: {found:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The exact message, for `end` (the one that used to bring a second mistake about the `{`)
/// and for `wait`, the way every word is written.
#[test]
fn end_as_a_name_says_what_wait_says() {
    for word in ["end", "wait"] {
        let source =
            format!("module Door {{\n    method {word}() {{ print(\"shut\"); }}\n}}\nend\n");
        let capital = format!("{}{}", word[..1].to_uppercase(), &word[1..]);
        assert_eq!(
            mistake_lines(&source),
            [(
                2,
                format!(
                    "`{word}` is one of Cas's own words, so it can't be used as a name. Give it \
                     another name, like `my{capital}`."
                )
            )]
        );
    }
    // `end;` at the end of a file keeps its own mistake.
    assert_eq!(
        mistake_lines("print(1);\nend;\n"),
        [(
            2,
            "`end` doesn't take a `;`: write it on its own, as `end`.".to_string()
        )]
    );
}

/// Every spelling of a Cas word that isn't one itself: all small letters, a capital first,
/// a small letter first, and all capitals.
fn other_spellings() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in CAS_WORDS {
        let mut first = word.chars();
        let head = first.next().unwrap();
        let rest: String = first.collect();
        for spelling in [
            word.to_lowercase(),
            format!("{}{rest}", head.to_uppercase()),
            format!("{}{rest}", head.to_lowercase()),
            word.to_uppercase(),
        ] {
            if !CAS_WORDS.contains(&spelling.as_str()) && !out.contains(&spelling) {
                out.push(spelling);
            }
        }
    }
    out
}

fn printed(source: &str) -> String {
    let mut out = Vec::new();
    match run(source, &mut out, Clock::fixed(0.25, Some(2))) {
        Ok(()) => String::from_utf8_lossy(&out).to_string(),
        Err(stop) => format!("stopped: {stop:?}"),
    }
}

/// A field, a method's value and variable, set every way and read.
const IN_A_MODULE: &str = "\
module Holder {
    int N: 1;
    method go(int N2) {
        N +: N2;
        N *: 2;
        self.N -: 1;
        int a: N;
        print(\"in {N} {a}\");
    }
    method other(int N) {
        N +: 1;
        N: N * 10;
        print(\"p {N}\");
    }
}
Holder h: new Holder;
h.go(2);
h.other(1);
h.N: 7;
h.N +: 1;
print(h.N);
method loose() {
    int N: 4;
    N -: 1;
    print(N);
}
loose();
end
";

const AT_THE_TOP: &str = "int N: 3;\nN +: 1;\nN: N + 1;\nprint(N);\nend\n";

#[test]
fn names_spelt_like_cas_words_work_as_names() {
    let spellings = other_spellings();
    assert!(spellings.contains(&"timer".to_string()));
    assert!(spellings.contains(&"Base".to_string()));
    let mut wrong = Vec::new();
    for name in &spellings {
        let inside = printed(&IN_A_MODULE.replace('N', name));
        if inside != "in 5 5\np 20\n8\n3\n" {
            wrong.push(format!("{name} in a module: {inside}"));
        }
        let top = printed(&AT_THE_TOP.replace('N', name));
        if top != "5\n" {
            wrong.push(format!("{name} at the top: {top}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A tiny random number maker, from a fixed seed so any failure repeats.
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

/// Random programs, each line good or a Cas word written as a name, in a module's methods and
/// fields and at the top: each bad line gives exactly one mistake, on its own line, and none
/// is lost after another; programs with only good lines (names spelt like Cas's words among
/// them) have none.
#[test]
fn random_programs_with_cas_words_as_names_give_one_mistake_a_line() {
    let words = reserved();
    let spellings = other_spellings();
    let mut random = Random(0x0040_cafe);
    for round in 0..400 {
        let mut lines = vec!["module Box {".to_string()];
        let mut bad = Vec::new();
        let mut used = std::collections::HashSet::new();
        let mut fresh = |random: &mut Random| loop {
            let name = &spellings[random.below(spellings.len())];
            if used.insert(name.clone()) {
                return name.clone();
            }
        };
        for _ in 0..1 + random.below(4) {
            if random.below(3) == 0 {
                let word = words[random.below(words.len())];
                let shapes = [
                    format!("    float {word}: 0;"),
                    format!("    method {word}() {{ print(1); }}"),
                    format!("    method go{}(int {word}) {{ print(1); }}", lines.len()),
                    format!("    event {word}();"),
                ];
                lines.push(shapes[random.below(shapes.len())].clone());
                bad.push(lines.len());
            } else {
                let name = fresh(&mut random);
                let shapes = [
                    format!("    float {name}: 0;"),
                    format!(
                        "    method m{}(int {name}) {{ {name} +: 1; print({name}); }}",
                        lines.len()
                    ),
                ];
                lines.push(shapes[random.below(shapes.len())].clone());
            }
        }
        lines.push("}".to_string());
        for _ in 0..random.below(4) {
            if random.below(3) == 0 {
                let word = words[random.below(words.len())];
                let shapes = [
                    format!("int {word}: 1;"),
                    format!("state {word} = [A, B];"),
                    format!("state S{} = [A, {word}];", lines.len()),
                    format!("data {word} {{ int x; }}"),
                ];
                lines.push(shapes[random.below(shapes.len())].clone());
                bad.push(lines.len());
            } else {
                let name = fresh(&mut random);
                lines.push(format!("int {name}: 1; {name} -: 2; print({name});"));
            }
        }
        lines.push("end".to_string());
        let source = lines.join("\n") + "\n";
        let found: Vec<usize> = mistake_lines(&source).iter().map(|m| m.0).collect();
        assert_eq!(
            found,
            bad,
            "round {round}:\n{source}{:?}",
            mistake_lines(&source)
        );
    }
}
