//! The Travel widget: the names `.go2 save` keeps, to go to by a click, as
//! the minimap goes to a room (the author, 2026-10-03: *"a widget is ok to
//! add, but may not be used"*: most go by `.go2 <name>`).
//!
//! A click on a name shows the way there in a line (`.route2 <name>
//! --brief`), and the name whose rooms hold the goal shown is picked out; a
//! click on it walks (`.go2 <name>`). While a way is shown, where it goes
//! and how far, with Stop (`.go2 stop`) and Clear (`.route2 clear`). Its
//! clicks are the typed commands, with the character's own symbol.
//!
//! No Cena blueprint: Cena kept saved names in commands alone.

use std::sync::Arc;

use hydra_map::ShownRoute;
use hydra_travel::file::Targets;

use super::Clicked;

/// What a character's Travel widget shows.
#[derive(Clone, Debug, Default)]
pub(crate) struct TravelView {
    /// The names saved: everyone's, and the character's own over them.
    pub(crate) places: Arc<Targets>,
    /// The way travel shows, walked or not.
    pub(crate) route: Option<Arc<ShownRoute>>,
}

impl TravelView {
    /// Where the way shown goes, and its steps: none for a way of no step.
    fn goal(&self) -> Option<(u32, usize)> {
        let rooms = &self.route.as_deref()?.rooms;
        match rooms.as_slice() {
            [_, .., goal] => Some((*goal, rooms.len() - 1)),
            _ => None,
        }
    }
}

/// Draw `view` into `ui`, and what a click on it asked; `own` is false on
/// another character's window, which only shows.
pub(crate) fn travel(ui: &mut egui::Ui, view: Option<&TravelView>, own: bool) -> Option<Clicked> {
    let Some(view) = view else {
        ui.weak("A character's saved places show on its own window.");
        return None;
    };
    let mut clicked = None;
    let goal = view.goal();
    if let Some((goal, steps)) = goal {
        ui.horizontal(|ui| {
            ui.label(format!(
                "To {goal}: {steps} step{}",
                if steps == 1 { "" } else { "s" }
            ));
            if own && ui.small_button("Stop").clicked() {
                clicked = Some(Clicked::Command("go2 stop".to_owned()));
            }
            if own && ui.small_button("Clear").clicked() {
                clicked = Some(Clicked::Command("route2 clear".to_owned()));
            }
        });
        ui.separator();
    }
    if view.places.is_empty() {
        ui.weak("No places saved: .go2 save <name> names this room.");
        return clicked;
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (name, rooms) in view.places.iter() {
                let aimed = goal.is_some_and(|(goal, _)| rooms.contains(&goal));
                let rooms: Vec<String> = rooms.iter().map(u32::to_string).collect();
                let said = format!("{name}  ({})", rooms.join(", "));
                if !own {
                    ui.label(said);
                    continue;
                }
                let response = ui
                    .selectable_label(aimed, said)
                    .on_hover_text("Click to show the way; click it again to walk.");
                if response.clicked() {
                    clicked = Some(Clicked::Command(if aimed {
                        format!("go2 {name}")
                    } else {
                        format!("route2 {name} --brief")
                    }));
                }
            }
        });
    clicked
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::{Clicked, TravelView, travel};

    /// A den at 228 and the docks, at either of two rooms; the way shown
    /// going to `route`'s last room.
    fn view(route: Option<Vec<u32>>) -> TravelView {
        TravelView {
            places: Arc::new(
                [
                    ("den".to_owned(), vec![228]),
                    ("docks".to_owned(), vec![40, 41]),
                ]
                .into(),
            ),
            route: route.map(|rooms| Arc::new(hydra_map::ShownRoute { rooms })),
        }
    }

    /// What a click on the control labelled `label` asks of the widget
    /// showing `view`.
    fn click(view: TravelView, own: bool, label: &str) -> Option<Clicked> {
        let asked = Arc::new(Mutex::new(None));
        let out = Arc::clone(&asked);
        let mut harness = Harness::builder()
            .with_size((300.0, 200.0))
            .build_ui(move |ui| {
                if let Some(clicked) = travel(ui, Some(&view), own) {
                    *out.lock().expect("unpoisoned") = Some(clicked);
                }
            });
        harness.run();
        harness.get_by_label(label).click();
        harness.run();
        asked.lock().expect("unpoisoned").clone()
    }

    fn command(line: &str) -> Clicked {
        Clicked::Command(line.to_owned())
    }

    /// A name shows the way; the one whose rooms hold the goal walks; Stop
    /// and Clear while a way is shown.
    #[test]
    fn a_name_shows_the_way_and_again_walks_it() {
        assert_eq!(
            click(view(None), true, "den  (228)"),
            Some(command("route2 den --brief"))
        );
        let to_the_docks = || view(Some(vec![1, 2, 41]));
        assert_eq!(
            click(to_the_docks(), true, "docks  (40, 41)"),
            Some(command("go2 docks"))
        );
        assert_eq!(
            click(to_the_docks(), true, "den  (228)"),
            Some(command("route2 den --brief"))
        );
        assert_eq!(
            click(to_the_docks(), true, "Stop"),
            Some(command("go2 stop"))
        );
        assert_eq!(
            click(to_the_docks(), true, "Clear"),
            Some(command("route2 clear"))
        );
    }

    /// Another character's window only shows its places.
    #[test]
    fn another_characters_only_shows() {
        assert_eq!(click(view(None), false, "den  (228)"), None);
    }
}
