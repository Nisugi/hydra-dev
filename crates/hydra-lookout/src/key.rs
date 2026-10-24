//! A line as the lookout learns it: its sentence, and each object in it.
//!
//! The **sentence** is the line with each game object it names a
//! placeholder, every one of Hydra's characters taken out, and its digits
//! and spaces dropped: "Nisugi picks up a gold coin." and "Dicate picks up
//! a bronze ring." are one sentence. The **object** is what the line calls
//! the object, its article and digits dropped, in lower case: a coin of
//! gold and a coin of glass are two. A line is new when its sentence is,
//! or any of its objects is, so a sentence learned with ordinary things in
//! it still shows a thing never seen.

use crate::Object;

/// What stands for an object in a sentence.
pub const PLACEHOLDER: char = '\u{2039}';

/// The kind of key a hash is of: a sentence.
pub const SENTENCE: u8 = b'S';

/// The kind of key a hash is of: an object.
pub const OBJECT: u8 = b'O';

/// `text`'s sentence: each of `objects` a placeholder, each name `own`
/// finds taken out, digits and spaces dropped.
#[must_use]
pub fn sentence(text: &str, objects: &[Object], own: Option<&regex::Regex>) -> String {
    let mut placed = String::with_capacity(text.len());
    let mut at = 0;
    let mut objects: Vec<&Object> = objects
        .iter()
        .filter(|object| {
            object.at.start < object.at.end
                && text.is_char_boundary(object.at.start)
                && text.is_char_boundary(object.at.end)
                && object.at.end <= text.len()
        })
        .collect();
    objects.sort_by_key(|object| object.at.start);
    for object in objects {
        if object.at.start < at {
            continue;
        }
        placed.push_str(&text[at..object.at.start]);
        placed.push(PLACEHOLDER);
        at = object.at.end;
    }
    placed.push_str(&text[at..]);
    let placed = match own {
        Some(own) => own.replace_all(&placed, "").into_owned(),
        None => placed,
    };
    placed
        .chars()
        .filter(|c| !c.is_ascii_digit() && !c.is_whitespace())
        .collect()
}

/// An object's words as a key: lower case, its article and digits dropped,
/// its spaces one.
#[must_use]
pub fn object(words: &str) -> String {
    let lower = words.trim().to_lowercase();
    let mut words: Vec<&str> = lower
        .split_whitespace()
        .filter(|word| !word.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if words.len() > 1 && matches!(words[0], "a" | "an" | "the" | "some") {
        words.remove(0);
    }
    words.join(" ")
}

/// `key`'s hash, of the kind `kind`: FNV-1a over the kind and the key, the
/// same in every build, so a file written by one is read by the next.
#[must_use]
pub fn hash(kind: u8, key: &str) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = OFFSET;
    for byte in std::iter::once(kind).chain(key.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object_at(text: &str, words: &str, noun: &str) -> Object {
        let start = text.find(words).unwrap_or(0);
        Object {
            at: start..start + words.len(),
            noun: noun.to_owned(),
        }
    }

    #[test]
    fn objects_are_placeholders_and_names_are_gone() {
        let own = hydra_model::pattern::compile(r"(?i)\b(?:Nisugi|Dicate)\b").ok();
        let one = "Nisugi picks up a gold coin.";
        let two = "Dicate picks up a bronze ring.";
        assert_eq!(
            sentence(one, &[object_at(one, "gold coin", "coin")], own.as_ref()),
            sentence(two, &[object_at(two, "bronze ring", "ring")], own.as_ref()),
        );
        assert_eq!(
            sentence(one, &[object_at(one, "gold coin", "coin")], own.as_ref()),
            "picksupa\u{2039}."
        );
    }

    #[test]
    fn numbers_and_spaces_do_not_part_two_lines() {
        assert_eq!(
            sentence("You gain 12 experience.", &[], None),
            sentence("You  gain 120 experience.", &[], None)
        );
    }

    #[test]
    fn an_object_is_its_words() {
        assert_eq!(object("a Gold Coin"), "gold coin");
        assert_eq!(object("some 12 silvers"), "silvers");
        assert_eq!(object("an"), "an");
        assert_ne!(object("a gold coin"), object("a glass coin"));
    }

    #[test]
    fn a_hash_is_of_its_kind() {
        assert_ne!(hash(SENTENCE, "coin"), hash(OBJECT, "coin"));
        // Fixed: a file written by one build is read by the next.
        assert_eq!(hash(SENTENCE, ""), 0xaf64_0e4c_8602_4182);
    }
}
