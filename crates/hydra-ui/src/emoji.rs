//! A `:shortcode:` in text drawn as its emoji: `:grin:` is 😁.
//!
//! Players type shortcodes in thoughts and speech, as they do elsewhere,
//! and the game carries them as the letters typed. Every known shortcode in
//! a line of game text is put as its emoji where the line is styled, so
//! each window shows the face and not the word. The shortcodes are the
//! common set (the `emojis` crate's), matched without regard to case.
//!
//! What is not a shortcode is left exactly as it came: a time, `12:30:45`;
//! a lone colon; `::`; a name no emoji has, `:kobold:`; one not closed. An
//! emoji put in is never looked through again.

/// Whether `byte` may be part of a shortcode's name: a letter, a digit,
/// `_`, `+` or `-`.
const fn names(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'+' || byte == b'-'
}

/// `text` with each known `:shortcode:` as its emoji; `None` when it holds
/// none, so the text is kept as it is.
#[must_use]
pub fn expanded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out: Option<String> = None;
    let mut copied = 0;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b':' {
            at += 1;
            continue;
        }
        let start = at + 1;
        let mut end = start;
        while end < bytes.len() && names(bytes[end]) {
            end += 1;
        }
        if end > start
            && bytes.get(end) == Some(&b':')
            && let Some(emoji) = emojis::get_by_shortcode(&text[start..end].to_ascii_lowercase())
        {
            let out = out.get_or_insert_with(|| String::with_capacity(text.len()));
            out.push_str(&text[copied..at]);
            out.push_str(emoji.as_str());
            copied = end + 1;
            at = end + 1;
            continue;
        }
        // Not one: the colon that ended the name may begin the next.
        at = end.max(at + 1);
    }
    let mut out = out?;
    out.push_str(&text[copied..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::expanded;

    /// Known shortcodes become their emoji, whatever their case; what is
    /// not one is left as it came.
    #[test]
    fn shortcodes_become_emoji_and_nothing_else_moves() {
        assert_eq!(
            expanded("heading to town :grin: :GRIN:").as_deref(),
            Some("heading to town 😁 😁")
        );
        assert_eq!(expanded("at 12:30:45 sharp"), None);
        assert_eq!(expanded("a :kobold: and :: and :grin"), None);
        assert_eq!(expanded(":kobold::grin:").as_deref(), Some(":kobold:😁"));
        assert_eq!(expanded("none here"), None);
    }
}
