//! The model's patterns, built as Lich's Ruby reads them: `\w`, `\d`, `\s`
//! and `\b` are ASCII there, and are here. Rust's `regex` reads them as
//! Unicode, and Unicode's `\w` alone makes a pattern most of a megabyte to
//! build and to search with; read as ASCII it is tens of kilobytes. The game
//! writes ASCII, so what a pattern finds is the same.
//!
//! [`compile`] builds a pattern so. [`compile_gated`] builds one that runs
//! only on lines a gate or a first-word bucket already chose -- the combat
//! definitions and the crit patterns, thousands of them -- with no lazy DFA
//! of its own: its cache is kept for every thread that runs it, and for so
//! many patterns, each run on few lines, those caches cost far more than
//! they save. Measured over a four-character afternoon's recordings, the
//! two together halve what each matching thread holds, about 90 MB to
//! about 45, for about a tenth more time.

use regex::{Regex, RegexBuilder};
use regex_syntax::ast::{self, AssertionKind, Ast, ClassPerl, ClassPerlKind, ClassSetItem};

/// `pattern` built with its classes and word boundaries ASCII.
///
/// # Errors
///
/// The pattern does not compile.
pub fn compile(pattern: &str) -> Result<Regex, regex::Error> {
    Regex::new(&ascii(pattern))
}

/// `pattern` built as [`compile`] builds it, with no lazy DFA: for a pattern
/// a gate or a bucket chose before it runs.
///
/// # Errors
///
/// The pattern does not compile.
pub fn compile_gated(pattern: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(&ascii(pattern)).dfa_size_limit(0).build()
}

/// `pattern` with `\w`, `\d`, `\s`, their negations and `\b` written as
/// their ASCII selves, inside a bracketed class as well as outside; the
/// rest as written. A pattern that does not parse is given back as it is,
/// for its compile to refuse.
#[must_use]
pub fn ascii(pattern: &str) -> String {
    let Ok(tree) = ast::parse::Parser::new().parse(pattern) else {
        return pattern.to_owned();
    };
    let Ok(mut edits) = ast::visit(&tree, Edits(Vec::new())) else {
        return pattern.to_owned();
    };
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.0));
    let mut out = pattern.to_owned();
    for (start, end, with) in edits {
        out.replace_range(start..end, &with);
    }
    out
}

/// A Perl class as the ASCII class it means.
fn class(perl: &ClassPerl) -> String {
    let set = match perl.kind {
        ClassPerlKind::Word => "0-9A-Za-z_",
        ClassPerlKind::Digit => "0-9",
        ClassPerlKind::Space => r"\t\n\x0B\x0C\r ",
    };
    if perl.negated {
        format!("[^{set}]")
    } else {
        format!("[{set}]")
    }
}

/// The rewrites a pattern takes: where each begins and ends in it, and what
/// it is written as.
struct Edits(Vec<(usize, usize, String)>);

impl ast::Visitor for Edits {
    type Output = Vec<(usize, usize, String)>;
    type Err = ();

    fn finish(self) -> Result<Self::Output, ()> {
        Ok(self.0)
    }

    fn visit_pre(&mut self, node: &Ast) -> Result<(), ()> {
        match node {
            Ast::ClassPerl(perl) => {
                self.0
                    .push((perl.span.start.offset, perl.span.end.offset, class(perl)));
            }
            Ast::Assertion(assertion) if assertion.kind == AssertionKind::WordBoundary => {
                self.0.push((
                    assertion.span.start.offset,
                    assertion.span.end.offset,
                    r"(?-u:\b)".to_owned(),
                ));
            }
            _ => {}
        }
        Ok(())
    }

    // Inside a bracketed class a Perl class is an item, not a node; written
    // as a class of its own there, it nests.
    fn visit_class_set_item_pre(&mut self, item: &ClassSetItem) -> Result<(), ()> {
        if let ClassSetItem::Perl(perl) = item {
            self.0
                .push((perl.span.start.offset, perl.span.end.offset, class(perl)));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each class and boundary becomes its ASCII self, outside a bracket
    /// and nested inside one; an escaped backslash, a literal `w` and the
    /// rest stay as written.
    #[test]
    fn classes_and_boundaries_are_written_as_ascii() {
        for (written, ascii_form) in [
            (r"\w+", r"[0-9A-Za-z_]+"),
            (r"\W", r"[^0-9A-Za-z_]"),
            (r"(\d+) points", r"([0-9]+) points"),
            (r"\s*\S", r"[\t\n\x0B\x0C\r ]*[^\t\n\x0B\x0C\r ]"),
            (r"\bskald\b", r"(?-u:\b)skald(?-u:\b)"),
            (r"[\w']+", r"[[0-9A-Za-z_]']+"),
            (r"[^\d.]", r"[^[0-9].]"),
            (r"\\w and w", r"\\w and w"),
            (r"\Bx\B", r"\Bx\B"),
            (r"(?<who>.+?) swings", r"(?<who>.+?) swings"),
        ] {
            assert_eq!(ascii(written), ascii_form, "{written}");
            assert!(
                compile(written).is_ok() && compile_gated(written).is_ok(),
                "{written}"
            );
        }
    }

    /// Read as ASCII, a pattern finds in game text what it found read as
    /// Unicode.
    #[test]
    fn ascii_finds_what_unicode_found_in_game_text() {
        let line = "Nisugi swings a faewood arrow at a grim gigas skald's eye!  ... 97 points";
        for written in [
            r"^(\w+) swings an? (.+?) at (.+?)'s (\w+)!",
            r"\b(\d+) points\b",
            r"\bskald\b",
            r"\s{2}\S",
        ] {
            let unicode = Regex::new(written).unwrap();
            let read_ascii = compile(written).unwrap();
            let groups = |re: &Regex| {
                re.captures(line).map(|caught| {
                    caught
                        .iter()
                        .map(|group| group.map(|group| group.range()))
                        .collect::<Vec<_>>()
                })
            };
            assert_eq!(groups(&unicode), groups(&read_ascii), "{written}");
        }
    }
}
