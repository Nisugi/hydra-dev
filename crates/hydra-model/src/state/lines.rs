//! Text frames into lines, and lines into the prompt-bounded chunk.
//!
//! # A frame is not a line
//!
//! The parser gives one text frame per markup boundary, and marks the last
//! frame of each wire line with `ends_line`. An enhanced `info` stat line is
//! five frames, the bold value and bonus among them. A reader needs the whole
//! line with its bold runs, so the frames are gathered per stream until one
//! ends the line.
//!
//! # The prompt closes a command's output
//!
//! Every main-window line until the next `<prompt>` is one chunk: a command's
//! report (`info`, `skills`), a combat exchange, a bank statement is read
//! once it is whole, from the chunk the prompt closes. Lines are routed to
//! the chunk, the stream buffers and the readers that must see them as they
//! arrive in `streams.rs`.

use std::collections::BTreeMap;

use hydra_protocol::frame::TextFrame;
use hydra_protocol::runs::Runs;

/// The line each stream has under way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Unfinished(BTreeMap<String, Runs>);

impl Unfinished {
    /// Add one frame; the whole line when this frame ends it.
    pub(crate) fn push(&mut self, text: &TextFrame) -> Option<Runs> {
        let line = self.0.entry(text.stream.clone()).or_default();
        line.runs.push(text.as_run());
        text.ends_line.then(|| std::mem::take(line))
    }

    /// Drop one stream's line under way: the game cleared that stream.
    pub(crate) fn clear_stream(&mut self, stream: &str) {
        self.0.remove(stream);
    }

    /// Drop every line under way.
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

/// One finished main-window line: its runs, with what a reader asks of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChunkLine {
    /// The line's runs, in wire order.
    pub runs: Runs,
}

impl ChunkLine {
    /// A line of plain text, no markup: for a test, or a reader handed text.
    #[must_use]
    pub fn plain(text: &str) -> Self {
        Self {
            runs: Runs {
                runs: vec![hydra_protocol::runs::Run {
                    text: text.to_owned(),
                    style: hydra_protocol::frame::Style::default(),
                    link: None,
                    inner_link: None,
                }],
            },
        }
    }

    /// The line as plain text.
    #[must_use]
    pub fn text(&self) -> String {
        self.runs.plain()
    }

    /// The text of the line's bold runs, in order: the wire's mark on an
    /// enhanced value in `info` and `skills`, and on a creature's name.
    #[must_use]
    pub fn bold_refs(&self) -> Vec<&str> {
        self.runs
            .runs
            .iter()
            .filter(|run| run.style.bold_depth > 0)
            .map(|run| run.text.as_str())
            .collect()
    }

    /// The text of every bold run, owned.
    #[must_use]
    pub fn bold(&self) -> Vec<String> {
        self.runs.bold_fragments()
    }

    /// Every link on the line, in order.
    pub fn links(&self) -> impl Iterator<Item = &hydra_protocol::frame::Link> {
        self.runs.links()
    }

    /// Every game object the line names, in order.
    pub fn objects(&self) -> impl Iterator<Item = &hydra_protocol::frame::Link> {
        self.runs.objects()
    }

    /// Whether someone said this line: its first words carry the `speech` or
    /// `whisper` preset. A player can say anything, so what is spoken is not
    /// read as the game's own account of a creature.
    #[must_use]
    pub fn is_spoken(&self) -> bool {
        self.runs
            .runs
            .iter()
            .find(|run| !run.text.trim().is_empty())
            .and_then(|run| run.style.preset.as_deref())
            .is_some_and(|preset| matches!(preset.trim(), "speech" | "whisper"))
    }
}

/// The most lines a chunk keeps. A command's report is far shorter; a long
/// stretch with no prompt keeps its last lines, not all of them.
pub const MAX_CHUNK_LINES: usize = 200;

/// The main-window lines since the last prompt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chunk {
    lines: Vec<ChunkLine>,
    /// Lines dropped past [`MAX_CHUNK_LINES`]: the chunk is not whole.
    dropped: usize,
}

impl Chunk {
    /// The lines, oldest first.
    #[must_use]
    pub fn lines(&self) -> &[ChunkLine] {
        &self.lines
    }

    /// How many lines were dropped to keep it within [`MAX_CHUNK_LINES`].
    #[must_use]
    pub const fn dropped(&self) -> usize {
        self.dropped
    }

    /// Whether lines were dropped: a reader of a long report sees its tail.
    #[must_use]
    pub const fn is_truncated(&self) -> bool {
        self.dropped > 0
    }

    /// Add a line, dropping the oldest past [`MAX_CHUNK_LINES`].
    pub fn push_line(&mut self, line: ChunkLine) {
        if self.lines.len() >= MAX_CHUNK_LINES {
            self.lines.remove(0);
            self.dropped = self.dropped.saturating_add(1);
        }
        self.lines.push(line);
    }
}

impl super::GameState {
    /// How many lines the open chunk holds: a test's view of what the next
    /// prompt will close.
    #[must_use]
    pub fn open_chunk_len(&self) -> usize {
        self.chunk.lines().len()
    }

    /// The open chunk, read-only: what a line carries before its prompt.
    #[must_use]
    pub const fn open_chunk(&self) -> &Chunk {
        &self.chunk
    }

    /// A prompt closed the chunk: every reader takes what it recognises.
    ///
    /// For combat: parse, apply to the creatures, then publish.
    pub(super) fn close_chunk(&mut self) {
        let chunk = std::mem::take(&mut self.chunk);
        let at = self.game_time;
        let mut facts = if chunk.lines().is_empty() {
            // A chunk of nothing but an injury image still ends a nerve
            // rank's chunk (`character/nerves.rs`); one with lines reads it
            // in `Character::read_chunk`, which has them.
            self.character.consume_nerves(&[]);
            super::combat::ChunkFacts {
                at,
                ..Default::default()
            }
        } else {
            // An `info` report in this chunk is judged by whether the spell
            // that falsifies it is up now.
            self.character.shrouded = self.shroud_is_up();
            self.character.read_chunk(&chunk);
            let texts: Vec<String> = chunk.lines().iter().map(ChunkLine::text).collect();
            for (line, text) in chunk.lines().iter().zip(&texts) {
                self.read_chunk_line(line, text, at);
            }
            self.bank.read_lines(chunk.lines(), &texts);
            self.ship_chunk(&texts);
            self.note_incidents(super::incident::classify(&chunk));
            self.kits.read_chunk(&chunk);
            self.order_menu.read_chunk(&chunk);
            // A box opened this chunk: its listing, as the inventory keeps it.
            let inventory = &self.inventory;
            self.loot
                .read_chunk(&chunk, |id| super::loot::listing(inventory, id));
            // Counted on its own: its patterns' matching keeps memory.
            hydra_mem::part(hydra_mem::Part::Combat, || {
                self.combat.in_room(self.room.id.as_deref());
                self.combat.parse_chunk(&chunk, at)
            })
        };
        self.ship.prompted();
        // Counted before the chunk's kills land: what its flares could reach.
        facts.room_targets = self.creatures.targets().count();
        // The gemstones go with the first chunk after they move; the worn
        // list likewise.
        let generation = self.character.gemstones.generation;
        if generation != self.gemstones_published {
            self.gemstones_published = generation;
            facts.gemstones = Some(std::sync::Arc::new(self.character.gemstones.clone()));
        }
        if self.worn.generation != self.worn_published
            && let Some(items) = self.worn.items()
        {
            self.worn_published = self.worn.generation;
            facts.worn = Some(std::sync::Arc::new(items.to_vec()));
        }
        // The effects up go with the first chunk after the set changes. The
        // bark shows no bar while up, so it is listed from its lines.
        let mut effects = self.effects.snapshot();
        if self.bark_up {
            effects.push(super::effects::ActiveEffect {
                category: "Active Spells".to_owned(),
                id: "605".to_owned(),
                text: "Barkskin".to_owned(),
            });
        }
        if self.effects_published.as_deref() != Some(&effects) {
            let effects = std::sync::Arc::new(effects);
            self.effects_published = Some(std::sync::Arc::clone(&effects));
            facts.effects = Some(effects);
        }
        // Every creature is named as its record names it, by id: a line
        // that shortens the name (the thorns' block says "the giant warg"
        // of a niveous giant warg) must not make a second creature of it.
        for ev in &mut facts.events {
            if let Some(actor) = &mut ev.attacker {
                self.creatures.rename_actor(actor);
            }
            if let super::combat::event::EventTarget::Creature(actor) = &mut ev.target {
                self.creatures.rename_actor(actor);
            }
            for flare in &mut ev.flares {
                if let Some(actor) = &mut flare.attacker {
                    self.creatures.rename_actor(actor);
                }
                if let Some(actor) = &mut flare.target {
                    self.creatures.rename_actor(actor);
                }
            }
        }
        // Our swings are stamped with the hands as the chunk closed: the
        // tags come with every change, so a swap lands before the swing
        // after it.
        let held = super::combat::event::Held {
            right: held_item(&self.right_hand),
            left: held_item(&self.left_hand),
        };
        // A creature's attack is stamped with the barriers up as it came.
        let barriers = super::combat::event::Barriers {
            thorns: self.spell_is_up("Wall of Thorns"),
            bark: self.bark_up,
        };
        // The game rolls nothing against the dead: a creature's attack
        // while we lie dead has no result of ours, and any roll under it
        // is a living companion's.
        let dead = self.status.dead();
        for ev in &mut facts.events {
            if ev.inbound {
                ev.barriers = Some(barriers);
                if dead && ev.outcomes.is_empty() && ev.hits.is_empty() {
                    ev.outcomes.push(crate::OutcomeKind::AlreadyDead);
                    ev.resolutions.clear();
                }
            } else {
                ev.hands = Some(held.clone());
            }
        }
        self.creatures.apply_chunk(&mut facts, at);
        self.combat.publish(facts);
    }

    /// One closed line, for the readers that take a line at a time.
    fn read_chunk_line(&mut self, line: &ChunkLine, text: &str, at: Option<u32>) {
        // The bounty task and the guild's answers.
        self.bounty.read_line(text);
        // Barkskin, from the line that forms it to the one that ends it:
        // worn off, crumbled on an absorb, or never there.
        let text_trim = text.trim();
        if text_trim == BARK_FORMS {
            self.bark_up = true;
        } else if text_trim == BARK_FAILS
            || text_trim == BARK_WEARS_OFF
            || text_trim.ends_with(BARK_CRUMBLES)
        {
            self.bark_up = false;
        }
        // Experience absorbed at once, and the brooch rubbed for it.
        self.character.experience.read_line(text);
        // The character's own stun, in rounds.
        self.read_stun(text, at);
        // The six statuses that arrive only as prose, never as an indicator.
        if let Some((affliction, active)) = super::afflictions::classify(text) {
            self.status.set(affliction.id(), active);
        }
        // A maneuver ready again, or refused while it cools.
        if let Some(name) = super::maneuvers::ready_line(text) {
            self.maneuvers.note_ready(name);
        }
        if let Some(name) = super::maneuvers::cooldown_refusal(text) {
            self.maneuvers.note_cooling(name, at);
        }
        // A spell laid on the room, there still, or ended.
        self.read_room_spell(text, at);
        // A creature the feed showed leaving, read off the link and the `<d>`.
        self.creatures.read_departure(line);
        // A spell that locks its recipients out, stamped with this prompt.
        if let Some(now) = at
            && let Some(landing) = crate::spells::cooldown_landing(text)
        {
            self.record_cooldown(&landing, now);
        }
        // A timer effect the game never lists, up or down by its message
        // alone: kept among the buffs by its number, as a dialog would.
        match crate::spells::timer_change(text) {
            Some(crate::spells::TimerChange::Up { spell, name, secs }) => {
                let effect = super::effects::Effect {
                    category: "Buffs".to_owned(),
                    text: name,
                    ends_at: None,
                    percent: 100,
                };
                self.effects
                    .insert_by_message(spell.to_string(), effect, secs, at);
            }
            Some(crate::spells::TimerChange::Down { spell }) => {
                self.effects.remove(&spell.to_string());
            }
            None => {}
        }
        // The stow and ready lists.
        if let Some(event) = super::containers::classify_text(line, text) {
            self.containers.apply(&event);
        }
    }
}

/// A hand as a swing's record keeps it: the item when holding one.
fn held_item(hand: &super::hands::Hand) -> Option<super::combat::event::HeldItem> {
    match hand {
        super::hands::Hand::Holding { id, name, .. } => Some(super::combat::event::HeldItem {
            id: id.as_deref().and_then(|id| id.parse().ok()),
            name: name.clone(),
        }),
        super::hands::Hand::Unknown | super::hands::Hand::Empty => None,
    }
}

/// Barkskin formed.
const BARK_FORMS: &str = "A knobby layer of bark swiftly forms on you.";
/// Barkskin failed to form.
const BARK_FAILS: &str = "A knobby layer of bark begins to form on you, but rapidly crumbles away.";
/// Barkskin wore off.
const BARK_WEARS_OFF: &str =
    "The knobby layer of bark on you creaks and twists briefly before disintegrating.";
/// The bark absorbed and crumbled: gone.
const BARK_CRUMBLES: &str = "The bark crackles as it crumbles to dust.";
