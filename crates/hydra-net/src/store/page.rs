//! The store's pages, read: the sign-in token, who is signed in, the reward
//! message and the Simucoin balance.
//!
//! The pages are read by what the store marks them with (`id="login"`,
//! `class="RewardMessage"`, `class="balance"`), as the trainer's page is.
//! What the message says when the month's bonus is already taken is `Next
//! Subscription Bonus in 3d, 20h`: a countdown, read by [`next_in`]. A date
//! in the message is read too ([`next_available`]), should the store ever
//! write one; no time found is not an error, the caller looks again later.

use crate::eastern::{self, Date};

/// What a store page said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// The text of the sign-in box: the account's name when signed in.
    pub login: String,
    /// The reward message: what is claimable, claimed or waited for.
    pub message: String,
    /// The Simucoin balance, as the page writes it.
    pub balance: String,
}

/// The page, read.
#[must_use]
pub fn read(html: &str) -> Page {
    Page {
        login: text_of(html, "id", "login").unwrap_or_default(),
        message: text_of(html, "class", "RewardMessage").unwrap_or_default(),
        balance: inside(html, "class", "balance", "span").unwrap_or_default(),
    }
}

/// The request-verification token a form on the page carries.
#[must_use]
pub fn token(html: &str) -> Option<String> {
    let at = html.find("__RequestVerificationToken")?;
    let start = html[..at].rfind('<')?;
    let end = at + html[at..].find('>')?;
    attribute(&html[start..=end], "value").filter(|value| !value.is_empty())
}

/// Whether the page shows `account` signed in.
#[must_use]
pub fn signed_in(page: &Page, account: &str) -> bool {
    page.login
        .to_ascii_lowercase()
        .contains(&account.to_ascii_lowercase())
}

/// Whether the login box asks to sign in: the password was not taken.
#[must_use]
pub fn asks_to_sign_in(page: &Page) -> bool {
    page.login.to_ascii_lowercase().trim().contains("sign in")
}

/// Whether the message says the month's bonus is not yet to claim.
#[must_use]
pub fn is_waiting(message: &str) -> bool {
    message
        .trim()
        .to_ascii_lowercase()
        .starts_with("next subscription bonus")
}

/// Whether the message says a bonus was claimed.
#[must_use]
pub fn is_claimed(message: &str) -> bool {
    message.trim().to_ascii_lowercase().starts_with("claimed")
}

/// How long the message says it is until the next bonus, as `(seconds,
/// margin)`: `Next Subscription Bonus in 3d, 20h` is 3 days and 20 hours.
///
/// The store counts down in days, hours and minutes and drops what is left
/// over, so the bonus may be up to one unit of the smallest shown later than
/// the count says. `margin` is that unit, at most an hour: wait the seconds
/// and the margin, and the bonus is there.
#[must_use]
pub fn next_in(message: &str) -> Option<(i64, i64)> {
    let lowered = message.to_ascii_lowercase();
    let counted = lowered.split_once(" in ")?.1;
    let bytes = counted.as_bytes();
    let (mut seconds, mut margin, mut at) = (0_i64, 0_i64, 0);
    let mut found = false;
    while at < bytes.len() {
        if !bytes[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        let start = at;
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            at += 1;
        }
        let amount: i64 = counted[start..at].parse().ok()?;
        let mut unit_at = at;
        if bytes.get(unit_at) == Some(&b' ') {
            unit_at += 1;
        }
        let unit = bytes.get(unit_at).copied();
        let after = bytes.get(unit_at + 1).copied();
        if after.is_some_and(|c| c.is_ascii_alphabetic()) {
            continue;
        }
        let (each, step) = match unit {
            Some(b'd') => (86_400, 3_600),
            Some(b'h') => (3_600, 3_600),
            Some(b'm') => (60, 60),
            Some(b's') => (1, 1),
            _ => continue,
        };
        seconds += amount * each;
        margin = step;
        found = true;
        at = unit_at + 1;
    }
    found.then_some((seconds, margin))
}

/// Whether the page offers the bonus to claim: the claim form is on it.
#[must_use]
pub fn offers_claim(html: &str) -> bool {
    html.contains("/Store/ClaimReward")
}

/// The date a message names, `today` being the Eastern date it is read on.
///
/// Read as `Nov 10, 2026`, `November 10th 2026`, `11/10/2026` (month first)
/// and `2026-11-10`. A month and day with no year are the next such day on or
/// after `today`.
#[must_use]
pub fn next_available(message: &str, today: Date) -> Option<Date> {
    let lowered = message.to_ascii_lowercase();
    let words: Vec<&str> = lowered
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '/' || c == '-'))
        .filter(|w| !w.is_empty())
        .collect();
    for (at, word) in words.iter().enumerate() {
        if let Some(date) = numeric(word).filter(valid) {
            return Some(date);
        }
        let Some(month) = month_of(word) else {
            continue;
        };
        let Some(day) = words.get(at + 1).and_then(|w| ordinal(w)) else {
            continue;
        };
        let year = words
            .get(at + 2)
            .filter(|w| w.len() == 4)
            .and_then(|w| w.parse::<i64>().ok());
        let this = (today.0, month, day);
        let date = if let Some(year) = year {
            (year, month, day)
        } else if this >= today {
            this
        } else {
            (today.0 + 1, month, day)
        };
        if valid(&date) {
            return Some(date);
        }
    }
    None
}

/// `11/10/2026` or `2026-11-10`.
fn numeric(word: &str) -> Option<Date> {
    if let Some((m, rest)) = word.split_once('/') {
        let (d, y) = rest.split_once('/')?;
        return Some((y.parse().ok()?, m.parse().ok()?, d.parse().ok()?));
    }
    let mut parts = word.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || y.len() != 4 {
        return None;
    }
    Some((y.parse().ok()?, m.parse().ok()?, d.parse().ok()?))
}

fn valid(date: &Date) -> bool {
    date.0 >= 2000 && eastern::civil_from_days(eastern::days_from_civil(*date)) == *date
}

fn month_of(word: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let at = MONTHS.iter().position(|month| {
        word == *month || (word.len() >= 3 && month.starts_with(word) && word.len() <= 4)
    })?;
    i64::try_from(at + 1).ok()
}

/// `10`, `10th`, `1st`.
fn ordinal(word: &str) -> Option<i64> {
    let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let suffix = &word[digits.len()..];
    if !matches!(suffix, "" | "st" | "nd" | "rd" | "th") {
        return None;
    }
    digits.parse().ok().filter(|d| (1..=31).contains(d))
}

/// The value of attribute `name` in the tag `tag`, in either quote.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(found) = tag[from..].find(name) {
        let at = from + found;
        from = at + name.len();
        let before = tag[..at].chars().next_back();
        if !before.is_some_and(|c| c.is_whitespace() || c == '"' || c == '\'') {
            continue;
        }
        let rest = tag[from..].trim_start().strip_prefix('=')?.trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let rest = &rest[1..];
        return rest.split_once(quote).map(|(value, _)| decoded(value));
    }
    None
}

/// The text inside the first element whose `attr` holds `value` as a word.
fn text_of(html: &str, attr: &str, value: &str) -> Option<String> {
    let (tag_end, name) = open_tag(html, attr, value)?;
    let close = format!("</{name}");
    let body = &html[tag_end..];
    let end = body.to_ascii_lowercase().find(&close).unwrap_or(body.len());
    Some(plain(&body[..end]))
}

/// The text of the first `inner` element inside the first element whose
/// `attr` holds `value`.
fn inside(html: &str, attr: &str, value: &str, inner: &str) -> Option<String> {
    let (tag_end, _) = open_tag(html, attr, value)?;
    let body = &html[tag_end..];
    let lowered = body.to_ascii_lowercase();
    let open = lowered.find(&format!("<{inner}"))?;
    let start = open + body[open..].find('>')? + 1;
    let end = lowered[start..]
        .find(&format!("</{inner}"))
        .map_or(body.len(), |at| start + at);
    Some(plain(&body[start..end]))
}

/// Where the first element with `attr` holding `value` as a word opens: the
/// index just past its tag, and its name.
fn open_tag<'a>(html: &'a str, attr: &str, value: &str) -> Option<(usize, &'a str)> {
    let mut from = 0;
    while let Some(found) = html[from..].find('<') {
        let start = from + found;
        let end = start + html[start..].find('>')?;
        from = end;
        let tag = &html[start..=end];
        if tag.starts_with("</") || tag.starts_with("<!") {
            continue;
        }
        let holds = attribute(tag, attr)
            .is_some_and(|held| held.split_whitespace().any(|word| word == value));
        if holds {
            let name = tag[1..]
                .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()?;
            return Some((end + 1, name));
        }
    }
    None
}

/// Markup taken out, entities decoded, whitespace collapsed.
fn plain(markup: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in markup.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    decoded(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decoded(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGN_IN: &str =
        r#"<form><input name="__RequestVerificationToken" type="hidden" value="abc123" /></form>"#;

    const PAGE: &str = r#"<html><div id="login">Welcome, Nisugi</div>
<div class="RewardMessage"> Next subscription bonus available   Nov 10, 2026 </div>
<div class="balance">SimuCoins: <span> 1,250 </span></div></html>"#;

    #[test]
    fn the_token_is_found_whichever_way_the_input_is_written() {
        assert_eq!(token(SIGN_IN).as_deref(), Some("abc123"));
        let reversed = "<input type='hidden' value='x&amp;y' name='__RequestVerificationToken'>";
        assert_eq!(token(reversed).as_deref(), Some("x&y"));
        assert_eq!(token("<p>nothing</p>"), None);
    }

    #[test]
    fn the_page_is_read() {
        let page = read(PAGE);
        assert_eq!(page.login, "Welcome, Nisugi");
        assert_eq!(
            page.message,
            "Next subscription bonus available Nov 10, 2026"
        );
        assert_eq!(page.balance, "1,250");
        assert!(signed_in(&page, "nisugi"));
        assert!(!signed_in(&page, "someone"));
        assert!(is_waiting(&page.message));
        assert!(!asks_to_sign_in(&page));
        assert!(asks_to_sign_in(&read(r#"<a id="login">Sign In</a>"#)));
    }

    /// The signed-in page as the store sent it, cut down to what is read.
    const REAL: &str = r#"<div id="login">
            <div class="login_wrapper">
                    <div class="login sans_serif">
WHYARETHERENOUSERNAMES3                             |
<a href="/Account/SignOut">SIGN OUT</a>                    </div>
                    <div class="logo"><a href="https://www.play.net"><img src="x.png"></a></div>
            </div>
        </div>
                                <div class="balance centered"><h1><span class="blue" id="side_balance">778</span><img src="https://www.play.net/images/layout/store/icons/sc_icon_28_w.png"></h1></div>
    <h1 class="RewardMessage centered sans_serif">Next Subscription Bonus in 3d, 20h</h1>

    <h1 class="balance centered sans_serif">You Have <span class="blue">778</span><img src="https://www.play.net/images/layout/store/icons/sc_icon_28_w.png">!</h1>"#;

    #[test]
    fn the_real_page_is_read() {
        let page = read(REAL);
        assert_eq!(page.message, "Next Subscription Bonus in 3d, 20h");
        assert_eq!(page.balance, "778");
        assert!(signed_in(&page, "whyaretherenousernames3"));
        assert!(!asks_to_sign_in(&page));
        assert!(is_waiting(&page.message));
        assert!(!offers_claim(REAL));
    }

    #[test]
    fn a_countdown_is_read_in_its_units() {
        let day = 86_400;
        for (message, seconds, margin) in [
            (
                "Next Subscription Bonus in 3d, 20h",
                3 * day + 20 * 3600,
                3600,
            ),
            ("Next Subscription Bonus in 20h", 20 * 3600, 3600),
            ("Next Subscription Bonus in 1d", day, 3600),
            ("Next Subscription Bonus in 1h, 5m", 3600 + 300, 60),
            ("Next Subscription Bonus in 45m", 2700, 60),
            ("Next Subscription Bonus in 0h", 0, 3600),
        ] {
            assert_eq!(next_in(message), Some((seconds, margin)), "{message}");
        }
        for message in [
            "Next Subscription Bonus soon",
            "Next Subscription Bonus on 10 March",
            "",
        ] {
            assert_eq!(next_in(message), None, "{message}");
        }
    }

    #[test]
    fn the_claim_form_is_what_offers_the_bonus() {
        assert!(offers_claim(
            r#"<form action="/Store/ClaimReward" method="post"><input name="game"></form>"#
        ));
    }

    #[test]
    fn a_claim_is_told_by_its_first_word() {
        assert!(is_claimed("Claimed 1000 SimuCoins"));
        assert!(!is_claimed("Next subscription bonus"));
    }

    #[test]
    fn a_date_is_read_in_the_forms_it_is_written() {
        let today = (2026, 10, 20);
        for (message, date) in [
            ("Next subscription bonus: Nov 10, 2026", (2026, 11, 10)),
            (
                "Next subscription bonus on November 1st 2026.",
                (2026, 11, 1),
            ),
            (
                "Next subscription bonus available 11/10/2026",
                (2026, 11, 10),
            ),
            ("Next subscription bonus 2026-11-10", (2026, 11, 10)),
            // No year: the next such day.
            ("Next subscription bonus Nov 10", (2026, 11, 10)),
            ("Next subscription bonus Jan 5", (2027, 1, 5)),
            ("Next subscription bonus Oct 20", (2026, 10, 20)),
        ] {
            assert_eq!(next_available(message, today), Some(date), "{message}");
        }
        for message in [
            "Next subscription bonus soon",
            "Next subscription bonus Feb 30, 2026",
            "",
        ] {
            assert_eq!(next_available(message, today), None, "{message}");
        }
    }
}
