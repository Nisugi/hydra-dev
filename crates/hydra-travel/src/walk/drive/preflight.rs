//! Asking what a trip must know before it is priced, and fetching the
//! silver it will be asked for. The reading is pure
//! ([`super::super::preflight`], the day pass's readers); this sends,
//! walks and stops.
//!
//! # The silver detour
//!
//! Add up what the route's exits charge -- and the way back, if the Travel
//! page says so -- and compare it with `wealth`. Short, and allowed the bank
//! (`get_silvers`): walk to the nearest bank the silver in hand can reach,
//! ask it `bank account`, which any teller answers with every town's
//! balance, and withdraw from the nearest bank whose balance covers the
//! shortfall priced from it: this one, or another the silver in hand can
//! reach -- Mist Harbor's by the trinket, for a Premium walker who names
//! one. Price the walk again from the bank chosen, withdraw the difference,
//! and look again. A listing the model could not read, or one giving a
//! single figure, leaves the bank walked to as the one asked. Short and not
//! allowed: say so, and go; the ferryman will say no soon enough, and the
//! trip plans round him. **The walk halts** when the walker is too poor to
//! reach a bank, no bank it can reach holds enough, or the teller still
//! gives too little -- all for the player to settle.
//!
//! **Silver nobody has stated is not no silver**: if `wealth quiet` leaves
//! the model unable to say what is carried, this says so and goes, rather
//! than walk a purse of platinum to the bank.

use cena_map::{RoomId, Target, Uid};
use hydra_session::{Notice, NoticeKind};

use super::super::Trip;
use super::super::preflight::{
    WORKROOM, gigas_least, gigas_way, out_of_a_shop, silver_for, withdraw_command,
};
use super::super::routines::day_pass;
use super::{Driver, Ended, Setting};

impl<F: FnMut(&[u32]), W: FnMut(&std::collections::BTreeMap<String, String>)> Driver<'_, F, W> {
    /// Before the first plan. `goal` is where the trip is going.
    pub(super) async fn preflight(
        &mut self,
        trip: &mut Trip,
        map: &cena_map::Map,
        setting: &Setting,
    ) -> Result<(), Ended> {
        self.out_of_a_shop(trip, map).await?;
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

    /// Which day passes the walker holds, asked once of a walker that uses
    /// passes and names the sack they are kept in; each that still serves
    /// becomes the flag the map asks for.
    async fn day_passes(&mut self, trip: &mut Trip, setting: &Setting) -> Result<(), Ended> {
        let sack = setting.settings.0.get("day_pass_sack");
        let Some(sack) =
            sack.filter(|sack| !sack.is_empty() && setting.settings.on("use_day_pass"))
        else {
            return Ok(());
        };
        // A pass remembered and still good is held: no look. The routine
        // that uses it finds out if it is not, and looks then.
        let now = self.state.game_time().map(i64::from);
        let known: Vec<String> = self
            .memories
            .iter()
            .filter(|(flag, memory)| {
                flag.starts_with(day_pass::FLAG) && day_pass::remembered(memory, now).is_some()
            })
            .map(|(flag, _)| flag.clone())
            .collect();
        if !known.is_empty() {
            for flag in known {
                self.found.insert(flag, true);
            }
            return Ok(());
        }
        let sack = day_pass::sack_in(&self.state, sack)
            .map_or_else(|| format!("my {sack}"), |id| format!("#{id}"));
        let mut inside = self.put(trip, &format!("look in {sack}")).await?;
        let shut = inside.iter().any(|line| line.text().contains("closed"));
        if shut {
            self.put(trip, &format!("open {sack}")).await?;
            inside = self.put(trip, &format!("look in {sack}")).await?;
        }
        let mut noted = false;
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
                // Remembered, so the next trip need not look.
                if let day_pass::Expiry::At(at) = pass.expiry {
                    self.memories
                        .insert(flag.clone(), day_pass::memory_of(&id, at));
                    noted = true;
                }
                self.found.insert(flag, true);
            }
        }
        if noted {
            (self.wrote)(&self.memories);
        }
        if shut {
            self.put(trip, &format!("close {sack}")).await?;
        }
        Ok(())
    }

    /// Out of a player's shop, which no map holds, when the walk sets out in
    /// a room the map does not know ([`out_of_a_shop`]): then on the map.
    async fn out_of_a_shop(&mut self, trip: &mut Trip, map: &cena_map::Map) -> Result<(), Ended> {
        if self.locate(map).is_some() {
            return Ok(());
        }
        let Some(commands) = out_of_a_shop(&self.state.room) else {
            return Ok(());
        };
        for command in commands {
            self.put(trip, &command).await?;
        }
        Ok(())
    }

    /// To or from the Hinterwilds by gigas fragments, where the route takes
    /// the long way ([`gigas_way`]), the Travel page says so, and `wealth
    /// gigas` counts at least the fragments kept back: the teleporter
    /// walked to and used. Which side was entered by is remembered
    /// (`hinterwilds_location`) while the walker is there. The trip then
    /// plans from wherever that landed.
    async fn by_gigas(
        &mut self,
        trip: &mut Trip,
        map: &cena_map::Map,
        setting: &Setting,
        here: RoomId,
        goal: RoomId,
    ) -> Result<(), Ended> {
        if !setting.settings.on("use_gigas_hwtravel") {
            return Ok(());
        }
        let walker = self.walker(setting);
        let Some(path) = trip.path_from(map, &walker, here, goal) else {
            return Ok(());
        };
        let Some(way) = gigas_way(map, &path, here, goal) else {
            return Ok(());
        };
        self.put(trip, "wealth gigas").await?;
        let fragments = self
            .state
            .character
            .currency
            .gigas_artifact_fragments
            .unwrap_or(0);
        if fragments < gigas_least(&setting.settings) {
            return Ok(());
        }
        let (teleporter, commands, side) = (way.teleporter, way.commands, way.side);
        if !self.walk_to(trip, map, setting, teleporter).await? {
            return Ok(());
        }
        for command in commands {
            self.put(trip, command).await?;
        }
        // The side entered by is remembered only when the walker landed in
        // the workroom; anywhere else it is forgotten.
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

    /// Every bank the silver in hand can pay the way to from `here`, the
    /// nearest first, with `here` itself first of all when it is one.
    fn banks_reachable(
        &self,
        trip: &Trip,
        map: &cena_map::Map,
        setting: &Setting,
        here: RoomId,
        have: u64,
    ) -> Vec<RoomId> {
        let walker = self.walker(setting);
        let is_bank = |room: &cena_map::Room| room.tags.iter().any(|tag| tag == "bank");
        let mut banks: Vec<(f64, RoomId)> = map
            .rooms()
            .iter()
            .filter(|room| is_bank(room) && room.id != here)
            .filter_map(|room| {
                let path = trip.path_from(map, &walker, here, room.id)?;
                (silver_for(map, &path) <= have).then_some(())?;
                let routes = map.routes(here, Target::Room(room.id), trip.pricing(&walker));
                Some((routes.seconds_to(room.id)?, room.id))
            })
            .collect();
        banks.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        let mut ordered: Vec<RoomId> = banks.into_iter().map(|(_, bank)| bank).collect();
        if map.room(here).is_some_and(is_bank) {
            ordered.insert(0, here);
        }
        ordered
    }

    /// What the listing says the bank in `room` holds: nothing when the
    /// listing names no bank for the room's location.
    fn balance_at(&self, map: &cena_map::Map, room: RoomId) -> Option<u64> {
        let location = map.room(room)?.location.as_deref()?;
        Some(self.state.bank.local(location)?.silver)
    }

    /// The nearest bank from `bank`, itself first, whose balance covers the
    /// shortfall priced from it, by the listing `bank account` gave. `bank`
    /// itself when the listing is unread or names no town, and the teller
    /// is the one to say; none when no reachable bank covers the trip.
    fn bank_that_covers(
        &self,
        trip: &Trip,
        map: &cena_map::Map,
        setting: &Setting,
        (bank, goal): (RoomId, RoomId),
        have: u64,
    ) -> Option<RoomId> {
        if !self.state.bank.is_known() || self.state.bank.balances().is_empty() {
            return Some(bank);
        }
        self.banks_reachable(trip, map, setting, bank, have)
            .into_iter()
            .find(|candidate| {
                let short = self
                    .silver_needed(trip, map, setting, *candidate, goal)
                    .saturating_sub(have);
                self.balance_at(map, *candidate)
                    .is_some_and(|balance| balance >= short)
            })
    }

    async fn by_way_of_the_bank(
        &mut self,
        trip: &mut Trip,
        map: &cena_map::Map,
        setting: &Setting,
        (here, goal): (RoomId, RoomId),
        have: u64,
    ) -> Result<(), Ended> {
        let Some(bank) = self
            .banks_reachable(trip, map, setting, here, have)
            .first()
            .copied()
        else {
            return Err(halted("you are too poor to reach a bank."));
        };
        if !self.walk_to(trip, map, setting, bank).await? {
            return Err(halted("I could not get to the bank."));
        }
        // Any teller lists every town's balance; the model keeps the
        // listing, and the bank to withdraw from is chosen by it.
        self.put(trip, "bank account").await?;
        // Known before the walk here, and the model keeps a stated amount;
        // were it to forget, the amount known before withdraws the most.
        let mut have = self.silver(trip).await?.unwrap_or(have);
        let Some(chosen) = self.bank_that_covers(trip, map, setting, (bank, goal), have) else {
            return Err(halted(
                "no bank you can reach holds enough silver for the trip.",
            ));
        };
        if chosen != bank {
            let town = map
                .room(chosen)
                .and_then(|room| room.location.clone())
                .unwrap_or_else(|| "another town".to_owned());
            self.warn(&format!(
                "this bank holds too little for the trip; going to the bank of {town}."
            ));
            if !self.walk_to(trip, map, setting, chosen).await? {
                return Err(halted("I could not get to the bank."));
            }
            have = self.silver(trip).await?.unwrap_or(have);
        }
        let needed = self.silver_needed(trip, map, setting, chosen, goal);
        // Priced again from the bank, the walk may ask for nothing: then
        // nothing is asked of the teller.
        let short = needed.saturating_sub(have);
        if short > 0 {
            let walker = self.walker(setting);
            let unseen = ["hidden", "invisible"]
                .iter()
                .any(|flag| walker.flags.get(*flag) == Some(&true));
            if unseen {
                self.put(trip, "unhide").await?;
            }
            let command = withdraw_command(self.state.room.title.as_deref(), short);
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
