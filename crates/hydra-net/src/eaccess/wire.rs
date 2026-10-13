//! The `EAccess` wire vocabulary: the types that cross it, and the pure
//! functions that read and write its fields.
//!
//! **Everything here is pure**; the handshake that touches a socket is in
//! [`super::handshake`].
//!
//! That split is what makes the sequence testable at all. A live login is a
//! terrible place to discover an off-by-one in the `C` walk or a `split('=')`
//! that truncates a key at its own `=` byte, and no test may run one to find
//! out. Every function here is checked by a test; the socket half is checked
//! only by running it live.

use std::fmt;

/// The login service.
pub(super) const EACCESS_HOST: &str = "eaccess.play.net";
/// The login service port.
pub(super) const EACCESS_PORT: u16 = 7910;

/// The client banner sent to the **game** socket, not to eaccess.
///
/// **THIS STRING IS NOT COSMETIC.** The server keys the feed it serves on
/// this string alone; there is no other negotiation.
///
/// - `/FE:WRAYTH` with a current version is what makes the server serve the
///   **extended feed** -- `<pulse>`, `<exposeContainer>`, and
///   `<inventoryManager>` in reply to `_inventory manager`. The older
///   `/FE:STORMFRONT /VERSION:1.0.1.26` gets the **reduced** feed.
/// - `/VERSION:saga-0.10.4 /P:SAGA` names the newest client the game knows,
///   so a feed the game adds for that client -- the Ebon Gate merchants'
///   `<egMerchant>` -- is not withheld from Hydra.
/// - `/XML`: without it the server sends no markup at all.
pub const CLIENT_BANNER: &str = "/FE:WRAYTH /VERSION:saga-0.10.4 /P:SAGA /XML";

/// Read buffer for one handshake response.
pub(super) const READ_BUF: usize = 8192;

/// What the caller must supply. Borrowed, not owned: nothing here needs to
/// outlive the call, and an owned struct invites being stored.
#[derive(Clone, Copy)]
pub struct Credentials<'a> {
    /// The account name, not the character name.
    pub account: &'a str,
    /// The account password, in the clear. Hashed against the server's key
    /// before it reaches the socket, and never logged.
    pub password: &'a str,
    /// The character to launch, matched case-insensitively against the `C`
    /// list.
    pub character: &'a str,
    /// The instance code. **CASE-SENSITIVE on the wire** -- see
    /// [`authenticate`](super::authenticate)'s `M` check.
    pub game_code: &'a str,
}

/// Deliberately not `Debug`-derived: a derived impl prints the password, and
/// the one place a credential struct reliably leaks is a debug log written in
/// a hurry.
///
/// **The account is redacted as well**, as `WebLoginRequest` and the binary's
/// `LiveConnector` -- the other two holders of the same field -- blank it, and
/// as the wire log registers it for redaction. It is credential-adjacent:
/// half of what is sent at `A`, and embedded in every character code as
/// `W_<ACCOUNT>_<SLOT>`. The character and game code stay visible; they are
/// what a reader diagnosing a login needs.
impl fmt::Debug for Credentials<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("account", &"<REDACTED>")
            .field("password", &"<REDACTED>")
            .field("character", &self.character)
            .field("game_code", &self.game_code)
            .finish()
    }
}

/// Where the game is, and the one-shot key that opens it.
#[derive(Clone)]
pub struct LaunchPayload {
    /// The game host. A plain TCP destination -- **not** the eaccess host and
    /// **not** TLS.
    ///
    /// `String`, not `Option<String>`, **deliberately**. The
    /// character-generator path (`L\t0\tSTORM`) can omit both host and port,
    /// so that `"L\tOK\tKEY=abc\n"` is a valid success. Hydra does not support
    /// that path: no code here sends `L\t0`. Making these `Option` today would
    /// add a `None` arm that every caller must handle and that nothing can
    /// produce. **If the generator is ever added, these two fields become
    /// `Option` in the same commit.**
    pub gamehost: String,
    /// The game port.
    pub gameport: u16,
    // **`GAMECODE` is NOT carried.**
    //
    // Nothing would read it, and it could not be filled consistently. `L`
    // answers with the server's FAMILY code (`GS` for a `GS3` login, VERIFIED
    // in a capture), while the web-login fallback has no `GAMECODE` at all and
    // could only fill it with the REQUESTED code, `GS3`. So one field would
    // hold two different vocabularies depending on which provider ran.
    //
    // Not carried as `None` on the web path either, because an honest field
    // with no reader is still a field with no reader. The need it would serve
    // is telling GemStone from DragonRealms. When that is needed, it comes
    // with its consumer, and `parse_launch` below records the one fact it
    // needs: the value is a family, not an instance.
    /// The session key. One shot, short-lived, and a credential: see this
    /// type's `Debug`.
    pub key: String,
}

/// Redacts the key. The payload is the natural thing to log on a successful
/// login -- "connected to X:Y" -- and the key sits beside the host.
impl fmt::Debug for LaunchPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LaunchPayload")
            .field("gamehost", &self.gamehost)
            .field("gameport", &self.gameport)
            .field("key", &"<REDACTED>")
            .finish()
    }
}

/// A login failure, naming the stage it happened at.
///
/// The stage is the whole point. A wrong password must fail cleanly and
/// quickly, **naming the stage** -- because every failure in this sequence
/// that does *not* name its stage points at the credential, and many of them
/// are something else entirely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EaccessError {
    /// Which step failed: `tls_handshake`, `a_response`, `l_response`, ...
    pub stage: &'static str,
    /// What went wrong. Never contains a password or a key.
    pub detail: String,
    /// Whether retrying is pointless: the account or the request was REFUSED,
    /// as against the link failing on the way to asking.
    ///
    /// # Why this is a field and not a function of `stage`
    ///
    /// Because **one stage is both**. `a_response` covers the server saying
    /// "authentication rejected" *and* `read_response` reporting "connection
    /// closed by peer (0 bytes)" or a stage timeout -- a credential rejection
    /// and two transport failures, under one name.
    ///
    /// Getting this wrong costs in both directions, and they are the same
    /// mistake made twice:
    ///
    /// - a wrong password that is retried hammers the auth server, which is
    ///   pointless and **could lock the account**;
    /// - an EOF is a transient DROP, not a credential rejection, and treated
    ///   as "bad credentials, stop retrying" it **strands the session**.
    ///
    /// So classifying on `stage` alone would strand a session on every drop
    /// that happened to land mid-handshake. The layer that knows which it was
    /// is the one that built the error, which is why it says so here rather
    /// than leaving a caller to match on the message.
    ///
    /// **Defaults to `false`** (`err` sets it), so a failure nobody has
    /// classified is retried. That is the direction that fails safe for the
    /// SESSION: an unclassified error treated as fatal costs it outright.
    ///
    /// It is not free for the ACCOUNT, and it does not cost merely "a bounded
    /// ladder": the supervisor retries a transient connect failure forever,
    /// capped at one attempt per 30s, and every attempt past
    /// `A` sends the password. So a refusal left at the default is a login
    /// every 30 seconds until someone notices -- which is why each refusal
    /// below that is genuinely a verdict calls [`Self::fatal`] explicitly.
    pub fatal: bool,
}

impl EaccessError {
    /// Mark this failure as one no retry can fix.
    ///
    /// Used wherever the answer is a verdict rather than a transport failure:
    /// a rejected `A`, a game code `M` does not list, no entitlement at `F`, a
    /// character not in `C`, an `L PROBLEM` of 1-3, and a password the hash
    /// cannot encode.
    #[must_use]
    pub fn fatal(mut self) -> Self {
        self.fatal = true;
        self
    }
}

impl fmt::Display for EaccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.stage, self.detail)
    }
}

impl std::error::Error for EaccessError {}

pub(super) fn err<E: fmt::Display>(stage: &'static str, e: E) -> EaccessError {
    EaccessError {
        stage,
        detail: e.to_string(),
        // Transient unless a caller says otherwise -- see the `fatal` field.
        fatal: false,
    }
}

/// The password hash: `((pw[i] - 32) ^ key[i]) + 32`, in `i32`.
///
/// # Why this refuses instead of wrapping
///
/// 14,336 of the 65,536 byte pairs hash outside `0..=255`. Rust `u8` wraps
/// there in release and panics in debug. No login is known to have
/// **successfully sent a byte outside `0..=255`**, so the server's behaviour
/// there is completely unobserved. Masking with `& 0xFF` would emit bytes no
/// server has been seen to accept: an untested protocol change.
///
/// It also closes the short-key case. Rust's `zip` would silently stop at the
/// shorter of the two, producing a **wrong password** rather than an error.
///
/// # Errors
///
/// [`EaccessError`] with stage `hash` if the key is shorter than the password,
/// or if any byte falls outside `0..=255`.
///
/// Only the first is fatal. Whether a byte falls outside the range depends on
/// the key, and the key is the server's, new with every attempt: a password
/// with a byte above ASCII fails some keys and passes others. Fatal, it would
/// stop the retries and skip the web login, which takes the password as
/// typed. Transient, the next attempt draws a new key and the fallback is
/// tried.
pub fn hash_password(password: &[u8], key: &[u8]) -> Result<Vec<u8>, EaccessError> {
    if key.len() < password.len() {
        // FATAL: the password is longer than the protocol's key can hash. That
        // is a property of the password, not of this attempt.
        return Err(err(
            "hash",
            format!(
                "key ({} bytes) shorter than password ({} bytes) -- refusing \
                 to truncate, which would send a wrong password rather than \
                 fail",
                key.len(),
                password.len()
            ),
        )
        .fatal());
    }

    let mut out = Vec::with_capacity(password.len());
    for (i, (&p, &k)) in password.iter().zip(key.iter()).enumerate() {
        let result = ((i32::from(p) - 32) ^ i32::from(k)) + 32;
        if !(0..=255).contains(&result) {
            // The password byte `p` is deliberately NOT in this message. This
            // error propagates out of `authenticate` and is printed: it lands
            // on stderr, in scrollback, and in any `2>` redirect.
            //
            // **Only the INDEX is shown.** Not the key byte and the result
            // either: the password byte is recoverable from those two,
            // `p = ((result - 32) ^ k) + 32`.
            //
            // The index is what a diagnosis actually needs ("the ninth character
            // of your password") and reveals nothing about the byte.
            let _ = (p, k, result);
            return Err(err(
                "hash",
                format!(
                    "password byte {i} hashes out of range, outside 0..=255. \
                     No login is known to have sent such a byte, so the \
                     server's behavior is UNOBSERVED. Refusing to guess. \
                     Neither the byte nor the arithmetic is shown: the key \
                     byte and the result together recover it."
                ),
            ));
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the range check immediately above proves 0..=255"
        )]
        out.push(result as u8);
    }
    Ok(out)
}

/// Replace the account name inside a character code with `<ACCOUNT>`.
///
/// A character code has the shape `W_<ACCOUNT>_<SLOT>` (VERIFIED in a
/// capture), so printing one prints the account -- and the `resolve_char`
/// progress line would do exactly that, on every login, to stderr and into the
/// scrollback.
///
/// That is the same exposure [`redact`] covers for the `A` response, which
/// would otherwise print the account and the account holder's real name in
/// full. [`redact`] cannot cover this one, because here the account is INSIDE
/// a field rather than a field of its own.
///
/// Positional, not a guess: keep the leading `W` and the trailing slot, blank
/// what is between. The slot is taken from the END rather than from index 2, so
/// an account name containing `_` still redacts whole. A code that does not have
/// this shape is returned **unchanged** rather than blanked: an unrecognised
/// code is a diagnostic, and destroying it would remove the thing a reader needs.
#[must_use]
pub fn redact_char_code(code: &str) -> String {
    let parts: Vec<&str> = code.split('_').collect();
    if parts.len() < 3 || parts[0] != "W" {
        return code.to_owned();
    }
    let slot = parts[parts.len() - 1];
    format!("W_<ACCOUNT>_{slot}")
}

/// Redact anything that looks like a credential before printing.
///
/// Two shapes: a bare 32-hex-digit field (a session key on its own), and any
/// `KEY=` field. Everything else passes through, because the *point* of
/// printing these lines is diagnosis -- parsing a response before seeing it
/// fail can turn the server's bare `?` into an innocuous-looking `tier="?"`.
#[must_use]
pub fn redact(s: &str) -> String {
    // The `A` success response has a FIXED shape:
    //
    //     A <tab> <ACCOUNT> <tab> KEY <tab> <session key> <tab> <Real Name>
    //
    // so the account name and the account holder's real name are POSITIONAL,
    // and removing them is exact rather than a guess.
    //
    // Unredacted, both would go to the terminal, the scrollback, and into any
    // transcript pasted elsewhere. They are personal data and nothing
    // downstream needs them.
    let fields: Vec<&str> = s.split('\t').collect();
    let is_a_response = fields.first() == Some(&"A") && fields.get(2) == Some(&"KEY");

    fields
        .iter()
        .enumerate()
        .map(|(i, field)| {
            if is_a_response && i == 1 {
                "<ACCOUNT>".to_owned()
            } else if is_a_response && i == 4 {
                "<NAME>".to_owned()
            } else if field.len() == 32 && field.chars().all(|c| c.is_ascii_hexdigit()) {
                "<KEY-REDACTED>".to_owned()
            } else if field.starts_with("KEY=") {
                "KEY=<REDACTED>".to_owned()
            } else {
                (*field).to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\t")
}

/// Find a character's launch code in a `C` response.
///
/// Format: `C \t n \t n \t n \t n \t <code> \t <Name> [\t <code> \t <Name>]...`
/// -- four counts, then code/name pairs from field 5.
///
/// Split out of [`authenticate`](super::authenticate) so it can be tested
/// without a socket: this is
/// the one piece of parsing in the sequence with an off-by-one to get wrong,
/// and a live login is a poor place to discover it.
#[must_use]
pub fn resolve_char_code<'a>(c_response: &'a str, character: &str) -> Option<&'a str> {
    let fields: Vec<&str> = c_response.trim().split('\t').collect();
    let mut i = 5;
    while i + 1 < fields.len() {
        if fields[i + 1].eq_ignore_ascii_case(character) {
            return Some(fields[i]);
        }
        i += 2;
    }
    None
}

/// Every character a `C` response lists, by name, in the server's order: the
/// names of [`resolve_char_code`]'s code and name pairs, from field 5.
#[must_use]
pub fn character_names(c_response: &str) -> Vec<&str> {
    c_response.trim().split('\t').skip(6).step_by(2).collect()
}

/// The instance codes an `M` response offers.
///
/// Format: `M \t <code> \t <name> [\t <code> \t <name>]...`
#[must_use]
pub fn offered_game_codes(m_response: &str) -> Vec<&str> {
    m_response.trim().split('\t').skip(1).step_by(2).collect()
}

/// Whether an `L` response reports success.
///
/// # The guard MUST be `L<TAB>OK`, not `^L<TAB>`
///
/// A refusal is `L<TAB>PROBLEM<TAB><n>`, which **also** starts with `L<TAB>`. A
/// loose guard accepts it and then parses a garbage launch payload -- so the
/// client connects somewhere meaningless with a key that was never issued.
///
/// # Why this is a function rather than an inline `starts_with`
///
/// Inline, in `handshake::launch_character`, it would need a socket, and no
/// test could reach it. Pulling the guard out is what makes it testable at
/// all, which is the same `wire`/`handshake` seam this module already draws.
#[must_use]
pub fn is_launch_ok(l_response: &str) -> bool {
    l_response.starts_with("L	OK")
}

/// Parse the `GAMEHOST` / `GAMEPORT` / `KEY` triple out of an `L\tOK` line.
///
/// `splitn(2, '=')`, because a `KEY` value could itself contain `=`.
///
/// # Errors
///
/// [`EaccessError`] with stage `l_response` if any of the three is absent.
pub fn parse_launch(l_response: &str) -> Result<LaunchPayload, EaccessError> {
    let mut gamehost = None;
    let mut gameport = None;
    let mut key = None;
    for field in l_response.trim().split('\t') {
        let mut kv = field.splitn(2, '=');
        match (kv.next(), kv.next()) {
            (Some("GAMEHOST"), Some(v)) => gamehost = Some(v.to_owned()),
            (Some("GAMEPORT"), Some(v)) => gameport = v.parse::<u16>().ok(),
            // Everything else is dropped. UPPORT, GAME, FULLGAMENAME and
            // GAMEFILE tell a Simutronics launcher which .EXE to run. GAMECODE
            // has no consumer yet -- see `LaunchPayload` for why it is not
            // carried. If one arrives: it is the server's FAMILY code (`GS`),
            // not the instance `G` selected (`GS3`).
            (Some("KEY"), Some(v)) => key = Some(v.to_owned()),
            _ => {}
        }
    }
    Ok(LaunchPayload {
        gamehost: gamehost.ok_or_else(|| err("l_response", "no GAMEHOST in launch payload"))?,
        gameport: gameport.ok_or_else(|| err("l_response", "no GAMEPORT in launch payload"))?,
        key: key.ok_or_else(|| err("l_response", "no KEY in launch payload"))?,
    })
}

/// Check a response answers the command that was sent.
///
/// Every response in this sequence is `<letter>\t...`, echoing its command, so
/// a mismatch means the read stream has **slipped out of step with the write
/// stream** -- and every field read after that point is meaningless.
///
/// Without this check a lowercase game code looks first like an entitlement
/// problem, then a pricing problem, then a session-state problem.
///
/// # Errors
///
/// [`EaccessError`] at `stage` if the response does not begin `<letter>\t`.
pub fn expect_echo(response: &str, letter: char, stage: &'static str) -> Result<(), EaccessError> {
    let want = format!("{letter}\t");
    if response.starts_with(&want) {
        return Ok(());
    }
    // **REDACTED, because the premise of this error is that the streams are
    // out of step.** Whatever is in `response` is by definition not the
    // response expected -- so it may be the `A` reply, which carries the
    // session key, the account name and the account holder's real name.
    //
    // Printing it raw would be the exact exposure `redact` exists for, on the
    // one path whose whole subject is "these bytes are not what we thought
    // they were". The diagnostic value is unaffected:
    // `redact` blanks credential-shaped fields and passes the rest through,
    // which is why it exists rather than a blanket suppression.
    Err(err(
        stage,
        format!(
            "expected a {letter} response, got {:?} -- the read and write \
             streams are out of step, and nothing parsed after this point is \
             meaningful",
            redact(response.trim())
        ),
    ))
}
