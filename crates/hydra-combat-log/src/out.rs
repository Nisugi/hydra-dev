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
    let indented = words.starts_with(' ');
    if !indented
        && let Some(inner) = trimmed.strip_prefix('\u{1}')
        && let Some((text, rest)) = inner.split_once('\u{2}')
        && let Some((command, tail)) = rest.split_once('\u{3}')
        && tail.is_empty()
        && !hydra_report::has_link(rest.split_once('\u{3}').map_or("", |r| r.1))
    {
        return Cell::Link(text.to_owned(), command.to_owned());
    }
    // Words with a link among them, or an indented link: drawn with its
    // links live and its indent kept.
    if hydra_report::has_link(trimmed) {
        return Cell::Linked(words.trim_end().to_owned());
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
    if let Some((_, places)) = plain.split_once('.')
        && places.chars().all(|c| c.is_ascii_digit())
        && let Ok(x) = plain.parse::<f64>()
    {
        return Cell::Float(x, u8::try_from(places.len()).unwrap_or(1));
    }
    // Words keep their indent: a flare under its swing.
    Cell::Text(if indented {
        words.trim_end().to_owned()
    } else {
        trimmed.to_owned()
    })
}

/// A line of `Key: value` pairs set apart by three spaces or more, as
/// the text reports say their facts: the pairs, or nothing when any
/// piece is not one.
fn facts_of(line: &str) -> Option<Vec<(String, String)>> {
    let pieces: Vec<&str> = line
        .split("   ")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if pieces.is_empty() {
        return None;
    }
    pieces
        .iter()
        .map(|piece| {
            let (name, value) = piece.split_once(": ")?;
            let name = name.trim();
            let first = name.chars().next()?;
            (first.is_ascii_uppercase()
                && name.len() < 32
                && name
                    .chars()
                    .all(|c| c.is_alphanumeric() || " /'-()".contains(c))
                && !value.trim().is_empty())
            .then(|| (name.to_owned(), value.trim().to_owned()))
        })
        .collect()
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
        let name = name.into();
        if let Some(Block::Facts(facts)) = self.report.blocks.last_mut() {
            facts.push((name, value));
        } else {
            self.report.blocks.push(Block::Facts(vec![(name, value)]));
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

    /// A report said as lines, its grids read back as tables: a run of a
    /// rule, a header, a rule, rows and a rule (`grid`) is a table, the
    /// line before it ending in a colon its heading, and `=== TITLE ===`
    /// a heading; every other line is text.
    #[must_use]
    pub fn from_text(lines: &[String]) -> Report {
        let mut out = Self::new();
        let mut i = 0;
        while i < lines.len() {
            let line = &lines[i];
            if let Some(end) = grid_end(lines, i) {
                // The grid's heading was the last text line, when it
                // ended in a colon.
                if let Some(Block::Text(text)) = out.report.blocks.last_mut()
                    && text
                        .last()
                        .is_some_and(|t| t.trim_end().ends_with(':') && !hydra_report::has_link(t))
                    && let Some(title) = text.pop()
                {
                    if text.is_empty() {
                        out.report.blocks.pop();
                    }
                    out.title(title.trim().trim_end_matches(':'));
                }
                let cells = |row: &str| -> Vec<String> {
                    let inner = row.trim().trim_start_matches('|').trim_end_matches('|');
                    // A cell is padded one space each side: what is left
                    // at its start is its indent.
                    inner
                        .split('|')
                        .map(|c| c.strip_prefix(' ').unwrap_or(c).trim_end().to_owned())
                        .collect()
                };
                let header = cells(&lines[i + 1]);
                let rows: Vec<Vec<String>> = lines[i + 3..end].iter().map(|r| cells(r)).collect();
                let cols: Vec<&str> = header.iter().map(String::as_str).collect();
                out.table(&cols, &rows);
                i = end + 1;
                continue;
            }
            let trimmed = line.trim();
            if let Some(title) = trimmed
                .strip_prefix("=== ")
                .and_then(|t| t.strip_suffix(" ==="))
            {
                out.title(title);
            } else if trimmed.is_empty() {
                // A blank line only sets blocks apart.
            } else if trimmed.chars().all(|c| c == '-') && trimmed.len() >= 10 {
                // A rule, drawn by the window's own spacing.
            } else if let Some(title) = trimmed.strip_suffix(':')
                && !hydra_report::has_link(title)
                && !title.contains(": ")
                && title.len() < 48
            {
                // A line that only names what follows.
                out.title(title);
            } else if let Some(facts) = facts_of(line).filter(|_| !hydra_report::has_link(line)) {
                for (name, value) in facts {
                    out.fact(name, value);
                }
            } else {
                out.line(line.clone());
            }
            i += 1;
        }
        out.into_report()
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

/// Whether a grid starts at `lines[at]`: the index of its closing rule
/// when it does.
fn grid_end(lines: &[String], at: usize) -> Option<usize> {
    let rule = |l: &String| {
        let t = l.trim();
        t.starts_with('+') && t.ends_with('+') && t.chars().all(|c| c == '+' || c == '-')
    };
    let row = |l: &String| l.trim().starts_with('|') && l.trim().ends_with('|');
    if !rule(&lines[at])
        || !lines.get(at + 1).is_some_and(row)
        || !lines.get(at + 2).is_some_and(rule)
    {
        return None;
    }
    let mut end = at + 3;
    while lines.get(end).is_some_and(row) {
        end += 1;
    }
    lines.get(end).filter(|l| rule(l)).map(|_| end)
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
        assert_eq!(cell("115.4"), Cell::Float(115.4, 1));
        let mixed = format!(
            "bloom -> {}",
            crate::report::link("warg #9", "cstats creature 9")
        );
        assert_eq!(cell(&mixed), Cell::Linked(mixed.clone()));
        let indented = format!("    {}", crate::report::link("fire", "cstats attack #1"));
        assert_eq!(cell(&indented), Cell::Linked(indented.clone()));
        assert_eq!(
            cell("    natures_decay"),
            Cell::Text("    natures_decay".to_owned())
        );
        assert_eq!(
            facts_of("  Kills: 3    Assists: 1    Damage Dealt: 2,100"),
            Some(vec![
                ("Kills".to_owned(), "3".to_owned()),
                ("Assists".to_owned(), "1".to_owned()),
                ("Damage Dealt".to_owned(), "2,100".to_owned()),
            ])
        );
        assert_eq!(facts_of("QUICK ACTIONS:"), None);
        assert_eq!(facts_of("  [1] #7 - kobold"), None);
        assert_eq!(cell("5/10 (50.0%)"), Cell::Text("5/10 (50.0%)".to_owned()));
        assert_eq!(
            cell(&crate::report::link("#7", "cstats 7")),
            Cell::Link("#7".to_owned(), "cstats 7".to_owned())
        );
    }

    #[test]
    fn a_text_report_s_grids_come_back_as_tables_under_their_headings() {
        let mut lines = vec![
            "=== SESSION REPORT #3 ===".to_owned(),
            "Character: Nisugi".to_owned(),
            String::new(),
            "CREATURES (2):".to_owned(),
        ];
        lines.extend(crate::report::grid(
            &["Kind", "Kills"],
            &[vec!["kobold".into(), "2".into()]],
        ));
        lines.push("-".repeat(60));
        lines.push("QUICK ACTIONS:".to_owned());
        let report = Out::from_text(&lines);
        assert!(matches!(&report.blocks[0], Block::Heading(h) if h == "SESSION REPORT #3"));
        assert!(
            matches!(&report.blocks[1], Block::Facts(f) if f[0].0 == "Character" && f[0].1 == Cell::Text("Nisugi".to_owned()))
        );
        assert!(matches!(&report.blocks[2], Block::Heading(h) if h == "CREATURES (2)"));
        let Block::Table(table) = &report.blocks[3] else {
            panic!("a table, got {:?}", report.blocks[3]);
        };
        assert_eq!(table.columns[1].name, "Kills");
        assert_eq!(table.rows[0][1], Cell::Number(2));
        assert!(matches!(&report.blocks[4], Block::Heading(h) if h == "QUICK ACTIONS"));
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
