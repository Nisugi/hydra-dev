//! **The host/port table, as a fallback rather than a rewrite.**
//!
//! The game host the server names may be reachable only under another
//! spelling of the same endpoint. `connect_game` retries once against that
//! spelling when the first connect fails; `src/gemstone/endpoint.rs` records
//! why that is the safer choice -- a pre-emptive rewrite overrides the
//! server's own answer, a fallback can only help.
//!
//! # Why this file is nearly empty, and where the rest went
//!
//! Game-name literals belong in the `gemstone` module, so **every assertion
//! that names an endpoint lives in `src/gemstone/endpoint.rs`'s unit tests**.
//! That covers both mapping directions, the port-not-host match, and the
//! exact-match guard.
//!
//! What is left here is the one property that can be stated without naming an
//! endpoint at all -- and it is worth keeping separate, because it is the
//! property a CALLER depends on rather than one the table's rows have.
//!
//! The involution check is not here: probing with invented hostnames passes
//! while matching **nothing**, a test that cannot fail. The property needs a
//! real row as a seed, so it belongs with the rows.
//!
//! # These tests do not connect to anything
//!
//! `other_spelling` is pure. No test reaches a live game service, and the
//! retry arm in `connect_game` is exercised only by running it live -- the
//! same split `eaccess/mod.rs` draws between the pure half and the socket
//! half.

use hydra_net::eaccess::other_spelling;

#[test]
fn an_unknown_endpoint_has_no_counterpart_and_that_is_not_an_error() {
    // The COMMON case, and the one that keeps this safe as endpoints change.
    //
    // `connect_with_fallback` reads `None` as "nothing else to try" and returns
    // the original error, so this is the behaviour that makes a stale table
    // harmless: if every spelling in it is retired, the fallback silently never
    // fires. It cannot send a player somewhere stale, because it only ever runs
    // after the server's own answer already failed to connect.
    assert_eq!(other_spelling("example.invalid", 10324), None);
    assert_eq!(other_spelling("example.invalid", 0), None);
    assert_eq!(other_spelling("", 0), None);
}
