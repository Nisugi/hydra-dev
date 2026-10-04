//! Which page to scrape, and which host the answer must name.
//!
//! The web flow has **its own game-code table**, and it is not the `eaccess` one:
//! `GemStone` Prime is `GS3` over eaccess and **`GS4`** here. Everything else
//! observed so far passes through unchanged, which is exactly why the one
//! exception has to be a table rather than an assumption.
//!
//! # Two things the table pins, for two different reasons
//!
//! 1. **`character_list_path`** -- the page whose HTML carries the character
//!    radio inputs. This is *not* derivable from the family: a Shattered-only
//!    character appears on `/gs4/play/playf.asp` and **not at all** on
//!    `GemStone` Prime's `/gs4/play/home.asp` (confirmed live). Scraping the
//!    family's generic page would report "no such character" for a character
//!    that exists.
//! 2. **`expected_host` / `expected_port`** -- what the final redirect must
//!    name. The launch URL is attacker-visible input by the time we parse it,
//!    and it decides where the client opens a socket and hands over a key.
//!    Pinning turns "trust the redirect" into "verify the redirect".
//!
//! # `GemStone` only, deliberately
//!
//! The web flow also serves `DR`, `DRT`, `DRX` and `DRF`. Those are **not**
//! here: `DragonRealms` support is deferred all-or-nothing, and an unreachable
//! DR row here would be the first piece of the structure that deferral avoids.
//! The one DR row Hydra does carry is in
//! [`endpoint`](crate::gemstone::endpoint), where it is one row of a table
//! kept whole rather than a standalone entry -- see that module's header.
//!
//! `GSX` (`GemStone` Platinum) is absent because the instance is **retired**.

/// One `GemStone` instance, as the web flow sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instance {
    /// The eaccess-style code the caller asks for, e.g. `GS3`.
    pub game_code: &'static str,
    /// The code the **web** flow wants in its form post. Differs for Prime.
    pub web_game_code: &'static str,
    /// The game family, lowercase -- the path prefix for the login pages.
    pub family: &'static str,
    /// The page whose HTML carries this instance's character list.
    pub character_list_path: &'static str,
    /// The host the final redirect must name, exactly.
    pub expected_host: &'static str,
    /// The port the final redirect must name, exactly.
    pub expected_port: u16,
}

/// The `GemStone` instances confirmed live.
///
/// Every row here has been exercised end-to-end against the real servers, so
/// every row is pinned and there is no unverified-host path at all.
const INSTANCES: &[Instance] = &[
    Instance {
        game_code: "GS3",
        // **The divergence.** Prime is `GS3` over eaccess and `GS4` here.
        // `GS3` is not accepted by the web layer.
        web_game_code: "GS4",
        family: "gs4",
        character_list_path: "/gs4/play/home.asp",
        expected_host: "storm.gs4.game.play.net",
        expected_port: 10024,
    },
    Instance {
        game_code: "GST",
        web_game_code: "GST",
        family: "gs4",
        character_list_path: "/gs4/play/play_test.asp",
        expected_host: "chimera.simutronics.com",
        expected_port: 10624,
    },
    Instance {
        game_code: "GSF",
        web_game_code: "GSF",
        family: "gs4",
        character_list_path: "/gs4/play/playf.asp",
        expected_host: "storm.gs4.game.play.net",
        expected_port: 10324,
    },
];

/// The instance for an eaccess-style game code.
///
/// `None` means the web flow has no confirmed route for this code, which is a
/// **refusal, not a guess**, rather than an assumed passthrough: the web
/// layer's codes are not always the eaccess ones. Since the one
/// known divergence is silent -- `GS3` is simply not accepted -- guessing would
/// fail at the far end with a worse error.
#[must_use]
pub fn instance_for(game_code: &str) -> Option<&'static Instance> {
    INSTANCES.iter().find(|i| i.game_code == game_code)
}

impl Instance {
    /// The page a successful login redirects to.
    #[must_use]
    pub fn okay_page(&self) -> String {
        format!("/{}/play/home.asp", self.family)
    }

    /// The page a failed login redirects to.
    ///
    /// **The redirect target is the pass/fail signal**, which is why this is
    /// built rather than matched loosely: the `Location` header's path is
    /// compared against the two page params sent, and body text is never parsed
    /// for control flow.
    #[must_use]
    pub fn error_page(&self) -> String {
        format!("/{}/login_error.asp", self.family)
    }
}
