//! A logged line's links: where in its text each sits and what a click on
//! it does, so the log window draws them as the story did.
//!
//! **On disk they follow the text**, after a unit separator (`\u{1f}`, a
//! character the game's text never holds), as a JSON list:
//!
//! ```text
//! [06:47:12.481][main] You see a steel broadsword.␟[{"from":6,"to":25,"object":{"exist":"123","noun":"broadsword"}}]
//! ```
//!
//! so the text before it reads, greps and exports as it always did, and a
//! line written before links were kept reads as a line with none.
//!
//! **A link that works once is not kept**: play.net's own links that carry
//! a one-time key (the skill manager's `loader.asp`, an `hmac=`), which
//! would be dead, or worse, in a log read later. Every other link is: an
//! object's (its id may be gone by the time it is read, and the game says
//! so), a command's, a web address.

use hydra_protocol::frame::{Link, LinkKind};
use serde::{Deserialize, Serialize};

/// What parts a line's text from its links.
pub const MARK: char = '\u{1f}';

/// One link in a logged line: its bytes in the text, and what it does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLink {
    /// Where it starts and ends in the line's text, in bytes.
    pub from: usize,
    /// The byte after its last, in the line's text.
    pub to: usize,
    /// What a click on it does.
    #[serde(flatten)]
    pub does: Does,
}

/// What a click on a logged link does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Does {
    /// A game object: its menu asked for, or the command `coord` names.
    Object {
        /// The game's id for the object.
        exist: String,
        /// The object's noun.
        noun: String,
        /// The link's `coord`, a key into the game's command dictionary,
        /// when the link carries one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        coord: Option<String>,
    },
    /// A command sent.
    Command {
        /// The command, as the game sends it.
        command: String,
    },
    /// A web address opened.
    Url {
        /// The address.
        href: String,
    },
}

impl Does {
    /// What `link` does, as the log keeps it: none for a link that does
    /// nothing, or one that works only once.
    #[must_use]
    pub fn of(link: &Link) -> Option<Self> {
        if let Some(command) = link.command() {
            return Some(Self::Command {
                command: command.to_owned(),
            });
        }
        match &link.kind {
            LinkKind::Exist { id, noun } => Some(Self::Object {
                exist: id.clone(),
                noun: noun.clone(),
                coord: link.coord.clone(),
            }),
            LinkKind::Url { href } if !once(href) => Some(Self::Url { href: href.clone() }),
            _ => None,
        }
    }
}

/// Whether `href` is a link that works once: play.net's carrying a key.
#[must_use]
pub fn once(href: &str) -> bool {
    let href = href.to_ascii_lowercase();
    href.contains("loader.asp") || href.contains("hmac=")
}

/// `text` as the log writes it, `links` after it when it has any.
#[must_use]
pub fn written(text: &str, links: &[LogLink]) -> String {
    if links.is_empty() {
        return text.to_owned();
    }
    let json = serde_json::to_string(links).unwrap_or_default();
    format!("{text}{MARK}{json}")
}

/// A logged line's text and its links, as [`written`] wrote them; one
/// whose links do not read is its text alone.
#[must_use]
pub fn read(line: &str) -> (&str, Vec<LogLink>) {
    let Some((text, json)) = line.split_once(MARK) else {
        return (line, Vec::new());
    };
    let links: Vec<LogLink> = serde_json::from_str(json).unwrap_or_default();
    let fits = |link: &LogLink| {
        link.from < link.to
            && link.to <= text.len()
            && text.is_char_boundary(link.from)
            && text.is_char_boundary(link.to)
    };
    (text, links.into_iter().filter(fits).collect())
}

/// `links` of a line laid end to end, one more of `does` over `from..to`
/// added: run on into the last when it does the same and meets it, as one
/// link the game split over two styles does.
pub fn add(links: &mut Vec<LogLink>, (from, to): (usize, usize), does: Does) {
    if from >= to {
        return;
    }
    if let Some(last) = links.last_mut()
        && last.to == from
        && last.does == does
    {
        last.to = to;
        return;
    }
    links.push(LogLink { from, to, does });
}

/// The links of `links` inside `from..to` of a line, made the links of that
/// piece of it: a line cut at its newlines.
#[must_use]
pub fn within(links: &[LogLink], (from, to): (usize, usize)) -> Vec<LogLink> {
    links
        .iter()
        .filter_map(|link| {
            let start = link.from.max(from);
            let end = link.to.min(to);
            (start < end).then(|| LogLink {
                from: start - from,
                to: end - from,
                does: link.does.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object() -> Does {
        Does::Object {
            exist: "123".to_owned(),
            noun: "broadsword".to_owned(),
            coord: None,
        }
    }

    #[test]
    fn a_line_and_its_links_are_written_and_read_back() {
        let text = "You see a steel broadsword.";
        let links = vec![LogLink {
            from: 10,
            to: 26,
            does: object(),
        }];
        let line = written(text, &links);
        assert!(line.starts_with(text));
        assert_eq!(read(&line), (text, links));
        // None: the text alone, as before links were kept.
        assert_eq!(written(text, &[]), text);
        assert_eq!(read(text), (text, Vec::new()));
        // Links that do not read, or fall outside the text, are dropped.
        assert_eq!(read(&format!("{text}{MARK}nonsense")), (text, Vec::new()));
        let past =
            format!("{text}{MARK}[{{\"from\":3,\"to\":99,\"command\":{{\"command\":\"x\"}}}}]");
        assert_eq!(read(&past), (text, Vec::new()));
    }

    #[test]
    fn a_link_that_works_once_is_not_kept() {
        let url = |href: &str| Link {
            kind: LinkKind::Url {
                href: href.to_owned(),
            },
            text: "here".to_owned(),
            coord: None,
        };
        assert_eq!(Does::of(&url("/gs4/play/cm/loader.asp?hmac=x")), None);
        assert_eq!(Does::of(&url("https://www.play.net/x?HMAC=1")), None);
        assert_eq!(
            Does::of(&url("https://www.play.net/gs4/")),
            Some(Does::Url {
                href: "https://www.play.net/gs4/".to_owned()
            })
        );
        let not = Link {
            kind: LinkKind::NotActionable,
            text: "Maravel".to_owned(),
            coord: None,
        };
        assert_eq!(Does::of(&not), None);
    }

    #[test]
    fn a_link_split_over_two_styles_is_one_and_a_cut_line_keeps_its_own() {
        let mut links = Vec::new();
        add(&mut links, (0, 5), object());
        add(&mut links, (5, 9), object());
        add(
            &mut links,
            (12, 16),
            Does::Command {
                command: "look".to_owned(),
            },
        );
        assert_eq!(links.len(), 2);
        assert_eq!((links[0].from, links[0].to), (0, 9));
        // The line cut at byte 10: the second piece holds the command.
        let second = within(&links, (10, 20));
        assert_eq!(second.len(), 1);
        assert_eq!((second[0].from, second[0].to), (2, 6));
        assert_eq!(within(&links, (0, 4))[0].to, 4);
    }
}
