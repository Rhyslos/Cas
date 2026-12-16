//! `cas format` must never change what a program does:
//!
//! - every program in `tests/format/` must be laid out exactly as its `.formatted` file says;
//! - every program in `tests/run/`, laid out, must print exactly what it printed before (a
//!   problem's line number traced back to the line it was on before);
//! - laying out twice gives the same text as once, and only spaces and line breaks change;
//! - programs with their spaces and indents shuffled at random, and random broken programs,
//!   must give the same layout, or be left alone with their mistakes, never crash.
//!
//! `CAS_BLESS=1 cargo test --test format` writes the `.formatted` files from what Cas does
//! now. Read every one it writes before keeping it.

use std::fs;
use std::path::{Path, PathBuf};

use cas::format::{format, same_tokens};
use cas::run::{report, run, Clock};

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

fn vr_files(folder: &str) -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(folder);
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "cas"))
        .collect();
    files.sort();
    files
}

/// Every `.cas` in the projects' folders.
fn project_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|e| e == "cas") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("projects"),
        &mut found,
    );
    found.sort();
    found
}

fn tokens(source: &str) -> Vec<cas::token::Token> {
    let mut mistakes = cas::mistake::Mistakes::default();
    cas::lexer::lex(source, &mut mistakes)
}

/// The clock a run test uses: as `tests/suite.rs` does.
fn clock_for(source: &str) -> Clock {
    let mut clock = Clock::fixed(0.25, Some(2000));
    let first = source.lines().next().unwrap_or_default();
    if let Some(options) = first.strip_prefix("-- cas run") {
        let words: Vec<&str> = options.split_whitespace().collect();
        for pair in words.chunks(2) {
            match pair {
                ["--step", step] => clock.step = Some(step.parse().unwrap()),
                ["--frames", n] => clock.frames = Some(n.parse().unwrap()),
                _ => panic!("unreadable `-- cas run` line"),
            }
        }
    }
    clock
}

fn printed(source: &str) -> String {
    let mut out = Vec::new();
    let result = run(source, &mut out, clock_for(source));
    let out = String::from_utf8(out).unwrap();
    match result {
        Ok(()) => out,
        Err(stop) => format!(
            "{out}(didn't run to its end)\n{}",
            report("program.cas", &stop)
        ),
    }
}

/// `text`, printed by the laid-out program, with every "line N" given the original line it
/// came from: the last original line starting at or before it. A line opened onto several
/// (`is x? then { a(); }`) has its insides below where it starts.
fn lines_back(text: &str, lines: &[usize]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("line ") {
        out.push_str(&rest[..at + 5]);
        rest = &rest[at + 5..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(n) = digits.parse::<usize>() {
            let back = lines.iter().rposition(|&at| at <= n).map_or(n, |i| i + 1);
            out.push_str(&back.to_string());
            rest = &rest[digits.len()..];
        }
    }
    out.push_str(rest);
    out
}

#[test]
fn programs_are_laid_out_as_their_formatted_files_say() {
    let bless = std::env::var_os("CAS_BLESS").is_some();
    let mut failures = Vec::new();
    let files = vr_files("format");
    assert!(!files.is_empty());
    for file in &files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let source = fs::read_to_string(file).unwrap();
        let got = match format(&source) {
            Ok(f) => f.text,
            Err(mistakes) => format!(
                "(left as it is)\n{}",
                cas::mistake::as_text(&name, &mistakes)
            ),
        };
        let expected = file.with_extension("formatted");
        if bless {
            fs::write(&expected, &got).unwrap();
            continue;
        }
        match fs::read_to_string(&expected) {
            Ok(want) if want.replace("\r\n", "\n") == got => {}
            Ok(want) => failures.push(format!(
                "tests/format/{name}\n--- expected ---\n{want}--- got ---\n{got}"
            )),
            Err(_) => failures.push(format!("tests/format/{name} has no .formatted file")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_run_program_prints_the_same_once_laid_out() {
    let mut failures = Vec::new();
    for file in vr_files("run") {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let source = fs::read_to_string(&file).unwrap();
        let formatted = match format(&source) {
            Ok(f) => f,
            Err(m) => {
                failures.push(format!("{name} wasn't laid out: {m:?}"));
                continue;
            }
        };
        let before = printed(&source);
        let after = lines_back(&printed(&formatted.text), &formatted.lines);
        if before != after {
            failures.push(format!(
                "{name}\n--- before ---\n{before}--- after ---\n{after}--- laid out ---\n{}",
                formatted.text
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every test program that can be read: laid out twice is the same as once, and the tokens
/// are the same. Programs with mistakes the parser finds are left alone.
#[test]
fn laying_out_twice_changes_nothing_and_keeps_every_token() {
    let mut files = vr_files("run");
    files.extend(vr_files("mistakes"));
    files.extend(vr_files("format"));
    files.extend(project_files());
    let mut laid_out = 0;
    for file in files {
        let source = fs::read_to_string(&file).unwrap();
        let Ok(once) = format(&source) else { continue };
        laid_out += 1;
        let twice = format(&once.text).expect("laid out text reads again");
        assert_eq!(once.text, twice.text, "{} changes again", file.display());
        assert!(
            same_tokens(&tokens(&source), &tokens(&once.text)),
            "{} lost or changed a token",
            file.display()
        );
        assert_eq!(
            source.matches("--").count(),
            once.text.matches("--").count(),
            "{} lost a comment",
            file.display()
        );
    }
    assert!(laid_out > 150, "only {laid_out} programs were laid out");
}

/// Shuffles the spaces in a program: random spaces between tokens (never inside one, and
/// never before a comment, whose spaces are kept as written) and random indents. The later
/// lines of a comment over several lines are kept as written, as is a gap holding a comment.
fn shuffle_spaces(source: &str, random: &mut Random) -> String {
    let lines: Vec<&str> = source.split('\n').collect();
    let (toks, comments) =
        cas::lexer::lex_with_comments(source, 0, &mut cas::mistake::Mistakes::default());
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let number = i + 1;
        let inside_a_comment = comments
            .iter()
            .any(|c| c.pos.line < number && number <= c.last.line);
        if inside_a_comment {
            out.push_str(line);
            if i + 1 < lines.len() {
                out.push('\n');
            }
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        let on_line: Vec<&cas::token::Token> =
            toks.iter().filter(|t| t.pos.line == number).collect();
        out.push_str(&" ".repeat(random.below(9)));
        let mut at = 0;
        for (k, t) in on_line.iter().enumerate() {
            let start = t.pos.column - 1;
            if k == 0 {
                // A comment written before the line's first token stays before it.
                let before: String = chars[..start].iter().collect();
                if before.contains("--") {
                    out.push_str(before.trim_start());
                }
            }
            if k > 0 {
                let gap: String = chars[at..start].iter().collect();
                // Words and numbers need a space between them; any other pair can lose it.
                let needs = !gap.is_empty() || random.below(2) == 0;
                if gap.contains("--") {
                    out.push_str(&gap);
                } else if needs {
                    out.push_str(&" ".repeat(1 + random.below(3)));
                }
            }
            out.extend(&chars[start..t.last.column]);
            at = t.last.column;
        }
        out.extend(&chars[at..]);
        if i + 1 < lines.len() {
            out.push('\n');
        }
    }
    out
}

#[test]
fn shuffled_spaces_give_the_same_layout() {
    let mut random = Random(0x5eed_f0a7);
    for file in vr_files("run") {
        let source = fs::read_to_string(&file).unwrap();
        let want = format(&source).unwrap().text;
        for _ in 0..3 {
            let shuffled = shuffle_spaces(&source, &mut random);
            // Removing a space between two words or numbers joins them: those don't compare.
            if !same_tokens(&tokens(&source), &tokens(&shuffled)) {
                continue;
            }
            let got = format(&shuffled)
                .unwrap_or_else(|m| panic!("{}: {m:?}\n{shuffled}", file.display()))
                .text;
            assert_eq!(got, want, "{}, shuffled:\n{shuffled}", file.display());
        }
    }
}

/// Pieces of Cas, to make random programs from.
const PIECES: &[&str] = &[
    "print(",
    ")",
    ";",
    ",",
    "{",
    "}",
    "[",
    "]",
    "\n",
    " ",
    "-- note\n",
    "1",
    "-",
    "x",
    "int x: ",
    "is x > 1? then {",
    "} or {",
    "loop 3 {",
    "state S = [A, B [C]];",
    "\"text {x}\"",
    // New in 0.29: comments over several lines, and text in single quotes.
    "--[[ a\nb ]]",
    "--[[c]]",
    "--[[",
    "]]",
    "'text {x}'",
    "'it\\'s'",
    "'",
    "+",
    "..",
    ".",
    "?",
    ":",
    "=>",
    "Array(int) a: [1, 2];",
    "a[0]",
    "method m() {",
    "return -x;",
    "end",
];

#[test]
fn random_programs_lay_out_or_are_left_alone() {
    let mut random = Random(0xfa11_0f7e);
    let mut laid_out = 0;
    for _ in 0..3000 {
        let mut source = String::new();
        for _ in 0..random.below(40) {
            source.push_str(PIECES[random.below(PIECES.len())]);
        }
        if random.below(2) == 0 {
            source.push_str("\nend");
        }
        if let Ok(once) = format(&source) {
            laid_out += 1;
            assert!(
                same_tokens(&tokens(&source), &tokens(&once.text)),
                "{source}"
            );
            assert_eq!(format(&once.text).unwrap().text, once.text, "{source}");
        }
    }
    assert!(laid_out > 0);
}
