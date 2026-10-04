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
        let Self {
            room,
            arrivals,
            cooldowns,
            messages,
            overwatch,
            known_spells,
            worn,
            reserve,
            bounty,
            kits,
            order_menu,
            targeting,
            maneuvers,
            cast_time_ends,
            stun_ends,
            aiming,
            prepared,
            prepared_id,
            prompt,
            left_hand,
            right_hand,
            roundtime_ends,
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
            stream_windows,
            tally,
            combat,
            incidents,
            world,
            creatures,
            pending,
            chunk,
            character,
            inventory,
            inventory_snapshot,
            group,
            containers,
            bank,
            learned_commands,
            dialogs,
        } = self;
        // --- Forgotten: who and what is here, and what was under way -------
        room.forget_contents();
        *group = Group::default();
        containers.lapse();
        cooldowns.clear();
        overwatch.clear();
        known_spells.clear();
        bounty.clear();
        // Kits are known by item id, and every item id changes at a login.
        kits.clear();
        targeting.clear();
        maneuvers.clear();
        (*cast_time_ends, *stun_ends) = (None, None);
        (*prepared, *prepared_id) = (None, None);
        // Effects keep what they had LEFT, dated again by the next prompt.
        if let Some(then) = *game_time {
            effects.unanchor(then);
        }
        for id in super::afflictions::Affliction::ALL {
            status.forget(id.id());
        }
        inventory_snapshot.lapse();
        worn.drop_partial();
        reserve.drop_partial();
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
            arrivals,
            messages,
            bank,
            order_menu,
            aiming,
            left_hand,
            right_hand,
            roundtime_ends,
            vitals,
            objectives,
            learned_commands,
            dialogs,
            tally,
            incidents,
            unknown_tags,
            unknown_tag_counts,
        );
    }
}
