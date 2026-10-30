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
        name: "Hours",
        words: "hours",
        blurb: "The last 24 hours, a bar an hour, with the mind state and the idle time",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Week",
        words: "week",
        blurb: "Seven days, a bar each, against the seven before",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Clock",
        words: "clock",
        blurb: "When in the day the gains come: the average by hour over 14 days",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Mind",
        words: "mind",
        blurb: "Where today went: each mind state's share, the pool at its cap, the pulses' spacing",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Hunts",
        words: "hunts",
        blurb: "The last ten hunts: length, kills, what was absorbed, the rate",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Bonus",
        words: "bonus",
        blurb: "Each bonus on against off today, and where the gains came from",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Everyone",
        words: "all",
        blurb: "Every character today on one table",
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
        name: "Level",
        words: "level",
        blurb: "The level reached, what is left, and when at today's, the week's and the best day's pace",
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
