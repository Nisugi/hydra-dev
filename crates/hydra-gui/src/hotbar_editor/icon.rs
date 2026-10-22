//! The editor's icon fields: what an icon shows -- a sheet's cell, picked
//! from the sheet drawn as its cells, or an image from the icons folder --
//! drawn grey or not, and its border; and the Icons page: the icons
//! folder's sheets and images, a new one copied in.

use std::path::PathBuf;

use hydra_ui::hotbar::{Art, GradientDir, Icon, Sheets};

/// The icons folder as the editor offers it: its sheets, and its images.
#[derive(Clone, Debug, Default)]
pub(crate) struct Folder {
    pub(crate) dir: PathBuf,
    pub(crate) sheets: Sheets,
    /// The images in it, by file name, the sheets' among them.
    pub(crate) images: Vec<String>,
}

impl Folder {
    /// The icons folder `dir` with `sheets`, its images read.
    pub(crate) fn read(dir: PathBuf, sheets: Sheets) -> Self {
        let mut images: Vec<String> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.to_ascii_lowercase().ends_with(".png"))
            .collect();
        images.sort();
        Self {
            dir,
            sheets,
            images,
        }
    }
}

/// A sheet or an image to copy into the icons folder, as the form has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Adding {
    /// The file, anywhere.
    pub(crate) file: String,
    /// The sheet's name; none for an image of its own.
    pub(crate) sheet: String,
    /// The sheet's cells' edge, in pixels.
    pub(crate) cell: u32,
}

/// What an icon shows, as the form chooses.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    None,
    Cell,
    Image,
}

/// `icon` edited in `ui`: what it shows ([`source_ui`]), and how it is
/// drawn over that ([`look_ui`]). `salt` keeps two apart.
pub(crate) fn icon_ui(ui: &mut egui::Ui, icon: &mut Option<Icon>, folder: &Folder, salt: &str) {
    ui.push_id(("hotbar-icon", salt), |ui| {
        source(ui, icon, folder);
        if let Some(icon) = icon {
            look(ui, icon);
        }
    });
}

/// What `icon` shows, edited in `ui`: none, a sheet's cell, or an image.
/// `salt` keeps two apart.
pub(crate) fn source_ui(ui: &mut egui::Ui, icon: &mut Option<Icon>, folder: &Folder, salt: &str) {
    ui.push_id(("hotbar-icon", salt), |ui| source(ui, icon, folder));
}

/// How `icon` is drawn over its picture, edited in `ui`: grey, and its
/// border. `salt` keeps two apart.
pub(crate) fn look_ui(ui: &mut egui::Ui, icon: &mut Icon, salt: &str) {
    ui.push_id(("hotbar-icon-look", salt), |ui| look(ui, icon));
}

/// [`source_ui`]'s fields.
fn source(ui: &mut egui::Ui, icon: &mut Option<Icon>, folder: &Folder) {
    let kind = match icon.as_ref().map(|icon| &icon.art) {
        None | Some(Art::None) => Kind::None,
        Some(Art::Cell { .. }) => Kind::Cell,
        Some(Art::Image(_)) => Kind::Image,
    };
    let mut chose = kind;
    ui.horizontal(|ui| {
        ui.radio_value(&mut chose, Kind::None, "none");
        ui.radio_value(&mut chose, Kind::Cell, "a sheet's cell");
        ui.radio_value(&mut chose, Kind::Image, "an image");
    });
    if chose != kind {
        let art = match chose {
            Kind::None => None,
            Kind::Cell => Some(Art::Cell {
                sheet: folder
                    .sheets
                    .sheets
                    .keys()
                    .next()
                    .cloned()
                    .unwrap_or_default(),
                cell: 1,
            }),
            Kind::Image => Some(Art::Image(
                folder.images.first().cloned().unwrap_or_default(),
            )),
        };
        *icon = art.map(|art| match icon.take() {
            Some(mut kept) => {
                kept.art = art;
                kept
            }
            None => Icon::of(art),
        });
    }
    let Some(icon) = icon else {
        return;
    };
    match &mut icon.art {
        Art::Cell { sheet, cell } => cell_ui(ui, (sheet, cell), folder),
        Art::Image(path) => image_ui(ui, path, folder),
        Art::None => {}
    }
}

/// [`look_ui`]'s fields.
fn look(ui: &mut egui::Ui, icon: &mut Icon) {
    ui.horizontal(|ui| {
        ui.checkbox(&mut icon.grayscale, "grey");
        ui.label("border");
        super::button::colour_ui(ui, &mut icon.border);
        if icon.border.is_some() {
            let mut width = icon.border_width.unwrap_or(2);
            ui.add(egui::DragValue::new(&mut width).range(1..=10).suffix(" px"));
            icon.border_width = (width != 2).then_some(width);
            ui.label("to");
            super::button::colour_ui(ui, &mut icon.border_end);
            if icon.border_end.is_some() {
                egui::ComboBox::from_id_salt("hotbar-border-dir")
                    .selected_text(dir_name(icon.border_dir))
                    .show_ui(ui, |ui| {
                        for dir in [
                            GradientDir::Horizontal,
                            GradientDir::Vertical,
                            GradientDir::DiagonalDown,
                            GradientDir::DiagonalUp,
                            GradientDir::Radial,
                            GradientDir::Square,
                        ] {
                            ui.selectable_value(&mut icon.border_dir, dir, dir_name(dir));
                        }
                    });
            }
        }
    });
}

const fn dir_name(dir: GradientDir) -> &'static str {
    match dir {
        GradientDir::Horizontal => "across",
        GradientDir::Vertical => "down",
        GradientDir::DiagonalDown => "top left to bottom right",
        GradientDir::DiagonalUp => "bottom left to top right",
        GradientDir::Radial => "middle out",
        GradientDir::Square => "middle out, square",
    }
}

/// A sheet's cell: the sheet, and the cell, picked from the sheet drawn.
fn cell_ui(ui: &mut egui::Ui, (sheet, cell): (&mut String, &mut u32), folder: &Folder) {
    ui.horizontal(|ui| {
        if folder.sheets.sheets.is_empty() {
            ui.weak("No sheets yet: add one on the Icons page.");
            if ui.button("Icons page").clicked() {
                crate::editors_menu::ask_editor(ui.ctx(), crate::editors_menu::Editor::Icons);
            }
            return;
        }
        egui::ComboBox::from_id_salt("hotbar-sheet")
            .selected_text(sheet.as_str())
            .show_ui(ui, |ui| {
                for name in folder.sheets.sheets.keys() {
                    ui.selectable_value(sheet, name.clone(), name);
                }
            });
        ui.add(egui::DragValue::new(cell).range(1..=9999).prefix("cell "));
        let Some(found) = folder.sheets.sheets.get(sheet.as_str()) else {
            ui.colored_label(ui.visuals().warn_fg_color, "icons.toml names no such sheet");
            return;
        };
        let file = folder.dir.join(&found.path).to_string_lossy().into_owned();
        let edge = found.cell();
        ui.menu_button("pick", |ui| {
            let Some(texture) = crate::pictures::picture(ui.ctx(), &file) else {
                ui.weak(format!("{file} does not load"));
                return;
            };
            let [width, height] = texture.size();
            let size = (
                u32::try_from(width).unwrap_or(0),
                u32::try_from(height).unwrap_or(0),
            );
            let across = (size.0 / edge.max(1)).max(1);
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    egui::Grid::new("hotbar-sheet-cells").show(ui, |ui| {
                        let mut at = 1;
                        while let Some([left, top, right, bottom]) =
                            hydra_ui::hotbar::cell_in(at, edge, size)
                        {
                            let uv = egui::Rect::from_min_max(
                                egui::pos2(left, top),
                                egui::pos2(right, bottom),
                            );
                            let picture =
                                egui::Image::new((texture.id(), egui::vec2(32.0, 32.0))).uv(uv);
                            if ui
                                .add(egui::Button::image(picture).selected(at == *cell))
                                .on_hover_text(format!("cell {at}"))
                                .clicked()
                            {
                                *cell = at;
                                ui.close();
                            }
                            if at % across == 0 {
                                ui.end_row();
                            }
                            at += 1;
                        }
                    });
                });
        });
    });
}

/// An image: a file in the icons folder, picked, or a path to one anywhere.
fn image_ui(ui: &mut egui::Ui, path: &mut String, folder: &Folder) {
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(path)
                .hint_text("a file in the icons folder, or a path")
                .desired_width(220.0),
        );
        if !folder.images.is_empty() {
            ui.menu_button("pick", |ui| {
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .show(ui, |ui| {
                        for name in &folder.images {
                            let file = folder.dir.join(name).to_string_lossy().into_owned();
                            ui.horizontal(|ui| {
                                if let Some(texture) = crate::pictures::picture(ui.ctx(), &file) {
                                    ui.add(egui::Image::new((
                                        texture.id(),
                                        egui::vec2(24.0, 24.0),
                                    )));
                                }
                                if ui.button(name).clicked() {
                                    name.clone_into(path);
                                    ui.close();
                                }
                            });
                        }
                    });
            });
        }
    });
}

/// The icons folder, the Icons page: its sheets, and a sheet or an image
/// copied in. A file to copy in, when asked.
pub(super) fn folder_ui(ui: &mut egui::Ui, folder: &Folder, adding: &mut Adding) -> Option<Adding> {
    let mut asked = None;
    ui.vertical(|ui| {
        ui.label(
            "Pictures for hotbar buttons and indicators. A sheet is one picture cut into              square cells, each an icon; any other PNG here is an icon whole.",
        );
        ui.weak(format!(
            "Kept in {}: icons.toml names the sheets.",
            folder.dir.display()
        ));
        ui.add_space(6.0);
        ui.strong("Sheets");
        if folder.sheets.sheets.is_empty() {
            ui.weak("None yet.");
        }
        for (name, sheet) in &folder.sheets.sheets {
            ui.label(format!(
                "{name}: {} in cells of {} px",
                sheet.path,
                sheet.cell()
            ));
        }
        ui.add_space(6.0);
        ui.strong("Copy one in");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut adding.file)
                        .hint_text("a PNG file to copy in")
                        .desired_width(260.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut adding.sheet)
                        .hint_text("its sheet's name; none for one image")
                        .desired_width(200.0),
                );
                if !adding.sheet.trim().is_empty() {
                    if adding.cell == 0 {
                        adding.cell = hydra_ui::hotbar::CELL;
                    }
                    ui.add(
                        egui::DragValue::new(&mut adding.cell)
                            .range(4..=1024)
                            .suffix(" px cells"),
                    );
                }
                if ui
                    .add_enabled(!adding.file.trim().is_empty(), egui::Button::new("Copy in"))
                    .clicked()
                {
                    asked = Some(adding.clone());
                }
            });
        });
    asked
}
