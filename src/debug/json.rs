//! A small JSON reader and writer, for the messages between the debugger and an editor. Cas
//! has no other need for JSON, so it carries its own rather than a library.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// A JSON value.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    /// The value of `key`, when this is an object that has it.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields.get(key),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Json::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Json::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// A whole number, 0 or more.
    pub fn count(&self) -> Option<usize> {
        match self {
            Json::Number(n) if *n >= 0.0 && n.fract() == 0.0 && *n < 1e15 => Some(*n as usize),
            _ => None,
        }
    }

    pub fn list(&self) -> Option<&[Json]> {
        match self {
            Json::List(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

/// How deep lists and objects may be inside each other, so odd input can't use up the stack.
const MOST_DEEP: usize = 64;

/// Reads one JSON value, which must be all of `text` (spaces around it aside).
pub fn parse(text: &str) -> Result<Json, String> {
    let mut reader = Reader {
        bytes: text.as_bytes(),
        at: 0,
        depth: 0,
    };
    let value = reader.value()?;
    reader.spaces();
    if reader.at != reader.bytes.len() {
        return Err(format!(
            "something follows the value, at letter {}",
            reader.at + 1
        ));
    }
    Ok(value)
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    depth: usize,
}

impl Reader<'_> {
    fn spaces(&mut self) {
        while self
            .bytes
            .get(self.at)
            .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        {
            self.at += 1;
        }
    }

    fn wrong<T>(&self, what: &str) -> Result<T, String> {
        Err(format!("{what}, at letter {}", self.at + 1))
    }

    fn take(&mut self, word: &str) -> bool {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.spaces();
        let Some(&b) = self.bytes.get(self.at) else {
            return self.wrong("the message ends before its value");
        };
        match b {
            b'{' => self.object(),
            b'[' => self.list(),
            b'"' => Ok(Json::Text(self.text()?)),
            b't' if self.take("true") => Ok(Json::Bool(true)),
            b'f' if self.take("false") => Ok(Json::Bool(false)),
            b'n' if self.take("null") => Ok(Json::Null),
            b'-' | b'0'..=b'9' => self.number(),
            _ => self.wrong("this isn't a JSON value"),
        }
    }

    fn deeper(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MOST_DEEP {
            return self.wrong("lists and objects are inside each other too deeply");
        }
        Ok(())
    }

    fn object(&mut self) -> Result<Json, String> {
        self.deeper()?;
        self.at += 1;
        let mut fields = BTreeMap::new();
        self.spaces();
        if self.take("}") {
            self.depth -= 1;
            return Ok(Json::Object(fields));
        }
        loop {
            self.spaces();
            if self.bytes.get(self.at) != Some(&b'"') {
                return self.wrong("a name in quotes was expected");
            }
            let key = self.text()?;
            self.spaces();
            if !self.take(":") {
                return self.wrong("a `:` was expected after the name");
            }
            let value = self.value()?;
            fields.insert(key, value);
            self.spaces();
            if self.take(",") {
                continue;
            }
            if self.take("}") {
                self.depth -= 1;
                return Ok(Json::Object(fields));
            }
            return self.wrong("a `,` or `}` was expected");
        }
    }

    fn list(&mut self) -> Result<Json, String> {
        self.deeper()?;
        self.at += 1;
        let mut items = Vec::new();
        self.spaces();
        if self.take("]") {
            self.depth -= 1;
            return Ok(Json::List(items));
        }
        loop {
            items.push(self.value()?);
            self.spaces();
            if self.take(",") {
                continue;
            }
            if self.take("]") {
                self.depth -= 1;
                return Ok(Json::List(items));
            }
            return self.wrong("a `,` or `]` was expected");
        }
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.at;
        while self
            .bytes
            .get(self.at)
            .is_some_and(|b| matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'))
        {
            self.at += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.at]).unwrap_or_default();
        match text.parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(Json::Number(n)),
            _ => {
                self.at = start;
                self.wrong("this number can't be read")
            }
        }
    }

    fn text(&mut self) -> Result<String, String> {
        self.at += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let Some(&b) = self.bytes.get(self.at) else {
                return self.wrong("the text has no closing quote");
            };
            self.at += 1;
            match b {
                b'"' => break,
                b'\\' => {
                    let Some(&e) = self.bytes.get(self.at) else {
                        return self.wrong("the text has no closing quote");
                    };
                    self.at += 1;
                    match e {
                        b'"' | b'\\' | b'/' => out.push(e),
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let mut code = self.hex4()?;
                            if (0xD800..0xDC00).contains(&code) && self.take("\\u") {
                                let low = self.hex4()?;
                                code = 0x10000
                                    + ((code - 0xD800) << 10)
                                    + (low.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            let c = char::from_u32(code).unwrap_or('\u{FFFD}');
                            let mut buf = [0; 4];
                            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return self.wrong("this `\\` can't be read"),
                    }
                }
                _ => out.push(b),
            }
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let digits = self.bytes.get(self.at..self.at + 4).unwrap_or_default();
        let text = std::str::from_utf8(digits).unwrap_or_default();
        match u32::from_str_radix(text, 16) {
            Ok(code) if text.len() == 4 => {
                self.at += 4;
                Ok(code)
            }
            _ => self.wrong("a `\\u` needs four hex digits"),
        }
    }
}

/// Text as a JSON string, in quotes.
pub fn text(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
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

/// An object written a field at a time: `Object::new().text("event", "paused").done()`.
#[derive(Default)]
pub struct Object(String);

impl Object {
    pub fn new() -> Object {
        Object(String::from("{"))
    }

    /// A field whose value is already JSON.
    pub fn raw(mut self, key: &str, json: &str) -> Object {
        if self.0.len() > 1 {
            self.0.push_str(", ");
        }
        self.0.push_str(&text(key));
        self.0.push_str(": ");
        self.0.push_str(json);
        self
    }

    pub fn text(self, key: &str, value: &str) -> Object {
        let json = text(value);
        self.raw(key, &json)
    }

    pub fn number(self, key: &str, value: impl std::fmt::Display) -> Object {
        self.raw(key, &value.to_string())
    }

    pub fn boolean(self, key: &str, value: bool) -> Object {
        self.raw(key, if value { "true" } else { "false" })
    }

    pub fn maybe_text(self, key: &str, value: Option<&str>) -> Object {
        match value {
            Some(value) => self.text(key, value),
            None => self.raw(key, "null"),
        }
    }

    pub fn done(mut self) -> String {
        self.0.push('}');
        self.0
    }
}

/// A list of values already written as JSON.
pub fn list(items: &[String]) -> String {
    format!("[{}]", items.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_editors_send() {
        let json = parse(r#" {"command": "setBreakpoints", "file": "a\"b.cas", "lines": [3, 12], "x": null, "y": true} "#)
            .unwrap();
        assert_eq!(
            json.get("command").and_then(Json::text),
            Some("setBreakpoints")
        );
        assert_eq!(json.get("file").and_then(Json::text), Some("a\"b.cas"));
        let lines: Vec<usize> = json
            .get("lines")
            .unwrap()
            .list()
            .unwrap()
            .iter()
            .filter_map(Json::count)
            .collect();
        assert_eq!(lines, vec![3, 12]);
        assert_eq!(json.get("x"), Some(&Json::Null));
        assert_eq!(json.get("y").and_then(Json::as_bool), Some(true));
        assert_eq!(parse(r#""æ😀""#).unwrap(), Json::Text("æ😀".into()));
    }

    #[test]
    fn says_what_is_wrong() {
        assert!(parse("{").is_err());
        assert!(parse("[1,]").is_err());
        assert!(parse("{\"a\" 1}").is_err());
        assert!(parse("1 2").is_err());
        assert!(parse(&"[".repeat(1000)).is_err());
        assert!(parse("\"abc").is_err());
        assert!(parse("1e999").is_err());
    }

    #[test]
    fn writes_text_safely() {
        assert_eq!(text("a\"b\\c\nd\u{1}é"), r#""a\"b\\c\nd\u0001é""#);
        let o = Object::new()
            .text("event", "x")
            .number("line", 3)
            .boolean("b", false)
            .done();
        assert_eq!(o, r#"{"event": "x", "line": 3, "b": false}"#);
        assert_eq!(
            parse(&o).unwrap().get("line").and_then(Json::count),
            Some(3)
        );
    }
}
