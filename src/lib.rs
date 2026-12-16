//! Cas's translator: it reads a Cas program, finds its mistakes, and writes it as Luau.
//!
//! The steps, each in its own file:
//!
//! 1. [`lexer`] cuts the text into tokens (words, numbers, text, signs).
//! 2. [`parser`] builds the program's shape ([`ast`]) from the tokens.
//! 3. [`checker`] looks for mistakes the shape alone can't show, and works out each value's type.
//! 4. [`luau`] writes the checked program as Luau.
//!
//! With the `run` feature (on by default), [`run`] runs that Luau too, [`debug`] runs it
//! while an editor watches and steers it, and [`reload`] puts new code into it while it runs.
//!
//! An engine can use [`translate`] alone and run the Luau itself, loading [`luau::RUNTIME`]
//! first; [`run`] shows how.

pub mod ast;
pub mod checker;
#[cfg(feature = "run")]
pub mod debug;
pub mod format;
#[cfg(feature = "run")]
pub mod host;
pub mod info;
pub mod lexer;
pub mod luau;
pub mod mistake;
pub mod parser;
pub mod project;
pub mod reload;
#[cfg(feature = "run")]
pub mod run;
pub mod token;
pub mod walk;
pub mod words;

pub use mistake::{Mistake, Pos};

/// The Luau that Cas runs on (the `mlua` crate), for a host using [`host`]: the host's `Lua`,
/// `Table` and `Function` must be these very ones. Write `cas::mlua::Lua`, and never add a
/// `mlua` of your own to Cargo.toml: two copies of `mlua` can't be built into one program, as
/// each carries its own Luau.
#[cfg(feature = "run")]
pub use mlua;

/// Cas's version, as `cas --version` shows it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Every mistake in a program that can be found before running, in the order they appear.
/// An empty list means the program is ready to run.
pub fn check(source: &str) -> Vec<Mistake> {
    let mut none = project::InMemory::default();
    // Named `main`, as [`translate`] names it; no Luau is written, as none is wanted.
    project::check("program.cas", "main", source, &mut none)
        .result
        .err()
        .unwrap_or_default()
}

/// The program written as Luau, or every mistake that stops it from being written. It's a
/// program of one file: an `import` in it is a mistake, since there's no other file to bring
/// anything in from. [`project::translate`] translates a program of several files.
///
/// The Luau keeps each statement on the same line number as in the Cas file, so a problem
/// Luau finds while running names the right Cas line.
pub fn translate(source: &str) -> Result<String, Vec<Mistake>> {
    let mut none = project::InMemory::default();
    // Named `main`, as the file a game starts from, so it may start with `strict;`.
    let built = project::translate("program.cas", "main", source, &mut none, false);
    built.result.map(|t| {
        if t.several {
            in_one(&t)
        } else {
            t.chunks.into_iter().next().unwrap_or_default()
        }
    })
}

/// A program written in pieces (one with modules that take a type, whose filled-in modules
/// each have a piece of their own) as one chunk of Luau, which loads each piece with its own
/// name, so every piece keeps its own line numbers: `program0` for the file's pieces.
fn in_one(t: &project::Translated) -> String {
    let quoted = |text: &str| {
        let mut level = String::new();
        while text.contains(&format!("]{level}]")) {
            level.push('=');
        }
        format!("[{level}[\n{text}]{level}]")
    };
    let mut out = String::from("local V = ...; ");
    let first = t.chunks.first().map_or("", String::as_str);
    out.push_str(&format!(
        "local S = loadstring({}, \"=cas\")(V); ",
        quoted(first)
    ));
    for (i, file) in t.order.iter().enumerate() {
        let piece = t.chunks.get(i + 1).map_or("", String::as_str);
        out.push_str(&format!(
            "loadstring({}, \"=program{file}\")(V, S); ",
            quoted(piece)
        ));
    }
    let last = t.chunks.last().map_or("", String::as_str);
    out.push_str(&format!("loadstring({}, \"=cas\")(V, S)\n", quoted(last)));
    out
}
