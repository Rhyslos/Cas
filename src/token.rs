//! Tokens: the pieces the lexer cuts a program into.

use crate::mistake::Pos;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A name or one of Cas's words: `print`, `end`, `lives`.
    Word(String),
    /// A whole number, as its digits were written (`bigInt`s can be longer than any Rust number).
    Int(String),
    /// A number with a point.
    Float(f64),
    /// Text in double quotes with no values in it, its backslashes already worked out.
    Text(String),
    /// Text with values in `{ }`: plain pieces and the tokens of each value, in order.
    Template(Vec<Piece>),
    /// A sign: `;`, `(`, `+:` and the like.
    Sign(&'static str),
}

/// A piece of text with values in it.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Text(String),
    /// The tokens between `{` and `}`, where the `{` is, and a number's pattern after a `:`
    /// (`"{price:0.00}"`), as written, with where it starts.
    Value(Vec<Token>, Pos, Option<(String, Pos)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: Kind,
    /// Where the token starts.
    pub pos: Pos,
    /// Where its last letter is, so a mistake can point just after it.
    pub last: Pos,
}

impl Token {
    pub fn is_sign(&self, sign: &str) -> bool {
        matches!(&self.kind, Kind::Sign(s) if *s == sign)
    }

    pub fn is_word(&self, word: &str) -> bool {
        matches!(&self.kind, Kind::Word(w) if w == word)
    }

    /// The token as it might be named in a mistake: `print`, `;`, `"…"`.
    pub fn shown(&self) -> String {
        match &self.kind {
            Kind::Word(w) => w.clone(),
            Kind::Int(digits) => digits.clone(),
            Kind::Float(f) => format!("{f}"),
            Kind::Text(_) | Kind::Template(_) => "\"…\"".to_string(),
            Kind::Sign(s) => s.to_string(),
        }
    }
}

/// Every sign in Cas, longest first so `+:` is found before `+`.
pub const SIGNS: &[&str] = &[
    "==", "!=", "<=", ">=", "&&", "||", "??", "=>", "+:", "-:", "*:", "/:", "..", "(", ")", "[",
    "]", "{", "}", ",", ";", ".", ":", "+", "-", "*", "/", "%", "<", ">", "=", "?", "|",
];
