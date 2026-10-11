//! Lists of what the character has: the containers the game has shown, the
//! reserve (numbered R1, R2, ...), and the spells it knows. What the game
//! named an object is a link to it, as in the story: live on the window's
//! own character, shown on another's.

use hydra_ui::RunLink;
use hydra_ui::theme::Token;

use super::{Row, Seen, State, button, link, note, word};

/// Every container the game has shown, each a heading that opens to what
/// it holds: `▸` opens and shuts it, its name is a link to it, and how
/// many it holds after. A container is named in full as the worn list names
/// it where that list has it, by its window's title otherwise.
pub(super) fn containers(seen: &Seen<'_>, state: &State) -> Vec<Row> {
    let colors = seen.colors;
    let Some(game) = seen.state() else {
        return vec![note("Containers unknown", colors)];
    };
    let worn = game.worn.items().unwrap_or_default();
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    let object = colors.text(Token::Object);
    for (id, container) in game.inventory.containers() {
        // The container object's id, which the window's is not always.
        let target = container.target.clone().unwrap_or_else(|| id.to_owned());
        let worn_as = worn.iter().find(|item| item.id == target);
        let title = container.title.clone().unwrap_or_else(|| id.to_owned());
        let name = worn_as.map_or_else(|| title.clone(), |item| item.text.clone());
        let noun = worn_as.map_or_else(
            || title.rsplit(' ').next().unwrap_or_default().to_lowercase(),
            |item| item.noun.clone(),
        );
        let open = state.open.contains(&target);
        rows.push(vec![
            button(
                if open { "▾ " } else { "▸ " },
                colors.text(Token::Accent),
                format!("toggle:{target}"),
            ),
            link(
                name,
                object,
                Some(RunLink::Object {
                    exist: target.clone(),
                    noun,
                    coord: None,
                }),
            ),
            button(
                format!(" ({})", container.items.len()),
                colors.muted(),
                format!("toggle:{target}"),
            ),
        ]);
        if !open {
            continue;
        }
        if container.items.is_empty() {
            rows.push(note("    empty", colors));
        }
        for item in &container.items {
            rows.push(vec![
                word("    ", colors.canvas()),
                link(
                    item.text.clone(),
                    object,
                    Some(RunLink::Object {
                        exist: item.id.clone(),
                        noun: item.noun.clone(),
                        coord: None,
                    }),
                ),
            ]);
        }
    }
    if rows.is_empty() || (seen.who.is_some() && rows.len() == 1) {
        rows.push(note("No container seen yet", colors));
    }
    rows
}

/// What the character keeps in reserve, each after `R<n>:`, a link to it.
pub(super) fn reserve(seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    match seen.state().and_then(|state| state.reserve.items()) {
        None => rows.push(note("Reserve unknown", colors)),
        Some([]) => rows.push(note("Nothing in reserve", colors)),
        Some(items) => {
            for (at, item) in items.iter().enumerate() {
                rows.push(vec![
                    word(format!("R{}: ", at + 1), colors.muted()),
                    link(
                        item.text.clone(),
                        colors.text(Token::Object),
                        Some(RunLink::Object {
                            exist: item.id.clone(),
                            noun: item.noun.clone(),
                            coord: None,
                        }),
                    ),
                ]);
            }
        }
    }
    rows
}

/// The spells the game lists for the character, under their circles:
/// number and name, each name the game's link to it.
pub(super) fn spellbook(seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        return vec![note("Spells unknown", colors)];
    };
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    if state.known_spells.is_empty() {
        rows.push(note("No spells listed", colors));
        return rows;
    }
    let mut circle: Option<&str> = None;
    for (number, spell) in state.known_spells.iter() {
        if spell.circle.as_deref() != circle {
            circle = spell.circle.as_deref();
            if let Some(circle) = circle {
                rows.push(note(circle.to_uppercase(), colors));
            }
        }
        rows.push(vec![
            word(format!("{number} "), colors.muted()),
            link(
                spell.name.clone(),
                colors.text(Token::Mana),
                RunLink::of(&spell.link),
            ),
        ]);
    }
    rows
}

#[cfg(test)]
mod tests {
    use hydra_model::GameState;
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use crate::hits::Target;
    use crate::theme::Colors;
    use crate::widgets::tests::{drawn, seen_of};
    use crate::widgets::{PRESS, Scroll, States, draw};

    /// A state with `wire` folded in.
    fn heard(wire: &str) -> GameState {
        let mut state = GameState::default();
        for frame in hydra_protocol::Parser::new().push_bytes(wire.as_bytes()) {
            state.apply(&frame);
        }
        state
    }

    /// A container starts shut, its count after it; opened, what it holds
    /// is listed under it, each a link.
    #[test]
    fn a_container_opens_to_what_it_holds() {
        let snapshot = hydra_session::Snapshot {
            state: heard(concat!(
                "<container id='stow' title='My Backpack' target='#9'/>\n",
                "<clearContainer id='stow'/>\n",
                "<inv id='stow'>In the <a exist='9' noun='backpack'>backpack</a>:</inv>\n",
                "<inv id='stow'> <a exist='12' noun='gem'>a blue gem</a></inv>\n",
            )),
            ..hydra_ui::fixture::snapshot()
        };
        let story = Story::default();
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let area = ratatui::layout::Rect::new(0, 0, 30, 4);
        let mut states = States::default();
        let mut buf = ratatui::buffer::Buffer::empty(area);
        let mut hits = crate::hits::Hits::default();
        draw(
            &Widget::Containers,
            &mut buf,
            area,
            (&seen, &mut hits),
            (Scroll::default(), states.of((0, 0))),
        );
        let shut = crate::widgets::tests::text_of(&buf);
        assert!(shut[0].starts_with("▸ "), "{shut:?}");
        let Some(Target::Button(press)) = hits.at(0, 0).cloned() else {
            panic!("a button");
        };
        let toggle = press.strip_prefix(PRESS).expect("the widget's");
        let target = toggle.strip_prefix("toggle:").expect("a toggle").to_owned();
        states.state((0, 0)).open.insert(target);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        draw(
            &Widget::Containers,
            &mut buf,
            area,
            (&seen, &mut crate::hits::Hits::default()),
            (Scroll::default(), states.of((0, 0))),
        );
        let open = crate::widgets::tests::text_of(&buf);
        assert!(open[0].starts_with("▾ "), "{open:?}");
        assert!(
            open.iter().any(|row| row.contains("a blue gem")),
            "{open:?}"
        );
    }

    /// The reserve and the spellbook say so before the game has listed
    /// them.
    #[test]
    fn unlisted_says_so() {
        let snapshot = hydra_ui::fixture::snapshot();
        let story = Story::default();
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        assert_eq!(
            drawn(&Widget::Reserve, &seen, (30, 1)).0[0],
            "Reserve unknown"
        );
        assert_eq!(
            drawn(&Widget::Spellbook, &seen, (30, 1)).0[0],
            "No spells listed"
        );
    }
}
