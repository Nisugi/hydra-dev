//! Into the Elemental Confluence, as go2 goes (`go2.lic:1609-1830`):
//! find an instability of the walker's element and push it with a
//! soulstone. The reading is pure ([`super::super::instability`]); this
//! asks, walks and looks.
//!
//! In go2's order:
//!
//! 1. The walker's element: kept as the memory `element`, else `attune`.
//! 2. The instability go2 was told (`--instability=<room>`), if it was.
//! 3. An instability of that element seen in the last six hours, within ten
//!    seconds' walk.
//! 4. Else `attune sense`, up to twice -- walking to the nearest room it
//!    rules out between -- which narrows the map to where one may be.
//! 5. Each of those, nearest first: walk there, and `look instability` if
//!    the room shows one. Every one seen is kept, whatever its element.
//! 6. Found: `push instability with my soulstone`, and the room it was in
//!    kept as the memory `last_instability`, which prices the way out.
//!
//! go2's `set description on` around `attune sense` is not copied: Hydra's
//! story always has the room's description.

use std::collections::BTreeMap;

use cena_map::{Action, Map, RoomId, Step, Target};

use super::super::Trip;
use super::super::instability::{
    Into, NEAR_SECONDS, RECENT_SECONDS, Seen, element_given_off, element_in, half_tag, narrow,
    senses,
};
use super::{Driver, Ended, Setting};

/// The rooms one search may look in: the walker's stop, above go2's, which
/// has none.
const MAX_LOOKS: usize = 200;

/// The memory the walker's element is kept under: go2's `element`.
pub const ELEMENT: &str = "element";
/// The memory the instability the walker entered by is kept under: go2's
/// `$mapdb_last_instability`.
pub const LAST_INSTABILITY: &str = "last_instability";

impl<F: FnMut(&[u32]), W: FnMut(&BTreeMap<String, String>)> Driver<'_, F, W> {
    /// Into the plane as `into` asks. `Some(room)`: walk on to there from
    /// inside; `None`: there is nothing more to walk.
    pub(super) async fn enter_the_plane(
        &mut self,
        trip: &mut Trip,
        map: &Map,
        setting: &Setting,
        into: Into,
    ) -> Result<Option<RoomId>, Ended> {
        let element = self.element(trip).await?;
        let found = self.find_instability(trip, map, setting, &element).await?;
        if !found {
            return Err(Ended::Halted(
                "I could not find an instability of your element.".to_owned(),
            ));
        }
        if into == Into::Instability {
            return Ok(None);
        }
        let entered = self.locate(map);
        let unseen = ["hidden", "invisible"]
            .iter()
            .any(|flag| self.walker(setting).flags.get(*flag) == Some(&true));
        if unseen {
            self.put(trip, "unhide").await?;
        }
        let push = Step {
            action: Action::Move("push instability with my soulstone".to_owned()),
            when: None,
        };
        if !self.aside(trip, map, setting, vec![push]).await? {
            return Err(Ended::Halted(
                "the instability would not let me through: is there a soulstone on you?".to_owned(),
            ));
        }
        if let Some(entered) = entered {
            self.memories
                .insert(LAST_INSTABILITY.to_owned(), entered.0.to_string());
            (self.wrote)(&self.memories);
        }
        Ok(match into {
            Into::Room(room) => Some(room),
            Into::Hot | Into::Cold => self.nearest_half(trip, map, setting, into == Into::Hot),
            Into::Plane | Into::Instability => None,
        })
    }

    /// The walker's element: kept, or asked.
    async fn element(&mut self, trip: &mut Trip) -> Result<String, Ended> {
        if let Some(element) = self.memories.get(ELEMENT) {
            return Ok(element.clone());
        }
        let answer = self.put(trip, "attune").await?;
        let lines: Vec<String> = answer.iter().map(hydra_model::ChunkLine::text).collect();
        match element_in(&lines) {
            Some(Ok(element)) => {
                self.memories.insert(ELEMENT.to_owned(), element.clone());
                (self.wrote)(&self.memories);
                Ok(element)
            }
            Some(Err(())) => Err(Ended::Halted(
                "you are not attuned to an element, so I do not know how to find an instability."
                    .to_owned(),
            )),
            None => Err(Ended::Halted(
                "I could not tell which element you are attuned to.".to_owned(),
            )),
        }
    }

    /// Go2's search, to a room with an instability of `element`. `false`:
    /// none was found.
    async fn find_instability(
        &mut self,
        trip: &mut Trip,
        map: &Map,
        setting: &Setting,
        element: &str,
    ) -> Result<bool, Ended> {
        if let Some(told) = setting.instability_at {
            return Ok(self.walk_to(trip, map, setting, RoomId(told)).await?
                && self.look_for(trip, map, element).await?);
        }
        // Seen lately, near enough to look before sensing.
        let now = setting.now;
        self.instabilities
            .retain(|seen| seen.seen + RECENT_SECONDS >= now);
        let recent: Vec<RoomId> = self
            .instabilities
            .iter()
            .filter(|seen| seen.element == element)
            .map(|seen| RoomId(seen.room))
            .collect();
        for room in recent {
            let Some(here) = self.locate(map) else { break };
            let walker = self.walker(setting);
            let routes = map.routes(here, Target::Room(room), trip.pricing(&walker));
            if routes
                .seconds_to(room)
                .is_some_and(|seconds| seconds <= NEAR_SECONDS)
                && self.walk_to(trip, map, setting, room).await?
                && self.look_for(trip, map, element).await?
            {
                return Ok(true);
            }
        }
        // Sensed: where one may be, and where not.
        let (mut good, mut bad) = (Vec::new(), Vec::new());
        for _ in 0..2 {
            let Some(here) = self.locate(map) else { break };
            let answer = self.put(trip, "attune sense").await?;
            let lines: Vec<String> = answer.iter().map(hydra_model::ChunkLine::text).collect();
            let sensed = senses(&lines);
            let pulled = sensed
                .iter()
                .any(|sense| matches!(sense, super::super::instability::Sensed::Pulled { .. }));
            let Some((more_good, more_bad)) = narrow(map, here, &sensed) else {
                return Ok(false);
            };
            for room in more_good {
                if !good.contains(&room) {
                    good.push(room);
                }
            }
            for room in more_bad {
                if !bad.contains(&room) && !good.contains(&room) {
                    bad.push(room);
                }
            }
            if pulled || !good.is_empty() {
                break;
            }
            let Some(nearer) = self.nearest(trip, map, setting, &bad) else {
                break;
            };
            self.walk_to(trip, map, setting, nearer).await?;
        }
        // Each, nearest first: where one should be, then where one of the
        // element was seen lately, then the rest.
        for _ in 0..MAX_LOOKS {
            let seen_of_element: Vec<RoomId> = bad
                .iter()
                .copied()
                .filter(|room| {
                    self.instabilities
                        .iter()
                        .any(|seen| seen.room == room.0 && seen.element == element)
                })
                .collect();
            let next = self
                .nearest(trip, map, setting, &good)
                .or_else(|| self.nearest(trip, map, setting, &seen_of_element))
                .or_else(|| self.nearest(trip, map, setting, &bad));
            let Some(next) = next else {
                return Ok(false);
            };
            good.retain(|room| *room != next);
            bad.retain(|room| *room != next);
            if self.walk_to(trip, map, setting, next).await?
                && self.look_for(trip, map, element).await?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The nearest of `rooms` the walker can be walked to.
    fn nearest(
        &self,
        trip: &Trip,
        map: &Map,
        setting: &Setting,
        rooms: &[RoomId],
    ) -> Option<RoomId> {
        if rooms.is_empty() {
            return None;
        }
        let here = self.was.map(|(_, room)| room)?;
        let walker = self.walker(setting);
        map.routes(here, Target::Nearest(rooms), trip.pricing(&walker))
            .reached()
    }

    /// Whether the room shows an instability of `element`: go2's
    /// `check_instability`. Each one seen is kept, whatever its element;
    /// a room that shows none is forgotten as one.
    async fn look_for(&mut self, trip: &mut Trip, map: &Map, element: &str) -> Result<bool, Ended> {
        let Some(here) = self.locate(map) else {
            return Ok(false);
        };
        let shows = self
            .state
            .room
            .objects
            .iter()
            .any(|thing| thing.noun == "instability");
        if !shows {
            self.instabilities.retain(|seen| seen.room != here.0);
            self.instabilities_changed = true;
            return Ok(false);
        }
        let answer = self.put(trip, "look instability").await?;
        let lines: Vec<String> = answer.iter().map(hydra_model::ChunkLine::text).collect();
        let Some(given) = element_given_off(&lines) else {
            return Ok(false);
        };
        let known = self
            .instabilities
            .iter()
            .any(|seen| seen.room == here.0 && seen.element == given);
        if !known {
            self.instabilities.push(Seen {
                room: here.0,
                element: given.to_owned(),
                seen: self.now,
            });
            self.instabilities_changed = true;
        }
        Ok(given == element)
    }

    /// The nearest room of the hot half, or the cold, from inside: go2's
    /// huge elementals.
    fn nearest_half(&self, trip: &Trip, map: &Map, setting: &Setting, hot: bool) -> Option<RoomId> {
        let tagged: Vec<RoomId> = map
            .rooms()
            .iter()
            .filter(|room| room.tags.iter().any(|tag| half_tag(hot, tag)))
            .map(|room| room.id)
            .collect();
        self.nearest(trip, map, setting, &tagged)
    }
}
