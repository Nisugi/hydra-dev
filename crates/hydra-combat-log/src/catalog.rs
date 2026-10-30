//! The reports named, for a window that lists them: each with the words
//! that ask for it, a line saying what it shows, and what it takes.

/// What a report takes beyond its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    /// Nothing.
    Nothing,
    /// A scope: a hunt id, `all`, `last <n>` or `between <id> <id>`; the
    /// latest hunt without.
    Scope,
    /// A name, or nothing for the names: a creature's noun.
    Name,
}

/// One report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// What the list calls it.
    pub name: &'static str,
    /// The words after `cstats` that ask for it.
    pub words: &'static str,
    /// A line on what it shows.
    pub blurb: &'static str,
    /// What goes after the words.
    pub takes: Takes,
}

/// Every report, in the order a list shows them. The flares are not here:
/// a window lists each by name from the ledger (`flare_names`).
pub const CATALOG: &[Entry] = &[
    Entry {
        name: "Hunts",
        words: "sessions",
        blurb: "The hunts, a line each; a hunt's id opens its report",
        takes: Takes::Scope,
    },
    Entry {
        name: "Abilities",
        words: "abilities",
        blurb: "Damage by ability, the flares, and the attacks against you",
        takes: Takes::Scope,
    },
    Entry {
        name: "Attacks",
        words: "attacks",
        blurb: "Every attack name by damage, or the newest attacks, a page at a time",
        takes: Takes::Scope,
    },
    Entry {
        name: "Creatures",
        words: "creatures",
        blurb: "Every creature by damage, or the newest, a page at a time",
        takes: Takes::Scope,
    },
    Entry {
        name: "Defence",
        words: "def",
        blurb: "DS, TD and UDF readings for a creature; or the nouns",
        takes: Takes::Name,
    },
    Entry {
        name: "HP",
        words: "hp",
        blurb: "HP estimates for the creatures killed",
        takes: Takes::Name,
    },
    Entry {
        name: "Blind",
        words: "blind",
        blurb: "Blind coverage over the hunt",
        takes: Takes::Scope,
    },
    Entry {
        name: "Control",
        words: "control",
        blurb: "Control coverage over the hunt",
        takes: Takes::Scope,
    },
    Entry {
        name: "Family",
        words: "family",
        blurb: "Photo and bloom coverage by creature family",
        takes: Takes::Scope,
    },
    Entry {
        name: "Aim",
        words: "aim",
        blurb: "Aimed against unaimed attacks",
        takes: Takes::Scope,
    },
    Entry {
        name: "Accuracy",
        words: "accuracy",
        blurb: "Hit rate over the hunt",
        takes: Takes::Scope,
    },
    Entry {
        name: "Time to kill",
        words: "ttk",
        blurb: "Kill efficiency over the hunt",
        takes: Takes::Scope,
    },
    Entry {
        name: "Compare",
        words: "compare",
        blurb: "The latest two hunts side by side",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Barkskin",
        words: "barkskin",
        blurb: "Each bark cast: its absorbs, what they took, whether it held",
        takes: Takes::Nothing,
    },
    Entry {
        name: "Intercepts",
        words: "intercepts",
        blurb: "Every barrier together: of the attacks that would have hit, how many were stopped",
        takes: Takes::Scope,
    },
    Entry {
        name: "Effects",
        words: "effects",
        blurb: "What was up over the hunts: each spell, buff, debuff and cooldown, for how long",
        takes: Takes::Scope,
    },
    Entry {
        name: "Biggest commands",
        words: "biggest",
        blurb: "The commands that dealt the most: both hands, flares, blink's strikes and echoes, each linked to its attacks",
        takes: Takes::Scope,
    },
    Entry {
        name: "UCS positioning",
        words: "ucs",
        blurb: "Unarmed positioning: follow-ups offered and taken, tiers that rose without one, by Bold Brawler rank",
        takes: Takes::Scope,
    },
    Entry {
        name: "Gear",
        words: "gear",
        blurb: "What the swings were made with: each item held and the flares seen on it, the gauntlets' flares, the items worn",
        takes: Takes::Scope,
    },
];

impl Entry {
    /// The command line that asks for it with `argument` after its words:
    /// `cstats def warg`, `cstats abilities all`.
    #[must_use]
    pub fn command(&self, argument: &str) -> String {
        let mut line = String::from("cstats");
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
