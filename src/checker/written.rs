//! A statement as the programmer wrote it, so a mistake can offer a fix built from their own
//! code: `Array(int) sorted: scores.sortBy(int a, int b => a > b);`, never a shortened
//! `scores.sortBy()` that would be a mistake of its own.

use super::Checker;
use crate::mistake::{Mistakes, Pos};

impl Checker<'_> {
    /// The text of the statement starting at `pos`, up to (not including) its `;`, when it's
    /// all on one line. `None` when it runs over several lines, or the file's text isn't known.
    pub(super) fn written(&self, pos: Pos) -> Option<String> {
        let source = self.sources.get(pos.file)?;
        let line = source.lines().nth(pos.line.checked_sub(1)?)?;
        let rest: String = line.chars().skip(pos.column.checked_sub(1)?).collect();
        // Lexing the rest of the line finds its `;` the way Cas does: not one inside text,
        // a comment, or a block's braces.
        let tokens = crate::lexer::lex(&rest, &mut Mistakes::default());
        let mut depth = 0i32;
        for token in &tokens {
            if token.is_sign("(") || token.is_sign("[") || token.is_sign("{") {
                depth += 1;
            } else if token.is_sign(")") || token.is_sign("]") || token.is_sign("}") {
                depth -= 1;
            } else if token.is_sign(";") && depth == 0 {
                let text: String = rest.chars().take(token.pos.column - 1).collect();
                return Some(text.trim_end().to_string());
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    fn statement_text(source: &str, line: usize, column: usize) -> Option<String> {
        let mut mistakes = crate::mistake::Mistakes::default();
        let checker = super::super::Checker::for_tests(&mut mistakes, source);
        checker.written(crate::mistake::Pos::new(line, column))
    }

    #[test]
    fn finds_the_whole_call_up_to_its_semicolon() {
        let text = statement_text(
            "x;\n    scores.sortBy(int a, int b => a > b);   -- sorted\nend\n",
            2,
            5,
        );
        assert_eq!(
            text.as_deref(),
            Some("scores.sortBy(int a, int b => a > b)")
        );
    }

    #[test]
    fn a_semicolon_in_text_or_a_block_is_not_the_end() {
        let text = statement_text("words.find(string w => w == \";\");\n", 1, 1);
        assert_eq!(text.as_deref(), Some("words.find(string w => w == \";\")"));
        let text = statement_text("go((int n) { return n; });\n", 1, 1);
        assert_eq!(text.as_deref(), Some("go((int n) { return n; })"));
    }

    #[test]
    fn a_statement_over_several_lines_gives_none() {
        assert_eq!(
            statement_text("scores.sortBy(int a,\n int b => a > b);\n", 1, 1),
            None
        );
        assert_eq!(statement_text("x;\n", 5, 1), None);
        assert_eq!(statement_text("x;\n", 1, 40), None);
    }

    #[test]
    fn letters_beyond_plain_ones_are_counted_as_letters() {
        let text = statement_text("é; names.sort();\n", 1, 4);
        assert_eq!(text.as_deref(), Some("names.sort()"));
    }
}
