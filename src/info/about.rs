//! The comments right above what a program defines, as an editor shows them with a name: in
//! the game's own code, and in the library of a program that runs it.

use std::collections::HashMap;

use super::Definition;
use crate::lexer::Comment;
use crate::token::Token;

/// Gives each definition what the comment right above its line says. When a line defines
/// several names (a method and its values), it's about the first.
pub(super) fn give(
    defs: &mut [Definition],
    texts: &[String],
    tokens: &[Vec<Token>],
    comments: &[Vec<Comment>],
) {
    let above: Vec<HashMap<usize, String>> = texts
        .iter()
        .zip(tokens)
        .zip(comments)
        .map(|((text, tokens), comments)| above_lines(text, tokens, comments))
        .collect();
    let mut first: HashMap<(usize, usize), usize> = HashMap::new();
    for d in defs.iter() {
        let at = first.entry((d.at.file, d.at.line)).or_insert(d.at.column);
        *at = (*at).min(d.at.column);
    }
    for d in defs.iter_mut() {
        if first[&(d.at.file, d.at.line)] == d.at.column {
            d.about = above
                .get(d.at.file)
                .and_then(|a| a.get(&d.at.line))
                .cloned();
        }
    }
}

/// What the comments ending on the line before each line say, by that line's number.
fn above_lines(text: &str, tokens: &[Token], comments: &[Comment]) -> HashMap<usize, String> {
    let lines: Vec<&str> = text.lines().collect();
    let code: std::collections::HashSet<usize> = tokens.iter().map(|t| t.pos.line).collect();
    let mut found: HashMap<usize, String> = HashMap::new();
    for c in comments {
        // One after code on its line is about that code.
        if code.contains(&c.pos.line) {
            continue;
        }
        let said = (c.pos.line..=c.last.line)
            .filter_map(|n| lines.get(n - 1))
            .map(|line| {
                line.trim()
                    .trim_start_matches("--[[")
                    .trim_end_matches("]]")
                    .trim_matches(|c: char| c == '-' || c == '=' || c.is_whitespace())
            })
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        // Lines of comment one under another are one comment.
        let before = found.remove(&c.pos.line);
        let whole: Vec<String> = before
            .into_iter()
            .chain((!said.is_empty()).then_some(said))
            .collect();
        if !whole.is_empty() {
            found.insert(c.last.line + 1, whole.join("\n"));
        }
    }
    found
}
