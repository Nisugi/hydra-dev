//! [`Redactions`]: the closed set of strings a session log must never contain.
//!
//! Kept apart from `writer.rs` on a natural seam: nothing in this file knows a
//! file exists, and the sink only asks it two questions -- what to replace,
//! and what to call what it replaces.

/// The exact strings to remove before anything is written.
///
/// **A closed set, known in advance.** That is what makes this exact rather
/// than a guess: the account is typed at a prompt, and the key
/// arrives in the `L` response. Nothing here has to decide whether a word
/// *looks like* a credential.
///
/// The `A` response is `A\t<ACCOUNT>\tKEY\t<KEY>\t<NAME>`: the account name
/// and the account holder's real name both cross the wire, and without this
/// would go to disk verbatim.
#[derive(Default, Clone)]
pub struct Redactions {
    secrets: Vec<(String, &'static str)>,
}

/// Hand-written, because a derive would **print every secret**.
///
/// `Redactions` exists to keep launch keys out of files, and a derived `Debug`
/// would mean any `{:?}` -- on it, on a `SessionSink`, or on a `SessionEnd`
/// that contains one -- dumped the whole `Vec<(String, _)>` in the clear.
/// `Credentials` and `LaunchPayload` are written by hand for the same reason.
///
/// The COUNT is shown, which is what a reader legitimately wants ("was anything
/// registered?") and reveals nothing.
impl std::fmt::Debug for Redactions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Redactions")
            .field(
                "secrets",
                &format_args!("{} registered", self.secrets.len()),
            )
            .finish()
    }
}

impl Redactions {
    /// Nothing redacted yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Redact one exact string wherever it appears.
    ///
    /// Ignores empties and very short strings: a one- or two-character secret
    /// would match everywhere and turn the log into noise, which is a worse
    /// outcome than not redacting a string that short. Three is the floor.
    pub fn add(&mut self, secret: &str, replacement: &'static str) {
        let secret = secret.trim();
        if secret.len() >= 3 {
            self.secrets.push((secret.to_owned(), replacement));
        }
    }

    /// The account name, its `A`-response echo, and the real name beside it.
    pub fn account(&mut self, account: &str) {
        self.add(account, "<ACCOUNT>");
        // The server echoes the account uppercased in `A\t<ACCOUNT>\tKEY...`,
        // which a case-sensitive match would miss.
        self.add(&account.to_uppercase(), "<ACCOUNT>");
    }

    /// The account of the character `character` logs in, unless the account
    /// is that character's name: a recording keeps character names, which
    /// the game says everywhere, and the account goes with it then.
    pub fn account_of(&mut self, account: &str, character: &str) {
        if !account.trim().eq_ignore_ascii_case(character.trim()) {
            self.account(account);
        }
    }

    /// The session key from `L`. One-shot and short-lived, but it is a
    /// credential for as long as it is valid.
    pub fn key(&mut self, key: &str) {
        self.add(key, "<KEY>");
    }

    /// The account holder's real name, as the `A` response carries it.
    pub fn real_name(&mut self, name: &str) {
        self.add(name, "<NAME>");
        self.add(&name.to_uppercase(), "<NAME>");
    }

    /// Apply every redaction to a string, as [`Self::apply_bytes`] does.
    #[must_use]
    pub fn apply(&self, text: &str) -> String {
        if self.secrets.is_empty() {
            return text.to_owned();
        }
        // The replacements are ASCII and a match ends where a word does, so
        // the bytes stay UTF-8.
        String::from_utf8(self.apply_bytes(text.as_bytes()))
            .unwrap_or_else(|bytes| String::from_utf8_lossy(bytes.as_bytes()).into_owned())
    }

    /// Apply every redaction to raw wire bytes, **byte for byte**.
    ///
    /// # Why this does not go through `str`
    ///
    /// Round-tripping a chunk through `String::from_utf8_lossy` replaces every
    /// invalid byte with U+FFFD, so redacting a secret would silently corrupt
    /// **unrelated bytes in the same chunk** -- and the `.bytes` file is meant
    /// to be the wire, so a fixture cut from such a chunk would differ from
    /// what the server sent, with nothing to indicate it.
    ///
    /// Scanning bytes also removes the question of whether a secret is valid
    /// UTF-8.
    #[must_use]
    pub fn apply_bytes(&self, bytes: &[u8]) -> Vec<u8> {
        self.apply_bytes_after(None, bytes)
    }

    /// [`Self::apply_bytes`] to the bytes that follow `before` in a stream:
    /// a name at their start is judged with the byte before it, so one cut
    /// from the end of a longer word (`McGrimm` written as `Mc` and `Grimm`)
    /// is left whole.
    #[must_use]
    pub fn apply_bytes_after(&self, before: Option<u8>, bytes: &[u8]) -> Vec<u8> {
        if self.secrets.is_empty() {
            return bytes.to_vec();
        }
        let mut out = Vec::with_capacity(bytes.len());
        let mut at = 0;
        'outer: while at < bytes.len() {
            for (secret, replacement) in &self.secrets {
                let needle = secret.as_bytes();
                if bytes[at..].starts_with(needle)
                    && (!whole_word(replacement) || word_alone(bytes, at, needle.len(), before))
                {
                    out.extend_from_slice(replacement.as_bytes());
                    at += needle.len();
                    continue 'outer;
                }
            }
            out.push(bytes[at]);
            at += 1;
        }
        out
    }

    /// The registered secrets, for the sink's boundary arithmetic.
    ///
    /// The account and the real name are replaced wherever no letter
    /// touches them: an account called `Bob` hides `Bob` and `W_BOB_001`, not
    /// the start of `Bobby`, which the game's text would otherwise lose. A
    /// session key is replaced wherever it is.
    ///
    /// Crate-visible, not public: the values are credentials, and the only
    /// legitimate caller is the sink deciding where a chunk may be cut.
    pub(crate) fn secrets(&self) -> &[(String, &'static str)] {
        &self.secrets
    }

    /// The length of the longest registered secret, in bytes.
    ///
    /// The sink uses this to size the tail it carries between chunks: a secret
    /// can straddle a read boundary, and holding back `longest - 1` bytes
    /// guarantees any secret is whole in some chunk. Zero when nothing is
    /// registered.
    #[must_use]
    pub fn longest_secret(&self) -> usize {
        self.secrets
            .iter()
            .map(|(secret, _)| secret.len())
            .max()
            .unwrap_or(0)
    }

    /// Whether anything is being redacted. For a startup line that says so,
    /// because a log that *claims* to be scrubbed and is not is worse than one
    /// that admits it is raw.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.secrets.is_empty()
    }

    /// What is registered, named by KIND, for the log header.
    ///
    /// Read off the replacement labels rather than written as a fixed phrase,
    /// so the header names exactly what was registered and nothing more. A
    /// header that overstates what was scrubbed is the dangerous direction.
    pub(super) fn kinds(&self) -> String {
        const KNOWN: [(&str, &str); 3] = [
            ("<ACCOUNT>", "the account name"),
            ("<NAME>", "the account holder's real name"),
            ("<KEY>", "a session key"),
        ];
        let mut kinds: Vec<&str> = KNOWN
            .into_iter()
            .filter(|(label, _)| self.secrets.iter().any(|(_, r)| r == label))
            .map(|(_, kind)| kind)
            .collect();
        // `add` is public and takes any label, so a set can hold kinds this
        // table does not name. Say so rather than print an empty list.
        if self
            .secrets
            .iter()
            .any(|(_, r)| !KNOWN.iter().any(|(label, _)| label == r))
        {
            kinds.push("other registered strings");
        }
        kinds.join(", ")
    }
}

/// Whether a secret replaced by `replacement` is matched only as a whole
/// word: names are, a session key is not.
fn whole_word(replacement: &str) -> bool {
    replacement != "<KEY>"
}

/// Whether the `len` bytes at `at` stand alone: no letter touches either
/// end. Bytes past ASCII count as letters. A digit or `_` does not, since
/// the account is carried inside the game's ids (`W_ACCOUNT_001`), where it
/// must still be hidden. An end of the buffer is an edge; the sink keeps a
/// name that ends a chunk for the next, so that edge is the stream's.
fn word_alone(bytes: &[u8], at: usize, len: usize, earlier: Option<u8>) -> bool {
    let wordy = |byte: u8| byte.is_ascii_alphabetic() || !byte.is_ascii();
    let before = match at.checked_sub(1) {
        Some(i) => bytes.get(i).copied(),
        None => earlier,
    };
    let after = bytes.get(at + len).copied();
    !before.is_some_and(wordy) && !after.is_some_and(wordy)
}
