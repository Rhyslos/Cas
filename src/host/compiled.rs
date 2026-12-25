//! A program ready to run without its source: its Luau turned into Luau's bytecode, with the
//! few things a host needs to run it. A host makes one with [`Compiled::new`] when a game is
//! shared, keeps its bytes ([`Compiled::to_bytes`]) with the game, and runs it with
//! [`super::Hosted::from_compiled`], with no translating to do. Since 0.43.

use mlua::chunk::Compiler;

use crate::project::Translated;
use crate::run::{shown_problem, Stop, NOTHING_NATIVE};

/// What its bytes start with, then the version of Cas that made them: bytecode runs only on
/// the Luau it was made for.
const MARK: &[u8] = b"cas program ";

/// A program with its code as Luau's bytecode.
#[derive(Clone)]
pub struct Compiled {
    /// The program, its pieces in `ready`.
    pub(crate) program: Translated,
    names: Vec<String>,
}

impl Compiled {
    /// Turns `program` (its files' names as shown are `names`) into bytecode, optimised as far
    /// as Luau does. With `lines`, a problem while it runs names its line, as in the editor;
    /// without, only what went wrong, and the program is a little smaller. A program translated
    /// for an editor's session or the debugger is a `Stop::Problem`: translate it afresh, with
    /// [`crate::project::translate_hosted`].
    pub fn new(program: &Translated, names: &[String], lines: bool) -> Result<Compiled, Stop> {
        if program.debug.is_some() || program.shape.is_some() {
            return Err(Stop::Problem {
                file: 0,
                line: None,
                message: "A program made for an editor's session can't be compiled: translate it \
                          afresh, for a host alone."
                    .to_string(),
            });
        }
        let compiler = Compiler::new()
            .set_optimization_level(2)
            .set_debug_level(u8::from(lines));
        let ready = program
            .chunks
            .iter()
            .map(|chunk| {
                // As `load` gives them to Luau.
                if chunk.contains(crate::luau::NATIVE_MARK) {
                    compiler.compile(chunk)
                } else {
                    compiler.compile(format!("{NOTHING_NATIVE}{chunk}"))
                }
            })
            .collect::<mlua::Result<Vec<_>>>()
            .map_err(|e| shown_problem(&e.to_string(), &program.renamed))?;
        Ok(Compiled {
            program: Translated {
                chunks: Vec::new(),
                tests: Vec::new(),
                ready,
                ..program.clone()
            },
            names: names.to_vec(),
        })
    }

    /// Each file of the program as shown, by its number.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The program as bytes, to keep in a file. Only the same version of Cas reads them back.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Writer(MARK.to_vec());
        out.text(env!("CARGO_PKG_VERSION"));
        out.number(usize::from(self.program.several));
        out.list(&self.program.ready, |out, piece| out.bytes(piece));
        out.list(&self.program.order, |out, file| out.number(*file));
        out.list(&self.program.renamed, |out, (inside, written)| {
            out.text(inside);
            out.text(written);
        });
        out.number(usize::from(self.program.host_modules.is_some()));
        let modules = self.program.host_modules.as_deref().unwrap_or_default();
        out.list(modules, |out, name| out.text(name));
        out.list(&self.names, |out, name| out.text(name));
        out.0
    }

    /// Reads back what [`Compiled::to_bytes`] wrote; or why it can't: bytes that aren't a
    /// program, are damaged, or were made by another version of Cas. The bytecode itself isn't
    /// looked into, and Luau trusts it: read only a program you made, unchanged.
    pub fn from_bytes(bytes: &[u8]) -> Result<Compiled, String> {
        let damaged = || "the program's code is damaged".to_string();
        let rest = bytes.strip_prefix(MARK).ok_or_else(damaged)?;
        let mut from = Reader(rest);
        let version = from.text().ok_or_else(damaged)?;
        if version != env!("CARGO_PKG_VERSION") {
            return Err(format!(
                "the program's code was made by Cas {version}, and this is Cas {}",
                env!("CARGO_PKG_VERSION")
            ));
        }
        let read = |from: &mut Reader<'_>| -> Option<Compiled> {
            let several = from.number()? == 1;
            let ready = from.list(|from| from.bytes().map(<[u8]>::to_vec))?;
            let order = from.list(Reader::number)?;
            let renamed = from.list(|from| Some((from.text()?, from.text()?)))?;
            let has_modules = from.number()? == 1;
            let modules = from.list(Reader::text)?;
            let names = from.list(Reader::text)?;
            // The start and the end round a piece for each file, or the one piece alone.
            let pieces = if several { order.len() + 2 } else { 1 };
            (ready.len() == pieces && from.0.is_empty()).then(|| Compiled {
                program: Translated {
                    chunks: Vec::new(),
                    ready,
                    several,
                    order,
                    tests: Vec::new(),
                    renamed,
                    debug: None,
                    shape: None,
                    host_modules: has_modules.then_some(modules),
                },
                names,
            })
        };
        read(&mut from).ok_or_else(damaged)
    }
}

/// Writes numbers as eight bytes, and everything else after how long it is.
struct Writer(Vec<u8>);

impl Writer {
    fn number(&mut self, n: usize) {
        self.0.extend((n as u64).to_le_bytes());
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.number(bytes.len());
        self.0.extend(bytes);
    }

    fn text(&mut self, text: &str) {
        self.bytes(text.as_bytes());
    }

    fn list<T>(&mut self, all: &[T], each: impl Fn(&mut Writer, &T)) {
        self.number(all.len());
        for one in all {
            each(self, one);
        }
    }
}

/// Reads what [`Writer`] wrote, giving nothing past the end.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn number(&mut self) -> Option<usize> {
        let (now, rest) = self.0.split_first_chunk::<8>()?;
        self.0 = rest;
        usize::try_from(u64::from_le_bytes(*now)).ok()
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let long = self.number()?;
        let (now, rest) = self.0.split_at_checked(long)?;
        self.0 = rest;
        Some(now)
    }

    fn text(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
    }

    fn list<T>(&mut self, each: impl Fn(&mut Reader<'a>) -> Option<T>) -> Option<Vec<T>> {
        // Never more than there are bytes left, so a damaged length asks for no memory.
        let many = self.number().filter(|n| *n <= self.0.len())?;
        (0..many).map(|_| each(self)).collect()
    }
}
