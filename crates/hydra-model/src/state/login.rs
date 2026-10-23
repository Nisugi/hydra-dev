//! A login built from what this state knows, as of now: what a reader of the
//! game's stream who starts late is told.
//!
//! That reader is the player's own Lich, switched on mid-session. It knows
//! only what it reads, and it missed the login. The login blob's contents are
//! known, so it can be built in the moment with accurate information: the
//! character as this state has it now, in the tags a login would have told
//! it with, and in the order Lich needs them: the game's code before the
//! character's name (Lich keys the character's folder on both), the room's
//! number before its parts, the prompt last.
//!
//! What it tells is what Lich keeps and a script reads: vitals, spell, hands,
//! indicators, stance, mind, encumbrance, injuries, compass; and also who and
//! where the character is, the room's parts, the effects, the timers, and
//! what it wears.
//!
//! **What it cannot tell**, because this state does not keep it: the room's
//! styled name (`style id='roomName'`; the title says the same), a
//! creature's status flags (`crtrStatus`), the nervous system's rank, and the
//! target list, which the game sends again with every round.
//!
//! Each tag is written by `hydra_protocol::write`, so nothing here spells
//! markup but tag and attribute names; and what it writes, this model reads
//! back to what it was written from (the tests).

use hydra_protocol::write::{element, empty, escape, runs};
use std::fmt::Write as _;

use super::GameState;
use super::hands::Hand;

/// The indicators a late-starting Lich is told, as the game spells them,
/// each told whether lit or not.
const INDICATORS: [&str; 13] = [
    "IconBLEEDING",
    "IconPOISONED",
    "IconDISEASED",
    "IconSTANDING",
    "IconKNEELING",
    "IconSITTING",
    "IconPRONE",
    "IconSTUNNED",
    "IconHIDDEN",
    "IconINVISIBLE",
    "IconDEAD",
    "IconWEBBED",
    "IconJOINED",
];

impl GameState {
    /// The login this state would be told by, as of now: the tags a reader
    /// of the game's stream, starting now, needs to know what this state
    /// knows. Empty until the game has named the character, since a login
    /// that says nothing of who is no login.
    #[must_use]
    pub fn login(&self) -> String {
        let Some(name) = &self.character.name else {
            return String::new();
        };
        let now = self.game_time_now();
        let mut login = String::new();
        if let Some(id) = &self.character.player_id {
            login.push_str(&empty("playerID", &[("id", id)]));
        }
        if let Some(code) = &self.character.game_code {
            login.push_str(&empty("settingsInfo", &[("instance", code)]));
        }
        let game = self.character.instance.as_deref().unwrap_or_default();
        login.push_str(&empty("app", &[("char", name), ("game", game)]));
        login.push('\n');
        self.tell_gauges(&mut login);
        self.tell_self(&mut login);
        self.tell_room(&mut login);
        self.tell_effects(&mut login, now);
        self.tell_worn(&mut login);
        self.tell_reserve(&mut login);
        self.tell_containers(&mut login);
        self.tell_bounty(&mut login);
        self.tell_society(&mut login);
        self.tell_targets(&mut login);
        if let Some(now) = now {
            for (tag, ends) in [
                ("roundTime", self.roundtime_ends),
                ("castTime", self.cast_time_ends),
            ] {
                if let Some(ends) = ends.filter(|ends| *ends > now) {
                    login.push_str(&empty(tag, &[("value", &ends.to_string())]));
                }
            }
            let prompt = self.prompt.as_deref().unwrap_or(">");
            login.push_str(&element(
                "prompt",
                &[("time", &now.to_string())],
                &escape(prompt),
            ));
            login.push('\n');
        }
        login
    }

    /// The vitals, stance, mind, experience and encumbrance, each in the
    /// dialog it comes in.
    fn tell_gauges(&self, login: &mut String) {
        let vitals: String = self
            .vitals
            .iter()
            .map(|(id, vital)| {
                let value = vital.percent.to_string();
                match vital.amount() {
                    Some((current, max)) => {
                        let text = format!("{id} {current}/{max}");
                        empty(
                            "progressBar",
                            &[("id", id), ("value", &value), ("text", &text)],
                        )
                    }
                    None => empty("progressBar", &[("id", id), ("value", &value)]),
                }
            })
            .collect();
        dialog(login, "minivitals", &vitals);
        let character = &self.character;
        let bar = |id: &str, percent: Option<u32>, text: Option<&String>| {
            percent.map_or_else(String::new, |percent| {
                let value = percent.to_string();
                let text = text.map_or("", String::as_str);
                empty(
                    "progressBar",
                    &[("id", id), ("value", &value), ("text", text)],
                )
            })
        };
        let label = |id: &str, value: Option<&String>| {
            value.map_or_else(String::new, |value| {
                empty("label", &[("id", id), ("value", value)])
            })
        };
        dialog(
            login,
            "stance",
            &bar(
                "pbarStance",
                character.stance_percent,
                character.stance.as_ref(),
            ),
        );
        let experience = &character.experience;
        dialog(
            login,
            "expr",
            &[
                label("yourLvl", experience.level.as_ref()),
                bar(
                    "mindState",
                    experience.mind_percent,
                    experience.mind_state.as_ref(),
                ),
                bar(
                    "nextLvlPB",
                    experience.next_level_percent,
                    experience.next_level.as_ref(),
                ),
            ]
            .concat(),
        );
        dialog(
            login,
            "encum",
            &[
                bar(
                    "encumlevel",
                    character.encumbrance.percent,
                    character.encumbrance.level.as_ref(),
                ),
                label("encumblurb", character.encumbrance.detail.as_ref()),
            ]
            .concat(),
        );
    }

    /// The indicators, the prepared spell, the hands, the injuries.
    fn tell_self(&self, login: &mut String) {
        for id in INDICATORS {
            let visible = if self.status.get(id) { "y" } else { "n" };
            login.push_str(&empty("indicator", &[("id", id), ("visible", visible)]));
        }
        if let Some(spell) = &self.prepared {
            let attrs: Vec<(&str, &str)> = self
                .prepared_id
                .as_deref()
                .map(|id| ("exist", id))
                .into_iter()
                .collect();
            login.push_str(&element("spell", &attrs, &escape(spell)));
        }
        for (tag, hand) in [("left", &self.left_hand), ("right", &self.right_hand)] {
            match hand {
                Hand::Unknown => {}
                Hand::Empty => login.push_str(&element(tag, &[], "Empty")),
                Hand::Holding { id, noun, name } => {
                    let mut attrs = Vec::new();
                    if let Some(id) = id {
                        attrs.push(("exist", id.as_str()));
                    }
                    if let Some(noun) = noun {
                        attrs.push(("noun", noun.as_str()));
                    }
                    login.push_str(&element(tag, &attrs, &escape(name)));
                }
            }
        }
        login.push('\n');
        // Each part the model knows of, as the injury window shows it: whole,
        // or its scar and then its wound, since a wound image leaves the scar
        // under it known (`character/body.rs`). The nervous system as the
        // window gives it, a rank without its kind (`character/nerves.rs`).
        let mut images = String::new();
        for part in super::character::body::ALL_PARTS {
            let injury = self
                .character
                .injuries
                .get(part)
                .copied()
                .unwrap_or_default();
            if !injury.is_hurt() {
                images.push_str(&empty("image", &[("id", part), ("name", part)]));
            } else if part == "nsys" {
                let rank = match self.character.nerves.rank {
                    0 => injury.wound.max(injury.scar),
                    rank => rank,
                };
                let name = format!("Nsys{rank}");
                images.push_str(&empty("image", &[("id", part), ("name", &name)]));
            } else {
                if injury.scar > 0 {
                    let name = format!("Scar{}", injury.scar);
                    images.push_str(&empty("image", &[("id", part), ("name", &name)]));
                }
                if injury.wound > 0 {
                    let name = format!("Injury{}", injury.wound);
                    images.push_str(&empty("image", &[("id", part), ("name", &name)]));
                }
            }
        }
        dialog(login, "injuries", &images);
    }

    /// The room: its number, its name, its parts, its exits, its codes.
    fn tell_room(&self, login: &mut String) {
        let room = &self.room;
        let Some(id) = &room.id else {
            return;
        };
        login.push_str(&empty("nav", &[("rm", id)]));
        if let Some(title) = &room.title {
            let subtitle = format!(" - {title}");
            for window in ["main", "room"] {
                login.push_str(&empty(
                    "streamWindow",
                    &[("id", window), ("subtitle", &subtitle)],
                ));
            }
        }
        login.push_str(&empty("clearStream", &[("id", "room")]));
        login.push_str(&empty("pushStream", &[("id", "room")]));
        for (id, body) in room.components() {
            login.push_str(&element("component", &[("id", id)], &runs(body)));
            login.push('\n');
        }
        login.push_str(&empty("popStream", &[("id", "room")]));
        if let Some(exits) = &room.exits {
            let dirs: String = exits
                .iter()
                .map(|dir| empty("dir", &[("value", dir)]))
                .collect();
            login.push_str(&element("compass", &[], &dirs));
        }
        if let Some(meta) = &room.meta {
            // The tag as the wire had it, every attribute, so nothing the
            // game said about the room is lost in the rebuild.
            let attrs: Vec<(&str, &str)> = meta
                .attrs
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str()))
                .collect();
            login.push_str(&empty("roommeta", &attrs));
        }
        login.push('\n');
    }

    /// Each effects dialog the game has sent, emptied and told again: each
    /// effect with the time it has left, or `Indefinite`.
    fn tell_effects(&self, login: &mut String, now: Option<u32>) {
        for category in crate::effects::EFFECT_DIALOGS {
            if !self.effects.saw_category(category) {
                continue;
            }
            let bars: String = self
                .effects
                .in_category(category)
                .map(|(id, effect)| {
                    let left = now
                        .and_then(|now| self.effects.remaining(id, now))
                        .map_or_else(|| "Indefinite".to_owned(), clock);
                    empty(
                        "progressBar",
                        &[
                            ("id", id),
                            ("value", &effect.percent.to_string()),
                            ("text", &effect.text),
                            ("time", &left),
                        ],
                    )
                })
                .collect();
            login.push_str(&element(
                "dialogData",
                &[("id", category), ("clear", "t")],
                &bars,
            ));
            login.push('\n');
        }
    }

    /// The society stream as the game last said it: a Lich reads the
    /// society's task from it. Nothing when it has not.
    fn tell_society(&self, login: &mut String) {
        told_stream(login, SOCIETY, &self.society_said);
    }

    /// What the wandolier holds in reserve, as the `reserve` stream lists
    /// it, a slot a line in order. Nothing until a list was read.
    fn tell_reserve(&self, login: &mut String) {
        let Some(items) = self.reserve.items() else {
            return;
        };
        let stream = super::worn::RESERVE;
        login.push_str(&empty("clearStream", &[("id", stream)]));
        login.push_str(&empty("pushStream", &[("id", stream)]));
        login.push_str("You have the following items reserved for combat:");
        login.push('\n');
        for (at, item) in items.iter().enumerate() {
            let _ = write!(login, "  Slot {}: ", at + 1);
            login.push_str(&element(
                "a",
                &[("exist", &item.id), ("noun", &item.noun)],
                &escape(&item.text),
            ));
            login.push('\n');
        }
        login.push_str(&empty("popStream", &[]));
        login.push('\n');
    }

    /// Each container the session knows and what is in it, as the game
    /// declares and fills one: a Lich keeps them as its containers, the
    /// prompt after committing them.
    fn tell_containers(&self, login: &mut String) {
        for (id, container) in self.inventory.containers() {
            let target = container.target.as_ref().map(|target| format!("#{target}"));
            let mut attrs = vec![("id", id)];
            if let Some(title) = &container.title {
                attrs.push(("title", title.as_str()));
            }
            if let Some(target) = &target {
                attrs.push(("target", target.as_str()));
            }
            login.push_str(&empty("container", &attrs));
            login.push_str(&empty("clearContainer", &[("id", id)]));
            for item in &container.items {
                let mut line = String::from(" ");
                if let Some(before) = &item.before {
                    line.push_str(&escape(before));
                    line.push(' ');
                }
                line.push_str(&element(
                    "a",
                    &[("exist", &item.id), ("noun", &item.noun)],
                    &escape(&item.text),
                ));
                if let Some(after) = &item.after {
                    line.push(' ');
                    line.push_str(&escape(after));
                }
                login.push_str(&element("inv", &[("id", id)], &line));
            }
            login.push('\n');
        }
    }

    /// What the game says can be attacked, as its target dropdown says it:
    /// the current one first, else `target help`. A Lich reads its targets
    /// from the ids. Nothing until the game has said.
    fn tell_targets(&self, login: &mut String) {
        if !self.targeting.is_stated() {
            return;
        }
        let ids = self.targeting.ids();
        let mut values: Vec<String> = Vec::new();
        if self.targeting.current().is_none() {
            values.push("target help".to_owned());
        }
        values.extend(ids.iter().map(|id| format!("#{id}")));
        let value = self.targeting.name().unwrap_or("none");
        let names: Vec<&str> = ids
            .iter()
            .map(|id| {
                let id = id.to_string();
                self.room
                    .creatures
                    .iter()
                    .find(|creature| creature.id == id)
                    .map_or("", |creature| creature.text.as_str())
            })
            .collect();
        let content_text = if self.targeting.current().is_none() {
            std::iter::once("none")
                .chain(names)
                .collect::<Vec<_>>()
                .join(",")
        } else {
            names.join(",")
        };
        let dropdown = empty(
            "dropDownBox",
            &[
                ("id", "dDBTarget"),
                ("value", value),
                ("cmd", "target %dDBTarget%"),
                ("content_text", &content_text),
                ("content_value", &values.join(",")),
            ],
        );
        dialog(login, "combat", &dropdown);
    }

    /// The bounty stream as the game last said it, framed as it frames it:
    /// a Lich reads the task from these words. Nothing when it has not.
    fn tell_bounty(&self, login: &mut String) {
        told_stream(login, super::bounty::STREAM, self.bounty.stream_lines());
    }

    /// What the character wears, as the `inv` stream lists it.
    fn tell_worn(&self, login: &mut String) {
        let Some(items) = self.worn.items() else {
            return;
        };
        login.push_str(&empty("clearStream", &[("id", "inv")]));
        login.push_str(&empty("pushStream", &[("id", "inv")]));
        login.push_str("Your worn items are:\n");
        for item in items {
            login.push_str("  ");
            login.push_str(&element(
                "a",
                &[("exist", &item.id), ("noun", &item.noun)],
                &escape(&item.text),
            ));
            login.push('\n');
        }
        login.push_str(&empty("popStream", &[]));
        login.push('\n');
    }
}

/// The society stream's id.
pub const SOCIETY: &str = "society";

/// The stream `id` told again with `said`, its lines as the game said
/// them, framed as the game frames it: cleared, pushed, a line break,
/// each line, popped. Nothing when nothing was said.
fn told_stream(login: &mut String, id: &str, said: &[String]) {
    if said.is_empty() {
        return;
    }
    login.push_str(&empty("clearStream", &[("id", id)]));
    login.push_str(&empty("pushStream", &[("id", id)]));
    login.push('\n');
    for line in said {
        login.push_str(&escape(line));
        login.push('\n');
    }
    login.push_str(&empty("popStream", &[("id", id)]));
    login.push('\n');
}

/// `<dialogData id=>` around `body`, when there is any.
fn dialog(login: &mut String, id: &str, body: &str) {
    if !body.is_empty() {
        login.push_str(&element("dialogData", &[("id", id)], body));
        login.push('\n');
    }
}

/// Seconds as the effects dialogs give a time left: `HH:MM:SS`.
fn clock(seconds: u32) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}
