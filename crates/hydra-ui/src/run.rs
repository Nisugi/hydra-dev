//! One piece of styled text, as a frontend draws it, and what a click on it
//! does.

use hydra_protocol::frame::{Link, LinkKind};
use hydra_protocol::runs::Run;
use serde::{Deserialize, Serialize};

use crate::theme::{Palette, Rgb, Token};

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

    /// The game's prompt, `text`: drawn a character at a time in the
    /// theme's prompt colours ([`prompt_coloured`]).
    #[must_use]
    pub fn prompt(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            preset: Some(PROMPT.to_owned()),
            ..Self::default()
        }
    }

    /// Whether it is the game's prompt ([`StyledRun::prompt`]).
    #[must_use]
    pub fn is_prompt(&self) -> bool {
        self.preset.as_deref() == Some(PROMPT)
    }
}

/// The preset a prompt's run carries.
pub const PROMPT: &str = "prompt";

/// `runs` as they are drawn: each prompt among them a run a character,
/// each character in its look from `palette`, one with none faint
/// (`Token::Muted`). Borrowed when there is no prompt.
#[must_use]
pub fn prompt_coloured<'a>(
    runs: &'a [StyledRun],
    palette: &crate::theme::Palette,
) -> std::borrow::Cow<'a, [StyledRun]> {
    if !runs.iter().any(StyledRun::is_prompt) {
        return std::borrow::Cow::Borrowed(runs);
    }
    let faint = crate::theme::hex(palette.get(crate::theme::Token::Muted));
    let mut out = Vec::with_capacity(runs.len() + 4);
    for run in runs {
        if !run.is_prompt() {
            out.push(run.clone());
            continue;
        }
        for character in run.text.chars() {
            let look = palette.prompt(character).unwrap_or_default();
            out.push(StyledRun {
                text: character.to_string(),
                preset: None,
                color: Some(look.fg.map_or_else(|| faint.clone(), crate::theme::hex)),
                background: look.bg.map(crate::theme::hex),
                ..run.clone()
            });
        }
    }
    std::borrow::Cow::Owned(out)
}

/// What a click on a run does: the game's `<a>` and `<d>` links as a
/// frontend acts on them. The outermost link is the one a click takes.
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
            // A web address alone: anything else handed to the system's
            // opener could open a file or a program on a click.
            LinkKind::Url { href } if is_web(href) => Some(Self::Url { href: href.clone() }),
            LinkKind::Direct { .. } | LinkKind::DirectText => {
                link.command().map(|command| Self::Command {
                    command: command.to_owned(),
                })
            }
            LinkKind::Url { .. } | LinkKind::NotActionable => None,
        }
    }
}

/// Which colour of the theme's draws `run`, when its own does not: the
/// creature colour for a bold one (the game's bold marks a creature, as the
/// `bold` preset colours it), else a link's ([`Token::Link`], or
/// [`Token::Command`] for one that sends a command), else its preset's
/// ([`preset_token`]); `None` for the text colour. A link comes before a
/// preset so that one in a room's description or in speech is seen as a
/// link.
#[must_use]
pub fn run_token(run: &StyledRun) -> Option<Token> {
    if run.bold {
        return Some(Token::Creature);
    }
    if let Some(link) = &run.link {
        return Some(match link {
            RunLink::Command { .. } => Token::Command,
            _ => Token::Link,
        });
    }
    run.preset.as_deref().and_then(preset_token)
}

/// `run`'s colour in `palette`: its token's ([`run_token`]), or, for a line
/// named one by one (`flare:acid`), the colour the theme gives its name
/// over its kind's; `None` for the text colour.
#[must_use]
pub fn run_rgb(run: &StyledRun, palette: &Palette) -> Option<Rgb> {
    let token = run_token(run)?;
    let by_preset = !run.bold && run.link.is_none();
    by_preset
        .then(|| {
            run.preset
                .as_deref()
                .and_then(|preset| palette.named(preset))
        })
        .flatten()
        .or_else(|| Some(palette.get(token)))
}

/// The preset of a line's time, where a widget shows it: coloured by the
/// theme's [`Token::Timestamp`].
pub const TIMESTAMP: &str = "timestamp";

/// The theme's colour for a game preset; `None` for one it does not
/// colour. Wrayth's presets, and the `roomDesc` style; `bold` is Wrayth's
/// name for what the wire calls `monsterbold`.
#[must_use]
pub fn preset_token(name: &str) -> Option<Token> {
    // A kind of line named further after a colon -- `flare:acid` -- is
    // coloured as its kind.
    let name = name.split_once(':').map_or(name, |(kind, _)| kind);
    Some(match name {
        "roomName" => Token::RoomName,
        "roomDesc" => Token::RoomDesc,
        "monsterbold" | "bold" => Token::Creature,
        "speech" => Token::Speech,
        "whisper" => Token::Whisper,
        "thought" => Token::Thought,
        "watching" => Token::Watching,
        "command" => Token::Command,
        "link" | "links" => Token::Link,
        "selectedLink" => Token::SelectedLink,
        crate::creature_line::DEATH => Token::CreatureDeath,
        crate::creature_line::PREP => Token::CreaturePrep,
        crate::creature_line::TRIGGER => Token::CreatureTrigger,
        crate::creature_line::RECOVER => Token::CreatureRecover,
        crate::combat_line::FLARE => Token::Flare,
        crate::combat_line::STATUS_YOU => Token::StatusYou,
        crate::combat_line::FATAL => Token::FatalCrit,
        crate::lookout_line::PRESET => Token::Lookout,
        TIMESTAMP => Token::Timestamp,
        _ => return crate::channel_line::token(name),
    })
}

/// A line the game gave to send on a click, checked: one line, no control
/// characters, and not marked as Hydra's or Lich's (`symbols`), which a
/// line from the game -- or from anyone between it and here, the stream
/// being plain text -- must not be able to run. Its own `_` commands
/// (`_menu`, `_drag`) are the game's, and go.
///
/// # Errors
///
/// Why it is not sent, for the player.
pub fn game_line(line: &str, (hydra, lich): (char, char)) -> Result<&str, String> {
    if line.chars().any(char::is_control) {
        return Err(format!("the game's {line:?} is more than one line."));
    }
    let start = line.trim_start().chars().next();
    if start == Some(hydra) || start == Some(lich) {
        return Err(format!(
            "the game's {line:?} is marked as Hydra's or Lich's, which it cannot run."
        ));
    }
    Ok(line)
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

/// Whether `href` is a web address, `http` or `https`, whatever its case:
/// the only kind a click hands to the system's opener.
#[must_use]
pub fn is_web(href: &str) -> bool {
    let href = href.trim_start();
    ["http://", "https://"].iter().any(|scheme| {
        href.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A prompt is drawn a character at a time in the theme's prompt
    /// colours, one the theme gives none faint; other runs as they were.
    #[test]
    fn a_prompt_is_coloured_a_character_at_a_time() {
        let palette = crate::theme::Palette::bare();
        let runs = [StyledRun::plain("[7:08] "), StyledRun::prompt("R>")];
        let drawn = prompt_coloured(&runs, &palette);
        let texts: Vec<&str> = drawn.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(texts, ["[7:08] ", "R", ">"]);
        let wrong = crate::theme::hex(palette.get(crate::theme::Token::Wrong));
        let muted = crate::theme::hex(palette.get(crate::theme::Token::Muted));
        assert_eq!(drawn[1].color.as_deref(), Some(wrong.as_str()));
        assert_eq!(drawn[2].color.as_deref(), Some(muted.as_str()));
        assert!(drawn[0].color.is_none(), "not a prompt: as it was");
        let plain = [StyledRun::plain("no prompt")];
        assert!(matches!(
            prompt_coloured(&plain, &palette),
            std::borrow::Cow::Borrowed(_)
        ));
    }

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
        for href in ["file:///C:/Windows/notepad.exe", "C:/x.exe", "javascript:x"] {
            let other = LinkKind::Url {
                href: href.to_owned(),
            };
            assert_eq!(
                RunLink::of(&link(other, "x")),
                None,
                "{href} is no web address"
            );
        }
        let shouted = LinkKind::Url {
            href: "HTTPS://play.net".to_owned(),
        };
        assert!(RunLink::of(&link(shouted, "play.net")).is_some());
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
