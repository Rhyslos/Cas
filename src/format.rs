//! `cas format`: writes a program out again in Cas's one standard layout, without changing
//! what it does.
//!
//! The layout follows the rulebook's own examples:
//!
//! - **4 spaces** for each block, list or bracket left open on an earlier line; a statement
//!   carried on to the next line gets 4 more.
//! - **`{` on the same line** as what it belongs to: a `{` starting a line is moved up to the
//!   end of the line before, unless that line ends a statement or an item, or has a comment.
//!   In the same way `or` and `error` go up after the `}` before them: `} or {`.
//! - **One statement per line:** a line holding several (`a: 1; b: 2;`) is split after each
//!   `;`, and after a block's `}` when another statement follows.
//! - **Every block with something inside is opened onto lines of its own:** the `{` ends
//!   its line, the insides go below it, one statement to a line, and the `}` starts a line
//!   of its own (with `or`, `error`, `;` or `)` after it, as written). So
//!   `is hp in 1..5? then { print("Low"); }` becomes three lines. An empty block stays `{ }`,
//!   and a data block's values (`{ speed: 0, clip: "idle" }`, `new Dog { name: "Bo" }`) aren't
//!   a block of code, so they stay on their line.
//! - **Spaces** after `:`, `,`, `?` and `;`, around signs (`a + b`, `x == 1`, `=>`, `|`), none
//!   inside brackets, around `.` or `..`, before `(` in a call or `[` reading an item, or after
//!   a `-` in front of a value (`-1`). A space always goes before a `{`.
//! - **An `attach`'s values,** one option to a line, are lined up in columns, as the rulebook
//!   writes them: `Idle:     { speed: 0,   clip: "idle" };`.
//! - **Comments stay exactly where they were,** on the line with the code they followed, with
//!   the same spaces before them, so comments lined up stay lined up. A `--[[ … ]]` over
//!   several lines is kept exactly as written, its later lines and all. One written before
//!   code on its line (`print(--[[ hp ]] 3);`) goes along with that code, with one space after
//!   it. Code written after the `]]` of one over several lines can't be laid out, so the file
//!   is left as it is, with a mistake saying how to write it.
//! - **Blank lines** are kept, but never more than one in a row, nor at the start or end.
//! - **Text is kept exactly as written,** values in braces and all. Trailing spaces go.
//! - **`end` on the last line,** followed by a new line (and any comments written after it).
//! - Long lines are left as they are: nothing is wrapped.
//!
//! Only spaces and line breaks change, never a token, and a line break is only ever added
//! after a `;`, `{` or `}`, before a `}` or `end`, or taken away before a `{`, `or` or
//! `error`, where Cas doesn't look at lines. To be sure, the result is read again: it must have no mistakes and exactly the same tokens, or
//! the file is left as it was. A file with mistakes that stop it being read is never changed.

use crate::lexer::{lex_with_comments, Comment};
use crate::mistake::{Mistake, Mistakes, Pos};
use crate::token::{Kind, Piece, Token};

/// One level of indenting.
pub const INDENT: &str = "    ";

/// A program in the standard layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formatted {
    pub text: String,
    /// Where each line of the original went: `lines[0]` is the line (from 1) that line 1 is
    /// on now. A line merged into the one before, or split, gives the line its first code is
    /// on; a blank line dropped gives the line after it.
    pub lines: Vec<usize>,
}

/// `source` in the standard layout, or the mistakes that stop it being read (then it's best
/// left as it is).
///
/// Like translating, it works on a thread of its own with plenty of room
/// ([`crate::project::ROOM`]), so a deeply nested program never runs out of room.
pub fn format(source: &str) -> Result<Formatted, Vec<Mistake>> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("cas format".to_string())
            .stack_size(crate::project::ROOM)
            .spawn_scoped(scope, || format_here(source))
            .map(|worker| worker.join())
    })
    .unwrap_or_else(|_| Ok(format_here(source)))
    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn format_here(source: &str) -> Result<Formatted, Vec<Mistake>> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let (tokens, hints, comments) = read(source)?;
    let lines = lines_of(source);
    let crlf = source.contains("\r\n");
    let layout = match Layout::new(&lines, &tokens, &hints, &comments) {
        Ok(layout) => layout,
        Err(Problem::CodeAfterComment(pos)) => return Err(vec![code_after_comment(pos)]),
        Err(Problem::CasWentWrong) => return Err(cas_went_wrong()),
    };
    let written = layout.write(crlf).ok_or_else(cas_went_wrong)?;
    // Read it again: anything but the same tokens, read the same way, and the same comments,
    // without mistakes, and it's left alone.
    let texts = comment_texts(&lines, &comments);
    match read(&written.text) {
        Ok((again, again_hints, again_comments))
            if same_tokens(&tokens, &again)
                && hints == again_hints
                && texts == comment_texts(&lines_of(&written.text), &again_comments) =>
        {
            Ok(written)
        }
        _ => Err(cas_went_wrong()),
    }
}

/// A program's lines, each as its letters, without their line ends.
fn lines_of(source: &str) -> Vec<Vec<char>> {
    source
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).chars().collect())
        .collect()
}

/// The letters from `from` to `to` (both included), over as many lines as they cover, with
/// `\n` between lines.
fn letters_between(lines: &[Vec<char>], from: Pos, to: Pos) -> Option<String> {
    let mut out = String::new();
    for line in from.line..=to.line {
        let chars = lines.get(line - 1)?;
        let start = if line == from.line {
            from.column - 1
        } else {
            0
        };
        // A `\r` before a line's end isn't in `lines`, so a comment ending there stops short.
        let end = if line == to.line {
            to.column.min(chars.len())
        } else {
            chars.len()
        };
        if line != from.line {
            out.push('\n');
        }
        out.extend(chars.get(start..end)?);
    }
    Some(out)
}

/// Every comment's text, in order, to be sure laying the file out kept each one as it was
/// (but for spaces at the end of a line, which always go).
fn comment_texts(lines: &[Vec<char>], comments: &[Comment]) -> Vec<Option<String>> {
    comments
        .iter()
        .map(|c| {
            letters_between(lines, c.pos, c.last).map(|text| {
                text.lines()
                    .map(str::trim_end)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
        })
        .collect()
}

/// Why a file couldn't be laid out.
enum Problem {
    /// Code after the `]]` of a comment over several lines, at this place.
    CodeAfterComment(Pos),
    /// Something that never happens with a file read without mistakes.
    CasWentWrong,
}

/// The mistake for code written after the `]]` of a comment over several lines: the program
/// is fine, but `cas format` can't keep both where they are.
fn code_after_comment(pos: Pos) -> Mistake {
    Mistake {
        pos,
        message: "`cas format` can't lay out code written after the `]]` of a comment over \
                  several lines, so the file was left as it is. Start the code on a new line \
                  after the `]]`, then format it again."
            .to_string(),
    }
}

/// The mistake for a file the formatter couldn't lay out without changing it: never the
/// programmer's fault.
fn cas_went_wrong() -> Vec<Mistake> {
    vec![Mistake {
        pos: Pos::new(1, 1),
        message: "Cas couldn't lay this file out without changing what it says, so it was left \
                  as it is. This is a mistake in Cas, not in your code: please tell Cas's \
                  makers, with the file."
            .to_string(),
    }]
}

/// The program's tokens, its hints' openings and its comments, if it can be read without
/// mistakes.
type Read = (Vec<Token>, Vec<usize>, Vec<Comment>);

fn read(source: &str) -> Result<Read, Vec<Mistake>> {
    let mut mistakes = Mistakes::default();
    let (tokens, comments) = lex_with_comments(source, 0, &mut mistakes);
    let program = crate::parser::parse(&tokens, &mut mistakes);
    if mistakes.is_empty() && !mistakes.too_deep {
        let hints = hint_opens(&program, &tokens);
        Ok((tokens, hints, comments))
    } else {
        Err(mistakes.into_sorted())
    }
}

/// The tokens that open a field's hints (`5 (0..10)`): a space always goes before them, since
/// brackets holding only a tip straight after a name would be a call (decision 163).
fn hint_opens(program: &crate::ast::Program, tokens: &[Token]) -> Vec<usize> {
    let mut opens = Vec::new();
    for statement in &program.statements {
        let crate::ast::Statement::Module(m) = statement else {
            continue;
        };
        for f in m.has.iter().flat_map(|h| &h.fields) {
            if let Some(at) = f.hints.pos {
                if let Ok(i) = tokens.binary_search_by_key(&at, |t| t.pos) {
                    opens.push(i);
                }
            }
        }
    }
    opens.sort_unstable();
    opens
}

/// Whether two lists of tokens are the same, wherever they are.
pub fn same_tokens(a: &[Token], b: &[Token]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_kind(&x.kind, &y.kind))
}

fn same_kind(a: &Kind, b: &Kind) -> bool {
    match (a, b) {
        (Kind::Template(x), Kind::Template(y)) => {
            x.len() == y.len()
                && x.iter().zip(y).all(|(p, q)| match (p, q) {
                    (Piece::Text(s), Piece::Text(t)) => s == t,
                    (Piece::Value(s, _, p), Piece::Value(t, _, q)) => {
                        same_tokens(s, t) && p.as_ref().map(|p| &p.0) == q.as_ref().map(|q| &q.0)
                    }
                    _ => false,
                })
        }
        (Kind::Float(x), Kind::Float(y)) => x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

/// Words after which a `-` is a sign in front of a value (`return -1`), and a `(` or `[`
/// isn't a call or an item read (`loop (…)`, `in [1, 2]`), so it gets a space.
const WORDS_BEFORE_A_VALUE: &[&str] = &[
    "return", "by", "is", "either", "or", "not", "in", "then", "await", "assert", "after", "every",
    "over", "when", "wait", "loop", "error", "tween", "destroy", "new",
];

/// A line as it will be written: its tokens (by number), and its comment.
struct Line {
    tokens: Vec<usize>,
    /// The comments after its code, as written: over several lines when a `--[[ … ]]` is.
    comment: Option<String>,
    /// The original lines the comment carries on over, after the one it starts on.
    comment_lines: Vec<usize>,
    /// The spaces before the comment, as written.
    gap: usize,
    /// The original line it starts on.
    from: usize,
    /// Original lines joined onto it: a `{` moved up.
    joined: Vec<usize>,
}

struct Layout<'a> {
    tokens: &'a [Token],
    /// Each token as written.
    written: Vec<String>,
    lines: Vec<Line>,
    /// How many lines the original had.
    original: usize,
    /// The tokens opening a field's hints, which always get a space before them.
    hints: &'a [usize],
}

impl<'a> Layout<'a> {
    /// Cuts the original into lines of tokens and comments. A problem only for code after a
    /// comment over several lines; anything else that can't be placed never happens with a
    /// file the lexer read without mistakes.
    fn new(
        source: &[Vec<char>],
        tokens: &'a [Token],
        hints: &'a [usize],
        comments: &[Comment],
    ) -> Result<Layout<'a>, Problem> {
        let wrong = || Problem::CasWentWrong;
        let mut written: Vec<String> = Vec::with_capacity(tokens.len());
        for t in tokens {
            if t.pos.line != t.last.line {
                return Err(wrong());
            }
            let line = source.get(t.pos.line - 1).ok_or_else(wrong)?;
            let letters = line
                .get(t.pos.column - 1..t.last.column)
                .ok_or_else(wrong)?;
            written.push(letters.iter().collect());
        }
        // Comments written before code on their line go along with it: `--[[ hp ]] 3`.
        let mut before_code = vec![false; comments.len()];
        let mut first_before: Vec<Option<Pos>> = vec![None; tokens.len()];
        for (i, c) in comments.iter().enumerate() {
            let next = tokens.partition_point(|t| t.pos < c.last);
            let Some(t) = tokens.get(next).filter(|t| t.pos.line == c.last.line) else {
                continue;
            };
            if c.pos.line != c.last.line {
                return Err(Problem::CodeAfterComment(t.pos));
            }
            before_code[i] = true;
            first_before[next].get_or_insert(c.pos);
        }
        for (t, from) in first_before.iter().enumerate() {
            if let Some(from) = *from {
                let line = &source[from.line - 1];
                let glued: String = line[from.column - 1..tokens[t].pos.column - 1]
                    .iter()
                    .collect();
                written[t] = format!("{} {}", glued.trim_end(), written[t]);
            }
        }
        let after_code: Vec<&Comment> = comments
            .iter()
            .zip(&before_code)
            .filter(|(_, before)| !**before)
            .map(|(c, _)| c)
            .collect();
        let mut lines = Vec::with_capacity(source.len());
        let mut next = 0;
        let mut next_comment = 0;
        let mut number = 0;
        while number < source.len() {
            number += 1;
            let start = number;
            let chars = &source[number - 1];
            let mut on_line = Vec::new();
            while next < tokens.len() && tokens[next].pos.line == number {
                on_line.push(next);
                next += 1;
            }
            let after = on_line.last().map_or(0, |&t| tokens[t].last.column);
            let rest: String = chars.get(after..).ok_or_else(wrong)?.iter().collect();
            let trimmed = rest.trim_start();
            let mut comment_lines = Vec::new();
            let (comment, gap) = if trimmed.starts_with("--") {
                let gap = rest.chars().count() - trimmed.chars().count();
                // The comments from here on, as long as each starts on a line an earlier one
                // reaches: a `--[[ … ]]` over several lines takes those lines with it.
                let mut reaches = number;
                while let Some(c) = after_code.get(next_comment) {
                    if c.pos.line > reaches {
                        break;
                    }
                    reaches = reaches.max(c.last.line);
                    next_comment += 1;
                }
                // Spaces at the end of each line go, as everywhere.
                let mut comment = trimmed.trim_end().to_string();
                for later in number + 1..=reaches {
                    let letters: String = source.get(later - 1).ok_or_else(wrong)?.iter().collect();
                    comment.push('\n');
                    comment.push_str(letters.trim_end());
                    comment_lines.push(later);
                }
                number = reaches;
                (Some(comment), gap.max(1))
            } else if trimmed.trim_end().is_empty() {
                (None, 0)
            } else {
                return Err(wrong());
            };
            lines.push(Line {
                tokens: on_line,
                comment,
                comment_lines,
                gap,
                from: start,
                joined: Vec::new(),
            });
        }
        if next != tokens.len() {
            return Err(wrong());
        }
        let mut layout = Layout {
            tokens,
            written,
            lines,
            original: source.len(),
            hints,
        };
        layout.join_braces();
        layout.split_statements();
        layout.open_blocks();
        Ok(layout)
    }

    fn sign(&self, t: usize) -> Option<&'static str> {
        match self.tokens[t].kind {
            Kind::Sign(s) => Some(s),
            _ => None,
        }
    }

    fn is_word(&self, t: usize, word: &str) -> bool {
        self.tokens[t].is_word(word)
    }

    /// Whether the `or` at `t` is a `check`'s, `or => …`, rather than a question's `} or {`.
    fn check_or(&self, t: usize) -> bool {
        self.tokens.get(t + 1).is_some_and(|n| n.is_sign("=>"))
    }

    /// A `{` starting a line goes up to the end of the line before, when that line carries on
    /// into it: `method bark()` then `{`.
    fn join_braces(&mut self) {
        let mut joined: Vec<Line> = Vec::with_capacity(self.lines.len());
        for line in std::mem::take(&mut self.lines) {
            let starts_with_brace = line
                .tokens
                .first()
                .is_some_and(|&t| self.sign(t) == Some("{"));
            // `or` and `error` go after the `}` before them: `} or {`, `} error (…) {`. A
            // `check`'s `or =>` is a line of its own, as each `when` is.
            let goes_after_brace = line.tokens.first().is_some_and(|&t| {
                (self.is_word(t, "or") && !self.check_or(t)) || self.is_word(t, "error")
            });
            let after_brace = goes_after_brace
                && joined.last().is_some_and(|before: &Line| {
                    before.from + 1 + before.joined.len() == line.from
                        && before.comment.is_none()
                        && before
                            .tokens
                            .last()
                            .is_some_and(|&t| self.sign(t) == Some("}"))
                });
            let joins = after_brace
                || starts_with_brace
                    && joined.last().is_some_and(|before: &Line| {
                        before.from + 1 + before.joined.len() == line.from
                            && before.comment.is_none()
                            && before.tokens.last().is_some_and(|&t| {
                                !matches!(
                                    self.sign(t),
                                    Some(";" | "{" | "}" | "," | "(" | "[" | "=>")
                                ) && !self.is_word(t, "end")
                            })
                    });
            if joins {
                let before = joined.last_mut().expect("checked above");
                before.tokens.extend(line.tokens);
                before.joined.push(line.from);
                before.comment = line.comment;
                before.comment_lines = line.comment_lines;
                before.gap = line.gap;
            } else {
                joined.push(line);
            }
        }
        self.lines = joined;
    }

    /// One statement per line: a line is split after a `;` that ends a statement, after a
    /// block's `}` when another statement follows, and before `end`.
    fn split_statements(&mut self) {
        let mut split: Vec<Line> = Vec::with_capacity(self.lines.len());
        for line in std::mem::take(&mut self.lines) {
            self.split_line(line, &mut split);
        }
        self.lines = split;
    }

    /// Every block with something inside, written on one line, is opened onto lines of its
    /// own: the `{` ends its line, the insides go on the lines below, and the `}` starts the
    /// line after them, with whatever followed it (`} or {`, `};`, `});`). A data block's
    /// values (`{ speed: 0, clip: "idle" }`, `new Dog { name: "Bo" }`) aren't a block of code,
    /// and stay as written; so does an empty block, `{ }`.
    fn open_blocks(&mut self) {
        let mut opened: Vec<Line> = Vec::with_capacity(self.lines.len());
        // Lines still to look at, the next one last.
        let mut waiting: Vec<Line> = Vec::new();
        for line in std::mem::take(&mut self.lines).into_iter() {
            waiting.push(line);
            while let Some(line) = waiting.pop() {
                let Some((open, close)) = self.first_block_on(&line) else {
                    opened.push(line);
                    continue;
                };
                let head = Line {
                    tokens: line.tokens[..=open].to_vec(),
                    comment: None,
                    comment_lines: Vec::new(),
                    gap: 0,
                    from: line.from,
                    joined: Vec::new(),
                };
                let inside = Line {
                    tokens: line.tokens[open + 1..close].to_vec(),
                    comment: None,
                    comment_lines: Vec::new(),
                    gap: 0,
                    from: line.from,
                    joined: Vec::new(),
                };
                let tail = Line {
                    tokens: line.tokens[close..].to_vec(),
                    ..line
                };
                let mut pieces = Vec::new();
                for piece in [head, inside, tail] {
                    self.split_line(piece, &mut pieces);
                }
                waiting.extend(pieces.into_iter().rev());
            }
        }
        self.lines = opened;
    }

    /// The first block of code with something inside that opens and closes on `line`: where
    /// its `{` and `}` are in the line's tokens.
    fn first_block_on(&self, line: &Line) -> Option<(usize, usize)> {
        let tokens = &line.tokens;
        for (open, &t) in tokens.iter().enumerate() {
            if self.sign(t) != Some("{") {
                continue;
            }
            let mut depth = 0usize;
            let mut close = None;
            for (i, &u) in tokens.iter().enumerate().skip(open) {
                match self.sign(u) {
                    Some("(" | "[" | "{") => depth += 1,
                    Some(")" | "]" | "}") => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(close) = close {
                if self.is_code_block(tokens[open], tokens[close]) {
                    return Some((open, close));
                }
            }
        }
        None
    }

    /// Whether the braces at tokens `open` and `close` hold code (statements, a module's
    /// insides, a data block's shape) rather than being empty or a data block's values. Values
    /// are always `name: value`, split by `,`, with no `;`; code always ends in `;` or `}`, and
    /// never starts with a name and `:` without a `;` after it.
    fn is_code_block(&self, open: usize, close: usize) -> bool {
        if close == open + 1 {
            return false;
        }
        let mut depth = 0usize;
        for t in open + 1..close {
            match self.sign(t) {
                Some("(" | "[" | "{") => depth += 1,
                Some(")" | "]" | "}") => depth = depth.saturating_sub(1),
                Some(";") if depth == 0 => return true,
                _ => {}
            }
        }
        let starts_with_a_name =
            matches!(self.tokens[open + 1].kind, Kind::Word(_)) && self.sign(open + 2) == Some(":");
        !starts_with_a_name
    }

    /// Splits one line after each statement in it (see [`Layout::split_statements`]). Brackets
    /// closed at the line's start don't count, so `} or { a(); }` stays whole.
    fn split_line(&self, line: Line, split: &mut Vec<Line>) {
        let mut depth = 0usize;
        let mut start = 0;
        let count = line.tokens.len();
        for i in 0..count {
            let t = line.tokens[i];
            match self.sign(t) {
                Some("(" | "[" | "{") => depth += 1,
                Some(")" | "]" | "}") => depth = depth.saturating_sub(1),
                _ => {}
            }
            let Some(next) = line.tokens.get(i + 1).copied() else {
                break;
            };
            let ends_here = depth == 0
                && (self.sign(t) == Some(";")
                    || (self.sign(t) == Some("}")
                        && matches!(self.tokens[next].kind, Kind::Word(_))
                        && !(self.is_word(next, "or") && !self.check_or(next))
                        && !self.is_word(next, "error"))
                    || self.is_word(next, "end"));
            if ends_here {
                split.push(Line {
                    tokens: line.tokens[start..=i].to_vec(),
                    comment: None,
                    comment_lines: Vec::new(),
                    gap: 0,
                    from: line.from,
                    joined: Vec::new(),
                });
                start = i + 1;
            }
        }
        split.push(Line {
            tokens: line.tokens[start..].to_vec(),
            ..line
        });
    }

    /// The program, written out.
    fn write(&self, crlf: bool) -> Option<Formatted> {
        let mut out: Vec<String> = Vec::with_capacity(self.lines.len());
        let mut map = vec![0usize; self.original];
        // Brackets still open, innermost last.
        let mut open: Vec<Open> = Vec::new();
        // The lines that are an attached option's values, lined up after.
        let mut entries: Vec<(usize, Entry)> = Vec::new();
        // Whether the last line with code ended in the middle of a statement.
        let mut carrying_on = false;
        let mut before: Option<usize> = None;
        let mut blank_waiting = false;
        // The later lines of comments over several lines: the original line, the written line
        // its comment starts on, and how many lines further on it is.
        let mut carried_on: Vec<(usize, usize, usize)> = Vec::new();
        for line in &self.lines {
            if line.tokens.is_empty() && line.comment.is_none() {
                blank_waiting = !out.is_empty();
                continue;
            }
            if blank_waiting {
                out.push(String::new());
                blank_waiting = false;
            }
            let here = out.len();
            for &from in std::iter::once(&line.from).chain(&line.joined) {
                if map[from - 1] == 0 {
                    map[from - 1] = here + 1;
                }
            }
            for (k, &later) in line.comment_lines.iter().enumerate() {
                carried_on.push((later, here, k + 1));
            }
            // Closing brackets at the start come off before the line's indent is worked out.
            let closing = line
                .tokens
                .iter()
                .take_while(|&&t| matches!(self.sign(t), Some(")" | "]" | "}")))
                .count();
            let kept = open.len().saturating_sub(closing);
            let mut level = levels(&open[..kept]);
            let in_block = open[..kept].last().is_none_or(|o| o.sign == "{");
            let in_attach = closing == 0 && open[..kept].last().is_some_and(|o| o.attach);
            let first_opens = line
                .tokens
                .first()
                .is_some_and(|&t| self.sign(t) == Some("{"));
            if carrying_on && in_block && closing == 0 && !first_opens {
                level += 1;
            }
            let mut text = INDENT.repeat(level);
            let mut first = true;
            for &t in &line.tokens {
                let next = &self.tokens[t];
                if let Some(b) = before {
                    if !first && self.space_between(b, t, &open) {
                        text.push(' ');
                    }
                }
                first = false;
                text.push_str(&self.written[t]);
                match next.kind {
                    Kind::Sign(sign @ ("(" | "[" | "{")) => {
                        let state_list = sign == "["
                            && (before.is_some_and(|b| self.sign(b) == Some("="))
                                || open.last().is_some_and(|o| o.state_list));
                        let attach = sign == "{" && self.opens_attach(t);
                        open.push(Open {
                            sign,
                            line: here,
                            state_list,
                            attach,
                        });
                    }
                    Kind::Sign(")" | "]" | "}") => {
                        open.pop();
                    }
                    _ => {}
                }
                before = Some(t);
            }
            if let Some(&last) = line.tokens.last() {
                carrying_on = !matches!(self.sign(last), Some(";" | "{" | "}" | "(" | "[" | ","))
                    && !self.is_word(last, "end");
            }
            if in_attach {
                if let Some(mut entry) = self.entry(&line.tokens, level) {
                    if let Some(comment) = &line.comment {
                        entry.comment = format!("{}{comment}", " ".repeat(line.gap));
                    }
                    entries.push((here, entry));
                }
            }
            if let Some(comment) = &line.comment {
                if !line.tokens.is_empty() {
                    text.push_str(&" ".repeat(line.gap));
                }
                text.push_str(comment);
            }
            out.push(text.trim_end().to_string());
        }
        if !open.is_empty() {
            return None;
        }
        line_up(&mut out, entries);
        // Each written line's number once the comments over several lines are counted.
        let mut starts = Vec::with_capacity(out.len() + 1);
        let mut at = 1;
        for line in &out {
            starts.push(at);
            at += 1 + line.matches('\n').count();
        }
        starts.push(at);
        for slot in map.iter_mut().filter(|slot| **slot != 0) {
            *slot = starts[*slot - 1];
        }
        for (later, here, ahead) in carried_on {
            map[later - 1] = starts[here] + ahead;
        }
        // A line that went nowhere (a blank one dropped) is said to be where the next one is.
        let mut later = starts[out.len()].saturating_sub(1).max(1);
        for slot in map.iter_mut().rev() {
            if *slot == 0 {
                *slot = later;
            } else {
                later = *slot;
            }
        }
        let mut text = out.join("\n");
        text.push('\n');
        if crlf {
            text = text.replace('\n', "\r\n");
        }
        Some(Formatted { text, lines: map })
    }

    /// Whether the `{` at token `t` opens an `attach Move: Pose { … }`.
    fn opens_attach(&self, t: usize) -> bool {
        t >= 4
            && self.is_word(t - 4, "attach")
            && matches!(self.tokens[t - 3].kind, Kind::Word(_))
            && self.sign(t - 2) == Some(":")
            && matches!(self.tokens[t - 1].kind, Kind::Word(_))
    }

    /// Tokens written with the usual spaces between them.
    fn render(&self, tokens: &[usize]) -> String {
        let mut text = String::new();
        for (i, &t) in tokens.iter().enumerate() {
            if i > 0 && self.space_between(tokens[i - 1], t, &[]) {
                text.push(' ');
            }
            text.push_str(&self.written[t]);
        }
        text
    }

    /// An attached option's values on one line, `Run.Fast: { speed: 10, clip: "run" };`, in
    /// pieces to line up with the lines around it.
    fn entry(&self, tokens: &[usize], level: usize) -> Option<Entry> {
        let mut at = 0;
        while at + 1 < tokens.len() && self.sign(tokens[at + 1]) == Some(".") {
            at += 2;
        }
        let label_ends = at + 1;
        let is_path = (0..label_ends).all(|i| {
            if i % 2 == 0 {
                matches!(self.tokens[tokens[i]].kind, Kind::Word(_))
            } else {
                self.sign(tokens[i]) == Some(".")
            }
        });
        if !is_path
            || tokens.get(label_ends).map(|&t| self.sign(t)) != Some(Some(":"))
            || tokens.get(label_ends + 1).map(|&t| self.sign(t)) != Some(Some("{"))
        {
            return None;
        }
        let mut depth = 0;
        let mut items = Vec::new();
        let mut item = Vec::new();
        let mut close = None;
        for (i, &t) in tokens.iter().enumerate().skip(label_ends + 2) {
            match self.sign(t) {
                Some("(" | "[" | "{") => depth += 1,
                Some("}") if depth == 0 => {
                    close = Some(i);
                    break;
                }
                Some(")" | "]" | "}") => depth -= 1,
                Some(",") if depth == 0 => {
                    items.push(self.render(&item));
                    item.clear();
                    continue;
                }
                _ => {}
            }
            item.push(t);
        }
        let close = close?;
        if !item.is_empty() {
            items.push(self.render(&item));
        }
        let tail = &tokens[close + 1..];
        if !(tail.is_empty() || (tail.len() == 1 && self.sign(tail[0]) == Some(";"))) {
            return None;
        }
        Some(Entry {
            level,
            label: self.render(&tokens[..label_ends]),
            items,
            tail: self.render(tail),
            comment: String::new(),
        })
    }

    /// Whether a space goes between tokens `a` and `b` on the same line.
    fn space_between(&self, a: usize, b: usize, open: &[Open]) -> bool {
        let (sa, sb) = (self.sign(a), self.sign(b));
        if self.written[b].starts_with("--") {
            // A comment written before `b` has a space before it, so it's never joined onto
            // the token before (`---` would be a comment of its own), except straight after
            // an opening bracket: `print(--[[ hp ]] 3)`.
            return !matches!(sa, Some("(" | "["));
        }
        if self.is_minus_in_front(a) {
            // `- -x` keeps its space: `--` would start a comment.
            return sb == Some("-");
        }
        if matches!(sa, Some("(" | "[" | "." | "..")) {
            return false;
        }
        if matches!(sb, Some(")" | "]" | "," | ";" | "." | ".." | ":" | "?")) {
            return false;
        }
        if self.hints.binary_search(&b).is_ok() {
            return true;
        }
        if matches!(sb, Some("(" | "[")) {
            let in_state_list = open.last().is_some_and(|o| o.state_list);
            if sb == Some("[") && in_state_list && matches!(self.tokens[a].kind, Kind::Word(_)) {
                return true;
            }
            return !self.ends_a_value(a);
        }
        true
    }

    /// Whether token `t` ends a value, so a `(` or `[` straight after calls it or reads an
    /// item of it.
    fn ends_a_value(&self, t: usize) -> bool {
        match &self.tokens[t].kind {
            Kind::Word(w) => !WORDS_BEFORE_A_VALUE.contains(&w.as_str()),
            Kind::Int(_) | Kind::Float(_) | Kind::Text(_) | Kind::Template(_) => true,
            Kind::Sign(s) => matches!(*s, ")" | "]"),
        }
    }

    /// Whether token `t` is a `-` in front of a value (`-1`, `by -2`), not one between two.
    fn is_minus_in_front(&self, t: usize) -> bool {
        if self.sign(t) != Some("-") {
            return false;
        }
        match t.checked_sub(1) {
            None => true,
            Some(b) => !self.ends_a_value(b) && self.sign(b) != Some("}"),
        }
    }
}

/// A bracket still open.
struct Open {
    sign: &'static str,
    /// The line written it's on.
    line: usize,
    /// A state's list of options (`state Mood = [Calm, Awake [Alert]]`), where an option's
    /// inner list gets a space before its `[`.
    state_list: bool,
    /// The braces of `attach Move: Pose { … }`, whose lines are lined up.
    attach: bool,
}

/// One option's values in an `attach`, in pieces: `Run.Fast`, then `speed: 10` and the like.
struct Entry {
    level: usize,
    label: String,
    items: Vec<String>,
    tail: String,
    /// The comment after it, with the spaces before it, as written.
    comment: String,
}

/// How many levels of indent the open brackets give: one for each line that left any open,
/// so `foo({` on one line indents what follows once, not twice.
fn levels(open: &[Open]) -> usize {
    let mut count = 0;
    let mut last = None;
    for o in open {
        if last != Some(o.line) {
            count += 1;
            last = Some(o.line);
        }
    }
    count
}

/// Lines up an `attach`'s options written on lines one after another, as the rulebook does:
///
/// ```text
/// Idle:     { speed: 0,   clip: "idle" };
/// Run:      { speed: 6.5, clip: "run" };
/// ```
fn line_up(out: &mut [String], entries: Vec<(usize, Entry)>) {
    let mut groups: Vec<Vec<(usize, Entry)>> = Vec::new();
    for (at, entry) in entries {
        match groups.last_mut() {
            Some(group)
                if group
                    .last()
                    .is_some_and(|(b, e)| b + 1 == at && e.level == entry.level) =>
            {
                group.push((at, entry))
            }
            _ => groups.push(vec![(at, entry)]),
        }
    }
    for group in groups {
        let label_width = group
            .iter()
            .map(|(_, e)| e.label.chars().count())
            .max()
            .unwrap_or(0);
        let columns = group.iter().map(|(_, e)| e.items.len()).max().unwrap_or(0);
        let widths: Vec<usize> = (0..columns)
            .map(|i| {
                group
                    .iter()
                    .filter(|(_, e)| e.items.len() > i + 1)
                    .map(|(_, e)| e.items[i].chars().count())
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        for (at, e) in group {
            let mut text = INDENT.repeat(e.level);
            text.push_str(&e.label);
            text.push(':');
            text.push_str(&" ".repeat(label_width - e.label.chars().count() + 1));
            if e.items.is_empty() {
                text.push_str("{ }");
            } else {
                text.push_str("{ ");
                for (i, item) in e.items.iter().enumerate() {
                    text.push_str(item);
                    if i + 1 < e.items.len() {
                        text.push(',');
                        text.push_str(&" ".repeat(widths[i] - item.chars().count() + 1));
                    }
                }
                text.push_str(" }");
            }
            text.push_str(&e.tail);
            text.push_str(&e.comment);
            out[at] = text;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::format;

    fn f(source: &str) -> String {
        format(source).expect("formats").text
    }

    #[test]
    fn spaces_follow_the_rulebook() {
        assert_eq!(
            f("int  lives:3;\nprint(lives+1 , -2);\nend"),
            "int lives: 3;\nprint(lives + 1, -2);\nend\n"
        );
        assert_eq!(
            f("loop(int i in 10..0 by -2){print(i);}\nend"),
            "loop (int i in 10..0 by -2) {\n    print(i);\n}\nend\n"
        );
    }

    #[test]
    fn blocks_on_one_line_are_opened() {
        assert_eq!(
            f("is 1>0? then{print(1);print(2);}or{print(3);}\nloop 2 {}\nend"),
            "is 1 > 0? then {\n    print(1);\n    print(2);\n} or {\n    print(3);\n}\nloop 2 { }\nend\n"
        );
        assert_eq!(
            f("Timer t: every 0.5 { print(1); };\nfs.add(() { print(2); });\nend"),
            "Timer t: every 0.5 {\n    print(1);\n};\nfs.add(() {\n    print(2);\n});\nend\n"
        );
    }

    #[test]
    fn data_values_stay_on_their_line() {
        assert_eq!(
            f("Move m: {speed: 2, clip: \"c\"};\nDog d: new Dog { name: \"Bo\" };\nend"),
            "Move m: { speed: 2, clip: \"c\" };\nDog d: new Dog { name: \"Bo\" };\nend\n"
        );
    }

    #[test]
    fn blocks_are_indented() {
        assert_eq!(
            f("is lives==0?then{\nprint(\"Game over\");\n}or{\nprint(1);\n}\nend"),
            "is lives == 0? then {\n    print(\"Game over\");\n} or {\n    print(1);\n}\nend\n"
        );
    }

    #[test]
    fn a_brace_moves_up_and_statements_split() {
        assert_eq!(
            f("method bark()\n{\nprint(1); print(2);\n}\nend"),
            "method bark() {\n    print(1);\n    print(2);\n}\nend\n"
        );
    }

    #[test]
    fn comments_stay_on_their_line() {
        assert_eq!(
            f("int a: 1;      -- one\n  -- alone\n\n\n\nend -- done\n-- after"),
            "int a: 1;      -- one\n-- alone\n\nend -- done\n-- after\n"
        );
    }

    #[test]
    fn state_lists_keep_a_space_before_inner_options() {
        assert_eq!(
            f("state Mood=[Asleep,Awake[Alert,Angry]];\nArray(int) a: [1];\nprint(a[0]);\nend"),
            "state Mood = [Asleep, Awake [Alert, Angry]];\nArray(int) a: [1];\nprint(a[0]);\nend\n"
        );
    }

    #[test]
    fn minus_twice_never_becomes_a_comment() {
        assert_eq!(
            f("int a: - -1;\nint b: a- -a;\nend"),
            "int a: - -1;\nint b: a - -a;\nend\n"
        );
    }

    #[test]
    fn files_with_mistakes_are_left_alone() {
        assert!(format("print(\"a\")\nend").is_err());
        assert!(format("print(\"a\");").is_err());
    }

    #[test]
    fn comments_over_several_lines_are_kept_and_counted() {
        let laid = format("int a:1; --[[ one\n  two ]]\n\n\nprint(--[[x]]a);\nend\n").unwrap();
        assert_eq!(
            laid.text,
            "int a: 1; --[[ one\n  two ]]\n\nprint(--[[x]] a);\nend\n"
        );
        // Line 2, the comment's second line, stays line 2; the blank line 3 is dropped.
        assert_eq!(laid.lines, vec![1, 2, 4, 4, 4, 5, 5]);
        assert_eq!(
            f("print(1); --[[ a\r\nb ]]\r\nend\r\n"),
            "print(1); --[[ a\r\nb ]]\r\nend\r\n"
        );
    }

    #[test]
    fn code_after_a_comment_over_several_lines_is_left_alone() {
        let mistakes = format("print(1); --[[ a\nb ]] print(2);\nend").unwrap_err();
        assert_eq!(mistakes.len(), 1);
        assert_eq!(mistakes[0].pos.line, 2);
        assert!(mistakes[0].message.contains("Start the code on a new line"));
    }

    #[test]
    fn windows_line_ends_are_kept() {
        assert_eq!(f("print(1);\r\nend\r\n"), "print(1);\r\nend\r\n");
    }
}
