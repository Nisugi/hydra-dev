//! Wrayth's settings file, read without an XML library: the few functions
//! the theme's preset import and the highlights' import share.
//!
//! A Wrayth settings file is one `<settings>` element. Real exports have no
//! CDATA, processing instructions or doctype; every element inside `<strings>`, `<names>`, `<ignores>`,
//! `<palette>` and `<presets>` closes itself; values are quoted, single or
//! double. Comments are taken out first: a player who comments an entry
//! out by hand means it gone.

use std::collections::BTreeMap;

/// One element's attributes, entities decoded.
pub(crate) type Attributes = BTreeMap<String, String>;

/// `xml` with its comments taken out; one never closed runs to the end.
pub(crate) fn uncommented(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find("<!--") {
        out.push_str(rest.get(..at).unwrap_or_default());
        let after = rest.get(at + "<!--".len()..).unwrap_or_default();
        rest = after
            .find("-->")
            .and_then(|end| after.get(end + "-->".len()..))
            .unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// The element `<name>` anywhere in `xml`: its own attributes, each element
/// inside it, and how many inside it could not be read. `None` when there
/// is none.
pub(crate) fn section(xml: &str, name: &str) -> Option<(Attributes, Vec<Attributes>, usize)> {
    let opener = format!("<{name}");
    let at = xml.match_indices(&opener).map(|(at, _)| at).find(|&at| {
        xml.get(at + opener.len()..)
            .and_then(|after| after.chars().next())
            .is_some_and(|c| c == '>' || c == '/' || c.is_whitespace())
    })?;
    let (own, closed, body_at) = element(xml, at)?;
    if closed {
        return Some((own, Vec::new(), 0));
    }
    let end = xml.get(body_at..)?.find(&format!("</{name}>"))? + body_at;
    let body = xml.get(body_at..end)?;
    let (mut inside, mut unread) = (Vec::new(), 0);
    let mut from = 0;
    while let Some(next) = body.get(from..).and_then(|rest| rest.find('<')) {
        let at = from + next;
        if let Some((attributes, _, after)) = element(body, at) {
            inside.push(attributes);
            from = after;
        } else {
            // One that never ends -- a quote left open -- is passed over, and
            // the next is read from its own start: the rest are not lost.
            unread += 1;
            from = at + 1;
        }
    }
    Some((own, inside, unread))
}

/// The element that opens at `at`: its attributes, whether it closes
/// itself, and where it ends. Quotes are honoured, so a `>` inside a value
/// does not end it.
fn element(xml: &str, at: usize) -> Option<(Attributes, bool, usize)> {
    let tag = xml.get(at + 1..)?;
    let after_name = tag
        .char_indices()
        .skip_while(|(_, c)| !c.is_whitespace() && *c != '>' && *c != '/');
    let mut attributes = Attributes::new();
    let (mut key, mut value, mut quote) = (String::new(), String::new(), None);
    let mut closed = false;
    for (offset, c) in after_name {
        match (quote, c) {
            (Some(q), c) if c == q => {
                attributes.insert(
                    std::mem::take(&mut key),
                    decoded(&std::mem::take(&mut value)),
                );
                quote = None;
            }
            (Some(_), c) => value.push(c),
            (None, '"' | '\'') => quote = Some(c),
            (None, '/') => closed = true,
            (None, '>') => return Some((attributes, closed, at + 1 + offset + 1)),
            (None, '=') => {}
            (None, c) if c.is_whitespace() => closed = false,
            (None, c) => {
                closed = false;
                key.push(c);
            }
        }
    }
    None
}

/// `text` with XML's entities made characters again; one not known is kept
/// as written.
fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(rest.get(..at).unwrap_or_default());
        let after = rest.get(at..).unwrap_or_default();
        let Some(end) = after.find(';') else {
            out.push_str(after);
            return out;
        };
        let name = after.get(1..end).unwrap_or_default();
        let character = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name
                .strip_prefix("#x")
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| name.strip_prefix('#').map(str::parse))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        match character {
            Some(character) => out.push(character),
            None => out.push_str(after.get(..=end).unwrap_or_default()),
        }
        rest = after.get(end + 1..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One element with a quote left open is not read; those after it are,
    /// and the one lost is counted.
    #[test]
    fn an_element_that_never_ends_does_not_lose_its_section() {
        let xml = "<strings>
<h text=\"one\"/>
<h text=\"two />
<h text=\"three\"/>
</strings>";
        let (_, inside, unread) = section(xml, "strings").expect("the section");
        let texts: Vec<_> = inside.iter().filter_map(|h| h.get("text")).collect();
        assert!(texts.contains(&&"one".to_owned()), "{texts:?}");
        assert!(texts.contains(&&"three".to_owned()), "{texts:?}");
        assert!(unread > 0, "the one lost is counted");
    }
}
