//! A box dropped at the locksmith pool and the box handed back, linked.
//!
//! The box goes in as one object and comes back as another. The attendant
//! names it both times, in full when it is quoted (`a rune-incised iron
//! strongbox`) and short when it is handed back (`here's your iron strongbox
//! back`), so the link is by the name's last two words, its material and its
//! noun, and by order among the boxes of that name waiting. Two boxes of one
//! short name in the pool at once can come back in either order, so the link
//! says when it was ambiguous.
//!
//! ```text
//! You want a locksmith to open a rune-incised iron strongbox for a tip of 219 silvers, or 3 percent of the box value.  There is also a fee of 2,716 silvers due up front, totaling 2,935 silvers.  You will need that amount on you or in a local bank.
//! The attendant takes your strongbox and says, "Your tip of 300 silvers has been recorded, and the 2,536 silver fee has been collected.  We'll get someone on that right away."
//! The attendant says, "Alright, here's your iron strongbox back."
//! ```

use std::collections::VecDeque;

use crate::identity::ItemId;

/// A box handed back: which item it is, and whether another of the same
/// short name was waiting too, so it might be that one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Returned {
    /// The item the dropped box was.
    pub item: ItemId,
    /// Whether another box of the same short name was also in the pool.
    pub ambiguous: bool,
}

/// One character's boxes in the pool, by short name, oldest first.
#[derive(Debug, Default)]
pub struct Pool {
    waiting: Vec<(String, VecDeque<ItemId>)>,
}

impl Pool {
    /// A pool with nothing in it.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The box `item`, named `name` in full, dropped off.
    pub fn dropped(&mut self, item: ItemId, name: &str) {
        let short = short_name(name);
        match self.waiting.iter_mut().find(|(known, _)| *known == short) {
            Some((_, boxes)) => boxes.push_back(item),
            None => self.waiting.push((short, VecDeque::from([item]))),
        }
    }

    /// The box handed back, as the attendant named it: the oldest box of
    /// that short name waiting, if one is. `None` for a box this character
    /// did not drop while Hydra watched.
    pub fn returned(&mut self, name: &str) -> Option<Returned> {
        let short = short_name(name);
        let at = self.waiting.iter().position(|(known, _)| *known == short)?;
        let boxes = &mut self.waiting[at].1;
        let item = boxes.pop_front()?;
        let ambiguous = !boxes.is_empty();
        if boxes.is_empty() {
            self.waiting.remove(at);
        }
        Some(Returned { item, ambiguous })
    }

    /// How many boxes are waiting.
    #[must_use]
    pub fn len(&self) -> usize {
        self.waiting.iter().map(|(_, boxes)| boxes.len()).sum()
    }

    /// Whether none is.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A box's name as the attendant says it on return: its last two words,
/// the material and the noun, less any article.
fn short_name(name: &str) -> String {
    let words: Vec<&str> = name
        .split_whitespace()
        .filter(|word| !matches!(*word, "a" | "an" | "the" | "some" | "your"))
        .collect();
    let keep = words.len().saturating_sub(2);
    words[keep..].join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_comes_back_by_its_short_name_in_order() {
        let mut pool = Pool::new();
        pool.dropped(ItemId(1), "a rune-incised iron strongbox");
        pool.dropped(ItemId(2), "a weathered monir chest");
        pool.dropped(ItemId(3), "an enruned iron strongbox");
        assert_eq!(pool.len(), 3);
        assert_eq!(
            pool.returned("iron strongbox"),
            Some(Returned {
                item: ItemId(1),
                ambiguous: true
            })
        );
        assert_eq!(
            pool.returned("monir chest"),
            Some(Returned {
                item: ItemId(2),
                ambiguous: false
            })
        );
        assert_eq!(
            pool.returned("iron strongbox"),
            Some(Returned {
                item: ItemId(3),
                ambiguous: false
            })
        );
        assert_eq!(pool.returned("iron strongbox"), None);
        assert!(pool.is_empty());
    }

    #[test]
    fn the_short_name_is_the_material_and_the_noun() {
        assert_eq!(
            short_name("a rune-incised iron strongbox"),
            "iron strongbox"
        );
        assert_eq!(short_name("your iron strongbox"), "iron strongbox");
        assert_eq!(short_name("mithril coffer"), "mithril coffer");
        assert_eq!(short_name("box"), "box");
    }
}
