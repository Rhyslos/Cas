//! A program's files on the disk, found from the project folder.
//!
//! The project folder is the nearest folder holding a `main.cas`, from the given file's own
//! folder upwards; without one, it's the given file's own folder. So `cas check` on a file
//! deep inside a project (as an editor does) finds the same files `cas run main.cas` would.

use std::path::{Path, PathBuf};

use super::Files;

/// The most of a project's files looked through when pointing out where a name is made.
const MOST_FILES: usize = 1000;

/// The project folder for a Cas file, and the file's name from it without `.cas`
/// (`enemies/goblin`).
pub fn project_folder(file: &Path) -> (PathBuf, String) {
    let own = file.parent().map(Path::to_path_buf).unwrap_or_default();
    // Upwards, as the file was named, so names stay as the person wrote them.
    let mut at = Some(own.as_path());
    while let Some(folder) = at {
        if as_folder(folder).join("main.cas").is_file() {
            let folder = game_folder(folder);
            if let Some(name) = name_from(folder, file) {
                return (folder.to_path_buf(), name);
            }
        }
        at = folder.parent();
    }
    // Further up than the name says, from where the file really is.
    if let Ok(real) = std::fs::canonicalize(file).map(|p| PathBuf::from(plain(&p))) {
        let mut at = real.parent();
        while let Some(folder) = at {
            if folder.join("main.cas").is_file() {
                let folder = game_folder(folder);
                if let Some(name) = name_from(folder, &real) {
                    return (folder.to_path_buf(), name);
                }
            }
            at = folder.parent();
        }
    }
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    (own, stem)
}

/// The game's folder for a folder holding a `main.cas`: a library's own folder
/// (`game/libraries/cas-kit`) belongs to the game around it, when that has a `main.cas`, so a
/// library's file is named from the game as when the game imports it.
fn game_folder(folder: &Path) -> &Path {
    let library = folder
        .parent()
        .filter(|p| p.file_name().is_some_and(|n| n == "libraries"));
    match library.and_then(Path::parent) {
        Some(game) if as_folder(game).join("main.cas").is_file() => game,
        _ => folder,
    }
}

/// A folder as shown in messages: where it really is on the computer.
pub fn shown_folder(folder: &Path) -> String {
    let folder = as_folder(folder);
    std::fs::canonicalize(folder).map_or_else(|_| folder.display().to_string(), |p| plain(&p))
}

/// A path as text, without the `\\?\` Windows puts in front of a path it worked out, which
/// would only puzzle a reader.
fn plain(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => rest.to_string(),
        _ => text,
    }
}

/// An empty folder name means the folder the command runs in.
fn as_folder(folder: &Path) -> &Path {
    if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    }
}

/// `file`'s name from `folder`, with `/` between folders and without `.cas`.
fn name_from(folder: &Path, file: &Path) -> Option<String> {
    let rest = file.strip_prefix(folder).ok()?;
    let parts: Vec<String> = rest
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let joined = parts.join("/");
    Some(joined.strip_suffix(".cas").unwrap_or(&joined).to_string())
}

/// The files of a project on the disk.
pub struct Disk {
    pub folder: PathBuf,
}

impl Disk {
    /// Where the file named `name` (`tools/paths`) is.
    pub fn path_of(&self, name: &str) -> PathBuf {
        let mut path = self.folder.clone();
        for part in name.split('/') {
            path.push(part);
        }
        path.set_extension("cas");
        path
    }
}

impl Files for Disk {
    fn read(&mut self, name: &str) -> Option<(String, String)> {
        let path = self.path_of(name);
        let bytes = std::fs::read(&path).ok()?;
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
        };
        Some((path.display().to_string(), text))
    }

    fn folder(&self) -> String {
        format!("the project folder ({})", shown_folder(&self.folder))
    }

    fn is_folder(&mut self, name: &str) -> bool {
        let mut path = as_folder(&self.folder).to_path_buf();
        for part in name.split('/') {
            path.push(part);
        }
        path.is_dir()
    }

    fn others(&mut self) -> Vec<String> {
        let mut found = Vec::new();
        let mut folders = vec![as_folder(&self.folder).to_path_buf()];
        while let Some(folder) = folders.pop() {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            entries.sort();
            for path in entries {
                let hidden = path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'));
                if hidden || found.len() >= MOST_FILES {
                    continue;
                }
                if path.is_dir() {
                    let skip = path
                        .file_name()
                        .is_some_and(|n| n == "target" || n == "saves");
                    if !skip {
                        folders.push(path);
                    }
                } else if path.extension().is_some_and(|e| e == "cas") {
                    if let Some(name) = name_from(as_folder(&self.folder), &path) {
                        found.push(name);
                    }
                }
            }
        }
        found.sort();
        found
    }
}

/// A project's files on the disk, with some given in their place: an editor's files not saved
/// yet, each named as the editor names it (its name as Cas shows it, its full path, or any
/// path to it).
pub struct Edited {
    pub disk: Disk,
    pub texts: Vec<(String, String)>,
}

impl Edited {
    /// The text given for the file at `path`, if any.
    pub fn given(&self, path: &Path) -> Option<&str> {
        self.texts
            .iter()
            .find(|(name, _)| same_file(name, path))
            .map(|(_, text)| text.as_str())
    }
}

impl Files for Edited {
    fn read(&mut self, name: &str) -> Option<(String, String)> {
        let path = self.disk.path_of(name);
        match self.given(&path) {
            Some(text) => Some((path.display().to_string(), text.to_string())),
            None => self.disk.read(name),
        }
    }

    fn folder(&self) -> String {
        self.disk.folder()
    }

    fn others(&mut self) -> Vec<String> {
        self.disk.others()
    }

    fn is_folder(&mut self, name: &str) -> bool {
        self.disk.is_folder(name)
    }
}

/// Whether `name`, as an editor gave it, is the file at `path`: the same file on the disk, or
/// the same path written another way.
pub fn same_file(name: &str, path: &Path) -> bool {
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(name), std::fs::canonicalize(path)) {
        return a == b;
    }
    let tidy = |s: &str| {
        let s = s.replace('\\', "/");
        s.strip_prefix("./").unwrap_or(&s).to_string()
    };
    let (a, b) = (tidy(name), tidy(&path.display().to_string()));
    a == b || b.ends_with(&format!("/{a}")) || a.ends_with(&format!("/{b}"))
}
