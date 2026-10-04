//! The legacy/modern game-host table, used **only** as a retry.
//!
//! Kept apart from the connect in `eaccess::game` because this is pure -- a
//! host and a port in, a host and a port out -- and the connect around it
//! needs a socket.
//!
//! # What this is, and what it deliberately is not
//!
//! Simutronics has changed game endpoints before, and each server has had two
//! spellings:
//!
//! | Legacy | Modern |
//! |---|---|
//! | `gs-plat.simutronics.net:10121` | `storm.gs4.game.play.net:10124` |
//! | `gs3.simutronics.net:4900` | `storm.gs4.game.play.net:10024` |
//! | `gs4.simutronics.net:10321` | `storm.gs4.game.play.net:10324` |
//! | `prime.dr.game.play.net:4901` | `dr.simutronics.net:11024` |
//!
//! Hydra connects to the host the login named, and only on a connect failure
//! tries the other spelling, once. It does **not** rewrite the host
//! pre-emptively:
//!
//! - A pre-emptive rewrite **overrides the server**. If `L` names a host, that
//!   is the server's answer to "where do I connect", and rewriting it means
//!   believing a hard-coded table over the live endpoint. When Simutronics
//!   retires a spelling, the table is wrong and the rewrite makes it
//!   authoritative.
//! - As a **fallback**, the same table can only ever help: it fires when the
//!   server's own answer did not connect, and if the legacy hosts are retired
//!   it simply never fires.
//!
//! # Why the mapping is applied in BOTH directions here
//!
//! Because Hydra does not rewrite, it does not know which spelling `L`
//! returned. Whether the login server still returns legacy hostnames is
//! **unverified**.
//!
//! **A symmetric table does not need the answer.** Each pair has exactly one
//! counterpart whichever side it arrives on, so the fallback is correct for a
//! legacy host, a modern host, and an unknown host (no counterpart, no retry).

/// The instance a login asks for when the player names none: `GST`, the
/// `GemStone` IV test instance, so an unconsidered login lands somewhere a
/// mistake costs nothing.
///
/// Here rather than as a literal at the prompt because an instance code is
/// game-specific data, which belongs under this namespace.
pub const DEFAULT_GAME_CODE: &str = "GST";

/// The games a launcher offers: the code a login asks for, and what a player
/// calls it. `GemStone` only; Platinum, `GSX`, is retired
/// (`weblogin/instance.rs`). Here for the reason [`DEFAULT_GAME_CODE`] is.
pub const GAMES: [(&str, &str); 3] = [
    ("GS3", "Prime"),
    ("GSF", "Shattered"),
    ("GST", "Prime Test"),
];

/// The instance each game names itself once logged in, which a character's
/// files are named by (`<app game=...>`, the model's `instance`): the code a
/// login asks for, and that name. Prime is VERIFIED in the committed
/// fixtures (`<app char="Baelor" game="Prime" ...>`); Shattered and Test are
/// the names the model knows.
pub const INSTANCES: [(&str, &str); 3] = [("GS3", "Prime"), ("GSF", "Shattered"), ("GST", "Test")];

/// The instance the game `code` names itself, ignoring case: `None` for a
/// code Hydra does not know.
#[must_use]
pub fn instance(code: &str) -> Option<&'static str> {
    INSTANCES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(code.trim()))
        .map(|(_, name)| *name)
}

/// One endpoint pair: the two spellings of the same game server.
type Pair = (&'static str, u16);

/// The table.
///
/// These are observed server endpoints, not derived ones. Expect to update it
/// -- this table is itself the clearest evidence that endpoints change.
const ENDPOINT_PAIRS: &[(Pair, Pair)] = &[
    (
        ("gs-plat.simutronics.net", 10121),
        ("storm.gs4.game.play.net", 10124),
    ),
    (
        ("gs3.simutronics.net", 4900),
        ("storm.gs4.game.play.net", 10024),
    ),
    (
        ("gs4.simutronics.net", 10321),
        ("storm.gs4.game.play.net", 10324),
    ),
    (
        ("prime.dr.game.play.net", 4901),
        ("dr.simutronics.net", 11024),
    ),
];

/// The other spelling of this endpoint, if the table knows one.
///
/// `None` means "no counterpart", which is the common case and is **not** an
/// error: it is what an endpoint outside the table looks like, and the caller's
/// answer to it is to stop rather than to retry.
///
/// Matching is on the **host and the port together**. `storm.gs4.game.play.net`
/// appears three times with three different ports, so a host-only match would
/// be ambiguous; the port is what distinguishes Prime from Platinum from GS3.
#[must_use]
pub fn other_spelling(host: &str, port: u16) -> Option<(&'static str, u16)> {
    ENDPOINT_PAIRS.iter().find_map(|&(legacy, modern)| {
        if (host, port) == legacy {
            Some(modern)
        } else if (host, port) == modern {
            Some(legacy)
        } else {
            None
        }
    })
}

#[cfg(test)]
// Why these live here and not in `tests/eaccess_endpoint_fallback.rs`: every
// assertion below has to SPELL a game hostname, and game hostnames belong under
// `src/gemstone/` -- the same reason the table itself is here. The behavioural
// tests that need no hostname are in the integration test.
mod tests {
    use super::{DEFAULT_GAME_CODE, ENDPOINT_PAIRS, GAMES, INSTANCES, instance, other_spelling};

    /// A launcher's game starts where a login that names none goes.
    #[test]
    fn the_default_game_is_one_a_launcher_offers() {
        assert!(GAMES.iter().any(|(code, _)| *code == DEFAULT_GAME_CODE));
    }

    /// Every game a launcher offers has the instance its files are named
    /// by, found whatever the case of its code.
    #[test]
    fn every_game_names_its_instance() {
        for (code, _) in GAMES {
            assert!(INSTANCES.iter().any(|(known, _)| *known == code), "{code}");
        }
        assert_eq!(instance(" gs3 "), Some("Prime"));
        assert_eq!(instance("GST"), Some("Test"));
        assert_eq!(instance("DR"), None);
    }

    #[test]
    fn every_pair_maps_in_both_directions() {
        // Both directions are needed: Hydra does not rewrite pre-emptively and
        // so cannot know which spelling `L` returned.
        for &(legacy, modern) in ENDPOINT_PAIRS {
            assert_eq!(
                other_spelling(legacy.0, legacy.1),
                Some(modern),
                "{legacy:?} did not map to its modern spelling"
            );
            assert_eq!(
                other_spelling(modern.0, modern.1),
                Some(legacy),
                "{modern:?} did not map back to its legacy spelling"
            );
        }
    }

    #[test]
    fn the_port_distinguishes_three_rows_that_share_a_host() {
        // **Why matching is on the pair, not the host.** One modern hostname is
        // the spelling of THREE different servers, and only the port tells them
        // apart. A host-only match would send a Platinum player to the GS3
        // fallback.
        let shared: Vec<_> = ENDPOINT_PAIRS
            .iter()
            .filter(|(_, modern)| modern.0 == ENDPOINT_PAIRS[0].1.0)
            .collect();
        assert_eq!(
            shared.len(),
            3,
            "the table's shape changed; re-read this test"
        );

        for &&(legacy, modern) in &shared {
            assert_eq!(
                other_spelling(modern.0, modern.1),
                Some(legacy),
                "{modern:?} resolved to the wrong row -- the port was ignored"
            );
        }
    }

    #[test]
    fn the_mapping_is_an_involution() {
        // Applying it twice returns the original. This is the property that
        // makes ONE symmetric table safe to use without knowing which side you
        // started on: no row may have a counterpart whose own counterpart is a
        // third thing. `connect_with_fallback` relies on it -- it looks up a
        // counterpart without ever asking which direction it just went.
        for &(legacy, modern) in ENDPOINT_PAIRS {
            for (host, port) in [legacy, modern] {
                let (back_host, back_port) =
                    other_spelling(host, port).expect("a table row must have a counterpart");
                assert_eq!(
                    other_spelling(back_host, back_port),
                    Some((host, port)),
                    "{host}:{port} did not round-trip"
                );
            }
        }
    }

    #[test]
    fn a_known_host_on_an_unknown_port_has_no_counterpart() {
        // The pair must match whole. A right host with a wrong port is not a
        // row, and guessing a counterpart would retry against a server the
        // table has no evidence about.
        let (host, port) = ENDPOINT_PAIRS[0].1;
        assert_eq!(other_spelling(host, port.wrapping_add(1)), None);
    }

    #[test]
    fn the_host_match_is_exact_not_a_prefix_or_suffix() {
        // A loose match would let an attacker-chosen hostname that merely
        // ENDS with a table entry map to a real endpoint.
        let (host, port) = ENDPOINT_PAIRS[0].0;
        assert_eq!(other_spelling(&format!("evil-{host}"), port), None);
        assert_eq!(other_spelling(&format!("{host}.evil.example"), port), None);
        assert_eq!(
            other_spelling(host.split('.').next().expect("a dotted host"), port),
            None
        );
    }
}
