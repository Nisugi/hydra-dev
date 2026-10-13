//! Emitting text: flushing the buffer into frames, and parsing a component
//! body into runs.
//!
//! [`Parser::parse_runs_reporting`] is what makes a component body reach the
//! layer above as structured text and links, never as a markup string.

use super::Parser;
use crate::frame::{Frame, Style, TextFrame};
use crate::runs::{Run, Runs};
use crate::text;

impl Parser {
    /// Mark the **last** text run of a finished line, in each stream it wrote
    /// to, as ending it.
    ///
    /// Called once per `parse_line`: a line's runs carry `false` until the
    /// last of each stream's is promoted. A line that writes to the main window
    /// and then to a stream (`<pushStream>` part-way) ends in both, or its
    /// main text would join the next main line. A line whose frames are all
    /// non-text -- a bare `<prompt>`, an indicator -- promotes nothing, which
    /// is correct: it contributed no display text, so there is no run for a
    /// printer to terminate.
    pub(super) fn mark_line_end(frames: &mut [Frame]) {
        let mut ended: Vec<String> = Vec::new();
        for frame in frames.iter_mut().rev() {
            if let Frame::Text(text) = frame
                && !ended.contains(&text.stream)
            {
                text.ends_line = true;
                ended.push(text.stream.clone());
            }
        }
    }

    /// Emit the buffered text, if any, as a [`Frame::Text`].
    pub(super) fn flush(&mut self, buffer: &mut String, frames: &mut Vec<Frame>) {
        if buffer.is_empty() {
            return;
        }
        // **Whitespace inside a panel's markup is the panel's.** Between a
        // `<dialogData>`'s or an `<openDialog>`'s widget tags it is never
        // text: the Blood Points panel's every update ends `/> </dialogData>`
        // (1,013 times in three days' recordings), and that space, read as
        // text, made a line of the story holding one space.
        if (self.dialog.is_some() || self.panel) && buffer.trim().is_empty() {
            buffer.clear();
            return;
        }
        let content = std::mem::take(buffer);
        frames.push(self.text_frame(&content));
    }

    /// Wrap display text in the markup state currently open.
    pub(super) fn text_frame(&mut self, content: &str) -> Frame {
        let content = text::strip_control_chars(&text::decode_entities(content));
        // Text accumulates on EVERY open link, not only the outermost.
        //
        // The innermost `<a exist=>` surfaces too, and an empty `text` would
        // make it useless for exactly the case it exists for: `ready list`'s
        // item would resolve to an id with no name, so a caller could not
        // tell two katars apart.
        //
        // The outermost still gets the whole run, so nothing that reads
        // `link` changes.
        self.name_links(&content);
        Frame::Text(TextFrame {
            content,
            stream: self.current_stream(),
            style: self.style(),
            link: self.links.first().cloned(),
            inner_link: self.nested_object(),
            // Set by `mark_line_end` once the line is fully parsed: a run
            // cannot know here whether another follows it.
            ends_line: false,
        })
    }

    /// The markup open right now.
    fn style(&self) -> Style {
        Style {
            bold_depth: self.bold_depth,
            preset: self.presets.last().cloned(),
            mono: self.mono,
        }
    }

    /// The stream text currently belongs to; `""` is the main window.
    pub(super) fn current_stream(&self) -> String {
        self.streams
            .last()
            .map(|s| s.id.clone())
            .unwrap_or_default()
    }

    /// Parse a component body into [`Runs`], surfacing tags it carried that
    /// this parser does not model.
    ///
    /// The layer above receives text and links, not a markup string.
    ///
    /// Markup state is saved and restored around the body, so an unbalanced
    /// `<pushBold>` inside a component -- which the corpus does contain -- does
    /// not leak bold onto the lines that follow it. Recomputing from a saved
    /// snapshot removes that whole class of leak.
    ///
    /// # Why the body's unknown tags are collected
    ///
    /// `markup_state`'s `_ => {}` arm swallows anything that is not one of the
    /// nine markup names, and inside a component body there is no frame vector
    /// for a `Structural` or an `UnknownTag` to go into. Nor are the body's raw
    /// bytes recoverable from the `Component` frame that encloses it:
    /// `Component { id, body: Runs }` carries parsed runs and no raw bytes. So
    /// without this, `<component id='room objs'>... a <newThing
    /// id='1'/>rock.</component>` would yield runs and **no `UnknownTag` at
    /// all**, on the room path, which is where the wire puts creatures and
    /// loot.
    ///
    /// The names are collected here and emitted by the caller, after the frame
    /// the body belongs to -- so a consumer sees the component first and then
    /// what it could not understand, in wire order.
    pub(super) fn parse_runs_reporting(
        &mut self,
        body: &str,
        unmodelled: &mut Vec<String>,
    ) -> Runs {
        // **All four pieces of markup state, and all four the same way:
        // cleared on entry, restored on exit.**
        //
        // Unsaved, `mono` would leave `<component id='x'><output
        // class="mono"/>a</component>after`'s "after" -- and the rest of the
        // session -- in the mono font. Treated differently on entry, an
        // unbalanced `<pushBold/>` before a component would make its body bold
        // where an unbalanced `<preset>` did not. A body is its own context in
        // both directions: nothing leaks out of it, and nothing leaked from
        // outside leaks in.
        let saved_bold = std::mem::take(&mut self.bold_depth);
        let saved_mono = std::mem::take(&mut self.mono);
        let saved_presets = std::mem::take(&mut self.presets);
        let saved_links = std::mem::take(&mut self.links);
        let saved_over = std::mem::take(&mut self.links_over);

        let mut runs = Vec::new();
        let mut buffer = String::new();
        let mut rest = body;
        while !rest.is_empty() {
            let Some(start) = text::find_tag_start(rest) else {
                buffer.push_str(rest);
                break;
            };
            buffer.push_str(&rest[..start]);
            let tail = &rest[start..];
            let Some(close) = tail.find('>') else {
                buffer.push_str(tail);
                break;
            };
            let tag = &tail[..=close];
            rest = &tail[close + 1..];
            self.push_run(&mut buffer, &mut runs);
            // `markup_state`, not `markup_tag`: a component body becomes
            // `Runs`, where the markup's effect is already carried by each
            // run's own `style` and `link`.
            //
            // A tag that is NOT markup is collected rather than swallowed --
            // see this function's header for why.
            let name = super::text::tag_name(tag);
            if !super::markup::is_markup(name) && !name.is_empty() {
                // The WHOLE tag, not just the name: the raw form must reach
                // the user, and a name alone cannot be shown.
                unmodelled.push(tag.to_owned());
            }
            self.markup_state(tag);
        }
        self.push_run(&mut buffer, &mut runs);

        self.bold_depth = saved_bold;
        self.mono = saved_mono;
        self.presets = saved_presets;
        self.links = saved_links;
        self.links_over = saved_over;
        Runs { runs }
    }

    /// Emit one run of a component body, if there is text pending.
    pub(super) fn push_run(&mut self, buffer: &mut String, runs: &mut Vec<Run>) {
        if buffer.is_empty() {
            return;
        }
        let content = text::strip_control_chars(&text::decode_entities(buffer));
        buffer.clear();
        self.name_links(&content);
        runs.push(Run {
            text: content,
            style: self.style(),
            link: self.links.first().cloned(),
            inner_link: self.nested_object(),
        });
    }

    /// `content` added to the text of every open link, up to
    /// [`MAX_LINK_TEXT`] each.
    ///
    /// **The bound is on work, not on what is kept.** Every run inside a
    /// link carries a copy of the outermost link, text so far included, so
    /// unbounded, a link left open across a long line would cost the square
    /// of its runs: a 256 KiB line of `x<pushBold/>` after one `<a>` would
    /// make some 2 GiB of copies, under the line cap that is meant to bound
    /// it. The run's own `content` is whole either way; a link's `text` is
    /// the name of what it links. Of the 1,187 links in the committed
    /// fixtures, the longest is 49 bytes.
    fn name_links(&mut self, content: &str) {
        for link in &mut self.links {
            let room = MAX_LINK_TEXT.saturating_sub(link.text.len());
            let mut fits = content.len().min(room);
            while !content.is_char_boundary(fits) {
                fits -= 1;
            }
            link.text.push_str(&content[..fits]);
        }
    }

    /// The innermost open `<a exist=>`, when the outermost link is not it.
    ///
    /// `<d cmd=...>a <a exist=...>katar</a></d>` -- the click is the `<d>`
    /// and the object is the `<a>`. Returning `None` when the outermost link
    /// IS the `exist` keeps the common case from carrying a duplicate.
    fn nested_object(&self) -> Option<crate::frame::Link> {
        if matches!(
            self.links.first().map(|l| &l.kind),
            Some(crate::frame::LinkKind::Exist { .. })
        ) {
            return None;
        }
        self.links
            .iter()
            .rev()
            .find(|l| matches!(l.kind, crate::frame::LinkKind::Exist { .. }))
            .cloned()
    }
}

/// The most of a link's text that is kept, in bytes: twenty times the
/// longest the fixtures hold (`name_links`).
pub(super) const MAX_LINK_TEXT: usize = 1024;

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The text runs among `frames`.
    fn texts(frames: &[Frame]) -> Vec<&crate::frame::TextFrame> {
        frames
            .iter()
            .filter_map(|frame| match frame {
                Frame::Text(text) => Some(text),
                _ => None,
            })
            .collect()
    }

    /// A link left open over a long line: every run's copy of it is
    /// bounded, where each was as long as the line so far.
    #[test]
    fn a_link_left_open_costs_no_more_than_its_cap_a_run() {
        let line = format!(
            "<a exist=\"1\" noun=\"rock\">{}",
            "r\u{e9}<pushBold/>".repeat(4000)
        );
        let frames = crate::Parser::new().parse_line(&line);
        let texts = texts(&frames);
        assert_eq!(texts.len(), 4000, "every run is still there, whole");
        let longest = texts
            .iter()
            .filter_map(|text| text.link.as_ref())
            .map(|link| link.text.len())
            .max();
        assert!(
            longest.is_some_and(|longest| longest <= MAX_LINK_TEXT && longest > MAX_LINK_TEXT - 4),
            "kept to the cap, at a character's edge: {longest:?}"
        );
    }

    /// Links opened and never closed: no deeper than the cap, and the
    /// closes that follow take the stack back to empty.
    #[test]
    fn links_opened_without_end_stop_at_the_depth_cap() {
        let mut parser = crate::Parser::new();
        let opened = "<d cmd=\"look\">".repeat(40);
        let frames = parser.parse_line(&format!("{opened}x{}y", "</d>".repeat(40)));
        let texts = texts(&frames);
        assert_eq!(texts.len(), 2);
        assert!(texts[0].link.is_some(), "x is in a link");
        assert!(
            texts[1].link.is_none(),
            "y is after them all: each close met its own open"
        );
    }

    /// A component body: text interleaved with markup and non-markup tags.
    ///
    /// `tests/parser_never_panics.rs` reaches `parse_runs_reporting` only
    /// through two literal `<component>` fragments in `HOSTILE_FRAGMENTS`,
    /// neither of which closes. These properties exercise the nesting, the
    /// bold-depth save/restore and the `unmodelled` collection.
    fn body() -> impl Strategy<Value = String> {
        let part = prop::sample::select(vec![
            "plain text",
            " ",
            "&amp;",
            "&gt;&lt;",
            "<pushBold/>",
            "<popBold/>",
            "<a exist=\"123\" noun=\"rock\">a rock</a>",
            "<d cmd=\"store weapon\">a <a exist=\"9\" noun=\"katar\">katar</a></d>",
            "<preset id=\"speech\">",
            "</preset>",
            "<output class=\"mono\"/>",
            "<output class=\"\"/>",
            // NOT markup -- these must be collected, never swallowed.
            "<newThing id=\"1\"/>",
            "<futureTag attr=\"v\">",
            "<unknownFutureTag/>",
        ]);
        prop::collection::vec(part, 0..12).prop_map(|parts| parts.concat())
    }

    /// The body's text with every tag removed, then decoded and stripped --
    /// the same two transforms `push_run` applies, in the same order.
    fn expected_text(body: &str) -> String {
        let mut out = String::new();
        let mut rest = body;
        while let Some(start) = text::find_tag_start(rest) {
            out.push_str(&rest[..start]);
            let tail = &rest[start..];
            let Some(close) = tail.find('>') else {
                // An unterminated tag becomes text, which is what the
                // function does with it too.
                out.push_str(tail);
                rest = "";
                break;
            };
            rest = &tail[close + 1..];
        }
        out.push_str(rest);
        text::strip_control_chars(&text::decode_entities(&out))
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1024))]

        /// **The body's text is conserved exactly.**
        ///
        /// This is the property that earns the file. Concatenating every run's
        /// text must reproduce the body's non-markup text, decoded and
        /// control-stripped -- nothing dropped, duplicated or invented.
        ///
        /// It is a standing check on the invariant this crate exists to
        /// uphold. **A property does not depend on having thought of the
        /// case.**
        #[test]
        fn the_bodys_text_is_conserved(body in body()) {
            let mut parser = Parser::new();
            let mut unmodelled = Vec::new();
            let runs = parser.parse_runs_reporting(&body, &mut unmodelled);
            let joined: String = runs.runs.iter().map(|r| r.text.as_str()).collect();
            prop_assert_eq!(
                joined,
                expected_text(&body),
                "text was not conserved from {:?}",
                body
            );
        }

        /// **Every non-markup tag is reported, never swallowed.**
        ///
        /// The other half of conservation: `Component { body: Runs }` carries
        /// no raw bytes, so a tag dropped here reaches nobody at all. The
        /// whole tag is kept rather than its name -- a name alone cannot be
        /// shown to a user.
        ///
        /// Asserting only that REPORTED tags are well-formed would pass a
        /// parser that swallowed every unmodelled tag: over an empty vector
        /// the claim is vacuously true. So the count is pinned to the input:
        /// every non-markup tag in the body must appear, and only those.
        #[test]
        fn unmodelled_tags_are_reported_whole(body in body()) {
            let mut parser = Parser::new();
            let mut unmodelled = Vec::new();
            let _ = parser.parse_runs_reporting(&body, &mut unmodelled);

            // Counted from the input, independently of the parser.
            let expected = ["<newThing id=\"1\"/>", "<futureTag attr=\"v\">", "<unknownFutureTag/>"]
                .iter()
                .map(|t| body.matches(t).count())
                .sum::<usize>();
            prop_assert_eq!(
                unmodelled.len(),
                expected,
                "expected {} unmodelled tags from {:?}, got {:?}",
                expected,
                body,
                unmodelled
            );

            for tag in &unmodelled {
                prop_assert!(
                    body.contains(tag.as_str()),
                    "reported {tag:?}, which is not in {body:?}"
                );
                prop_assert!(
                    tag.starts_with('<') && tag.ends_with('>'),
                    "reported a fragment rather than a whole tag: {tag:?}"
                );
            }
        }

        /// A body **never leaks a whole tag into a run's text**.
        ///
        /// Not "no run text contains `<`": `&gt;&lt;` decodes to `><`, and
        /// **that `<` is text the game sent**, not markup. Entities are
        /// decoded AFTER tags are removed, so a decoded `<` is a literal the
        /// user must see.
        ///
        /// The real claim is that no tag from the input survives whole into
        /// a run -- no markup crosses into text, without forbidding a
        /// character the wire legitimately carries.
        #[test]
        fn no_run_carries_a_whole_tag(body in body()) {
            let mut parser = Parser::new();
            let mut unmodelled = Vec::new();
            let runs = parser.parse_runs_reporting(&body, &mut unmodelled);
            for run in &runs.runs {
                for tag in ["<pushBold/>", "<popBold/>", "<unknownFutureTag/>"] {
                    prop_assert!(
                        !run.text.contains(tag),
                        "the tag {tag} survived into run text: {:?}",
                        run.text
                    );
                }
            }
        }

        /// **Parser state is restored**, whatever the body did to it.
        ///
        /// The function saves and restores bold depth, presets and links
        /// because a component body is a nested context: an unbalanced
        /// `<pushBold/>` inside one must not bleed into the line after it.
        /// Without this, one malformed component emboldens the rest of the
        /// session.
        #[test]
        fn a_body_never_leaks_style_into_the_parser(body in body()) {
            let mut parser = Parser::new();
            let before = parser.bold_depth;
            let mut unmodelled = Vec::new();
            let _ = parser.parse_runs_reporting(&body, &mut unmodelled);
            prop_assert_eq!(parser.bold_depth, before, "bold depth leaked");
            prop_assert!(!parser.mono, "mono leaked out of {:?}", body);
        }

        /// Arbitrary text never panics and conserves just the same.
        ///
        /// `body()` emits plausible parts; this covers what it cannot express.
        #[test]
        fn arbitrary_bodies_are_conserved(body in ".*") {
            let mut parser = Parser::new();
            let mut unmodelled = Vec::new();
            let runs = parser.parse_runs_reporting(&body, &mut unmodelled);
            let joined: String = runs.runs.iter().map(|r| r.text.as_str()).collect();
            prop_assert_eq!(joined, expected_text(&body));
        }
    }

    #[test]
    fn a_body_neither_inherits_nor_leaks_markup_state() {
        // Mono must not leak OUT, and bold must not leak IN, any more than
        // presets and links do.
        let mut parser = Parser::new();
        let mut unmodelled = Vec::new();
        let _ = parser.parse_runs_reporting("<output class=\"mono\"/>a", &mut unmodelled);
        assert!(!parser.mono, "mono leaked out of the body");

        parser.bold_depth = 1;
        parser.mono = true;
        let runs = parser.parse_runs_reporting("plain", &mut unmodelled);
        let styles: Vec<_> = runs
            .runs
            .iter()
            .map(|r| (r.style.bold_depth, r.style.mono))
            .collect();
        assert_eq!(styles, [(0, false)], "outer markup leaked into the body");
        assert_eq!(
            (parser.bold_depth, parser.mono),
            (1, true),
            "and is restored after"
        );
    }

    #[test]
    fn the_nested_link_keeps_its_text() {
        // Pinned as a case rather than left to the property alone: the
        // property would catch it, but a named test says what is at stake.
        // The shape is common in live traffic and absent from the committed
        // fixtures, so the golden corpus would not catch it.
        let mut parser = Parser::new();
        let mut unmodelled = Vec::new();
        let runs = parser.parse_runs_reporting(
            "<d cmd=\"store weapon\">a <a exist=\"9\" noun=\"katar\">katar</a></d>",
            &mut unmodelled,
        );
        let inner: Vec<_> = runs
            .runs
            .iter()
            .filter_map(|r| r.inner_link.as_ref())
            .collect();
        assert!(!inner.is_empty(), "the nested exist link reached no run");
        assert!(
            inner.iter().any(|l| l.text.contains("katar")),
            "the inner link's text was empty: {inner:#?}"
        );
    }
}
