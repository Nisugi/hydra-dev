//! The `EAccess` login handshake: account and password in, game host and key out.
//!
//! `plan/10-eaccess-spec.md` is the protocol; this is the port of it, and of
//! the spike that proved it (`spike/eaccess-spike/src/main.rs`). The sequence
//! is `K A M F G P C L` over one TLS connection, and its product is a
//! [`LaunchPayload`] -- a plain TCP host, a port, and a one-shot key.
//!
//! # Why this is in `hydra-net`
//!
//! **AMENDED 2026-09-18 (author's call), Milestone 1 Step 2.** `plan/12` §2's
//! crate table assigned `EAccess` to no crate, while `plan/12` §7.1 put
//! "`EAccess` login (`10`, incl. the spike)" *In* for Milestone 1 -- so a home
//! had to be chosen, and the reasoning below is why it is here.
//!
//! **That gap is now closed.** `plan/12:75` reads "transport, `EAccess` login,
//! recording, config", so the table names this crate explicitly and the
//! paragraph above is history rather than a live justification. Corrected
//! 2026-09-19: it still claimed the assignment was missing.
//!
//! It is here because **nothing in this module knows what a `Frame` is**,
//! which is exactly the line `crate`'s own header draws around this layer.
//! `EAccess` speaks tab-delimited fields over TLS and stops the moment the game
//! socket opens; it never sees game markup. `LiveSource::connect_tls` was
//! already here for its transport, and `native-tls` was already a dependency
//! of this crate for the same reason.
//!
//! The cost is recorded rather than hidden: the `cena` binary gains a direct
//! `hydra-net` edge, four layers below it, which
//! `crates/cena-arch-tests/tests/layering.rs` calls out as the shortcut the
//! graph exists to prevent. Taken deliberately, with the alternative
//! (`cena-session::login`, no edge change) considered and declined: it would
//! put a protocol `cena-session` does not otherwise speak inside the session,
//! and make the login unrunnable without first constructing one.
//!
//! # Rewritten async, not ported line for line
//!
//! The spike is blocking `std::net` with `set_read_timeout`
//! (`spike/eaccess-spike/src/main.rs:23-24`). `plan/12` §5.5 requires every
//! wait to be cancellable and a timeout is not a cancellation, so the I/O is
//! rewritten on `LiveSource`. What is ported **verbatim** is the knowledge:
//! every refusal below was paid for in debugging on 2026-09-18, and each one
//! turns a failure that points somewhere else into a failure that names its
//! own cause.
//!
//! # BUILT, NOT RUN
//!
//! `CLAUDE.md` forbids logging into a live game service without the author
//! present, and `plan/12` §7.2 criterion 1 is the one criterion Milestone 1
//! does not exercise in this workspace. **No test here calls
//! [`authenticate`]**, and none may.
//!
//! # Layout
//!
//! `wire` is the **pure** half: the types that cross the wire and the
//! functions that read its fields. Every one is covered by
//! `tests/eaccess_wire.rs`, because a live login is a terrible place to find
//! an off-by-one and `CLAUDE.md` forbids running one to find out.
//! `handshake` is the half that touches a socket. Its **connect** is checked
//! by the author's eyes, once; its **conversation** is not left to them any
//! more. `handshake::converse` runs `K A M F G P C L` over any `ByteSource`,
//! and `handshake_tests.rs` drives it against a scripted `AnsweringSource` --
//! because three review findings (the key trimmed at the call site, an `M`
//! refusal that was never fatal, an `L` quoted unredacted) sat in exactly the
//! code a pure-function test cannot see.
//! `pin` opens the TLS connection and checks its certificate against the
//! stored pin before `handshake` may send anything on it -- trust on first
//! use, and a FATAL refusal on change, unlike Lich's silent re-pin.

mod fallback;
mod game;
mod handshake;
mod pin;
mod refusal;
mod reject;
mod wire;

pub use crate::gemstone::endpoint::other_spelling;
pub use fallback::{Prefer, Provider, authenticate_via};
pub use game::connect_game;
pub use handshake::{authenticate, list_characters};
pub use pin::PIN_FILENAME;
pub use refusal::{describe_launch_refusal, launch_refusal_is_fatal};
pub use reject::{Rejection, classify_a_rejection};
pub use wire::{
    CLIENT_BANNER, Credentials, EaccessError, LaunchPayload, character_names, expect_echo,
    hash_password, is_launch_ok, offered_game_codes, parse_launch, redact, redact_char_code,
    resolve_char_code,
};
