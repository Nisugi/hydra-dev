//! A report's blocks collected as a report function says them: a title,
//! a fact, a table, a line. Cells are read off the words a table was
//! given, so a number sits right and sorts as one, and a link stays a
//! link; a front end draws the blocks, and the text rendering is what the
//! command line says.

use hydra_report::{Align, Block, Cell, Column, Report, Table};

use crate::report::visible;

/// The blocks of a report, gathered in order.
#[derive(Debug, Default)]
pub struct Out {
    report: Report,
}

/// A cell read off its words: a link stays one, a number is one, a
/// share is one, a dash or nothing is empty, the rest are words.
#[must_use]
pub fn cell(words: &str) -> Cell {
    let trimmed = words.trim();
    if trimmed.is_empty() || trimmed == "-" {
        return Cell::Empty;
    }
    if let Some(inner) = trimmed.strip_prefix('\u{1}')
        && let Some((text, rest)) = inner.split_once('\u{2}')
        && let Some((command, tail)) = rest.split_once('\u{3}')
        && tail.is_empty()
    {
        return Cell::Link(text.to_owned(), command.to_owned());
    }
    let plain: String = trimmed.chars().filter(|c| *c != ',').collect();
    if let Ok(n) = plain.parse::<i64>() {
        return Cell::Number(n);
    }
    if let Some(share) = plain.strip_suffix('%')
        && let Ok(x) = share.parse::<f64>()
    {
        return Cell::Percent(x);
    }
    Cell::Text(trimmed.to_owned())
}

impl Out {
    /// Nothing said yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A report of these lines alone.
    #[must_use]
    pub fn of_lines(lines: Vec<String>) -> Self {
        let mut out = Self::new();
        out.lines(lines);
        out
    }

    /// The blocks said.
    #[must_use]
    pub fn into_report(self) -> Report {
        self.report
    }

    /// A heading.
    pub fn title(&mut self, text: impl Into<String>) -> &mut Self {
        self.report.blocks.push(Block::Heading(text.into()));
        self
    }

    /// A fact, joining the facts before it when the last block is theirs.
    pub fn fact(&mut self, name: impl Into<String>, value: impl Into<String>) -> &mut Self {
        let value = cell(&value.into());
        let value = match value {
            Cell::Empty => Cell::Text("-".to_owned()),
            other => other,
        };
        if let Some(Block::Facts(facts)) = self.report.blocks.last_mut() {
            facts.push((name.into(), value));
        } else {
            self.report
                .blocks
                .push(Block::Facts(vec![(name.into(), value)]));
        }
        self
    }

    /// A note.
    pub fn note(&mut self, text: impl Into<String>) -> &mut Self {
        self.report.blocks.push(Block::Note(text.into()));
        self
    }

    /// A line of text, its links in their markup, joining the lines
    /// before it when the last block is text.
    pub fn line(&mut self, text: impl Into<String>) -> &mut Self {
        let text = text.into();
        if let Some(Block::Text(lines)) = self.report.blocks.last_mut() {
            lines.push(text);
        } else {
            self.report.blocks.push(Block::Text(vec![text]));
        }
        self
    }

    /// Lines of text.
    pub fn lines(&mut self, lines: Vec<String>) -> &mut Self {
        for line in lines {
            self.line(line);
        }
        self
    }

    /// A table: its columns named, its rows as words, each cell read
    /// off them. A column of numbers sits right.
    pub fn table(&mut self, cols: &[&str], rows: &[Vec<String>]) -> &mut Self {
        let cells: Vec<Vec<Cell>> = rows
            .iter()
            .map(|row| row.iter().map(|w| cell(w)).collect())
            .collect();
        let columns = cols
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let numeric = cells
                    .iter()
                    .filter_map(|r| r.get(i))
                    .filter(|c| !matches!(c, Cell::Empty))
                    .all(|c| matches!(c, Cell::Number(_) | Cell::Percent(_)));
                let any = cells
                    .iter()
                    .any(|r| r.get(i).is_some_and(|c| !matches!(c, Cell::Empty)));
                Column {
                    name: (*name).to_owned(),
                    align: if numeric && any {
                        Align::Right
                    } else {
                        Align::Left
                    },
                }
            })
            .collect();
        self.report.blocks.push(Block::Table(Table {
            columns,
            rows: cells,
            footer: None,
            sortable: rows.len() > 1,
        }));
        self
    }

    /// A chart.
    pub fn chart(&mut self, chart: hydra_report::Chart) -> &mut Self {
        self.report.blocks.push(Block::Chart(chart));
        self
    }

    /// A titled table.
    pub fn section(&mut self, title: &str, cols: &[&str], rows: &[Vec<String>]) -> &mut Self {
        self.title(title.trim().trim_end_matches(':'));
        self.table(cols, rows)
    }

    /// How many characters the last line shows, for a layout that counts.
    #[must_use]
    pub fn last_width(&self) -> usize {
        match self.report.blocks.last() {
            Some(Block::Text(lines)) => lines.last().map_or(0, |l| visible(l)),
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_read_off_their_words() {
        assert_eq!(cell("1,234"), Cell::Number(1234));
        assert_eq!(cell("-"), Cell::Empty);
        assert_eq!(cell(""), Cell::Empty);
        assert_eq!(cell("12.5%"), Cell::Percent(12.5));
        assert_eq!(cell("5/10 (50.0%)"), Cell::Text("5/10 (50.0%)".to_owned()));
        assert_eq!(
            cell(&crate::report::link("#7", "cstats 7")),
            Cell::Link("#7".to_owned(), "cstats 7".to_owned())
        );
    }

    #[test]
    fn facts_and_lines_join_their_kind_and_a_table_aligns_its_numbers() {
        let mut out = Out::new();
        out.title("Fire");
        out.fact("Procs", "12").fact("Sessions", "3");
        out.line("a").line("b");
        out.section(
            "By rank:",
            &["Rank", "N"],
            &[vec!["rank 3".into(), "12".into()]],
        );
        let report = out.into_report();
        assert_eq!(report.blocks.len(), 5);
        assert!(matches!(&report.blocks[1], Block::Facts(f) if f.len() == 2));
        assert!(matches!(&report.blocks[2], Block::Text(l) if l.len() == 2));
        assert!(matches!(&report.blocks[3], Block::Heading(h) if h == "By rank"));
        let Block::Table(table) = &report.blocks[4] else {
            panic!("a table");
        };
        assert_eq!(table.columns[0].align, Align::Left);
        assert_eq!(table.columns[1].align, Align::Right);
        assert!(!table.sortable);
    }
}
