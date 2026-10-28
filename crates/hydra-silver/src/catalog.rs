//! The reports named, for a window that lists them: each with the words
//! that ask for it and a line saying what it shows. Only the reports.

/// One report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// What the list calls it.
    pub name: &'static str,
    /// The words after `silver` that ask for it; none for the character's own.
    pub words: &'static str,
    /// A line on what it shows.
    pub blurb: &'static str,
}

/// Every report, in the order a list shows them.
pub const CATALOG: &[Entry] = &[
    Entry {
        name: "Silver today",
        words: "",
        blurb: "Today's silver in and out: found, sold, bought, paid, fees, banked, bounty points, and the last ten lines",
    },
    Entry {
        name: "Silver today, everyone",
        words: "all",
        blurb: "Every character's silver in and out today",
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

    /// The command line that asks for it: `silver`, `silver all`.
    #[must_use]
    pub fn command(&self) -> String {
        if self.words.is_empty() {
            "silver".to_owned()
        } else {
            format!("silver {}", self.words)
        }
    }
}
