//! `cas info`, what every name in a program is, for editors:
//!
//! - every program in `tests/info/` (and the projects in `tests/info/project/` and, run inside a
//!   host, `tests/info/hosted/`) gives exactly
//!   the JSON in its `.json` file (without the list of ready-made tools, which is the same for
//!   every program);
//! - **renaming is safe:** in every program in `tests/run/` and every project in
//!   `tests/projects/`, every name defined is renamed at its definition and at every use
//!   `cas info` lists, all at once, and the program must print exactly what it printed
//!   before (with the new names put back in what it prints);
//! - every use points at a definition of the same name, and every program in `tests/mistakes/`,
//!   and random broken ones, give their JSON without crashing;
//! - a program of 5,000 lines is quick.
//!
//! `CAS_BLESS=1 cargo test --test info` writes the `.json` files from what Cas does now.
//! Read every one it writes before keeping it.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use cas::info::{as_json, gather, gather_hosted, info_hosted, Info};
use cas::project::{Host, InMemory};
use cas::run::{report, report_in, run, run_translated, Clock, Saves};

fn tests_folder(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name)
}

fn vr_files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "cas"))
        .collect();
    files.sort();
    files
}

fn info_of(shown: &str, source: &str) -> Info {
    gather(shown, "main", source, &mut InMemory::default())
}

/// The JSON without its list of tools.
fn without_tools(json: &str) -> String {
    match json.find("  \"tools\": [") {
        Some(at) => format!("{}\n}}\n", json[..at].trim_end().trim_end_matches(',')),
        None => json.to_string(),
    }
}

fn compare(expected: &Path, got: &str, failures: &mut Vec<String>) {
    if std::env::var_os("CAS_BLESS").is_some() {
        fs::write(expected, got).unwrap();
        return;
    }
    match fs::read_to_string(expected) {
        Ok(want) if want.replace("\r\n", "\n") == got => {}
        Ok(want) => failures.push(format!(
            "{}\n--- expected ---\n{want}--- got ---\n{got}",
            expected.display()
        )),
        Err(_) => failures.push(format!(
            "{} is missing. It gives:\n{got}",
            expected.display()
        )),
    }
}

#[test]
fn programs_give_their_json_files() {
    let mut failures = Vec::new();
    let folder = tests_folder("info");
    for file in vr_files(&folder) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let source = fs::read_to_string(&file).unwrap();
        let got = without_tools(&as_json(&info_of(&name, &source)));
        compare(&file.with_extension("json"), &got, &mut failures);
    }
    // A project: the first file imports from another.
    let project = folder.join("project");
    let mut files = InMemory::default();
    for file in vr_files(&project) {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        files.files.insert(name, fs::read_to_string(&file).unwrap());
    }
    let main = files.files["main"].clone();
    let got = without_tools(&as_json(&gather("main.cas", "main", &main, &mut files)));
    compare(&project.join("main.json"), &got, &mut failures);
    // A game with libraries in its `libraries/` folder (0.25): their files are named from the
    // game's folder, and what they share points at their own files.
    let library = folder.join("library");
    let mut files = InMemory::default();
    fn all_vr(at: &Path, from: &Path, files: &mut InMemory) {
        let mut entries: Vec<PathBuf> = fs::read_dir(at)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                all_vr(&path, from, files);
            } else if path.extension().is_some_and(|e| e == "cas") {
                let name = path.strip_prefix(from).unwrap().with_extension("");
                let name = name.to_string_lossy().replace('\\', "/");
                files.files.insert(name, fs::read_to_string(&path).unwrap());
            }
        }
    }
    all_vr(&library, &library, &mut files);
    let main = files.files["main"].clone();
    let got = without_tools(&as_json(&gather("main.cas", "main", &main, &mut files)));
    compare(&library.join("main.json"), &got, &mut failures);
    // A program run inside a host, which gives every module `entity` from its library `game`.
    let hosted = folder.join("hosted");
    let mut files = InMemory::default();
    for file in vr_files(&hosted) {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        files.files.insert(name, fs::read_to_string(&file).unwrap());
    }
    let main = files.files["main"].clone();
    let info = gather_hosted("main.cas", "main", &main, &mut files, &game_host());
    assert!(
        info.mistakes.is_empty(),
        "a hosted program has no false mistakes: {:?}",
        info.mistakes.iter().map(|m| &m.message).collect::<Vec<_>>()
    );
    compare(
        &hosted.join("main.json"),
        &without_tools(&as_json(&info)),
        &mut failures,
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn game_host() -> Host {
    Host {
        library: "game".to_string(),
        fields: vec![("entity".to_string(), "Entity".to_string())],
    }
}

/// Without the host, `entity` is unknown; with it, the host's library is in the info, though
/// nothing imports `Entity`, and its names are the library's own.
#[test]
fn a_hosted_programs_info_knows_the_hosts_fields_and_library() {
    let main = "module Walker {\n    update {\n        entity.position +: [1, 0];\n    }\n}\nend\n";
    let library = "export module Entity {\n    \n        Vector2 position: [0, 0];\n    \n}\nend\n";
    let mut files = InMemory::default();
    files.files.insert("game".to_string(), library.to_string());
    let plain = gather("main.cas", "main", main, &mut files);
    assert!(
        !plain.mistakes.is_empty(),
        "without the host, `entity` is unknown"
    );
    let hosted = gather_hosted("main.cas", "main", main, &mut files, &game_host());
    assert!(hosted.mistakes.is_empty());
    assert_eq!(hosted.files, ["main.cas", "game.cas"]);
    let entity = hosted
        .definitions
        .iter()
        .find(|d| d.name == "Entity")
        .expect("the library's module");
    assert_eq!((entity.kind, entity.at.file), ("module", 1));
    let position = hosted
        .definitions
        .iter()
        .find(|d| d.name == "position")
        .expect("its field");
    assert_eq!(position.ty, "Vector2");
    // `entity.position`'s `position` points at the library's field.
    assert!(hosted
        .uses
        .iter()
        .any(|u| u.at.file == 0 && u.definition == position.id));
    // The JSON form is the same.
    let json = info_hosted("main.cas", "main", main, &mut files, &game_host());
    assert_eq!(json, as_json(&hosted));
    // A host whose library isn't there says so, plainly.
    let missing = gather_hosted(
        "main.cas",
        "main",
        main,
        &mut InMemory::default(),
        &game_host(),
    );
    assert!(missing.mistakes[0]
        .message
        .starts_with("The host's library, game.cas, isn't there"));
}

#[test]
fn the_json_has_its_format_and_the_tools() {
    let json = as_json(&info_of("a.cas", "Array(int) scores: [1];\nend"));
    assert!(json.starts_with("{\n  \"format\": 1,\n"));
    assert!(json.contains("{\"type\": \"Array\", \"name\": \"add\""));
    assert!(json.contains("{\"type\": \"Maths\", \"name\": \"sqrt\""));
    assert!(json.contains("\"box\": true"));
    // Cas's words: those kept everywhere, and those that are names outside their place.
    assert!(json.contains("\"words\": {\"kept\": [\"int\","));
    assert!(json.contains("\"inPlace\": [\"from\", \"by\""));
    assert!(!json.contains("\"kept\": [\"from\""));
    assert!(json.trim_end().ends_with('}'));
}

/// The text of `source` with each `(line, column, length)` replaced by `to`.
fn replaced(source: &str, edits: &[(usize, usize, usize, String)]) -> String {
    let mut lines: Vec<Vec<char>> = source.split('\n').map(|l| l.chars().collect()).collect();
    let mut edits = edits.to_vec();
    // From the end of each line, so earlier columns stay where they are.
    edits.sort_by_key(|e| std::cmp::Reverse((e.0, e.1)));
    edits.dedup();
    for (line, column, length, to) in edits {
        let chars = &mut lines[line - 1];
        chars.splice(column - 1..column - 1 + length, to.chars());
    }
    lines
        .into_iter()
        .map(|l| l.into_iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every name renamed (`hp` to `hpRn`) in every file of `info`, at its definition and every use.
/// Gives the new texts by file number, and the new names with the old.
fn rename_all(info: &Info, texts: &[String]) -> (Vec<String>, Vec<(String, String)>) {
    let mut edits: Vec<Vec<(usize, usize, usize, String)>> = vec![Vec::new(); texts.len()];
    let mut names = Vec::new();
    for d in &info.definitions {
        let new = format!("{}Rn", d.name);
        names.push((new.clone(), d.name.clone()));
        let length = d.name.chars().count();
        edits[d.at.file].push((d.at.line, d.at.column, length, new.clone()));
        for u in info.uses.iter().filter(|u| u.definition == d.id) {
            edits[u.at.file].push((u.at.line, u.at.column, u.length, new.clone()));
        }
    }
    // Each place must hold the old name.
    for (file, list) in edits.iter().enumerate() {
        let lines: Vec<Vec<char>> = texts[file]
            .split('\n')
            .map(|l| l.chars().collect())
            .collect();
        for (line, column, length, new) in list {
            let written: String = lines[line - 1][column - 1..column - 1 + length]
                .iter()
                .collect();
            assert_eq!(format!("{written}Rn"), *new, "line {line}, column {column}");
        }
    }
    let texts = texts
        .iter()
        .zip(&edits)
        .map(|(t, e)| replaced(t, e))
        .collect();
    // Longest first, so `hpRn` inside `maxhpRn` is put back whole.
    names.sort_by_key(|(new, _)| std::cmp::Reverse(new.len()));
    (texts, names)
}

/// Whether a program has names written as text, which renaming rightly leaves alone: in JSON
/// written in its code (`'\{"price": 3\}'`), or options found by name (`Item.from("Oak")`).
/// Renamed, they're no longer found.
fn names_as_text(source: &str) -> bool {
    source.contains("\\{\"") || source.contains(".from(\"")
}

fn names_put_back(text: &str, names: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (new, old) in names {
        out = out.replace(new.as_str(), old);
    }
    out
}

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

#[test]
fn renaming_every_name_in_every_run_program_changes_nothing() {
    let mut failures = Vec::new();
    let mut renamed = 0;
    for file in vr_files(&tests_folder("run")) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let source = fs::read_to_string(&file).unwrap();
        let info = info_of("program.cas", &source);
        assert!(info.mistakes.is_empty(), "{name}: {:?}", info.mistakes);
        if names_as_text(&source) {
            continue;
        }
        let (texts, names) = rename_all(&info, std::slice::from_ref(&source));
        renamed += info.definitions.len();
        let before = printed(&source);
        let after = names_put_back(&printed(&texts[0]), &names);
        if before != after {
            failures.push(format!(
                "{name}\n--- before ---\n{before}--- after ---\n{after}--- renamed ---\n{}",
                texts[0]
            ));
        }
    }
    assert!(renamed > 1000, "only {renamed} names were renamed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A project's files, by their names from its folder.
fn project_files(folder: &Path) -> HashMap<String, String> {
    fn walk(dir: &Path, base: &Path, into: &mut HashMap<String, String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, base, into);
            } else if path.extension().is_some_and(|e| e == "cas") {
                let name = path
                    .strip_prefix(base)
                    .unwrap()
                    .with_extension("")
                    .to_string_lossy()
                    .replace('\\', "/");
                into.insert(name, fs::read_to_string(&path).unwrap());
            }
        }
    }
    let mut files = HashMap::new();
    walk(folder, folder, &mut files);
    files
}

fn run_project(files: &HashMap<String, String>) -> String {
    let mut disk = InMemory {
        files: files.clone(),
    };
    let main = files["main"].clone();
    let built = cas::project::translate("main.cas", "main", &main, &mut disk, false);
    match built.result {
        Ok(program) => {
            let mut out = Vec::new();
            let mut problems = String::new();
            let result = run_translated(
                &program,
                &mut out,
                &mut |stop| problems.push_str(&cas::run::shown_line(&built.names, &stop)),
                clock_for(&main),
                &Saves::Memory,
            );
            let out = String::from_utf8(out).unwrap() + &problems;
            match result {
                Ok(()) => out,
                Err(stop) => format!("{out}(stopped)\n{}", report_in(&built.names, &stop)),
            }
        }
        Err(mistakes) => report_in(&built.names, &cas::run::Stop::Mistakes(mistakes)),
    }
}

#[test]
fn renaming_every_name_in_every_project_changes_nothing() {
    let mut failures = Vec::new();
    let mut folders: Vec<PathBuf> = fs::read_dir(tests_folder("projects"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    folders.sort();
    for folder in folders {
        let files = project_files(&folder);
        let mut memory = InMemory {
            files: files.clone(),
        };
        let info = gather("main.cas", "main", &files["main"], &mut memory);
        if !info.mistakes.is_empty() || files.values().any(|f| names_as_text(f)) {
            // Projects kept for their mistakes: renaming must still not crash.
            continue;
        }
        // The files in the order `cas info` numbers them.
        let names: Vec<String> = info
            .files
            .iter()
            .map(|f| f.trim_end_matches(".cas").to_string())
            .collect();
        let texts: Vec<String> = names.iter().map(|n| files[n].clone()).collect();
        let (new_texts, renamed) = rename_all(&info, &texts);
        let mut new_files = files.clone();
        for (n, t) in names.iter().zip(new_texts) {
            new_files.insert(n.clone(), t);
        }
        let before = run_project(&files);
        let after = names_put_back(&run_project(&new_files), &renamed);
        if before != after {
            failures.push(format!(
                "{}\n--- before ---\n{before}--- after ---\n{after}",
                folder.display()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every use is of a name that its definition has, written where the use says.
fn uses_match_their_names(info: &Info, texts: &[String], what: &str) {
    for u in &info.uses {
        let d = &info.definitions[u.definition];
        let line: Vec<char> = texts[u.at.file]
            .split('\n')
            .nth(u.at.line - 1)
            .unwrap()
            .chars()
            .collect();
        let written: String = line[u.at.column - 1..u.at.column - 1 + u.length]
            .iter()
            .collect();
        assert_eq!(written, d.name, "{what}: a use at {:?}", u.at);
    }
}

#[test]
fn programs_with_mistakes_give_what_can_be_worked_out() {
    for file in vr_files(&tests_folder("mistakes")) {
        let source = fs::read_to_string(&file).unwrap();
        let info = info_of("program.cas", &source);
        assert!(
            !info.mistakes.is_empty(),
            "{} has no mistakes",
            file.display()
        );
        uses_match_their_names(&info, &[source], &file.display().to_string());
        let _ = as_json(&info);
    }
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
}

#[test]
fn run_programs_cut_short_never_crash() {
    // Every run program cut off at random places, so it has mistakes of every kind.
    let mut random = Random(0x1f0_cafe);
    for file in vr_files(&tests_folder("run")) {
        let source = fs::read_to_string(&file).unwrap();
        for _ in 0..3 {
            let chars: Vec<char> = source.chars().collect();
            let cut = random.below(chars.len().max(1));
            let mut text: String = chars[..cut].iter().collect();
            let rest: String = chars[(cut + random.below(20)).min(chars.len())..]
                .iter()
                .collect();
            text.push_str(&rest);
            let info = info_of("program.cas", &text);
            uses_match_their_names(&info, &[text], &file.display().to_string());
        }
    }
}

#[test]
fn a_program_of_five_thousand_lines_is_quick() {
    let mut source = String::from("state Mood = [Calm, Angry];\ndata Move { float speed; }\n");
    let mut n = 0;
    while source.lines().count() < 5000 {
        source.push_str(&format!(
            "module Goblin{n} {{\n    \n        int hp: 10;\n        Move move: {{ speed: 2 }};\n        state: Mood.Calm;\n    \n\n    method hit(int damage) {{\n        hp -: damage;\n        is hp < 5? then {{\n            state: Mood.Angry;\n        }}\n    }}\n}}\n\nGoblin{n} g{n}: new Goblin{n} {{ hp: 3 }};\ng{n}.hit(damage: 2);\nprint(g{n}.hp, g{n}.move.speed, \"{{g{n}.hp}}\");\n\n"
        ));
        n += 1;
    }
    source.push_str("end\n");
    let started = std::time::Instant::now();
    let info = info_of("big.cas", &source);
    let json = as_json(&info);
    let took = started.elapsed();
    assert!(info.mistakes.is_empty(), "{:?}", &info.mistakes[..1]);
    assert!(json.len() > 100_000);
    eprintln!(
        "cas info on {} lines: {:?} ({} names, {} uses)",
        source.lines().count(),
        took,
        info.definitions.len(),
        info.uses.len()
    );
    // Generous, for slow test machines and unoptimised builds.
    assert!(took.as_secs_f64() < 10.0, "took {took:?}");
}

/// Every `link` and `unlink` is listed, as the checker placed it; one it couldn't place says
/// "unknown", never a guess.
#[test]
fn links_the_checker_cant_place_are_unknown() {
    let source = "\
module Door {
    event Opened();
}
module Alarm {
    
        Door door: nothing;
    
    link door.Opend: ring;
    link mystery.Opened: ring;
    link door.Opened: ring;
    method ring() { }
}
end
";
    let info = info_of("main.cas", source);
    assert!(!info.mistakes.is_empty());
    let shown: Vec<String> = info
        .links
        .iter()
        .map(|l| {
            format!(
                "{} {} from {} {:?}, sent by {:?}, to {:?}.{} in {:?} at {}:{}",
                if l.unlink { "unlink" } else { "link" },
                l.event,
                l.from,
                l.from_name,
                l.sender,
                l.receiver,
                l.method,
                l.module,
                l.at.line,
                l.at.column
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            "link Opend from unknown None, sent by Some(\"unknown\"), to Some(\"unknown\").ring in \
             Some(\"Alarm\") at 8:5",
            "link Opened from unknown None, sent by Some(\"unknown\"), to Some(\"unknown\").ring in \
             Some(\"Alarm\") at 9:5",
            "link Opened from field Some(\"door\"), sent by Some(\"Door\"), to Some(\"Alarm\").ring \
             in Some(\"Alarm\") at 10:5",
        ]
    );
}
