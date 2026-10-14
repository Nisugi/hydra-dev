//! A line said on one of the game's channels -- `[Merchant] Ayvain:
//! "..."`, `[General]-GSIV:Bob: "hello"` -- known by the channel's tag at
//! its start, and marked with the channel's preset, which the theme colours
//! as it does the game's own: the whole line in the channel's colour, a
//! link in it keeping its own ([`crate::run::run_token`]). In the story,
//! where a thought takes the `thought` preset, the channel's wins.

use crate::run::StyledRun;
use crate::theme::Token;

/// Each channel: its tag as the game writes it, between the brackets; its
/// preset; and the token it is coloured by.
pub const CHANNELS: [(&str, &str, Token); 7] = [
    ("Merchant", "channel_merchant", Token::ChannelMerchant),
    ("General", "channel_general", Token::ChannelGeneral),
    ("Help", "channel_help", Token::ChannelHelp),
    ("Realm", "channel_realm", Token::ChannelRealm),
    ("OOC", "channel_ooc", Token::ChannelOoc),
    ("Society", "channel_society", Token::ChannelSociety),
    ("House", "channel_house", Token::ChannelHouse),
];

/// The preset a thought takes in the story, which a channel's replaces.
const THOUGHT: &str = "thought";

/// The preset of `line`, if it begins with a channel's tag.
#[must_use]
pub fn preset(line: &[StyledRun]) -> Option<&'static str> {
    // Most lines are no channel's: one not opening with a bracket is let go
    // before its words are joined.
    let first = line.iter().find(|run| !run.text.trim().is_empty())?;
    if !first.text.trim_start().starts_with('[') {
        return None;
    }
    let text: String = line.iter().map(|run| run.text.as_str()).collect();
    let (tag, _) = text.trim_start().strip_prefix('[')?.split_once(']')?;
    CHANNELS
        .iter()
        .find(|(name, _, _)| *name == tag)
        .map(|(_, preset, _)| *preset)
}

/// The token a channel's preset is coloured by; `None` for another preset.
#[must_use]
pub fn token(preset: &str) -> Option<Token> {
    CHANNELS
        .iter()
        .find(|(_, own, _)| *own == preset)
        .map(|(_, _, token)| *token)
}

/// Mark `line` with its channel's preset, if it is said on one: every run
/// of it without a preset of its own, or with a thought's, takes it.
pub fn mark(line: &mut [StyledRun]) {
    if let Some(preset) = preset(line) {
        for run in line
            .iter_mut()
            .filter(|run| run.preset.as_deref().is_none_or(|own| own == THOUGHT))
        {
            run.preset = Some(preset.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::RunLink;

    /// Each channel's tag at a line's start gives the line its preset, as
    /// the game writes it with or without the game's name after it; a tag
    /// that is no channel's, or one not at the start, gives none.
    #[test]
    fn a_channels_tag_gives_its_line_its_preset() {
        for (name, preset, token) in CHANNELS {
            let line = [StyledRun::plain(&format!("[{name}] Ayvain: \"Selling.\""))];
            assert_eq!(super::preset(&line), Some(preset), "{name}");
            assert_eq!(super::token(preset), Some(token));
        }
        let general = [StyledRun::plain("[General]-GSIV:Bob: \"hello\"")];
        assert_eq!(preset(&general), Some("channel_general"));
        for none in ["[LNet] Bob: hi", "Bob says, \"[Help] me.\"", "[OOC", ""] {
            assert_eq!(preset(&[StyledRun::plain(none)]), None, "{none}");
        }
        assert_eq!(token("thought"), None);
    }

    /// The whole line takes its channel's preset, a thought's given way;
    /// a link in it takes it too, and keeps its own colour over it.
    #[test]
    fn the_whole_line_takes_its_channels_preset() {
        let mut line = vec![
            StyledRun {
                preset: Some(THOUGHT.to_owned()),
                ..StyledRun::plain("[Help] ")
            },
            StyledRun {
                link: Some(RunLink::Object {
                    exist: "1".to_owned(),
                    noun: "Bearfriend".to_owned(),
                    coord: None,
                }),
                ..StyledRun::plain("Bearfriend")
            },
            StyledRun::plain(": \"Need a raise.\""),
        ];
        mark(&mut line);
        assert!(
            line.iter()
                .all(|run| run.preset.as_deref() == Some("channel_help")),
            "{line:?}"
        );
        assert_eq!(crate::run::run_token(&line[1]), Some(Token::Link));
        assert_eq!(crate::run::run_token(&line[2]), Some(Token::ChannelHelp));
    }
}
