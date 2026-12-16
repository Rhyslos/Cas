//! Sharing between files: `export` in front of a definition, `export all;`, and
//! `import Goblin, Mood from "enemies";` or `import all from "enemies";`. Both go at the top of
//! a file, outside every block; the parser keeps them with the program, for the project to
//! join the files up.

use super::Parser;
use crate::ast::{Import, Statement};
use crate::mistake::Pos;
use crate::token::Kind;

/// What follows `export` in a mistake's example.
const EXPORT_EXAMPLE: &str = "`export module Goblin { … }` or `export int score: 0;`";

impl<'t> Parser<'t, '_> {
    /// `export …` at the top of the file: the definition after it, with its name kept as
    /// exported. `export all;` is kept too.
    pub(super) fn export(
        &mut self,
        exports: &mut Vec<(String, Pos)>,
        export_all: &mut Option<Pos>,
    ) -> Option<Statement> {
        let pos = self.next()?.pos;
        if self.at_word("all") && self.peek_at(1).is_some_and(|t| t.is_sign(";")) {
            self.at += 1;
            self.semicolon()?;
            if let Some(first) = export_all {
                self.mistakes.add(
                    pos,
                    format!(
                        "`export all;` is already written on line {}: once is enough. Take \
                         this one out.",
                        first.line
                    ),
                );
            } else {
                *export_all = Some(pos);
            }
            return None;
        }
        if self.at_word("export") {
            return self.fail(
                pos,
                format!("`export` is written once, in front of what it shares: {EXPORT_EXAMPLE}."),
            );
        }
        let Some(next) = self.peek() else {
            return self.fail(
                pos,
                format!("`export` goes in front of what it shares: {EXPORT_EXAMPLE}."),
            );
        };
        if next.is_word("import") {
            return self.fail(
                pos,
                "`export` can't go in front of an `import`: what a file imports stays its own. To \
                 share it too, the file it comes from already exports it, so import it from \
                 there.",
            );
        }
        let statement = self.statement_or_skip()?;
        let name = match &statement {
            Statement::Declare(d) => Some(d.name.clone()),
            Statement::Method(m) => Some(m.name.clone()),
            Statement::State(d) => Some(d.name.clone()),
            Statement::Module(d) => Some(d.name.clone()),
            Statement::Ability(d) => Some(d.name.clone()),
            Statement::Data(d) => Some(d.name.clone()),
            Statement::Event(d) => Some(d.name.clone()),
            _ => None,
        };
        match name {
            Some(name) => exports.push((name, pos)),
            None => {
                let message = match &statement {
                    Statement::Attach(a) => format!(
                        "An `attach` can't be exported on its own: its values go wherever its \
                         state goes. Export the state instead: `export state {} = [ … ];`.",
                        a.state
                    ),
                    Statement::Test(_) => "A test stays in its own file, and runs with `cas \
                                           test`: take `export` out from in front of it."
                        .to_string(),
                    _ => format!(
                        "Only something with a name can be exported: a module, an assembly, an \
                         ability, a state, a data block, an event, a method or a variable, as in \
                         {EXPORT_EXAMPLE}. Take `export` out from in front of this."
                    ),
                };
                self.mistakes.add(pos, message);
            }
        }
        Some(statement)
    }

    /// `import Goblin, Mood from "enemies";` or `import all from "enemies";`
    pub(super) fn import(&mut self) -> Option<Import> {
        let pos = self.next()?.pos;
        let mut names = Vec::new();
        let mut all = false;
        // `all` brings in everything only when `from` follows it; otherwise it's a name.
        if self.at_word("all") && self.peek_at(1).is_some_and(|t| t.is_word("from")) {
            self.at += 1;
            all = true;
        } else {
            loop {
                match self.peek().map(|t| (&t.kind, t.pos)) {
                    // `from` before the file's name ends the list; anywhere else it's a name.
                    Some((Kind::Word(w), at))
                        if !(w == "from"
                            && self.peek_at(1).is_some_and(|t| {
                                matches!(t.kind, Kind::Text(_) | Kind::Template(_))
                            })) =>
                    {
                        if names.iter().any(|(n, _)| n == w) {
                            self.mistakes.add(
                                at,
                                format!("`{w}` is named twice in this `import`: once is enough."),
                            );
                        } else {
                            names.push((w.clone(), at));
                        }
                        self.at += 1;
                    }
                    _ => {
                        let at = self.here();
                        let message = if names.is_empty() {
                            "Name what to bring in after `import`, then the file it's in: \
                             `import Goblin, Mood from \"enemies\";`, or `import all from \
                             \"enemies\";` for everything it exports."
                        } else {
                            "A name is missing after this `,`: `import Goblin, Mood from \
                             \"enemies\";`."
                        };
                        return self.fail(at, message);
                    }
                }
                if !self.eat_sign(",") {
                    break;
                }
            }
        }
        if !self.at_word("from") {
            let at = self.here();
            let what = if all {
                "all".to_string()
            } else {
                names
                    .iter()
                    .map(|(n, _)| n.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            return self.fail(
                at,
                format!(
                    "Say which file to bring it in from, after `from`: `import {what} from \
                     \"enemies\";`. Names are split by `,`."
                ),
            );
        }
        self.at += 1;
        let (file, file_pos) = match self.peek() {
            Some(t) if matches!(t.kind, Kind::Text(_)) => {
                let Kind::Text(text) = &t.kind else {
                    unreachable!()
                };
                self.at += 1;
                (text.clone(), t.pos)
            }
            Some(t) if matches!(t.kind, Kind::Template(_)) => {
                return self.fail(
                    t.pos,
                    "A file's name is written out in full, without values in `{ }`: \
                     `import all from \"enemies\";`.",
                );
            }
            _ => {
                let at = self.here();
                return self.fail(
                    at,
                    "The file's name goes in quotes after `from`, without `.cas`: `import Goblin \
                     from \"enemies\";`.",
                );
            }
        };
        self.semicolon()?;
        Some(Import {
            pos,
            names,
            all,
            file,
            file_pos,
        })
    }
}
