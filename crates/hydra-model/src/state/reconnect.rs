//! What a new connection has not been told: the reconnect invalidation.
//!
//! A dropped connection is followed by a new one whose login burst restates
//! most of the character, but not all of it, and not at once. Anything that
//! could have changed while the character was out of the world, and that the
//! burst does not restate before it is read, is forgotten here so it reads as
//! "not told", never as what was true before the drop. What the character is
//! (stats, skills, standing, the world around it) is kept.
//!
//! The session's supervisor calls this when it reconnects.

use super::GameState;
use super::group::Group;

impl GameState {
    /// Forget what a new connection has not been told.
    ///
    /// Every field named, so a new one is a compile error here and whoever
    /// adds it decides which side it belongs on.
    #[expect(
        clippy::too_many_lines,
        reason = "names every field, so a new one must be placed on a side"
    )]
    pub fn invalidate_for_reconnect(&mut self) {
        // The server's second as the connection ended: what effects have
        // left is counted to here, not to the last prompt, which may be
        // long before it.
        let ended_at = self.game_time_now();
        let Self {
            room,
            ship,
            arrivals,
            cooldowns,
            messages,
            overwatch,
            known_spells,
            worn,
            reserve,
            society_said,
            bounty,
            kits,
            order_menu,
            targeting,
            maneuvers,
            room_spells: _,
            let_go,
            cast_time_ends,
            cast_time_length,
            stun_ends,
            stun_length,
            aiming,
            aim_said,
            prepared,
            prepared_id,
            prompt,
            left_hand,
            right_hand,
            roundtime_ends,
            roundtime_length,
            vitals,
            objectives,
            status,
            effects,
            game_time,
            game_time_received,
            unknown_tags,
            unknown_tag_counts,
            idle_warning,
            streams,
            retained,
            stream_windows,
            tally,
            combat,
            incidents,
            world,
            creatures,
            pending,
            chunk,
            gemstones_published,
            worn_published,
            effects_published,
            bark_up,
            character,
            inventory,
            inventory_snapshot,
            group,
            containers,
            bank,
            learned_commands,
            dialogs,
            custom_timers,
            loot,
        } = self;
        // --- Forgotten: who and what is here, and what was under way -------
        room.forget_contents();
        // An appraisal or a box left half-read is not answered after a login.
        loot.lapse();
        // A ship left at sea is back at its port by the next login.
        ship.lapse();
        *group = Group::default();
        containers.lapse();
        cooldowns.clear();
        overwatch.clear();
        known_spells.clear();
        bounty.clear();
        // The game says the society again at the next login.
        society_said.clear();
        // Kits are known by item id, and every item id changes at a login.
        kits.clear();
        targeting.clear();
        maneuvers.clear();
        // A spell laid on a room lasts through a relog, timed in server
        // seconds; one being let go does not.
        *let_go = None;
        *stun_ends = None;
        *stun_length = None;
        (*prepared, *prepared_id) = (None, None);
        // Effects keep what they had LEFT, dated again by the next prompt.
        if let Some(then) = ended_at {
            effects.unanchor(then);
        }
        for id in super::afflictions::Affliction::ALL {
            status.forget(id.id());
        }
        // Who leads goes with the group: unknown until a line says again.
        status.forget("leader");
        inventory_snapshot.lapse();
        worn.drop_partial();
        // Known by item id, which a login changes, and not listed again by
        // it: unknown, to be asked for.
        *reserve = super::worn::Reserve::default();
        *game_time = None;
        *game_time_received = super::Received(None);
        *idle_warning = super::IdleWarning::None;
        streams.clear();
        pending.clear();
        *stream_windows = super::stream_windows::Windows::default();
        combat.invalidate_for_reconnect();
        creatures.invalidate_for_reconnect();
        *chunk = super::lines::Chunk::default();
        *prompt = None;
        character.invalidate_for_reconnect();
        *inventory = super::Inventory::default();
        world.pulse = None;

        // --- Kept: facts the drop did not change, or the burst restates -----
        let _ = (
            gemstones_published,
            worn_published,
            effects_published,
            bark_up,
            arrivals,
            messages,
            bank,
            order_menu,
            aiming,
            aim_said,
            left_hand,
            right_hand,
            roundtime_ends,
            roundtime_length,
            // An absolute server time, as roundtime is: cleared,
            // `in_casttime` would say no during a live one.
            cast_time_ends,
            cast_time_length,
            vitals,
            objectives,
            learned_commands,
            dialogs,
            // The player's own, which the game neither ends nor restates.
            custom_timers,
            tally,
            // A consumer's choice, which the drop does not change.
            retained,
            incidents,
            unknown_tags,
            unknown_tag_counts,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use hydra_protocol::Parser;

    use super::GameState;

    fn feed(state: &mut GameState, parser: &mut Parser, wire: &str) {
        for frame in parser.push_bytes(wire.as_bytes()) {
            state.apply(&frame);
        }
    }

    /// An effect keeps what it had left when the connection ended, not what
    /// it had at the last prompt: time spent since is spent. Celerity, 104
    /// seconds at the prompt, has run out two minutes later, and stays out.
    #[test]
    fn an_effect_keeps_what_it_had_left_when_the_connection_ended() {
        let mut state = GameState::default();
        let mut parser = Parser::new();
        feed(
            &mut state,
            &mut parser,
            "<dialogData id='Buffs'><progressBar id='506' value='100' text=\"Celerity\" \
             time='00:01:44'/></dialogData>\n<prompt time=\"500\">&gt;</prompt>\n",
        );
        // The connection ends two minutes after that prompt.
        state.game_time_received =
            super::super::Received(Instant::now().checked_sub(Duration::from_mins(2)));
        state.invalidate_for_reconnect();
        // The new connection's first prompt, an hour of server time later.
        feed(
            &mut state,
            &mut parser,
            "<prompt time=\"4100\">&gt;</prompt>\n",
        );
        assert_eq!(state.effects.active("506", 4100), Some(false));
    }
}
