//! What the game says of loot: a creature searched or mugged, a box opened
//! and its coins gathered, an item appraised at a shop, an item sold. Each
//! is one [`LootEvent`] with the objects' ids, read off the chunk a prompt
//! closed, and taken by whoever records them.
//!
//! # A search, one chunk
//!
//! ```text
//! You search the gigas berserker.
//! You discard the berserker's useless equipment.
//! She had 563 silvers on her.
//! She had a flickering snowfire ruby on her!
//! Interesting, she carried some dashing samite boots on her.
//! She had nothing else of value.
//! ```
//!
//! The creature is the search line's object; each `had ... on her!` and
//! `carried ... on her.` line's object past the creature is an item; the
//! silver is the `had N silvers on` line. `didn't carry any silver` and
//! `had nothing of interest` are the search's own words for nothing.
//!
//! # A mug
//!
//! ```text
//! You boldly accost a brawny gigas shield-maiden, your attack masking your larcenous intent!
//! Taking advantage of the scuffle, you roughly pat the gigas shield-maiden down for hidden valuables!
//! You rifle her pockets and discover 311 silvers!
//! Your hasty search scatters the gigas shield-maiden's riches to the ground!
//! ```
//!
//! What a mug scatters is named by nothing but the room's objects after it.
//!
//! # A box
//!
//! Opening a box sends no line: a container frame titled for the box, then
//! its contents. The event comes at the chunk's end, with what the box
//! holds. The coins are a line of their own:
//!
//! ```text
//! You gather the remaining 1,576 coins from inside your maoral strongbox.
//! ```
//!
//! # An appraisal, and a sale
//!
//! ```text
//! You ask Cendadric to appraise some embossed spiked veil iron leg greaves.
//! Cendadric turns the greaves over in his hands a few times.
//! He nods, eyeing the veil iron leg greaves with appreciation.  "This is quite a fine item, worth approximately 36,042 silvers.  However, since that is out of my price range, I will offer you 25,000 silvers for it."
//! He smiles broadly and nods.  "Not a bad little find there, Nisugi.  I'll give you 1,021 for this if you'd like."
//! The jeweler Etaenia takes the platinum nugget and inspects it carefully before saying, "I'll give you 2,000 silvers for it if you want to sell."
//! Cendadric takes your small statue, glances at it briefly, then hands you 1,021 silver coins.
//! The jeweler Etaenia takes the gold ingot, gives it a careful examination and hands you 4,500 silver for it.
//! ```
//!
//! # The locksmith pool
//!
//! ```text
//! The attendant takes your box and says, "Your tip of 300 silvers has been recorded, and the 2,684 silver fee has been collected.  We'll get someone on that right away."
//! The attendant says, "Alright, here's your iron strongbox back."
//! ```
//!
//! The box dropped is named by its noun alone, so it is the thing a hand
//! held last with that noun: the hand frames come before the line. The box
//! handed back is the line's link, a new object.
//!
//! # The rare finds
//!
//! ```text
//! You notice a scintillating mote of Gemstone Dust on the ground and gather it quickly.
//!  ** A glint of light catches your eye, and you notice a rough crystalline geode at your feet! **
//!  ** A glint of light catches your eye, and you notice a rough crystalline geode at Zoleta's feet! **
//! A prismatic display of color tints the air around you and arcs away, heralding your discovery of a legendary treasure!
//! *** A prismatic display of color arcs across the sky over the Hinterwilds, heralding the discovery of a legendary treasure! ***
//! *** A refracted display of prismatic color tints the air around you, heralding the distant discovery of a legendary treasure! ***
//! The gigas berserker turns and runs screaming into the distance, never to be seen again.
//! In a breathtaking display of destruction, you smash the a vibrant golden bauble to pieces.  Confetti flies everywhere!  You think you hear the sound of a trumpet fanfare.  In the confetti-strewn remnants, you discover a tiny pink vial!
//! ```
//!
//! Dust, a gemstone at your own feet and a legendary treasure of your own
//! are finds off the creature searched or mugged last, which the find
//! lines never name. A gemstone at another's feet and a legendary treasure
//! heralded elsewhere are witnessed, not found. A creature sent fleeing is
//! as good as searched. A bauble smashed is what came out of it.
//!
//! The value lines only some characters produce are read the same way: a
//! loresong's worth, a purify's outcome, a skin or a bundle appraised by
//! hand, a skin bundled, the gem shop refusing an item as too valuable, a
//! pawnbroker calling one worthless, a whole container sold at once, a
//! wand duplicated, and a ring given up to the Chronomage's agent. A shop
//! is known by the shape of its line ([`Trade`]): the pawnbroker glances,
//! the jeweler examines, the furrier appraises and pays.

use hydra_protocol::frame::LinkKind;

use super::lines::{Chunk, ChunkLine};

/// A game object as a loot event names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRef {
    /// Its `exist` id.
    pub id: String,
    /// Its name, as the link showed it.
    pub name: String,
    /// Its noun.
    pub noun: String,
}

/// The kind of shop a sale or an appraisal was at, by the shape of its
/// line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trade {
    /// The pawnbroker: glances at it briefly.
    Pawn,
    /// The jeweler or gem dealer: a careful examination.
    Gem,
    /// The furrier: a careful glance, then pays.
    Furrier,
    /// A shape not yet known.
    Unknown,
}

impl Trade {
    /// As the ledger writes it.
    #[must_use]
    pub const fn as_str(self) -> Option<&'static str> {
        match self {
            Self::Pawn => Some("pawn"),
            Self::Gem => Some("gem"),
            Self::Furrier => Some("furrier"),
            Self::Unknown => None,
        }
    }
}

/// What a purify song did to a gem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purify {
    /// It glowed and reformed, more perfect.
    Improved,
    /// It can be purified no further.
    Perfect,
    /// It shattered into fragments.
    Shattered,
}

impl Purify {
    /// In a word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Improved => "improved",
            Self::Perfect => "perfect",
            Self::Shattered => "shattered",
        }
    }
}

/// One thing the game said of loot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LootEvent {
    /// A creature searched: what it had on it.
    Searched {
        /// The creature.
        creature: ItemRef,
        /// The silver it had; `None` when the search said it carried none,
        /// or said nothing of silver.
        silver: Option<i64>,
        /// The items it had or carried.
        items: Vec<ItemRef>,
    },
    /// A creature mugged: the silver rifled from its pockets, scattered to
    /// the ground with whatever else the mug shook loose.
    Mugged {
        /// The creature.
        creature: ItemRef,
        /// The silver found; `None` when the mug found nothing.
        silver: Option<i64>,
    },
    /// A box opened: what it holds.
    BoxOpened {
        /// The box.
        container: ItemRef,
        /// What was in it.
        items: Vec<ItemRef>,
    },
    /// The coins gathered out of a box.
    BoxCoins {
        /// The box.
        container: ItemRef,
        /// The silver gathered.
        silver: i64,
    },
    /// An item appraised at a shop.
    Appraised {
        /// The item.
        item: ItemRef,
        /// What the shop said it is worth, when it said more than its offer.
        worth: Option<i64>,
        /// What the shop offered for it.
        offered: i64,
        /// The shop, as the line named it.
        shop: String,
        /// The kind of shop, by the line's shape.
        trade: Trade,
    },
    /// An item sold.
    Sold {
        /// The item.
        item: ItemRef,
        /// The silver paid.
        silver: i64,
        /// The shop, as the line named it.
        shop: String,
        /// The kind of shop, by the line's shape.
        trade: Trade,
    },
    /// A box left at the locksmith pool.
    PoolDropped {
        /// The box, as the hand held it.
        container: ItemRef,
        /// The tip recorded.
        tip: i64,
        /// The fee collected.
        fee: i64,
    },
    /// A box handed back from the locksmith pool, a new object.
    PoolReturned {
        /// The box, as the attendant named it.
        container: ItemRef,
    },
    /// A mote of gemstone dust gathered.
    DustFound {
        /// The creature searched or mugged last, when one was.
        creature: Option<ItemRef>,
    },
    /// A gemstone at someone's feet.
    GemstoneFound {
        /// The gemstone.
        item: ItemRef,
        /// Whose feet, when not this character's own.
        finder: Option<String>,
        /// The creature searched or mugged last, when one was.
        creature: Option<ItemRef>,
    },
    /// A legendary treasure heralded.
    LegendaryFound {
        /// Where, when it was another's: the place named, or nothing for
        /// a distant discovery. `None` when the discovery was this
        /// character's own.
        elsewhere: Option<Option<String>>,
        /// The creature searched or mugged last, when one was.
        creature: Option<ItemRef>,
    },
    /// A creature sent fleeing, never to be seen again: as good as
    /// searched.
    Fled {
        /// The creature.
        creature: ItemRef,
    },
    /// A bauble smashed: what was in it.
    BaubleSmashed {
        /// The bauble.
        bauble: ItemRef,
        /// What it held.
        items: Vec<ItemRef>,
    },
    /// A creature skinned: what it yielded.
    Skinned {
        /// The creature.
        creature: ItemRef,
        /// The skin, hide or part it yielded.
        yielded: ItemRef,
    },
    /// A creature skinned badly: what it would have yielded, ruined.
    SkinFailed {
        /// The creature.
        creature: ItemRef,
        /// What was ruined, as the line names it: `warg pelt`.
        ruined: String,
    },
    /// A loresong told an item's worth.
    Loresong {
        /// The item sung to.
        item: ItemRef,
        /// What it is worth, by the song.
        worth: i64,
        /// Its quality, as the song said it: `outstanding`.
        quality: String,
    },
    /// A purify song's outcome on a gem.
    Purified {
        /// The gem.
        item: ItemRef,
        /// What the song did.
        outcome: Purify,
    },
    /// A skin appraised by hand.
    SkinAppraised {
        /// The skin.
        item: ItemRef,
        /// Worth approximately.
        worth: i64,
        /// Its quality: `magnificent`.
        quality: String,
    },
    /// A bundle of skins appraised by hand, as a whole.
    BundleValued {
        /// The bundle.
        bundle: ItemRef,
        /// The total, approximately.
        worth: i64,
    },
    /// A skin put into a bundle: made into one with another, or added to
    /// one that was.
    Bundled {
        /// The skin.
        skin: ItemRef,
        /// The bundle it joined, when the line named it.
        bundle: Option<ItemRef>,
        /// The container the bundle is in, when the line named it.
        container: Option<ItemRef>,
    },
    /// The gem shop refused an item as too valuable today.
    Refused {
        /// The item offered.
        item: ItemRef,
        /// The shop, as the line named it.
        shop: String,
    },
    /// The pawnbroker called an item worthless.
    Worthless {
        /// The item offered.
        item: ItemRef,
        /// The shop, as the line named it.
        shop: String,
    },
    /// A whole container's contents sold at once, the silver for all of
    /// them together.
    SoldBulk {
        /// The container.
        container: ItemRef,
        /// The silver paid, when the line stated it.
        silver: Option<i64>,
        /// The shop, as the line named it.
        shop: String,
        /// The kind of shop.
        trade: Trade,
    },
    /// A wand duplicated: a second, almost identical, from the first.
    Duplicated {
        /// The wand gestured at.
        source: ItemRef,
    },
    /// An item handed to the Chronomage's agent for a discount on a ticket.
    Ransomed {
        /// The item.
        item: ItemRef,
        /// The silver off the next ticket.
        discount: i64,
    },
}

impl LootEvent {
    /// Whether it is a creature searched or skinned: the chunks a loot
    /// stream copies whole.
    #[must_use]
    pub const fn is_search_or_skin(&self) -> bool {
        matches!(self, Self::Searched { .. } | Self::Skinned { .. })
    }
}

/// The loot reader: events found and not yet taken, and what a chunk is in
/// the middle of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loot {
    events: Vec<LootEvent>,
    /// The item a shop was asked to appraise, until the shop answers.
    appraising: Option<ItemRef>,
    /// A box opened this chunk, by its container id: its contents are the
    /// event, at the chunk's end.
    opened: Option<ItemRef>,
    /// The last things the hands held that had an id, newest first: what a
    /// line naming a thing by its noun alone, once it has left the hand,
    /// means.
    held: Vec<ItemRef>,
    /// The creature searched, mugged or sent fleeing last: what a find the
    /// game does not name a creature for came off.
    last_creature: Option<ItemRef>,
    /// The item a shop was asked to buy, until the shop answers.
    offering: Option<ItemRef>,
    /// The item a loresong is being sung to, until its worth is told.
    singing: Option<ItemRef>,
    /// The gem a purify song is directed at, until the song ends.
    purifying: Option<ItemRef>,
    /// The wand gestured at, until the duplicate solidifies.
    gesturing: Option<ItemRef>,
}

/// How many things last held are remembered.
const HELD_KEPT: usize = 4;

/// The titles the game gives a box's container window.
const BOX_TITLES: [&str; 5] = ["Trunk", "Coffer", "Chest", "Strongbox", "Box"];

impl Loot {
    /// The events found since last taken, in order.
    pub fn take_events(&mut self) -> Vec<LootEvent> {
        std::mem::take(&mut self.events)
    }

    /// The events found and not yet taken.
    #[must_use]
    pub fn events(&self) -> &[LootEvent] {
        &self.events
    }

    /// The connection ended: an appraisal asked or a box opened and not
    /// yet answered is dropped; the events found are kept for their taker.
    pub(crate) fn lapse(&mut self) {
        self.appraising = None;
        self.opened = None;
    }

    /// A hand holds something: remembered, when the game gave its id.
    pub(crate) fn hand_holds(&mut self, id: Option<&str>, name: &str, noun: Option<&str>) {
        let (Some(id), Some(noun)) = (id, noun) else {
            return;
        };
        self.held.retain(|held| held.id != id);
        self.held.insert(
            0,
            ItemRef {
                id: id.to_owned(),
                name: name.to_owned(),
                noun: noun.to_owned(),
            },
        );
        self.held.truncate(HELD_KEPT);
    }

    /// A container window declared: a box's, when its title is a box's.
    pub(crate) fn container_declared(&mut self, id: &str, title: Option<&str>) {
        if let Some(title) = title
            && BOX_TITLES.contains(&title)
        {
            self.opened = Some(ItemRef {
                id: id.to_owned(),
                name: String::new(),
                noun: title.to_lowercase(),
            });
        }
    }

    /// A chunk closed, with `box_contents` answering what a container holds
    /// by its id.
    pub(crate) fn read_chunk(
        &mut self,
        chunk: &Chunk,
        box_contents: impl Fn(&str) -> Option<(Option<ItemRef>, Vec<ItemRef>)>,
    ) {
        let lines = chunk.lines();
        let mut at = 0;
        while at < lines.len() {
            let text = lines[at].text();
            let text = text.trim();
            if text.starts_with("You search the ") {
                at = self.search(lines, at);
                continue;
            }
            if text.starts_with("You boldly accost ") {
                at = self.mug(lines, at);
                continue;
            }
            self.read_line(&lines[at], text);
            at += 1;
        }
        if let Some(opened) = self.opened.take()
            && let Some((named, items)) = box_contents(&opened.id)
        {
            self.events.push(LootEvent::BoxOpened {
                container: named.unwrap_or(opened),
                items,
            });
        }
    }

    /// A search from its line at `at`: the event, and where the search's
    /// lines end.
    fn search(&mut self, lines: &[ChunkLine], at: usize) -> usize {
        let Some(creature) = first_object(&lines[at]) else {
            return at + 1;
        };
        let mut silver = None;
        let mut items = Vec::new();
        let mut next = at + 1;
        while next < lines.len() {
            let text = lines[next].text();
            let text = text.trim();
            if text.starts_with("You search the ") || text.starts_with("You boldly accost ") {
                break;
            }
            if let Some(n) = number_after(text, " had ")
                && text.contains(" silvers on ")
            {
                silver = Some(n);
            } else if (text.contains(" had ") || text.contains(" carried "))
                && text.ends_with(['!', '.'])
            {
                items.extend(
                    objects(&lines[next])
                        .filter(|item| item.id != creature.id)
                        .take(1),
                );
            }
            next += 1;
            if text.contains("had nothing else of value")
                || text.contains("had nothing of interest")
                || text.contains("didn't carry anything")
            {
                break;
            }
        }
        self.last_creature = Some(creature.clone());
        self.events.push(LootEvent::Searched {
            creature,
            silver,
            items,
        });
        next
    }

    /// A mug from its line at `at`: the event, and where the mug's lines
    /// end.
    fn mug(&mut self, lines: &[ChunkLine], at: usize) -> usize {
        let Some(creature) = first_object(&lines[at]) else {
            return at + 1;
        };
        let mut silver = None;
        let mut next = at + 1;
        let mut patted = false;
        while next < lines.len() {
            let text = lines[next].text();
            let text = text.trim();
            if text.starts_with("You search the ") || text.starts_with("You boldly accost ") {
                break;
            }
            if text.contains("for hidden valuables") {
                patted = true;
            }
            if let Some(n) = number_after(text, "pockets and discover ") {
                silver = Some(n);
            }
            next += 1;
            if text.contains("riches to the ground")
                || text.contains("riches to the floor")
                || text.contains("you don't find anything worth taking")
            {
                break;
            }
        }
        if patted {
            self.last_creature = Some(creature.clone());
            self.events.push(LootEvent::Mugged { creature, silver });
        }
        next
    }

    /// One line on its own: a box's coins, an appraisal asked and answered,
    /// a sale, a rare find.
    fn read_line(&mut self, line: &ChunkLine, text: &str) {
        if self.read_find(line, text) {
            return;
        }
        if self.read_trade(line, text) {
            return;
        }
        if text.starts_with("You skinned the ")
            && text.contains(", yielding ")
            && let [creature, yielded, ..] = objects(line).take(2).collect::<Vec<_>>().as_slice()
        {
            self.events.push(LootEvent::Skinned {
                creature: creature.clone(),
                yielded: yielded.clone(),
            });
        } else if (text.starts_with("You failed to skin ") || text.starts_with("You fail to skin "))
            && text.contains(" properly.")
            && let Some(creature) = first_object(line)
        {
            let ruined = text
                .split_once(" properly.")
                .map(|(_, rest)| rest.trim())
                .and_then(|rest| rest.strip_prefix("The "))
                .and_then(|rest| rest.strip_suffix(" is ruined."))
                .unwrap_or("")
                .to_owned();
            self.events.push(LootEvent::SkinFailed { creature, ruined });
        } else if let Some(n) = number_after(text, "You gather the remaining ")
            && text.contains(" coins from inside ")
            && let Some(container) = objects(line).find(|object| object.noun != "coins")
        {
            self.events.push(LootEvent::BoxCoins {
                container,
                silver: n,
            });
        } else if text.starts_with("You ask ") && text.contains(" to appraise ") {
            self.appraising = first_item(line);
        } else if let Some(offered) =
            number_after(text, "I will offer you ").or_else(|| number_after(text, "I'll give you "))
            && let Some(item) = self.appraising.take()
        {
            let shop = text
                .split_once(" takes the ")
                .map_or_else(|| first_object_name(line), |(shop, _)| shop.to_owned());
            let trade = if text.contains("inspects it carefully") {
                Trade::Gem
            } else {
                Trade::Pawn
            };
            self.events.push(LootEvent::Appraised {
                item,
                worth: number_after(text, "worth approximately "),
                offered,
                shop,
                trade,
            });
        } else if let Some((_, rest)) = text.split_once(" takes your ")
            && let Some(tip) = number_after(text, "Your tip of ")
            && text.contains(" fee has been collected")
            && let Some((noun, _)) = rest.split_once(" and says")
            && let Some(at) = self.held.iter().position(|held| held.noun == noun)
        {
            let container = self.held.remove(at);
            self.events.push(LootEvent::PoolDropped {
                container,
                tip,
                fee: number_after(text, "and the ").unwrap_or(0),
            });
        } else if text.contains("here's your ")
            && text.ends_with("back.\"")
            && let Some(container) = objects(line).last()
        {
            self.events.push(LootEvent::PoolReturned { container });
        } else if let Some((shop, _)) = text.split_once(" takes your ")
            && text.contains("glances at it briefly")
            && let Some(n) = number_after(text, "hands you ")
            && let Some(item) = first_item(line)
        {
            self.events.push(LootEvent::Sold {
                item,
                silver: n,
                shop: shop.to_owned(),
                trade: Trade::Pawn,
            });
        } else if let Some((shop, _)) = text.split_once(" takes the ")
            && text.contains(" for it.")
            && let Some(n) = number_after(text, "hands you ")
            && let Some(item) = first_item(line)
        {
            self.events.push(LootEvent::Sold {
                item,
                silver: n,
                shop: shop.to_owned(),
                trade: Trade::Gem,
            });
        }
    }

    /// The value lines some characters produce, and the shops' other
    /// answers: a loresong, a purify, a skin or bundle appraised by hand,
    /// a skin bundled, the furrier's sale, a refusal, a container sold
    /// whole, a duplicate, a ring given up. Whether `text` was one.
    #[allow(clippy::too_many_lines)]
    fn read_trade(&mut self, line: &ChunkLine, text: &str) -> bool {
        if text.starts_with("You ask ") && text.contains(" would like to buy ") {
            self.offering = first_item(line);
        } else if text.starts_with("As you sing, you feel a faint resonating vibration from the ")
            && text.contains(" in your hand")
        {
            self.singing = first_item(line);
        } else if text.contains("In your best estimation, it's worth about ")
            && let Some(worth) = number_after(text, "it's worth about ")
            && let Some(item) = self.singing.take()
        {
            self.events.push(LootEvent::Loresong {
                item,
                worth,
                quality: between(text, "and is of ", " quality").to_owned(),
            });
        } else if text.starts_with("You sing a melody, directing the sound of your voice at ") {
            self.purifying = first_item(line);
        } else if text.starts_with("In response to your voice, the ")
            && text.contains("glows luminously")
            && let Some(item) = self.purifying.clone()
        {
            self.events.push(LootEvent::Purified {
                item,
                outcome: Purify::Improved,
            });
        } else if text.contains("you sense that it cannot be purified any further")
            && let Some(item) = self.purifying.clone()
        {
            self.events.push(LootEvent::Purified {
                item,
                outcome: Purify::Perfect,
            });
        } else if text.starts_with("Your focused voice causes the ")
            && text.contains(" to shatter")
            && let Some(item) = first_item(line).or_else(|| self.purifying.take())
        {
            self.purifying = None;
            self.events.push(LootEvent::Purified {
                item,
                outcome: Purify::Shattered,
            });
        } else if text.starts_with("When the song ends, you notice ") {
            self.purifying = None;
        } else if text.starts_with("You turn the ")
            && text.contains("meticulously inspecting for flaws")
            && let Some(worth) = number_after(text, "worth approximately ")
            && let Some(item) = first_item(line)
        {
            self.events.push(LootEvent::SkinAppraised {
                item,
                worth,
                quality: between(text, " is of ", " quality").to_owned(),
            });
        } else if text.starts_with("You estimate that the total value of your ")
            && let Some(worth) = number_after(text, "is approximately ")
            && let Some(bundle) = first_item(line)
        {
            self.events.push(LootEvent::BundleValued { bundle, worth });
        } else if text.starts_with("As you place your ")
            && text.contains(" into a neat bundle")
            && let [skin, container, ..] = objects(line).take(2).collect::<Vec<_>>().as_slice()
        {
            self.events.push(LootEvent::Bundled {
                skin: skin.clone(),
                bundle: None,
                container: Some(container.clone()),
            });
        } else if text.starts_with("You carefully add your ")
            && text.contains(" to your bundle of ")
        {
            let things: Vec<ItemRef> = objects(line).take(3).collect();
            if let Some(skin) = things.first() {
                self.events.push(LootEvent::Bundled {
                    skin: skin.clone(),
                    bundle: things.get(1).cloned(),
                    container: things.get(2).cloned(),
                });
            }
        } else if text.starts_with("You carefully arrange your two ")
            && text.contains(" into a neat bundle")
            && let Some(skin) = first_item(line)
        {
            self.events.push(LootEvent::Bundled {
                skin,
                bundle: None,
                container: None,
            });
        } else if let Some((shop, _)) = text.split_once(" takes the ")
            && (text.contains("gives it a careful glance, then pays you ")
                || text.contains("scrutinizes it carefully, then ")
                || text.contains("appraises it minutely, then "))
            && let Some(n) = number_after(text, "you ")
            && let Some(item) = first_item(line)
        {
            self.offering = None;
            self.events.push(LootEvent::Sold {
                item,
                silver: n,
                shop: shop.to_owned(),
                trade: Trade::Furrier,
            });
        } else if let Some((shop, _)) = text.split_once(" says, \"Sorry, ")
            && text.contains("not buying anything this valuable")
            && let Some(item) = self.offering.take().or_else(|| self.appraising.take())
        {
            self.events.push(LootEvent::Refused {
                item,
                shop: shop.to_owned(),
            });
        } else if let Some((shop, _)) = text.split_once(" says, \"That's basically worthless here")
            && let Some(item) = self.offering.take().or_else(|| self.appraising.take())
        {
            self.events.push(LootEvent::Worthless {
                item,
                shop: shop.to_owned(),
            });
        } else if let Some((shop, _)) = text.split_once(" takes the ")
            && text.contains("inspects the contents carefully")
            && text.contains("hands it back to you")
            && let Some(container) = first_item(line)
        {
            let trade = if text.contains("removes the gems") {
                Trade::Gem
            } else {
                Trade::Furrier
            };
            self.events.push(LootEvent::SoldBulk {
                container,
                silver: number_after(text, "along with "),
                shop: shop.to_owned(),
                trade,
            });
        } else if text.starts_with("You gesture at ") {
            self.gesturing = first_item(line);
        } else if text.starts_with("The glow fades from both objects and they solidify")
            && let Some(source) = self.gesturing.take()
        {
            self.events.push(LootEvent::Duplicated { source });
        } else if text.contains(" gleefully snatches ")
            && text.contains(" from your outreached hand")
            && let Some(discount) = number_after(text, "I'll charge you ")
            && let Some(item) = first_item(line)
        {
            self.events.push(LootEvent::Ransomed { item, discount });
        } else {
            return false;
        }
        true
    }
}

/// The words of `text` between `after` and `before`, or nothing.
fn between<'a>(text: &'a str, after: &str, before: &str) -> &'a str {
    text.split_once(after)
        .and_then(|(_, rest)| rest.split_once(before))
        .map_or("", |(found, _)| found.trim())
}

impl Loot {
    /// A rare find's line: dust, a gemstone, a legendary treasure, a
    /// creature fled, a bauble smashed. Whether `text` was one.
    fn read_find(&mut self, line: &ChunkLine, text: &str) -> bool {
        let creature = self.last_creature.clone();
        if text
            .to_ascii_lowercase()
            .starts_with("you notice a scintillating mote of gemstone dust")
        {
            self.events.push(LootEvent::DustFound { creature });
        } else if text.contains("A glint of light catches your eye, and you notice ")
            && let Some((_, feet)) = text.rsplit_once(" at ")
            && let Some(item) = first_item(line)
        {
            let finder = feet
                .strip_suffix(" **")
                .unwrap_or(feet)
                .trim_end_matches('!')
                .strip_suffix("'s feet")
                .map(str::to_owned);
            self.events.push(LootEvent::GemstoneFound {
                item,
                finder,
                creature,
            });
        } else if text.contains("heralding your discovery of a legendary treasure") {
            self.events.push(LootEvent::LegendaryFound {
                elsewhere: None,
                creature,
            });
        } else if text.contains("heralding the discovery of a legendary treasure")
            || text.contains("heralding the distant discovery of a legendary treasure")
        {
            let place = text
                .split_once(" across the sky over ")
                .and_then(|(_, rest)| rest.split_once(", heralding"))
                .map(|(place, _)| place.to_owned());
            self.events.push(LootEvent::LegendaryFound {
                elsewhere: Some(place),
                creature,
            });
        } else if text
            .contains("turns and runs screaming into the distance, never to be seen again")
            && let Some(creature) = first_object(line)
        {
            self.last_creature = Some(creature.clone());
            self.events.push(LootEvent::Fled { creature });
        } else if text.starts_with("In a breathtaking display of destruction, you smash ")
            && let Some(bauble) = first_item(line)
        {
            let items = objects(line)
                .filter(|item| item.id != bauble.id && !item.id.starts_with('-'))
                .collect();
            self.events.push(LootEvent::BaubleSmashed { bauble, items });
        } else {
            return false;
        }
        true
    }
}

/// A box's listing as the inventory keeps it, by the box's container id,
/// less the header that names the box itself: what a box opened holds.
pub(crate) fn listing(
    inventory: &super::inventory::Inventory,
    id: &str,
) -> Option<(Option<ItemRef>, Vec<ItemRef>)> {
    let container = inventory.container(id)?;
    let items = container
        .items
        .iter()
        .map(|it| ItemRef {
            id: it.id.clone(),
            name: it.text.clone(),
            noun: it.noun.clone(),
        })
        .collect();
    Some((None, items))
}

/// The first thing a line links that is a thing, not a person: a person's
/// id is negative, a thing's is not.
fn first_item(line: &ChunkLine) -> Option<ItemRef> {
    objects(line).find(|object| !object.id.starts_with('-'))
}

/// The objects a line links, in order, each once.
fn objects(line: &ChunkLine) -> impl Iterator<Item = ItemRef> + '_ {
    let mut seen: Vec<String> = Vec::new();
    line.runs.runs.iter().filter_map(move |run| {
        let anchor = run.link.as_ref()?;
        let LinkKind::Exist { id, noun } = &anchor.kind else {
            return None;
        };
        if seen.contains(id) {
            return None;
        }
        seen.push(id.clone());
        Some(ItemRef {
            id: id.clone(),
            name: anchor.text.clone(),
            noun: noun.clone(),
        })
    })
}

/// The first object a line links.
fn first_object(line: &ChunkLine) -> Option<ItemRef> {
    objects(line).next()
}

/// The first object's name, or nothing.
fn first_object_name(line: &ChunkLine) -> String {
    first_object(line)
        .map(|object| object.name)
        .unwrap_or_default()
}

/// The whole number right after `marker` in `text`, commas allowed.
fn number_after(text: &str, marker: &str) -> Option<i64> {
    let at = text.find(marker)? + marker.len();
    let rest = text.get(at..)?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != ',')
        .unwrap_or(rest.len());
    let digits: String = rest.get(..end)?.chars().filter(|c| *c != ',').collect();
    digits.parse().ok()
}

impl super::GameState {
    /// A hand frame read: what it holds, remembered for the loot lines that
    /// name a thing by its noun once it has left the hand.
    pub(super) fn loot_holds(&mut self, hand: &super::hands::Hand) {
        if let super::hands::Hand::Holding { id, noun, name } = hand {
            self.loot.hand_holds(id.as_deref(), name, noun.as_deref());
        }
    }
}

#[cfg(test)]
mod tests {
    use hydra_protocol::frame::{Link, Style};
    use hydra_protocol::runs::{Run, Runs};

    use super::*;

    /// A line from pieces: plain text, or `[id noun]text` as a link.
    fn line(pieces: &[&str]) -> ChunkLine {
        let runs = pieces
            .iter()
            .map(|piece| {
                if let Some(rest) = piece.strip_prefix('[')
                    && let Some((head, text)) = rest.split_once(']')
                    && let Some((id, noun)) = head.split_once(' ')
                {
                    Run {
                        text: text.to_owned(),
                        style: Style::default(),
                        link: Some(Link {
                            kind: LinkKind::Exist {
                                id: id.to_owned(),
                                noun: noun.to_owned(),
                            },
                            text: text.to_owned(),
                            coord: None,
                        }),
                        inner_link: None,
                    }
                } else {
                    Run {
                        text: (*piece).to_owned(),
                        style: Style::default(),
                        link: None,
                        inner_link: None,
                    }
                }
            })
            .collect();
        ChunkLine {
            runs: Runs { runs },
        }
    }

    fn chunk(lines: Vec<ChunkLine>) -> Chunk {
        let mut chunk = Chunk::default();
        for line in lines {
            chunk.push_line(line);
        }
        chunk
    }

    fn item(id: &str, name: &str, noun: &str) -> ItemRef {
        ItemRef {
            id: id.to_owned(),
            name: name.to_owned(),
            noun: noun.to_owned(),
        }
    }

    fn read(lines: Vec<ChunkLine>) -> Vec<LootEvent> {
        let mut loot = Loot::default();
        loot.read_chunk(&chunk(lines), |_| None);
        loot.take_events()
    }

    #[test]
    fn a_search_names_the_creature_its_silver_and_its_items() {
        let events = read(vec![
            line(&[
                "You search the ",
                "[892673796 berserker]gigas berserker",
                ".",
            ]),
            line(&[
                "You discard the ",
                "[892673796 berserker]berserker's",
                " useless equipment.",
            ]),
            line(&[
                "[892673796 berserker]She",
                " had 563 silvers on ",
                "[892673796 berserker]her",
                ".",
            ]),
            line(&[
                "[892673796 berserker]She",
                " had a ",
                "[892682691 ruby]flickering snowfire ruby",
                " on ",
                "[892673796 berserker]her",
                "!",
            ]),
            line(&[
                "Interesting, ",
                "[892673796 berserker]she",
                " carried ",
                "[892682692 boots]some dashing samite boots",
                " on ",
                "[892673796 berserker]her",
                ".",
            ]),
            line(&["[892673796 berserker]She", " had nothing else of value."]),
            line(&[
                "Violet-tinged shadows writhe around a tattooed gigas berserker's corpse as it succumbs to decay.",
            ]),
        ]);
        assert_eq!(
            events,
            vec![LootEvent::Searched {
                creature: item("892673796", "gigas berserker", "berserker"),
                silver: Some(563),
                items: vec![
                    item("892682691", "flickering snowfire ruby", "ruby"),
                    item("892682692", "some dashing samite boots", "boots"),
                ],
            }]
        );
    }

    #[test]
    fn a_search_that_found_nothing_is_still_a_search() {
        let events = read(vec![
            line(&[
                "You search the ",
                "[1 mastodon]armored battle mastodon",
                ".",
            ]),
            line(&["[1 mastodon]It", " didn't carry any silver."]),
            line(&["[1 mastodon]It", " had nothing of interest."]),
        ]);
        assert_eq!(
            events,
            vec![LootEvent::Searched {
                creature: item("1", "armored battle mastodon", "mastodon"),
                silver: None,
                items: vec![],
            }]
        );
    }

    #[test]
    fn a_mug_is_the_pockets_rifled() {
        let events = read(vec![
            line(&[
                "You boldly accost ",
                "[7 shield-maiden]a brawny gigas shield-maiden",
                ", your attack masking your larcenous intent!",
            ]),
            line(&["You attempt to jab a brawny gigas shield-maiden!"]),
            line(&[
                "Taking advantage of the scuffle, you roughly pat the gigas shield-maiden down for hidden valuables!",
            ]),
            line(&["You rifle her pockets and discover 311 silvers!"]),
            line(&["Your hasty search scatters the gigas shield-maiden's riches to the ground!"]),
            line(&["Roundtime: 3 sec."]),
        ]);
        assert_eq!(
            events,
            vec![LootEvent::Mugged {
                creature: item("7", "a brawny gigas shield-maiden", "shield-maiden"),
                silver: Some(311),
            }]
        );
        let nothing = read(vec![
            line(&[
                "You boldly accost ",
                "[7 skald]a grim gigas skald",
                ", your attack masking your larcenous intent!",
            ]),
            line(&[
                "Taking advantage of the scuffle, you roughly pat the gigas skald down for hidden valuables!",
            ]),
            line(&["In your hasty search, you don't find anything worth taking."]),
        ]);
        assert_eq!(
            nothing,
            vec![LootEvent::Mugged {
                creature: item("7", "a grim gigas skald", "skald"),
                silver: None,
            }]
        );
        // An accost that never got to the patting is an attack, not a mug.
        assert!(
            read(vec![
                line(&[
                    "You boldly accost ",
                    "[7 warg]a niveous giant warg",
                    ", your attack masking your larcenous intent!"
                ]),
                line(&["You attempt to jab a niveous giant warg!"]),
                line(&["  A close miss!"]),
            ])
            .is_empty()
        );
    }

    #[test]
    fn a_box_s_coins_and_its_contents() {
        let events = read(vec![line(&[
            "You gather the remaining 1,576 ",
            "[517651953 coins]coins",
            " from inside your ",
            "[517651949 strongbox]maoral strongbox",
            ".",
        ])]);
        assert_eq!(
            events,
            vec![LootEvent::BoxCoins {
                container: item("517651949", "maoral strongbox", "strongbox"),
                silver: 1576,
            }]
        );
        let mut loot = Loot::default();
        loot.container_declared("687814376", Some("Trunk"));
        loot.container_declared("1", Some("My Cloak"));
        loot.read_chunk(&chunk(vec![]), |id| {
            (id == "687814376").then(|| {
                (
                    Some(item("687814376", "trunk", "trunk")),
                    vec![item("687814389", "miniature sorcerer figurine", "figurine")],
                )
            })
        });
        assert_eq!(
            loot.take_events(),
            vec![LootEvent::BoxOpened {
                container: item("687814376", "trunk", "trunk"),
                items: vec![item("687814389", "miniature sorcerer figurine", "figurine")],
            }]
        );
    }

    #[test]
    fn an_appraisal_asked_and_answered_both_ways() {
        let events = read(vec![
            line(&[
                "You ask ",
                "[-309885 Cendadric]Cendadric",
                " to appraise ",
                "[687782529 greaves]some embossed spiked veil iron leg greaves",
                ".",
            ]),
            line(&[
                "[-309885 Cendadric]Cendadric",
                " turns the ",
                "[687782529 greaves]greaves",
                " over in his hands a few times.",
            ]),
            line(&[
                "[-309885 Cendadric]He",
                " nods, eyeing the ",
                "[687782529 greaves]veil iron leg greaves",
                " with appreciation.  \"This is quite a fine item, worth approximately 36,042 silvers.  However, since that is out of my price range, I will offer you 25,000 silvers for it.\"",
            ]),
            line(&[
                "You ask ",
                "[-309885 Cendadric]Cendadric",
                " to appraise ",
                "[2 statue]a small statue",
                ".",
            ]),
            line(&[
                "[-309885 Cendadric]He",
                " smiles broadly and nods.  \"Not a bad little find there, Nisugi.  I'll give you 1,021 for this if you'd like.\"",
            ]),
        ]);
        assert_eq!(
            events,
            vec![
                LootEvent::Appraised {
                    item: item(
                        "687782529",
                        "some embossed spiked veil iron leg greaves",
                        "greaves"
                    ),
                    worth: Some(36_042),
                    offered: 25_000,
                    shop: "He".to_owned(),
                    trade: Trade::Pawn,
                },
                LootEvent::Appraised {
                    item: item("2", "a small statue", "statue"),
                    worth: None,
                    offered: 1021,
                    shop: "He".to_owned(),
                    trade: Trade::Pawn,
                },
            ]
        );
    }

    #[test]
    fn a_box_dropped_at_the_pool_is_the_one_the_hand_held() {
        let mut loot = Loot::default();
        loot.hand_holds(Some("7"), "lacquered steel box", Some("box"));
        loot.hand_holds(None, "something unnamed", None);
        loot.read_chunk(
            &chunk(vec![line(&[
                "The ",
                "[204093 attendant]attendant",
                " takes your box and says, \"Your tip of 300 silvers has been recorded, and the 2,684 silver fee has been collected.  We'll get someone on that right away.\"",
            ])]),
            |_| None,
        );
        assert_eq!(
            loot.take_events(),
            vec![LootEvent::PoolDropped {
                container: item("7", "lacquered steel box", "box"),
                tip: 300,
                fee: 2684,
            }]
        );
    }

    #[test]
    fn a_box_handed_back_is_the_line_s_link() {
        let events = read(vec![line(&[
            "The ",
            "[204093 attendant]attendant",
            " says, \"Alright, here's your ",
            "[250156992 chest]brass chest",
            " back.\"",
        ])]);
        assert_eq!(
            events,
            vec![LootEvent::PoolReturned {
                container: item("250156992", "brass chest", "chest"),
            }]
        );
    }

    #[test]
    fn a_sale_names_the_item_sold() {
        let events = read(vec![
            line(&[
                "[-309885 Cendadric]Cendadric",
                " takes your ",
                "[3 statue]small statue",
                ", glances at it briefly, then hands you 1,021 silver coins.",
            ]),
            line(&[
                "The jeweler ",
                "[-5 Etaenia]Etaenia",
                " takes the ",
                "[4 ingot]gold ingot",
                ", gives it a careful examination and hands you 4,500 silver for it.",
            ]),
        ]);
        assert_eq!(
            events,
            vec![
                LootEvent::Sold {
                    item: item("3", "small statue", "statue"),
                    silver: 1021,
                    shop: "Cendadric".to_owned(),
                    trade: Trade::Pawn,
                },
                LootEvent::Sold {
                    item: item("4", "gold ingot", "ingot"),
                    silver: 4500,
                    shop: "The jeweler Etaenia".to_owned(),
                    trade: Trade::Gem,
                },
            ]
        );
    }

    #[test]
    fn dust_and_a_gemstone_come_off_the_creature_searched_last() {
        let events = read(vec![
            line(&["You search the ", "[9 warg]giant warg", "."]),
            line(&["[9 warg]It", " had nothing of interest."]),
            line(&[
                "You notice a scintillating mote of Gemstone Dust on the ground and gather it quickly.",
            ]),
            line(&[
                " ** A glint of light catches your eye, and you notice a ",
                "[12 geode]rough crystalline geode",
                " at your feet! **",
            ]),
            line(&[
                " ** A glint of light catches your eye, and you notice a ",
                "[13 jewel]pear-cut golden jewel striped in laje inclusions",
                " at Nisugi's feet! **",
            ]),
        ]);
        let warg = Some(item("9", "giant warg", "warg"));
        assert_eq!(
            events,
            vec![
                LootEvent::Searched {
                    creature: item("9", "giant warg", "warg"),
                    silver: None,
                    items: vec![],
                },
                LootEvent::DustFound {
                    creature: warg.clone(),
                },
                LootEvent::GemstoneFound {
                    item: item("12", "rough crystalline geode", "geode"),
                    finder: None,
                    creature: warg.clone(),
                },
                LootEvent::GemstoneFound {
                    item: item(
                        "13",
                        "pear-cut golden jewel striped in laje inclusions",
                        "jewel"
                    ),
                    finder: Some("Nisugi".to_owned()),
                    creature: warg,
                },
            ]
        );
    }

    #[test]
    fn a_legendary_treasure_is_your_own_or_heralded_elsewhere() {
        let events = read(vec![
            line(&[
                "The ",
                "[9 berserker]gigas berserker",
                " turns and runs screaming into the distance, never to be seen again.",
            ]),
            line(&[
                "A prismatic display of color tints the air around you and arcs away, heralding your discovery of a legendary treasure!",
            ]),
            line(&[
                "*** A prismatic display of color arcs across the sky over the Hinterwilds, heralding the discovery of a legendary treasure! ***",
            ]),
            line(&[
                "*** A refracted display of prismatic color tints the air around you, heralding the distant discovery of a legendary treasure! ***",
            ]),
        ]);
        let berserker = item("9", "gigas berserker", "berserker");
        assert_eq!(
            events,
            vec![
                LootEvent::Fled {
                    creature: berserker.clone(),
                },
                LootEvent::LegendaryFound {
                    elsewhere: None,
                    creature: Some(berserker.clone()),
                },
                LootEvent::LegendaryFound {
                    elsewhere: Some(Some("the Hinterwilds".to_owned())),
                    creature: Some(berserker.clone()),
                },
                LootEvent::LegendaryFound {
                    elsewhere: Some(None),
                    creature: Some(berserker),
                },
            ]
        );
    }

    #[test]
    fn a_bauble_smashed_is_what_came_out_of_it() {
        let events = read(vec![line(&[
            "In a breathtaking display of destruction, you smash the ",
            "[5 bauble]a vibrant golden bauble",
            " to pieces.  Confetti flies everywhere!  You think you hear the sound of a trumpet fanfare.  In the confetti-strewn remnants, you discover ",
            "[6 vial]a tiny pink vial",
            "!",
        ])]);
        assert_eq!(
            events,
            vec![LootEvent::BaubleSmashed {
                bauble: item("5", "a vibrant golden bauble", "bauble"),
                items: vec![item("6", "a tiny pink vial", "vial")],
            }]
        );
    }

    #[test]
    fn a_loresong_tells_the_worth_of_the_gem_in_hand() {
        let events = read(vec![
            line(&[
                "As you sing, you feel a faint resonating vibration from the ",
                "[11 snowdrop]niveous snowdrop",
                " in your hand, and you learn something about it...",
            ]),
            line(&[
                "This is a small item, under a pound.  In your best estimation, it's worth about 5,750 silvers, and is of above average quality.",
            ]),
        ]);
        assert_eq!(
            events,
            vec![LootEvent::Loresong {
                item: item("11", "niveous snowdrop", "snowdrop"),
                worth: 5_750,
                quality: "above average".to_owned(),
            }]
        );
    }

    #[test]
    fn a_purify_song_improves_perfects_or_shatters() {
        let events = read(vec![
            line(&[
                "You sing a melody, directing the sound of your voice at ",
                "[12 amber]a piece of blood amber",
                ".",
            ]),
            line(&[
                "In response to your voice, the blood amber glows luminously, its crystalline structure reforming as the gem becomes more perfect.",
            ]),
            line(&[
                "When the song ends, you notice the blood amber sparkles a little more and is void of some natural imperfections.",
            ]),
            line(&[
                "You sing a melody, directing the sound of your voice at ",
                "[12 amber]a piece of blood amber",
                ".",
            ]),
            line(&[
                "As the gem resonates in response to your voice, you sense that it cannot be purified any further.",
            ]),
            line(&[
                "You sing a melody, directing the sound of your voice at ",
                "[13 heliodor]a vibrant titian heliodor",
                ".",
            ]),
            line(&[
                "Your focused voice causes the ",
                "[13 heliodor]titian heliodor",
                " to shatter into thousands of fragments!",
            ]),
        ]);
        let amber = item("12", "a piece of blood amber", "amber");
        assert_eq!(
            events,
            vec![
                LootEvent::Purified {
                    item: amber.clone(),
                    outcome: Purify::Improved,
                },
                LootEvent::Purified {
                    item: amber,
                    outcome: Purify::Perfect,
                },
                LootEvent::Purified {
                    item: item("13", "titian heliodor", "heliodor"),
                    outcome: Purify::Shattered,
                },
            ]
        );
    }

    #[test]
    fn skins_appraised_bundled_and_sold_to_the_furrier() {
        let events = read(vec![
            line(&[
                "You turn the ",
                "[21 plume]valravn plume",
                " over in your hands, meticulously inspecting for flaws.  You estimate that the ",
                "[21 plume]valravn plume",
                " is of magnificent quality and worth approximately 2,100 silvers!",
            ]),
            line(&[
                "As you place your ",
                "[21 plume]valravn plume",
                " inside your ",
                "[30 shroud]plumille shroud",
                ", you notice another plume inside the shroud and carefully arrange the two valravn plumes into a neat bundle.",
            ]),
            line(&[
                "You carefully add your ",
                "[22 plume]valravn plume",
                " to your bundle of ",
                "[31 plumes]valravn plumes",
                " inside your ",
                "[30 shroud]plumille shroud",
                ".",
            ]),
            line(&[
                "You estimate that the total value of your ",
                "[31 plumes]valravn plumes",
                " is approximately 6,300 silvers.",
            ]),
            line(&[
                "You ask ",
                "[-5 Ragnoz]Ragnoz",
                " if he would like to buy ",
                "[23 hide]a darkened triton hide",
                ".",
            ]),
            line(&[
                "[-5 Ragnoz]Ragnoz",
                " takes the ",
                "[23 hide]triton hide",
                ", gives it a careful glance, then pays you 1,450 silvers.",
            ]),
        ]);
        assert_eq!(
            events,
            vec![
                LootEvent::SkinAppraised {
                    item: item("21", "valravn plume", "plume"),
                    worth: 2_100,
                    quality: "magnificent".to_owned(),
                },
                LootEvent::Bundled {
                    skin: item("21", "valravn plume", "plume"),
                    bundle: None,
                    container: Some(item("30", "plumille shroud", "shroud")),
                },
                LootEvent::Bundled {
                    skin: item("22", "valravn plume", "plume"),
                    bundle: Some(item("31", "valravn plumes", "plumes")),
                    container: Some(item("30", "plumille shroud", "shroud")),
                },
                LootEvent::BundleValued {
                    bundle: item("31", "valravn plumes", "plumes"),
                    worth: 6_300,
                },
                LootEvent::Sold {
                    item: item("23", "triton hide", "hide"),
                    silver: 1_450,
                    shop: "Ragnoz".to_owned(),
                    trade: Trade::Furrier,
                },
            ]
        );
    }

    #[test]
    fn a_shop_s_other_answers_a_duplicate_and_a_ring_given_up() {
        let events = read(vec![
            line(&[
                "You ask ",
                "[-6 Kahlyr]Kahlyr",
                " if she would like to buy ",
                "[41 sapphire]a faceted wyrm's heart sapphire",
                ".",
            ]),
            line(&[
                "The jeweler ",
                "[-6 Kahlyr]Kahlyr",
                " says, \"Sorry, Nisugi, I'm not buying anything this valuable today.  Maybe tomorrow.\"",
            ]),
            line(&[
                "You ask ",
                "[-7 Walsor]Walsor Gryhm",
                " if he would like to buy ",
                "[42 cloth]a wrapped swaddling cloth",
                ".",
            ]),
            line(&[
                "[-7 Walsor]Walsor Gryhm",
                " says, \"That's basically worthless here, Nisugi.  Maybe you can find a buyer somewhere in town, but I doubt it.\"",
            ]),
            line(&[
                "The jeweler ",
                "[-6 Kahlyr]Kahlyr",
                " takes the ",
                "[43 pack]spidersilk pack",
                ", inspects the contents carefully, and removes the gems she is interested in.  She hands it back to you along with 12,400 silver.",
            ]),
            line(&["You gesture at ", "[44 wand]a white starstone wand", "."]),
            line(&[
                "The glow fades from both objects and they solidify, looking almost identical to the original, and feeling a little lighter.",
            ]),
            line(&[
                "A lithe female agent gleefully snatches ",
                "[45 ring]a wide gold ring",
                " from your outreached hand and exclaims, \"My employers will be most pleased to have this back in their possession.  In return I'll charge you 500 silvers less for your next travel ticket.\"",
            ]),
        ]);
        assert_eq!(
            events,
            vec![
                LootEvent::Refused {
                    item: item("41", "a faceted wyrm's heart sapphire", "sapphire"),
                    shop: "The jeweler Kahlyr".to_owned(),
                },
                LootEvent::Worthless {
                    item: item("42", "a wrapped swaddling cloth", "cloth"),
                    shop: "Walsor Gryhm".to_owned(),
                },
                LootEvent::SoldBulk {
                    container: item("43", "spidersilk pack", "pack"),
                    silver: Some(12_400),
                    shop: "The jeweler Kahlyr".to_owned(),
                    trade: Trade::Gem,
                },
                LootEvent::Duplicated {
                    source: item("44", "a white starstone wand", "wand"),
                },
                LootEvent::Ransomed {
                    item: item("45", "a wide gold ring", "ring"),
                    discount: 500,
                },
            ]
        );
    }

    #[test]
    fn a_skin_that_failed_names_the_creature_and_what_was_ruined() {
        let events = read(vec![line(&[
            "You failed to skin ",
            "[875048660 warg]a niveous giant warg",
            " properly.  The warg pelt is ruined.",
        ])]);
        assert_eq!(
            events,
            vec![LootEvent::SkinFailed {
                creature: item("875048660", "a niveous giant warg", "warg"),
                ruined: "warg pelt".to_owned(),
            }]
        );
    }

    #[test]
    fn a_skin_names_the_creature_and_what_it_yielded() {
        let events = read(vec![line(&[
            "You skinned the ",
            "[875048652 undansormr]boreal undansormr",
            ", yielding a ",
            "[875058517 scales]handful of undansormr scales",
            ".",
        ])]);
        assert_eq!(
            events,
            vec![LootEvent::Skinned {
                creature: item("875048652", "boreal undansormr", "undansormr"),
                yielded: item("875058517", "handful of undansormr scales", "scales"),
            }]
        );
        assert!(events[0].is_search_or_skin());
    }
}
