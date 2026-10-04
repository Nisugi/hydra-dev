//! The byte source: where a session's wire bytes come from.
//!
//! # Why this is a trait
//!
//! It has real implementors that are needed today, not one implementor and a
//! guess at the future: [`LiveSource`](crate::live::LiveSource) is the game
//! connection, [`ReplaySource`](crate::replay::ReplaySource) plays a recorded
//! session back deterministically in a test **with no network**, and
//! [`AnsweringSource`](crate::answering::AnsweringSource) stands in for the
//! game in tests.
//!
//! # Why it yields BYTES, not lines and not frames
//!
//! **Lines would duplicate work that already exists.**
//! `Parser::push_bytes` (in `hydra-protocol`) is the read boundary: it buffers
//! until a newline, so a tag split across two TCP reads is rejoined before
//! parsing. Its own doc says so, and the split-at-every-byte-offset test lives
//! beside it. A line-yielding transport would reimplement that reassembly one
//! layer down, in a place no test drives at every offset.
//!
//! **Frames would invert the layers.** The parser lives in `hydra-protocol`,
//! which sits above this crate. A transport that yielded `Frame` would need
//! `Parser` *below* the crate `Parser` lives in.
//!
//! So: bytes. Chunk boundaries are whatever the source gives, which is exactly
//! what makes replaying a recording exercise the partial-line path for real.
//!
//! # Why not `AsyncRead + AsyncWrite`
//!
//! Considered and rejected. A replay source would have to impersonate a
//! socket, and `AsyncWrite::shutdown` conflates "the recording ended" with
//! "the peer hung up", which a clean disconnect has to tell apart.
//!
//! # Deadlines are the caller's
//!
//! Every wait has a deadline. That deadline is applied by the session with
//! `tokio::time::timeout`, not taken as a parameter here: a timeout belongs to
//! the *policy* that waits, not to the pipe. Passing one in would be a config
//! option with one caller.

use std::future::Future;
use std::io;

/// A source of raw wire bytes for one session.
///
/// `Send` because each session runs as one supervised task, and a task's
/// future must cross threads on a multi-thread runtime.
pub trait ByteSource: Send {
    /// Read the next available chunk into `buf`.
    ///
    /// `Ok(0)` means end of stream: the peer hung up, or the recording ran
    /// out. It is not an error: a clean disconnect (the task ends, no socket
    /// leaks, nothing panics) is the *normal* end of a session, so it must not
    /// arrive as an `Err`.
    fn read(&mut self, buf: &mut [u8]) -> impl Future<Output = io::Result<usize>> + Send;

    /// Write one whole message, as **one** write.
    ///
    /// Two `write_all` calls can emit two TLS records, and the server does not
    /// tolerate a command split across records. That is why this method takes
    /// the finished message rather than offering a `write` plus a
    /// `write_newline`.
    fn write_all(&mut self, message: &[u8]) -> impl Future<Output = io::Result<()>> + Send;

    /// Close the source. **Idempotent**, because no socket may leak and the
    /// session shuts down on several paths -- cancellation, end of stream,
    /// and read error -- which must not be mutually exclusive.
    fn shutdown(&mut self) -> impl Future<Output = io::Result<()>> + Send;
}
