//! Tag dispatch: which frame each wire tag becomes.
//!
//! # Modelled and thin
//!
//! Room, prompt and vitals get real handlers here. Every other tag in
//! [`crate::tags`] still produces a typed frame -- it parses, it reaches the
//! caller, it renders -- but its fields are the wire's attributes rather
//! than a modelled interpretation. There is no `todo!()` and no `panic!()`
//! anywhere in this crate: both are denied by the workspace lints, and the
//! parser never panics.
//!
//! # Nothing that arrives is dropped
//!
//! Every tag that comes in produces a frame. A known tag with nothing to
//! model is not "nothing happened": discarding known-but-unhandled tags, or
//! dropping a few names before the unknown check, would make whole tags
//! vanish with no user-visible trace. **Being in [`crate::tags`] must never
//! be what silences a tag** -- the same shape `tags.rs` records, where an
//! explicit arm shields a name from the check meant to catch it.
//!
//! `tests/every_tag_is_observable.rs` generates every table tag in open,
//! close and self-closing form and asserts each produces a frame. Most close
//! forms never arrive -- only a couple of dozen element names ever appear as
//! a close tag at all -- but a tag Simutronics starts sending tomorrow
//! arrives without warning, so the rule has to be cheap across all of them
//! rather than one modelled case each.
//!
//! [`Frame::Structural`] is how: every arm with nothing to model pushes one,
//! carrying the raw bytes. `<a>`/`</a>` and `<d>`/`</d>` are the bulk of them
//! and their effect genuinely IS in `Text.link` -- but only if a following
//! text frame exists, and at end of line none does, so they emit too.
//!
//! # The cost, measured rather than guessed
//!
//! Replaying 60 stratified corpus files through `Parser::push_bytes`:
//!
//! ```text
//! files=60 total_frames=5912327 structural=2098146 (35.5%)
//!    1508330  a          130761  pushBold      2827  openDialog
//!     212831  dialogData  73252  style         1019  resource
//!     130761  popBold     29408  d              526  stream
//! ```
//!
//! **Just over a third of all frames.** That is the honest price of the rule
//! and it is why [`Frame::is_structural`] ships in this crate rather than
//! being left to each consumer: a renderer, the replay differ and the model
//! all need the same one-line predicate.
//!
//! The risk is that `Structural` becomes a dumping ground. Two things hold
//! it: it carries `raw`, so nothing is unrecoverable, and
//! `tests/every_tag_is_observable.rs` counts what lands here, so a tag
//! *moving into* `Structural` shows up in a diff instead of silently.

use super::Parser;
use super::compass::directions;
use super::inner::{children, inner_text, open_tag};
use super::markup::is_markup;
use super::thin::thin_frame;
use crate::frame::{EbonGateMerchant, Frame, MerchantStatus, ProgressBar};
use crate::numbers::{parse_amount, parse_duration_secs};
use crate::runs::Runs;
use crate::tags;
use crate::text;

impl Parser {
    /// Route one complete tag to its handler.
    ///
    /// `buffer` holds display text accumulated since the last frame; a handler
    /// that emits a frame flushes it first so ordering is preserved.
    pub(super) fn dispatch(&mut self, tag: &str, buffer: &mut String, frames: &mut Vec<Frame>) {
        let name = text::tag_name(tag);
        let closing = text::is_close_tag(tag);

        // Markup tags change style state and emit no frame of their own, but
        // they do split the text run, so the buffer flushes first.
        if is_markup(name) {
            self.flush(buffer, frames);
            self.markup_tag(tag, frames);
            return;
        }

        if closing {
            self.close_tag(tag, buffer, frames);
            return;
        }

        match name {
            // --- prompt: also the resync barrier ---------------------------
            "prompt" => {
                self.flush(buffer, frames);
                self.prompt(tag, frames);
            }

            // --- room -----------------------------------------------------
            "nav" => {
                self.flush(buffer, frames);
                // **No `unwrap_or_default()`.** A bare `<nav/>` is a real
                // shape -- an arrival at a room with no UID -- and turning it
                // into `id: ""` hands a consumer an empty string it cannot
                // tell from a real UID.
                frames.push(Frame::RoomId {
                    id: text::attribute(tag, "rm"),
                });
            }
            "streamWindow" => {
                self.flush(buffer, frames);
                frames.push(Frame::StreamWindow {
                    id: text::attribute(tag, "id").unwrap_or_default(),
                    title: text::attribute(tag, "title"),
                    subtitle: text::attribute(tag, "subtitle"),
                    // Every attribute, not only the three lifted: see the
                    // variant's docs for the census; `location` and `target`
                    // ride ~99% of these tags.
                    attrs: text::attributes(tag),
                });
            }
            // Same fact, two controls: a streamBox and a stream window.
            // `clearDynaStream` must not reach `thin.rs` and become a
            // `StreamWindow` -- a clear reported as a DECLARATION.
            "clearStream" | "clearDynaStream" => self.clear_stream(tag, buffer, frames),
            "pushStream" => {
                self.flush(buffer, frames);
                let id = text::attribute(tag, "id").unwrap_or_default();
                self.open_stream(id, false, frames);
            }
            // `<stream id=X>...</stream>` is the PAIRED form of the same
            // redirect (an inline redirect), so it must establish the same
            // routing context.
            //
            // Falling through to `thin.rs`'s `"streamId" | "stream" | ...`
            // arm would make it a `Frame::StreamWindow` -- a WINDOW
            // DECLARATION -- while its body went to `main` untagged: rows of
            // `<stream id="Spells">`, each a spell-list entry, delivered as
            // story prose. Anything filtering on `stream == "Spells"` would see
            // none of them, and a consumer keeping a window registry would be
            // told a window had just been declared.
            //
            // **`dynaStream` is the same shape one control over**: a
            // text-content feed for a streamBox control, so its paired form
            // establishes the same routing context.
            "stream" | "dynaStream" if !tag.trim_end().ends_with("/>") => {
                self.flush(buffer, frames);
                let id = text::attribute(tag, "id").unwrap_or_default();
                self.open_stream(id, true, frames);
            }
            // Self-closing: no body to route, and still not a window.
            // Structural, so nothing is dropped -- `thin.rs`'s fallthrough
            // would make it a `WindowHints` or a `StreamWindow`, the same
            // wrong answer the paired arm above avoids, in the one form that
            // arm's guard excludes.
            "stream" | "dynaStream" => self.structural_only(name, tag, buffer, frames),
            "popStream" => {
                self.flush(buffer, frames);
                self.pop_stream(tag, frames);
            }
            "compass" => {
                self.flush(buffer, frames);
                frames.push(Frame::Compass {
                    directions: directions(tag),
                });
            }
            // These always close on the line they open; one that does not is
            // a MalformedTag and never reaches dispatch.
            "component" | "compDef" | "inv" => {
                self.flush(buffer, frames);
                self.inline_paired(tag, frames);
            }
            "egMerchant" => self.eg_merchant(tag, buffer, frames),
            // Also one line, always: even a 60-item menu arrives on one.
            // Assembled rather than emitted per-tag, so the coordinates stay
            // attached to the menu that answers for them.
            // Bodies that are not prose on this line: three assembled from
            // CHILDREN, and one captured across lines. See `assembled`.
            "menu" | "objectives" | "inventoryManager" | "inventoryViewItem" | "cmdlist" => {
                self.flush(buffer, frames);
                self.assembled(name, tag, frames);
            }
            // `picture=` is what makes a `<resource>` a room picture. Without
            // it there is nothing to model -- but "nothing to model" is not
            // "nothing happened", so it is still a frame.
            "resource" => {
                self.flush(buffer, frames);
                match text::attribute_u32(tag, "picture") {
                    Some(id) => frames.push(Frame::RoomPicture { id }),
                    None => frames.push(Frame::structural(name, tag)),
                }
            }

            // --- vitals ---------------------------------------------------
            "progressBar" => {
                self.flush(buffer, frames);
                frames.push(progress_bar(tag, self.dialog.as_deref()));
            }
            "dialogData" => {
                self.flush(buffer, frames);
                let id = text::attribute(tag, "id").unwrap_or_default();
                // `clear='t'` on the OPEN tag is the wire's real "replace this
                // dialog's contents" signal, and it is paired, not
                // self-closing: measured over 40 corpus files, 26,745
                // `clear='t'` opens against **zero** self-closing ones.
                // Reading only `ends_with("/>")` would miss the form that
                // actually occurs, and a stale buff list would never be
                // cleared.
                //
                // A self-closing `dialogData` has no body to open either, so
                // both it and `clear='t'` mean the same thing: clear the
                // dialog. A paired one additionally becomes the enclosing
                // dialog for the `<progressBar>`s inside it.
                // A Lich script built with REXML writes `clear="true"`.
                let clears = matches!(text::attribute(tag, "clear").as_deref(), Some("t" | "true"))
                    || tag.ends_with("/>");
                if clears {
                    frames.push(Frame::ClearDialogData { id: id.clone() });
                }
                if !tag.ends_with("/>") {
                    // **A paired open emits, whether or not it clears.**
                    //
                    // Otherwise `<dialogData id='expr'>` with no `clear=`
                    // would produce no frame at all: the dialog opens, its
                    // widgets follow, and nothing tells a consumer which
                    // dialog they are in.
                    //
                    // `DialogOpen` is the existing frame for "a dialog is
                    // open" -- `openDialog` uses it -- so this is the same
                    // fact reaching the same place rather than new vocabulary.
                    frames.push(Frame::DialogOpen {
                        id: id.clone(),
                        title: None,
                        attrs: text::attributes(tag),
                    });
                    self.dialog = Some(id);
                }
            }
            "clearDialogData" => {
                self.flush(buffer, frames);
                frames.push(Frame::ClearDialogData {
                    id: text::attribute(tag, "id").unwrap_or_default(),
                });
            }

            // --- everything else: typed, thin, never dropped ---------------
            _ => self.thin(name, tag, buffer, frames),
        }
    }

    /// A tag with no state of its own here, typed by `thin.rs`; a paired
    /// `<openDialog>` opens its panel's markup, whose whitespace is not text
    /// (`emit.rs`).
    fn thin(&mut self, name: &str, tag: &str, buffer: &mut String, frames: &mut Vec<Frame>) {
        self.flush(buffer, frames);
        // A picture is placed in the stream it came in, which only the
        // parser knows.
        if matches!(name, "sagaImage" | "sagaimage") {
            frames.push(Frame::InlineImage(inline_image(tag, self.current_stream())));
            return;
        }
        frames.push(thin_frame(name, tag, self.dialog.as_deref()));
        if name.eq_ignore_ascii_case("openDialog") {
            self.panel = !tag.ends_with("/>");
        }
    }

    /// `<popStream>`: close the stream it NAMES, not merely the innermost.
    ///
    /// Popping the innermost entry regardless would make
    /// `<pushStream id='a'/><pushStream id='b'/><popStream id='a'/>` pop `b`
    /// while announcing that `a` was popped and resumed, so every following
    /// line would route to the wrong window. Nesting is real -- 151 lines in a
    /// 272-file sample carry two pushes -- and since `pushStream` is not
    /// stack-disciplined (19,142 pushes to 14,714 pops), a mismatch is the
    /// expected case rather than the exotic one.
    fn pop_stream(&mut self, tag: &str, frames: &mut Vec<Frame>) {
        let id = text::attribute(tag, "id");
        match &id {
            // Remove the named stream wherever it sits. If it is not open at
            // all, touch nothing: popping an unrelated stream to honour a pop
            // that does not apply is the failure above.
            Some(named) => {
                if let Some(at) = self.streams.iter().rposition(|s| &s.id == named) {
                    self.streams.remove(at);
                }
            }
            // A bare `<popStream/>` means "the current one", which is 625 of
            // the pops in that sample.
            None => {
                self.streams.pop();
            }
        }
        frames.push(Frame::StreamPop { id });
        self.resume_enclosing(frames);
    }

    /// Open a redirect, recording which form opened it.
    ///
    /// Shared by `<pushStream>` and the paired `<stream id=>`, which establish
    /// the same routing context and differ only in how they close -- see
    /// [`OpenStream`](super::OpenStream).
    fn open_stream(&mut self, id: String, paired: bool, frames: &mut Vec<Frame>) {
        self.streams.push(super::OpenStream {
            id: id.clone(),
            paired,
        });
        frames.push(Frame::StreamPush { id });
    }

    /// Announce the stream that is current again after a close, if any.
    ///
    /// A scalar consumer tracks one current stream, so it needs telling that an
    /// enclosing redirect is back in force; nothing is emitted when the stack
    /// empties, because `""` is the main window and `StreamPop` already said so.
    fn resume_enclosing(&mut self, frames: &mut Vec<Frame>) {
        if let Some(resumed) = self.streams.last().map(|s| s.id.clone()) {
            frames.push(Frame::StreamResume { id: resumed });
        }
    }

    /// `<prompt>`: emit the frame, then resync.
    ///
    /// The resync is what makes the measured `pushStream`:`popStream`
    /// imbalance of 1.301 harmless. Prompts are trustworthy whether or not a
    /// Lich is attached, so every prompt force-closes whatever was left open.
    /// This bounds state corruption to one round.
    fn prompt(&mut self, tag: &str, frames: &mut Vec<Frame>) {
        let time = text::attribute(tag, "time").unwrap_or_default();
        let inner = inner_text(tag);
        // **The forced pops come BEFORE the prompt.**
        //
        // A consumer that snapshots on `Prompt` -- which is the documented
        // round boundary -- would otherwise snapshot with streams still open,
        // and see them close after the boundary they define.
        for open in std::mem::take(&mut self.streams).into_iter().rev() {
            frames.push(Frame::StreamPopForced { id: open.id });
        }
        frames.push(Frame::Prompt {
            time,
            // **STRIPPED, like every other text that reaches a terminal.**
            //
            // `emit.rs` and `inner.rs` pair `decode_entities` with
            // `strip_control_chars` too, and a prompt can be printed straight
            // to a terminal.
            //
            // The game socket is PLAIN TCP, so the bytes are not merely
            // untrusted-because-remote, they are modifiable in flight.
            // `<prompt time="1">&#27;]52;c;...&#7;</prompt>` decodes to a real
            // ESC and BEL: an OSC-52 sequence writes the terminal's clipboard.
            // Entities are decoded HERE, so the control characters do not
            // exist on the wire for anything upstream to have caught.
            text: text::strip_control_chars(&text::decode_entities(&inner)),
        });
        self.bold_depth = 0;
        self.presets.clear();
        self.links.clear();
        self.links_over = 0;
        self.mono = false;
        self.dialog = None;
        self.panel = false;
    }

    /// A `<component>`/`<compDef>`/`<inv>`, which always opens and closes on
    /// one line (see [`menu`] for the other shape of the same idea): 447,095 opens in a 272-file corpus sample, none spanning a
    /// line (see MULTI-LINE CAPTURES in `parser.rs`).
    fn inline_paired(&mut self, tag: &str, frames: &mut Vec<Frame>) {
        // From the open tag, never the whole paired string (`inner::open_tag`
        // says why): asked of the whole, an envelope that sent no `id` would
        // be given its first child's.
        let id = text::attribute(open_tag(tag), "id").unwrap_or_default();
        let mut unmodelled = Vec::new();
        let body = self.parse_runs_reporting(&inner_text(tag), &mut unmodelled);
        // `<inv>` is a container's contents, not a room component: same shape
        // on the wire, different frame, so the name is what decides.
        if text::tag_name(tag) == "inv" {
            frames.push(Frame::ContainerItem {
                container_id: id,
                content: body,
            });
        } else {
            frames.push(Frame::Component { id, body });
        }
        // **After the frame, in wire order.** A consumer sees the component it
        // can use, then whatever the body carried that this parser does not
        // model. Emitted here rather than inside `parse_runs_reporting`
        // because only the caller knows which frame the body belonged to, and
        // an unmodelled tag shows *after* the thing it was found in.
        unmodelled_after(unmodelled, frames);
    }

    /// An `<egMerchant>`: its attributes from the open tag, its body as runs,
    /// so a link in an announcement stays a link. Paired with its
    /// announcement or rules as the body, or self-closing with none; on one
    /// line, as every paired tag is.
    fn eg_merchant(&mut self, tag: &str, buffer: &mut String, frames: &mut Vec<Frame>) {
        self.flush(buffer, frames);
        let open = open_tag(tag);
        let mut unmodelled = Vec::new();
        let text = self.parse_runs_reporting(&inner_text(tag), &mut unmodelled);
        let trimmed = |name| text::attribute(open, name).map(|value| value.trim().to_owned());
        let positive = |name| text::attribute_u32(open, name).filter(|&n| n > 0);
        frames.push(Frame::EbonGateMerchant(EbonGateMerchant {
            name: trimmed("name").unwrap_or_default(),
            room: trimmed("room").unwrap_or_default(),
            status: MerchantStatus::parse(&trimmed("status").unwrap_or_default()),
            expires_min: positive("expires"),
            time: positive("time"),
            text,
            attrs: text::attributes(open),
        }));
        unmodelled_after(unmodelled, frames);
    }

    /// A closing tag that is not markup.
    ///
    /// **Every close emits.** The only branch here is *which* frame: a close
    /// whose name this parser does not know is [`Frame::UnknownTag`] and worth
    /// a look; a close whose name it does know is [`Frame::Structural`] and is
    /// not. Neither is silent: being in [`crate::tags`] must never be what
    /// silences a tag (this file's header).
    fn close_tag(&mut self, tag: &str, buffer: &mut String, frames: &mut Vec<Frame>) {
        let name = text::tag_name(tag);
        self.flush(buffer, frames);
        // `</dialogData>` ends the dialog that encloses the `<progressBar>`s
        // inside it, and `</openDialog>` the panel's markup.
        if name == "dialogData" {
            self.dialog = None;
        }
        if name.eq_ignore_ascii_case("openDialog") {
            self.panel = false;
        }
        // `</stream>` ends the paired redirect its opener established, and it
        // emits `StreamPop` to say so.
        //
        // Removing the entry and emitting `Frame::Structural` would keep the
        // parser's own stack right while telling a frame-stream consumer
        // nothing -- and the frame stream is the only thing a router can see.
        // A run of self-contained `<stream id="Spells">` rows would leave the
        // frame stream standing at that depth when the next prompt arrived,
        // and the prompt barrier could not paper over it: `mem::take` would
        // have nothing left to force-pop, because the closer had already
        // removed the entries. The barrier's guarantee would hold for the
        // parser and be empty for everyone downstream.
        //
        // It closes the innermost entry a PAIRED `<stream>` opened, so a stray
        // close cannot unroute an enclosing `<pushStream>`. That distinction is
        // what [`OpenStream`](super::OpenStream) records, and the measurement
        // there is why: the paired form is exactly balanced on real traffic
        // while `pushStream` is not, so a close with no paired entry open is not
        // this stream's close. Such a close falls through and emits
        // `Structural` -- "every close emits" is the rule above, and a close
        // that popped nothing is not a pop.
        // **`dynaStream` too.** The open arm above takes
        // `"stream" | "dynaStream"` together and calls `open_stream(.., true)`
        // for both, so both push a paired entry, and both must pop one: else
        // `<dynaStream id='bugStream'>Details</dynaStream>Back in main` would
        // leave "Back in main" tagged `bugStream`, and every line after it,
        // for the life of the session.
        //
        // A tag that opens a routing context in one arm and is absent from
        // its closer is a leak by construction, which is why the two lists
        // are written to match.
        if matches!(name, "stream" | "dynaStream")
            && let Some(at) = self.streams.iter().rposition(|s| s.paired)
        {
            let open = self.streams.remove(at);
            frames.push(Frame::StreamPop { id: Some(open.id) });
            self.resume_enclosing(frames);
            return;
        }
        // **The bytes the wire sent**, not a close tag made again from its
        // name: rebuilt, `</a >` and a close that carried attributes would be
        // reported as `</a>`, something the wire did not send.
        if tags::is_known(name) {
            frames.push(Frame::structural(name, tag));
        } else {
            frames.push(Frame::UnknownTag {
                name: name.to_owned(),
                raw: tag.to_owned(),
            });
        }
    }
}

/// `<progressBar>` -- the vitals handler.
///
/// `value=` is a **percentage**, not the current value; the numbers live in
/// `text=`. See [`crate::numbers`] for the two traps this avoids.
fn progress_bar(tag: &str, dialog: Option<&str>) -> Frame {
    let text_attr = text::attribute(tag, "text").unwrap_or_default();
    Frame::ProgressBar(ProgressBar {
        id: text::attribute(tag, "id").unwrap_or_default(),
        dialog: dialog.map(str::to_owned),
        percent: text::attribute_u32(tag, "value").unwrap_or_default(),
        amount: parse_amount(&text_attr),
        time_remaining_secs: text::attribute(tag, "time")
            .as_deref()
            .and_then(parse_duration_secs),
        text: text_attr,
        attrs: text::attributes(tag),
    })
}

/// Runs helper. Its only caller is `tests/golden_room.rs` -- no library code
/// calls it -- so it is public because an integration test cannot see
/// anything less, and it lives here only because it always has.
impl Runs {
    /// True when every run is whitespace.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.runs.iter().all(|r| r.text.trim().is_empty())
    }
}

impl Parser {
    /// Emit [`Frame::ClearStream`] for `clearStream` / `clearDynaStream`.
    ///
    /// Split out with `structural_only` for the same reason: `dispatch` is a
    /// match and clippy counts its lines, so a new arm pays for itself by
    /// moving a body down.
    fn clear_stream(&mut self, tag: &str, buffer: &mut String, frames: &mut Vec<Frame>) {
        self.flush(buffer, frames);
        frames.push(Frame::ClearStream {
            id: text::attribute(tag, "id").unwrap_or_default(),
            attrs: text::attributes(tag),
        });
    }

    /// Emit a tag as [`Frame::Structural`] and nothing else.
    ///
    /// For a tag that is real, carries no payload this parser models, and must
    /// not be guessed at -- a self-closing `<dynaStream/>` is the case that
    /// needed it. Split out to keep `dispatch` under clippy's 100-line limit,
    /// which the `dynaStream` arms took it past.
    fn structural_only(
        &mut self,
        name: &str,
        tag: &str,
        buffer: &mut String,
        frames: &mut Vec<Frame>,
    ) {
        self.flush(buffer, frames);
        frames.push(Frame::structural(name, tag));
    }
}

/// The frame for a known tag found **inside a component body**.
///
/// [`Frame::Structural`] is the floor and stays the answer for almost
/// everything: a tag whose whole content is "it happened" loses nothing by
/// being reported that way, and nothing is lost because the raw form
/// travels with it.
///
/// The exception is a tag that **carries data and has a frame for it**. Such
/// a tag must not lose its frame because of where it appeared: a consumer
/// cannot re-tokenize markup to recover what the parser already parsed.
///
/// # Why a list and not `thin_frame`
///
/// Routing every known tag through `thin_frame` would be too broad:
/// `a_known_tag_inside_a_component_body_is_structural` shows it would turn
/// `<nav rm='7503251'/>` into `WindowHints { id: "nav" }`. `<nav>` is handled
/// in `dispatch`'s own match, not in `thin.rs`, so `thin_frame`'s fallback
/// arm would answer with a default that is meaningless for a room change.
///
/// So the list names the tags whose `thin.rs` arm is correct in any position,
/// and everything else keeps the floor. Adding to it means checking that the
/// arm reads only the tag's own attributes -- which is the whole criterion.
fn body_tag_frame(name: &str, raw: &str) -> Frame {
    match name {
        // `<crtrStatus exist= hostile= dead= .../>`: an id and a flag bag,
        // read entirely from its own attributes. Nearly all of them (~99%)
        // arrive inside a `<component>`.
        "crtrStatus" => super::thin::thin_frame(name, raw, None),
        _ => Frame::structural(name, raw),
    }
}

/// A `<sagaImage>` placed in `stream`: its size at most
/// [`IMAGE_MOST`](crate::frame::IMAGE_MOST) each way, a size of zero or one
/// not a number none.
fn inline_image(tag: &str, stream: String) -> crate::frame::InlineImage {
    let size = |name| {
        text::attribute_u32(tag, name)
            .filter(|&n| n > 0)
            .map(|n| n.min(crate::frame::IMAGE_MOST))
    };
    crate::frame::InlineImage {
        stream,
        src: text::attribute(tag, "src")
            .map(|src| src.trim().to_owned())
            .unwrap_or_default(),
        alt: text::attribute(tag, "alt")
            .map(|alt| alt.trim().to_owned())
            .filter(|alt| !alt.is_empty()),
        width: size("width"),
        height: size("height"),
        attrs: text::attributes(tag),
    }
}

/// The tags a body carried that its frame does not model, each a frame of
/// its own, pushed after the frame the body belonged to.
fn unmodelled_after(unmodelled: Vec<String>, frames: &mut Vec<Frame>) {
    for raw in unmodelled {
        let name = text::tag_name(&raw).to_owned();
        if tags::is_known(&name) {
            // **Typed, not `Structural`, where the tag has a frame.**
            // `Frame::structural` is the floor, and for a tag with no frame
            // of its own it still is. But a tag that HAS a modelled frame
            // must not lose it by virtue of where it appears.
            //
            // `<crtrStatus>` is why it matters: in recorded sessions
            // nearly all of them (~99%) arrive inside a `<component>`,
            // and only a few stand alone. Reported as `Structural`, its
            // flags (`hostile`, `dead`, `stunned`, `prone`, `rooted`,
            // `flying`, `inferior`, `immobile`) would be trapped in a raw
            // string, and a consumer would have to re-tokenize markup to
            // recover a fact the parser already had. Routing through
            // `thin_frame` -- the same function the standalone path uses
            // -- means one answer for one tag, wherever it sits.
            frames.push(body_tag_frame(&name, &raw));
        } else {
            frames.push(Frame::UnknownTag { name, raw });
        }
    }
}

/// Assemble a `<menu>` and the `<mi>` items in its body.
///
/// The body is scanned for tags rather than run through `parse_runs`: a menu
/// carries no prose, only items.
///
/// `coord`, `noun` and `menu_cat` are every attribute recorded so far (the
/// census in [`MenuItem::menu_cat`]); any other is kept in `other`.
fn menu(tag: &str) -> crate::frame::Menu {
    let items = children(tag, "mi")
        .iter()
        .map(|raw| menu_item(raw))
        .collect();
    // The envelope's own attributes come from its open tag, not its body.
    let tag = open_tag(tag);
    crate::frame::Menu {
        id: text::attribute(tag, "id").unwrap_or_default(),
        path: text::attribute(tag, "path"),
        categories: text::attribute(tag, "cat_list")
            .map(|list| list.split_whitespace().map(str::to_owned).collect())
            .unwrap_or_default(),
        items,
    }
}

/// A tag whose body is children, assembled into one frame.
impl Parser {
    /// Tags whose body is not prose on this line.
    ///
    /// Three carry a run of CHILDREN, always on one line, and are assembled
    /// whole so the rows stay attached to the envelope that says what they
    /// are. The fourth opens a capture that owns every following line until
    /// its close -- its body is prose in `<result>` sections, 7 to 50 lines
    /// of it (`view_item.rs`).
    fn assembled(&mut self, name: &str, tag: &str, frames: &mut Vec<Frame>) {
        let named: &[&str] = match name {
            "menu" => {
                frames.push(Frame::MenuResponse(menu(tag)));
                &["mi"]
            }
            "cmdlist" => {
                frames.push(cmdlist(tag));
                &["cli"]
            }
            "inventoryManager" => {
                let (manager, unplaced) = super::inventory::inventory_manager(tag);
                frames.push(manager);
                // A row the tree cannot place is reported as it came.
                frames.extend(unplaced.iter().map(|raw| Frame::structural("i", raw)));
                &["i", "continuation"]
            }
            "inventoryViewItem" => return self.open_view_item(tag, frames),
            _ => {
                frames.push(objectives(tag));
                // A deleted group's `<group>`s are its rows, read above.
                if text::attribute(open_tag(tag), "action").as_deref() == Some("delete-group") {
                    &["objective", "group"]
                } else {
                    &["objective"]
                }
            }
        };
        // Every other tag in the body is reported as any tag is: a child
        // the wire grows is seen, not dropped. What is inside an objective
        // is kept on it instead, with whose it is.
        let holder = (name == "objectives").then_some("objective");
        for (child, raw) in super::inner::other_children(tag, named, holder) {
            if tags::is_known(&child) {
                frames.push(Frame::structural(&child, &raw));
            } else {
                frames.push(Frame::UnknownTag { name: child, raw });
            }
        }
    }
}

/// Assemble an `<objectives>` and the `<objective>` rows in its body.
/// One `<mi>` row.
pub(super) fn menu_item(tag: &str) -> crate::frame::MenuItem {
    crate::frame::MenuItem {
        coord: text::attribute(tag, "coord"),
        noun: text::attribute(tag, "noun"),
        menu_cat: text::attribute(tag, "menu_cat"),
        other: super::inner::unread(tag, &["coord", "noun", "menu_cat"]),
    }
}

fn objectives(tag: &str) -> Frame {
    let action = crate::frame::ObjectivesAction::parse(
        &text::attribute(open_tag(tag), "action").unwrap_or_default(),
    );
    // A group deleted names its rows by `<group>`, read as the rows they are.
    if action == crate::frame::ObjectivesAction::DeleteGroup {
        return Frame::ObjectivesUpdate {
            action,
            entries: children(tag, "group")
                .iter()
                .map(|row| objective(row))
                .collect(),
        };
    }
    let mut inside = super::inner::inside_each(tag, "objective").into_iter();
    let entries = children(tag, "objective")
        .iter()
        .map(|row| {
            let mut objective = objective(row);
            for tag in inside.next().unwrap_or_default() {
                match text::tag_name(&tag) {
                    "reward" => objective.rewards.push(crate::frame::ObjectiveReward {
                        kind: text::attribute(&tag, "type").unwrap_or_default(),
                        amount: text::attribute(&tag, "amount").and_then(|n| n.trim().parse().ok()),
                        other: super::inner::unread(&tag, &["type", "amount"]),
                    }),
                    "action" => objective.actions.push(crate::frame::ObjectiveAction {
                        kind: text::attribute(&tag, "type").unwrap_or_default(),
                        command: text::attribute(&tag, "cmd").unwrap_or_default(),
                        other: super::inner::unread(&tag, &["type", "cmd"]),
                    }),
                    _ => objective.children.push(tag),
                }
            }
            objective
        })
        .collect();
    Frame::ObjectivesUpdate { action, entries }
}

/// One `<objective>` row. Every attribute the wire sends is typed; see
/// [`crate::frame::Objective`] for which are guaranteed.
pub(super) fn objective(tag: &str) -> crate::frame::Objective {
    crate::frame::Objective {
        id: text::attribute(tag, "id").unwrap_or_default(),
        kind: text::attribute(tag, "type").unwrap_or_default(),
        state: text::attribute(tag, "state"),
        name: text::attribute(tag, "name"),
        description: text::attribute(tag, "description"),
        location: text::attribute(tag, "location"),
        cadence: text::attribute(tag, "cadence"),
        expires: text::attribute(tag, "expires"),
        rewards: Vec::new(),
        actions: Vec::new(),
        children: Vec::new(),
        other: super::inner::unread(
            tag,
            &[
                "id",
                "type",
                "state",
                "name",
                "description",
                "location",
                "cadence",
                "expires",
            ],
        ),
    }
}

/// Assemble a `<cmdlist>` and the `<cli>` dictionary rows in its body.
///
/// See [`crate::frame::CmdListUpdate`] for what the push is and why the
/// client's `cmdlist1.xml` is a cache of it rather than shipped data.
fn cmdlist(tag: &str) -> Frame {
    let entries = children(tag, "cli")
        .iter()
        .map(|row| crate::frame::CmdListEntry {
            coord: text::attribute(row, "coord").unwrap_or_default(),
            label: text::attribute(row, "menu").unwrap_or_default(),
            command: text::attribute(row, "command").unwrap_or_default(),
            category: text::attribute(row, "menu_cat").unwrap_or_default(),
            other: super::inner::unread(row, &["coord", "menu", "command", "menu_cat"]),
        })
        .collect();
    Frame::CmdListUpdate(crate::frame::CmdListUpdate { entries })
}
