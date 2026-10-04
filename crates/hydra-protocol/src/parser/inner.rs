//! A tag's inner text, the two ways a caller can want it.
//!
//! These free functions are apart from dispatch because they are not
//! dispatch: none takes a `Parser`, none emits a frame, and all are about
//! the bytes between two tags.

use crate::text;

/// Raw bytes between an open tag and its matching close, within one string.
///
/// **Still markup.** Callers that hand the result to the layer above want
/// [`inner_display_text`] instead; this one exists for the two callers that
/// parse the body themselves -- `prompt`, which decodes entities, and
/// `parse_runs`, which turns markup into [`crate::runs::Runs`].
pub(super) fn inner_text(tag: &str) -> String {
    let Some(open_end) = tag.find('>') else {
        return String::new();
    };
    let body = &tag[open_end + 1..];
    match body.rfind("</") {
        Some(close) => body[..close].to_owned(),
        None => body.to_owned(),
    }
}

/// The OPEN tag of a paired string: `<x a='1'>body</x>` -> `<x a='1'>`.
///
/// An envelope's own attributes must be read from here, never from the whole
/// paired string. [`text::attribute`] scans every byte it is given, so asking
/// the whole `<inventoryManager id=..><continuation root='777'/>...` for
/// `root` would find the CHILD's and report it as the envelope's -- a
/// fabricated value on an envelope that sent none.
pub(super) fn open_tag(tag: &str) -> &str {
    tag.find('>').map_or(tag, |end| &tag[..=end])
}

/// Every child element called `name` in a paired tag's body, each cut out as
/// a standalone tag that [`text::attribute`] can read.
///
/// The one implementation `menu`, `objectives`, `cmdlist` and
/// `inventoryManager` share. The NAME must match exactly -- a prefix test
/// would read `<continuationX>` as a `<continuation>` -- and a child is cut at
/// its own `>`, so prose after it is not folded into its attribute string.
pub(super) fn children(tag: &str, name: &str) -> Vec<String> {
    inner_text(tag)
        .split('<')
        .filter(|part| text::tag_name(part) == name)
        .map(|part| {
            let own = part.find('>').map_or(part, |end| &part[..end]);
            format!("<{}>", own.trim_end_matches('/').trim_end())
        })
        .collect()
}

/// Every attribute of a row's own tag not among those `read`, in wire order.
pub(super) fn unread(tag: &str, read: &[&str]) -> Vec<(String, String)> {
    text::attributes(super::inner::open_tag(tag))
        .into_iter()
        .filter(|(name, _)| !read.contains(&name.as_str()))
        .collect()
}

/// Every tag in a paired tag's body that is not one of the children `named`
/// (open or close), each as `(name, raw)`: what an assembled envelope has no
/// field for, to be reported rather than dropped. Tags inside a child called
/// `holder` are left out: they are that child's own ([`inside_each`]).
pub(super) fn other_children(
    tag: &str,
    named: &[&str],
    holder: Option<&str>,
) -> Vec<(String, String)> {
    let mut held = false;
    let mut others = Vec::new();
    for (name, raw, close) in body_tags(tag) {
        if Some(name.as_str()) == holder {
            held = !close && !closes_itself(&raw);
        } else if !held && !named.contains(&name.as_str()) {
            others.push((name, raw));
        }
    }
    others
}

/// For each child called `name` in a paired tag's body, in order, the tags
/// between its open and its close, raw: none for one that closes itself.
pub(super) fn inside_each(tag: &str, name: &str) -> Vec<Vec<String>> {
    let mut each: Vec<Vec<String>> = Vec::new();
    let mut open = false;
    for (own, raw, close) in body_tags(tag) {
        if own == name {
            if !close {
                each.push(Vec::new());
            }
            open = !close && !closes_itself(&raw);
        } else if open && let Some(inside) = each.last_mut() {
            inside.push(raw);
        }
    }
    each
}

/// Every tag in a paired tag's body, as `(name, raw, whether it closes)`.
fn body_tags(tag: &str) -> impl Iterator<Item = (String, String, bool)> {
    inner_text(tag)
        .split('<')
        .skip(1)
        .filter_map(|part| {
            let own = part.find('>').map_or(part, |end| &part[..end]);
            let raw = format!("<{own}>");
            let name = text::tag_name(&raw).to_owned();
            (!name.is_empty()).then(|| (name, raw, own.starts_with('/')))
        })
        .collect::<Vec<_>>()
        .into_iter()
}

/// Whether a raw open tag closes itself: `<x a='1'/>`.
fn closes_itself(raw: &str) -> bool {
    raw.trim_end_matches('>').trim_end().ends_with('/')
}

/// A tag's inner text as the layer above should receive it: nested markup
/// flattened away, entities decoded, control characters stripped.
///
/// Nothing above this crate sees an unparsed string, and five thin-tier
/// fields would break that by handing back [`inner_text`] verbatim --
/// `Spell.text`, `LeftHand.item`, `RightHand.item`, `WorldEvent.text` and
/// `ActiveEffect.text`. A `<worldEvent>` reading
/// `"A <b>great</b> storm &amp; flood!"` would reach the caller with the
/// markup and the entity intact.
///
/// Unlike `Runs` it discards the style spans rather than modelling them:
/// these are single-value fields and inventing a run vector for them would
/// be structure no caller asked for. The upgrade trigger, recorded rather
/// than pre-built: a consumer that needs the bold span inside a `<worldEvent>`
/// moves that field to `Runs`, exactly as `Component` already is.
///
/// A `<` with no `>` after it ends the scan, so an unterminated nested tag
/// truncates the text rather than leaking half a tag into it.
pub(super) fn inner_display_text(tag: &str) -> String {
    let raw = inner_text(tag);
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw.as_str();
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        let Some(gt) = rest[lt..].find('>') else {
            // An unterminated nested tag truncates the text rather than
            // leaking half a tag into it.
            rest = "";
            break;
        };
        rest = &rest[lt + gt + 1..];
    }
    out.push_str(rest);
    text::strip_control_chars(&text::decode_entities(&out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A tag with a body, which is the shape `tagish()` in
    /// `tests/parser_never_panics.rs` cannot produce.
    ///
    /// That generator emits one tag at a time -- `<x/>`, `<x>`, `</x` -- and
    /// never a body BETWEEN two tags, so it never reaches `inner_text`'s whole
    /// job, the `rfind("</")` arm. A property that never reaches the code
    /// under test passes for the same reason an empty test does.
    fn tag_with_body() -> impl Strategy<Value = String> {
        let name = prop::sample::select(vec!["a", "d", "component", "preset", "b"]);
        let body = prop::sample::select(vec![
            "",
            "plain",
            "with <b>nested</b> markup",
            "entity &amp; more",
            "unterminated <b",
            "</early>",
            ">bare gt",
            "a > b",
        ]);
        let close = prop::sample::select(vec![true, false]);
        (name, body, close).prop_map(|(n, b, closed)| {
            if closed {
                format!("<{n}>{b}</{n}>")
            } else {
                format!("<{n}>{b}")
            }
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1024))]

        /// The result is always a **substring of the input**.
        ///
        /// `inner_text` slices; it never synthesises. This is what makes it
        /// safe for `parse_runs` to re-scan the result as markup -- a function
        /// that invented bytes could invent a tag.
        #[test]
        fn inner_text_only_ever_returns_a_slice_of_its_input(tag in tag_with_body()) {
            let inner = inner_text(&tag);
            prop_assert!(
                inner.is_empty() || tag.contains(inner.as_str()),
                "inner_text({tag:?}) = {inner:?}, which is not a substring"
            );
        }

        /// The body starts strictly **after** the opening tag closes.
        ///
        /// Not "the opening tag appears nowhere in the result":
        /// `<b>with <b>nested</b> markup</b>` legitimately CONTAINS `<b>`,
        /// because the body is nested markup. `inner_text` returns markup by
        /// contract -- [`inner_display_text`] is the flattening one.
        ///
        /// So the real invariant is positional, not lexical: whatever is
        /// returned begins past the first `>`. That is what stops the opening
        /// tag being re-scanned as part of the body.
        #[test]
        fn inner_text_starts_after_the_opening_tag(tag in tag_with_body()) {
            let inner = inner_text(&tag);
            if let (Some(open_end), false) = (tag.find('>'), inner.is_empty())
                && let Some(at) = tag.find(inner.as_str())
            {
                prop_assert!(
                    at > open_end,
                    "body {inner:?} starts at {at}, inside the opening tag of {tag:?}"
                );
            }
        }

        /// Arbitrary input never panics and never grows.
        ///
        /// The length bound is the substring property's cheap corollary, and
        /// it holds for inputs `tag_with_body` cannot express.
        #[test]
        fn inner_text_never_grows_its_input(tag in ".*") {
            let inner = inner_text(&tag);
            prop_assert!(inner.len() <= tag.len());
        }

        /// `inner_display_text` yields **no markup at all**.
        ///
        /// Nothing above this crate sees an unparsed string. A property is
        /// the right shape for it because the claim is universal rather than
        /// about the five fields named in [`inner_display_text`]'s doc.
        #[test]
        fn inner_display_text_never_leaks_a_tag(tag in tag_with_body()) {
            let shown = inner_display_text(&tag);
            prop_assert!(
                !shown.contains('<'),
                "markup reached the display text: {shown:?} from {tag:?}"
            );
        }
    }
}
