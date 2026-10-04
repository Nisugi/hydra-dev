//! The handshake itself: the `K A M F G P C L` sequence over TLS.
//!
//! Everything here touches the **eaccess** socket. The pure half -- the types,
//! the hash and the field parsers -- is in [`super::wire`], and that split is
//! what makes the parsers testable at all. The *game* socket that this
//! sequence's [`LaunchPayload`] points at is in [`super::game`].
//!
//! Read [`super`] for why `EAccess` lives in `hydra-net` and for the rule that
//! no test logs in, which governs every function below.

use super::pin::open_pinned;
use super::refusal::{describe_launch_refusal, launch_refusal_is_fatal};
use super::wire::hash_password;
use super::wire::{
    Credentials, EACCESS_HOST, EACCESS_PORT, EaccessError, LaunchPayload, READ_BUF,
    character_names, err, expect_echo, is_launch_ok, offered_game_codes, parse_launch, redact,
    redact_char_code, resolve_char_code,
};
use crate::bytes::ByteSource;
use std::path::Path;

/// How long one stage may wait for its answer.
///
/// **Every read has its own deadline.** A whole-exchange watchdog alone would
/// leave the TLS handshake and every protocol read unbounded underneath it.
///
/// 10s, the value a working login was measured against.
///
/// # This is a deadline, and a deadline is not `set_read_timeout`
///
/// Every wait must be cancellable, and a socket option is not. But every wait
/// must also have a deadline: no unbounded `await`. Dropping the socket
/// option without a replacement would leave every read unbounded.
///
/// `tokio::time::timeout` satisfies both: it is a deadline *and* it is
/// cancellable, because dropping the future cancels the read with it. The two
/// goals are not in conflict.
const STAGE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

/// How long the server's hash key is: 32 bytes on every login captured, read
/// whole in one record. A reply of any other length is refused as this
/// attempt's, before it is hashed with.
const KEY_LEN: usize = 32;

/// One read, bounded by [`STAGE_DEADLINE`].
///
/// **No response carries a terminator** -- not `\n`, not `\r\n` -- so there
/// is nothing to scan for. We take what the socket gives and dispatch on the
/// leading command letter.
///
/// The deadline names the stage it expired in. Without it a server that
/// accepts a command and never answers leaves the program sitting with the
/// *previous* stage's banner on screen, and the user cannot tell a hang from a
/// slow link. A bad login must fail cleanly, naming the stage -- not hang.
async fn read_response(
    conn: &mut impl ByteSource,
    stage: &'static str,
) -> Result<String, EaccessError> {
    let mut buf = vec![0u8; READ_BUF];
    let read = tokio::time::timeout(STAGE_DEADLINE, conn.read(&mut buf))
        .await
        .map_err(|_elapsed| {
            err(
                stage,
                format!(
                    "no response within {STAGE_DEADLINE:?}. The command was \
                     accepted but never answered, or the link stalled."
                ),
            )
        })?;
    let n = read.map_err(|e| err(stage, e))?;
    if n == 0 {
        return Err(err(stage, "connection closed by peer (0 bytes)"));
    }
    Ok(String::from_utf8_lossy(&buf[..n]).into_owned())
}

/// Send one line, as **one** write.
///
/// [`ByteSource::write_all`] carries the single-write contract; this just adds
/// the newline to the same buffer rather than writing it separately.
async fn send(
    conn: &mut impl ByteSource,
    line: &str,
    stage: &'static str,
) -> Result<(), EaccessError> {
    let mut message = Vec::with_capacity(line.len() + 1);
    message.extend_from_slice(line.as_bytes());
    message.push(b'\n');
    conn.write_all(&message).await.map_err(|e| err(stage, e))
}

/// Run the full `K A M F G P C L` handshake and return where the game is.
///
/// Each step's diagnostics go to `progress`, which receives already-redacted
/// lines. A caller that wants them on stderr passes a closure that prints; a
/// caller that wants them nowhere passes one that drops them. Taking a sink
/// rather than printing directly keeps this module free of a policy about
/// where a program's output goes -- and it is what lets the tests below exist
/// at all.
///
/// `pin` is the certificate pin file (`<data dir>/`[`PIN_FILENAME`]): the
/// server's certificate is recorded there on first use and must match it on
/// every later login. See `pin.rs` for why a mismatch is fatal rather than
/// silently re-pinned.
///
/// # Errors
///
/// [`EaccessError`], naming the stage. The failure paths are deliberately
/// specific: a game code the server does not offer, a launch refusal, and a
/// character that is not on the account each produce their own message rather
/// than a generic rejection. A certificate that does not match the pin is a
/// fatal `cert_pin` error naming the file.
///
/// [`PIN_FILENAME`]: super::PIN_FILENAME
///
/// # Panics
///
/// Does not panic.
pub async fn authenticate(
    creds: Credentials<'_>,
    pin: &Path,
    mut progress: impl FnMut(&str),
) -> Result<LaunchPayload, EaccessError> {
    // Three weakenings, all required, all documented on `connect_tls`: no SNI,
    // no cert verification, no hostname check. The cert is self-signed with no
    // chain, so there is nothing to verify against -- the PIN replaces that
    // verification, and is checked before `converse` sends a byte.
    progress(&format!(
        "[stage: tls_handshake] {EACCESS_HOST}:{EACCESS_PORT}, no SNI"
    ));
    let mut conn = open_pinned(EACCESS_HOST, EACCESS_PORT, pin, &mut progress).await?;

    let launch = converse(&mut conn, creds, &mut progress).await;

    // The eaccess socket has done its job -- or failed at it. Close it either
    // way: the game socket is a different connection, and leaving this one
    // open is a leaked socket for the whole life of the session.
    let _ = conn.shutdown().await;

    launch
}

/// The `K A M F G P C L` conversation, over any [`ByteSource`].
///
/// # Why this is split from [`authenticate`]
///
/// So that a test can hold the other end. Every decision below -- the key used
/// whole, a code `M` does not list refused fatally, a strange `L` redacted --
/// would otherwise be reachable only through `connect_tls`, which no test may
/// call. A test that pins "the key is used whole" by calling
/// [`hash_password`] directly stays green with a trim added at the one call
/// site that matters. Driving the conversation over
/// [`crate::AnsweringSource`] closes that: `handshake_tests.rs` scripts each
/// server reply and reads back the bytes this function actually wrote.
///
/// Generic rather than `&mut dyn`: `ByteSource`'s methods return `impl Future`,
/// so it is not object-safe, and the generic costs one monomorphisation per
/// caller -- `LiveSource` in production, `AnsweringSource` under test.
pub(super) async fn converse(
    conn: &mut impl ByteSource,
    creds: Credentials<'_>,
    progress: &mut impl FnMut(&str),
) -> Result<LaunchPayload, EaccessError> {
    prove_identity(conn, creds, progress).await?;
    select_instance(conn, creds, progress).await?;
    let char_code = resolve_character(conn, creds, progress).await?;
    launch_character(conn, &char_code, progress).await
}

/// Ask which characters an account has on one game: the handshake's `K A M F
/// G P C`, stopping before `L` launches anything.
/// The window's login lists them; playing one logs in afresh, as a reconnect
/// must. `creds.character` is not read.
///
/// # Errors
///
/// As [`authenticate`]'s, as far as `C`: a wrong password is `A`'s refusal,
/// and counts against the account as any login's does.
pub async fn list_characters(
    creds: Credentials<'_>,
    pin: &Path,
    mut progress: impl FnMut(&str),
) -> Result<Vec<String>, EaccessError> {
    progress(&format!(
        "[stage: tls_handshake] {EACCESS_HOST}:{EACCESS_PORT}, no SNI"
    ));
    let mut conn = open_pinned(EACCESS_HOST, EACCESS_PORT, pin, &mut progress).await?;
    let listed = list(&mut conn, creds, &mut progress).await;
    // Closed once the list is in: nothing waits on this connection.
    let _ = conn.shutdown().await;
    listed
}

/// The `K A M F G P C` conversation over any [`ByteSource`]: what
/// [`list_characters`] runs, without the connect, as [`converse`] is
/// [`authenticate`]'s.
pub(super) async fn list(
    conn: &mut impl ByteSource,
    creds: Credentials<'_>,
    progress: &mut impl FnMut(&str),
) -> Result<Vec<String>, EaccessError> {
    prove_identity(conn, creds, progress).await?;
    select_instance(conn, creds, progress).await?;
    send(conn, "C", "c_request").await?;
    let c = read_response(conn, "c_response").await?;
    expect_echo(&c, 'C', "c_response")?;
    Ok(character_names(&c).into_iter().map(str::to_owned).collect())
}

/// `K` then `A`: get the server's hash key, and prove we know the password.
///
/// One of the steps [`converse`] runs. Kept apart so that no scope holds more
/// than a few single-letter bindings (`a`, `m`, `f`, `g`, `c`, `l` -- one per
/// protocol letter). The letters stay: the response to `A` being called `a` is
/// the clearest name available, once only one of them is in scope at a time.
async fn prove_identity(
    conn: &mut impl ByteSource,
    creds: Credentials<'_>,
    progress: &mut impl FnMut(&str),
) -> Result<(), EaccessError> {
    send(conn, "K", "k_request").await?;
    // Read as BYTES, not through `read_response`: the key is key material and
    // need not be valid UTF-8 (a captured key contained 0x7F), so a
    // `from_utf8_lossy` round trip could alter it before the XOR. Bounded by
    // the same [`STAGE_DEADLINE`] as every other read.
    let key_raw = {
        let mut buf = vec![0u8; READ_BUF];
        let n = tokio::time::timeout(STAGE_DEADLINE, conn.read(&mut buf))
            .await
            .map_err(|_elapsed| {
                err(
                    "k_response",
                    format!("no hash key within {STAGE_DEADLINE:?}"),
                )
            })?
            .map_err(|e| err("k_response", e))?;
        if n == 0 {
            return Err(err("k_response", "connection closed reading the hash key"));
        }
        buf.truncate(n);
        buf
    };
    // **The key is used WHOLE. Nothing is trimmed off it.**
    //
    // A capture settled it: `K` answers 32 random bytes, **not printable
    // ASCII** (one contained DEL), with no trailing newline, so the hash loop
    // consumes exactly the bytes sent. The key is 32 bytes of RANDOM BINARY
    // with no terminator, so a leading `0x09`, `0x0A`, `0x0D` or `0x20` is an
    // ordinary key byte and not framing.
    //
    // Trimming one shifts every XOR index by one. Nothing errors: a WRONG
    // PASSWORD goes to the auth server, which answers `PASSWORD`, which is a
    // FATAL stop plus one bad-password strike against the account.
    //
    // 4 of 256 first bytes are whitespace, so a trim would break roughly one
    // login in 64 -- not an exotic case -- and buys nothing in either
    // direction.
    //
    // `handshake_tests.rs` pins it HERE, at the call site, by reading back the
    // `A` line written for a key that starts with 0x20. The vectors in
    // `tests/eaccess_mandated_vectors.rs` pin only the hash's arithmetic, and
    // would stay green with a trim on this line.
    let key = key_raw.as_slice();
    if key.len() != KEY_LEN {
        // Transient: a read that came up short is this attempt's, not the
        // account's. Unchecked, a short key would reach `hash_password`, which
        // would hash against it (a wrong password sent, one strike) or refuse
        // a password longer than it as FATAL, which stops the retries and
        // skips the web login.
        return Err(err(
            "k_response",
            format!(
                "MALFORMED_K_RESPONSE ({} bytes, {KEY_LEN} expected)",
                key.len()
            ),
        ));
    }
    progress(&format!(
        "[stage: k_response] {} bytes, used whole (not printed -- key material)",
        key.len()
    ));

    // The hashed password is ARBITRARY BYTES, not UTF-8. Routing it through a
    // String mangles every byte above 0x7F into U+FFFD, silently corrupting
    // the credential. Build the request as bytes.
    let hashed = hash_password(creds.password.as_bytes(), key)?;
    let mut a_req = Vec::with_capacity(creds.account.len() + hashed.len() + 8);
    a_req.extend_from_slice(b"A\t");
    a_req.extend_from_slice(creds.account.as_bytes());
    a_req.push(b'\t');
    a_req.extend_from_slice(&hashed);
    a_req.push(b'\n');
    conn.write_all(&a_req)
        .await
        .map_err(|e| err("a_request", e))?;

    let a = read_response(conn, "a_response").await?;
    if !a.contains("\tKEY\t") {
        // **Two cases, and they do NOT share a verdict**, and neither echoes
        // the raw body. See `super::reject` for the full argument.
        //
        // In short: a recognised rejection token is the credentials being wrong,
        // which retrying cannot fix and which costs a strike. Anything else is
        // "we do not know what that was", where stopping strands a session whose
        // credentials are good -- the direction `wire.rs` itself calls unsafe.
        let rejection = super::reject::classify_a_rejection(&a);
        let detail = match &rejection {
            super::reject::Rejection::Credentials(token) => {
                format!("authentication rejected by the server: {token}")
            }
            // The body is deliberately absent: an unrecognised reply is the case
            // most likely to be a WAF intercept page or a truncated fragment,
            // and a length is all a diagnostic needs.
            super::reject::Rejection::Divergence { bytes } => format!(
                "unrecognised response to A ({bytes} bytes, body not logged -- it \
                 may be an intercept page). Treated as TRANSIENT: this is not \
                 evidence the credentials are wrong, and stopping here would \
                 strand a session a retry could recover."
            ),
        };
        let error = err("a_response", detail);
        return Err(if rejection.is_fatal() {
            error.fatal()
        } else {
            error
        });
    }
    progress(&format!("[stage: a_response] OK: {}", redact(a.trim())));
    Ok(())
}

/// `M`, `F`, `G`, `P`: check the instance exists, that the account may enter
/// it, and select it.
///
/// **`M` is used as a guard, not for information.** A login can skip it and
/// go from `A` straight to `F`; we send it because it is the only place the
/// server will tell us a game code is wrong.
///
/// REFUSE, don't warn. A code missing from `M` is unrecognised, and the server
/// does **not** say so at the point of use: `F\t{bad}` still answers -- about
/// the account's DEFAULT instance -- so the session silently proceeds pointed
/// at the wrong game and fails four commands later at `L` with PROBLEM 3.
/// MEASURED: `gs3` lowercase produced exactly that chain (F=PREMIUM, C=16
/// slots, L=PROBLEM 3).
async fn select_instance(
    conn: &mut impl ByteSource,
    creds: Credentials<'_>,
    progress: &mut impl FnMut(&str),
) -> Result<(), EaccessError> {
    send(conn, "M", "m_request").await?;
    let m = read_response(conn, "m_response").await?;
    expect_echo(&m, 'M', "m_response")?;
    let codes = offered_game_codes(&m);
    if !codes.contains(&creds.game_code) {
        // FATAL: the server's own list of instances does not contain this code.
        // No number of retries adds one.
        //
        // Without the `.fatal()` the error would default to transient -- and a
        // transient eaccess error falls back to web login, which refuses the
        // same code as `UnsupportedGameCode`, which `carry_forward`
        // deliberately does not treat as a verdict. So a mistyped `GS4` would
        // become a supervisor retrying forever, each attempt a FULL login that
        // sends the password to `A` every 30 seconds: the exact account-lock
        // pattern the mistyped CHARACTER name below is fatal to stop.
        return Err(err(
            "m_response",
            format!(
                "game code {:?} is not offered by the server. Codes are \
                 CASE-SENSITIVE; the server offers: {}. An unrecognised code \
                 does not fail here -- F answers about the account's default \
                 instance instead, and the login fails later at L with an \
                 unrelated-looking PROBLEM.",
                creds.game_code,
                codes.join(", ")
            ),
        )
        .fatal());
    }
    // The WHOLE line, not just the parsed codes. `offered_game_codes` keeps
    // every other field, which drops the human-readable instance names -- and
    // those are what tell the user at a glance whether GST is the instance
    // they meant. A login is one-shot, so a diagnostic dropped here cannot be
    // recovered without a second live login.
    progress(&format!("[stage: m_response] {:?}", m.trim()));
    progress(&format!("[stage: m_response] codes: {}", codes.join(", ")));

    // F: entitlement.
    send(conn, &format!("F\t{}", creds.game_code), "f_request").await?;
    let f = read_response(conn, "f_response").await?;
    expect_echo(&f, 'F', "f_response")?;
    if !["NORMAL", "PREMIUM", "TRIAL", "INTERNAL", "FREE"]
        .iter()
        .any(|t| f.contains(t))
    {
        // FATAL: an entitlement is account state. The fix is a subscription,
        // not another login -- the same reasoning `refusal.rs` gives for
        // PROBLEM 1.
        return Err(err(
            "f_response",
            format!("no entitlement for {}: {}", creds.game_code, f.trim()),
        )
        .fatal());
    }
    // The RAW response, not a parsed field: parsing before seeing it fail
    // turned the server's bare "?" into an innocuous `tier="?"`.
    progress(&format!("[stage: f_response] {:?}", f.trim()));

    // G SELECTS the game; it is not merely an info query.
    // Everything after it -- C's character list, and therefore L -- depends on
    // it having succeeded.
    send(conn, &format!("G\t{}", creds.game_code), "g_request").await?;
    let g = read_response(conn, "g_response").await?;
    expect_echo(&g, 'G', "g_response")?;
    progress(&format!("[stage: g_response] {:?}", g.trim()));

    // P: pricing. TESTED AND DISPROVEN that it is what moves the session: a
    // run with P removed still produced 16 slots and PROBLEM 3. Sent anyway,
    // because a known-working login sends it.
    send(conn, &format!("P\t{}", creds.game_code), "p_request").await?;
    let p = read_response(conn, "p_response").await?;
    // PRINTED, not discarded. Only this response shows an open anomaly: in
    // one capture, `P` asked about **GST** and answered
    // `P\tGSX\t1000\tGSX.EC\t-1\tGS3.P\t2500` -- GST's documented pricing
    // under a **GSX** code, still unexplained. Discarding it here would remove
    // the one place a reader could ever see the echo recur.
    progress(&format!("[stage: p_response] {:?}", p.trim()));
    Ok(())
}

/// `C`: list the account's characters on the selected instance and find the
/// one asked for.
async fn resolve_character(
    conn: &mut impl ByteSource,
    creds: Credentials<'_>,
    progress: &mut impl FnMut(&str),
) -> Result<String, EaccessError> {
    send(conn, "C", "c_request").await?;
    let c = read_response(conn, "c_response").await?;
    expect_echo(&c, 'C', "c_response")?;
    // The second field is the account's MAX CHARACTER SLOTS.
    //
    // **It reflects the account's ENTITLEMENT, not which instance was
    // selected.** Reading 100 as GST and 16 as premium is wrong on any
    // account holding more than one entitlement: such an account may be
    // offered ten codes by `M`, and 16 is simply what its tier grants, on
    // several of them.
    //
    // What a login can show is a *contrast*: 16 where a working login showed
    // 100, for the same account and character. The signal is the
    // disagreement, never the value. A bare count identifies nothing.
    //
    // Context for a human reading a failure, not a check.
    //
    // Nor is the instance confirmed by F, G and P echoing the code that was
    // sent:
    //
    // * `expect_echo` checks the command LETTER only -- `response.starts_with("G\t")`
    //   -- and never the code.
    // * `F` does not echo the code at all. It answers an entitlement word
    //   (`NORMAL`, `PREMIUM`, `TRIAL`, `INTERNAL`, `FREE`), which the arm
    //   above checks for by name.
    // * `P` is not passed to `expect_echo` anywhere; its response is only
    //   printed, as the comment at the `P` send records.
    //
    // So nothing verifies that the instance the server selected is the
    // instance that was asked for. `refusal.rs`'s PROBLEM 3 advice says a
    // rejected `G` produces exactly that failure, which is the case this
    // would catch -- but catching it means comparing `G`'s echoed field to
    // `creds.game_code`, which is a check nobody has written. Left unwritten
    // rather than half-claimed: an unverified assumption stated as a
    // guarantee is worse than one stated as an assumption.
    if let Some(slots) = c.trim().split('\t').nth(2) {
        progress(&format!(
            "[stage: c_response] max slots={slots} for {} (entitlement, not \
             instance -- a count that DISAGREES with a previous login on the \
             same code is the signal, not any particular number)",
            creds.game_code
        ));
    }

    let code = resolve_char_code(&c, creds.character).ok_or_else(|| {
        // FATAL: a MISTYPED CHARACTER NAME retried every 30 seconds sends the
        // password to eaccess indefinitely, which risks locking the account.
        err(
            "resolve_char",
            format!(
                "character {:?} is not on this account's {} list",
                creds.character, creds.game_code
            ),
        )
        .fatal()
    })?;
    // {:?} so a stray control byte in the parsed code is visible rather than
    // invisibly breaking the L request -- and REDACTED, because a character code
    // is `W_<ACCOUNT>_<SLOT>`, and unredacted this line would print the
    // account on every login. The same exposure `redact` covers for the `A`
    // response, but here the account is inside a field rather than a field of
    // its own.
    progress(&format!(
        "[stage: resolve_char] code={:?}",
        redact_char_code(code)
    ));
    Ok(code.to_owned())
}

/// `L`: launch, and read back where the game is.
///
/// The success guard MUST be `L\tOK`, not `^L\t`. A refusal is
/// `L\tPROBLEM\t<n>`, which also starts with `L\t`; a loose guard accepts it
/// and then parses a garbage launch payload.
async fn launch_character(
    conn: &mut impl ByteSource,
    char_code: &str,
    progress: &mut impl FnMut(&str),
) -> Result<LaunchPayload, EaccessError> {
    send(conn, &format!("L\t{char_code}\tSTORM"), "l_request").await?;
    let l = read_response(conn, "l_response").await?;
    if !is_launch_ok(&l) {
        // Fatal for sub-codes 1-3 and NOT for 4: `launch_refusal_is_fatal`
        // reads them one at a time, because "the account service failed while
        // assigning the character" is a hiccup and the other three are not.
        let error = err("l_response", describe_launch_refusal(&l));
        return Err(if launch_refusal_is_fatal(&l) {
            error.fatal()
        } else {
            error
        });
    }
    progress(&format!("[stage: l_response] {}", redact(l.trim())));
    parse_launch(&l)
}

#[cfg(test)]
#[path = "handshake_tests.rs"]
mod handshake_tests;
