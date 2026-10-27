//! The editor's *Pins*: every token by its group, each as it comes out of
//! the harmony, pinned to a colour of the player's own with a click, and
//! for a free token the other hues it could take. A kind of line -- a
//! creature's death, its spell coming -- can also be *None*: drawn as the
//! story's own text, as if it had no colour.
//!
//! Under a kind of line named one by one -- a flare, a status on the
//! character -- each of its names can take a colour of its own over the
//! kind's, or *None*: the names the combat reader's tables have, and any
//! the theme colours that they no longer have.

use hydra_ui::combat_line;
use hydra_ui::theme::{Group, Palette, Recipe, Role, Token, hue_variants};

/// The groups in the order shown, each with what to call it.
const GROUPS: [(Group, &str); 9] = [
    (Group::Surfaces, "Surfaces and text"),
    (Group::Text, "The story and the room"),
    (Group::Channels, "Channels"),
    (Group::Vitals, "Vitals"),
    (Group::Status, "Status"),
    (Group::Injuries, "Injuries"),
    (Group::Map, "The map"),
    (Group::Marks, "The map's marks"),
    (Group::Chrome, "Chrome"),
];

/// Draw every token's row into `ui`: its colour in `palette` now, its pin
/// in `recipe` made, moved or taken off.
pub(super) fn show(ui: &mut egui::Ui, recipe: &mut Recipe, palette: &Palette) {
    for (group, called) in GROUPS {
        egui::CollapsingHeader::new(called)
            .id_salt(("theme-group", called))
            .show(ui, |ui| {
                for token in Token::ALL.into_iter().filter(|t| t.group() == group) {
                    row(ui, recipe, palette, token);
                    if let Some((kind, _)) = combat_line::NAMED.iter().find(|(_, t)| *t == token) {
                        by_name(ui, recipe, palette, kind, token);
                    }
                }
            });
    }
}

/// One token's row: its name, its pin's switch, its colour, and its hues;
/// for a kind of line, *None* before them.
fn row(ui: &mut egui::Ui, recipe: &mut Recipe, palette: &Palette, token: Token) {
    ui.horizontal(|ui| {
        if token.may_be_plain() {
            // One plain until pinned starts at None: a colour of its own is
            // a pin, which unticking it gives.
            let unpinned = token.plain_unless_pinned() && !recipe.pins.contains_key(&token);
            let mut none = recipe.plain.contains(&token) || unpinned;
            if ui
                .checkbox(&mut none, "None")
                .on_hover_text("Drawn as the story's own text, with no colour of its own")
                .changed()
            {
                if none {
                    recipe.plain.insert(token);
                    recipe.pins.remove(&token);
                } else {
                    recipe.plain.remove(&token);
                    // Started at the theme's red, for something gone wrong.
                    if token.plain_unless_pinned() {
                        recipe.pins.insert(token, palette.get(Token::Wrong));
                    }
                }
            }
            if none {
                ui.label(token.name());
                return;
            }
        }
        let mut pinned = recipe.pins.contains_key(&token);
        if ui
            .checkbox(&mut pinned, "")
            .on_hover_text("Pinned: kept as written; the rest harmonise round it")
            .changed()
        {
            if pinned {
                recipe.pins.insert(token, palette.get(token));
            } else {
                recipe.pins.remove(&token);
            }
        }
        let mut rgb = recipe
            .pins
            .get(&token)
            .copied()
            .unwrap_or(palette.get(token));
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            recipe.pins.insert(token, rgb);
        }
        ui.label(token.name());
        if let Role::Free { .. } = token.role() {
            for hue in hue_variants(token, recipe).into_iter().skip(1).take(6) {
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::click());
                ui.painter().rect_filled(rect, 2.0, crate::theme::rgb(hue));
                if response
                    .on_hover_text(format!(
                        "Pin {} to {}",
                        token.name(),
                        hydra_ui::theme::hex(hue)
                    ))
                    .clicked()
                {
                    recipe.pins.insert(token, hue);
                }
            }
        }
    });
}

/// The names of `kind`, a kind of line named one by one and coloured as
/// `token`: those the theme colours first, then the rest, narrowed by a
/// filter.
fn by_name(ui: &mut egui::Ui, recipe: &mut Recipe, palette: &Palette, kind: &str, token: Token) {
    let prefix = format!("{kind}:");
    let own: Vec<String> = recipe
        .names
        .keys()
        .filter_map(|preset| preset.strip_prefix(&prefix))
        .map(str::to_owned)
        .collect();
    let called = if kind == combat_line::FLARE {
        "flare"
    } else {
        "status on you"
    };
    egui::CollapsingHeader::new(format!("Each {called} by name ({} coloured)", own.len()))
        .id_salt(("theme-names", kind))
        .show(ui, |ui| {
            let id = egui::Id::new(("theme-names-filter", kind));
            let mut filter: String = ui.data(|data| data.get_temp(id)).unwrap_or_default();
            ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Filter"));
            ui.data_mut(|data| data.insert_temp(id, filter.clone()));
            let filter = filter.trim().to_lowercase();
            let known = combat_line::names(kind);
            let rest = known.iter().filter(|name| !own.iter().any(|o| o == *name));
            let listed: Vec<&str> = own
                .iter()
                .map(String::as_str)
                .chain(rest.copied())
                .filter(|name| name.contains(&filter))
                .collect();
            egui::ScrollArea::vertical()
                .id_salt(("theme-names-list", kind))
                .max_height(240.0)
                .show(ui, |ui| {
                    for name in listed {
                        name_row(
                            ui,
                            recipe,
                            palette,
                            (kind, name),
                            token,
                            known.contains(&name),
                        );
                    }
                });
        });
}

/// One name's row: *None*, its own colour's switch, its colour -- its own,
/// else its kind's -- and the name; one the tables do not have is said so.
fn name_row(
    ui: &mut egui::Ui,
    recipe: &mut Recipe,
    palette: &Palette,
    (kind, name): (&str, &str),
    token: Token,
    known: bool,
) {
    let preset = format!("{kind}:{name}");
    ui.horizontal(|ui| {
        let own = recipe.names.get(&preset).copied();
        let mut none = own == Some(None);
        if ui
            .checkbox(&mut none, "None")
            .on_hover_text("Drawn as the story's own text, with no colour of its own")
            .changed()
        {
            if none {
                recipe.names.insert(preset.clone(), None);
            } else {
                recipe.names.remove(&preset);
            }
        }
        let label = |ui: &mut egui::Ui| {
            let label = ui.label(name);
            if !known {
                label.on_hover_text("Not a name the combat reader has now: kept as the theme says");
            }
        };
        if none {
            label(ui);
            return;
        }
        let shown = palette.named(&preset).unwrap_or(palette.get(token));
        let mut set = matches!(own, Some(Some(_)));
        if ui
            .checkbox(&mut set, "")
            .on_hover_text("A colour of its own; unticked, its kind's")
            .changed()
        {
            if set {
                recipe.names.insert(preset.clone(), Some(shown));
            } else {
                recipe.names.remove(&preset);
            }
        }
        let mut rgb = shown;
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            recipe.names.insert(preset.clone(), Some(rgb));
        }
        label(ui);
    });
}

#[cfg(test)]
mod tests {
    use egui::accesskit::Role as Access;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use hydra_ui::theme::generate;

    use super::*;

    /// The flares by name: a filter narrows them to the names holding it,
    /// *None* leaves one plain, and *None* again gives it back its kind's
    /// colour.
    #[test]
    fn a_flare_is_coloured_by_its_name() {
        let mut harness = Harness::new_ui_state(
            |ui, recipe: &mut Recipe| {
                let palette = generate(recipe);
                by_name(ui, recipe, &palette, combat_line::FLARE, Token::Flare);
            },
            Recipe::default(),
        );
        harness
            .get_by_label("Each flare by name (0 coloured)")
            .click();
        harness.run();
        harness.get_by_role(Access::TextInput).click();
        harness.run();
        harness.get_by_role(Access::TextInput).type_text("acid");
        harness.run();
        assert!(harness.query_by_label("acid").is_some());
        assert!(harness.query_by_label("minoracid904_melt").is_some());
        assert!(harness.query_by_label("fire").is_none(), "filtered out");

        let first_none = |harness: &Harness<'_, Recipe>| {
            harness
                .get_all_by_label("None")
                .next()
                .expect("a None")
                .click();
        };
        first_none(&harness);
        harness.run();
        assert_eq!(harness.state().names.get("flare:acid"), Some(&None));
        assert!(
            harness
                .query_by_label("Each flare by name (1 coloured)")
                .is_some()
        );
        first_none(&harness);
        harness.run();
        assert!(harness.state().names.is_empty());
    }
}
