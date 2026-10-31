//! The reports named, for a window that lists them: each with the words
//! that ask for it and a line saying what it shows. Only the reports.

/// One report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// What the list calls it.
    pub name: &'static str,
    /// The words after `loot` that ask for it; none for the character's own.
    pub words: &'static str,
    /// A line on what it shows.
    pub blurb: &'static str,
}

/// Every report, in the order a list shows them.
pub const CATALOG: &[Entry] = &[
    Entry {
        name: "Loot today",
        words: "",
        blurb: "Today's searches, mugs and boxes, the items found and sold, and the last ten items' paths",
    },
    Entry {
        name: "Loot today, everyone",
        words: "all",
        blurb: "Every character's items found and sold today, and whose finds each sold",
    },
    Entry {
        name: "Creatures by loot",
        words: "creatures",
        blurb: "This month's creatures by what they carried: searches, silver, items, and what the items sold for",
    },
    Entry {
        name: "Loot cap",
        words: "cap",
        blurb: "This month's items as appraised against what they sold for",
    },
    Entry {
        name: "Gemstones",
        words: "gems",
        blurb: "Ascension gemstones against the listed creatures searched: this week and month, since the last, the average, everyone's standing, the last ten",
    },
    Entry {
        name: "Gemstone dust",
        words: "dust",
        blurb: "Gemstone dust against the listed creatures searched, the same way",
    },
    Entry {
        name: "Keys and locks",
        words: "keys",
        blurb: "Keys and locks found against every creature searched",
    },
    Entry {
        name: "Legendary treasures",
        words: "legendary",
        blurb: "Legendary treasures against every creature searched",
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

    /// The command line that asks for it: `loot`, `loot cap`.
    #[must_use]
    pub fn command(&self) -> String {
        if self.words.is_empty() {
            "loot".to_owned()
        } else {
            format!("loot {}", self.words)
        }
    }
}
