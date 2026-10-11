//! The Travel widget: the names `.go2 save` keeps, to go to by a click, as
//! the minimap goes to a room.
//!
//! A click on a name shows the way there (`.route2 <name> --brief`), and
//! the name whose rooms hold the goal shown is picked out; a click on it
//! walks (`.go2 <name>`). While a way is shown, where it goes and how far,
//! with Stop (`.go2 stop`) and Clear (`.route2 clear`). Its clicks are
//! Hydra's own commands, sent with the character's command symbol. The
//! travel file is read off the drawing thread, again when it changes.

use std::sync::Arc;

use hydra_travel::file::{self, Targets};
use hydra_ui::theme::Token;

use super::{Row, Seen, button, note, word};

/// The Travel widget's rows.
pub(super) fn travel(seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    let (Some((seat, data)), true) = (seen.seated, seen.own) else {
        return vec![note(
            "A character's saved places show on its own window.",
            colors,
        )];
    };
    let Some(instance) = seat.instance.clone() else {
        return vec![note(
            "No places saved: .go2 save <name> names this room.",
            colors,
        )];
    };
    let (dir, name) = (data.to_owned(), seat.name.clone());
    let key = format!("tui-travel:{instance}:{}", name.to_lowercase());
    let places: Arc<Targets> = hydra_board::disk::Disk::hydras()
        .kept(&key, &file::travel_path(data), None, move |_| {
            Some(Arc::new(
                file::load(&dir, &instance, &name)
                    .map(|notes| notes.targets)
                    .unwrap_or_default(),
            ))
        })
        .map(|(_, places)| places)
        .unwrap_or_default();
    let route = hydra_map::shown_route(&format!("{}:{}", seat.game, seat.name));
    let goal = route
        .as_deref()
        .and_then(|route| match route.rooms.as_slice() {
            [_, .., goal] => Some((*goal, route.rooms.len() - 1)),
            _ => None,
        });
    let accent = colors.text(Token::Accent);
    let mut rows = Vec::new();
    if let Some((goal, steps)) = goal {
        rows.push(vec![
            word(
                format!(
                    "To {goal}: {steps} step{} ",
                    if steps == 1 { "" } else { "s" }
                ),
                colors.canvas(),
            ),
            button("[Stop]", accent, "hydra:go2 stop"),
            word(" ", colors.canvas()),
            button("[Clear]", accent, "hydra:route2 clear"),
        ]);
    }
    if places.is_empty() {
        rows.push(note(
            "No places saved: .go2 save <name> names this room.",
            colors,
        ));
        return rows;
    }
    for (name, rooms) in places.iter() {
        let aimed = goal.is_some_and(|(goal, _)| rooms.contains(&goal));
        let numbers: Vec<String> = rooms.iter().map(u32::to_string).collect();
        let said = format!("{name}  ({})", numbers.join(", "));
        rows.push(vec![if aimed {
            button(said, colors.chosen(), format!("hydra:go2 {name}"))
        } else {
            button(
                said,
                colors.text(Token::Link),
                format!("hydra:route2 {name} --brief"),
            )
        }]);
    }
    rows
}

#[cfg(test)]
mod tests {
    use hydra_board::Seat;
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use crate::theme::Colors;
    use crate::widgets::tests::{drawn, seen_of};

    /// With nothing saved it says how to save; another character's window
    /// shows none.
    #[test]
    fn nothing_saved_says_how() {
        let data = std::env::temp_dir().join(format!("hydra-tui-travel-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&data);
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let story = Story::default();
        let colors = Colors::default();
        let mut seen = seen_of(&story, None, &colors);
        seen.seated = Some((seat.as_ref(), data.as_path()));
        let (text, _) = drawn(&Widget::Travel, &seen, (60, 2));
        assert_eq!(
            text[0],
            "No places saved: .go2 save <name> names this room."
        );
        seen.own = false;
        let (text, _) = drawn(&Widget::Travel, &seen, (60, 2));
        assert_eq!(
            text[0],
            "A character's saved places show on its own window."
        );
        let _ = std::fs::remove_dir_all(&data);
    }
}
