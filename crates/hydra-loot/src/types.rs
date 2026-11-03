//! An item's type, one word from its noun and name, by the rules the
//! crate carries in `data/item_types.tsv`.
//!
//! The file has three sections, read in order: `[names]`, a whole name;
//! `[words]`, words that appear whole and in order in the name; `[nouns]`,
//! the noun itself. The first rule that fits gives the type, so a name the
//! rules know outranks its noun: a woolly mastodon trunk is a skin, not a
//! box. Nothing fits: [`OTHER`].
//!
//! The type is set on an item's row as the keeper makes it, and a row from
//! before the column existed is given its word when a recorder opens
//! ([`backfill`]).

use std::collections::HashMap;
use std::sync::OnceLock;

use hydra_ledger::Error;
use rusqlite::{Connection, params};

/// The rules as the crate carries them.
const RULES: &str = include_str!("../data/item_types.tsv");

/// The type of an item no rule knows.
pub const OTHER: &str = "other";

/// Every type a rule may name, in the order a report lists them.
pub const TYPES: &[&str] = &[
    "gem",
    "valuable",
    "wand",
    "jewelry",
    "magic",
    "weapon",
    "armor",
    "skin",
    "clothing",
    "scroll",
    "collectible",
    "lockpick",
    "scarab",
    "reagent",
    "food",
    "jar",
    "boon",
    "key",
    "note",
    "ingot",
    "box",
    "junk",
    OTHER,
];

/// The rules, parsed once.
struct Rules {
    /// A whole name, lowercased, to its type.
    names: HashMap<String, &'static str>,
    /// Words that must appear whole and in order in the name, each with
    /// its type, in the file's order.
    words: Vec<(Vec<String>, &'static str)>,
    /// A noun to its type.
    nouns: HashMap<String, &'static str>,
}

/// The rules, parsed the first time they are asked for.
fn rules() -> &'static Rules {
    static RULES_PARSED: OnceLock<Rules> = OnceLock::new();
    RULES_PARSED.get_or_init(|| {
        let mut rules = Rules {
            names: HashMap::new(),
            words: Vec::new(),
            nouns: HashMap::new(),
        };
        let mut section = "";
        for line in RULES.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                section = line;
                continue;
            }
            let Some((kind, value)) = line.split_once('\t') else {
                continue;
            };
            let kind = kind.trim();
            let value = value.trim().to_ascii_lowercase();
            match section {
                "[names]" => {
                    rules.names.insert(value, kind);
                }
                "[words]" => rules.words.push((split_words(&value), kind)),
                "[nouns]" => {
                    rules.nouns.insert(value, kind);
                }
                _ => {}
            }
        }
        rules
    })
}

/// The words of a name: letters, digits, hyphens and apostrophes kept,
/// everything else a break; lowercased.
fn split_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '\'')
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// The type of an item with this noun and name: the first rule that fits,
/// or [`OTHER`].
#[must_use]
pub fn classify(noun: &str, name: &str) -> &'static str {
    let rules = rules();
    let name = name.trim().to_ascii_lowercase();
    if let Some(kind) = rules.names.get(&name) {
        return kind;
    }
    let words = split_words(&name);
    for (phrase, kind) in &rules.words {
        if words
            .windows(phrase.len())
            .any(|window| window.iter().zip(phrase).all(|(a, b)| a == b))
        {
            return kind;
        }
    }
    let noun = noun.trim().to_ascii_lowercase();
    rules.nouns.get(&noun).copied().unwrap_or(OTHER)
}

/// Every item row without a type given one from its noun and name: rows
/// from before the column existed. How many were set.
///
/// # Errors
///
/// The ledger cannot be read or written.
pub fn backfill(conn: &Connection) -> Result<usize, Error> {
    let mut stmt = conn.prepare("SELECT id, noun, name FROM items WHERE type IS NULL")?;
    let rows: Vec<(i64, String, String)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (id, noun, name) in &rows {
        conn.execute(
            "UPDATE items SET type = ?2 WHERE id = ?1",
            params![id, classify(noun, name)],
        )?;
    }
    Ok(rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rule_names_a_known_type() {
        let rules = rules();
        let all = rules
            .names
            .values()
            .chain(rules.words.iter().map(|(_, kind)| kind))
            .chain(rules.nouns.values());
        for kind in all {
            assert!(TYPES.contains(kind), "{kind} is not a type");
        }
        assert!(!rules.names.is_empty() && !rules.words.is_empty() && !rules.nouns.is_empty());
    }

    #[test]
    fn the_prime_grounds_loot_is_typed() {
        // Nouns and names as the Prime recordings showed them.
        let cases: &[(&str, &str, &str)] = &[
            ("ring", "thick gold ring", "magic"),
            ("ring", "ruby-set platinum ring", "jewelry"),
            ("ingot", "bright gold ingot", "ingot"),
            ("wand", "smooth amber wand", "wand"),
            ("rod", "slender wooden rod", "other"),
            ("rod", "garnet-set ora rod", "wand"),
            ("nugget", "silver-white palladium nugget", "valuable"),
            ("crystal", "black crystal", "magic"),
            ("crystal", "twilight blue azurite crystal", "gem"),
            ("crystal", "shard of tigerfang crystal", "gem"),
            ("crystal", "ayanad crystal", "reagent"),
            ("shard", "rainbowed ammolite shard", "gem"),
            ("stone", "grey-streaked malachite stone", "gem"),
            ("stone", "polished stone", "collectible"),
            ("stone", "heavy smooth stone", "collectible"),
            ("trunk", "trunk", "box"),
            ("trunk", "woolly mastodon trunk", "skin"),
            ("coffer", "scarred modwir coffer", "box"),
            ("case", "charred ebonwood case", "box"),
            ("statue", "small statue", "magic"),
            ("statue", "onyx princess statue", "magic"),
            ("cloth", "wrapped swaddling cloth", "clothing"),
            ("satchel", "satchel", "clothing"),
            ("scroll", "illuminated scroll", "scroll"),
            ("cube", "solid moonstone cube", "magic"),
            ("mithril-bloom", "some pink mithril-bloom", "gem"),
            ("orb", "heavy quartz orb", "magic"),
            ("amulet", "crystal amulet", "magic"),
            ("amulet", "ruby amulet", "magic"),
            ("amulet", "opal-set gold amulet", "jewelry"),
            ("discus", "mithril discus", "weapon"),
            ("dust", "pinch of platinum dust", "valuable"),
            ("dust", "handful of sparkling dust", "other"),
            ("note", "Mist Harbor promissory note", "note"),
            ("plate", "ivory-inlaid mithril plate", "jewelry"),
            ("greaves", "some ora leg greaves", "armor"),
            ("coin", "dull gold coin", "magic"),
            ("core", "blue-green glacial core", "gem"),
            ("fang", "petrified warg fang", "valuable"),
            ("fang", "faeroth fang", "skin"),
            ("tooth", "fossilized rolton tooth", "valuable"),
            ("tooth", "small troll tooth", "reagent"),
            ("spruce", "disk of petrified spruce", "valuable"),
            ("chunk", "copper-chased azurite chunk", "gem"),
            ("figurine", "miniature rogue figurine", "collectible"),
            ("figurine", "smooth onyx stalking lion figurine", "magic"),
            ("statuette", "ornate Voln statuette", "collectible"),
            ("statuette", "onyx-inlaid sea gull statuette", "magic"),
            ("miniature", "jacinth-inset ram miniature", "magic"),
            ("lockpick", "silver lockpick", "lockpick"),
            ("lockpick", "antique lockpick", "collectible"),
            ("pass", "Chronomage day pass", "other"),
            ("pack", "Adventurer's Guild voucher pack", "other"),
            ("pack", "orc hide pack", "clothing"),
            ("bow", "moth-eaten ash grey bow", "clothing"),
            ("bow", "smooth ruic composite bow", "weapon"),
            ("lock", "vibrant rainbow-hued lock", "key"),
            ("key", "vibrant frosty white key", "key"),
            ("flakes", "handful of iron flakes", "collectible"),
            ("glass", "piece of cloudy glass", "collectible"),
            ("piece of eight", "golden piece of eight", "collectible"),
            ("bourbon", "tall glass of bacon-infused bourbon", "food"),
            ("potion", "pure potion", "magic"),
            ("potion", "glowing urven'eth potion", "reagent"),
            ("pelt", "niveous warg pelt", "skin"),
            ("mane", "golden hinterboar mane", "skin"),
            ("scales", "handful of undansormr scales", "skin"),
            ("hide", "bundle of brown gak hides", "skin"),
            ("robes", "some threadbare auburn robes", "armor"),
            ("chain", "some polished ora double chain", "armor"),
            ("chain", "ethereal chain", "collectible"),
            ("flask", "white flask", "magic"),
            ("tusk", "petrified mammoth tusk", "valuable"),
            ("spring", "straightened steel spring", "junk"),
            ("coins", "some silver coins", "other"),
            ("swatch", "material swatch", "other"),
            ("mastodon", "armored battle mastodon", "other"),
        ];
        for (noun, name, want) in cases {
            assert_eq!(classify(noun, name), *want, "{name} ({noun})");
        }
    }

    #[test]
    fn rows_without_a_type_are_given_one() {
        let dir = std::env::temp_dir().join(format!("hydra-loot-types-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ledger =
            hydra_ledger::Ledger::open(dir.join("hydra.db")).unwrap_or_else(|e| panic!("{e}"));
        let conn = ledger.writing().unwrap_or_else(|e| panic!("{e}"));
        conn.execute_batch(
            "INSERT INTO items (instance, character, name, noun, first_seen, last_seen)
             VALUES ('prime', 'Nisugi', 'thick gold ring', 'ring', 1, 1),
                    ('prime', 'Nisugi', 'bright gold ingot', 'ingot', 2, 2);
             INSERT INTO items (instance, character, name, noun, first_seen, last_seen, type)
             VALUES ('prime', 'Nisugi', 'smooth amber wand', 'wand', 3, 3, 'wand');",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(backfill(&conn).unwrap_or_else(|e| panic!("{e}")), 2);
        assert_eq!(backfill(&conn).unwrap_or_else(|e| panic!("{e}")), 0);
        let types: Vec<String> = conn
            .prepare("SELECT type FROM items ORDER BY id")
            .unwrap_or_else(|e| panic!("{e}"))
            .query_map([], |row| row.get(0))
            .unwrap_or_else(|e| panic!("{e}"))
            .collect::<Result<_, _>>()
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(types, ["magic", "ingot", "wand"]);
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
