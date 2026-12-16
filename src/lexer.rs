//! The lexer cuts a program's text into tokens, skipping spaces and comments.
//!
//! Comments are `--` to the end of the line, or `--[[` to the next `]]`, over as many lines
//! as it takes. Text is in double quotes or single quotes, which work the same.

use crate::mistake::{Mistakes, Pos};
use crate::token::{Kind, Piece, Token, SIGNS};

/// The tokens of a program, in order. Anything that can't be a token is reported and skipped.
pub fn lex(source: &str, mistakes: &mut Mistakes) -> Vec<Token> {
    lex_file(source, 0, mistakes)
}

/// The same, for file number `file` of a program made of several files: every place is in it.
pub fn lex_file(source: &str, file: usize, mistakes: &mut Mistakes) -> Vec<Token> {
    lex_with_comments(source, file, mistakes).0
}

/// A comment: where its first `-` is, and its last letter (the second `]` of a `--[[ … ]]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comment {
    pub pos: Pos,
    pub last: Pos,
    /// Whether it's a `--[[ … ]]`, rather than a `--` running to the end of its line.
    pub block: bool,
}

/// The tokens and the comments of file number `file`, each in order, for `cas format`, which
/// must keep every comment where it was.
pub fn lex_with_comments(
    source: &str,
    file: usize,
    mistakes: &mut Mistakes,
) -> (Vec<Token>, Vec<Comment>) {
    let mut lexer = Lexer {
        file,
        chars: source.chars().collect(),
        at: 0,
        line: 1,
        column: 1,
        tokens: Vec::new(),
        mistakes,
        texts_open: 0,
        comments: Vec::new(),
    };
    // A mark some Windows editors put at the very start of a file; it isn't part of the program.
    if lexer.peek(0) == Some('\u{feff}') {
        lexer.at = 1;
    }
    lexer.run();
    (lexer.tokens, lexer.comments)
}

struct Lexer<'m> {
    file: usize,
    chars: Vec<char>,
    at: usize,
    line: usize,
    column: usize,
    tokens: Vec<Token>,
    mistakes: &'m mut Mistakes,
    /// How many texts the lexer is inside, each in a value in braces in the one before.
    texts_open: usize,
    comments: Vec<Comment>,
}

impl Lexer<'_> {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn pos(&self) -> Pos {
        Pos::in_file(self.line, self.column, self.file)
    }

    /// Moves past one letter, keeping track of lines and columns.
    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.at += 1;
        if c == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(c)
    }

    fn push(&mut self, kind: Kind, pos: Pos, last: Pos) {
        self.tokens.push(Token { kind, pos, last });
    }

    fn run(&mut self) {
        // Where a run of signs Cas doesn't know started, so it's reported once, not per letter.
        let mut unknown_run = false;
        while let Some(c) = self.peek(0) {
            let pos = self.pos();
            let known = self.next_token(c, pos);
            if !known {
                if !unknown_run {
                    self.mistakes.add(pos, unknown_sign(c));
                }
                self.bump();
            }
            unknown_run = !known;
        }
    }

    /// Reads one token (or space, or comment) starting with `c`. False if `c` starts nothing.
    fn next_token(&mut self, c: char, pos: Pos) -> bool {
        if c.is_whitespace() {
            self.bump();
        } else if c == '-' && self.peek(1) == Some('-') {
            self.comment(pos);
        } else if c.is_ascii_digit() {
            self.number(pos);
        } else if c.is_ascii_alphabetic() || c == '_' {
            let mut word = String::new();
            let mut last = pos;
            while let Some(c) = self
                .peek(0)
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            {
                last = self.pos();
                word.push(c);
                self.bump();
            }
            self.push(Kind::Word(word), pos, last);
        } else if c == '"' || c == '\'' {
            self.text(pos, c);
        } else if let Some(sign) = self.sign() {
            for _ in 1..sign.chars().count() {
                self.bump();
            }
            let last = self.pos();
            self.bump();
            self.push(Kind::Sign(sign), pos, last);
        } else {
            return false;
        }
        true
    }

    /// A comment, with its `--` next: to the end of the line, or, starting `--[[`, to the next
    /// `]]`. They don't nest: the first `]]` ends it. Inside a value in text (`"{hp --[[x]]}"`)
    /// a `--[[` closed on a later line is read as `--` to the end of the line, so text never
    /// runs over several lines.
    fn comment(&mut self, pos: Pos) {
        if self.peek(2) == Some('[') && self.peek(3) == Some('[') {
            let close = (self.at + 4..self.chars.len().saturating_sub(1))
                .find(|&i| self.chars[i] == ']' && self.chars[i + 1] == ']');
            let one_line = |close: usize| !self.chars[self.at..close].contains(&'\n');
            match close {
                Some(close) if self.texts_open == 0 || one_line(close) => {
                    while self.at < close + 1 {
                        self.bump();
                    }
                    let last = self.pos();
                    self.bump();
                    self.note_comment(pos, last, true);
                    return;
                }
                None if self.texts_open == 0 => {
                    self.mistakes.add(
                        pos,
                        "This comment, opened with `--[[`, isn't closed, so everything after it \
                         was read as part of it. Add `]]` where the comment should end: \
                         `--[[ a note ]]`.",
                    );
                    // The rest of the file can't be read, so it isn't checked any further.
                    self.mistakes.too_deep = true;
                    self.mistakes.cut_short.push(self.file);
                    let mut last = pos;
                    while self.peek(0).is_some() {
                        last = self.pos();
                        self.bump();
                    }
                    self.note_comment(pos, last, true);
                    return;
                }
                _ => {}
            }
        }
        let mut last = pos;
        while self.peek(0).is_some_and(|c| c != '\n') {
            last = self.pos();
            self.bump();
        }
        self.note_comment(pos, last, false);
    }

    /// Keeps a comment's place, unless it's in a value in text, where it's part of the text.
    fn note_comment(&mut self, pos: Pos, last: Pos, block: bool) {
        if self.texts_open == 0 {
            self.comments.push(Comment { pos, last, block });
        }
    }

    fn sign(&self) -> Option<&'static str> {
        SIGNS.iter().copied().find(|sign| {
            sign.chars()
                .enumerate()
                .all(|(i, c)| self.peek(i) == Some(c))
        })
    }

    /// `3` or `1.5`. A point only belongs to the number when a digit follows it, so `1..6`
    /// and `3.round()` read as a number and then signs.
    fn number(&mut self, pos: Pos) {
        let mut written = String::new();
        let mut last = pos;
        let mut digits = |lexer: &mut Self, written: &mut String| {
            while let Some(c) = lexer.peek(0).filter(char::is_ascii_digit) {
                last = lexer.pos();
                written.push(c);
                lexer.bump();
            }
        };
        digits(self, &mut written);
        let is_float =
            self.peek(0) == Some('.') && self.peek(1).is_some_and(|c| c.is_ascii_digit());
        if is_float {
            written.push('.');
            self.bump();
            digits(self, &mut written);
        }
        if self.exponent_ahead() {
            self.exponent(written, is_float, pos);
            return;
        }
        if is_float {
            // Every run of digits, with one point between, is a number Rust can read.
            let value = written.parse::<f64>().unwrap_or(f64::INFINITY);
            self.push(Kind::Float(value), pos, last);
        } else {
            self.push(Kind::Int(written), pos, last);
        }
    }

    /// Whether `e3`, `e-3` or `E+3` follows a number, as other languages write a number's size.
    fn exponent_ahead(&self) -> bool {
        let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
        matches!(self.peek(0), Some('e' | 'E'))
            && (digit(self.peek(1))
                || (matches!(self.peek(1), Some('+' | '-')) && digit(self.peek(2))))
    }

    /// A number written with `e` (`1e3`, `2.5e-3`), with the `e` next: Cas writes numbers out
    /// in full, so it's a mistake, which shows the number in full. It's read as that number,
    /// so the rest of the line is read as meant.
    fn exponent(&mut self, mut written: String, is_float: bool, pos: Pos) {
        let mut last = self.pos();
        written.push('e');
        self.bump();
        while let Some(c) = self
            .peek(0)
            .filter(|c| c.is_ascii_digit() || *c == '+' || *c == '-')
        {
            if !c.is_ascii_digit() && !written.ends_with('e') {
                break;
            }
            last = self.pos();
            written.push(c);
            self.bump();
        }
        let value = written.parse::<f64>().unwrap_or(f64::INFINITY);
        let whole = value.fract() == 0.0 && value.abs() < 1e18;
        let full = if !value.is_finite() {
            String::new()
        } else if whole && !is_float {
            format!("`{value}`")
        } else if whole {
            format!("`{value}.0`")
        } else {
            format!("`{value}`")
        };
        let message = if full.is_empty() {
            format!(
                "Cas writes numbers out in full, without `e`, and `{written}` is far too big for \
                 any number. Use a smaller one, written out in full, like `1000000`."
            )
        } else {
            format!("Cas writes numbers out in full, without `e`: write `{written}` as {full}.")
        };
        self.mistakes.add(pos, message);
        if whole && !is_float {
            self.push(Kind::Int(format!("{value}")), pos, last);
        } else {
            self.push(Kind::Float(value), pos, last);
        }
    }

    /// Text in double quotes or single quotes (`quote`), on one line, with any values in `{ }`
    /// cut into tokens of their own. Both work the same; each takes the other kind of quote
    /// inside it as it is.
    fn text(&mut self, pos: Pos, quote: char) {
        if self.texts_open >= crate::parser::MOST_NESTED {
            // Text inside values in text, that far down: the rest of the line is passed over.
            self.mistakes.add(
                pos,
                format!(
                    "This text is nested more than {} deep: text in a value in braces, inside \
                     other text, that far down is too much to follow. Make the inner text a \
                     variable first: `string part: \"…\";`, then write `{{part}}`.",
                    crate::parser::MOST_NESTED
                ),
            );
            while self.peek(0).is_some_and(|c| c != '\n') {
                self.bump();
            }
            self.push(Kind::Text(String::new()), pos, pos);
            return;
        }
        self.texts_open += 1;
        self.text_inside(pos, quote);
        self.texts_open -= 1;
    }

    fn text_inside(&mut self, pos: Pos, quote: char) {
        self.bump();
        let mut pieces = Vec::new();
        let mut text = String::new();
        loop {
            let here = self.pos();
            match self.peek(0) {
                None | Some('\n') => {
                    // In single quotes, an apostrophe is the likeliest reason: `'it's'`.
                    let apostrophe = if quote == '\'' {
                        " An apostrophe in text in single quotes is written `\\'`, as in \
                         `'it\\'s'`, or the text can go in double quotes: `\"it's\"`."
                    } else {
                        ""
                    };
                    self.mistakes.add(
                        pos,
                        format!(
                            "This text isn't closed: it needs a `{quote}` at its end, on the same \
                             line.{apostrophe}"
                        ),
                    );
                    break;
                }
                Some(c) if c == quote => {
                    self.bump();
                    break;
                }
                Some('\\') => match self.peek(1) {
                    // A backslash at the end of a line: the text isn't closed, said above.
                    None | Some('\n') | Some('\r') => {
                        self.bump();
                    }
                    // `\n` is a new line.
                    Some('n') => {
                        self.bump();
                        self.bump();
                        text.push('\n');
                    }
                    Some(c) => {
                        if c.is_alphanumeric() {
                            self.mistakes.add(
                                here,
                                format!(
                                    "`\\{c}` isn't part of Cas. A backslash takes the sign \
                                     after it as it is, as in `\\{{` or `\\\"`, and `\\n` \
                                     starts a new line."
                                ),
                            );
                        }
                        self.bump();
                        self.bump();
                        text.push(c);
                    }
                },
                Some('{') => {
                    if !text.is_empty() {
                        pieces.push(Piece::Text(std::mem::take(&mut text)));
                    }
                    if !self.value_in_text(here, quote, &mut pieces) {
                        break;
                    }
                }
                Some('}') => {
                    self.mistakes.add(
                        here,
                        "This `}` in the text has no `{` before it. For a plain brace, write `\\}`.",
                    );
                    self.bump();
                    text.push('}');
                }
                Some(c) => {
                    self.bump();
                    text.push(c);
                }
            }
        }
        let last = Pos::in_file(self.line, self.column.saturating_sub(1).max(1), self.file);
        let has_values = pieces.iter().any(|p| matches!(p, Piece::Value(..)));
        if has_values {
            if !text.is_empty() {
                pieces.push(Piece::Text(text));
            }
            self.push(Kind::Template(pieces), pos, last);
        } else {
            let whole: String = pieces
                .into_iter()
                .map(|p| match p {
                    Piece::Text(t) => t,
                    Piece::Value(..) => String::new(),
                })
                .chain(std::iter::once(text))
                .collect();
            self.push(Kind::Text(whole), pos, last);
        }
    }

    /// Whether a `quote` comes after the one here, before the line ends.
    fn another_quote_on_the_line(&self, quote: char) -> bool {
        self.chars[self.at + 1..]
            .iter()
            .take_while(|c| **c != '\n')
            .any(|c| *c == quote)
    }

    /// A value in text, `{hp + 1}`, starting at its `{`, in text that closes with `quote`. Its
    /// tokens become a piece of their own. False when the line ended before the `}`, which
    /// ends the text too.
    fn value_in_text(&mut self, open: Pos, quote: char, pieces: &mut Vec<Piece>) -> bool {
        self.bump();
        let colon = self.pattern_colon();
        let outer = std::mem::take(&mut self.tokens);
        let mut depth = 0;
        let mut pattern = None;
        let closed = loop {
            let here = self.pos();
            if colon == Some(self.at) && depth == 0 && !asks_a_question(&self.tokens) {
                // `"{price:0.00}"`: everything after the `:` is the number's pattern, read as
                // written and checked by the parser.
                self.bump();
                let start = self.pos();
                let mut raw = String::new();
                while let Some(c) = self.peek(0).filter(|c| *c != '}') {
                    raw.push(c);
                    self.bump();
                }
                pattern = Some((raw, start));
                continue;
            }
            match self.peek(0) {
                None | Some('\n') => {
                    self.mistakes.add(
                        open,
                        format!(
                            "The `{{` in this text isn't closed: it needs a `}}`, then a \
                             `{quote}` to end the text, on the same line."
                        ),
                    );
                    break false;
                }
                Some('}') if depth == 0 => {
                    self.bump();
                    break true;
                }
                // The text's own quote with no other after it on the line ends the text, not a
                // text inside the braces: the `}` was left out.
                Some(c) if c == quote && !self.another_quote_on_the_line(quote) => {
                    self.mistakes.add(
                        open,
                        format!(
                            "The `{{` in this text isn't closed: it needs a `}}` before the \
                             text's closing `{quote}`."
                        ),
                    );
                    self.bump();
                    break false;
                }
                Some(c) => {
                    if c == '{' {
                        depth += 1;
                    } else if c == '}' {
                        depth -= 1;
                    }
                    if !self.next_token(c, here) {
                        self.mistakes.add(here, unknown_sign(c));
                        self.bump();
                    }
                }
            }
        };
        let inside = std::mem::replace(&mut self.tokens, outer);
        if closed && inside.is_empty() {
            self.mistakes.add(
                open,
                "There's nothing between `{` and `}` in this text. To write the braces \
                 themselves, use `\\{` and `\\}`.",
            );
        }
        pieces.push(Piece::Value(inside, open, pattern));
        closed
    }

    /// Where the `:` giving a number's pattern is, in the value in text starting here: the last
    /// `:` outside brackets and texts before the closing `}`. The lexer takes it as a pattern
    /// only if no question comes before it (`"{mood is? Calm: 1 | Angry: 2}"`).
    fn pattern_colon(&self) -> Option<usize> {
        let mut depth = 0usize;
        let mut colon = None;
        let mut at = self.at;
        while let Some(&c) = self.chars.get(at) {
            match c {
                '\n' => return None,
                '(' | '[' | '{' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                '}' if depth == 0 => return colon,
                '}' => depth -= 1,
                '-' if self.chars.get(at + 1) == Some(&'-') => {
                    // A `--[[ … ]]` closed on this line is passed over; any other comment ends
                    // the line, and the value with it.
                    let opens = self.chars.get(at + 2..at + 4) == Some(&['[', '['][..]);
                    let close = (at + 4..self.chars.len().saturating_sub(1))
                        .take_while(|&i| self.chars[i] != '\n')
                        .find(|&i| self.chars[i] == ']' && self.chars[i + 1] == ']');
                    match close {
                        Some(close) if opens => at = close + 1,
                        _ => return None,
                    }
                }
                quote @ ('"' | '\'') => {
                    // Text inside the value: passed over to its closing quote.
                    at += 1;
                    while let Some(&c) = self.chars.get(at) {
                        match c {
                            '\\' => at += 1,
                            c if c == quote => break,
                            '\n' => return None,
                            _ => {}
                        }
                        at += 1;
                    }
                }
                ':' if depth == 0 => {
                    let before = at.checked_sub(1).and_then(|b| self.chars.get(b));
                    colon = match before {
                        // `+:` and the like, which only go in statements.
                        Some('+' | '-' | '*' | '/') => None,
                        _ => Some(at),
                    };
                }
                _ => {}
            }
            at += 1;
        }
        None
    }
}

/// Whether the tokens hold a question outside brackets (`mood is? …`), so a `:` after them
/// belongs to it rather than giving a pattern.
fn asks_a_question(tokens: &[Token]) -> bool {
    let mut depth = 0usize;
    for t in tokens {
        match &t.kind {
            Kind::Sign("(" | "[" | "{") => depth += 1,
            Kind::Sign(")" | "]" | "}") => depth = depth.saturating_sub(1),
            Kind::Sign("?") if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

fn unknown_sign(c: char) -> String {
    match c {
        '!' => "`!` isn't part of Cas. To turn a question round, write `not`.".to_string(),
        c if !c.is_ascii() => {
            format!("`{c}` isn't part of Cas here. Letters like it can go in text and comments.")
        }
        c => format!("`{c}` isn't part of Cas. Take it out; comments start with `--`."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> (Vec<Kind>, Vec<crate::Mistake>) {
        let mut mistakes = Mistakes::default();
        let tokens = lex(source, &mut mistakes);
        (
            tokens.into_iter().map(|t| t.kind).collect(),
            mistakes.into_sorted(),
        )
    }

    #[test]
    fn numbers_with_e_are_read_in_full_with_a_mistake() {
        let (k, m) = kinds("1e3 2.5e-3 3E+2");
        assert_eq!(
            k,
            vec![
                Kind::Int("1000".into()),
                Kind::Float(0.0025),
                Kind::Int("300".into())
            ]
        );
        assert_eq!(m.len(), 1);
        assert!(m[0].message.contains("write `1e3` as `1000`"));
        // `e` not followed by a digit isn't part of the number.
        let (k, m) = kinds("2 e3x");
        assert_eq!(k, vec![Kind::Int("2".into()), Kind::Word("e3x".into())]);
        assert!(m.is_empty());
        let (k, _) = kinds("3else");
        assert_eq!(k, vec![Kind::Int("3".into()), Kind::Word("else".into())]);
    }

    #[test]
    fn numbers_words_and_signs() {
        let (k, m) = kinds("print(3, 1.5); -- a comment\nend");
        assert!(m.is_empty());
        assert_eq!(
            k,
            vec![
                Kind::Word("print".into()),
                Kind::Sign("("),
                Kind::Int("3".into()),
                Kind::Sign(","),
                Kind::Float(1.5),
                Kind::Sign(")"),
                Kind::Sign(";"),
                Kind::Word("end".into()),
            ]
        );
    }

    #[test]
    fn a_point_needs_a_digit_after_it() {
        let (k, _) = kinds("1..6 3.round");
        assert_eq!(k[0], Kind::Int("1".into()));
        assert_eq!(k[1], Kind::Sign(".."));
        assert_eq!(k[3], Kind::Int("3".into()));
        assert_eq!(k[4], Kind::Sign("."));
    }

    #[test]
    fn longest_sign_first() {
        let (k, _) = kinds("+: == =>");
        assert_eq!(
            k,
            vec![Kind::Sign("+:"), Kind::Sign("=="), Kind::Sign("=>")]
        );
    }

    #[test]
    fn backslash_takes_the_sign_as_it_is() {
        let (k, m) = kinds(r#""a \"b\" \{c\} \\""#);
        assert!(m.is_empty());
        assert_eq!(k, vec![Kind::Text(r#"a "b" {c} \"#.into())]);
    }

    #[test]
    fn backslash_n_is_a_new_line() {
        let (k, m) = kinds(r#""a\nb""#);
        assert!(m.is_empty());
        assert_eq!(k, vec![Kind::Text("a\nb".into())]);
    }

    #[test]
    fn backslash_before_another_letter_is_a_mistake() {
        let (_, m) = kinds(r#""a\tb""#);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].pos, Pos::new(1, 3));
    }

    #[test]
    fn text_must_close_on_its_line() {
        let (_, m) = kinds("\"open\nend");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].pos, Pos::new(1, 1));
    }

    #[test]
    fn whole_numbers_keep_every_digit() {
        let (k, _) = kinds("99999999999999999999999");
        assert_eq!(k, vec![Kind::Int("99999999999999999999999".into())]);
    }

    #[test]
    fn values_in_text_become_tokens() {
        let (k, m) = kinds(r#""{name} has {hp + 1} hp""#);
        assert!(m.is_empty(), "{m:?}");
        let Kind::Template(pieces) = &k[0] else {
            panic!("{k:?}")
        };
        assert_eq!(pieces.len(), 4);
        assert!(matches!(&pieces[0], Piece::Value(t, _, None) if t.len() == 1));
        assert_eq!(pieces[1], Piece::Text(" has ".into()));
        assert!(matches!(&pieces[2], Piece::Value(t, _, None) if t.len() == 3));
        assert_eq!(pieces[3], Piece::Text(" hp".into()));
    }

    #[test]
    fn a_pattern_after_a_colon() {
        let (k, m) = kinds(r#""{price:0.00} and {mood is? Calm: 1 | Angry:2}""#);
        assert!(m.is_empty(), "{m:?}");
        let Kind::Template(pieces) = &k[0] else {
            panic!("{k:?}")
        };
        assert!(
            matches!(&pieces[0], Piece::Value(t, _, Some((p, _))) if t.len() == 1 && p == "0.00")
        );
        assert!(matches!(&pieces[2], Piece::Value(_, _, None)));
        let (k, m) = kinds(r#""{f(a: 1)} {g("x:1"):+00}""#);
        assert!(m.is_empty(), "{m:?}");
        let Kind::Template(pieces) = &k[0] else {
            panic!("{k:?}")
        };
        assert!(matches!(&pieces[0], Piece::Value(_, _, None)));
        assert!(
            matches!(&pieces[2], Piece::Value(t, _, Some((p, _))) if t.len() == 4 && p == "+00")
        );
    }

    #[test]
    fn text_inside_a_value_in_text() {
        let (k, m) = kinds(r#""{"a" + "b"}!""#);
        assert!(m.is_empty(), "{m:?}");
        assert!(matches!(&k[0], Kind::Template(p) if p.len() == 2));
    }

    #[test]
    fn braces_in_text_that_dont_match() {
        assert_eq!(kinds(r#""a } b""#).1.len(), 1);
        assert_eq!(kinds(r#""a {} b""#).1.len(), 1);
        assert_eq!(kinds("\"a {b\nend").1.len(), 1);
    }

    #[test]
    fn columns_count_letters_not_bytes() {
        let mut mistakes = Mistakes::default();
        let tokens = lex("\"é\" x", &mut mistakes);
        assert_eq!(tokens[1].pos, Pos::new(1, 5));
    }

    #[test]
    fn unknown_signs_in_a_row_are_one_mistake() {
        let (_, m) = kinds("@@@\n#");
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn block_comments_run_over_lines_and_dont_nest() {
        let (k, m) = kinds("a --[[ one\ntwo ]] b --[[ x --[[ y ]] c\n---[[ d\ne -- [[ f\ng");
        assert!(m.is_empty(), "{m:?}");
        let words: Vec<Kind> = ["a", "b", "c", "e", "g"]
            .iter()
            .map(|w| Kind::Word(w.to_string()))
            .collect();
        assert_eq!(k, words);
        let mut mistakes = Mistakes::default();
        let (tokens, comments) = lex_with_comments("x --[[ a\nbc ]] y", 0, &mut mistakes);
        assert_eq!(tokens[1].pos, Pos::new(2, 7));
        assert_eq!(
            comments,
            vec![Comment {
                pos: Pos::new(1, 3),
                last: Pos::new(2, 5),
                block: true
            }]
        );
    }

    #[test]
    fn an_unclosed_block_comment_is_a_mistake_where_it_opens() {
        let mut mistakes = Mistakes::default();
        let tokens = lex("a;\nb; --[[ never\nc;\nend", &mut mistakes);
        assert_eq!(tokens.len(), 4);
        assert!(mistakes.too_deep);
        let m = mistakes.into_sorted();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].pos, Pos::new(2, 4));
        assert!(m[0].message.contains("Add `]]`"));
    }

    #[test]
    fn block_comments_in_text_are_text() {
        let (k, m) = kinds(r#""--[[ a ]]" '--[[' "{1 --[[ n ]]}""#);
        assert!(m.is_empty(), "{m:?}");
        assert_eq!(k[0], Kind::Text("--[[ a ]]".into()));
        assert_eq!(k[1], Kind::Text("--[[".into()));
        assert!(matches!(&k[2], Kind::Template(p) if p.len() == 1));
        // Closed only on a later line, it's a comment to the end of the line: the text isn't
        // closed.
        let (_, m) = kinds("\"{1 --[[ n\n]]}\"");
        assert_eq!(m[0].pos, Pos::new(1, 2));
        assert!(m[0].message.contains("isn't closed"));
    }

    #[test]
    fn single_quotes_work_as_double_quotes() {
        let (k, m) = kinds(r#"'a "b" \' c' "it's" '{x:00} {'y'}'"#);
        assert!(m.is_empty(), "{m:?}");
        assert_eq!(k[0], Kind::Text(r#"a "b" ' c"#.into()));
        assert_eq!(k[1], Kind::Text("it's".into()));
        let Kind::Template(pieces) = &k[2] else {
            panic!("{k:?}")
        };
        assert!(matches!(&pieces[0], Piece::Value(_, _, Some((p, _))) if p == "00"));
        let (_, m) = kinds("'open\nend");
        assert_eq!(m.len(), 1);
        assert!(m[0].message.contains("a `'` at its end"));
    }

    #[test]
    fn the_windows_start_mark_is_skipped() {
        let (k, m) = kinds("\u{feff}end");
        assert!(m.is_empty());
        assert_eq!(k, vec![Kind::Word("end".into())]);
    }
}
