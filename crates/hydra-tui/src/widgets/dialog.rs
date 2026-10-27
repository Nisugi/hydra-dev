//! One of the game's own dialogs, drawn from what the model keeps of it:
//! the Betrayer panel's blood points and items, the combat panel's
//! buttons, a panel an event adds.
//!
//! Drawn in the order its parts came, one to a row: a label's text, a bar,
//! a button, a link, or a drop-down's choices, each sending its command as
//! a link of the game's does -- checked before it goes. Not where the game
//! places each part: its anchors and coordinates are not used. A part that
//! sends nothing and says nothing, an edit box or a skin, is left out. A
//! dialog of another character's, followed, sends nothing.

use hydra_model::state::dialogs::Part;
use hydra_ui::RunLink;
use hydra_ui::theme::Token;
use ratatui::style::Modifier;

use super::{Row, Seen, gauge_row, link, note, word};
use crate::theme::Colors;

/// The dialog `id`'s rows, `width` wide.
pub(super) fn dialog(seen: &Seen<'_>, id: &str, width: u16) -> Vec<Row> {
    let colors = seen.colors;
    let Some(dialog) = seen.state().and_then(|state| state.dialogs.get(id)) else {
        return vec![note("Nothing yet.", colors)];
    };
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    if let Some(title) = &dialog.title {
        rows.push(vec![word(
            title.clone(),
            colors.canvas().add_modifier(Modifier::BOLD),
        )]);
    }
    if !dialog.open {
        rows.push(note("Closed by the game.", colors));
    }
    for (part_id, part) in &dialog.parts {
        if let Some(row) = part_row(part_id, part, (colors, width)) {
            rows.push(row);
        }
    }
    rows
}

/// One part as a row; `None` for one that sends nothing and says nothing.
fn part_row(id: &str, part: &Part, (colors, width): (&Colors, u16)) -> Option<Row> {
    let (kind, attrs) = match part {
        Part::Label { text, .. } => {
            return (!text.trim().is_empty()).then(|| vec![word(text.clone(), colors.canvas())]);
        }
        Part::Bar { percent, text, .. } => {
            return Some(gauge_row(
                width,
                (text, ""),
                Some((*percent).min(100)),
                (colors.color(Token::Accent), colors),
            ));
        }
        Part::Widget { kind, attrs } => (kind.as_str(), attrs),
    };
    let get = |name: &str| {
        attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let command = get("cmd").filter(|cmd| !cmd.trim().is_empty())?;
    let words = get("value")
        .filter(|words| !words.is_empty())
        .or_else(|| get("echo"))
        .or(get("tooltip"))
        .unwrap_or(id);
    let sends = |command: String| Some(RunLink::Command { command });
    let style = colors.text(Token::Link);
    match kind {
        "cmdButton" => Some(vec![link(
            format!("[ {words} ]"),
            style,
            sends(command.to_owned()),
        )]),
        "link" => Some(vec![link(
            words.to_owned(),
            style,
            sends(command.to_owned()),
        )]),
        // An image with a command is a button: the combat panel's sheathe
        // and shield, drawn as words.
        "image" => {
            let words = get("tooltip").or(get("echo")).unwrap_or(id);
            Some(vec![link(
                format!("[ {words} ]"),
                style,
                sends(command.to_owned()),
            )])
        }
        // A drop-down's choices, its `content_text` shown and its
        // `content_value` sent in place of its `%id%`, the one chosen marked.
        "dropDownBox" => {
            let current = get("value").unwrap_or_default();
            let texts = get("content_text").unwrap_or_default().split(',');
            let values = get("content_value").unwrap_or_default().split(',');
            let mut row = Vec::new();
            for (text, value) in texts.zip(values) {
                let chosen = command.replace(&format!("%{id}%"), value);
                let style = if text == current {
                    colors.chosen()
                } else {
                    style
                };
                row.push(link(format!(" {text} "), style, sends(chosen)));
            }
            Some(row)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use hydra_protocol::Frame;
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use super::*;
    use crate::hits::Target;
    use crate::widgets::tests::{drawn, seen_of};

    /// The Betrayer panel: its title and its parts in the order they came,
    /// each button a link sending its command.
    #[test]
    fn a_game_dialog_shows_its_parts() {
        let mut ashryn = hydra_ui::fixture::snapshot();
        let dialog = Some("BetrayerPanel".to_owned());
        let button = |id: &str, tooltip: &str, cmd: &str| Frame::InjuryImage {
            id: id.to_owned(),
            name: String::new(),
            dialog: dialog.clone(),
            attrs: [("id", id), ("tooltip", tooltip), ("cmd", cmd)]
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .to_vec(),
        };
        for frame in [
            Frame::DialogOpen {
                id: "BetrayerPanel".to_owned(),
                title: Some("Betrayer".to_owned()),
                attrs: Vec::new(),
            },
            Frame::Label {
                id: "lblBPs".to_owned(),
                value: "Blood Points: 1".to_owned(),
                dialog: dialog.clone(),
                attrs: Vec::new(),
            },
            button("trade", "trade", "trade points"),
        ] {
            ashryn.state.apply(&frame);
        }
        let story = Story::default();
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&ashryn), &colors);
        let (text, hits) = drawn(&Widget::Dialog("BetrayerPanel".to_owned()), &seen, (30, 4));
        assert_eq!(&text[..3], ["Betrayer", "Blood Points: 1", "[ trade ]"]);
        assert!(matches!(
            hits.at(2, 2),
            Some(Target::Link { link: RunLink::Command { command }, .. }) if command == "trade points"
        ));
        let (text, _) = drawn(&Widget::Dialog("nothing".to_owned()), &seen, (30, 1));
        assert_eq!(text[0], "Nothing yet.");
    }
}
