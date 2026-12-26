//! Locks worked out from numbers and other locks (0.48, decision 223), spread over several files
//! that import each other, in any order: every one must be ready for a single module, with the
//! value a model in Rust works out. Made from a fixed seed, so a failure repeats.

use cas::project::{translate, InMemory};
use cas::run::{run_translated, shown_line, Clock, Saves, Stop};
use std::cell::RefCell;

struct Rng(u64);

impl Rng {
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

/// A sum of numbers and the locks before `upto` (by number), with its value.
fn sum(rng: &mut Rng, upto: usize, values: &[i64], depth: usize) -> (String, i64) {
    if depth > 2 || rng.below(3) == 0 {
        if upto > 0 && rng.below(3) != 0 {
            let n = rng.below(upto);
            return (format!("lock{n}"), values[n]);
        }
        let n = rng.below(9) as i64 + 1;
        return (n.to_string(), n);
    }
    let (left, a) = sum(rng, upto, values, depth + 1);
    let (right, b) = sum(rng, upto, values, depth + 1);
    match rng.below(5) {
        0 => (format!("{left} + {right}"), a + b),
        1 => (format!("{left} - ({right})"), a - b),
        2 => (format!("({left}) * ({right})"), a * b),
        3 => (format!("-({left})"), -a),
        _ => (
            format!("({left}) % {}", b.abs() + 1),
            a.rem_euclid(b.abs() + 1),
        ),
    }
}

fn run(files: InMemory, main: &str) -> String {
    let mut files = files;
    let built = translate("main.cas", "main", main, &mut files, false);
    let program = match &built.result {
        Ok(program) => program,
        Err(mistakes) => panic!("mistakes: {mistakes:?}\n{main}\n{:?}", files.files),
    };
    let out = RefCell::new(String::new());
    let mut shown = |stop: Stop| out.borrow_mut().push_str(&shown_line(&built.names, &stop));
    let mut printed = Vec::new();
    run_translated(
        program,
        &mut printed,
        &mut shown,
        Clock {
            step: Some(0.25),
            frames: Some(2),
        },
        &Saves::Memory,
    )
    .expect("the program runs");
    let problems = out.borrow().clone();
    assert!(problems.is_empty(), "{problems}");
    String::from_utf8(printed).unwrap()
}

#[test]
fn locks_from_locks_in_other_files_are_ready() {
    let mut rng = Rng(0x10c4_0048);
    for _ in 0..60 {
        let count = rng.below(10) + 2;
        let file_count = rng.below(4) + 1;
        let mut values = Vec::new();
        let mut lines: Vec<Vec<String>> = vec![Vec::new(); file_count];
        let mut uses: Vec<Vec<String>> = vec![Vec::new(); file_count];
        let mut home = Vec::new();
        for n in 0..count {
            let (mut text, mut value) = sum(&mut rng, n, &values, 0);
            // Kept well within what an int holds.
            if value.abs() > 1_000_000 {
                (text, value) = ("7".to_string(), 7);
            }
            values.push(value);
            let file = rng.below(file_count);
            home.push(file);
            lines[file].push(format!("export lock int lock{n}: {text};"));
            for word in text.split(|c: char| !c.is_alphanumeric()) {
                if word.starts_with("lock") && !uses[file].contains(&word.to_string()) {
                    uses[file].push(word.to_string());
                }
            }
        }
        // Each file brings in the locks it uses from the others, in whatever order.
        let mut files = InMemory::default();
        let mut main = String::new();
        let every: Vec<String> = (0..count).map(|n| format!("lock{n}")).collect();
        for file in 0..file_count {
            let mut text = String::new();
            let mut wanted = uses[file].clone();
            if file == 0 {
                wanted = every.clone();
            }
            for name in wanted {
                let n: usize = name[4..].parse().unwrap();
                if home[n] != file {
                    text.push_str(&format!("import {name} from \"f{}\";\n", home[n]));
                }
            }
            for line in &lines[file] {
                text.push_str(line);
                text.push('\n');
            }
            if file == 0 {
                text.push_str("single module Map {\n");
                for name in &every {
                    text.push_str(&format!("    int {name}Here: {name};\n"));
                }
                text.push_str("}\n");
                for name in &every {
                    text.push_str(&format!("print(Map.{name}Here);\n"));
                }
            }
            text.push_str("end\n");
            if file == 0 {
                main = text;
            } else {
                files.files.insert(format!("f{file}"), text);
            }
        }
        // The main file is `f0` to the others.
        let main = main.replace("from \"f0\"", "from \"main\"");
        let fixed: Vec<(String, String)> = files
            .files
            .iter()
            .map(|(k, v)| (k.clone(), v.replace("from \"f0\"", "from \"main\"")))
            .collect();
        let mut files = InMemory::default();
        for (k, v) in fixed {
            files.files.insert(k, v);
        }
        let printed = run(files, &main);
        let expected: String = values.iter().map(|v| format!("{v}\n")).collect();
        assert_eq!(printed, expected, "{main}");
    }
}
