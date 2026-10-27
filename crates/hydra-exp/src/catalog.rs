//! The reports named, for a window that lists them: each with the words
//! that ask for it, a line saying what it shows, and what it takes. Only
//! the reports: what writes (`addgain`, `clean`, `reset`) is typed.

/// What a report takes beyond its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    /// Nothing.
    Nothing,
    /// A span: two times, as `exp report` takes them.
    Span,
}

/// One report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// What the list calls it.
    pub name: &'static str,
    /// The words after `exp` that ask for it.
    pub words: &'static str,
    /// A line on what it shows.
    pub blurb: &'static str,
    /// What goes after the words.
    pub takes: Takes,
}

/// Every report, in the order a list shows them.
pub const CATALOG: &[Entry] = &[
    Entry {
        name: "Session",
        words: "session",
        blurb: "This session: since the first pulse within the last day",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Today",
        words: "today",
        blurb: "Today's totals, since midnight on the game's clock",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Hour",
        words: "hour",
        blurb: "The last hour's gains and rate",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Daily",
        words: "daily",
        blurb: "Ten days of totals, a line each",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Last pulses",
        words: "last",
        blurb: "The last ten pulses",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Instant",
        words: "instant",
        blurb: "The last ten bounties, brooch rubs and lumps",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Timing",
        words: "timing",
        blurb: "How far apart the pulses came",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Level",
        words: "level",
        blurb: "The level reached, what is left, and when at today's pace",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Favor",
        words: "favor",
        blurb: "Voln favor as last seen",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Resource",
        words: "resource",
        blurb: "The profession's resource points as last seen",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Suffused",
        words: "suffused",
        blurb: "Suffused experience as last seen",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Between times",
        words: "report",
        blurb: "The whole report over a span: from one time to another",
        takes: Takes::Span,
    },
];

impl Entry {
    /// The command line that asks for it with `argument` after its words:
    /// `exp today`, `exp report "07-20 13:05" "07-22 15:02"`.
    #[must_use]
    pub fn command(&self, argument: &str) -> String {
        let mut line = String::from("exp");
        for part in [self.words, argument.trim()] {
            if !part.is_empty() {
                line.push(' ');
                line.push_str(part);
            }
        }
        line
    }

    /// Whether `query`'s words all appear in its name or its blurb.
    #[must_use]
    pub fn matches(&self, query: &str) -> bool {
        let text = format!("{} {} {}", self.name, self.words, self.blurb).to_lowercase();
        query
            .split_whitespace()
            .all(|word| text.contains(&word.to_lowercase()))
    }
}
