//! One piece of styled text, as a frontend draws it, and what a click on it
//! does.
//!
//! Blueprint: Cena's `cena-ui/src/view.rs` (`StyledRun`, `RunLink`).

use hydra_protocol::frame::{Link, LinkKind};
use hydra_protocol::runs::Run;
use serde::{Deserialize, Serialize};

/// Text and the game's structural styling. A preset is the game's own name
/// for a look (`speech`, `roomName`), never a colour: the frontend picks the
/// colour.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StyledRun {
    /// The text.
    pub text: String,
    /// Inside at least one `<pushBold>`: the game's mark on a creature.
    pub bold: bool,
    /// Inside `<output class="mono">`: a table the game lined up.
    pub monospace: bool,
    /// The innermost `<preset id=>` or `<style id=>`.
    pub preset: Option<String>,
    /// A colour of its own, `#rrggbb`, over its preset's: one a widget
    /// gives a name it lists (a creature, a player), or a highlight's paint
    /// ([`crate::highlight`]).
    pub color: Option<String>,
    /// A ground of its own, `#rrggbb`: a highlight's.
    pub background: Option<String>,
    /// What a click on it does, when the game made it a link.
    pub link: Option<RunLink>,
}

impl StyledRun {
    /// `text` with no styling.
    #[must_use]
    pub fn plain(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            ..Self::default()
        }
    }
}

/// What a click on a run does: the game's `<a>` and `<d>` links as a
/// frontend acts on them, `VellumFE`'s `LinkData` (`parser/links.rs`). The
/// outermost link is the one a click takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RunLink {
    /// `<a exist= noun=>`: a game object. A click asks the game for its
    /// menu, `_menu #<exist>`; or, when `coord` names a command in the
    /// dictionary, sends that command.
    Object {
        /// Its id.
        exist: String,
        /// Its noun, which a menu command's `@` becomes.
        noun: String,
        /// `coord=`, when the link names its own command.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        coord: Option<String>,
    },
    /// `<d cmd=>`, or a bare `<d>`: a click sends `command`.
    Command {
        /// What a click sends.
        command: String,
    },
    /// A web address, which a click opens.
    Url {
        /// Where.
        href: String,
    },
}

impl RunLink {
    /// What a run's `link` does when clicked; `None` for one that does
    /// nothing (`LinkKind::NotActionable`).
    #[must_use]
    pub fn of(link: &Link) -> Option<Self> {
        match &link.kind {
            LinkKind::Exist { id, noun } => Some(Self::Object {
                exist: id.clone(),
                noun: noun.clone(),
                coord: link.coord.clone(),
            }),
            LinkKind::Url { href } => Some(Self::Url { href: href.clone() }),
            LinkKind::Direct { .. } | LinkKind::DirectText => {
                link.command().map(|command| Self::Command {
                    command: command.to_owned(),
                })
            }
            LinkKind::NotActionable => None,
        }
    }
}

/// The game's runs as a frontend draws them.
#[must_use]
pub fn styled(runs: &[Run]) -> Vec<StyledRun> {
    runs.iter()
        .map(|run| StyledRun {
            text: run.text.clone(),
            bold: run.style.bold_depth > 0,
            monospace: run.style.mono,
            preset: run.style.preset.clone(),
            color: None,
            background: None,
            link: run.link.as_ref().and_then(RunLink::of),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(kind: LinkKind, text: &str) -> Link {
        Link {
            kind,
            text: text.to_owned(),
            coord: None,
        }
    }

    /// Each kind of link as a click acts on it: a command written in the
    /// link or its own text, a web address; one that does nothing is none.
    #[test]
    fn each_link_does_what_a_click_on_it_should() {
        let command = |command: &str| {
            Some(RunLink::Command {
                command: command.to_owned(),
            })
        };
        let direct = LinkKind::Direct {
            cmd: "go north".to_owned(),
        };
        assert_eq!(RunLink::of(&link(direct, "north")), command("go north"));
        assert_eq!(
            RunLink::of(&link(LinkKind::DirectText, "look")),
            command("look")
        );
        let url = LinkKind::Url {
            href: "https://play.net".to_owned(),
        };
        assert_eq!(
            RunLink::of(&link(url, "play.net")),
            Some(RunLink::Url {
                href: "https://play.net".to_owned()
            })
        );
        assert_eq!(RunLink::of(&link(LinkKind::NotActionable, "Maravel")), None);
        let kobold = LinkKind::Exist {
            id: "123".to_owned(),
            noun: "kobold".to_owned(),
        };
        assert_eq!(
            RunLink::of(&link(kobold, "a kobold")),
            Some(RunLink::Object {
                exist: "123".to_owned(),
                noun: "kobold".to_owned(),
                coord: None,
            })
        );
    }
}
