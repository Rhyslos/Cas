//! Very long and very deep programs: sums of thousands of values, text joined from thousands of
//! pieces, values and blocks nested right up to the most Cas allows, and past it. Each long
//! one must run and print the right answer; each one past the most must be pointed out with a
//! plain mistake, never crash the translator. The programs are made here rather than kept as
//! files, since they're thousands of values long.

use cas::parser::{MOST_JOINED, MOST_NESTED};
use cas::run::{run, Clock, Stop};

/// What a program prints, or its mistakes and problems as text.
fn output(source: &str) -> String {
    let mut out = Vec::new();
    let result = run(source, &mut out, Clock::fixed(0.25, Some(100)));
    let mut text = String::from_utf8(out).expect("printed text");
    match result {
        Ok(()) => {}
        Err(Stop::Mistakes(mistakes)) => {
            for m in mistakes {
                text.push_str(&format!("line {}: {}\n", m.pos.line, m.message));
            }
        }
        Err(Stop::Problem { message, .. }) => text.push_str(&format!("stopped: {message}\n")),
    }
    text
}

fn joined(piece: &str, sign: &str, count: usize) -> String {
    vec![piece; count].join(sign)
}

#[test]
fn long_sums_run() {
    let ones = joined("1", " + ", 2000);
    assert_eq!(output(&format!("int x: {ones};\nprint(x);\nend")), "2000\n");
    let mixed = (0..2000)
        .map(|i| if i % 2 == 0 { "a" } else { "2" })
        .collect::<Vec<_>>()
        .join(" + ");
    assert_eq!(
        output(&format!("int a: 1;\nint x: {mixed};\nprint(x);\nend")),
        "3000\n"
    );
    let minus = format!("int x: 5000{};\nprint(x);\nend", " - 1".repeat(2000));
    assert_eq!(output(&minus), "3000\n");
    let floats = joined("f", " + ", 2000);
    assert_eq!(
        output(&format!(
            "float f: 0.5;\nfloat x: {floats};\nprint(x);\nend"
        )),
        "1000.0\n"
    );
    let times = format!("float x: 1{};\nprint(x);\nend", " * 2 / 2".repeat(1000));
    assert_eq!(output(&times), "1.0\n");
}

#[test]
fn long_sums_still_check_every_step() {
    // Going past the biggest `int` stops the program even in the middle of a long sum.
    let big = format!(
        "int big: 9007199254740990;\nint x: big{};\nprint(x);\nend",
        " + 1".repeat(100)
    );
    let shown = output(&big);
    assert!(shown.contains("went past 9,007,199,254,740,991"), "{shown}");
    // A `nothing` far along a long sum is named.
    let nothing = format!(
        "int a: 1;\nint gap: nothing;\nint x: a{} + gap;\nprint(x);\nend",
        " + a".repeat(500)
    );
    let shown = output(&nothing);
    assert!(
        shown.contains("gap is nothing, so it can't be added to a + … + a."),
        "{shown}"
    );
}

#[test]
fn long_joined_text_runs() {
    let pieces = joined("\"a\"", " + ", 2000);
    assert_eq!(
        output(&format!("string s: {pieces};\nprint(s.count());\nend")),
        "2000\n"
    );
    let with_numbers = format!(
        "int n: 7;\nstring s: \"s\"{};\nprint(s.count());\nend",
        " + n".repeat(2000)
    );
    assert_eq!(output(&with_numbers), "2001\n");
    let values = vec!["{n}"; 2000].join(" ");
    assert_eq!(
        output(&format!(
            "int n: 7;\nstring s: \"{values}\";\nprint(s.count());\nend"
        )),
        "3999\n"
    );
    // Nothing joined into text, far along, is still empty.
    let with_nothing = format!(
        "string gap: nothing;\nstring s: \"x\"{} + gap;\nprint(s.count());\nend",
        " + \"y\"".repeat(300)
    );
    assert_eq!(output(&with_nothing), "301\n");
}

#[test]
fn long_questions_and_fallbacks_run() {
    let both = joined("yes", " && ", 2000);
    assert_eq!(
        output(&format!("bool yes: true;\nprint({both});\nend")),
        "true\n"
    );
    let either = joined("no", " || ", 2000);
    assert_eq!(
        output(&format!("bool no: false;\nprint({either} || true);\nend")),
        "true\n"
    );
    // `&&` still stops at the first `false`: the method after it is never called.
    let stops = format!(
        "method bool loud() {{ print(\"called\"); return true; }}\nbool no: false;\nprint(no{});\nend",
        " && loud()".repeat(100)
    );
    assert_eq!(output(&stops), "false\n");
    let fallbacks = joined("gap", " ?? ", 2000);
    assert_eq!(
        output(&format!("int gap: nothing;\nprint({fallbacks} ?? 5);\nend")),
        "5\n"
    );
    let eithers: String = (0..MOST_NESTED - 2)
        .map(|i| format!("either no? {i} or "))
        .collect();
    assert_eq!(
        output(&format!("bool no: false;\nprint({eithers}7);\nend")),
        "7\n"
    );
}

#[test]
fn deep_values_run() {
    let depth = MOST_NESTED - 2;
    let brackets = format!("print({}1{});\nend", "(".repeat(depth), ")".repeat(depth));
    assert_eq!(output(&brackets), "1\n");
    let calls = format!(
        "method int f(int n) {{ return n + 1; }}\nprint({}0{});\nend",
        "f(".repeat(depth),
        ")".repeat(depth)
    );
    assert_eq!(output(&calls), format!("{depth}\n"));
    let minus = format!("print({}1);\nend", "- ".repeat(depth));
    assert_eq!(output(&minus), "1\n");
    let not = format!("print({}true);\nend", "not ".repeat(depth));
    assert_eq!(output(&not), "true\n");
    let tools = format!(
        "string s: \" a \";\nprint(s{});\nend",
        ".trim()".repeat(depth)
    );
    assert_eq!(output(&tools), "a\n");
    let lists = format!(
        "Array x: {}1{};\nprint(x.count());\nend",
        "[".repeat(depth),
        "]".repeat(depth)
    );
    assert_eq!(output(&lists), "1\n");
    let types = format!(
        "Array{}(int{} x: [];\nprint(x.count());\nend",
        "(Array".repeat(depth - 2),
        ")".repeat(depth - 1)
    );
    assert_eq!(output(&types), "0\n");
}

#[test]
fn long_lists_and_prints_run() {
    let items: Vec<String> = (0..1000).map(|i| format!("a + {i}")).collect();
    let list = format!(
        "int a: 1;\nArray(int) x: [{}];\nprint(x.count(), x[999]);\nend",
        items.join(", ")
    );
    assert_eq!(output(&list), "1000 1000\n");
    let values: Vec<String> = (0..300).map(|i| format!("a + {i}")).collect();
    let print = format!("int a: 0;\nprint({});\nend", values.join(", "));
    let expected: Vec<String> = (0..300).map(|i| i.to_string()).collect();
    assert_eq!(output(&print), format!("{}\n", expected.join(" ")));
    // The most values a method takes.
    let params: Vec<String> = (0..100).map(|i| format!("int p{i}")).collect();
    let args: Vec<String> = (0..100).map(|i| i.to_string()).collect();
    let most = format!(
        "method int last({}) {{ return p99; }}\nprint(last({}));\nend",
        params.join(", "),
        args.join(", ")
    );
    assert_eq!(output(&most), "99\n");
}

#[test]
fn deep_blocks_run() {
    let depth = MOST_NESTED - 2;
    let loops = format!(
        "{}print(1);\n{}end",
        "loop 1 {\n".repeat(depth),
        "}\n".repeat(depth)
    );
    assert_eq!(output(&loops), "1\n");
    // `return`, `stop` and `skip` deep inside, each leaving the right block.
    let leaving = format!(
        "int c: 0;\nmethod int find() {{\n{}return 7;\n{}return 0;\n}}\n\
         loop (int i: 0; i < 3; i +: 1) {{\n{}c +: 1;\nis i == 0? then {{ skip; }}\nis i == 2? then {{ stop; }}\nprint(\"round\", i);\n{}}}\n\
         print(find(), c);\nend",
        "loop 1 {\n".repeat(depth - 5),
        "}\n".repeat(depth - 5),
        "is true? then {\n".repeat(depth - 5),
        "}\n".repeat(depth - 5)
    );
    assert_eq!(output(&leaving), "round 1\n7 3\n");
    // Counting loops inside each other, each round with its own counter.
    let counting: String = (0..60)
        .map(|i| format!("loop (int i{i}: 0; i{i} < 1; i{i} +: 1) {{\n"))
        .collect();
    let program = format!(
        "int c: 0;\n{counting}c +: 1;\n{}print(c);\nend",
        "}\n".repeat(60)
    );
    assert_eq!(output(&program), "1\n");
}

#[test]
fn too_deep_is_a_plain_mistake() {
    let message = format!("This is nested more than {MOST_NESTED} deep");
    let cases = [
        format!("int x: {}1{};\nend", "(".repeat(2000), ")".repeat(2000)),
        format!(
            "{}print(1);\n{}end",
            "loop 1 {\n".repeat(5000),
            "}\n".repeat(5000)
        ),
        format!("print({}1);\nend", "- ".repeat(5000)),
        format!("string s: \"a\";\nprint(s{});\nend", ".trim()".repeat(5000)),
        format!("Array x: {}1{};\nend", "[".repeat(5000), "]".repeat(5000)),
        format!("Array{} x: [];\nend", "(Array".repeat(5000)),
        format!(
            "state S = [{}A{}];\nend",
            "A [".repeat(5000),
            "]".repeat(5000)
        ),
        format!("print({}1);\nend", "either true? 1 or ".repeat(5000)),
        // Unclosed, and still only the one mistake.
        format!("int x: {}1;\nend", "(".repeat(5000)),
    ];
    for case in cases {
        let shown = output(&case);
        assert!(shown.contains(&message), "{shown}");
        assert_eq!(shown.lines().count(), 1, "{shown}");
    }
    let text = format!("print(\"{}\");\nend", "{\"x".repeat(5000));
    assert!(output(&text).contains("This text is nested more than"));
}

#[test]
fn too_long_is_a_plain_mistake() {
    let long = joined("1", " + ", MOST_JOINED + 1);
    let shown = output(&format!("int x: {long};\nend"));
    assert!(shown.contains("joins more than"), "{shown}");
    // Long sums inside brackets inside long sums count together.
    let half = joined("1", " + ", MOST_JOINED / 2 + 10);
    let shown = output(&format!("int x: ({half}) + ({half});\nend"));
    assert!(shown.contains("joins more than"), "{shown}");
    // Separate statements each have their own count, however long the program.
    let line = format!("x +: {};\n", joined("1", " + ", 1000));
    let program = format!("int x: 0;\n{}print(x);\nend", line.repeat(30));
    let shown = output(&program);
    assert_eq!(shown, "30000\n");
}

#[test]
fn the_most_joined_runs_on_a_small_thread() {
    // The translator makes its own room, so even a thread with little (like a Windows
    // program's first thread, 1 MB) can translate the longest statement Cas reads.
    let long = joined("a", " + ", MOST_JOINED); // the most values one statement joins
    let source = format!("int a: 1;\nint x: {long};\nprint(x);\nend");
    let deep = format!(
        "int x: {}1{};\nprint(x);\nend",
        "(".repeat(MOST_NESTED - 2),
        ")".repeat(MOST_NESTED - 2)
    );
    std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || {
            assert!(cas::translate(&source).is_ok());
            assert!(cas::translate(&deep).is_ok());
            assert!(!cas::check(&format!("int x: {}1;\nend", "(".repeat(100_000))).is_empty());
        })
        .expect("a thread")
        .join()
        .expect("translated without running out of room");
}

#[test]
fn a_deep_file_nearby_never_stops_another_files_check() {
    // Cas reads the project's other files to say where an unknown name is made; one nested
    // far too deep must not stop that.
    let mut files = cas::project::InMemory::default();
    files.files.insert(
        "deep".to_string(),
        format!(
            "export int helper: 1;\nint x: {}1;\nend",
            "(".repeat(100_000)
        ),
    );
    files.files.insert(
        "long".to_string(),
        format!("int y: {};\nend", joined("1", " + ", MOST_JOINED * 3)),
    );
    let main = "print(helper);\nend";
    files.files.insert("main".to_string(), main.to_string());
    let built = cas::project::translate("main.cas", "main", main, &mut files, false);
    let mistakes = built.result.err().expect("helper isn't imported");
    assert_eq!(mistakes.len(), 1);
    assert!(
        mistakes[0].message.contains("import helper from \"deep\""),
        "{}",
        mistakes[0].message
    );
}
