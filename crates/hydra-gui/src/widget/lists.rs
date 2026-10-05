//! Widgets that are lists of what the character has: the spellbook, the reserve
//! (numbered R1, R2, ...), and the containers the game has shown. Each is drawn
//! from a plain list read off the model, so the list is what it says and
//! nothing else. What the game named an object is a link to it, as in the
//! story: live on the window's own character, shown on another's.

use egui::RichText;
use hydra_model::GameState;
use hydra_ui::{RunLink, StyledRun};

use super::Clicked;
use super::described::{object_run, plain, say};
use crate::theme::{self, T};

/// One spell as the spellbook lists it: number, name, circle, and the
/// game's link to it.
pub(super) type Spell<'a> = (u32, &'a str, Option<&'a str>, Option<RunLink>);

/// The spells the game lists for the character: number, name, circle;
/// each name the game's link to it, live on the `own` character's.
pub(super) fn spellbook(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    own: bool,
) -> Option<Clicked> {
    let Some(state) = state else {
        ui.weak("Spells unknown");
        return None;
    };
    let spells: Vec<Spell<'_>> = state
        .known_spells
        .iter()
        .map(|(number, spell)| {
            (
                number,
                spell.name.as_str(),
                spell.circle.as_deref(),
                RunLink::of(&spell.link),
            )
        })
        .collect();
    spells_listed(ui, &spells, own)
}

/// `spells` under their circles, as the game's Spells window lists them;
/// each name its link, live when `own`.
pub(super) fn spells_listed(ui: &mut egui::Ui, spells: &[Spell<'_>], own: bool) -> Option<Clicked> {
    if spells.is_empty() {
        ui.weak("No spells listed");
        return None;
    }
    let mut circle = None;
    let mut clicked = None;
    for (number, name, this, link) in spells {
        if *this != circle {
            circle = *this;
            if let Some(circle) = circle {
                ui.label(RichText::new(circle.to_uppercase()).small().weak());
            }
        }
        let runs = [
            plain(&format!("{number} ")),
            StyledRun {
                text: (*name).to_owned(),
                link: link.clone(),
                ..StyledRun::default()
            },
        ];
        clicked = clicked.or(say(ui, &runs, own));
    }
    clicked
}

/// One object as a list holds it: its words, its id and its noun.
pub(super) type Named<'a> = (&'a str, &'a str, &'a str);

/// What the character keeps in reserve, numbered R1, R2, and on, each a
/// link to it on the `own` character's.
pub(super) fn reserve(ui: &mut egui::Ui, state: Option<&GameState>, own: bool) -> Option<Clicked> {
    let items: Option<Vec<Named<'_>>> = state.and_then(|state| {
        state.reserve.items().map(|items| {
            items
                .iter()
                .map(|item| (item.text.as_str(), item.id.as_str(), item.noun.as_str()))
                .collect()
        })
    });
    reserved(ui, items.as_deref(), own)
}

/// `items` numbered from R1; `None` until the game has listed the reserve.
pub(super) fn reserved(
    ui: &mut egui::Ui,
    items: Option<&[Named<'_>]>,
    own: bool,
) -> Option<Clicked> {
    match items {
        None => {
            ui.weak("Reserve unknown");
        }
        Some([]) => {
            ui.weak("Nothing in reserve");
        }
        Some(items) => {
            let object = theme::color(ui.ctx(), T::Object);
            let mut clicked = None;
            for (at, (words, id, noun)) in items.iter().enumerate() {
                let runs = [
                    plain(&format!("R{}: ", at + 1)),
                    object_run(words, (id, noun), object),
                ];
                clicked = clicked.or(say(ui, &runs, own));
            }
            return clicked;
        }
    }
    None
}

/// One container as the widget lists it: its title, the id an object
/// carried onto it goes into, and what it holds.
pub(super) type Listed<'a> = (String, String, Vec<Named<'a>>);

/// Every container the game has shown, each with what it holds; an object
/// carried and let go on one goes into it, `_drag #<item> #<container>`,
/// and on one of its items, into that. On the window's `own` character's,
/// each item is a link to it, and carried from it with the drag key held
/// (`carry.rs`).
pub(super) fn containers(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    own: bool,
) -> Option<Clicked> {
    let Some(state) = state else {
        ui.weak("Containers unknown");
        return None;
    };
    let containers: Vec<Listed<'_>> = state
        .inventory
        .containers()
        .map(|(id, container)| {
            (
                container.title.clone().unwrap_or_else(|| id.to_owned()),
                // The container object's id, which the window's is not
                // always: `stow` is a name (`Container::target`).
                container.target.clone().unwrap_or_else(|| id.to_owned()),
                container
                    .items
                    .iter()
                    .map(|item| (item.text.as_str(), item.id.as_str(), item.noun.as_str()))
                    .collect(),
            )
        })
        .collect();
    containers_listed(ui, &containers, own)
}

/// `containers`, each a heading that opens to what it holds; what is
/// carried and let go on one, or on an item in it, put into it; on the
/// `own` character's, each item a link to it, and carried from it.
pub(super) fn containers_listed(
    ui: &mut egui::Ui,
    containers: &[Listed<'_>],
    own: bool,
) -> Option<Clicked> {
    if containers.is_empty() {
        ui.weak("No container seen yet");
        return None;
    }
    let mut put = None;
    for (title, target, items) in containers {
        let shown = egui::CollapsingHeader::new(format!("{title} ({})", items.len()))
            .id_salt(("container", title))
            .default_open(false)
            .show(ui, |ui| {
                if items.is_empty() {
                    ui.weak("empty");
                }
                let object = theme::color(ui.ctx(), T::Object);
                for (words, item, noun) in items {
                    // A link: a click is the object's, and with the drag key
                    // held it is carried, and what is let go on it goes in.
                    let runs: [StyledRun; 1] = [object_run(words, (item, noun), object)];
                    // Asked for even after a click, so every item is drawn.
                    put = put.take().or(say(ui, &runs, own));
                }
            });
        let onto = format!("#{target}");
        put = put.or_else(|| {
            crate::carry::dropped(&shown.header_response, &onto, Some(target))
                .or_else(|| {
                    shown
                        .body_response
                        .as_ref()
                        .and_then(|body| crate::carry::dropped(body, &onto, Some(target)))
                })
                .map(Clicked::Quietly)
        });
    }
    put
}
