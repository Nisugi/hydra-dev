//! The *Prompt* section: how each character of the game's prompt is drawn
//! -- `R` roundtime, `!` bleeding, `S` stunned, `H` hiding -- its colour and
//! its ground, over what the theme gives it; another character added.

use std::collections::BTreeMap;

use hydra_ui::theme::{Palette, PromptLook, Recipe, Rgb};

/// The characters the editor offers before any is added: the ones the
/// game's prompt shows most.
const OFFERED: [char; 5] = ['R', '!', 'S', 'H', '>'];

/// Draw the section over `recipe`, the draft's, `palette` what it wears now:
/// a row for each character offered or given a look, and a field to add one.
pub(super) fn show(ui: &mut egui::Ui, recipe: &mut Recipe, palette: &Palette, adding: &mut String) {
    ui.label(
        egui::RichText::new(
            "Each character of the game's prompt in a colour of its own, on a ground of its own. \
             One the theme gives none is drawn faint.",
        )
        .small()
        .weak(),
    );
    let mut characters: Vec<char> = OFFERED.to_vec();
    for character in palette.prompts().keys().chain(recipe.prompt.keys()) {
        if !characters.contains(character) {
            characters.push(*character);
        }
    }
    egui::Grid::new("theme-prompt")
        .num_columns(4)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            for character in characters {
                row(ui, &mut recipe.prompt, palette, character);
                ui.end_row();
            }
        });
    ui.horizontal(|ui| {
        ui.label("Another");
        ui.add(
            egui::TextEdit::singleline(adding)
                .desired_width(30.0)
                .char_limit(1),
        );
        let character = adding.trim().chars().next();
        if ui
            .add_enabled(character.is_some(), egui::Button::new("Add"))
            .on_hover_text("A character of the prompt to give a look of its own")
            .clicked()
            && let Some(character) = character
        {
            let look = palette.prompt(character).unwrap_or_default();
            recipe.prompt.insert(
                character,
                PromptLook {
                    fg: look.fg.or(Some(palette.get(hydra_ui::theme::Token::Text))),
                    bg: look.bg,
                },
            );
            adding.clear();
        }
    });
}

/// One character's row: the character as it is drawn, its colour, its
/// ground, and a way back to the theme's.
fn row(
    ui: &mut egui::Ui,
    own: &mut BTreeMap<char, PromptLook>,
    palette: &Palette,
    character: char,
) {
    let worn = own
        .get(&character)
        .copied()
        .or_else(|| palette.prompt(character))
        .unwrap_or_default();
    let faint = palette.get(hydra_ui::theme::Token::Muted);
    let mut sample = egui::RichText::new(character.to_string())
        .monospace()
        .strong()
        .color(color(worn.fg.unwrap_or(faint)));
    if let Some(bg) = worn.bg {
        sample = sample.background_color(color(bg));
    }
    ui.label(sample);
    // Its colour: picked, it is the theme's own from then.
    let mut fg = worn.fg.unwrap_or(faint);
    if ui
        .color_edit_button_srgb(&mut fg)
        .on_hover_text("Its colour")
        .changed()
    {
        own.entry(character).or_insert(worn).fg = Some(fg);
    }
    // Its ground: none until one is picked.
    ui.horizontal(|ui| {
        let mut grounded = worn.bg.is_some();
        if ui
            .checkbox(&mut grounded, "Ground")
            .on_hover_text("A ground of its own behind it")
            .changed()
        {
            own.entry(character).or_insert(worn).bg =
                grounded.then(|| palette.get(hydra_ui::theme::Token::Surface));
        }
        if let Some(mut bg) = worn.bg
            && ui.color_edit_button_srgb(&mut bg).changed()
        {
            own.entry(character).or_insert(worn).bg = Some(bg);
        }
    });
    let set_here = own.contains_key(&character);
    if ui
        .add_enabled(set_here, egui::Button::new("Theme's").small())
        .on_hover_text("Back to what the theme gives it")
        .clicked()
    {
        own.remove(&character);
    }
}

/// `rgb` as egui's colour.
fn color([r, g, b]: Rgb) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}
