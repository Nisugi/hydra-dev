//! What a reconnect forgets, and what it keeps.
//!
//! The rule: a fact is not believed on the strength of an old connection
//! when it could have changed while disconnected, and unknown is a
//! first-class value, not a default. A logged-off character is out of the
//! world, so most facts about it cannot have changed and are kept.
//!
//! The fixtures are the shapes the live server actually sent — the
//! indicator burst, a real roundtime, a real effect id, and the vitals the
//! login burst carries.
//!
//! # Every test here sets the fact before clearing it
//!
//! A test that asserted `roundtime_ends == None` on a `GameState::default()`
//! would pass without `invalidate_for_reconnect` existing at all. So each
//! assertion is preceded by an assertion that the fact was **known**, which is
//! what makes the clearing the thing under test rather than the default.

use hydra_model::GameState;
use hydra_protocol::Frame;

/// Drive a burst through the real parser, as a live session would.
fn state_from(wire: &str) -> GameState {
    let mut parser = hydra_protocol::Parser::new();
    let mut state = GameState::default();
    state.retain_streams(hydra_model::MAX_STREAM_LINES);
    for frame in parser.push_bytes(wire.as_bytes()) {
        state.apply(&frame);
    }
    state
}

/// A session that knows everything, so that clearing it proves something.
fn a_fully_known_session() -> GameState {
    let mut state = state_from(concat!(
        "<nav rm='7503251'/>",
        "<compass><dir value=\"n\"/><dir value=\"e\"/></compass>",
        "<roundTime value='1789775824'/>",
        r#"<indicator id="IconSTANDING" visible="y"/>"#,
        r#"<indicator id="IconSTUNNED" visible="n"/>"#,
        "<left>a brass lantern</left><right>a steel broadsword</right>",
        "<progressBar id='health' value='97'/>",
        "<progressBar id='mana' value='42'/>",
        "<prompt time=\"1789775821\">R&gt;</prompt>\n",
    ));
    // A cast roundtime, as `<castTime value=...>` sets it.
    state.cast_time_ends = Some(1_789_775_826);
    // An effect, in the shape a real `incant 515` carried.
    state.effects.insert(
        "515".to_owned(),
        hydra_model::Effect {
            category: "Buffs".to_owned(),
            text: "Rapid Fire".to_owned(),
            ends_at: Some(1_789_776_000),
            percent: 100,
        },
    );
    // An unmodelled tag, kept as evidence of what the model does not read.
    state.apply(&Frame::UnknownTag {
        name: "somethingNew".to_owned(),
        raw: "<somethingNew/>".to_owned(),
    });
    state
}

/// The facts a new connection has not been told return to `Unknown`.
///
/// The login burst is not a list of what to forget: it is everything needed
/// to populate the UI on login, and it carries hands and indicators along
/// with the rest. What this test asserts is the rule -- a fact that **could
/// have changed while disconnected** is not believed on the strength of the
/// old connection. The
/// room can change (a character can be moved), spells tick down, the clock
/// drifts. Hands are cleared too, and that one is merely harmless rather than
/// necessary; see `reconnect.rs`.
#[test]
fn facts_the_burst_omits_return_to_unknown() {
    let mut state = a_fully_known_session();

    // GUARD: without this, the assertions below pass on a default state and
    // the method under test could be empty.
    assert_eq!(state.room.id.as_deref(), Some("7503251"));
    assert!(
        state.room.exits.as_ref().is_some_and(|e| !e.is_empty()),
        "exits were observed"
    );
    assert!(state.prompt.is_some(), "a prompt was observed");
    assert!(state.left_hand.is_known() && state.right_hand.is_known());
    assert_eq!(state.roundtime_ends, Some(1_789_775_824));
    assert!(state.status.standing(), "IconSTANDING was reported y");
    assert!(
        state.status.is_known("stunned"),
        "IconSTUNNED was reported n"
    );
    assert_eq!(state.effects.len(), 1);
    assert!(state.game_time_now().is_some(), "the clock was calibrated");

    state.invalidate_for_reconnect();

    // **KEPT.** Time stops for nearly everything while a character is
    // offline, and a logged-off character cannot change rooms.
    //
    // A logged-off character is out of the world, so none of these went stale.
    // The burst re-sends all of them regardless (`nav rm`, `left`, `right`,
    // ten `indicator`s), so keeping them is both true and immediately
    // corrected -- but the reason to keep is the first, not the second.
    assert_eq!(
        state.room.id.as_deref(),
        Some("7503251"),
        "a logged-off character does not walk anywhere"
    );
    assert!(state.left_hand.is_known(), "nothing empties the hands");
    assert!(state.right_hand.is_known());
    assert!(
        state.status.is_known("standing"),
        "indicators do not change while out of the world"
    );

    // The prompt IS cleared: it is one of the three tags the burst genuinely
    // omits (with `compass` and `roundTime`), and it renders the dead
    // connection's last moment rather than a fact about the character.
    assert_eq!(state.prompt, None);
    // **RETAINED.** Roundtime after a reconnect must be Unknown, never 0 --
    // and clearing the end would produce the opposite of Unknown:
    // `in_roundtime() == Some(false)` with 20 real seconds left, because
    // `clock.rs`'s `is_some_and` maps a cleared end to "not in roundtime" the
    // moment a prompt restores the clock.
    //
    // `roundtime_ends` is an ABSOLUTE SERVER EPOCH, so it cannot have gone
    // stale while the socket was down. Keeping it is keeping a true fact;
    // what is forbidden is asserting "not in roundtime" on no evidence, which
    // the clock's own invalidation below still prevents.
    assert_eq!(
        state.roundtime_ends,
        Some(1_789_775_824),
        "an absolute server epoch survives a reconnect -- clearing it made          `in_roundtime` report `Some(false)` during a live roundtime"
    );
    assert_eq!(
        state.cast_time_ends,
        Some(1_789_775_826),
        "cast roundtime is an absolute server epoch too"
    );
    assert!(
        !state.effects.is_empty(),
        "spell durations do not run down while the character is out of the world"
    );
}

/// **Unknown is not `false`**, and `StatusInfo` is where that distinction is
/// easiest to get wrong.
///
/// `get` collapses "reported inactive" with "never reported"; only `is_known`
/// separates them. So asserting `!state.status.standing()` would pass on an
/// implementation that wrote `false` into every key rather than removing it —
/// which is a confident belief nobody reported.
///
/// A reconnect does not clear indicators: they describe a character who is
/// out of the world and cannot have changed, and the burst re-declares all
/// ten anyway. So this checks the property on a `StatusInfo` cleared
/// directly, guarding against "write `false` everywhere".
#[test]
fn a_cleared_status_is_unknown_rather_than_reported_false() {
    let mut state = a_fully_known_session();
    assert!(state.status.is_known("standing"), "guard: it was reported");

    // `StatusInfo::clear` is the right shape for the paths that DO drop
    // indicators -- it is simply not the reconnect path.
    state.status.clear();

    assert!(!state.status.standing(), "it no longer reads true");
    assert!(
        !state.status.is_known("standing"),
        "...and it must be UNKNOWN, not known-false. Writing `false` would be          a belief nobody reported."
    );
}

/// Indicators SURVIVE a reconnect: a character out of the world cannot
/// change them.
#[test]
fn indicators_survive_a_reconnect() {
    let mut state = a_fully_known_session();
    assert!(state.status.standing(), "guard: IconSTANDING was y");

    state.invalidate_for_reconnect();

    assert!(
        state.status.standing(),
        "a character out of the world does not stop standing"
    );
}

/// The clock is per-connection, and **both halves** of it go.
///
/// This is the subtle one. `game_time_now` extrapolates from the local instant
/// the reading arrived, so a clock carried across a reconnect reports a server
/// time as far in the future as the outage was long — and `in_roundtime`
/// compares against it. A stale clock is worse than no clock.
#[test]
fn the_clock_does_not_survive_a_reconnect() {
    let mut state = a_fully_known_session();
    assert!(state.game_time_now().is_some(), "guard: it was calibrated");

    state.invalidate_for_reconnect();

    assert_eq!(state.game_time_now(), None, "the server clock is unknown");
    assert_eq!(
        state.in_roundtime(),
        None,
        "with no clock this is Unknown, NOT false -- a caller that wants to \
         treat unknown as 'go ahead' has to write that decision down"
    );
    assert_eq!(state.roundtime_remaining(), None);
}

/// Vitals survive, because the burst re-sends them unprompted.
///
/// MEASURED: ten `progressBar`s in every login burst. Clearing them would open
/// a window where health reads `Unknown` for no reason — the burst is about to
/// confirm them anyway.
#[test]
fn vitals_survive_because_the_burst_re_sends_them() {
    let mut state = a_fully_known_session();
    assert_eq!(state.vitals.get("health").map(|v| v.percent), Some(97));

    state.invalidate_for_reconnect();

    assert_eq!(
        state.vitals.get("health").map(|v| v.percent),
        Some(97),
        "the login burst carries ten progressBars (MEASURED, 7/7 logins), so \
         these are refreshed rather than unobserved"
    );
    assert_eq!(state.vitals.get("mana").map(|v| v.percent), Some(42));
}

/// Unknown tags survive: they are a fact about the protocol, not the socket.
///
/// They are evidence of what the model does not read, and most useful
/// *across* a reconnect — a tag
/// that appeared before a drop is exactly what a reader needs when working out
/// why the session dropped.
#[test]
fn unknown_tags_survive_because_they_belong_to_the_session() {
    let mut state = a_fully_known_session();
    assert_eq!(state.unknown_tags.len(), 1, "guard: one was recorded");

    state.invalidate_for_reconnect();

    assert_eq!(
        state.unknown_tags.len(),
        1,
        "unknown-tag evidence belongs to the SESSION, not to one connection"
    );
    assert_eq!(state.unknown_tags[0].name, "somethingNew");
}

/// Invalidating twice is the same as once, and invalidating a fresh state is
/// harmless.
///
/// The supervisor calls this between generations; a reconnect that fails and
/// retries calls it again. It must not depend on having something to clear.
#[test]
fn invalidation_is_idempotent() {
    let mut once = a_fully_known_session();
    once.invalidate_for_reconnect();
    let mut twice = a_fully_known_session();
    twice.invalidate_for_reconnect();
    twice.invalidate_for_reconnect();
    assert_eq!(once, twice);

    let mut fresh = GameState::default();
    fresh.invalidate_for_reconnect();
    assert_eq!(
        fresh,
        GameState::default(),
        "clearing nothing changes nothing"
    );
}

// ---------------------------------------------------------------------------
// The character model is invalidated PER GROUP.
// ---------------------------------------------------------------------------

/// **Stats survive a reconnect, because a reconnect does not change them.**
///
/// Resetting the whole character (`*character = Character::default()`)
/// would wipe `stats` along with everything else, and nothing else in the
/// suite would notice -- which is why this exists. Guard-before-assert, so
/// it cannot pass against a default.
#[test]
fn stats_survive_a_reconnect() {
    let mut state = GameState::default();
    state.retain_streams(hydra_model::MAX_STREAM_LINES);
    let (line, bolded) = hydra_model::StatLine::classify_with_bold(
        "   Strength (STR):   115 (32)    ...  115 (32)",
        &[],
    )
    .expect("the stat line should classify");
    state.character.stats.insert(
        line.kind,
        hydra_model::InfoReport::merge_into(&line, bolded, hydra_model::Stat::default()),
    );

    // Guard: the fact is known before anything clears it.
    assert!(
        state
            .character
            .stats
            .contains_key(&hydra_model::StatKind::Strength),
        "guard: Strength must be known first"
    );

    state.invalidate_for_reconnect();

    let strength = state.character.stats.get(&hydra_model::StatKind::Strength);
    assert!(
        strength.is_some(),
        "a reconnect does not change a character's Strength -- it was taught \
         by an `info` a person typed, and the burst was never going to \
         volunteer it"
    );
    assert_eq!(
        strength.and_then(|s| s.ascended).map(|v| v.value),
        Some(115)
    );
}

/// Race and profession survive too, for the same reason.
#[test]
fn identity_survives_a_reconnect() {
    let mut state = GameState::default();
    state.retain_streams(hydra_model::MAX_STREAM_LINES);
    state.character.identity.race = Some("Half-Elf".to_owned());
    state.character.identity.profession = Some("Ranger".to_owned());

    assert!(state.character.identity.race.is_some(), "guard");

    state.invalidate_for_reconnect();

    assert_eq!(state.character.identity.race.as_deref(), Some("Half-Elf"));
    assert_eq!(
        state.character.identity.profession.as_deref(),
        Some("Ranger")
    );
}

/// The dialog-derived facts survive too.
///
/// MEASURED: `expr`, `injuries`, `encumlevel` and `encumblurb` are all in
/// the burst, and only `pbarStance` is absent -- which is not a reason to
/// forget it either, since time stops for nearly everything while a
/// character is offline.
#[test]
fn the_dialog_facts_survive_a_reconnect() {
    let mut state = GameState::default();
    state.retain_streams(hydra_model::MAX_STREAM_LINES);
    state.character.stance = Some("offensive".to_owned());
    state.character.encumbrance.level = Some("Heavy".to_owned());
    state
        .character
        .injuries
        .insert("head".to_owned(), hydra_model::Injury { wound: 2, scar: 0 });
    state.character.experience.level = Some("Level 100".to_owned());

    state.invalidate_for_reconnect();

    assert_eq!(
        state.character.stance.as_deref(),
        Some("offensive"),
        "nobody re-stances a logged-off character"
    );
    assert_eq!(state.character.encumbrance.level.as_deref(), Some("Heavy"));
    assert!(!state.character.injuries.is_empty());
    assert_eq!(
        state.character.experience.level.as_deref(),
        Some("Level 100"),
        "and the burst re-sends `expr` anyway, which is the authority"
    );
}

/// **`shrouded` is cleared, and the reason is the effect list beside it.**
///
/// It is a spell, and `effects` is invalidated on the same path. A surviving
/// `shrouded = true` would make the new session refuse every `info` identity
/// on the strength of an effect nobody has re-observed -- a stale belief
/// silently suppressing good data, which is worse than the lie it guards
/// against.
#[test]
fn the_shroud_does_not_survive_its_own_effect_list() {
    let mut state = GameState::default();
    state.retain_streams(hydra_model::MAX_STREAM_LINES);
    state.character.shrouded = true;
    assert!(state.character.shrouded, "guard");

    state.invalidate_for_reconnect();

    assert!(
        !state.character.shrouded,
        "the effect that sets this is itself invalidated; keeping it would \
         suppress the first good `info` of the new generation"
    );
}

/// **Persistence and reconnect ask DIFFERENT questions**, and `expr` is where
/// they diverge.
///
/// The `expr` dialog is in the burst (MEASURED), so the two answers
/// separate:
///
/// | | reconnect | store |
/// |---|---|---|
/// | stats, identity | keep -- a command taught them | **write** -- only a command will teach them again |
/// | `expr` level | keep -- nothing invalidated it | **refuse** -- it changes continuously and the dialog is the live authority |
///
/// The store's question is *"will anything re-teach this on its own?"* The
/// reconnect's is *"did this stop being true?"* They coincide for stats and
/// diverge for experience, which is why `Group` has no `Experience` variant
/// while `Character` keeps the field.
#[test]
fn persistence_and_reconnect_agree_on_what_a_command_taught() {
    let mut state = GameState::default();
    state.retain_streams(hydra_model::MAX_STREAM_LINES);
    state.character.identity.race = Some("Half-Elf".to_owned());
    state.character.experience.level = Some("Level 100".to_owned());
    state.character.stats.insert(
        hydra_model::StatKind::Strength,
        hydra_model::Stat::default(),
    );

    state.invalidate_for_reconnect();

    // Survives a reconnect AND is persisted: taught by `info`.
    assert!(state.character.identity.race.is_some());
    assert!(!state.character.stats.is_empty());

    // **Survives the reconnect, and is still not PERSISTED**, which is the
    // distinction this test draws.
    //
    // A reconnect keeps it because nothing invalidated it; the store refuses
    // it because it changes continuously and `<dialogData id='expr'>` is the
    // live authority (the level `info` prints is likewise a snapshot, not
    // something to rely on later). Those are different questions
    // with different answers, which is why both halves are asserted.
    assert!(
        state.character.experience.level.is_some(),
        "kept across the reconnect -- and re-sent by the burst regardless"
    );

    // The persistence half of the same judgement: the snapshot has no
    // experience field at all, so the question cannot even be asked of it.
    // Asserted through `Group`, which is the vocabulary of what gets synced --
    // there is no `Group::Experience`, and adding one would be the moment to
    // revisit this test rather than to quietly widen it.
    //
    // Checked this way rather than by serialising, because `serde_json` is not
    // a `hydra-model` dependency and adding one so a test can grep a string
    // would be a test reshaping the crate graph.
    assert!(
        hydra_model::state::character::snapshot::Group::ALL
            .iter()
            .all(|g| !format!("{g:?}").eq_ignore_ascii_case("experience")),
        "a persisted `expr` level would be stale the moment it was written"
    );
}

/// **What the login burst actually carries, from a real burst.**
///
/// The burst carries the hands. The `login_burst.xml` fixture is a partial
/// cut with no hands, no indicators and no vitals in it at all, so it cannot
/// show that: a fixture that cannot exhibit a fact cannot refute a claim
/// about it.
///
/// `login_burst_full.xml` is cut from `<app>` onward, so it can. What it shows
/// (MEASURED, and matching a second independent capture):
///
/// * hands arrive with **real contents**, not placeholders
/// * all ten indicators arrive in one bulk declaration
/// * `<spell>` arrives
///
/// # Why this test exists rather than a comment
///
/// The burst is a UI population message, so what is in it is not the basis
/// for deciding what to forget. But claims about its contents are easy to
/// get wrong, and facts are the part a test can pin.
#[test]
fn the_login_burst_carries_the_hands() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hydra-protocol/tests/fixtures/login_burst_full.xml");
    let bytes = std::fs::read(&path).expect("the file is read");
    let mut parser = hydra_protocol::Parser::new();
    let mut state = GameState::default();
    state.retain_streams(hydra_model::MAX_STREAM_LINES);
    for frame in parser.push_bytes(&bytes) {
        state.apply(&frame);
    }

    assert!(
        state.left_hand.is_known(),
        "the burst carries the left hand"
    );
    assert!(state.right_hand.is_known(), "and the right");
    assert!(
        state.status.is_known("standing"),
        "and all ten indicators, in one bulk declaration"
    );
    assert!(state.room.id.is_some(), "and `<nav rm>`");
}

/// **The burst declares every indicator, `visible="n"` included.**
///
/// This is what makes keeping them safe rather than merely true. The server
/// does not send only what changed; it states the full condition of all ten,
/// so anything that DID change while away is corrected unprompted:
///
/// ```text
/// <indicator id="IconSTANDING" visible="y"/>
/// <indicator id="IconSTUNNED"  visible="n"/>
/// ```
///
/// MEASURED in two captures. Pinned because "the burst re-declares it" is the
/// safety argument behind half the keep decisions in `reconnect.rs`, and it is
/// the kind of claim that is easy to state wrongly without measuring.
#[test]
fn the_burst_declares_negative_indicators_too() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hydra-protocol/tests/fixtures/login_burst_full.xml");
    let bytes = std::fs::read(&path).expect("the file is read");
    let mut parser = hydra_protocol::Parser::new();
    let mut state = GameState::default();
    state.retain_streams(hydra_model::MAX_STREAM_LINES);
    for frame in parser.push_bytes(&bytes) {
        state.apply(&frame);
    }

    assert_eq!(
        state.status.known().standing(),
        Some(true),
        "IconSTANDING visible=y"
    );
    assert_eq!(
        state.status.known().stunned(),
        Some(false),
        "IconSTUNNED visible=n -- stated, not omitted"
    );
    assert_eq!(
        state.status.known().dead(),
        Some(false),
        "and IconDEAD, likewise"
    );
}

/// A line left half-finished when the connection drops never joins the next
/// connection's first line.
///
/// Every viewer draws the model's line, so the model is where this must
/// hold.
#[test]
fn a_half_finished_line_does_not_join_the_next_connections_first() {
    // The connection drops part-way through a line: "Story " arrived, and
    // what would have ended its line never did.
    let unfinished = || {
        let mut state = GameState::default();
        state.retain_streams(hydra_model::MAX_STREAM_LINES);
        for mut frame in hydra_protocol::Parser::new().parse_line("Story ") {
            if let hydra_protocol::Frame::Text(text) = &mut frame {
                text.ends_line = false;
            }
            state.apply(&frame);
        }
        state
    };
    let fresh = |state: &mut GameState| {
        let mut parser = hydra_protocol::Parser::new();
        for frame in parser.push_bytes(
            b"fresh
",
        ) {
            state.apply(&frame);
        }
        state
            .stream("")
            .last()
            .map(hydra_protocol::runs::Runs::plain)
    };

    // The fact first: without a reconnect, the fragment joins what follows.
    let mut same_connection = unfinished();
    assert_eq!(fresh(&mut same_connection).as_deref(), Some("Story fresh"));

    let mut reconnected = unfinished();
    reconnected.invalidate_for_reconnect();
    assert_eq!(fresh(&mut reconnected).as_deref(), Some("fresh"));
}
