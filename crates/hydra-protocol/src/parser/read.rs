//! The read boundary: raw socket bytes reassembled into whole lines.
//!
//! A [`Parser`] never sees a TCP fragment. Bytes are buffered until a
//! newline arrives, so a tag split across two reads is rejoined before parsing and
//! cannot desync the parser. Enforcing that here rather than assuming it of
//! the caller is what lets a test drive a split at every byte offset.

use super::wire::decode_wire_line;
use super::wire::{SETTINGS_CLOSE, SettingsRegion};
use super::{MAX_LINE_BYTES, Parser};
use crate::frame::Frame;

/// The start of a `<prompt>`: the resync barrier that ends an unclosed
/// settings blob. Shorter than [`SETTINGS_CLOSE`], so the same tail holds it.
const PROMPT_OPEN: &[u8] = b"<prompt";

impl Parser {
    /// Feed raw socket bytes; get frames for every **complete** line.
    ///
    /// This is the read boundary. Bytes are buffered until a `\n` arrives, so
    /// a tag split across two TCP reads is rejoined before parsing and cannot
    /// desync the parser. An unterminated trailing fragment stays pending for
    /// the next call -- and is therefore never parsed as if it were complete,
    /// which is the failure this method exists to prevent. [`Self::finish`]
    /// reads that fragment once the stream has ended.
    pub fn push_bytes(&mut self, chunk: &[u8]) -> Vec<Frame> {
        self.push(chunk)
    }

    /// The stream has ended: whatever waits for a newline that will not
    /// come is parsed as the last line, a tail an oversized line left
    /// behind dropped as the newline would have dropped it. Nothing is
    /// pending after.
    pub fn finish(&mut self) -> Vec<Frame> {
        if std::mem::take(&mut self.dropping_oversized_line) {
            self.pending.clear();
            return Vec::new();
        }
        self.settings_tail.clear();
        if self.pending.is_empty() || self.pending.iter().all(|&byte| byte == b'\r') {
            self.pending.clear();
            return Vec::new();
        }
        let line = decode_wire_line(&self.pending);
        self.pending.clear();
        self.parse_line(&line)
    }

    /// [`Self::push_bytes`]'s work.
    fn push(&mut self, chunk: &[u8]) -> Vec<Frame> {
        let mut frames = Vec::new();
        for &byte in chunk {
            if byte == b'\n' {
                // The newline ends an oversized line's discarded tail too:
                // this is the known boundary the drop was waiting for.
                if std::mem::take(&mut self.dropping_oversized_line) {
                    self.pending.clear();
                    continue;
                }
                // A tag never spans a newline, so neither does a close
                // matched from the blob's tail.
                self.settings_tail.clear();
                // A blob line that closed with nothing after it is not a
                // blank line; `parse_line` yields nothing for it, and so
                // does this. See `SettingsRegion::ClosedThisLine`. A line
                // ended `\r\n` leaves its `\r` here, and that is nothing too.
                if self.settings == SettingsRegion::ClosedThisLine {
                    self.settings = SettingsRegion::Outside;
                    if self.pending.iter().all(|&byte| byte == b'\r') {
                        self.pending.clear();
                        continue;
                    }
                }
                let line = decode_wire_line(&self.pending);
                self.pending.clear();
                frames.extend(self.parse_line(&line));
            } else if self.dropping_oversized_line {
                // Mid-discard: swallow bytes until the newline above.
            } else if self.settings == SettingsRegion::Open {
                // **Inside the blob, nothing is buffered at all.**
                //
                // The blob is client configuration rather than game output, so
                // there is nothing in it to parse -- only its END matters.
                // Scanning for that end byte by byte means the buffer never
                // grows, so the cap below is never reached inside a blob. Were
                // the blob fed through the cap, its failure modes would be:
                //
                // * a blob over TWO caps having its second chunk reported as a
                //   262,144-byte `MalformedTag` and the rest of the line --
                //   INCLUDING `</settings>` -- discarded, leaving the region
                //   open to swallow the whole login burst;
                // * a `</settings>` straddling a chunk boundary never matched,
                //   because each capped chunk is searched alone.
                //
                // Blobs over 500 KB are real, close to two caps.
                //
                // `settings_tail` holds only the last few bytes, so a close split
                // across reads still matches. See
                // `tests/settings_blob_spans_chunks.rs`.
                self.settings_tail.push(byte);
                let close = SETTINGS_CLOSE.as_bytes();
                if self.settings_tail.len() > close.len() {
                    self.settings_tail.remove(0);
                }
                if self.settings_tail == close {
                    self.settings = SettingsRegion::ClosedThisLine;
                    self.settings_tail.clear();
                } else if self.settings_tail.ends_with(PROMPT_OPEN) {
                    // **A prompt breaks the region here too.** `parse_line`
                    // already ends a blob whose close never came at the first
                    // `<prompt`, but this arm discards bytes before
                    // `parse_line` sees them, so without this the barrier
                    // would never fire and an unclosed blob would swallow the
                    // rest of the session. The prompt's own bytes are put back
                    // so it parses as the resync point it is.
                    self.settings = SettingsRegion::Outside;
                    self.settings_tail.clear();
                    self.pending.extend_from_slice(PROMPT_OPEN);
                }
            } else if self.pending.len() < MAX_LINE_BYTES {
                self.pending.push(byte);
            } else if !self.dropping_oversized_line {
                // Runaway line. The buffer must not grow without bound, but it
                // must also not be re-parsed: the cap falls at an arbitrary
                // byte, which is usually mid-tag, and feeding that to
                // `parse_line` would split `<pushStream id='room'/>` into a
                // `MalformedTag { raw: "<push" }` plus the literal text
                // `Stream id='room'/>BODY` -- raw markup rendered to the user,
                // the exact failure this parser's header says it avoids,
                // merely moved from the tag scanner to the length guard.
                //
                // So the oversized buffer is reported once, as one typed
                // frame, and the rest of the line is DISCARDED up to the next
                // newline. Resuming on a known boundary is what keeps
                // `push_bytes` and `parse_line` in agreement about which
                // frames a line yields.
                //
                // ONE exception, and it is the case that made the cap
                // necessary: the login `<settings>` blob is legitimately
                // bigger than the cap -- over 500 KB on one line -- and is
                // consumed as a region rather than parsed. Handing it to
                // `parse_line` opens that region and the rest of the blob is
                // then swallowed by the region, not misread as markup, so
                // there is nothing to truncate mid-tag. Without this branch
                // the blob would become a MalformedTag on every login, which
                // is the cry-wolf failure the region exists to prevent.
                //
                // NOTE: with the settings arm above, a blob never reaches
                // this branch after its FIRST cap -- that arm takes over the
                // moment `<settings` opens the region. This remains for the
                // first chunk, which is the one that opens it.

                // **The triggering byte belongs to the line**, as the arm
                // above pushes it; otherwise one byte would be silently lost
                // at every cap boundary. A parser that reports what it saw
                // must not quietly drop a byte it saw.
                self.pending.push(byte);
                let raw = decode_wire_line(&self.pending);
                self.pending.clear();
                self.dropping_oversized_line = true;
                // The blob's own tag, as `parse_line` knows it: `<settingsInfo`
                // begins the same and opens no region.
                let opens = raw.trim_start();
                if opens.starts_with("<settings ") || opens.starts_with("<settings>") {
                    frames.extend(self.parse_line(&raw));
                    // The region now owns the rest of the line, so the tail
                    // is fed through rather than dropped.
                    self.dropping_oversized_line = false;
                } else {
                    frames.push(Frame::MalformedTag { raw });
                }
            }
        }
        frames
    }

    /// Bytes buffered awaiting a newline. Zero except mid-line.
    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }
}
