//! The Containers widget on the window's own character: the containers the
//! game has opened, arranged as the character chose (`hydra_board::
//! containers`) -- a section each, folded or open, or a tab each -- each
//! named by its label, with what the whole inventory said of it.
//!
//! A ⚙ menu at the top chooses list or tabs, whether a hidden container is
//! shown again when it is looked in, and shows a hidden one again. A ⋯ menu
//! on each container labels it, for the character or for every character,
//! hides it, or moves it up or down. What is carried and let go on a
//! container, or on one of its items, goes into it.

use hydra_board::containers::{Arranged, Change, Containers, Detail, Layout, SharedLabels};
use hydra_model::GameState;
use hydra_ui::StyledRun;

use super::Clicked;
use super::described::{rgb_of, say};
use crate::theme::{self, T};

/// The window's character's choices for its containers, and the labels kept
/// for every character, as its Containers widget is given them.
#[derive(Clone, Debug, Default)]
pub(crate) struct ContainersShown {
    /// The character, whose hidden containers are watched apart.
    pub(crate) who: String,
    /// Its choices.
    pub(crate) choices: Containers,
    /// The labels kept for every character.
    pub(crate) shared: SharedLabels,
}

/// A change the widget asks of the containers' choices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Contained {
    /// One of the character's own.
    Own(Change),
    /// A label for every character, by full name; `None` for none.
    Shared(String, Option<String>),
}

/// The change `change` to the character's own choices, as the widget asks.
fn own(change: Change) -> Clicked {
    Clicked::Containers(Contained::Own(change))
}

/// Draw the containers as `shown` arranges them; what was asked: a link, a
/// put, or a change to the choices.
pub(super) fn containers(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    shown: &ContainersShown,
    id: egui::Id,
) -> Option<Clicked> {
    let Some(state) = state else {
        ui.weak("Containers unknown");
        return None;
    };
    let (arranged, unhide) = shown.choices.arrange(&shown.who, state, &shown.shared);
    // Looked in since it was hidden: shown, and kept so.
    if let Some(name) = unhide.into_iter().next() {
        return Some(own(Change::Unhide(name)));
    }
    let mut clicked = settings(ui, &shown.choices);
    if arranged.is_empty() {
        ui.weak("No container seen yet");
        return clicked;
    }
    let names: Vec<String> = arranged.iter().map(|each| each.name.clone()).collect();
    match shown.choices.layout {
        Layout::List => {
            for each in &arranged {
                clicked = section(ui, each, &names, id).or(clicked);
            }
        }
        Layout::Tabs => clicked = tabs(ui, &arranged, &names, id).or(clicked),
    }
    clicked
}

/// The ⚙ menu: list or tabs, show-on-look, and the hidden containers.
fn settings(ui: &mut egui::Ui, choices: &Containers) -> Option<Clicked> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.menu_button("⚙", |ui| {
            for (layout, words) in [(Layout::List, "A list"), (Layout::Tabs, "Tabs")] {
                if ui.radio(choices.layout == layout, words).clicked() {
                    clicked = Some(own(Change::Layout(layout)));
                    ui.close();
                }
            }
            ui.separator();
            let mut on = choices.show_on_look;
            if ui
                .checkbox(&mut on, "Show container window on look")
                .on_hover_text("A hidden container is shown again when you look in it")
                .changed()
            {
                clicked = Some(own(Change::ShowOnLook(on)));
            }
            if !choices.hidden.is_empty() {
                ui.separator();
                ui.weak("Hidden");
                for name in &choices.hidden {
                    if ui.button(format!("Show {name}")).clicked() {
                        clicked = Some(own(Change::Unhide(name.clone())));
                        ui.close();
                    }
                }
            }
        });
    });
    clicked
}

/// A container's header words after its name: how many it holds, and what
/// the whole inventory said of it.
fn counted(each: &Arranged<'_>) -> String {
    let mut words = format!("({})", each.items.len());
    if let Some(detail) = each.detail {
        words.push_str(&detailed(detail));
    }
    words
}

/// What the whole inventory said of a container: ` 14/25 lb`, ` closed`.
fn detailed(detail: Detail) -> String {
    use std::fmt::Write as _;
    let mut words = String::new();
    // Writing to a `String` cannot fail.
    let _ = match (detail.held, detail.capacity) {
        (Some(held), Some(most)) => write!(words, " {held}/{} lb", most.pounds),
        (Some(held), None) => write!(words, " {held} lb"),
        _ => Ok(()),
    };
    if detail.closed {
        words.push_str(" closed");
    }
    words
}

/// The container's name, a link to it.
fn named(ui: &mut egui::Ui, each: &Arranged<'_>) -> Option<Clicked> {
    let object = theme::color(ui.ctx(), T::Object);
    let runs: [StyledRun; 1] = [hydra_ui::room::object_run(
        &each.shown,
        (&each.target, &each.noun),
        rgb_of(object),
    )];
    say(ui, &runs, true)
}

/// What the container holds, each a link to it; what was asked.
fn held(ui: &mut egui::Ui, each: &Arranged<'_>) -> Option<Clicked> {
    if each.items.is_empty() {
        ui.weak("empty");
        return None;
    }
    let object = theme::color(ui.ctx(), T::Object);
    let mut clicked = None;
    for item in each.items {
        let runs: [StyledRun; 1] = [hydra_ui::room::object_run(
            &item.text,
            (&item.id, &item.noun),
            rgb_of(object),
        )];
        // Asked for even after a click, so every item is drawn.
        clicked = clicked.take().or(say(ui, &runs, true));
    }
    clicked
}

/// What is carried and let go on `response` put into the container.
fn put(response: &egui::Response, each: &Arranged<'_>) -> Option<Clicked> {
    crate::carry::dropped(response, &format!("#{}", each.target), Some(&each.target))
        .map(Clicked::Quietly)
}

/// One container as a section: its arrow, which folds it, its name, its
/// count and detail, its ⋯ menu, and what it holds when open.
fn section(
    ui: &mut egui::Ui,
    each: &Arranged<'_>,
    names: &[String],
    id: egui::Id,
) -> Option<Clicked> {
    let mut clicked = None;
    let header = ui
        .horizontal(|ui| {
            let arrow = if each.folded { "▸" } else { "▾" };
            if ui.add(egui::Button::new(arrow).frame(false)).clicked() {
                clicked = Some(own(Change::Fold(each.name.clone(), !each.folded)));
            }
            clicked = clicked.take().or(named(ui, each));
            ui.weak(counted(each));
            clicked = clicked.take().or(menu(ui, each, names, id));
        })
        .response;
    clicked = clicked.or_else(|| put(&header, each));
    if !each.folded {
        let body = ui.indent(id.with(("held", &each.name)), |ui| held(ui, each));
        clicked = clicked.or(body.inner).or_else(|| put(&body.response, each));
    }
    clicked
}

/// The containers as tabs, the one picked showing what it holds.
fn tabs(
    ui: &mut egui::Ui,
    arranged: &[Arranged<'_>],
    names: &[String],
    id: egui::Id,
) -> Option<Clicked> {
    let key = id.with("containers-tab");
    let picked: Option<String> = ui.data(|data| data.get_temp(key));
    let picked = arranged
        .iter()
        .position(|each| Some(&each.name) == picked.as_ref())
        .unwrap_or(0);
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        for (at, each) in arranged.iter().enumerate() {
            let tab = ui.selectable_label(at == picked, &each.shown);
            if tab.clicked() {
                ui.data_mut(|data| data.insert_temp(key, each.name.clone()));
            }
            clicked = clicked.take().or_else(|| put(&tab, each));
        }
    });
    let Some(each) = arranged.get(picked) else {
        return clicked;
    };
    let header = ui
        .horizontal(|ui| {
            clicked = clicked.take().or(named(ui, each));
            ui.weak(counted(each));
            clicked = clicked.take().or(menu(ui, each, names, id));
        })
        .response;
    clicked = clicked.or_else(|| put(&header, each));
    let body = ui.vertical(|ui| held(ui, each));
    clicked.or(body.inner).or_else(|| put(&body.response, each))
}

/// The ⋯ menu of one container: its label, for the character or every
/// character; hide it; move it up or down.
fn menu(ui: &mut egui::Ui, each: &Arranged<'_>, names: &[String], id: egui::Id) -> Option<Clicked> {
    let mut clicked = None;
    ui.menu_button("⋯", |ui| {
        ui.label(&each.name);
        let key = id.with(("label", &each.name));
        let mut words: String = ui.data(|data| data.get_temp(key)).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label("Label");
            if ui.text_edit_singleline(&mut words).changed() {
                ui.data_mut(|data| data.insert_temp(key, words.clone()));
            }
        });
        let label = Some(words.trim().to_owned()).filter(|words| !words.is_empty());
        ui.horizontal(|ui| {
            if ui.button("For this character").clicked() {
                clicked = Some(own(Change::Label(each.name.clone(), label.clone())));
                ui.close();
            }
            if ui.button("For every character").clicked() {
                clicked = Some(Clicked::Containers(Contained::Shared(
                    each.name.clone(),
                    label.clone(),
                )));
                ui.close();
            }
        });
        ui.separator();
        if ui.button("Hide").clicked() {
            clicked = Some(own(Change::Hide(each.name.clone())));
            ui.close();
        }
        for (up, words) in [(true, "Move up"), (false, "Move down")] {
            if ui.button(words).clicked() {
                clicked = Some(own(Change::Move {
                    name: each.name.clone(),
                    shown: names.to_vec(),
                    up,
                }));
                ui.close();
            }
        }
    });
    clicked
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use hydra_board::containers::Change;
    use hydra_model::GameState;

    use super::{Contained, ContainersShown, containers};
    use crate::widget::Clicked;

    /// Two containers the game has opened, each holding a gem.
    fn opened() -> GameState {
        let mut parser = hydra_protocol::Parser::new();
        let mut state = GameState::default();
        for (id, title) in [("1", "Satchel"), ("2", "Pouch")] {
            for line in [
                format!("<container id='{id}' title=\"{title}\" target='#{id}'/>"),
                format!("<inv id='{id}'> a <a exist=\"{id}0\" noun=\"gem\">{title} gem</a></inv>"),
            ] {
                for frame in parser.parse_line(&line) {
                    state.apply(&frame);
                }
            }
        }
        state
    }

    /// A container is shown by its label, what it holds is listed, and its
    /// arrow asks for it folded.
    #[test]
    fn a_container_is_labelled_and_folds_by_its_arrow() {
        let state = opened();
        let mut shown = ContainersShown {
            who: "Tester".to_owned(),
            ..ContainersShown::default()
        };
        shown
            .choices
            .apply(Change::Label("Pouch".to_owned(), Some("Gems".to_owned())));
        let asked = Arc::new(Mutex::new(None));
        let heard = Arc::clone(&asked);
        let mut harness = Harness::builder()
            .with_size((300.0, 200.0))
            .build_ui(move |ui| {
                if let Some(clicked) = containers(ui, Some(&state), &shown, egui::Id::new("c")) {
                    *heard.lock().unwrap() = Some(clicked);
                }
            });
        harness.run();
        harness.get_by_label("Gems");
        harness.get_by_label("Satchel gem");
        harness.get_all_by_label("▾").next().unwrap().click();
        harness.run();
        let asked = asked.lock().unwrap().take();
        assert!(
            matches!(
                asked,
                Some(Clicked::Containers(Contained::Own(Change::Fold(_, true))))
            ),
            "{asked:?}"
        );
    }

    /// A folded container's items are not drawn.
    #[test]
    fn a_folded_container_hides_what_it_holds() {
        let state = opened();
        let mut shown = ContainersShown::default();
        shown.choices.apply(Change::Fold("Pouch".to_owned(), true));
        let mut harness = Harness::builder()
            .with_size((300.0, 200.0))
            .build_ui(move |ui| {
                let _ = containers(ui, Some(&state), &shown, egui::Id::new("c"));
            });
        harness.run();
        harness.get_by_label("Satchel gem");
        assert!(harness.query_by_label("Pouch gem").is_none());
    }
}
