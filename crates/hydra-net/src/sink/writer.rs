//! The writer itself: two files per session, and the redaction applied on the
//! way to them.
//!
//! Kept out of [`super`] because a `mod.rs` re-exports and wires; it does not
//! implement.
//!
//! Read [`super`] for what these files are for, why the recorder does not own
//! one, and why a session log is a private development artifact rather than
//! something shareable.

use super::config::{
    CLIENT_CLOSE, CLIENT_OPEN, bytes_timestamps_enabled, line_time, rotate_after_lines,
};
use super::redactions::Redactions;
use crate::behind::{Behind, Gap};
use std::fs::{self, File};
use std::io::{self, Write};
use std::time::Duration;

/// How long finishing a session's files waits for the disk: written by
/// threads of their own ([`Behind`]), so a stalled disk holds them, not the
/// session, and what is still waiting after this is written all the same,
/// before Hydra exits.
const SETTLE: Duration = Duration::from_secs(5);
use std::path::{Path, PathBuf};

/// Two files for one session: the raw wire, and what we did.
///
/// Holds its own handles rather than reaching a global: there are no process
/// globals, and 25 sessions must write 25 independent transcripts without
/// contending on one logger.
#[derive(Debug)]
pub struct SessionSink {
    /// Written behind the session: the disk never holds up the game.
    bytes: Behind,
    events: Behind,
    redactions: Redactions,
    bytes_path: PathBuf,
    events_path: PathBuf,
    lines_written: u64,
    /// `<dir>/<char>-<stamp>`, shared by every part of this session.
    stem: PathBuf,
    /// Which part is open. 0 is the first file.
    part: u32,
    /// Lines before rolling. Read once at creation, for the same reason
    /// `stamp_bytes` is: a threshold that changed mid-session would produce
    /// parts of inconsistent size.
    rotate_after: u64,
    /// The last inbound byte redacted: what the next inbound bytes follow,
    /// so a name at their start is judged with the byte before it.
    inbound_before: Option<u8>,
    /// Inbound bytes held back so a secret cannot hide in a chunk boundary.
    ///
    /// Bounded by `longest_secret - 1`, and empty whenever nothing is
    /// registered. See `redact_across_chunks`; `drain_pending` is what
    /// guarantees these bytes still reach the file.
    pending: Vec<u8>,
    /// Whether the last inbound byte seen left a line unfinished.
    line_open: bool,
    /// Framed commands waiting for that line to end. See [`Self::wire`].
    awaiting_line_end: Vec<Vec<u8>>,
    /// Whether the bytes file carries per-line times. Read once at creation
    /// rather than per line: an env var that changed mid-session would produce
    /// a file that is half one format.
    stamp_bytes: bool,
    /// Whether the next byte written to the bytes file begins a line: the
    /// last written was a newline, or nothing has been. A stamp goes only
    /// there: stamped before every inbound chunk, a read boundary inside a tag
    /// would put `HH:MM:SS.mmm: ` between `id=` and `'room'`.
    at_line_start: bool,
}

/// Flush on drop, so a sink that is simply dropped still leaves a complete
/// file.
///
/// Each file's [`Behind`] hands over what it has gathered as it goes, and
/// waits a bounded time for its thread to write it; but the straddle tail
/// (`redact_across_chunks`) is OURS: bytes the wire really carried, held back
/// deliberately. Losing them would make the `.bytes` file silently short --
/// exactly the failure mode the file exists to prevent, since it is what
/// fixtures are cut from.
///
/// Errors are swallowed, as they must be in `Drop`. Callers that need to KNOW
/// the write succeeded call [`SessionSink::flush`], which returns the error.
impl Drop for SessionSink {
    fn drop(&mut self) {
        let _ = self.drain_pending();
        self.note_gap();
        self.bytes.settle(SETTLE);
        self.events.settle(SETTLE);
    }
}

impl SessionSink {
    /// Create both files under `dir`, named for the character and a stamp.
    ///
    /// The stamp is the caller's, not read from a clock here: this crate's
    /// [`record`](crate::record) module explains why a wall clock inside the
    /// recording path is the easiest way to make a replay non-deterministic.
    /// The same reasoning applies to a filename a test might assert on.
    ///
    /// # Errors
    ///
    /// Any failure to create the directory or either file.
    pub fn create(
        dir: &Path,
        character: &str,
        stamp: &str,
        redactions: Redactions,
    ) -> io::Result<Self> {
        Self::create_with_rotation(dir, character, stamp, redactions, rotate_after_lines())
    }

    /// [`Self::create`], with the rotation threshold given rather than read
    /// from the environment.
    ///
    /// Exists because a test must be able to roll a file without setting a
    /// process-wide environment variable: `unsafe_code = "deny"` makes
    /// `set_var` unavailable (it is `unsafe` since Rust 2024), and a test that
    /// mutated global state would race every other test in the binary anyway.
    ///
    /// Taking the value is also simply better design -- the threshold is a
    /// property of this sink, and reading it from the environment at the point
    /// of use would be a hidden input.
    ///
    /// # Errors
    ///
    /// Any failure to create the directory or either file.
    pub fn create_with_rotation(
        dir: &Path,
        character: &str,
        stamp: &str,
        redactions: Redactions,
        rotate_after: u64,
    ) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        // The character name is a filename component, so it must not be able
        // to escape the directory or name a device. Characters are
        // alphabetical in practice, with `_` between a game and a name;
        // anything else is dropped rather than substituted, so two names
        // cannot collide through substitution.
        let safe: String = character
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let safe = if safe.is_empty() {
            "session".to_owned()
        } else {
            safe
        };

        // `<char>-<stamp>` is the stem every part of this session shares, and
        // **every part is numbered, including the first**.
        //
        // An unnumbered first part -- `Tester-stamp.bytes`, then
        // `Tester-stamp-001.bytes` -- sorts WRONG: lexicographically `-`
        // (0x2D) precedes `.` (0x2E), so it would sort AFTER every numbered
        // one, and reading a directory in name order would replay the session
        // out of order. The reassembly assertion in `sink_redaction.rs` pins
        // this.
        //
        // Files are made new, never opened over: a second recording with the
        // same stem -- begun the same second -- takes the next, `_2`.
        let (safe_stem, bytes_path, events_path, bytes, events) = {
            let mut n = 1u32;
            loop {
                let stem = if n == 1 {
                    format!("{safe}-{stamp}")
                } else {
                    format!("{safe}-{stamp}_{n}")
                };
                let bytes_path = dir.join(format!("{stem}-000.bytes"));
                let events_path = dir.join(format!("{stem}.log"));
                let new = |path: &Path| File::options().write(true).create_new(true).open(path);
                match new(&bytes_path) {
                    Ok(bytes) => {
                        let events = new(&events_path)?;
                        break (stem, bytes_path, events_path, bytes, events);
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 100 => n += 1,
                    Err(e) => return Err(e),
                }
            }
        };
        let bytes = Behind::new(bytes, bytes_path.display().to_string());
        let mut events = Behind::new(events, events_path.display().to_string());

        // Say what this file is and what it is not, in the file itself. A log
        // read six months from now must not have to guess whether it was
        // scrubbed.
        // The set GROWS after this line: the launch key is minted by the
        // connect and registered afterwards (`redact_key`), because it does not
        // exist when the file is created. So this header must describe what was
        // registered AT CREATION and point at the in-band marker for the rest.
        //
        // A header claiming "nothing was registered, treat this file as raw"
        // whenever the creation-time set is empty would be wrong for EVERY
        // live session, since the key arrives later: the body of that same
        // file would then show `redaction registered (session key)`, and the
        // header would contradict its own contents in the dangerous direction.
        writeln!(
            events,
            "# Hydra session log -- PRIVATE DEVELOPMENT LOG, not automatically shareable.\n\
             # Credentials registered BEFORE the first byte: {}.\n\
             # The session key is registered LATER, when the connect mints it --\n\
             # look for `redaction registered (session key)` below. Everything\n\
             # before that line predates its redaction.\n\
             # OTHER PLAYERS' NAMES ARE NOT REDACTED. Cut fixtures through\n\
             # hydra_protocol::scrub::Scrubber with the names named.",
            if redactions.is_empty() {
                "none -- no account was registered".to_owned()
            } else {
                redactions.kinds()
            }
        )?;

        Ok(Self {
            bytes,
            events,
            redactions,
            bytes_path,
            events_path,
            lines_written: 0,
            inbound_before: None,
            pending: Vec::new(),
            line_open: false,
            awaiting_line_end: Vec::new(),
            stamp_bytes: bytes_timestamps_enabled(),
            at_line_start: true,
            stem: dir.join(safe_stem),
            part: 0,
            rotate_after,
        })
    }

    /// Append raw wire bytes, redacted, marking the direction.
    ///
    /// **The framing is the usual `GemStone` XML log's, not a new one.** Inbound
    /// bytes are written verbatim; client input is wrapped in `<!-- CLIENT -->` /
    /// `<!-- ENDCLIENT -->`. No sequence number: that format carries none, and
    /// [`Recorder`](crate::record::Recorder) already owns ordering, so writing
    /// one here would be a second source of truth for the same fact.
    ///
    /// Chunk boundaries are preserved because
    /// [`Recorder`](crate::record::Recorder)'s own docs explain that replaying
    /// the split that happened live is what drives `Parser::push_bytes`'s
    /// partial-line path with a real boundary rather than an invented one.
    ///
    /// # Errors
    ///
    /// Any write failure.
    pub fn wire(&mut self, inbound: bool, bytes: &[u8]) -> io::Result<()> {
        if inbound {
            // `false` means every byte is still held back waiting for more:
            // nothing was written, so there is no line to count.
            if !self.inbound(bytes)? {
                return Ok(());
            }
        } else {
            let record = self.client_record(bytes);
            // **A command waits for the inbound line in progress to end.**
            //
            // The server's bytes before the command reached this file split
            // wherever a TCP read ended -- or wherever the redaction hold cut
            // them, which with any secret registered is every chunk. Writing
            // the command at once would splice it into the middle of a line,
            // even a tag:
            //
            // ```text
            // <prompt ti<!-- CLIENT -->look<!-- ENDCLIENT -->
            // me="1758600000">&gt;</prompt>
            // ```
            //
            // That is not a parseable file, and this is the file fixtures are
            // cut from. Interleaving at the next line end keeps every line
            // whole. The command moves by at most the rest of one line, and
            // `Recorder` keeps the exact order for replay.
            //
            // It also makes the flush below safe for redaction: the held-back
            // tail ends in a newline, and no secret spans one.
            if self.line_open {
                self.awaiting_line_end.push(record);
            } else {
                self.drain_pending()?;
                self.write_bytes(&record)?;
            }
        }
        // **NOTHING is appended to inbound bytes**, and that fidelity is this
        // file's whole purpose. Adding a newline to a chunk that did not end in
        // one would split a tag straddling a read: a boundary inside
        // `<pushStream id='room'/>` would be written with a newline in the
        // middle of the attribute, so a replay would parse something the live
        // session never saw.
        //
        // The `.bytes` file is what golden fixtures are cut from and what
        // replay tests replay, so a byte invented here is inherited by every
        // future fixture.
        self.lines_written += 1;
        if self.lines_written >= self.rotate_after {
            self.roll()?;
        }
        Ok(())
    }

    /// The same sink with the bytes file stamped, whatever the environment
    /// says: for a test of the stamped file, which cannot set the variable
    /// without every other test's sink seeing it.
    #[must_use]
    pub fn stamped(mut self) -> Self {
        self.stamp_bytes = true;
        self
    }

    /// Write inbound bytes, releasing any command that was waiting for the
    /// line they finish. Returns whether anything reached the file.
    fn inbound(&mut self, bytes: &[u8]) -> io::Result<bool> {
        let Some(last) = bytes.last() else {
            return Ok(false);
        };
        let mut wrote = false;
        let mut rest = bytes;
        if !self.awaiting_line_end.is_empty()
            && let Some(at) = rest.iter().position(|&b| b == b'\n')
        {
            let (line_end, after) = rest.split_at(at + 1);
            self.inbound_chunk(line_end)?;
            // The tail now ends in a newline, so draining it cannot cut a
            // secret in two -- and the drain releases the waiting commands.
            self.drain_pending()?;
            wrote = true;
            rest = after;
        }
        if !rest.is_empty() {
            wrote |= self.inbound_chunk(rest)?;
        }
        self.line_open = *last != b'\n';
        Ok(wrote)
    }

    /// One inbound chunk through the redaction hold.
    fn inbound_chunk(&mut self, bytes: &[u8]) -> io::Result<bool> {
        // `None` means every byte is still held back waiting for more: nothing
        // to write yet, and writing a stamp for it would invent a line.
        let Some(redacted) = self.redact_across_chunks(bytes) else {
            return Ok(false);
        };
        if self.stamp_bytes {
            // Each line the chunk begins, stamped where it begins; a line
            // the chunk continues, not.
            for piece in redacted.split_inclusive(|byte| *byte == b'\n') {
                if self.at_line_start {
                    write!(self.bytes, "{}: ", line_time())?;
                }
                self.write_bytes(piece)?;
            }
        } else {
            self.write_bytes(&redacted)?;
        }
        Ok(true)
    }

    /// `bytes` to the bytes file, noting whether they end a line.
    fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.bytes.write_all(bytes)?;
        if let Some(last) = bytes.last() {
            self.at_line_start = *last == b'\n';
        }
        self.note_gap();
        Ok(())
    }

    /// A gap in the bytes file -- the disk too far behind to take what
    /// came, then caught up -- noted in the events file at each end, so the
    /// recording says where it is short and a replay of it is not taken as
    /// whole. The bytes file holds no mark: it is the wire, nothing else.
    fn note_gap(&mut self) {
        let said = match self.bytes.gap() {
            Some(Gap::Began) => {
                "recording gap: the disk is too far behind; the wire from here is left out of \
                 the .bytes file"
                    .to_owned()
            }
            Some(Gap::Ended(bytes)) => format!(
                "recording gap ended: {bytes} bytes of the wire are missing from the .bytes \
                 file before here"
            ),
            None => return,
        };
        let _ = self.event(&said);
    }

    /// One outbound command, redacted and framed, ready to write.
    fn client_record(&self, bytes: &[u8]) -> Vec<u8> {
        let redacted = self.redactions.apply_bytes(bytes);
        let mut record = Vec::with_capacity(redacted.len() + 64);
        if self.stamp_bytes {
            record.extend_from_slice(format!("{}: ", line_time()).as_bytes());
        }
        // Client input is WRAPPED, not prefixed -- the same
        // `<!-- CLIENT -->...<!-- ENDCLIENT -->` markers GemStone XML logs
        // conventionally use, so a Hydra capture can be read by anything that
        // already reads those, and vice versa. A private framing would make
        // Hydra's logs the odd ones out.
        record.extend_from_slice(CLIENT_OPEN);
        record.extend_from_slice(redacted.trim_ascii_end());
        record.extend_from_slice(CLIENT_CLOSE);
        // **The wrapper gets its own terminator, unconditionally**, because
        // the command's own newline was just trimmed off. Without it the
        // next inbound line is glued to `ENDCLIENT -->` and a reader
        // splitting on lines sees one line where there were two. (Testing
        // whether the UNTRIMMED buffer ends in a newline would be wrong: the
        // trimmed one is what is written.)
        record.push(b'\n');
        record
    }

    /// Redact `bytes`, carrying a tail forward so a secret cannot hide in a
    /// chunk boundary.
    ///
    /// # The failure this exists for
    ///
    /// `apply_bytes` sees one `read` at a time, and a TCP read boundary falls
    /// wherever the network puts it. A launch key split across two reads would
    /// match neither half and be **written in the clear** -- the live
    /// credential, in a file on disk.
    ///
    /// # How the tail works, and why it is bounded
    ///
    /// Holding back `longest_secret - 1` bytes guarantees that any secret is
    /// wholly inside some chunk: a secret of length `n` cannot span more than
    /// `n - 1` bytes of held-back tail plus the new chunk. The tail is bounded
    /// by the longest registered secret, so it cannot grow with the session.
    ///
    /// # What this costs, stated plainly
    ///
    /// **Chunk boundaries shift** by up to `longest_secret - 1` bytes while
    /// secrets are registered, and this function's own doc says boundaries are
    /// preserved so a replay drives the parser's partial-line path with a real
    /// split. That guarantee is weakened here, deliberately:
    ///
    /// - the boundary is still a boundary the wire *could* have produced -- no
    ///   byte is invented, reordered or dropped, only deferred;
    /// - [`Recorder`](crate::record::Recorder) keeps its own in-memory copy and
    ///   is unaffected, so live replay fidelity is untouched;
    /// - a credential in a log is a worse outcome than a shifted split in a
    ///   fixture.
    ///
    /// Inbound only. Outbound commands are whole, so there is nothing to
    /// straddle; they are placed at line ends instead (see [`Self::wire`]).
    fn redact_across_chunks(&mut self, bytes: &[u8]) -> Option<Vec<u8>> {
        let hold = self.redactions.longest_secret().saturating_sub(1);
        if hold == 0 {
            // Nothing registered: redact in place.
            return Some(self.redact_inbound(bytes));
        }

        self.pending.extend_from_slice(bytes);
        // Keep back the last `hold` bytes: a secret could still be completed by
        // the next chunk.
        let mut safe = self.pending.len().saturating_sub(hold);
        if safe == 0 {
            return None;
        }

        // **And do not cut through a secret that is ALREADY whole.** Holding
        // back `hold` bytes stops an INCOMING boundary from splitting a secret,
        // but the cut made here is a second boundary, and a naive one lands
        // mid-secret just as easily: a key whole in `pending` sliced at byte
        // 17 of 48 leaves neither piece matching. Walk the cut backwards past
        // any secret that spans it.
        safe = self.cut_clear_of_secrets(safe);
        if safe == 0 {
            return None;
        }
        let head: Vec<u8> = self.pending.drain(..safe).collect();
        Some(self.redact_inbound(&head))
    }

    /// Redact the next inbound bytes, after those redacted before them.
    fn redact_inbound(&mut self, bytes: &[u8]) -> Vec<u8> {
        let redacted = self
            .redactions
            .apply_bytes_after(self.inbound_before, bytes);
        if let Some(last) = bytes.last() {
            self.inbound_before = Some(*last);
        }
        redacted
    }

    /// Move a proposed cut back until no registered secret spans it or ends
    /// at it.
    ///
    /// A secret occupying `[start, start + len)` spans the cut when
    /// `start < cut <= start + len`. Moving the cut to `start` puts the whole
    /// secret in the held-back tail, where the next chunk -- or
    /// `drain_pending` -- redacts it intact. One that ends at the cut is held
    /// too: a name is replaced only as a whole word, which the byte after it
    /// decides.
    ///
    /// Bounded: only secrets beginning within `longest_secret` bytes before the
    /// cut can span it, so the scan is over a fixed-size window and the cut
    /// moves back at most `longest_secret - 1` bytes.
    fn cut_clear_of_secrets(&self, cut: usize) -> usize {
        let window = self.redactions.longest_secret();
        let from = cut.saturating_sub(window);
        let mut earliest = cut;
        for (secret, _) in self.redactions.secrets() {
            let needle = secret.as_bytes();
            for start in from..cut {
                if start + needle.len() >= cut
                    && self.pending.len() >= start + needle.len()
                    && self.pending[start..].starts_with(needle)
                {
                    earliest = earliest.min(start);
                }
            }
        }
        earliest
    }

    /// Write out whatever the straddle tail is still holding.
    ///
    /// Called before a flush, a roll and a close: a tail left in memory is
    /// bytes the wire really carried, and losing them would make the `.bytes`
    /// file an incomplete record -- the opposite of its purpose. It is redacted
    /// on the way out like any other chunk.
    ///
    /// # Errors
    ///
    /// Any write failure.
    ///
    /// Commands still waiting for a line end go out after it: a session that
    /// ends mid-line must not lose the commands it sent.
    fn drain_pending(&mut self) -> io::Result<()> {
        if !self.pending.is_empty() {
            let tail: Vec<u8> = std::mem::take(&mut self.pending);
            let redacted = self.redact_inbound(&tail);
            self.write_bytes(&redacted)?;
        }
        for record in std::mem::take(&mut self.awaiting_line_end) {
            self.write_bytes(&record)?;
        }
        Ok(())
    }

    /// Close the current `.bytes` part and open the next.
    ///
    /// Only the bytes file rolls. The debug log takes a handful of lines per
    /// session (`lifecycle Ready`, `lifecycle Closed`, errors), so rolling it
    /// would produce empty parts and a second thing to reassemble for no gain.
    ///
    /// # Each part is INDEPENDENTLY VALID, and that is the point
    ///
    /// A part boundary falls between two whole chunks, never inside one, so
    /// every part starts on a chunk boundary the wire really had. That is what
    /// keeps a rolled session usable as replay input: concatenating the parts
    /// in order reproduces the original stream exactly, and a single part
    /// parses on its own (`Parser::push_bytes` buffers to a newline, so a part
    /// that begins mid-tag is the one thing this must not produce).
    ///
    /// # Errors
    ///
    /// Any failure to flush the old part or create the new one. The caller
    /// swallows it -- a session must survive a failed log --
    /// but it is returned rather than hidden so the caller *can* report it.
    fn roll(&mut self) -> io::Result<()> {
        // **The pending suffix is NOT drained here.**
        //
        // Those bytes arrived while this part was open, so draining them into
        // it is tempting, and it defeats the buffer's whole purpose: `pending`
        // holds back a suffix precisely because it might be the FIRST HALF of
        // a registered secret. With `SECRET` registered and a rotation between
        // a chunk ending `SEC` and one starting `RET`, both fragments would be
        // written unredacted, one per part.
        //
        // Carrying it across costs a little ordering: at most `hold` bytes
        // move from the end of one part to the start of the next. That is the
        // right trade. A part boundary that falls a few bytes early is a
        // cosmetic imprecision in a log; a secret written in clear is not
        // recoverable, and the whole point of this file's redaction is that
        // it never happens.
        //
        // Reassembly is unaffected: concatenating the parts in order still
        // reproduces the stream exactly, because the bytes are not lost, only
        // deferred. The independently-valid-part claim above is the one that
        // weakens, and only by `hold` bytes at the seam.
        self.bytes.flush()?;
        // `part` is committed only AFTER the file exists. Incrementing first
        // and then using `?` on `File::create` spends the number on a part
        // that was never opened: the next roll takes the one after it, and the
        // sequence has a permanent hole. A reader of a capture directory
        // cannot then tell a transient ENOSPC from a part that was written and
        // later deleted -- and for a capture format whose whole claim is that
        // it is the wire verbatim, "a file is missing here" must mean exactly
        // one thing.
        let next_part = self.part + 1;
        let next = self.stem.with_file_name(format!(
            "{}-{:03}.bytes",
            self.stem.file_name().unwrap_or_default().to_string_lossy(),
            next_part
        ));
        self.bytes = Behind::new(File::create(&next)?, next.display().to_string());
        self.part = next_part;
        self.bytes_path = next;
        self.lines_written = 0;
        Ok(())
    }

    /// Append one debug line: a lifecycle change, an error -- something that
    /// is **not** on the wire.
    ///
    /// # Do not log wire content here
    ///
    /// A command, a frame or a line of game text is already in the `.bytes`
    /// file, byte-for-byte as the server saw it. Writing it again here makes
    /// two records of one fact that can disagree, and doubles the disk to do
    /// it. The `.bytes` file is the whole point.
    ///
    /// The readable timestamped view of a session is the **user log**, a
    /// different artifact above the parser. This is not a down-payment on it.
    ///
    /// # Errors
    ///
    /// Any write failure.
    pub fn event(&mut self, line: &str) -> io::Result<()> {
        // Always stamped: nothing replays this file, so a wall clock costs it
        // nothing, and "when did that happen" is the first question anyone
        // asks of it.
        writeln!(
            self.events,
            "{} {}",
            line_time(),
            self.redactions.apply(line)
        )
    }

    /// Register another launch key for redaction.
    ///
    /// # Why a sink outlives the secret it was opened with
    ///
    /// **One log spans every generation**, and a reconnect is a full re-login
    /// (the SGE connection is strictly single-use per authentication), so
    /// **every connection has a different launch key**. A sink
    /// whose redaction set was fixed at creation would write generation 2's
    /// key verbatim into a file opened during generation 1 -- the one secret
    /// the `.bytes` file would otherwise carry in the clear, unredacted,
    /// because it did not exist yet when the set was built.
    ///
    /// That is why this is narrow rather than a general `redactions_mut`: the
    /// launch key is the only secret that is genuinely per-connection. The
    /// account is typed once and registered at creation (the character is
    /// not registered at all: it is display text on every line).
    ///
    /// Keys accumulate. An earlier generation's key stays redacted, because
    /// the log still contains the bytes it appeared in.
    pub fn redact_key(&mut self, key: &str) {
        self.redactions.key(key);
        // **Recorded in the file, not just applied.** The header is written
        // once at creation and cannot describe a set that grows afterwards, so
        // a reader needs an in-band marker to tell which part of a log a
        // redaction covers. Everything above this line predates it.
        //
        // The KEY IS NOT LOGGED, obviously -- only the fact that one was
        // registered. It is applied to this very line, so a bug that wrote the
        // secret here would redact it on the way out.
        let _ = self.event("redaction registered (session key)");
    }

    /// Flush both files.
    ///
    /// Called at shutdown, and worth calling on a lifecycle change: a session
    /// that panics should still leave the log that explains why.
    ///
    /// # Errors
    ///
    /// Any flush failure.
    pub fn flush(&mut self) -> io::Result<()> {
        // A flush that left the straddle tail in memory would be a lie: the
        // caller flushes to make the file complete, and a session that panics
        // should still leave the log explaining why.
        self.drain_pending()?;
        self.note_gap();
        let left_out = self.bytes.left_out();
        let bytes_settled = self.bytes.settle(SETTLE);
        let events_settled = self.events.settle(SETTLE);
        // Told the truth: a file the disk has not taken, or is short of,
        // is not complete.
        if !bytes_settled || !events_settled {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "the disk did not take the recording within {}s",
                    SETTLE.as_secs()
                ),
            ));
        }
        if left_out > 0 {
            return Err(io::Error::other(format!(
                "{left_out} bytes of the wire were left out of the .bytes file: the disk \
                 was too far behind"
            )));
        }
        Ok(())
    }

    /// Hand both files everything held for them, the straddle tail
    /// included, without waiting for the disk: what a session calls as its
    /// connection ends, while other characters may still be playing.
    /// [`Self::flush`] waits.
    ///
    /// # Errors
    ///
    /// Any failure handing over the held tail.
    pub fn hand_over(&mut self) -> io::Result<()> {
        self.drain_pending()?;
        self.note_gap();
        self.bytes.flush()?;
        self.events.flush()
    }

    /// Where the raw wire went.
    #[must_use]
    pub fn bytes_path(&self) -> &Path {
        &self.bytes_path
    }

    /// Where the structured log went.
    #[must_use]
    pub fn events_path(&self) -> &Path {
        &self.events_path
    }
}
