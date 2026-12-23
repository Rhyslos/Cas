//! The folder a host leaves in a project (`HostFolder`), as the `cas` command uses it: the
//! project's code is checked as the host would check it, with its library and its fields.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use cas::project::{HostFolder, HostThing, HOST_FOLDER};

const LIBRARY: &str = "\
-- One of the project's tags.
export state Tag = [NoneYet];

-- A thing in the game.
export module Entity {
    -- Where it stands.
    Vector3 position: [0, 0, 0];

    -- Takes it out of the game.
    method remove() { }
    method bool has(Tag tag) { return false; }
}

export single module Input {
    -- Whether the button is held.
    method bool held() { return false; }
}
end
";

fn host() -> HostFolder {
    HostFolder {
        program: "Test Engine".into(),
        library: "game".into(),
        fields: vec![("entity".into(), "Entity".into())],
        whole: Some("whole-game".into()),
        things: vec![HostThing {
            state: "Tag".into(),
            add: "Add it in Settings › Tags.".into(),
            none_yet: true,
        }],
    }
}

fn files() -> Vec<(String, String)> {
    vec![
        ("game".into(), LIBRARY.into()),
        (
            "whole-game".into(),
            "import all from \"code/hero\";\nimport all from \"code/door\";\nend\n".into(),
        ),
        (
            "enemies/slime.centity".into(),
            "export module Slime { int life: 3; }\nend\n".into(),
        ),
    ]
}

const HERO: &str = "\
import Entity, Input from \"game\";
import Slime from \"enemies/slime.centity\";

export module Hero {
    Slime foe: nothing;

    -- Whether it can still be steered.
    method bool steered() { return Input.held(); }
    update {
        entity.remove();
    }
}
end
";

/// A project of its own with the host's folder written in it.
fn project(name: &str, code: &[(&str, &str)]) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("cas-host-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("code")).unwrap();
    for (file, text) in code {
        fs::write(folder.join(file), text).unwrap();
    }
    assert!(host().write(&folder, &files()).unwrap());
    folder
}

fn cas(folder: &Path, args: &[&str], input: &str) -> Output {
    use std::io::Write as _;
    let mut child = Command::new(env!("CARGO_BIN_EXE_cas"))
        .args(args)
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

fn said(out: &Output) -> String {
    let both = [&out.stdout[..], &out.stderr[..]].concat();
    String::from_utf8_lossy(&both).replace("\r\n", "\n")
}

#[test]
fn it_reads_back_as_written_and_writes_only_what_changed() {
    let folder = project("written", &[]);
    assert_eq!(HostFolder::read(&folder).unwrap(), Some(host()));
    assert!(!host().write(&folder, &files()).unwrap());
    let place = folder.join(HOST_FOLDER);
    assert_eq!(fs::read_to_string(place.join(".gitignore")).unwrap(), "*\n");
    assert!(place.join("enemies/slime.centity.cas").is_file());
    // A file not given any more goes.
    assert!(host().write(&folder, &files()[..2]).unwrap());
    assert!(!place.join("enemies/slime.centity.cas").exists());
    // A name can't lead out of the folder.
    let out = [("../out".to_string(), String::new())];
    assert!(host().write(&folder, &out).is_err());
    assert!(!folder.join("out.cas").exists());
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn code_is_checked_with_the_hosts_library_and_fields() {
    let folder = project(
        "checked",
        &[
            ("code/hero.cas", HERO),
            ("code/door.cas", "export module Door { }\nend\n"),
            // Not where the project starts: the host's folder says where that is.
            ("code/main.cas", "print(\"not the start\");\nend\n"),
        ],
    );
    let whole = format!("{HOST_FOLDER}/whole-game.cas");
    let library = format!("{HOST_FOLDER}/game.cas");
    for file in ["code/hero.cas", "code/door.cas", &whole, &library] {
        let out = cas(&folder, &["check", file], "");
        assert!(out.status.success(), "{file}: {}", said(&out));
    }
    // From inside the folder too, as a terminal there would.
    let out = cas(&folder.join("code"), &["check", "hero.cas"], "");
    assert!(out.status.success(), "{}", said(&out));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn mistakes_speak_of_the_host() {
    let folder = project("mistakes", &[]);
    for (code, want) in [
        (
            "import Inputs from \"game\";",
            "Test Engine's library (`\"game\"`) has nothing called `Inputs` to import. Check its \
             spelling: Test Engine's guide lists what it has.",
        ),
        (
            "import input from \"game\";",
            "Test Engine's library (`\"game\"`) has nothing called `input` to import. Capitals \
             matter in names: did you mean `Input`?",
        ),
        (
            "module A { update { is Input.held()? then { } } }",
            "Cas doesn't know `Input` in this file. It's a module in Test Engine's library: bring \
             it in at the top of this file with `import Input from \"game\";`.",
        ),
        (
            "import Tag from \"game\";\nmodule A { update { is entity.has(Tag.Enemy)? then { } } }",
            "`Tag` has no option called `Enemy`: there are none yet. Add it in Settings › Tags.",
        ),
    ] {
        let code = &format!("{code}\nend\n");
        fs::write(folder.join("code/a.cas"), code).unwrap();
        let out = said(&cas(&folder, &["check", "code/a.cas"], ""));
        assert!(out.contains(want), "{code}\n{out}");
        let json = said(&cas(&folder, &["info", "--stdin", "code/a.cas"], code));
        assert!(json.contains(&want.replace('"', "\\\"")), "{code}\n{json}");
    }
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn two_files_exporting_one_name_are_said_at_the_second() {
    let door = "export module Door { }\nend\n";
    let folder = project("twice", &[("code/hero.cas", door), ("code/door.cas", door)]);
    let whole = format!("{HOST_FOLDER}/whole-game.cas");
    let out = said(&cas(&folder, &["check", &whole], "")).replace('\\', "/");
    assert!(
        out.contains("code/door.cas, line 1: ")
            && out.contains("both export `Door`, and Test Engine loads the game's code together"),
        "{out}"
    );
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn info_knows_the_library_and_what_comments_say() {
    let folder = project("info", &[]);
    let out = cas(&folder, &["info", "--stdin", "code/hero.cas"], HERO);
    let json = said(&out);
    for (name, about) in [
        ("Entity", "A thing in the game."),
        ("position", "Where it stands."),
        ("remove", "Takes it out of the game."),
        ("held", "Whether the button is held."),
        ("steered", "Whether it can still be steered."),
    ] {
        let line = json
            .lines()
            .find(|l| {
                l.split(", ").nth(1) == Some(&format!("\"name\": \"{name}\""))
                    && l.contains("\"id\"")
            })
            .unwrap_or_else(|| panic!("{name}\n{json}"));
        assert!(line.contains(&format!("\"about\": \"{about}\"")), "{line}");
    }
    assert!(json.contains("\"mistakes\": []"), "{json}");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn running_says_where_to_run_it_and_tests_work() {
    let folder = project(
        "run",
        &[(
            "code/sums.cas",
            "method int twice(int n) { return n * 2; }\n\
             test \"twice\" { assert twice(2) == 4; }\nend\n",
        )],
    );
    for args in [
        &["run", "code/sums.cas"][..],
        &["run", "--debug", "code/sums.cas"],
        &["run", "--reload", "code/sums.cas"],
    ] {
        let out = cas(&folder, args, "");
        assert_eq!(out.status.code(), Some(2));
        assert!(said(&out).contains("open the game in Test Engine and play it there"));
    }
    let out = cas(&folder, &["test", "code"], "");
    assert!(said(&out).contains("1 passed"), "{}", said(&out));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_folder_that_cant_be_read_says_what_to_do() {
    let folder = project("broken", &[("code/a.cas", "print(1);\n")]);
    let file = folder.join(HOST_FOLDER).join("host.json");
    for (text, want) in [
        ("{", "open the project there again and it's made afresh"),
        ("{\"format\": 2}", "Update Cas."),
        ("{\"format\": 1, \"program\": \"T\"}", "it names no library"),
    ] {
        fs::write(&file, text).unwrap();
        let out = cas(&folder, &["check", "--json", "code/a.cas"], "");
        assert_eq!(out.status.code(), Some(2));
        assert!(said(&out).contains(want), "{}", said(&out));
    }
    fs::remove_dir_all(folder).unwrap();
}
