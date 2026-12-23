//! `cas info`: what every name in a program is, for an editor such as Ledger.
//!
//! For the file given, and every file it imports, it lists each name defined (variables,
//! fields, methods, their values, modules, abilities, states and their options, data blocks
//! and their values, events), with its type as Cas writes it and where it can be seen; every place a
//! name is used, pointing at its definition; what follows a `.` after each module, data block
//! and state; and Cas's ready-made tools by type. It works even when the program has
//! mistakes, giving everything it could work out and the mistakes beside it.
//!
//! An editor uses it to jump to a definition, show a value's type, rename every use of a name,
//! and suggest what can follow a `.`. The JSON is described in docs/editor-json.md; its
//! `"format"` number changes only when something is taken away or changes meaning.
//!
//! `gather.rs` works the names out from the checked program; `about.rs` finds the comment above
//! each; `tools.rs` holds the ready-made
//! tools.

mod about;
mod gather;
pub mod start;
pub mod tools;

use std::fmt::Write as _;

use crate::mistake::{Mistake, Pos};
use crate::project::{Files, Host};

pub use gather::Visible;

/// The JSON's shape. Raised only when something is taken away or changes meaning; new fields
/// can be added without it.
pub const FORMAT: u32 = 1;

/// Everything `cas info` says about a program.
pub struct Info {
    /// Each file's name as shown, by its number; the first is the one given.
    pub files: Vec<String>,
    pub definitions: Vec<Definition>,
    /// Every use of a name, in the order they're written.
    pub uses: Vec<Use>,
    /// Every `link` and `unlink` written in the program, in the order they're written.
    pub links: Vec<LinkInfo>,
    pub mistakes: Vec<Mistake>,
    pub hints: Vec<Mistake>,
}

/// A `link` or `unlink` written in the program, as the checker placed it: for an editor's list
/// of the links each thing is part of. What the checker couldn't place is `"unknown"`, never
/// a guess.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkInfo {
    /// `unlink` rather than `link`.
    pub unlink: bool,
    /// The event's name, as written.
    pub event: String,
    /// Where the event is from: `"self"` (the module's own), `"host"` (one of the host's fields,
    /// `entity`), `"field"` (one of the module's fields, `door`), `"part"` (one of its parts),
    /// `"game"` (a game-wide event), `"variable"` (a variable, `front`), `"single"` (a single
    /// module, by its name), `"value"` (anything else written, `doors[0]`), or `"unknown"`.
    pub from: &'static str,
    /// The name it's from, as written (`entity`, `door`, `doors[0]`); none for `"self"`,
    /// `"game"` and `"unknown"`.
    pub from_name: Option<String>,
    /// The type of the one sending, as the checker knows it (`Entity`); none for a game-wide
    /// event, `"unknown"` when the checker couldn't tell.
    pub sender: Option<String>,
    /// The method it goes to, as written (its name).
    pub method: String,
    /// The type of the module whose method it is; none for a method at the top of a file,
    /// `"unknown"` when the checker couldn't tell.
    pub receiver: Option<String>,
    /// The module it's written in; none at the top of a file.
    pub module: Option<String>,
    /// Where `link` (or `unlink`) is written.
    pub at: Pos,
}

/// A name defined in the program.
pub struct Definition {
    /// Its number, which uses point at.
    pub id: usize,
    /// As written.
    pub name: String,
    /// `variable`, `parameter`, `field`, `method`, `event`, `module`, `assembly`, `ability`,
    /// `state`, `option`, `data` or `value` (a data block's).
    pub kind: &'static str,
    /// Its type as Cas writes it: `Array(int)`, `method int(int a, int b)`, `Mood` for one of
    /// `Mood`'s options, `event(int damage)`, or the kind itself for modules, states and data.
    pub ty: String,
    /// Where its name is written.
    pub at: Pos,
    /// The column just after its name.
    pub end_column: usize,
    /// Where it can be used by its name alone.
    pub visible: Visible,
    /// What it belongs to: a field's module, a value's method, an option's state.
    pub inside: Option<usize>,
    pub exported: bool,
    pub locked: bool,
    /// A module's field or method written `private`: written in the JSON only when true.
    pub private: bool,
    /// A module's field or method written `static`: written in the JSON only when true.
    pub is_static: bool,
    /// A module written `single module`: written in the JSON only when true.
    pub single: bool,
    /// For a module or assembly, every ability it has (named after `can` by it or a module it's
    /// built on, with those they build on); for an ability, every ability it builds on.
    /// Written in the JSON only when there are some.
    pub can: Vec<String>,
    /// An option's path from its state: `Awake.Alert`.
    pub path: Option<String>,
    /// For a module, ability, data block or state: what can follow its `.`.
    pub members: Vec<Member>,
    /// For a module's field or a variable at the top of a file: its starting value when it's
    /// written out plainly (`Some(Some(…))`), or `Some(None)` when it's worked out from other
    /// values (or it's an assembly's part); `None` for everything else.
    pub start: Option<Option<start::Start>>,
    /// What the comment right above it says, for an editor to show with it; written in the JSON
    /// only when there's one.
    pub about: Option<String>,
    /// For a module's field: its hints for a Properties panel (decision 163), each written in
    /// the JSON only when it's there.
    pub hints: FieldHints,
}

/// A field's hints, ready for the JSON: its range's ends as JSON values (numbers, or text for a
/// `bigInt`'s digits), its tip and its group's heading.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldHints {
    pub range: Option<(String, String)>,
    pub tip: Option<String>,
    pub group: Option<String>,
}

/// Something that can follow a `.`.
pub struct Member {
    pub name: String,
    pub kind: &'static str,
    pub ty: String,
    /// Its definition, or none for what Cas keeps by itself (`state`, `stateTime`,
    /// `stateOrigin`).
    pub definition: Option<usize>,
    /// The module (or data block, or state) it's written in: another one for a member a module
    /// gets through `like`.
    pub from: String,
    /// Written `private` (in the JSON only when true).
    pub private: bool,
    /// Written `static` (in the JSON only when true).
    pub is_static: bool,
    /// For a field the module (or one between it and `from`) gives a new starting value
    /// written short, `cost: 7;` (decision 176): that starting value, as a definition's `start`,
    /// its hints, and the module it's written in.
    pub regiven: Option<Regiven>,
}

/// A field's new starting value, given short in a module built on the field's module.
#[derive(Clone)]
pub struct Regiven {
    pub module: String,
    pub start: Option<start::Start>,
    pub hints: FieldHints,
}

/// A use of a name.
pub struct Use {
    pub at: Pos,
    /// How many letters long the name is.
    pub length: usize,
    pub definition: usize,
}

/// What every name is in the program whose first file is `text` (shown as `shown`, named
/// `name` from the project folder), reading the files it imports from `files`.
pub fn gather(shown: &str, name: &str, text: &str, files: &mut dyn Files) -> Info {
    crate::project::for_editor(shown, name, text, files, gather::gather)
}

/// The same, as JSON.
pub fn info(shown: &str, name: &str, text: &str, files: &mut dyn Files) -> String {
    as_json(&gather(shown, name, text, files))
}

/// What every name is in a program run inside a host, which gives it `host`, as
/// [`crate::project::translate_hosted`] does: the host's library is read and checked with
/// the program (its names and types are in the info, its file among `files`), and the
/// host's fields (`entity`) are known, so a module using them has no false mistakes.
pub fn gather_hosted(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    host: &Host,
) -> Info {
    crate::project::for_editor_hosted(shown, name, text, files, host, gather::gather)
}

/// The same, as JSON.
pub fn info_hosted(
    shown: &str,
    name: &str,
    text: &str,
    files: &mut dyn Files,
    host: &Host,
) -> String {
    as_json(&gather_hosted(shown, name, text, files, host))
}

/// Info as JSON: see docs/editor-json.md.
pub fn as_json(info: &Info) -> String {
    let file = |n: usize| text(info.files.get(n).map_or("", String::as_str));
    let mut out = String::with_capacity(256 + info.definitions.len() * 200 + info.uses.len() * 80);
    let _ = writeln!(out, "{{\n  \"format\": {FORMAT},");
    let _ = writeln!(out, "  \"cas\": {},", text(crate::VERSION));
    let _ = writeln!(out, "  \"file\": {},", file(0));
    let names: Vec<String> = info.files.iter().map(|f| text(f)).collect();
    let _ = writeln!(out, "  \"files\": [{}],", names.join(", "));
    out.push_str("  \"definitions\": [");
    for (i, d) in info.definitions.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        let _ = write!(
            out,
            "    {{\"id\": {}, \"name\": {}, \"kind\": {}, \"type\": {}, \"file\": {}, \
             \"line\": {}, \"column\": {}, \"endColumn\": {}, \"visible\": {{\"file\": {}, \
             \"from\": {}, \"to\": {}}}, \"inside\": {}, \"exported\": {}, \"locked\": {}",
            d.id,
            text(&d.name),
            text(d.kind),
            text(&d.ty),
            file(d.at.file),
            d.at.line,
            d.at.column,
            d.end_column,
            file(d.visible.file),
            d.visible.from,
            d.visible.to,
            d.inside.map_or("null".to_string(), |i| i.to_string()),
            d.exported,
            d.locked,
        );
        if let Some(path) = &d.path {
            let _ = write!(out, ", \"path\": {}", text(path));
        }
        if let Some(start) = &d.start {
            let json = start
                .as_ref()
                .map_or("null".to_string(), |s| start::as_json(s, text));
            let _ = write!(out, ", \"start\": {json}");
        }
        if let Some((low, high)) = &d.hints.range {
            let _ = write!(out, ", \"range\": [{low}, {high}]");
        }
        if let Some(tip) = &d.hints.tip {
            let _ = write!(out, ", \"tip\": {}", text(tip));
        }
        if let Some(group) = &d.hints.group {
            let _ = write!(out, ", \"group\": {}", text(group));
        }
        if let Some(about) = &d.about {
            let _ = write!(out, ", \"about\": {}", text(about));
        }
        marks(&mut out, d.private, d.is_static);
        if d.single {
            out.push_str(", \"single\": true");
        }
        if !d.can.is_empty() {
            let names: Vec<String> = d.can.iter().map(|n| text(n)).collect();
            let _ = write!(out, ", \"can\": [{}]", names.join(", "));
        }
        if matches!(d.kind, "module" | "assembly" | "ability" | "data" | "state") {
            out.push_str(", \"members\": [");
            for (k, m) in d.members.iter().enumerate() {
                if k > 0 {
                    out.push_str(", ");
                }
                let _ = write!(
                    out,
                    "{{\"name\": {}, \"kind\": {}, \"type\": {}, \"definition\": {}, \
                     \"from\": {}",
                    text(&m.name),
                    text(m.kind),
                    text(&m.ty),
                    m.definition.map_or("null".to_string(), |i| i.to_string()),
                    text(&m.from),
                );
                marks(&mut out, m.private, m.is_static);
                if let Some(r) = &m.regiven {
                    let json = r
                        .start
                        .as_ref()
                        .map_or("null".to_string(), |s| start::as_json(s, text));
                    let _ = write!(out, ", \"start\": {json}, \"startIn\": {}", text(&r.module));
                    if let Some((low, high)) = &r.hints.range {
                        let _ = write!(out, ", \"range\": [{low}, {high}]");
                    }
                    if let Some(tip) = &r.hints.tip {
                        let _ = write!(out, ", \"tip\": {}", text(tip));
                    }
                    if let Some(group) = &r.hints.group {
                        let _ = write!(out, ", \"group\": {}", text(group));
                    }
                }
                out.push('}');
            }
            out.push(']');
        }
        out.push('}');
    }
    out.push_str(if info.definitions.is_empty() {
        "],\n"
    } else {
        "\n  ],\n"
    });
    out.push_str("  \"uses\": [");
    for (i, u) in info.uses.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        let _ = write!(
            out,
            "    {{\"file\": {}, \"line\": {}, \"column\": {}, \"length\": {}, \
             \"definition\": {}}}",
            file(u.at.file),
            u.at.line,
            u.at.column,
            u.length,
            u.definition
        );
    }
    out.push_str(if info.uses.is_empty() {
        "],\n"
    } else {
        "\n  ],\n"
    });
    out.push_str("  \"links\": [");
    for (i, l) in info.links.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        let maybe = |s: &Option<String>| s.as_deref().map_or("null".to_string(), text);
        let _ = write!(
            out,
            "    {{\"kind\": {}, \"event\": {}, \"from\": {}, \"fromName\": {}, \
             \"sender\": {}, \"method\": {}, \"receiver\": {}, \"module\": {}, \"file\": {}, \
             \"line\": {}, \"column\": {}}}",
            text(if l.unlink { "unlink" } else { "link" }),
            text(&l.event),
            text(l.from),
            maybe(&l.from_name),
            maybe(&l.sender),
            text(&l.method),
            maybe(&l.receiver),
            maybe(&l.module),
            file(l.at.file),
            l.at.line,
            l.at.column,
        );
    }
    out.push_str(if info.links.is_empty() {
        "],\n"
    } else {
        "\n  ],\n"
    });
    let mut problems: Vec<(&Mistake, &str)> = info
        .mistakes
        .iter()
        .map(|m| (m, "mistake"))
        .chain(info.hints.iter().map(|h| (h, "hint")))
        .collect();
    problems.sort_by_key(|(m, _)| m.pos);
    out.push_str("  \"mistakes\": [");
    for (i, (m, kind)) in problems.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        let _ = write!(
            out,
            "    {{\"kind\": \"{kind}\", \"file\": {}, \"line\": {}, \"column\": {}, \
             \"message\": {}}}",
            file(m.pos.file),
            m.pos.line,
            m.pos.column,
            text(&m.message)
        );
    }
    out.push_str(if problems.is_empty() {
        "],\n"
    } else {
        "\n  ],\n"
    });
    out.push_str("  \"tools\": [");
    for (i, t) in tools::TOOLS.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        let _ = write!(
            out,
            "    {{\"type\": {}, \"name\": {}, \"signature\": {}, \"help\": {}, \"box\": {}}}",
            text(t.on),
            text(t.name),
            text(t.signature),
            text(t.help),
            tools::on_a_box(t)
        );
    }
    out.push_str("\n  ],\n");
    // Cas's own words, for an editor's colours and its renaming: those kept everywhere, and
    // those with a job in only one place, which are names everywhere else (decision 165).
    let listed = |words: &mut dyn Iterator<Item = &&str>| {
        words.map(|w| text(w)).collect::<Vec<_>>().join(", ")
    };
    let _ = write!(
        out,
        "  \"words\": {{\"kept\": [{}], \"inPlace\": [{}]}}\n}}\n",
        listed(
            &mut crate::words::CAS_WORDS
                .iter()
                .filter(|w| crate::words::is_reserved(w))
        ),
        listed(&mut crate::words::PLACE_WORDS.iter())
    );
    out
}

/// `"private": true` and `"static": true`, for what's marked so; nothing for the rest.
fn marks(out: &mut String, private: bool, is_static: bool) {
    if private {
        out.push_str(", \"private\": true");
    }
    if is_static {
        out.push_str(", \"static\": true");
    }
}

/// Text as a JSON string.
fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
