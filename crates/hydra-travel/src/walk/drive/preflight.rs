//! Asking what a trip must know before it is priced, and fetching the
//! silver it will be asked for. The reading is pure
//! ([`super::super::preflight`], [`super::super::day_pass`]); this sends,
//! walks and stops.
//!
//! Blueprint: Cena's `cena-behavior/src/travel/drive/preflight.rs`, whole.
//!
//! # The silver detour (`go2.lic:2217-2299`)
//!
//! Add up what the route's exits charge -- and the way back, if the Travel
//! page says so -- and compare it with `wealth`. Short, and allowed the bank
//! (`get_silvers`): walk to the nearest bank the silver in hand can reach,
//! price the walk again from there, withdraw the difference, and look again.
//! Short and not allowed: say so, and go; the ferryman will say no soon
//! enough, and the trip plans round him. **Upstream `exit`s where this
//! halts**: too poor to reach a bank, or the bank has not enough -- both for
//! the player to settle.
//!
//! **Silver nobody has stated is not no silver**: if `wealth quiet` leaves
//! the model unable to say what is carried, this says so and goes, rather
//! than walk a purse of platinum to the bank (Cena's review, 2026-09-23).

use cena_map::{RoomId, Target, Uid};
use hydra_session::{Notice, NoticeKind};

use super::super::day_pass;
use super::super::preflight::{silver_for, withdraw_command};
use super::super::{Trip, Why};
use super::{Driver, Ended, Setting};

/// The Long Snow's encampment and Cairnfang Manor's attic: the two ends of
/// the long way to the Hinterwilds (`go2.lic:2192`).
const HINTERWILDS_WAYS: [u32; 2] = [29860, 22154];

impl<F: FnMut(&[u32]), W: FnMut(&std::collections::BTreeMap<String, String>)> Driver<'_, F, W> {
    /// Before the first plan. `goal` is where the trip is going.
    pub(super) async fn preflight(
        &mut self,
        trip: &mut Trip,
        map: &cena_map::Map,
        setting: &Setting,
    ) -> Result<(), Ended> {
        let goal = trip.goal();
        // Asked once, and only while nobody has said: the model reads the
        // answer and keeps it, so a walk does not ask at every room.
        let urchins = self
            .state
            .character
            .standing
            .urchins(self.state.game_time_now());
        if setting.settings.on("use_urchins") && urchins.is_none() {
            self.put(trip, "urchin status").await?;
        }
        self.day_passes(trip, setting).await?;
        // Silver is priced from a room; an unplaced walker is the walk's to
        // wait for, and the ferryman's to refuse.
        let Some(here) = self.locate(map) else {
            return Ok(());
        };
        self.by_gigas(trip, map, setting, here, goal).await?;
        let Some(here) = self.locate(map) else {
            return Ok(());
        };
        let needed = self.silver_needed(trip, map, setting, here, goal);
        if needed == 0 {
            return Ok(());
        }
        let Some(have) = self.silver(trip).await? else {
            self.warn(&format!(
                "this route asks for {needed} silver, and I could not tell how much you carry, \
                 so I am going anyway."
            ));
            return Ok(());
        };
        if have >= needed {
            return Ok(());
        }
        if !setting.settings.on("get_silvers") {
            self.warn(&format!(
                "this route asks for {needed} silver and you carry {have}. Fetch silver from \
                 the bank is off, so I am going anyway."
            ));
            return Ok(());
        }
        self.by_way_of_the_bank(trip, map, setting, (here, goal), have)
            .await
    }

    fn warn(&self, said: &str) {
        self.handle
            .say(Notice::line(NoticeKind::Warn, format!("Travel: {said}")).answering());
    }

    /// Which day passes the walker holds (`day_pass_cost_head.rb`), asked
    /// once of a walker that uses passes and names the sack they are kept
    /// in; each that still serves becomes the flag the map asks for.
    async fn day_passes(&mut self, trip: &mut Trip, setting: &Setting) -> Result<(), Ended> {
        let sack = setting.settings.0.get("day_pass_sack");
        let Some(sack) =
            sack.filter(|sack| !sack.is_empty() && setting.settings.on("use_day_pass"))
        else {
            return Ok(());
        };
        let sack = day_pass::sack_in(&self.state, sack)
            .map_or_else(|| format!("my {sack}"), |id| format!("#{id}"));
        let mut inside = self.put(trip, &format!("look in {sack}")).await?;
        let shut = inside.iter().any(|line| line.text().contains("closed"));
        if shut {
            self.put(trip, &format!("open {sack}")).await?;
            inside = self.put(trip, &format!("look in {sack}")).await?;
        }
        let now = self.state.game_time().map(i64::from);
        for id in day_pass::passes_in(&inside) {
            let looked = self.put(trip, &format!("look #{id}")).await?;
            let Some(pass) = day_pass::read_pass(&looked) else {
                continue;
            };
            let flag = pass.towns.as_ref().and_then(|(one, other)| {
                pass.serves(one, other, now)
                    .then(|| day_pass::flag_for(one, other))?
            });
            if let Some(flag) = flag {
                self.found.insert(flag, true);
            }
        }
        if shut {
            self.put(trip, &format!("close {sack}")).await?;
        }
        Ok(())
    }

    /// To or from the Hinterwilds by gigas fragments (`go2.lic:2191-2200`,
    /// `:337-371`): when the route passes the long way's ends, the Travel
    /// page says so, and `wealth gigas` counts at least the fragments kept
    /// back, walk to the teleporter instead -- Ta'Illistim's if the route
    /// passes Seethe Naedal, the Abbey's otherwise -- and `go sliver`; or,
    /// leaving, to Sparkfinger's workroom and `order 3`. Which side was
    /// entered by is remembered (`hinterwilds_location`) while the walker is
    /// there. The trip then plans from wherever that landed.
    async fn by_gigas(
        &mut self,
        trip: &mut Trip,
        map: &cena_map::Map,
        setting: &Setting,
        here: RoomId,
        goal: RoomId,
    ) -> Result<(), Ended> {
        const WORKROOM: i64 = 7_503_253;
        if !setting.settings.on("use_gigas_hwtravel") {
            return Ok(());
        }
        let walker = self.walker(setting);
        let Some(path) = trip.path_from(map, &walker, here, goal) else {
            return Ok(());
        };
        if !path.iter().any(|room| HINTERWILDS_WAYS.contains(&room.0)) {
            return Ok(());
        }
        let wild = |room: RoomId| {
            map.room(room).and_then(|room| room.location.as_deref()) == Some("the Hinterwilds")
        };
        let (leaving, arriving) = (wild(here), wild(goal));
        if leaving == arriving {
            return Ok(());
        }
        self.put(trip, "wealth gigas").await?;
        let fragments = self
            .state
            .character
            .currency
            .gigas_artifact_fragments
            .unwrap_or(0);
        let least = setting
            .settings
            .0
            .get("gigas_min_number")
            .and_then(|least| least.parse().ok())
            .unwrap_or(4);
        if fragments < least {
            return Ok(());
        }
        let elven = path.iter().any(|room| {
            map.room(*room).is_some_and(|room| {
                room.title
                    .first()
                    .is_some_and(|title| title.contains("Seethe Naedal"))
            })
        });
        let (uid, side, commands): (i64, _, &[&str]) = match (arriving, elven) {
            (true, true) => (13_205_202, Some("EN"), &["go sliver", "go sliver"]),
            (true, false) => (4_132_054, Some("IM"), &["go sliver", "go sliver"]),
            (false, _) => (WORKROOM, None, &["order 3", "order confirm"]),
        };
        let Some(teleporter) = map.ids_for_uid(Uid(uid)).first().copied() else {
            return Ok(());
        };
        if !self.walk_to(trip, map, setting, teleporter).await? {
            return Ok(());
        }
        for command in commands {
            self.put(trip, command).await?;
        }
        // Upstream's own rule: remembered only while standing in the workroom.
        let landed = self.locate(map);
        let there = landed.is_some_and(|room| map.ids_for_uid(Uid(WORKROOM)).contains(&room));
        match side.filter(|_| there) {
            Some(side) => self
                .memories
                .insert("hinterwilds_location".to_owned(), side.to_owned()),
            None => self.memories.remove("hinterwilds_location"),
        };
        (self.wrote)(&self.memories);
        Ok(())
    }

    /// A trip inside the trip, to `room`: `false` when there is no way.
    async fn walk_to(
        &mut self,
        trip: &mut Trip,
        map: &cena_map::Map,
        setting: &Setting,
        room: RoomId,
    ) -> Result<bool, Ended> {
        let mut inner = Trip::seeded(room, trip.draw());
        match Box::pin(self.walk(&mut inner, map, setting)).await {
            Ended::Arrived => Ok(true),
            Ended::Failed(Why::NoRoute | Why::OffTheMap | Why::TooManyReplans) => Ok(false),
            stopped => Err(stopped),
        }
    }

    /// What the route there -- and back, if the Travel page asks -- charges.
    fn silver_needed(
        &self,
        trip: &Trip,
        map: &cena_map::Map,
        setting: &Setting,
        from: RoomId,
        goal: RoomId,
    ) -> u64 {
        let walker = self.walker(setting);
        let leg = |from, to| {
            trip.path_from(map, &walker, from, to)
                .map_or(0, |path| silver_for(map, &path))
        };
        let back = if setting.settings.on("get_return_trip_silvers") {
            leg(goal, from)
        } else {
            0
        };
        leg(from, goal) + back
    }

    /// `wealth`, as the model read it. `None`: nobody has said, which is not
    /// zero.
    async fn silver(&mut self, trip: &mut Trip) -> Result<Option<u64>, Ended> {
        self.put(trip, "wealth quiet").await?;
        Ok(self.state.character.currency.silver)
    }

    async fn by_way_of_the_bank(
        &mut self,
        trip: &mut Trip,
        map: &cena_map::Map,
        setting: &Setting,
        (here, goal): (RoomId, RoomId),
        have: u64,
    ) -> Result<(), Ended> {
        let walker = self.walker(setting);
        let mut banks: Vec<(f64, RoomId)> = map
            .rooms()
            .iter()
            .filter(|room| room.tags.iter().any(|tag| tag == "bank"))
            .filter_map(|room| {
                let path = trip.path_from(map, &walker, here, room.id)?;
                (silver_for(map, &path) <= have).then_some(())?;
                let routes = map.routes(here, Target::Room(room.id), trip.pricing(&walker));
                Some((routes.seconds_to(room.id)?, room.id))
            })
            .collect();
        banks.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        let Some((_, bank)) = banks.first().copied() else {
            return Err(halted("you are too poor to reach a bank."));
        };
        if !self.walk_to(trip, map, setting, bank).await? {
            return Err(halted("I could not get to the bank."));
        }
        let needed = self.silver_needed(trip, map, setting, bank, goal);
        // Known before the walk here, and the model keeps a stated amount;
        // were it to forget, the amount known before withdraws the most.
        let have = self.silver(trip).await?.unwrap_or(have);
        if needed > have {
            let walker = self.walker(setting);
            let unseen = ["hidden", "invisible"]
                .iter()
                .any(|flag| walker.flags.get(*flag) == Some(&true));
            if unseen {
                self.put(trip, "unhide").await?;
            }
            let command = withdraw_command(self.state.room.title.as_deref(), needed - have);
            self.put(trip, &command).await?;
            // Only a shortfall the game stated halts the trip.
            if self.silver(trip).await?.is_some_and(|have| have < needed) {
                return Err(halted(
                    "there is not enough silver in this bank for the trip.",
                ));
            }
        }
        Ok(())
    }
}

fn halted(why: &str) -> Ended {
    Ended::Halted(why.to_owned())
}
