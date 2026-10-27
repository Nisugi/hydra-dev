//! The line transducer: bytes in, [`Frame`]s out.
//!
//! # Why hand-rolled and not an XML library
//!
//! The wire has **no root element**. It is an unbounded sequence of fragments,
//! and several tags are mode switches with no close: a corpus sample of
//! 5,079,826 tags measured 23,328 `<style ...>` opens and **zero** `</style>`
//! closes, plus `<output class="mono"/>` / `<output class=""/>` as an
//! open/close pair that is self-closing at both ends. A tree-building parser
//! must either error or invent structure, and this parser never errors on
//! unknown input.
//!
//! The malformations that would justify a tolerant library are **absent**. In
//! that same sample: 0 tags split across a newline, 0 unquoted attribute
//! values, 0 tags opened without a `>` on the line. The wire is well-lexed
//! even though it is not well-formed. A substring scanner is sufficient, and
//! sufficient is the simplest answer.
//!
//! # The read boundary
//!
//! **A [`Parser`] consumes whole lines and never sees a TCP fragment.** The
//! socket reassembles with `read_until(b'\n')` before decoding, which is
//! correct: the measurement above says the line is a safe frame boundary on
//! this wire. `read_until` on bytes rather than `read_line` on a `String` is
//! also load bearing -- the stream is CP1252, and `read_line` returns
//! `InvalidData` on any non-UTF-8 byte, which would hard-disconnect a client.
//!
//! [`Parser::push_bytes`] implements that reassembly here, so the rule is
//! enforced by this crate rather than assumed of its caller, and so a test can
//! drive a split at every byte offset.
//!
//! **A tag with no `>` before the line ends is not prose.** Appended to the
//! text buffer, it would silently desync parser state. Here it is
//! [`Frame::MalformedTag`]: typed, logged, rendered.
//!
//! # MULTI-LINE CAPTURES: measured, and deliberately not built
//!
//! Buffering a `<compDef>`/`<component>`/`<inv>` whose close tag is on a later
//! line, accumulating until the close arrives, is **not built**, on evidence:
//!
//! ```text
//! $ grep -h -cE '<(compDef|component|inv)[^>]*>[^<]*$' <272 stratified files>
//! 0                       # opens with no close on the same line
//! $ grep -h -o '<compDef' <same files> | wc -l
//! 447095                  # opens in total
//! ```
//!
//! and, driving the parser over 60 of those files, **1,230,355 wire lines
//! with no such open.** Two years of traffic does not contain the case.
//!
//! Such a buffer would also be a black hole. Bounded by `MAX_LINE_BYTES` of
//! *accumulated body*, which is not a bound on frames lost, at a realistic
//! 60-character line it would swallow **4,297 consecutive lines of game
//! text** before the cap fired -- 3,236 at 80 characters, 1,019 at 256. Only
//! a `<prompt>` would break it sooner. That is a multi-thousand-line
//! silent-loss risk for a case the wire has never produced.
//!
//! An unclosed paired tag is [`Frame::MalformedTag`], same as any other
//! tag with no terminator: typed, surfaced, and bounded to its own line.
//! **Upgrade trigger:** if the corpus replay ever reports a `MalformedTag`
//! whose `raw` begins `<compDef`, `<component` or `<inv`, the wire has started
//! sending this and a buffering path is needed -- bounded by *lines*, two
//! or three, not by bytes.
//!
//! # The prompt as a resync barrier
//!
//! At every `<prompt>`, force-close open streams and drop orphaned markup.
//! It is what makes the push/pop imbalance harmless -- the
//! corpus has 19,142 `pushStream` against 14,714 `popStream`, because
//! `pushStream` is not a stack discipline. Prompts are frequent (207,626 in
//! the sample), so this **bounds all state corruption to one round**.
//!
//! # What this parser does NOT do
//!
//! It does not drop lines that look like GSL framing by their first letters.
//! A rule that drops any line beginning `GS` + a lowercase letter also
//! swallows `"GSrule violations are handled by the GameMasters."` and
//! `"GShaldi the merchant nods at you."` -- ordinary game prose, silently
//! discarded. Hydra talks to the game directly, so the case is live. GSL
//! framing, when needed, must key on the `\x1C` prefix that actually marks it.

use crate::frame::Frame;
use crate::text;

mod compass;
mod dispatch;
mod emit;
mod inner;
mod inventory;
mod markup;
mod read;
mod thin;
mod view_item;
mod wire;

use wire::{CLIENT_OPEN, COMMENT_CLOSE, SETTINGS_CLOSE, client_region};

/// Hard ceiling on a single accumulated line.
///
/// A close tag that never comes must not buffer forever. At the limit the
/// buffer is flushed as text rather than grown, so a hostile or
/// broken peer costs bounded memory instead of the process.
const MAX_LINE_BYTES: usize = 256 * 1024;

/// Stateful, per-session line transducer.
///
/// One per session: it holds the stream stack and markup state for **that**
/// character's connection. It is an owned value with no `static` behind it --
/// no process globals -- which is what lets many sessions share a process.
#[derive(Debug, Default)]
pub struct Parser {
    /// Bytes received but not yet terminated by a newline.
    pending: Vec<u8>,
    /// Streams opened and not yet closed; the last is current.
    streams: Vec<OpenStream>,
    /// Open `<pushBold>` scopes.
    bold_depth: u16,
    /// Innermost `<preset>` / `<style>` id, if any.
    presets: Vec<String>,
    /// Inside an `<output class="mono"/>` region.
    mono: bool,
    /// Open `<a>` / `<d>` links, outermost first.
    links: Vec<crate::frame::Link>,
    /// Links opened past the depth that is kept, and not yet closed.
    links_over: u32,
    /// The `<dialogData id=>` currently open, if any.
    ///
    /// Vitals arrive as `<progressBar>` *inside* `<dialogData id='minivitals'>`,
    /// and the same bar id appears in other dialogs -- `health` in
    /// `minivitals` and `health2` in `injuries`. Without the enclosing id a
    /// consumer cannot tell which gauge it is looking at.
    dialog: Option<String>,
    /// Inside a paired `<openDialog>`, whose body is its panel's markup.
    ///
    /// Whitespace in a panel's markup, between its widgets' tags, is the
    /// panel's and never text (`emit.rs`): the panels the game opens at
    /// login hold a space, `<openDialog ...> </openDialog>`.
    panel: bool,
    /// Where the parser stands relative to the login `<settings>` blob.
    ///
    /// State rather than a within-line scan because the blob exceeds a line:
    /// 513,700 bytes in one measured case, which `MAX_LINE_BYTES` splits.
    settings: wire::SettingsRegion,
    /// The last few bytes seen inside a `<settings>` blob, for matching its
    /// close across a read boundary.
    ///
    /// At most `SETTINGS_CLOSE.len()` bytes, so a 786 KB blob costs eleven bytes
    /// of state rather than 786 KB of buffer. That is what lets `push_bytes`
    /// skip the line cap entirely while a blob is open -- see its settings
    /// arm for why.
    settings_tail: Vec<u8>,
    /// The `<inventoryViewItem>` block being captured across lines.
    ///
    /// The parser's ONLY multi-line capture. See `view_item.rs` for why this
    /// one exists when there is no general capture path, and for the line
    /// bound that keeps its worst case countable.
    view_item: Option<view_item::ViewItem>,
    /// Discarding the tail of a line that exceeded [`MAX_LINE_BYTES`].
    ///
    /// Set when the cap fires, cleared by the next newline. It is what lets
    /// the parser resume on a known boundary instead of mid-token: see
    /// [`Parser::push_bytes`] for the markup-into-prose failure it prevents.
    dropping_oversized_line: bool,
}

/// One open stream redirect, and **which tag opened it**.
///
/// The opener matters because the two forms have different closers, and only
/// the paired one is reliably balanced. MEASURED over 24 corpus files across
/// three years: `<stream id=>`/`</stream>` came to **122 opens and 122 closes,
/// with no file where they differed**, while `<pushStream>`/`<popStream>` came
/// to 17,036 against 13,039 -- the 1.301 imbalance the prompt barrier exists
/// to absorb.
///
/// So `</stream>` must close a stream a paired `<stream>` opened, and never an
/// enclosing `<pushStream>` redirect. Without the opener recorded there is no
/// way to honour that: with a stack of bare ids, a closer guessing
/// "innermost non-empty id" would let a paired `<stream>` nested inside a
/// `<pushStream id='inv'/>` pop `inv`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OpenStream {
    /// The `id=` attribute; `""` for a `<pushStream>` with no id.
    id: String,
    /// Whether the opener was the paired `<stream id=>` form.
    paired: bool,
}

impl Parser {
    /// A parser with no state. Cheap; one per session.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse one complete line, newline already removed.
    ///
    /// Never panics on any input: `tests/parser_never_panics.rs` drives it
    /// with arbitrary bytes and with real malformed corpus fragments.
    pub fn parse_line(&mut self, line: &str) -> Vec<Frame> {
        // **Wrapped so the line-end mark happens exactly once, on every path.**
        // The inner function has several early returns -- a settings blob, a
        // blank line, the oversized guard -- and marking at each is the version
        // that rots: a new early return would silently emit text runs that no
        // consumer could terminate, which is what `ends_line` exists to prevent.
        let mut frames = self.parse_line_inner(line);
        Self::mark_line_end(&mut frames);
        // **Link state does not cross a line boundary.**
        //
        // `links` is popped by `</a>`/`</d>`; cleared only by a prompt, an
        // unclosed `<a href='x'>` would keep accumulating: every later `Text`
        // frame would carry the whole prefix, and clone it. Over three
        // prompt-less lines:
        //
        // ```text
        // link.text = "unclosed linksecond line here"
        // link.text = "unclosed linksecond line herethird line here"
        // ```
        //
        // That is O(N^2) bytes through the broadcast ring for N lines, on
        // input this crate's own hostile-fragment tests produce.
        //
        // Clearing here rather than tracking the close is right because this
        // parser is LINE-SCOPED by design: a paired tag whose close is not on
        // the same line becomes a `MalformedTag` rather than being buffered
        // (see `parse_line_inner`'s close-tag scan, and MULTI-LINE CAPTURES in
        // the module header). Link state surviving the boundary would
        // contradict that, and the corpus has no tag spanning a line.
        self.links.clear();
        self.links_over = 0;
        frames
    }

    fn parse_line_inner(&mut self, line: &str) -> Vec<Frame> {
        let line = line.trim_end_matches(['\r', '\n']);
        let mut frames = Vec::new();

        let Some(mut rest) = self.continue_settings_blob(line) else {
            return frames;
        };

        // An open `<inventoryViewItem>` owns the line until its close.
        if self.view_item.is_some() {
            self.begin_captured_line(&mut frames);
        }
        if self.view_item.is_none() && rest.is_empty() {
            // Preserve intentional blank lines: vertical spacing is content.
            frames.push(self.text_frame(""));
            return frames;
        }

        // **One loop, two modes, and no recursion.** A line can open and
        // close captures any number of times. Were each handoff a nested
        // call -- `parse_line` into the capture and back into `parse_line` --
        // 2,000 `<inventoryViewItem>` open/close pairs on one 92 KB line,
        // under the line cap, would overflow a 2 MiB stack in a release
        // build. That is an abort, not a panic, so it would take every
        // session in the process with it.
        //
        // Each turn either consumes at least one tag or switches mode, so this
        // terminates, and stack depth no longer depends on the input.
        loop {
            let next = if self.view_item.is_some() {
                self.view_item_line(rest, &mut frames)
            } else {
                self.parse_ordinary(rest, &mut frames)
            };
            match next {
                Some(after) => rest = after,
                None => return frames,
            }
        }
    }

    /// Parse `line` outside any capture, until it ends or opens one.
    ///
    /// Returns the rest of the line when an `<inventoryViewItem>` opened
    /// part-way through it, for the capture to take over.
    fn parse_ordinary<'a>(&mut self, line: &'a str, frames: &mut Vec<Frame>) -> Option<&'a str> {
        let mut buffer = String::new();
        let mut rest = line;

        while !rest.is_empty() {
            let Some(start) = text::find_tag_start(rest) else {
                buffer.push_str(rest);
                break;
            };
            if start > 0 {
                buffer.push_str(&rest[..start]);
            }
            let tail = &rest[start..];

            // `<!-- CLIENT --> ... <!-- ENDCLIENT -->` is a client-echo
            // REGION, not a comment pair, and everything inside it is the
            // client's own traffic rather than server output: `!--`,
            // `stgupd`, `options`, `o`, `w` and `<r` appear inside such a
            // region, none of them ever sent by the game.
            //
            // The player's typed command is the one part worth keeping:
            // `<!-- CLIENT --><c>;go2 3609<!-- ENDCLIENT -->` is how a replay
            // knows what the player did. So the region is consumed here and
            // its `<c>` body becomes a frame; the settings chatter around it
            // is discarded with the region rather than misread as protocol.
            if tail.starts_with(CLIENT_OPEN) {
                self.flush(&mut buffer, frames);
                let (frame, after) = client_region(tail);
                if let Some(frame) = frame {
                    frames.push(frame);
                }
                rest = after;
                continue;
            }

            // `<settings> ... </settings>` is the client-configuration blob
            // the server sends once at login: window layout, palettes,
            // highlight strings, sound files, macros. It is a self-contained
            // document with its own vocabulary -- `h`, `dc`, `cmdline`,
            // `ignores`, `panels`, `toggles` and about twenty more, none of
            // them game protocol.
            //
            // The open tag, the close tag and all the inner names arrive as
            // one blob. The right unit is the REGION, not a list of names to
            // keep extending.
            //
            // Hydra keeps its own configuration, so the blob is consumed
            // whole and reported as one frame. Modelling its contents would
            // claim a protocol understanding this crate does not have;
            // letting its inner names reach `UnknownTag` would cry wolf on
            // every login.
            // The region is parser STATE, not a within-line scan, because the
            // blob can be bigger than a line -- over 500 KB on one line, which
            // the MAX_LINE_BYTES guard necessarily splits. A scan that only
            // looked inside this line would lose the close and leak the blob's
            // private element names into UnknownTag on every login.
            if tail.starts_with("<settings ") || tail.starts_with("<settings>") {
                self.flush(&mut buffer, frames);
                frames.push(Frame::ClientSettings);
                let Some(at) = tail.find(SETTINGS_CLOSE) else {
                    self.settings = wire::SettingsRegion::Open;
                    break;
                };
                rest = &tail[at + SETTINGS_CLOSE.len()..];
                continue;
            }

            // Any other XML comment is not an element: it has no name, and `>`
            // may appear inside it, so it is consumed on its own terms.
            if let Some(body) = tail.strip_prefix("<!--") {
                let Some(at) = body.find(COMMENT_CLOSE) else {
                    self.flush(&mut buffer, frames);
                    frames.push(Frame::MalformedTag {
                        raw: tail.to_owned(),
                    });
                    break;
                };
                rest = &body[at + COMMENT_CLOSE.len()..];
                continue;
            }

            // The first `>` ends the tag, quoted or not. A `>` inside a quoted
            // attribute value would cut the tag short here; the game writes
            // one as `&gt;`. Over 1,371 recorded session files chosen at
            // random there is no tag with a raw `>` inside a quoted value
            // (the regex
            // `<[A-Za-z][^<>]*?(?:"[^"<]*>[^"<]*"|'[^'<]*>[^'<]*')[^<]*?>`
            // over each file's bytes). Left as it is on that evidence; the
            // trigger to change it is one such tag on the wire.
            let Some(close) = tail.find('>') else {
                // A tag that never closed is typed and logged, not smuggled
                // into prose, where it would silently desync the parser.
                self.flush(&mut buffer, frames);
                frames.push(Frame::MalformedTag {
                    raw: tail.to_owned(),
                });
                break;
            };
            let open = &tail[..=close];
            rest = &tail[close + 1..];

            // A paired tag is handed to dispatch WHOLE -- `<prompt>x</prompt>`,
            // not `<prompt>` -- because its body is the frame's content. Cut
            // at the first `>` instead and every paired handler sees an empty
            // body.
            let mut tag = open;
            if !open.ends_with("/>") && !text::is_close_tag(open) && is_paired(open) {
                let close_tag = format!("</{}>", text::tag_name(open));
                // A paired tag whose close is not on this line is typed and
                // surfaced, never buffered: see MULTI-LINE CAPTURES in the
                // module header for the measurement behind that. The answer
                // is a frame rather than a silent drop, as for any tag that
                // cannot be read.
                let Some(at) = tail.find(&close_tag) else {
                    self.flush(&mut buffer, frames);
                    frames.push(Frame::MalformedTag {
                        raw: tail.to_owned(),
                    });
                    break;
                };
                let end = at + close_tag.len();
                tag = &tail[..end];
                rest = &tail[end..];
            }

            self.dispatch(tag, &mut buffer, frames);

            // Opening an `<inventoryViewItem>` hands the REST of this line to
            // the capture. Without this the envelope would open the capture
            // and the line keep parsing normally, so the
            // `<result command='look'>` that follows it on the same line
            // would route to `WindowHints` and its whole section be lost --
            // one section per response.
            if self.view_item.is_some() && !rest.is_empty() {
                self.flush(&mut buffer, frames);
                return Some(rest);
            }
        }

        self.flush(&mut buffer, frames);
        None
    }
}

/// Tags whose body is content and must be dispatched whole.
///
/// `<a>` and `<d>` are absent deliberately: their bodies are display text that belongs
/// in the text stream, so they stay markup tags and their close is what pops
/// the link.
///
/// Three of these -- `menu`, `objectives`, `inventoryManager` -- have bodies
/// of CHILDREN rather than text, and are here because something assembles
/// those children (`dispatch.rs`). Left out, the children would tokenize
/// separately and land in `WindowHints`.
fn is_paired(tag: &str) -> bool {
    matches!(
        text::tag_name(tag),
        "prompt"
            | "compass"
            | "spell"
            | "left"
            | "right"
            | "component"
            | "compDef"
            | "inv"
            | "worldEvent"
            // A merchant's announcement or rules, with their links.
            | "egMerchant"
            // A context menu's body is a run of `<mi>` children, so it is
            // captured whole and assembled in `dispatch.rs`. Without this the
            // items tokenize separately and arrive orphaned from the menu
            // that answers for them.
            //
            | "menu"
            | "objectives"
            // A whole-inventory snapshot: one line, ~150 items, all of them
            // `<i>` children. Without this each row would tokenize on its
            // own and the snapshot never be assembled.
            | "inventoryManager"
            // The server teaching us dictionary rows. Without this each
            // `<cli>` tokenizes separately into `WindowHints` -- carrying its
            // attributes, so nothing is lost, but arriving with nothing to
            // join them to.
            | "cmdlist"
    )
}
