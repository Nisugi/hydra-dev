//! The deeds: what the trip hands the driver because it cannot spell them
//! as a command ([`Deed`]) -- the hands, a cast, a stance, a language, a key,
//! the followers. Nothing here decides where to walk; it does what it was
//! handed, to completion, and says whether it could.

use std::time::Duration;

use hydra_model::ChunkLine;
use hydra_model::movement::{self, MoveFeedback};
use hydra_session::{Origin, Outcome};
use tokio::time::Instant;

use super::super::hands::{cast_commands, store_commands, take_back};
use super::super::{Deed, Trip, kept};
use super::{DEED_DEADLINE, Driver, Ended, FOLLOW_WAIT, Setting, Taken};

/// How long between looks at the mana, waiting to afford a cast that
/// carries the walker.
const MANA_WAIT_MS: u64 = 5000;
/// ...and how many looks: ten minutes.
const MANA_WAITS: u32 = 120;
/// How many casts armour may hinder in a row before the crossing is given
/// up.
const MAX_HINDERED: u32 = 20;
/// How many times one command of a deed is sent again for roundtime.
const MAX_WAITS: u32 = 3;

impl<F: FnMut(&[u32]), W: FnMut(&std::collections::BTreeMap<String, String>)> Driver<'_, F, W> {
    /// One deed of a crossing. **Every command is sent by [`Self::put`]**,
    /// which sends again when the game answers with roundtime.
    pub(super) async fn deed(
        &mut self,
        trip: &mut Trip,
        deed: Deed,
        setting: &Setting,
    ) -> Result<(), Ended> {
        match deed {
            Deed::EmptyHands => {
                for (stored, command) in store_commands(&self.state) {
                    // Written down before it is sent: a stop between the two
                    // must still know what to take back.
                    self.stored.push(stored);
                    self.put(trip, &command).await?;
                }
            }
            Deed::FillHands => self.fill_hands(trip).await?,
            // `Spell#cast` returns false and the script goes on: a cast that
            // did not take does not end the crossing.
            Deed::Cast(spell) => {
                self.cast(trip, &spell, None).await?;
            }
            Deed::CastAt(spell, target) => {
                if self
                    .cast_to_be_carried(trip, &spell, &target, setting)
                    .await?
                    .is_err()
                {
                    trip.could_not();
                }
            }
            Deed::Stance(stance) => {
                // The first one replaced is the one to go back to.
                if self.stance_before.is_none() {
                    self.stance_before.clone_from(&self.state.character.stance);
                }
                self.put(trip, &format!("stance {stance}")).await?;
            }
            Deed::RestoreStance => {
                if let Some(before) = self.stance_before.take() {
                    self.put(trip, &format!("stance {before}")).await?;
                }
            }
            Deed::AwaitFollowers => self.await_followers(trip).await?,
            Deed::Speak(language) => {
                self.put(trip, "speak").await?;
                let speaking = kept::language_in(&self.answer);
                if !speaking
                    .as_deref()
                    .is_some_and(|is| kept::is_spoken(&language, is))
                {
                    if self.speech_before.is_none() {
                        self.speech_before = speaking;
                    }
                    self.put(trip, &format!("speak {language}")).await?;
                }
            }
            Deed::RestoreSpeech => {
                if let Some(before) = self.speech_before.take() {
                    self.put(trip, &format!("speak {before}")).await?;
                }
            }
            Deed::TakeOut(name) => {
                self.put(trip, &format!("get my {name}")).await?;
                match kept::taken_from(&self.answer) {
                    Some((thing, container)) => self.taken.push(Taken {
                        thing,
                        container,
                        name,
                        sent_back: false,
                        owed: true,
                    }),
                    None => trip.could_not(),
                }
            }
            Deed::PutBack => {
                // The crossing's own take-out: the last still owed a put-back.
                if let Some(at) = self.taken.iter().rposition(|taken| taken.owed) {
                    let taken = &self.taken[at];
                    let command = format!("put #{} in #{}", taken.thing, taken.container);
                    let answer = self.put(trip, &command).await?;
                    // Forgotten only once the game says it went back: a shut
                    // container or a full one leaves it out, and the player
                    // is told so as the walk ends. Either way this crossing's
                    // put-back is done.
                    if kept::put_back(&answer) {
                        self.taken.remove(at);
                    } else {
                        self.taken[at].owed = false;
                    }
                }
            }
            // Handled where the memories are: `turn`.
            Deed::Remember(..) | Deed::Forget(_) => {}
        }
        Ok(())
    }

    /// Send one command of a deed, and the game's answer to it: the lines
    /// heard until its prompt, sent again while the answer is roundtime.
    pub(super) async fn put(
        &mut self,
        trip: &mut Trip,
        command: &str,
    ) -> Result<Vec<ChunkLine>, Ended> {
        for _ in 0..MAX_WAITS {
            self.out_of_roundtime(trip).await?;
            self.answer.clear();
            let outcome = tokio::select! {
                biased;
                () = self.stop.cancelled() => return Err(Ended::Stopped),
                outcome = self.handle.send(command, Origin::Travel, DEED_DEADLINE) => outcome,
            };
            if matches!(outcome, Outcome::Disconnected | Outcome::Dead) {
                return Err(Ended::Lost);
            }
            self.drain(trip).await?;
            let wait = self
                .answer
                .iter()
                .find_map(|line| match movement::classify(&line.text()) {
                    Some(MoveFeedback::Wait(seconds)) => Some(seconds),
                    _ => None,
                });
            let Some(seconds) = wait else { break };
            let until =
                Instant::now() + Duration::from_millis(super::super::mover::wait_ms(seconds));
            while Instant::now() < until {
                self.hold(trip, until - Instant::now()).await?;
            }
        }
        Ok(self.answer.clone())
    }

    /// Take back what [`Deed::EmptyHands`] stored: last stored, first back,
    /// one command each. **Nothing leaves the record until it is seen back
    /// in a hand.**
    async fn fill_hands(&mut self, trip: &mut Trip) -> Result<(), Ended> {
        let mut untried = std::mem::take(&mut self.stored);
        let mut missed = Vec::new();
        let mut asked = Ok(());
        while let Some(stored) = untried.pop() {
            let command = take_back(&self.state, &stored);
            asked = self.put(trip, &command).await.map(drop);
            // The hand is told a moment after the answer: a weapon drawn from
            // a sheath is reached for first, and the draw follows.
            let until = Instant::now() + Duration::from_secs(2);
            while self.state.hand_holding(&stored.id).is_none() && Instant::now() < until {
                if self.hold(trip, until - Instant::now()).await.is_err() {
                    break;
                }
            }
            if self.state.hand_holding(&stored.id).is_none() {
                missed.push(stored);
            }
            if asked.is_err() {
                break;
            }
        }
        // In the order they were stored, so a later take-back is last-first too.
        missed.reverse();
        untried.extend(missed);
        self.stored = untried;
        asked
    }

    /// Cast `spell`, at `at` if there is one: the last command's answer.
    async fn cast(
        &mut self,
        trip: &mut Trip,
        spell: &str,
        at: Option<&str>,
    ) -> Result<Vec<ChunkLine>, Ended> {
        let Some(commands) = cast_commands(spell, at) else {
            return Err(Ended::UnknownSpell(spell.to_owned()));
        };
        let mut answer = Vec::new();
        for command in commands {
            answer = self.put(trip, &command).await?;
        }
        Ok(answer)
    }

    /// [`Deed::CastAt`]: Phase at an insignia, as the map's steps ask
    /// for it -- wait for the mana, cast, and cast again while armour hinders
    /// it; each wait bounded. `Err` says why it gave up.
    async fn cast_to_be_carried(
        &mut self,
        trip: &mut Trip,
        spell: &str,
        at: &str,
        setting: &Setting,
    ) -> Result<Result<(), String>, Ended> {
        let name = hydra_model::spell_named(spell).map_or(spell, |found| found.name.as_str());
        for _ in 0..MAX_HINDERED {
            let mut waits = 0;
            while !self.affords(name, setting) {
                waits += 1;
                if waits > MANA_WAITS {
                    return Ok(Err(format!(
                        "I waited ten minutes for the mana to cast {name}, and it never came."
                    )));
                }
                let until = Instant::now() + Duration::from_millis(MANA_WAIT_MS);
                while Instant::now() < until {
                    self.hold(trip, until - Instant::now()).await?;
                }
            }
            let answer = self.cast(trip, spell, Some(at)).await?;
            if !answer
                .iter()
                .any(|line| line.text().contains("[Spell Hindrance"))
            {
                return Ok(Ok(()));
            }
        }
        Ok(Err(format!(
            "your armour hindered {name} {MAX_HINDERED} times in a row."
        )))
    }

    /// Whether the walker can afford to cast `name`, as its facts have it.
    /// Not known is affordable: one refused `prepare` at worst.
    fn affords(&self, name: &str, setting: &Setting) -> bool {
        self.walker(setting)
            .affordable_spells
            .is_none_or(|affordable| affordable.contains(name))
    }

    /// Until everyone in the group, as the model has it now, has rejoined
    /// the walker, or [`FOLLOW_WAIT`]: a ladder or a bridge does not carry a
    /// group, so each follower crosses alone and the leader waits for
    /// `X joins your group.` or `You reach out and hold X's hand.`
    async fn await_followers(&mut self, trip: &mut Trip) -> Result<(), Ended> {
        self.behind = self
            .state
            .group
            .members()
            .iter()
            .map(|member| member.id.clone())
            .collect();
        let until = Instant::now() + FOLLOW_WAIT;
        while !self.behind.is_empty() && Instant::now() < until {
            self.hold(trip, until - Instant::now()).await?;
        }
        self.behind.clear();
        Ok(())
    }
}
