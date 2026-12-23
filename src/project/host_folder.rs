//! What a program running Cas (a host, RULEBOOK section 18) leaves in a project's folder, so
//! the `cas` command, and an editor using it, check the project's code as the host would.
//!
//! It's a folder, [`HOST_FOLDER`], beside the project's own files, holding `host.json` (who the
//! host is, its library's name and the fields it gives every module), the library itself, and any
//! file the host makes up itself. The host writes it with [`HostFolder::write`]; nobody edits it.
//! docs/host-api.md describes it.

use std::io;
use std::path::Path;

use super::disk::HOST_FILE;
use super::Host;
use crate::debug::json::{parse, text as quoted, Json};
use crate::mistake::Mistake;

/// The folder's name, in the project's folder.
pub use super::disk::HOST_FOLDER;

/// The shape of `host.json`. Raised only when something is taken away or changes meaning.
const FORMAT: usize = 1;

/// What a host gives a project's code.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HostFolder {
    /// The host's name, as people know it: `Cascade Engine`.
    pub program: String,
    /// Its library's name (`game`), whose text is one of the files written.
    pub library: String,
    /// The fields every module gets, each with the module in the library that is its type.
    pub fields: Vec<(String, String)>,
    /// The file that imports every file of the project, if there's one: what an editor checks to
    /// see the whole project at once.
    pub whole: Option<String>,
    /// The library's states that name the project's own things.
    pub things: Vec<HostThing>,
}

/// A state in a host's library naming the project's own things (`Tag`), and how one is added: a
/// mistake naming one that isn't there says so.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HostThing {
    /// The state's name.
    pub state: String,
    /// How to add one, in a sentence: `Add it in File › Project settings › Tags.`
    pub add: String,
    /// Whether the project has none yet, so the state's one option only stands in for them.
    pub none_yet: bool,
}

impl HostFolder {
    /// What translating and checking the project's `file` take. The library itself is a program
    /// on its own: nothing is given to it.
    pub fn host_for(&self, file: &Path) -> Host {
        let library = Path::new(HOST_FOLDER).join(format!("{}.cas", self.library));
        if file.ends_with(library) {
            return Host::default();
        }
        Host {
            library: self.library.clone(),
            fields: self.fields.clone(),
        }
    }

    /// What the host gives the project in `folder`: none when no host has left anything there,
    /// and why, in plain words, when it can't be read.
    pub fn read(folder: &Path) -> Result<Option<HostFolder>, String> {
        let place = super::disk::as_folder(folder)
            .join(HOST_FOLDER)
            .join(HOST_FILE);
        let text = match std::fs::read_to_string(&place) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{} couldn't be read: {e}.", place.display())),
        };
        let wrong = |what: &str| {
            format!(
                "{} can't be used: {what}. The program running this project's code writes it: \
                 open the project there again and it's made afresh.",
                place.display()
            )
        };
        let json = parse(&text).map_err(|e| wrong(&e))?;
        let format = json.get("format").and_then(Json::count);
        if format.is_none_or(|f| f > FORMAT) {
            return Err(format!(
                "{} is written for a newer Cas than this one ({}). Update Cas.",
                place.display(),
                crate::VERSION
            ));
        }
        let word = |of: &Json, key: &str| of.get(key).and_then(Json::text).map(str::to_string);
        let list = |key: &str| json.get(key).and_then(Json::list).unwrap_or_default();
        Ok(Some(HostFolder {
            program: word(&json, "program").ok_or_else(|| wrong("it names no program"))?,
            library: word(&json, "library").ok_or_else(|| wrong("it names no library"))?,
            fields: list("fields")
                .iter()
                .filter_map(|f| Some((word(f, "name")?, word(f, "type")?)))
                .collect(),
            whole: word(&json, "whole"),
            things: list("things")
                .iter()
                .filter_map(|t| {
                    Some(HostThing {
                        state: word(t, "state")?,
                        add: word(t, "add")?,
                        none_yet: t.get("noneYet").and_then(Json::as_bool) == Some(true),
                    })
                })
                .collect(),
        }))
    }

    /// Writes the folder in the project's `folder`: `host.json` and `files`, each by its name as
    /// an `import` writes it (the library among them), taking away files of an earlier writing
    /// that aren't given now. A file that's right already isn't touched, and each is written
    /// beside the old one and then put in its place, so nobody reads half of one. Whether
    /// anything changed.
    pub fn write(&self, folder: &Path, files: &[(String, String)]) -> io::Result<bool> {
        let place = folder.join(HOST_FOLDER);
        let mut wanted = vec![
            (HOST_FILE.to_string(), self.as_json()),
            // Made again whenever it's needed, so it's no part of the project's history.
            (".gitignore".to_string(), "*\n".to_string()),
        ];
        for (name, text) in files {
            let plain = name
                .split('/')
                .all(|p| !p.is_empty() && p != "." && p != ".." && !p.contains(['\\', ':', '\0']));
            if !plain {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("`{name}` can't be a file's name here"),
                ));
            }
            wanted.push((format!("{name}.cas"), text.clone()));
        }
        let mut changed = false;
        for (name, text) in &wanted {
            let path = place.join(name);
            if std::fs::read(&path).is_ok_and(|had| had == text.as_bytes()) {
                continue;
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut beside = path.clone().into_os_string();
            beside.push(".new");
            std::fs::write(&beside, text)?;
            std::fs::rename(&beside, &path)?;
            changed = true;
        }
        for old in code_in(&place, "") {
            if !wanted.iter().any(|(name, _)| *name == format!("{old}.cas")) {
                std::fs::remove_file(place.join(format!("{old}.cas")))?;
                changed = true;
            }
        }
        Ok(changed)
    }

    fn as_json(&self) -> String {
        let fields: Vec<String> = self
            .fields
            .iter()
            .map(|(name, ty)| format!("{{\"name\": {}, \"type\": {}}}", quoted(name), quoted(ty)))
            .collect();
        let things: Vec<String> = self
            .things
            .iter()
            .map(|t| {
                format!(
                    "\n    {{\"state\": {}, \"add\": {}, \"noneYet\": {}}}",
                    quoted(&t.state),
                    quoted(&t.add),
                    t.none_yet
                )
            })
            .collect();
        format!(
            "{{\n  \"about\": {},\n  \"format\": {FORMAT},\n  \"program\": {},\n  \"library\": {},\n  \
             \"fields\": [{}],\n  \"whole\": {},\n  \"things\": [{}\n  ]\n}}\n",
            quoted(&format!(
                "Written by {} so that Cas knows its library here. Changes to this folder are \
                 written over.",
                self.program
            )),
            quoted(&self.program),
            quoted(&self.library),
            fields.join(", "),
            self.whole.as_deref().map_or("null".to_string(), quoted),
            things.join(",")
        )
    }

    /// Says `mistakes` as the host would: its library is the host's, not a file of the project to
    /// add to, and a thing the project doesn't have says where the host makes one. `names` are
    /// the program's files as shown.
    pub fn in_its_words(&self, mistakes: &mut [Mistake], names: &[String]) {
        let file = format!("{HOST_FOLDER}/{}.cas", self.library);
        let shown = names
            .iter()
            .find(|n| n.replace('\\', "/").ends_with(&file))
            .cloned()
            .unwrap_or(file);
        for m in mistakes {
            if let Some((message, file)) = self.exported_twice(m, names) {
                (m.message, m.pos.file) = (message, file);
                (m.pos.line, m.pos.column) = (1, 1);
                continue;
            }
            m.message = self.said(&m.message, &shown);
        }
    }

    /// Two of the project's files exporting one name, found in the `whole` file, which nobody
    /// edits: said of those files, at the second one.
    fn exported_twice(&self, m: &Mistake, names: &[String]) -> Option<(String, usize)> {
        let whole = format!("{HOST_FOLDER}/{}.cas", self.whole.as_ref()?);
        let slashed = |n: &String| n.replace('\\', "/");
        if !slashed(names.get(m.pos.file)?).ends_with(&whole) {
            return None;
        }
        let (name, rest) = m
            .message
            .strip_prefix('`')?
            .split_once("` is already imported from ")?;
        let (first, rest) = rest.split_once(" (line ")?;
        let second = rest
            .split_once("so it can't come from ")?
            .1
            .split_once(" too:")?
            .0;
        let file = names.iter().position(|n| n == second)?;
        let message = format!(
            "{first} and {second} both export `{name}`, and {} loads the game's code together, so \
             only one of them can. Rename one, or take `export` off the one no other file imports.",
            self.program
        );
        Some((message, file))
    }

    fn said(&self, message: &str, shown: &str) -> String {
        let theirs = format!("{}'s library", self.program);
        if let Some(rest) = message
            .strip_prefix(shown)
            .and_then(|r| r.strip_prefix(" has nothing called `"))
        {
            let said = format!(
                "{theirs} (`\"{}\"`) has nothing called `{rest}",
                self.library
            );
            return said.replace(
                "Check its spelling, or make it there with `export` in front.",
                &format!(
                    "Check its spelling: {}'s guide lists what it has.",
                    self.program
                ),
            );
        }
        if let Some((thing, name)) = self.things.iter().find_map(|t| {
            let rest = message.strip_prefix(&format!("`{}` has no option called `", t.state))?;
            Some((t, rest.split('`').next()?))
        }) {
            // Capitals written otherwise: the name is there, so it isn't one to add.
            if message.contains("Capitals matter") {
                return message.to_string();
            }
            let had = if thing.none_yet {
                format!(
                    "`{}` has no option called `{name}`: there are none yet.",
                    thing.state
                )
            } else {
                message.to_string()
            };
            return format!("{had} {}", thing.add);
        }
        message
            .replace(&format!("made in {shown}"), &format!("in {theirs}"))
            .replace(shown, &theirs)
    }
}

/// The names of the Cas files under `place`, as an `import` writes them.
pub(super) fn code_in(place: &Path, inside: &str) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(place) else {
        return found;
    };
    for entry in entries.flatten() {
        let name = format!("{inside}{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            found.extend(code_in(&entry.path(), &format!("{name}/")));
        } else if let Some(name) = name.strip_suffix(".cas") {
            found.push(name.to_string());
        }
    }
    found.sort();
    found
}
