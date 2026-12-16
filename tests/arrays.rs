//! Arrays have two forms underneath: a plain, fast Luau list for arrays that only use
//! positions, and a fuller form that a list switches to, in place, when it gets a chosen key or
//! loses an item from the middle. Both must give the same answers, and both must keep Cas's
//! rules: keys never change by themselves, and items stay in the order they were added.
//!
//! Random mixes of `add`, `remove` (by key and by value), keys given values and `clear` are run on an array in each
//! form, and checked against a small model of the rules written here in Rust. The random
//! numbers come from a fixed seed, so a failure happens again on every run.

/// Frames of a quarter of a second, and never more than a few hundred, so every run ends.
const CLOCK: cas::run::Clock = cas::run::Clock {
    step: Some(0.25),
    frames: Some(400),
};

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

/// A key, as the model keeps it.
#[derive(Clone, PartialEq, Debug)]
enum Key {
    Whole(i64),
    Text(&'static str),
    Option(&'static str),
}

impl Key {
    /// As written in a Cas program.
    fn written(&self) -> String {
        match self {
            Key::Whole(n) => n.to_string(),
            Key::Text(t) => format!("\"{t}\""),
            Key::Option(o) => format!("S.{o}"),
        }
    }

    /// As Cas shows it inside an array.
    fn shown(&self) -> String {
        match self {
            Key::Whole(n) => n.to_string(),
            Key::Text(t) => format!("\"{t}\""),
            Key::Option(o) => o.to_string(),
        }
    }
}

/// The rules for arrays, kept plainly: items in the order added, each with its key.
#[derive(Default)]
struct Model {
    items: Vec<(Key, i64)>,
}

impl Model {
    fn set(&mut self, key: Key, value: i64) {
        match self.items.iter_mut().find(|(k, _)| *k == key) {
            Some(item) => item.1 = value,
            None => self.items.push((key, value)),
        }
    }

    /// `add` gives the next whole-number key: one more than the largest, or 0.
    fn add(&mut self, value: i64) {
        let next = self
            .items
            .iter()
            .filter_map(|(k, _)| match k {
                Key::Whole(n) => Some(n + 1),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            .max(0);
        self.items.push((Key::Whole(next), value));
    }

    fn remove(&mut self, key: &Key) {
        self.items.retain(|(k, _)| k != key);
    }

    /// `remove(value: v)` takes out only the first item, in the order added, that is `v`.
    fn remove_value(&mut self, value: i64) {
        if let Some(i) = self.items.iter().position(|(_, v)| *v == value) {
            self.items.remove(i);
        }
    }

    fn get(&self, key: &Key) -> String {
        self.items
            .iter()
            .find(|(k, _)| k == key)
            .map_or("nothing".to_string(), |(_, v)| v.to_string())
    }

    /// The array as `print` shows it: positions on their own when the keys are just 0, 1,
    /// 2… in order, and every key otherwise.
    fn shown(&self) -> String {
        let positions = self
            .items
            .iter()
            .enumerate()
            .all(|(i, (k, _))| *k == Key::Whole(i as i64));
        let parts: Vec<String> = self
            .items
            .iter()
            .map(|(k, v)| {
                if positions {
                    v.to_string()
                } else {
                    format!("{}: {v}", k.shown())
                }
            })
            .collect();
        format!("[{}]", parts.join(", "))
    }
}

/// The values each round asks about with `has(value: …)`.
const VALUES: [i64; 3] = [0, 5, 11];

fn random_key(random: &mut Random) -> Key {
    match random.below(10) {
        0 => Key::Text(["a", "b", "c"][random.below(3)]),
        1 => Key::Option(["A", "B"][random.below(2)]),
        2 => Key::Whole(-1),
        _ => Key::Whole(random.below(8) as i64),
    }
}

fn run(source: &str) -> String {
    let mut out = Vec::new();
    if let Err(stop) = cas::run::run(source, &mut out, CLOCK) {
        panic!("{source}\n{stop:?}");
    }
    String::from_utf8(out).unwrap()
}

#[test]
fn random_mixes_keep_keys_and_order_in_both_forms() {
    let mut random = Random(0xa77a_7500_0000_0005);
    for _ in 0..120 {
        let mut model = Model::default();
        // `fast` starts as a plain list; `full` is made to switch to the fuller form first.
        let mut source = String::from(
            "state S = [A, B];\nArray(int) fast: [];\nArray(int) full: [];\n\
             full[\"x\"]: 0;\nfull.remove(key: \"x\");\nstring keys: \"\";\n",
        );
        let mut expected = String::new();
        let watched = [Key::Whole(0), Key::Whole(1), Key::Whole(3), Key::Text("a")];
        for step in 0..40 {
            let op = match random.below(20) {
                0..=6 => {
                    let v = random.below(12) as i64;
                    model.add(v);
                    format!("add({v});")
                }
                7..=11 => {
                    let k = random_key(&mut random);
                    model.remove(&k);
                    format!("remove(key: {});", k.written())
                }
                // Removing the first item with a value, in the order added.
                15..=16 => {
                    let v = random.below(12) as i64;
                    model.remove_value(v);
                    format!("remove(value: {v});")
                }
                // Removing the last item, which keeps a plain list plain.
                12..=13 => {
                    let last = model.items.last().map(|(k, _)| k.clone());
                    let k = last.unwrap_or(Key::Whole(0));
                    model.remove(&k);
                    format!("remove(key: {});", k.written())
                }
                14 if step % 13 == 0 => {
                    model.items.clear();
                    "clear();".to_string()
                }
                _ => {
                    let k = random_key(&mut random);
                    let v = random.below(12) as i64;
                    let written = k.written();
                    model.set(k, v);
                    format!("[{written}]: {v};")
                }
            };
            for name in ["fast", "full"] {
                let line = if op.starts_with('[') {
                    format!("{name}{op}\n")
                } else {
                    format!("{name}.{op}\n")
                };
                source.push_str(&line);
                // What it holds, its count, some keys, and a loop through it.
                source.push_str(&format!(
                    "print({name}, {name}.count(), {name}.first(), {name}.last());\n"
                ));
                let asks: Vec<String> = watched
                    .iter()
                    .map(|k| format!("{name}.has(key: {0}), {name}.get({0})", k.written()))
                    .chain(VALUES.iter().map(|v| format!("{name}.has(value: {v})")))
                    .collect();
                source.push_str(&format!("print({});\n", asks.join(", ")));
                source.push_str(&format!(
                    "keys: \"\";\nloop (key k, int v in {name}) {{ keys +: \"{{k}}={{v}} \"; }}\nprint(keys);\n"
                ));
                // The model's answers.
                let first = model
                    .items
                    .first()
                    .map_or("nothing".into(), |i| i.1.to_string());
                let last = model
                    .items
                    .last()
                    .map_or("nothing".into(), |i| i.1.to_string());
                expected.push_str(&format!(
                    "{} {} {first} {last}\n",
                    model.shown(),
                    model.items.len()
                ));
                let answers: Vec<String> = watched
                    .iter()
                    .map(|k| {
                        let has = model.items.iter().any(|(m, _)| m == k);
                        format!("{has} {}", model.get(k))
                    })
                    .chain(
                        VALUES
                            .iter()
                            .map(|v| model.items.iter().any(|(_, m)| m == v).to_string()),
                    )
                    .collect();
                expected.push_str(&format!("{}\n", answers.join(" ")));
                let keys: String = model
                    .items
                    .iter()
                    .map(|(k, v)| {
                        let k = match k {
                            Key::Text(t) => t.to_string(),
                            other => other.shown(),
                        };
                        format!("{k}={v} ")
                    })
                    .collect();
                expected.push_str(&format!("{keys}\n"));
            }
        }
        source.push_str("end\n");
        // Each round is printed for `fast`, then `full`; both must match the model.
        assert_eq!(run(&source), expected, "\n{source}");
    }
}

#[test]
fn removing_from_the_middle_leaves_a_gap_and_add_goes_after_the_largest_key() {
    let out = run(
        "Array(int) a: [10, 20, 30];\na.remove(key: 1);\na.add(40);\na.remove(key: 3);\n\
         a.add(50);\nprint(a);\nArray(int) b: [10, 20, 30];\nb.remove(key: 2);\nb.add(60);\nprint(b);\n\
         Array(int) c: [5: 1];\nc.remove(key: 5);\nc.add(2);\nprint(c);\nend\n",
    );
    assert_eq!(out, "[0: 10, 2: 30, 3: 50]\n[10, 20, 60]\n[2]\n");
}

#[test]
fn many_removals_keep_order_and_keys() {
    // Enough removals for the fuller form to tidy away the gaps it keeps.
    let out = run(
        "Array(int) a: [];\nloop (int i in 0..99) { a[\"k{i}\"]: i; }\n\
         loop (int i in 0..99) { is i % 10 != 3? then { a.remove(key: \"k{i}\"); } }\n\
         a.add(7);\na[\"k3\"]: 33;\nprint(a, a.count());\nend\n",
    );
    assert_eq!(
        out,
        "[\"k3\": 33, \"k13\": 13, \"k23\": 23, \"k33\": 33, \"k43\": 43, \"k53\": 53, \"k63\": 63, \
         \"k73\": 73, \"k83\": 83, \"k93\": 93, 0: 7] 11\n"
    );
}
