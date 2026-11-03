//! A report as blocks. A report crate says what it shows: a heading, a
//! card of facts, a table with typed columns, a chart of bars or lines, a
//! note, or plain lines. A front end draws each block its own way: the
//! Reports window as real tables and painted charts, a terminal or an
//! export as the text [`Report::text`] renders. A link is a command, as a
//! cell or inside a line, and a front end runs it when clicked.
//!
//! Text lines carry a link as `\u{1}text\u{2}command\u{3}`, the markup the
//! combat reports write; [`Report::text`] keeps it, so whatever reads the
//! text rendering finds the links where they were.

use std::fmt::Write as _;

/// A report: its blocks, in order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    /// The blocks, top to bottom.
    pub blocks: Vec<Block>,
}

/// One block of a report.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// A heading over what follows.
    Heading(String),
    /// Facts, a name and its value each, drawn as a card.
    Facts(Vec<(String, Cell)>),
    /// A table.
    Table(Table),
    /// A chart.
    Chart(Chart),
    /// A note under a block, in smaller or weaker text.
    Note(String),
    /// Lines as a text report says them, links in their markup.
    Text(Vec<String>),
}

/// A cell of a table or a fact's value.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// Nothing.
    Empty,
    /// Words.
    Text(String),
    /// A whole number, grouped by thousands when drawn.
    Number(i64),
    /// A number with a point.
    Float(f64, u8),
    /// A length of time in seconds: `2h 05m`, `41m`, `30s`.
    Duration(i64),
    /// A share, 0 to 100.
    Percent(f64),
    /// A link: its text and the command it runs.
    Link(String, String),
    /// Words with links among them, each in its markup, and any leading
    /// spaces kept as an indent: drawn with the links live.
    Linked(String),
    /// A moment, as the report formats it, kept as words with its seconds
    /// for sorting.
    Time(String, i64),
    /// A bar inside the cell, `value` against `max`, with its words.
    Bar(f64, f64, String),
}

/// How a column's cells sit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// Words.
    Left,
    /// Numbers.
    Right,
}

/// A table's column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// Its name, in the header.
    pub name: String,
    /// How its cells sit; numbers to the right.
    pub align: Align,
}

/// A table: columns, rows, and a footer row when one sums the rest.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    /// The columns.
    pub columns: Vec<Column>,
    /// The rows, a cell a column.
    pub rows: Vec<Vec<Cell>>,
    /// A row under a rule: the total.
    pub footer: Option<Vec<Cell>>,
    /// Whether a click on a column header sorts by it.
    pub sortable: bool,
}

/// A colour's meaning, for a front end to pick the theme's colour for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hue {
    /// The main series.
    Primary,
    /// A second series beside the main.
    Secondary,
    /// A third.
    Tertiary,
    /// Good: a clear mind, a gain.
    Good,
    /// Middling: a mind filling.
    Warn,
    /// Bad: a mind full, a loss, time wasted.
    Bad,
    /// Weak: what was not there.
    Muted,
    /// A step on a scale from cool to hot, 0 to 7: a mind clear to full.
    Scale(u8),
}

/// A chart's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartKind {
    /// Vertical bars, a group per category when there are several series.
    Bars,
    /// Horizontal bars, a row per category.
    Rows,
    /// One horizontal bar split by series, each a share of the whole.
    Stacked,
    /// Lines over the categories.
    Lines,
}

/// One series of a chart: a value per category.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    /// Its name, in the legend.
    pub name: String,
    /// A value per category.
    pub values: Vec<f64>,
    /// Its colour.
    pub hue: Hue,
    /// A colour per value, when they differ: a bar coloured by its state.
    pub hues: Option<Vec<Hue>>,
}

/// A chart.
#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    /// Its kind.
    pub kind: ChartKind,
    /// A title over it.
    pub title: String,
    /// The unit the values are in: `exp`, `ascension`, `%`.
    pub unit: String,
    /// The categories along the axis, one per value.
    pub categories: Vec<String>,
    /// The series.
    pub series: Vec<Series>,
    /// A note per category, shown beside its bar or on hover.
    pub notes: Vec<String>,
}

impl Report {
    /// A report of lines, as a text report says them.
    #[must_use]
    pub fn from_lines(lines: Vec<String>) -> Self {
        Self {
            blocks: vec![Block::Text(lines)],
        }
    }

    /// Add a block.
    pub fn push(&mut self, block: Block) -> &mut Self {
        self.blocks.push(block);
        self
    }

    /// A heading.
    pub fn heading(&mut self, text: impl Into<String>) -> &mut Self {
        self.push(Block::Heading(text.into()))
    }

    /// A note.
    pub fn note(&mut self, text: impl Into<String>) -> &mut Self {
        self.push(Block::Note(text.into()))
    }

    /// The report as lines of text, links in their markup.
    #[must_use]
    pub fn text(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for (i, block) in self.blocks.iter().enumerate() {
            // A blank line sets a heading, a table or a chart apart from
            // what came before, unless that was its heading.
            let after_heading = i > 0 && matches!(self.blocks[i - 1], Block::Heading(_));
            if i > 0
                && !after_heading
                && matches!(block, Block::Heading(_) | Block::Table(_) | Block::Chart(_))
            {
                lines.push(String::new());
            }
            match block {
                Block::Heading(text) => lines.push(format!("{text}:")),
                Block::Facts(facts) => {
                    let wide = facts
                        .iter()
                        .map(|(n, _)| n.chars().count())
                        .max()
                        .unwrap_or(0);
                    for (name, value) in facts {
                        lines.push(format!("  {name:<wide$}  {}", value.words()));
                    }
                }
                Block::Table(table) => lines.extend(table.text()),
                Block::Chart(chart) => lines.extend(chart.text()),
                Block::Note(text) => lines.push(text.clone()),
                Block::Text(text) => lines.extend(text.iter().cloned()),
            }
        }
        lines
    }
}

/// Whether `text` holds a link's markup.
#[must_use]
pub fn has_link(text: &str) -> bool {
    text.contains(['\u{1}', '\u{2}', '\u{3}'])
}

/// `text` as it is seen: each link's words, its command and its markers
/// left out.
#[must_use]
pub fn seen(text: &str) -> String {
    let mut out = String::new();
    let mut hidden = false;
    for c in text.chars() {
        match c {
            '\u{1}' | '\u{3}' => hidden = false,
            '\u{2}' => hidden = true,
            _ if !hidden => out.push(c),
            _ => {}
        }
    }
    out
}

/// `1,234,567`.
#[must_use]
pub fn grouped(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// `2h 05m`, or `41m`, or `30s`.
#[must_use]
pub fn duration(seconds: i64) -> String {
    if seconds >= 3600 {
        format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60)
    } else if seconds >= 60 {
        format!("{}m", seconds / 60)
    } else {
        format!("{seconds}s")
    }
}

impl Cell {
    /// The cell as words, a link in its markup.
    #[must_use]
    pub fn words(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Text(text) | Self::Linked(text) | Self::Time(text, _) | Self::Bar(_, _, text) => {
                text.clone()
            }
            Self::Number(n) => grouped(*n),
            Self::Float(x, places) => format!("{x:.*}", usize::from(*places)),
            Self::Duration(secs) => duration(*secs),
            Self::Percent(share) => format!("{share:.0}%"),
            Self::Link(text, command) => format!("\u{1}{text}\u{2}{command}\u{3}"),
        }
    }

    /// The cell as seen: a link's text alone.
    #[must_use]
    pub fn shown(&self) -> String {
        match self {
            Self::Link(text, _) => text.clone(),
            Self::Linked(text) => seen(text),
            other => other.words(),
        }
    }

    /// What the cell sorts by: a number when it is one.
    #[must_use]
    pub fn key(&self) -> Key {
        match self {
            Self::Empty => Key::Nothing,
            #[allow(clippy::cast_precision_loss)]
            Self::Number(n) | Self::Duration(n) | Self::Time(_, n) => Key::Number(*n as f64),
            Self::Float(x, _) | Self::Percent(x) | Self::Bar(x, _, _) => Key::Number(*x),
            // A link whose words are a number sorts as one: `1,234`, `#7`.
            Self::Link(text, _) => text
                .trim()
                .trim_start_matches('#')
                .replace(',', "")
                .parse::<f64>()
                .map_or_else(|_| Key::Words(text.trim().to_lowercase()), Key::Number),
            Self::Text(text) => Key::Words(text.trim().to_lowercase()),
            Self::Linked(text) => Key::Words(seen(text).trim().to_lowercase()),
        }
    }
}

/// What a cell sorts by.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    /// An empty cell, last either way.
    Nothing,
    /// A number.
    Number(f64),
    /// Words, case aside.
    Words(String),
}

impl Key {
    /// Numbers before words, empties last.
    #[must_use]
    pub fn order(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self, other) {
            (Self::Nothing, Self::Nothing) => Ordering::Equal,
            (Self::Nothing, _) | (Self::Words(_), Self::Number(_)) => Ordering::Greater,
            (_, Self::Nothing) | (Self::Number(_), Self::Words(_)) => Ordering::Less,
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Words(a), Self::Words(b)) => a.cmp(b),
        }
    }
}

impl Column {
    /// A column of words.
    #[must_use]
    pub fn left(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            align: Align::Left,
        }
    }

    /// A column of numbers.
    #[must_use]
    pub fn right(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            align: Align::Right,
        }
    }
}

impl Table {
    /// A table with these columns and no rows yet.
    #[must_use]
    pub fn new(columns: Vec<Column>) -> Self {
        Self {
            columns,
            ..Self::default()
        }
    }

    /// The rows sorted by column `by`, descending when `desc`; a stable
    /// sort, so ties keep the report's order.
    #[must_use]
    pub fn sorted(&self, by: usize, desc: bool) -> Vec<&Vec<Cell>> {
        let mut rows: Vec<&Vec<Cell>> = self.rows.iter().collect();
        rows.sort_by(|a, b| {
            let (ka, kb) = (
                a.get(by).map_or(Key::Nothing, Cell::key),
                b.get(by).map_or(Key::Nothing, Cell::key),
            );
            if desc && ka != Key::Nothing && kb != Key::Nothing {
                kb.order(&ka)
            } else {
                ka.order(&kb)
            }
        });
        rows
    }

    /// The table as aligned lines: the header, the rows, a rule and the
    /// footer. A link's markup is not counted in its width.
    #[must_use]
    pub fn text(&self) -> Vec<String> {
        let mut widths: Vec<usize> = self
            .columns
            .iter()
            .map(|c| c.name.chars().count())
            .collect();
        let all: Vec<&Vec<Cell>> = self.rows.iter().chain(self.footer.iter()).collect();
        for row in &all {
            for (i, cell) in row.iter().enumerate() {
                if let Some(w) = widths.get_mut(i) {
                    *w = (*w).max(cell.shown().chars().count());
                }
            }
        }
        let line = |cells: Vec<(String, usize)>| -> String {
            let mut out = String::new();
            for (i, (text, seen)) in cells.into_iter().enumerate() {
                if i > 0 {
                    out.push_str("  ");
                }
                let pad = widths.get(i).copied().unwrap_or(0).saturating_sub(seen);
                match self.columns.get(i).map_or(Align::Left, |c| c.align) {
                    Align::Left => {
                        out.push_str(&text);
                        out.push_str(&" ".repeat(pad));
                    }
                    Align::Right => {
                        out.push_str(&" ".repeat(pad));
                        out.push_str(&text);
                    }
                }
            }
            out.trim_end().to_owned()
        };
        let mut lines = vec![line(
            self.columns
                .iter()
                .map(|c| (c.name.clone(), c.name.chars().count()))
                .collect(),
        )];
        let cells = |row: &Vec<Cell>| -> Vec<(String, usize)> {
            row.iter()
                .map(|cell| (cell.words(), cell.shown().chars().count()))
                .collect()
        };
        for row in &self.rows {
            lines.push(line(cells(row)));
        }
        if let Some(footer) = &self.footer {
            lines.push(
                "-".repeat(widths.iter().sum::<usize>() + 2 * widths.len().saturating_sub(1)),
            );
            lines.push(line(cells(footer)));
        }
        lines
    }
}

/// How wide a bar is drawn in text.
const BAR: usize = 24;

/// A text bar `value` long against `max`.
fn text_bar(value: f64, max: f64) -> String {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let cells = if max > 0.0 && value > 0.0 {
        ((value * BAR as f64 / max).ceil() as usize).min(BAR)
    } else {
        0
    };
    format!("{:<BAR$}", "█".repeat(cells))
}

/// A value as words: whole when it is.
fn value_words(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        #[allow(clippy::cast_possible_truncation)]
        grouped(x as i64)
    } else {
        format!("{x:.1}")
    }
}

impl Chart {
    /// A chart of one series.
    #[must_use]
    pub fn one(
        kind: ChartKind,
        title: impl Into<String>,
        unit: impl Into<String>,
        categories: Vec<String>,
        values: Vec<f64>,
        hue: Hue,
    ) -> Self {
        Self {
            kind,
            title: title.into(),
            unit: unit.into(),
            categories,
            series: vec![Series {
                name: String::new(),
                values,
                hue,
                hues: None,
            }],
            notes: Vec::new(),
        }
    }

    /// The widest value across the series.
    #[must_use]
    pub fn max(&self) -> f64 {
        self.series
            .iter()
            .flat_map(|s| s.values.iter().copied())
            .fold(0.0, f64::max)
    }

    /// The chart as lines: a title, then a row a category with a bar per
    /// series; a stacked chart as a row a series with its share.
    #[must_use]
    pub fn text(&self) -> Vec<String> {
        let mut lines = vec![format!("{}:", self.title)];
        if self.kind == ChartKind::Stacked {
            let whole: f64 = self
                .series
                .iter()
                .map(|s| s.values.iter().sum::<f64>())
                .sum();
            let wide = self
                .series
                .iter()
                .map(|s| s.name.chars().count())
                .max()
                .unwrap_or(0);
            let max = self
                .series
                .iter()
                .map(|s| s.values.iter().sum::<f64>())
                .fold(0.0, f64::max);
            for s in &self.series {
                let value: f64 = s.values.iter().sum();
                lines.push(format!(
                    "  {:<wide$}  {} {:>4.0}%  {}",
                    s.name,
                    text_bar(value, max),
                    if whole > 0.0 {
                        value * 100.0 / whole
                    } else {
                        0.0
                    },
                    value_words(value)
                ));
            }
            return lines;
        }
        let max = self.max();
        let wide = self
            .categories
            .iter()
            .map(|c| c.chars().count())
            .max()
            .unwrap_or(0);
        for (i, category) in self.categories.iter().enumerate() {
            let mut line = format!("  {category:<wide$}");
            for s in &self.series {
                let value = s.values.get(i).copied().unwrap_or(0.0);
                if value.is_finite() {
                    let _ = write!(line, "  {} {:>9}", text_bar(value, max), value_words(value));
                } else {
                    // A series that ends before the others: nothing here.
                    let _ = write!(line, "  {} {:>9}", text_bar(0.0, max), "-");
                }
            }
            if let Some(note) = self.notes.get(i).filter(|n| !n.is_empty()) {
                let _ = write!(line, "  {note}");
            }
            lines.push(line.trim_end().to_owned());
        }
        if self.series.len() > 1 {
            lines.push(format!(
                "  (bars left to right: {})",
                self.series
                    .iter()
                    .map(|s| s.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_aligns_its_columns_and_keeps_a_link_s_markup_out_of_the_width() {
        let mut table = Table::new(vec![Column::left("hunt"), Column::right("exp")]);
        table.rows.push(vec![
            Cell::Link("#7".into(), "cstats session 7".into()),
            Cell::Number(1234),
        ]);
        table
            .rows
            .push(vec![Cell::Text("all".into()), Cell::Number(56)]);
        table.footer = Some(vec![Cell::Text("sum".into()), Cell::Number(1290)]);
        let lines = table.text();
        assert_eq!(lines[0], "hunt    exp");
        assert_eq!(lines[1], "\u{1}#7\u{2}cstats session 7\u{3}    1,234");
        assert_eq!(lines[2], "all      56");
        assert_eq!(lines[3], "-----------");
        assert_eq!(lines[4], "sum   1,290");
    }

    #[test]
    fn a_link_with_a_number_sorts_as_one() {
        let link = |text: &str| Cell::Link(text.into(), "cstats attack #1".into());
        assert!(link("99").key().order(&link("1,000").key()).is_lt());
        assert!(link("#7").key().order(&link("#12").key()).is_lt());
        assert_eq!(link("fire").key(), Key::Words("fire".into()));
    }

    #[test]
    fn rows_sort_by_a_column_either_way_with_empties_last() {
        let mut table = Table::new(vec![Column::left("name"), Column::right("n")]);
        table
            .rows
            .push(vec![Cell::Text("b".into()), Cell::Number(2)]);
        table.rows.push(vec![Cell::Text("a".into()), Cell::Empty]);
        table
            .rows
            .push(vec![Cell::Text("c".into()), Cell::Number(9)]);
        let by_n: Vec<String> = table.sorted(1, true).iter().map(|r| r[0].words()).collect();
        assert_eq!(by_n, ["c", "b", "a"]);
        let by_n: Vec<String> = table
            .sorted(1, false)
            .iter()
            .map(|r| r[0].words())
            .collect();
        assert_eq!(by_n, ["b", "c", "a"]);
        let by_name: Vec<String> = table
            .sorted(0, false)
            .iter()
            .map(|r| r[0].words())
            .collect();
        assert_eq!(by_name, ["a", "b", "c"]);
    }

    #[test]
    fn a_chart_is_a_bar_a_category_and_a_stack_a_bar_a_series() {
        let mut chart = Chart::one(
            ChartKind::Rows,
            "by hour",
            "exp",
            vec!["12:00".into(), "13:00".into()],
            vec![100.0, 50.0],
            Hue::Primary,
        );
        chart.notes = vec!["clear".into(), String::new()];
        let lines = chart.text();
        assert_eq!(lines[0], "by hour:");
        assert!(
            lines[1].starts_with("  12:00  ████████████████████████       100  clear"),
            "{lines:?}"
        );
        assert!(
            lines[2].starts_with("  13:00  ████████████") && lines[2].ends_with("50"),
            "{lines:?}"
        );
        let stack = Chart {
            kind: ChartKind::Stacked,
            title: "the mind".into(),
            unit: "s".into(),
            categories: vec!["time".into()],
            series: vec![
                Series {
                    name: "clear".into(),
                    values: vec![25.0],
                    hue: Hue::Good,
                    hues: None,
                },
                Series {
                    name: "must rest".into(),
                    values: vec![75.0],
                    hue: Hue::Bad,
                    hues: None,
                },
            ],
            notes: Vec::new(),
        };
        let lines = stack.text();
        assert!(
            lines[1].starts_with("  clear      ") && lines[1].contains("  25%  25"),
            "{lines:?}"
        );
        assert!(
            lines[2].starts_with("  must rest  ████████████████████████   75%  75"),
            "{lines:?}"
        );
    }

    #[test]
    fn a_report_renders_its_blocks_in_order() {
        let mut report = Report::default();
        report.heading("Nisugi today");
        report.push(Block::Facts(vec![
            ("exp".into(), Cell::Number(1500)),
            ("active".into(), Cell::Duration(3900)),
        ]));
        report.note("a note");
        let lines = report.text();
        assert_eq!(
            lines,
            [
                "Nisugi today:",
                "  exp     1,500",
                "  active  1h 05m",
                "a note"
            ]
        );
        assert_eq!(Report::from_lines(vec!["x".into()]).text(), ["x"]);
        assert_eq!(grouped(-1_234_567), "-1,234,567");
        assert_eq!(Cell::Percent(33.3).words(), "33%");
        assert_eq!(Cell::Float(2.5, 1).words(), "2.5");
        let mixed = "  spectral_bloom -> \u{1}warg #9\u{2}cstats creature 9\u{3}";
        assert_eq!(seen(mixed), "  spectral_bloom -> warg #9");
        assert_eq!(
            Cell::Linked(mixed.to_owned()).shown(),
            "  spectral_bloom -> warg #9"
        );
        assert!(has_link(mixed) && !has_link("plain"));
    }
}
