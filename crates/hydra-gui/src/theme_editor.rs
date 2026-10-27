//! The theme editor: Settings' *Themes* page, where a theme is made.
//! Generate first: a seed and a background, a
//! scheme, the dials, and the whole palette shown as it comes out with a
//! sample of story text; then each token with its pin; then the shape and
//! the type.
//! *Wear while editing* puts the draft on every window as it changes,
//! while the page shows.
//! *Save* writes the theme to the `themes` folder, holding only what
//! differs from its base; a built-in is never written over.
//!
//! A theme's shape and type are tried here rather than by editing a TOML
//! file.
//!
//! The editor holds the draft whole, resolved: the recipe with its pins,
//! the shape and the type, over the base it names. What is saved is the difference
//! ([`Editor::draft`]), so a file says only what it changes.

use hydra_ui::theme::{
    Outfit, Recipe, RecipeFile, Shape, ShapeFile, Theme, Themes, Type, TypeFile,
};

pub(crate) use typeface::Names;

mod frame;
mod generate;
pub(crate) mod packs;
mod pins;
mod preview;
mod prompt;
mod shape;
#[cfg(test)]
pub(crate) mod tests;
mod typeface;

/// What the editor asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asked {
    /// Write this theme to the themes folder.
    Save(Theme),
    /// Wear this outfit on every window while editing; `None`, Hydra's own
    /// again.
    Preview(Option<Outfit>),
    /// Import the preset colours of this Wrayth settings file or skin as a
    /// theme, called this unless it is empty.
    Import {
        /// The file.
        file: std::path::PathBuf,
        /// What to call it; empty, for the file.
        name: String,
    },
}

/// The theme editor.
#[derive(Debug)]
pub(crate) struct Editor {
    /// Whether it is showing.
    pub(crate) open: bool,
    /// The theme the draft began as, for the *Start from* choice.
    from: String,
    /// The draft's name.
    name: String,
    /// The theme the draft takes what it does not say from.
    base: Option<String>,
    /// The draft's recipe, whole, its own pins in it.
    recipe: Recipe,
    /// The draft's shape, whole.
    shape: Shape,
    /// The draft's type, whole.
    kind: Type,
    /// The frame the draft names, as its file says; kept through a save.
    frame: Option<String>,
    /// Whether the draft is worn on every window as it changes.
    wearing: bool,
    /// What the editor has to say: why a save did nothing, or that it did.
    notice: Option<String>,
    /// The outfit last sent to be worn, so it is sent again only when the
    /// draft changed.
    sent: Option<Outfit>,
    /// The Wrayth file to import, as typed or pasted.
    import_file: String,
    /// What to call the imported theme; empty, for the file.
    import_name: String,
    /// The character the Prompt section's Add takes, as typed.
    prompt_adding: String,
}

impl Default for Editor {
    /// A draft over Despana, named for it.
    fn default() -> Self {
        let mut editor = Self {
            open: false,
            from: Theme::DEFAULT.to_owned(),
            name: String::new(),
            base: None,
            recipe: Recipe::default(),
            shape: Shape::default(),
            kind: Type::default(),
            frame: None,
            wearing: false,
            notice: None,
            sent: None,
            import_file: String::new(),
            import_name: String::new(),
            prompt_adding: String::new(),
        };
        editor.start_from(&Themes::built_in(), Theme::DEFAULT);
        editor
    }
}

impl Editor {
    /// Open it; whether it was closed before.
    pub(crate) fn open(&mut self) -> bool {
        let was_closed = !self.open;
        self.open = true;
        was_closed
    }

    /// Begin a draft from the theme named `name`: a built-in becomes the
    /// base of a new theme named after it; a file's theme is edited as it
    /// is, over its own base.
    pub(crate) fn start_from(&mut self, themes: &Themes, name: &str) {
        let Some(theme) = themes.get(name) else {
            return;
        };
        let built_in = Themes::built_in().get(name).is_some();
        let (base, own_name) = if built_in {
            (Some(theme.name.clone()), format!("My {}", theme.name))
        } else {
            (theme.base.clone(), theme.name.clone())
        };
        let Ok((mut recipe, shape, kind)) = themes.resolve(name) else {
            return;
        };
        if built_in {
            // Its pins are the base's; the draft starts with none of its own.
            recipe.pins.clear();
            recipe.plain.clear();
            recipe.names.clear();
            recipe.prompt.clear();
        } else {
            recipe.pins = theme.pins.clone();
            recipe.plain.clone_from(&theme.plain);
            recipe.names.clone_from(&theme.names);
            recipe.prompt.clone_from(&theme.prompt);
        }
        self.from.clone_from(&theme.name);
        self.name = own_name;
        self.base = base;
        self.recipe = recipe;
        self.shape = shape;
        self.kind = kind;
        self.frame.clone_from(&theme.frame);
        self.notice = None;
        self.sent = None;
    }

    /// What is said under the top bar.
    pub(crate) fn said(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    /// The draft as a theme: over its base, saying only what differs.
    pub(crate) fn draft(&self, themes: &Themes) -> Theme {
        let (base_recipe, base_shape, base_kind) = self
            .base
            .as_deref()
            .and_then(|base| themes.resolve(base).ok())
            .unwrap_or_default();
        Theme {
            name: self.name.trim().to_owned(),
            base: self.base.clone(),
            recipe: RecipeFile::differing(&self.recipe, &base_recipe),
            pins: self.recipe.pins.clone(),
            plain: self.recipe.plain.clone(),
            names: self.recipe.names.clone(),
            prompt: self.recipe.prompt.clone(),
            shape: ShapeFile::differing(&self.shape, &base_shape),
            kind: TypeFile::differing(&self.kind, &base_kind),
            frame: self.frame.clone(),
        }
    }

    /// The draft worn: its palette, shape and type, over its base.
    ///
    /// # Errors
    ///
    /// The base cannot be resolved.
    pub(crate) fn outfit(&self, themes: &Themes) -> Result<Outfit, String> {
        let mut draft = self.draft(themes);
        if draft.name.is_empty() {
            "\u{1}draft".clone_into(&mut draft.name);
        }
        let name = draft.name.clone();
        let mut themes = themes.clone();
        themes.add(draft);
        themes.outfit(&name)
    }

    /// Draw the editor into `ui`; `names` are the fonts a theme may name.
    /// What it asks of the app.
    #[expect(
        clippy::too_many_lines,
        reason = "the editor in order: its top row, its sections, its preview, what it asks"
    )]
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, themes: &Themes, names: &Names) -> Vec<Asked> {
        let mut asked = Vec::new();
        let theme_names = themes.names();
        ui.horizontal(|ui| {
            ui.label("Start from");
            let mut from = self.from.clone();
            egui::ComboBox::from_id_salt("theme-from")
                .selected_text(&from)
                .show_ui(ui, |ui| {
                    for name in &theme_names {
                        ui.selectable_value(&mut from, name.clone(), name);
                    }
                });
            if from != self.from {
                self.start_from(themes, &from);
            }
            ui.separator();
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(160.0));
            ui.label("over");
            let shown = self.base.clone().unwrap_or_else(|| "nothing".to_owned());
            egui::ComboBox::from_id_salt("theme-base")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.base, None, "nothing");
                    for name in theme_names
                        .iter()
                        .filter(|n| !n.eq_ignore_ascii_case(&self.name))
                    {
                        ui.selectable_value(&mut self.base, Some(name.clone()), name);
                    }
                });
            ui.separator();
            if ui
                .checkbox(&mut self.wearing, "Wear while editing")
                .on_hover_text("Every window in the draft as it changes")
                .changed()
                && !self.wearing
            {
                self.sent = None;
                asked.push(Asked::Preview(None));
            }
            if ui.button("Save").clicked() {
                match self.savable(themes) {
                    Ok(theme) => asked.push(Asked::Save(theme)),
                    Err(why) => self.notice = Some(why),
                }
            }
        });
        if let Some(notice) = &self.notice {
            ui.label(notice.as_str());
        }
        ui.separator();
        let outfit = self.outfit(themes);
        let height = (ui.available_height() - 8.0).max(200.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(430.0);
                egui::ScrollArea::vertical()
                    .id_salt("theme-controls")
                    .max_height(height)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        egui::CollapsingHeader::new("How to")
                            .default_open(false)
                            .show(ui, how_to);
                        egui::CollapsingHeader::new("Generate")
                            .default_open(true)
                            .show(ui, |ui| {
                                generate::show(ui, &mut self.recipe, themes, &self.from);
                            });
                        if let Ok(outfit) = &outfit {
                            egui::CollapsingHeader::new("Pins")
                                .show(ui, |ui| pins::show(ui, &mut self.recipe, &outfit.palette));
                            egui::CollapsingHeader::new("Prompt").show(ui, |ui| {
                                prompt::show(
                                    ui,
                                    &mut self.recipe,
                                    &outfit.palette,
                                    &mut self.prompt_adding,
                                );
                            });
                        }
                        egui::CollapsingHeader::new("Shape")
                            .show(ui, |ui| shape::show(ui, &mut self.shape));
                        egui::CollapsingHeader::new("Frame")
                            .show(ui, |ui| frame::show(ui, &mut self.frame, &mut self.shape));
                        egui::CollapsingHeader::new("Type")
                            .show(ui, |ui| typeface::show(ui, &mut self.kind, names));
                        egui::CollapsingHeader::new("Import from Wrayth")
                            .show(ui, |ui| asked.extend(self.import(ui)));
                    });
            });
            ui.separator();
            ui.vertical(|ui| {
                egui::ScrollArea::vertical()
                    .id_salt("theme-preview")
                    .max_height(height)
                    .auto_shrink(false)
                    .show(ui, |ui| match &outfit {
                        Ok(outfit) => preview::show(ui, outfit),
                        Err(why) => {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                format!("Not worn: {why}"),
                            );
                        }
                    });
            });
        });
        if self.wearing
            && let Ok(outfit) = outfit
            && self.sent.as_ref() != Some(&outfit)
        {
            self.sent = Some(outfit.clone());
            asked.push(Asked::Preview(Some(outfit)));
        }
        asked
    }

    /// The *Import from Wrayth* section: a file and a name, and the button.
    fn import(&mut self, ui: &mut egui::Ui) -> Option<Asked> {
        ui.label(
            "A Wrayth skin (.skn) or settings file (.xml): its preset colours -- room names, \
             creatures, speech, whispers, thoughts, watching, links -- become a theme over Despana.",
        );
        egui::Grid::new("theme-import")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("File");
                ui.add(
                    egui::TextEdit::singleline(&mut self.import_file)
                        .hint_text(r"E:\Wrayth Skins\storm.skn")
                        .desired_width(300.0),
                );
                ui.end_row();
                ui.label("Name");
                ui.add(
                    egui::TextEdit::singleline(&mut self.import_name)
                        .hint_text("the file's")
                        .desired_width(160.0),
                );
                ui.end_row();
            });
        let file = self.import_file.trim().trim_matches('"');
        let clicked = ui
            .add_enabled(!file.is_empty(), egui::Button::new("Import"))
            .clicked();
        clicked.then(|| Asked::Import {
            file: std::path::PathBuf::from(file),
            name: self.import_name.trim().to_owned(),
        })
    }

    /// The draft as it would be saved, or why it cannot be: no name, a
    /// built-in's name, or a base that is itself.
    fn savable(&self, themes: &Themes) -> Result<Theme, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Give the theme a name first.".to_owned());
        }
        if Themes::built_in().get(name).is_some() {
            return Err(format!("{name} is built in; save it under another name."));
        }
        if self
            .base
            .as_deref()
            .is_some_and(|base| base.eq_ignore_ascii_case(name))
        {
            return Err("A theme cannot be its own base.".to_owned());
        }
        self.outfit(themes)?;
        Ok(self.draft(themes))
    }
}

/// What the editor does, and how to make a theme with it: a collapsible
/// *How to* section.
fn how_to(ui: &mut egui::Ui) {
    for (heading, lines) in HOW_TO {
        ui.strong(*heading);
        for line in *lines {
            ui.label(*line);
        }
        ui.add_space(4.0);
    }
}

/// The *How to*, a heading and its lines each.
const HOW_TO: &[(&str, &[&str])] = &[
    (
        "What a theme is",
        &[
            "Every colour Hydra draws has a name by what it means: health, a creature, speech, a link. A theme gives each one a colour, and gives windows, bars and buttons their shape.",
            "A theme is built over another, its base: it says only what it changes, and takes the rest from the base.",
        ],
    ),
    (
        "Start",
        &[
            "Start from: the theme to begin with. A built-in (Despana, Light) becomes the base of a new theme called My ...; a theme of your own is edited as it is.",
            "Name: what the theme is called. Over: its base, or nothing to build every colour from the generator alone.",
            "Wear while editing: every window in the draft as you change it. Turn it off, or close the editor, to go back.",
        ],
    ),
    (
        "Generate",
        &[
            "The generator makes every colour from two: the seed and the background.",
            "Seed: its hue sets the theme's colours; its lightness and strength set how bright they are. The swatches under it are seeds taken from the theme you started from.",
            "Background: what everything must read against. A light one makes a light theme.",
            "Scheme: how the colours spread round the colour wheel from the seed: close together, opposite, in threes.",
            "Spread: how far the scheme's colours sit from the seed's. Contrast: how readable every colour must be on the background (4.5 is the usual floor, 7 is high). Separation: how different two colours of one kind must be. Room plate: the room name's contrast on its plate.",
            "Colours that mean something by their hue keep it whatever the seed: health stays red, mana blue, a warning amber. The generator moves only their lightness.",
        ],
    ),
    (
        "Pins",
        &[
            "A pin keeps a colour exactly as you set it; the rest are generated round it. Tick a colour's box to pin it as it is now, or click its swatch to choose one.",
            "The small swatches beside a colour are other hues the generator could give it: a click pins it to one.",
            "Despana pins every colour, and a theme over it takes its pins: over Despana the generator's dials change nothing. Set over to nothing, or start from Light, and every colour you have not pinned is generated.",
            "A kind of line -- a creature's death, a fatal crit, a flare, a channel -- can be None: drawn as the story's own text. A fatal crit is None until you pin it a colour.",
        ],
    ),
    (
        "Shape",
        &[
            "Corners for each kind of thing, the edges, how roomy the controls are, the scrollbar, the shadows, the gap between a custom window's cells and the room inside each pane, how thick a bar may be (0 fills its pane), the title bars' height (0 is the usual), how buttons are drawn, and how a cell's tabs are drawn.",
        ],
    ),
    (
        "Type",
        &[
            "Three fonts: the UI's, for everything but the game's words; the story's, for the story, its streams and the room; and a fixed-width one, for tables and the log window. Each has its size.",
            "A font is one in the fonts folder of Hydra's data folder (a .ttf or .otf put there), or any font installed on the computer: open the list and type part of its name.",
            "Story line spacing adds room between the story's lines. Fallbacks are fonts tried in turn for a character the font lacks: a symbol, an accented letter.",
            "A kind of widget can have a font or size of its own: Thoughts smaller, the Room in another font. One widget can have its own too, on its page in Settings.",
            "A font chosen takes a moment to load the first time: the window redraws once it has.",
        ],
    ),
    (
        "Save and wear",
        &[
            "Save writes the theme to the themes folder in Hydra's data folder, saying only what differs from its base. A built-in is never written over: save under another name.",
            "To wear it, choose it on Settings, Window: Theme. A light one can be worn while the computer is in light mode.",
            "One character's window can wear a theme of its own, and an accent of its own over it: Settings, that character's Theme page, or .theme mine and .theme accent.",
        ],
    ),
    (
        "Import from Wrayth",
        &[
            "Paste the path of a Wrayth skin (.skn) or settings file (.xml) and press Import: its preset colours become a theme over Despana, named for the file unless you name it. A skin's pictures and fonts are not brought, only its colours.",
            "The same from the command line: .theme import <file> [as <name>].",
        ],
    ),
];
