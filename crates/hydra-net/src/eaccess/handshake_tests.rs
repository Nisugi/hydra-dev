//! The handshake, driven end to end over a scripted server. No network.
//!
//! # Why these exist when `tests/eaccess_*.rs` already do
//!
//! Every test there calls a PURE function -- `hash_password`, `redact`,
//! `describe_launch_refusal` -- and asserts what it returns. None of them can
//! see what the handshake does with that function, and real defects live
//! exactly in that gap:
//!
//! - **"The key is used whole"**, pinned by calling `hash_password` with a
//!   whole key, cannot fail: a trim at the CALL SITE in `prove_identity` would
//!   leave the whole suite green.
//! - **The `M` refusal must be FATAL**, and only a test that builds the error
//!   the handshake builds can tell whether `.fatal()` is called.
//! - **An unrecognised `L` must not reach stderr unredacted**, and a function
//!   whose own tests only ever feed it `PROBLEM` lines cannot show that.
//!
//! So these drive [`converse`] -- the conversation `authenticate` runs, minus
//! the TLS connect -- over [`AnsweringSource`], which answers each command with
//! a scripted reply and records every byte written. Nothing here opens a
//! socket, and `authenticate` itself is never called.

use super::{converse, list};
use crate::answering::{AnsweringSource, TranscriptHandle};
use crate::eaccess::wire::{Credentials, EaccessError, LaunchPayload, hash_password};

/// Test credentials. Nothing real: real credentials never go in the tree.
///
/// The password is DIGITS on purpose. `TranscriptHandle::lines` reads the
/// written bytes through `from_utf8_lossy`, so a hashed byte above 0x7F would
/// collapse to U+FFFD and two different wrong hashes could compare equal. With
/// `p - 32` in `0x10..=0x19` and every key byte below `0x40`, each hashed byte
/// is `((p - 32) ^ k) + 32`, which stays in printable ASCII -- so the
/// comparison below is byte-exact, not merely lossy-equal.
fn creds(game_code: &str) -> Credentials<'_> {
    Credentials {
        account: "TESTACCT",
        password: "0123456789",
        character: "Testchar",
        game_code,
    }
}

/// A 32-byte key whose FIRST byte is `0x20`.
///
/// The exact case a trim would break: 32 bytes of random binary in which a
/// leading space is data, not framing. The rest are distinct so a one-byte
/// shift changes every hashed byte, not just the first.
fn key_with_leading_space() -> Vec<u8> {
    let mut key = vec![b' '];
    key.extend(1u8..32);
    key
}

/// The server's side of a successful login on `GS3`, with `key` as `K`'s reply.
///
/// The `A` reply is the source's DEFAULT reply rather than a scripted one,
/// because its command line carries the hash and so cannot be matched by an
/// exact string. Every other command's reply is matched on the command sent,
/// which is itself an assertion: if the handshake sends `F\tgs3`, nothing
/// answers it and the read times out naming the stage.
fn scripted_server(key: &[u8], l_reply: &str) -> (AnsweringSource, TranscriptHandle) {
    listing_server(key, "C\t1\t1\t0\t0\tW_TESTACCT_000\tTestchar", l_reply)
}

/// [`scripted_server`], with `c_reply` as the account's characters.
fn listing_server(key: &[u8], c_reply: &str, l_reply: &str) -> (AnsweringSource, TranscriptHandle) {
    let (source, script) =
        AnsweringSource::new(b"A\tTESTACCT\tKEY\t0123456789abcdef0123456789abcdef\tTest Holder");
    script.answer("K", key);
    // Instance NAMES are placeholders: game names live in the `gemstone`
    // module, and nothing here reads them.
    script.answer("M", b"M\tGS3\tPrime\tGST\tTest");
    script.answer("F\tGS3", b"F\tNORMAL");
    script.answer("G\tGS3", b"G\tPrime\t0\t");
    script.answer("P\tGS3", b"P\tGS3\t1495\tGS3.P\t2500");
    script.answer("C", c_reply.as_bytes());
    script.answer("L\tW_TESTACCT_000\tSTORM", l_reply.as_bytes());
    (source, script)
}

const L_OK: &str = "L\tOK\tUPPORT=5535\tGAME=STORM\tGAMECODE=GS\tFULLGAMENAME=Prime\t\
                    GAMEFILE=STORM.EXE\tGAMEHOST=gamehost.example.net\tGAMEPORT=10024\t\
                    KEY=0123456789abcdef0123456789abcdef";

/// Run the conversation, collecting the progress lines it would have printed.
async fn run(
    source: &mut AnsweringSource,
    creds: Credentials<'_>,
) -> (Result<LaunchPayload, EaccessError>, Vec<String>) {
    let mut printed = Vec::new();
    let result = converse(source, creds, &mut |line: &str| {
        printed.push(line.to_owned());
    })
    .await;
    (result, printed)
}

#[tokio::test(start_paused = true)]
async fn the_a_request_carries_the_hash_of_the_whole_key_as_sent() {
    // **Pinned at the call site.** The key's first byte is 0x20.
    // What reaches the wire must be the hash against all 32 bytes -- so a trim
    // anywhere between the read and the XOR changes this line, and fails it.
    let key = key_with_leading_space();
    let (mut source, script) = scripted_server(&key, L_OK);

    let (result, _) = run(&mut source, creds("GS3")).await;
    let launch = result.expect("the scripted login must succeed");
    assert_eq!(launch.gamehost, "gamehost.example.net");

    let whole = hash_password(b"0123456789", &key).expect("the whole key hashes");
    let trimmed = hash_password(b"0123456789", &key[1..]).expect("the trimmed key hashes");
    assert_ne!(
        whole, trimmed,
        "the fixture must make a trim VISIBLE, or this test proves nothing"
    );
    let expected = format!(
        "A\tTESTACCT\t{}",
        String::from_utf8(whole).expect("the digits password hashes to ASCII")
    );

    let lines = script.lines();
    assert_eq!(lines.first().map(String::as_str), Some("K"));
    assert_eq!(
        lines.get(1),
        Some(&expected),
        "the A request is not the hash of the key AS SENT. The K reply is 32 \
         bytes of random binary with no terminator: a leading 0x20 is data, \
         and trimming it sends a wrong password -- a FATAL stop and a bad-password strike on roughly one login in 64."
    );
}

/// A `K` reply that is not 32 bytes is this attempt's fault, refused before
/// anything is hashed with it and without a strike: nothing after `K` is
/// sent, and the error is not fatal.
#[tokio::test(start_paused = true)]
async fn a_hash_key_of_the_wrong_length_is_refused_as_transient() {
    for key in [&key_with_leading_space()[..20], &[7u8; 33][..]] {
        let (mut source, script) = scripted_server(key, L_OK);
        let (result, _) = run(&mut source, creds("GS3")).await;
        let error = result.expect_err("a key of the wrong length");
        assert_eq!(error.stage, "k_response", "{error}");
        assert!(!error.fatal, "{error}");
        assert!(error.to_string().contains("32 expected"), "{error}");
        assert_eq!(script.lines(), ["K"], "nothing sent after K");
    }
}

#[tokio::test(start_paused = true)]
async fn a_game_code_the_server_does_not_offer_is_fatal() {
    // A mistyped code -- web login's spelling of Prime is the likeliest. M
    // does not list it. Transient here would mean: fall back to web login,
    // which refuses it as `UnsupportedGameCode`, which does not stop the
    // ladder -- so a full login, password and all, every 30 seconds, forever.
    let (mut source, script) = scripted_server(&key_with_leading_space(), L_OK);

    let (result, _) = run(&mut source, creds("GSQ")).await;
    let error = result.expect_err("GSQ is not offered by M");

    assert_eq!(error.stage, "m_response");
    assert!(
        error.fatal,
        "a code the server's own instance list does not contain was marked \
         retryable. No retry adds it to the list; each one resends the \
         password. {error}"
    );
    // And it stopped AT M: nothing after it was sent against the wrong
    // instance. K, A, M -- three writes.
    assert_eq!(script.written_count(), 3, "{:?}", script.lines());
}

#[tokio::test(start_paused = true)]
async fn an_unrecognised_l_reply_is_redacted_before_it_is_quoted() {
    // Neither `L\tOK` nor `L\tPROBLEM`, and carrying a key --
    // the shape nobody planned for is the one nobody redacted. The detail goes
    // to stderr and into the session's `.log`.
    let l_reply = "L\tHUH\tGAMEHOST=h\tKEY=SECRET-LAUNCH-KEY";
    let (mut source, _script) = scripted_server(&key_with_leading_space(), l_reply);

    let (result, printed) = run(&mut source, creds("GS3")).await;
    let error = result.expect_err("an L that is not OK is a refusal");

    assert_eq!(error.stage, "l_response");
    assert!(
        !error.detail.contains("SECRET-LAUNCH-KEY"),
        "the launch key reached the error detail in the clear: {}",
        error.detail
    );
    assert!(
        error.detail.contains("KEY=<REDACTED>"),
        "redaction must blank the value and keep the shape, so the reply is \
         still diagnosable: {}",
        error.detail
    );
    assert!(
        printed
            .iter()
            .all(|line| !line.contains("SECRET-LAUNCH-KEY")),
        "{printed:?}"
    );
}

/// An account's characters are listed in the server's order, the password
/// proven by `A` on the way, and nothing is launched: `K A M F G P C`, and no
/// `L`.
#[tokio::test(start_paused = true)]
async fn an_accounts_characters_are_listed_and_nothing_launched() {
    let (mut source, script) = listing_server(
        &key_with_leading_space(),
        "C\t2\t2\t0\t0\tW_TESTACCT_000\tTestchar\tW_TESTACCT_001\tOther",
        L_OK,
    );
    let listed = list(&mut source, creds("GS3"), &mut |_: &str| {}).await;
    assert_eq!(
        listed.expect("the scripted account lists"),
        ["Testchar", "Other"]
    );
    let lines = script.lines();
    assert_eq!(lines.len(), 7, "{lines:?}");
    assert_eq!(lines.last().map(String::as_str), Some("C"));
    assert!(lines.iter().all(|line| !line.starts_with('L')), "{lines:?}");
}

/// A game the server does not offer is refused at `M`, as a login's is, and
/// an account with none on that game lists none.
#[tokio::test(start_paused = true)]
async fn a_listing_is_refused_as_a_login_is_and_may_be_empty() {
    let (mut source, _script) = scripted_server(&key_with_leading_space(), L_OK);
    let refused = list(&mut source, creds("GSQ"), &mut |_: &str| {}).await;
    assert_eq!(refused.map_err(|e| e.stage), Err("m_response"));

    let (mut source, _script) = listing_server(&key_with_leading_space(), "C\t0\t2\t0\t0", L_OK);
    let none = list(&mut source, creds("GS3"), &mut |_: &str| {}).await;
    assert_eq!(none.ok(), Some(Vec::new()));
}

/// [`scripted_server`] with `a_reply` as `A`'s reply and `f_reply` as `F`'s.
fn answering(a_reply: &[u8], f_reply: &[u8], l_reply: &str) -> AnsweringSource {
    let (source, script) = AnsweringSource::new(a_reply);
    script.answer("K", &key_with_leading_space());
    script.answer("M", b"M\tGS3\tPrime\tGST\tTest");
    script.answer("F\tGS3", f_reply);
    script.answer("G\tGS3", b"G\tPrime\t0\t");
    script.answer("P\tGS3", b"P\tGS3\t1495\tGS3.P\t2500");
    script.answer("C", b"C\t1\t1\t0\t0\tW_TESTACCT_000\tTestchar");
    script.answer("L\tW_TESTACCT_000\tSTORM", l_reply.as_bytes());
    source
}

const A_OK: &[u8] = b"A\tTESTACCT\tKEY\t0123456789abcdef0123456789abcdef\tTest Holder";

/// Where the conversation stopped, and whether for good.
async fn stopped(mut source: AnsweringSource, character: &str) -> (&'static str, bool) {
    let creds = Credentials {
        character,
        ..creds("GS3")
    };
    let (result, _) = run(&mut source, creds).await;
    let error = result.expect_err("the login stops");
    (error.stage, error.fatal)
}

/// The server naming the password wrong stops the login for good; a reply
/// to `A` nobody recognises is retried.
#[tokio::test(start_paused = true)]
async fn a_refused_password_is_fatal_and_an_unknown_reply_is_not() {
    let refused = answering(b"A\t\tPASSWORD", b"F\tNORMAL", L_OK);
    assert_eq!(stopped(refused, "Testchar").await, ("a_response", true));
    let unknown = answering(b"<html>busy</html>", b"F\tNORMAL", L_OK);
    assert_eq!(stopped(unknown, "Testchar").await, ("a_response", false));
}

/// An account with no entitlement to the game stops for good.
#[tokio::test(start_paused = true)]
async fn no_entitlement_is_fatal() {
    let source = answering(A_OK, b"F\t?", L_OK);
    assert_eq!(stopped(source, "Testchar").await, ("f_response", true));
}

/// A character not on the account stops for good: retried, a mistyped name
/// would send the password every half minute.
#[tokio::test(start_paused = true)]
async fn a_character_not_on_the_account_is_fatal() {
    let source = answering(A_OK, b"F\tNORMAL", L_OK);
    assert_eq!(stopped(source, "Nobody").await, ("resolve_char", true));
}

/// A launch refused for the account stops for good; one refused because the
/// account service failed is retried.
#[tokio::test(start_paused = true)]
async fn a_launch_refusal_is_fatal_but_a_service_failure_is_not() {
    let refused = answering(A_OK, b"F\tNORMAL", "L\tPROBLEM\t1");
    assert_eq!(stopped(refused, "Testchar").await, ("l_response", true));
    let failed = answering(A_OK, b"F\tNORMAL", "L\tPROBLEM\t4");
    assert_eq!(stopped(failed, "Testchar").await, ("l_response", false));
}
