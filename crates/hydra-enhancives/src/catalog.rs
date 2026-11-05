//! The reports named, for a window that lists them: each with the words
//! that ask for it and a line saying what it shows. Only the reports.

/// One report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// What the list calls it.
    pub name: &'static str,
    /// The words after `enhancives` that ask for it; none for the
    /// character's own.
    pub words: &'static str,
    /// A line on what it shows.
    pub blurb: &'static str,
}

/// Every report, in the order a list shows them.
pub const CATALOG: &[Entry] = &[
    Entry {
        name: "Enhancives",
        words: "",
        blurb: "Every enhancive item as last listed: its charges, the rate they go at while the benefits are on, and the day it runs out; time-charged items with what is left",
    },
    Entry {
        name: "Enhancive charges lost together",
        words: "together",
        blurb: "Each reading where more than one item lost a charge",
    },
];

impl Entry {
    /// Whether `query`'s words all appear in its name or its blurb.
    #[must_use]
    pub fn matches(&self, query: &str) -> bool {
        let text = format!("{} {} {}", self.name, self.words, self.blurb).to_lowercase();
        query
            .split_whitespace()
            .all(|word| text.contains(&word.to_lowercase()))
    }

    /// The command line that asks for it: `enhancives`, `enhancives
    /// together`.
    #[must_use]
    pub fn command(&self) -> String {
        if self.words.is_empty() {
            "enhancives".to_owned()
        } else {
            format!("enhancives {}", self.words)
        }
    }
}
