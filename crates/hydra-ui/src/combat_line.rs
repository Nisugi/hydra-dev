//! The combat reader's word on a line, as a preset the theme colours: a
//! flare, a status landing on the character, a killing blow. The reader has
//! already matched every line of the chunk its prompt closed
//! (`hydra_model::state::combat::marks`); the story gives each line it
//! named the preset of what it was, and matches nothing again.
//!
//! A preset carries the flare's or the status's name after a colon --
//! `flare:acid`, `status_you:stunned` -- and is coloured as its kind
//! ([`crate::run::preset_token`]). A killing blow -- a fatal critical hit --
//! has a preset of its own, apart from a creature's death, since a creature
//! immune to them dies by its death message alone: plain until a theme
//! pins it.

use std::sync::OnceLock;

use hydra_model::StatusName;
use hydra_model::state::combat::MarkKind;
use hydra_model::state::combat::defs::flare_names;

use crate::run::StyledRun;
use crate::theme::Token;

/// The preset of a flare.
pub const FLARE: &str = "flare";
/// The preset of a status landing on the character.
pub const STATUS_YOU: &str = "status_you";
/// The preset of a fatal critical hit.
pub const FATAL: &str = "fatal_crit";

/// The kinds of line named one by one, each with the token it is coloured
/// by: a theme can give each of their names a colour of its own.
pub const NAMED: [(&str, Token); 2] = [(FLARE, Token::Flare), (STATUS_YOU, Token::StatusYou)];

/// Every name a kind of line named one by one (`kind`, one of [`NAMED`])
/// can carry, as the combat reader's tables have them, sorted; none for
/// another kind. Read once.
#[must_use]
pub fn names(kind: &str) -> &'static [&'static str] {
    static FLARES: OnceLock<Vec<&'static str>> = OnceLock::new();
    static STATUSES: OnceLock<Vec<&'static str>> = OnceLock::new();
    match kind {
        FLARE => FLARES.get_or_init(|| flare_names().into_iter().collect()),
        STATUS_YOU => STATUSES.get_or_init(|| {
            let mut names: Vec<&str> = StatusName::ALL
                .into_iter()
                .map(StatusName::as_str)
                .collect();
            names.sort_unstable();
            names
        }),
        _ => &[],
    }
}

/// The preset a line the combat reader marked takes.
#[must_use]
pub fn preset(kind: &MarkKind) -> String {
    match kind {
        MarkKind::Flare(name) => format!("{FLARE}:{name}"),
        MarkKind::StatusYou(name) => format!("{STATUS_YOU}:{name}"),
        MarkKind::Fatal => FATAL.to_owned(),
    }
}

/// Mark `line` as the combat reader found it was: every run of it without a
/// preset of its own takes `kind`'s.
pub fn mark(line: &mut [StyledRun], kind: &MarkKind) {
    let preset = preset(kind);
    for run in line.iter_mut().filter(|run| run.preset.is_none()) {
        run.preset = Some(preset.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each kind's preset is coloured as its kind, whatever it is named.
    #[test]
    fn each_mark_is_coloured_as_its_kind() {
        for (kind, token) in [
            (MarkKind::Flare("acid".to_owned()), Token::Flare),
            (MarkKind::StatusYou("stunned"), Token::StatusYou),
            (MarkKind::Fatal, Token::FatalCrit),
        ] {
            assert_eq!(
                crate::run::preset_token(&preset(&kind)),
                Some(token),
                "{kind:?}"
            );
        }
        assert_eq!(preset(&MarkKind::Flare("acid".to_owned())), "flare:acid");
    }

    /// A named line takes the colour the theme gives its name, else its
    /// kind's; a link in it keeps the link's.
    #[test]
    fn a_named_line_takes_its_names_colour_over_its_kinds() {
        use crate::run::run_rgb;
        use crate::theme::Palette;
        let mut palette = Palette::bare();
        palette.set_names([("flare:acid".to_owned(), [0x00, 0xff, 0x00])].into());
        let marked = |name: &str| {
            let mut line = vec![StyledRun {
                text: "** Your bow flares! **".to_owned(),
                ..StyledRun::default()
            }];
            mark(&mut line, &MarkKind::Flare(name.to_owned()));
            line.remove(0)
        };
        assert_eq!(run_rgb(&marked("acid"), &palette), Some([0x00, 0xff, 0x00]));
        assert_eq!(
            run_rgb(&marked("fire"), &palette),
            Some(palette.get(Token::Flare))
        );
        let linked = StyledRun {
            link: Some(crate::RunLink::Command {
                command: "look".to_owned(),
            }),
            ..marked("acid")
        };
        assert_eq!(
            run_rgb(&linked, &palette),
            Some(palette.get(Token::Command))
        );
    }

    /// Each named kind lists its names from the tables, sorted; another
    /// kind lists none.
    #[test]
    fn each_named_kind_lists_its_names() {
        for (kind, _) in NAMED {
            let listed = names(kind);
            assert!(listed.is_sorted(), "{kind}");
            assert!(!listed.is_empty(), "{kind}");
        }
        assert!(names(FLARE).contains(&"acid"));
        assert!(names(STATUS_YOU).contains(&"stunned"));
        assert!(names("speech").is_empty());
    }
}
