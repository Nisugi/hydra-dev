//! The character: what the game says of the one playing.

pub mod blocks;
pub mod body;
pub mod currency;
pub mod enhancive;
pub mod enhancive_items;
pub mod experience;
pub mod gemstones;
pub mod identity;
pub mod injured;
pub mod nerves;
pub mod profile;
pub mod psm;
pub mod shadow;
pub mod skills;
pub mod snapshot;
pub mod spellsong;
pub mod stance;
pub mod standing;
pub mod stats;
pub mod vocabulary;

use std::collections::{BTreeMap, BTreeSet};

use experience::{Encumbrance, Experience};

use super::lines::Chunk;

/// How badly one body part is hurt.
///
/// Wound and scar are **separate tracks**: a scar is what a healed wound
/// leaves, so a part can be scarred and unwounded at once. Rank 0 is
/// healthy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Injury {
    /// `Injury1`..`Injury3` -> 1..3. Zero when unhurt.
    pub wound: u8,
    /// `Scar1`..`Scar3` -> 1..3. Zero when unscarred.
    pub scar: u8,
}

impl Injury {
    /// Whether this part is hurt or scarred at all.
    #[must_use]
    pub const fn is_hurt(self) -> bool {
        self.wound > 0 || self.scar > 0
    }
}

/// What the game says of the character.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Character {
    /// `pbarStance`'s `text=`, as the game wrote it: `defensive (100%)`.
    pub stance: Option<String>,
    /// `pbarStance`'s `value=`: the percent of stance given to defense. Any
    /// percent: a game event can leave it off a round ten (`defensive (99%)`).
    pub stance_percent: Option<u32>,
    /// Experience, from the `expr` dialog and the `experience` report.
    pub experience: Experience,
    /// Encumbrance, from the `encum` dialog.
    pub encumbrance: Encumbrance,
    /// Injuries by body part id (`head`, `leftArm`, `nsys`, ...), from the
    /// `injuries` dialog.
    ///
    /// **Only hurt parts are present.** A healthy part is removed rather than
    /// stored as zero, so `is_empty()` answers "is this character unhurt"
    /// without a scan, and iterating gives exactly what a display should show.
    pub injuries: BTreeMap<String, Injury>,
    /// Parts explicitly observed in this connection, one bit per
    /// [`body::ALL_PARTS`] entry: an empty injury map alone cannot prove a
    /// healthy body.
    pub observed_body_parts: u16,
    /// What the injury window shows ([`body::InjuryMode`]); `None` until said.
    pub injury_mode: Option<body::InjuryMode>,
    /// The nerves' last rank and whether it is known to be a wound or a scar
    /// ([`nerves`]).
    pub nerves: nerves::Nerves,
    /// The ten statistics, from `info`; absent until a report carried them.
    pub stats: BTreeMap<stats::StatKind, stats::Stat>,
    /// What `profile` shows.
    pub profile: profile::Profile,
    /// Race, profession, gender, age, and the account's tier.
    pub identity: stats::Identity,
    /// Which groups of facts a report has taught since they were last taken:
    /// what the character store saves.
    taught: BTreeSet<snapshot::Group>,
    /// The character's name, from the login burst.
    pub name: Option<String>,
    /// `<playerID>`.
    pub player_id: Option<String>,
    /// The game instance, from `<settingsInfo instance=>`.
    pub instance: Option<String>,
    /// The game code, from `<app game=>`.
    pub game_code: Option<String>,
    /// The skills table, from `skills`.
    pub skills: skills::SkillSet,
    /// The PSM tables.
    pub psms: psm::PsmSet,
    /// Enhancive totals.
    pub enhancives: enhancive::EnhanciveTotals,
    /// The enhancive items held and worn, and whether their benefits are
    /// on. Boxed: the state is copied whole for every window and page, and
    /// a list is read rarely.
    pub enhancive_items: Box<enhancive_items::EnhanciveItems>,
    /// Silver, notes and the event currencies.
    pub currency: currency::Currency,
    /// Society, citizenship, warcries, resources, shadow essence.
    pub standing: standing::Standing,
    /// The gemstones collected and equipped, from `gem list all` and the
    /// equip answers.
    pub gemstones: gemstones::Gemstones,
    /// Whether Shroud of Deception (spell 1212) is believed up, set from the
    /// active spells as each chunk is read. While it is, an `info` report's
    /// identity is refused: the spell falsifies it, and a stored lie is
    /// permanent. The numbers are kept regardless.
    pub shrouded: bool,
}

impl Character {
    /// The stance as a typed value, when one has been reported: from
    /// `text=`, which names it, else from the percent.
    #[must_use]
    pub fn stance_typed(&self) -> Option<stance::Stance> {
        if let Some(text) = self.stance.as_deref()
            && let Some((stance, _)) = stance::Stance::parse_bar_text(text)
        {
            return Some(stance);
        }
        self.stance_percent.and_then(stance::Stance::from_percent)
    }

    /// A `<progressBar>` of the `expr` or `encum` dialog; `false` for any
    /// other.
    pub(super) fn apply_bar(&mut self, bar: &hydra_protocol::frame::ProgressBar) -> bool {
        match bar.dialog.as_deref() {
            Some("expr") => self.experience.apply_bar(bar),
            Some("encum") => self.encumbrance.apply_bar(bar),
            _ => false,
        }
    }

    /// A `<label>` of the `expr` or `encum` dialog.
    pub(super) fn apply_label(&mut self, dialog: &str, id: &str, value: &str) {
        match dialog {
            "expr" => self.experience.apply_label(id, value),
            "encum" => self.encumbrance.apply_label(id, value),
            _ => {}
        }
    }

    /// A closed chunk: every report it holds.
    pub(crate) fn read_chunk(&mut self, chunk: &Chunk) {
        if let Some(report) = blocks::InfoReport::read(chunk) {
            self.apply_info(&report);
            self.taught.insert(snapshot::Group::Stats);
            // Refused while shrouded, so nothing was taught.
            if !self.shrouded {
                self.taught.insert(snapshot::Group::Identity);
            }
        }
        // `profile`'s own output arrives in the main window like every other
        // report.
        let lines: Vec<String> = chunk.lines().iter().map(|l| l.runs.plain()).collect();
        if self.profile.read_lines(&lines, self.name.as_deref()) {
            self.absorb_profile();
        }
        if self.consume_standing(chunk) {
            self.taught.insert(snapshot::Group::Standing);
        }
        if self.currency.absorb_chunk(chunk) {
            self.taught.insert(snapshot::Group::Currency);
        }
        self.consume_psms(chunk);
        self.consume_skills(chunk);
        self.consume_enhancives(&lines);
        self.consume_enhancive_items(chunk.lines());
        if self.gemstones.read_chunk(chunk.lines()) {
            self.taught.insert(snapshot::Group::Gemstones);
        }
        self.experience.read_report(chunk.lines());
        self.consume_nerves(&lines);
    }

    /// For a reconnect. Everything here is about the character, and a
    /// character does not change while logged off, so it is kept: wounds do
    /// not heal or appear while out of the world. The profile is re-read, and
    /// the next `profile` restates it; the injury window's mode and which
    /// parts were seen are this connection's, and its login burst re-sends
    /// them.
    ///
    /// Every field named, so a new one is a compile error here and whoever
    /// adds it decides which side it belongs on.
    pub(super) fn invalidate_for_reconnect(&mut self) {
        let Self {
            stance,
            stance_percent,
            experience,
            encumbrance,
            injuries,
            observed_body_parts,
            injury_mode,
            nerves,
            stats,
            profile,
            identity,
            taught,
            name,
            player_id,
            instance,
            game_code,
            skills,
            psms,
            enhancives,
            enhancive_items,
            currency,
            standing,
            gemstones,
            shrouded,
        } = self;
        // A refusal to believe whose evidence is gone: cleared, the worst is
        // one `info` believed before the effects catch up; kept, every
        // identity after would be refused on an effect nobody re-observed.
        *shrouded = false;
        profile.clear();
        *observed_body_parts = 0;
        *injury_mode = None;
        let _ = (
            stance,
            stance_percent,
            experience,
            encumbrance,
            injuries,
            nerves,
            stats,
            identity,
            taught,
            name,
            player_id,
            instance,
            game_code,
            skills,
            psms,
            enhancives,
            enhancive_items,
            currency,
            standing,
            gemstones,
        );
    }

    /// Fold an `<image>` from the `injuries` dialog.
    ///
    /// `name` equal to `id` means the part is whole; `Injury<n>` and `Scar<n>`
    /// are the severities, `Nsys<n>` the nerves' rank ([`nerves`]).
    ///
    /// # A part can carry a wound AND a scar
    ///
    /// An injury is a wound of rank 1, 2 or 3. An empath heals it outright;
    /// a herb heals it one rank and leaves a scar of the rank that was
    /// healed. So: R2W, then R1W and R2S, then R0W and R2S, then R1S, then
    /// healthy.
    ///
    /// `Injury<n>` sets the wound alone, and `Scar<n>` sets `wound = 0` plus
    /// the scar. A scar
    /// image means the wound is gone; a wound image says nothing about the
    /// scar, so the last-known scar is kept under it ([`body::apply_image`]).
    pub(super) fn apply_injury_image(&mut self, part: &str, name: &str) {
        body::apply_image(self, part, name);
    }

    /// The groups taught since the last call, for the character store.
    #[must_use]
    pub fn take_taught(&mut self) -> Vec<snapshot::Group> {
        std::mem::take(&mut self.taught).into_iter().collect()
    }

    /// The single lines that teach the character's standing: society,
    /// citizenship, the urchins, warcries, resources, covert arts, shadow
    /// essence. `true` when anything changed.
    fn consume_standing(&mut self, chunk: &Chunk) -> bool {
        let mut warcries = BTreeSet::new();
        let mut saw_warcry_report = false;
        let mut changed = false;

        for line in chunk.lines() {
            let text = line.text();

            if let Some(event) = standing::society_line(&text) {
                changed |= self.standing.apply_society(event);
            }
            if let Some(town) = standing::citizenship_line(&text) {
                let town = Some(town);
                changed |= self.standing.citizenship != town;
                self.standing.citizenship = town;
            }
            if let Some(access) = standing::urchin_line(&text) {
                let until = standing::urchin_until(&text);
                changed |= self.standing.urchin_access != Some(access)
                    || self.standing.urchin_until != until;
                self.standing.urchin_access = Some(access);
                self.standing.urchin_until = until;
            }
            if let Some(warcry) = standing::warcry_line(&text) {
                saw_warcry_report = true;
                if let Some(warcry) = warcry {
                    warcries.insert(warcry);
                }
            }
            if let Some(amounts) = standing::resource_line(&text) {
                changed |= self.standing.resources != Some(amounts);
                self.standing.resources = Some(amounts);
            }
            if let Some((kind, amount)) = standing::suffused_line(&text) {
                changed |= self.standing.resource_type != Some(kind)
                    || self.standing.suffused != Some(amount);
                self.standing.resource_type = Some(kind);
                self.standing.suffused = Some(amount);
            }
            if let Some(charges) = standing::covert_arts_line(&text) {
                changed |= self.standing.covert_arts_charges != Some(charges);
                self.standing.covert_arts_charges = Some(charges);
            }
            if let Some(said) = shadow::line(&text) {
                let level = self
                    .experience
                    .level
                    .as_deref()
                    .and_then(|label| label.split_whitespace().last()?.parse::<u16>().ok());
                let skills = &self.skills;
                let ranks = |kind| skills.ranks(kind).unwrap_or(0);
                changed |= self.standing.apply_shadow(said, |mana| {
                    shadow::essences_for(
                        mana,
                        level.unwrap_or(0),
                        ranks(skills::SkillKind::ElementalManaControl),
                        ranks(skills::SkillKind::SpiritManaControl),
                    )
                });
            }
        }

        if saw_warcry_report {
            changed |= self.standing.set_warcries(warcries);
        }
        changed
    }

    /// Fold an `info` report: every stat line, and who the character is.
    pub fn apply_info(&mut self, report: &blocks::InfoReport) {
        for (kind, line, bolded) in &report.stats {
            let slot = self.stats.entry(*kind).or_default();
            *slot = blocks::InfoReport::merge_into(line, *bolded, *slot);
        }
        if self.shrouded {
            return;
        }
        let identity = &report.identity;
        if identity.race.is_some() {
            self.identity.race.clone_from(&identity.race);
        }
        if identity.profession.is_some() {
            self.identity.profession.clone_from(&identity.profession);
        }
        if identity.gender.is_some() {
            self.identity.gender.clone_from(&identity.gender);
        }
        if identity.age.is_some() {
            self.identity.age = identity.age;
        }
    }
}
