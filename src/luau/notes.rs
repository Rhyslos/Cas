//! What the writer notes for the debugger (`cas run --debug`), and the marks it writes.
//!
//! Only when debugging, the writer puts a mark before each statement, `_L(12, _cas);`, which
//! tells the debugger the program is about to run line 12, and starts every piece of Cas code
//! (a method, an `update`, a block made on the spot, a timer's block, the top of the file) with
//! `_K[1] += 1; local _cas = _K[1] * 1048576 + 7;`: a number standing for that call, which
//! says which piece of code it is (7 here) and which call of it. The debugger reads `_cas` to name each frame of the call
//! stack in Cas's terms, and to tell one call from another when stepping. Normal runs have no
//! marks at all, so they're as fast as ever.
//!
//! The writer also notes each piece of code (its name, module and lines), each line with a
//! mark, and each variable's type, since Luau can't tell `3.0` from `3`.

use crate::ast::Type;

/// How many pieces of code the number `_cas` can tell apart: it's the call's count times this,
/// plus the piece's number.
pub const PIECES: u64 = 1 << 20;

/// What the debugger needs to know about a translated program.
#[derive(Clone, Debug, Default)]
pub struct DebugNotes {
    /// Every piece of Cas code, by its number.
    pub pieces: Vec<Piece>,
    /// Every line with a mark, as (file, line): the lines the program can pause on.
    pub lines: Vec<(usize, usize)>,
    /// Every variable made, with its type.
    pub variables: Vec<Variable>,
    /// The names made at the top of each file, which every frame of that file can see.
    pub tops: Vec<Top>,
}

/// A piece of Cas code: what a frame of the call stack is.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub file: usize,
    /// `method`, `update`, `enter`, `exit`, `init`, `block`, `after`, `every`, `test` or `top`.
    pub kind: &'static str,
    /// Its name as the call stack shows it: `Goblin.hit`, `update Calm in Goblin`, `the top of
    /// the file`, `a block made on the spot in Goblin.hit`.
    pub label: String,
    /// The method's name, or what the piece is (`update Calm`).
    pub name: String,
    /// The module it's in, if any.
    pub module: Option<String>,
    /// The lines it's written on.
    pub head: usize,
    pub close: usize,
}

/// A variable or a method's value, and its type.
#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    pub file: usize,
    /// The line it's made on (a method's head, for its values).
    pub line: usize,
    pub name: String,
    pub ty: String,
    /// Whether it's a `float`, so a number in it shows with its point.
    pub float: bool,
}

/// A name made at the top of a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Top {
    pub file: usize,
    /// Its name inside the program (an inside name when two files share one).
    pub inside: String,
    pub ty: String,
    pub float: bool,
    /// For a static field, the module it belongs to (by its inside name): shown as
    /// `Goblin.count` and read from the module.
    pub module: Option<String>,
}

impl DebugNotes {
    pub(crate) fn piece(&mut self, piece: Piece) -> usize {
        self.pieces.push(piece);
        self.pieces.len() - 1
    }

    pub(crate) fn variable(&mut self, file: usize, line: usize, name: &str, ty: &Type) {
        self.variables.push(Variable {
            file,
            line,
            name: name.to_string(),
            ty: ty.word(),
            float: *ty == Type::Float,
        });
    }

    /// The type of variable `name`, seen on `line` of `file` inside the piece of code running
    /// from line `from`: the nearest one made above it.
    pub fn type_of(&self, file: usize, from: usize, line: usize, name: &str) -> Option<&Variable> {
        self.variables
            .iter()
            .filter(|v| v.file == file && v.name == name && v.line >= from && v.line <= line)
            .max_by_key(|v| v.line)
            .or_else(|| {
                // Made outside the piece: a block made on the spot sees what's around it.
                self.variables
                    .iter()
                    .filter(|v| v.file == file && v.name == name && v.line <= line)
                    .max_by_key(|v| v.line)
            })
    }
}
