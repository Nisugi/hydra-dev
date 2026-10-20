//! The *Controller* page's *Wheels* tab: a wheel picked, made or taken
//! out; the button that opens it, the stick that aims it and the angle its
//! first slice sits at; and its slices as a tree, each one's fields beside.
//!
//! The slices are changed in a copy, saved whole by *Save wheel* or put
//! back by *Undo changes*; the button, the stick and the angle are written
//! as they are changed. The portals wheel is made from the room as it
//! opens, so only its button, stick and angle are its own.

use super::file::Bound;
use super::names::BUTTONS;
use super::page::{ControllerView, PageAsked};
use super::wheel::{self, DEFAULT, MIN_SPAN, PORTALS, Slice};
use super::write::ControllerChange;
use egui::RichText;

/// A change to the tree, made once it is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Edit {
    /// The slice at the path picked.
    Pick(Vec<usize>),
    /// Moved one place earlier.
    Up(Vec<usize>),
    /// A slice added inside it: a folder made of a leaf.
    Inside(Vec<usize>),
    /// Taken out.
    Out(Vec<usize>),
}

/// The tab's state, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct WheelEditor {
    /// The wheel picked; none, the default.
    picked: Option<String>,
    /// Its slices as they are being changed.
    ring: Vec<Slice>,
    /// Its slices as the file had them when the copy was made.
    read: Option<Vec<Slice>>,
    /// The slice picked, by its path.
    selected: Vec<usize>,
    /// A new wheel's name, as it is typed.
    new_name: String,
    /// *Take this wheel out* was pressed once: the next takes it out.
    deleting: bool,
    /// The folder the designer shows, by its path; the top for none.
    level: Vec<usize>,
    /// The designer (`designer.rs`).
    designer: super::designer::Designer,
}

/// The slices of every wheel in effect: the file's over those beneath it.
fn wheels_of(view: &ControllerView<'_>) -> wheel::Wheels {
    let mut wheels = view
        .beneath
        .map(|beneath| beneath.wheels.clone())
        .unwrap_or_default();
    wheels.over(&view.file.wheels);
    wheels
}

/// The slice at `path` of `ring`.
fn at_mut<'a>(ring: &'a mut [Slice], path: &[usize]) -> Option<&'a mut Slice> {
    let (first, rest) = path.split_first()?;
    let slice = ring.get_mut(*first)?;
    if rest.is_empty() {
        Some(slice)
    } else {
        at_mut(&mut slice.slices, rest)
    }
}

/// The ring holding the slice at `path`.
fn holder_mut<'a>(ring: &'a mut Vec<Slice>, path: &[usize]) -> Option<&'a mut Vec<Slice>> {
    match path.split_last() {
        Some((_, [])) => Some(ring),
        Some((_, parent)) => at_mut(ring, parent).map(|parent| &mut parent.slices),
        None => None,
    }
}

impl WheelEditor {
    /// The wheel picked, by name.
    fn name(&self) -> &str {
        self.picked.as_deref().unwrap_or(DEFAULT)
    }

    /// Draw the tab over `view`: what it asks, when anything.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &ControllerView<'_>,
    ) -> Option<PageAsked> {
        let wheels = wheels_of(view);
        let mut asked = self.picker(ui, &wheels);
        let name = self.name().to_owned();
        let read = wheels.rings.get(&name).cloned();
        if self.read != read {
            self.ring = read.clone().unwrap_or_default();
            self.read = read;
            self.selected.clear();
        }
        asked = asked.or_else(|| meta(ui, &name, &wheels, view));
        ui.separator();
        if name == PORTALS {
            crate::form::hint(
                ui,
                "The portals wheel is made from the room's ways out as it opens.",
            );
            return asked;
        }
        let changed = self.read.as_deref().unwrap_or_default() != self.ring.as_slice();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(changed, egui::Button::new("Save wheel"))
                .clicked()
            {
                asked = Some(PageAsked::Change(ControllerChange::Wheel {
                    name: name.clone(),
                    ring: Some(self.ring.clone()),
                }));
            }
            if ui
                .add_enabled(changed, egui::Button::new("Undo changes"))
                .on_hover_text("Every change since the wheel was read, undone")
                .clicked()
            {
                self.ring = self.read.clone().unwrap_or_default();
                self.selected.clear();
            }
            if ui
                .button("Add a slice")
                .on_hover_text("A slice of the wheel: a command to aim at, or a folder of slices")
                .clicked()
            {
                self.ring.push(Slice {
                    label: "new".to_owned(),
                    ..Slice::default()
                });
                self.selected = vec![self.ring.len() - 1];
            }
        });
        for problem in problems(&name, &self.ring) {
            ui.colored_label(ui.visuals().warn_fg_color, problem);
        }
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_min_width(220.0);
                let mut edits = Vec::new();
                tree(ui, &self.ring, &mut Vec::new(), &self.selected, &mut edits);
                for edit in edits {
                    self.edit(edit);
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                if let Some(turned) = self.design(ui, &name, &wheels, view) {
                    asked = Some(turned);
                }
            });
        });
        crate::form::section(ui, "The slice");
        let in_folder = self.selected.len() > 1;
        match at_mut(&mut self.ring, &self.selected) {
            Some(slice) => fields(ui, slice, in_folder),
            None => {
                crate::form::hint(
                    ui,
                    "Pick a slice, in the tree or on the ring, to change it.",
                );
            }
        }
        asked
    }

    /// The designer over the level shown: where it is, its tools, and the
    /// ring; the wheel's first slice turned, when asked.
    fn design(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        wheels: &wheel::Wheels,
        view: &ControllerView<'_>,
    ) -> Option<PageAsked> {
        // The level follows the slice picked, and is a folder of the ring.
        if let Some((_, folder)) = self.selected.split_last() {
            folder.clone_into(&mut self.level);
        }
        while !self.level.is_empty()
            && super::designer::level_mut(&mut self.ring, &self.level)
                .is_none_or(|level| level.is_empty())
        {
            self.level.pop();
        }
        let tuning = view
            .file
            .tuning
            .clone()
            .or_else(|| view.beneath.and_then(|beneath| beneath.tuning.clone()))
            .unwrap_or_default();
        let meta = wheels.meta.get(name).cloned().unwrap_or_default();
        let start = meta.start.unwrap_or(0.0);
        let mut asked = None;
        ui.horizontal(|ui| {
            let mut trail = name.to_owned();
            let mut ring = self.ring.as_slice();
            for at in &self.level {
                let Some(folder) = ring.get(*at) else {
                    break;
                };
                trail.push_str(" > ");
                trail.push_str(&folder.label);
                ring = &folder.slices;
            }
            ui.label(RichText::new(trail).strong());
            if !self.level.is_empty()
                && ui
                    .small_button("Up")
                    .on_hover_text("Back out of this folder")
                    .clicked()
            {
                self.level.pop();
                self.selected.clone_from(&self.level);
            }
        });
        if let Some(turn) = self.designer.tools(ui, &mut self.ring, &self.level) {
            asked = Some(PageAsked::Change(ControllerChange::WheelMeta {
                name: name.to_owned(),
                stick: meta.stick.clone(),
                start: Some((start + turn).rem_euclid(360.0)).filter(|start| *start > 0.0),
            }));
        }
        let level: Vec<Slice> = super::designer::level_mut(&mut self.ring, &self.level)
            .map(|level| level.clone())
            .unwrap_or_default();
        if level.is_empty() {
            crate::form::hint(ui, "No slices yet: add one.");
            return asked;
        }
        // The ring shown turned as its own: the wheel's at the top, the
        // folder's inside one.
        let own = match self.level.split_last() {
            None => start,
            Some((at, above)) => super::designer::level_mut(&mut self.ring, above)
                .and_then(|ring| ring.get(*at))
                .and_then(|folder| folder.start)
                .unwrap_or(0.0),
        };
        let shown =
            super::designer::view_of(&level, !self.level.is_empty(), &tuning.back_slice, own);
        let aim_right = match meta.stick.as_deref() {
            Some("right") => true,
            Some("left") => false,
            _ => !tuning.walk_right,
        };
        let stick = view
            .sticks
            .map(|(left, right)| if aim_right { right } else { left });
        let picked = self
            .selected
            .split_last()
            .filter(|(_, folder)| *folder == self.level.as_slice())
            .map(|(at, _)| *at);
        let deadzone = tuning.timing().deadzone;
        let designed = self.designer.canvas(
            ui,
            (&mut self.ring, &self.level),
            (&shown, picked),
            (deadzone, stick, 300.0),
        );
        if let Some(at) = designed.picked {
            self.selected = self.level.clone();
            self.selected.push(at);
        }
        if let Some(at) = designed.into {
            self.level.push(at);
            self.selected.clone_from(&self.level);
        }
        if designed.up {
            self.level.pop();
            self.selected.clone_from(&self.level);
        }
        if stick.is_some() {
            ui.ctx().request_repaint();
        }
        asked
    }

    /// The wheel picked, a new one named, the picked one taken out.
    fn picker(&mut self, ui: &mut egui::Ui, wheels: &wheel::Wheels) -> Option<PageAsked> {
        let mut asked = None;
        let mut names: Vec<String> = std::iter::once(DEFAULT.to_owned())
            .chain(wheels.rings.keys().cloned())
            .chain(std::iter::once(PORTALS.to_owned()))
            .collect();
        names.dedup();
        names.sort_by_key(|name| (name != DEFAULT, name == PORTALS, name.clone()));
        names.dedup();
        ui.horizontal(|ui| {
            ui.label("Wheel");
            let mut picked = self.name().to_owned();
            egui::ComboBox::from_id_salt("controller-wheel")
                .selected_text(picked.clone())
                .show_ui(ui, |ui| {
                    for name in &names {
                        ui.selectable_value(&mut picked, name.clone(), name);
                    }
                })
                .response
                .on_hover_text("The wheel edited below");
            if picked != self.name() {
                self.picked = Some(picked);
                self.read = None;
                self.deleting = false;
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.new_name)
                    .hint_text("a new wheel's name")
                    .desired_width(140.0),
            )
            .on_hover_text("A new wheel's name, one word, made with New wheel");
            let new = self.new_name.trim().to_owned();
            let free = !new.is_empty() && !names.contains(&new) && !new.contains(['.', '"', ' ']);
            if ui
                .add_enabled(free, egui::Button::new("New wheel"))
                .on_hover_text("A name of one word, not portals")
                .clicked()
            {
                asked = Some(PageAsked::Change(ControllerChange::Wheel {
                    name: new.clone(),
                    ring: Some(vec![Slice {
                        label: "look".to_owned(),
                        command: "look".to_owned(),
                        ..Slice::default()
                    }]),
                }));
                self.picked = Some(new);
                self.read = None;
                self.new_name.clear();
            }
            let name = self.name().to_owned();
            if name != PORTALS && wheels.rings.contains_key(&name) {
                let label = if self.deleting {
                    "Take it out: press again"
                } else {
                    "Take this wheel out"
                };
                if ui
                    .button(label)
                    .on_hover_text("Pressed twice, the wheel and its slices are gone")
                    .clicked()
                {
                    if self.deleting {
                        asked = Some(PageAsked::Change(ControllerChange::Wheel {
                            name,
                            ring: None,
                        }));
                        self.picked = None;
                        self.read = None;
                    }
                    self.deleting = !self.deleting;
                }
            }
        });
        asked
    }

    /// `edit` made to the copy.
    fn edit(&mut self, edit: Edit) {
        if !matches!(edit, Edit::Pick(_)) {
            self.designer.keep(&self.ring);
        }
        match edit {
            Edit::Pick(path) => self.selected = path,
            Edit::Up(path) => {
                if let (Some(&at), Some(ring)) = (path.last(), holder_mut(&mut self.ring, &path))
                    && at > 0
                {
                    ring.swap(at, at - 1);
                    let mut moved = path;
                    if let Some(last) = moved.last_mut() {
                        *last = at - 1;
                    }
                    self.selected = moved;
                }
            }
            Edit::Inside(path) => {
                if let Some(slice) = at_mut(&mut self.ring, &path) {
                    slice.command.clear();
                    slice.slices.push(Slice {
                        label: "new".to_owned(),
                        ..Slice::default()
                    });
                    let mut inside = path;
                    inside.push(slice.slices.len() - 1);
                    self.selected = inside;
                }
            }
            Edit::Out(path) => {
                if let (Some(&at), Some(ring)) = (path.last(), holder_mut(&mut self.ring, &path))
                    && at < ring.len()
                {
                    ring.remove(at);
                    self.selected.clear();
                }
            }
        }
    }
}

/// The wheel's button, its stick and its first slice's angle, each written
/// as it is changed.
fn meta(
    ui: &mut egui::Ui,
    name: &str,
    wheels: &wheel::Wheels,
    view: &ControllerView<'_>,
) -> Option<PageAsked> {
    let mut asked = None;
    let opener = view
        .beneath
        .iter()
        .flat_map(|beneath| &beneath.binds)
        .chain(&view.file.binds)
        .filter(|(_, bound)| match bound {
            Bound::Wheel(None) => name == DEFAULT,
            Bound::Wheel(Some(opens)) => opens == name,
            _ => false,
        })
        .map(|(key, _)| key.clone())
        .next_back()
        .unwrap_or_default();
    let meta = wheels.meta.get(name).cloned().unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label("Opened by");
        let mut button = opener.clone();
        egui::ComboBox::from_id_salt("controller-wheel-button")
            .selected_text(
                if button.is_empty() {
                    "(none)"
                } else {
                    button.as_str()
                }
                .to_owned(),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut button, String::new(), "(none)");
                for choice in BUTTONS {
                    ui.selectable_value(&mut button, choice.to_owned(), choice);
                }
            })
            .response
            .on_hover_text("The controller button that opens this wheel");
        if button != opener {
            asked = Some(PageAsked::Change(ControllerChange::WheelButton {
                name: name.to_owned(),
                button: (!button.is_empty()).then_some(button),
            }));
        }
        ui.label("Aimed with");
        let mut stick = meta.stick.clone().unwrap_or_default();
        egui::ComboBox::from_id_salt("controller-wheel-stick")
            .selected_text(
                if stick.is_empty() {
                    "the other stick"
                } else {
                    stick.as_str()
                }
                .to_owned(),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut stick, String::new(), "the other stick");
                ui.selectable_value(&mut stick, "left".to_owned(), "left");
                ui.selectable_value(&mut stick, "right".to_owned(), "right");
            })
            .response
            .on_hover_text("The stick that aims at a slice while the wheel is open");
        if stick != meta.stick.clone().unwrap_or_default() {
            asked = Some(PageAsked::Change(ControllerChange::WheelMeta {
                name: name.to_owned(),
                stick: (!stick.is_empty()).then_some(stick),
                start: meta.start,
            }));
        }
        ui.label("First slice at");
        let id = ui.id().with(("controller-wheel-start", name));
        let now = meta.start.unwrap_or(0.0);
        let mut shown: f32 = ui.data_mut(|data| data.get_temp(id)).unwrap_or(now);
        let response = ui
            .add(
                egui::DragValue::new(&mut shown)
                    .range(0.0..=359.0)
                    .speed(1.0)
                    .suffix("°"),
            )
            .on_hover_text("Where the first slice starts: degrees clockwise from the top");
        if response.dragged() || response.has_focus() {
            ui.data_mut(|data| data.insert_temp(id, shown));
        } else {
            ui.data_mut(|data| data.remove::<f32>(id));
        }
        if (response.drag_stopped() || response.lost_focus()) && (shown - now).abs() > f32::EPSILON
        {
            asked = Some(PageAsked::Change(ControllerChange::WheelMeta {
                name: name.to_owned(),
                stick: meta.stick.clone(),
                start: (shown > 0.0).then_some(shown),
            }));
        }
    });
    asked
}

/// `ring`'s slices as rows, a folder's indented under it, `path` the ring's
/// own: each picked by a click, moved up, given a slice inside, or taken
/// out.
fn tree(
    ui: &mut egui::Ui,
    ring: &[Slice],
    path: &mut Vec<usize>,
    selected: &[usize],
    edits: &mut Vec<Edit>,
) {
    for (at, slice) in ring.iter().enumerate() {
        path.push(at);
        ui.horizontal(|ui| {
            #[expect(clippy::cast_precision_loss, reason = "a few folders deep")]
            ui.add_space(16.0 * (path.len() - 1) as f32);
            let name = if slice.label.is_empty() {
                "(no label)".to_owned()
            } else if slice.is_folder() {
                format!("{} >", slice.label)
            } else {
                slice.label.clone()
            };
            if ui
                .selectable_label(path.as_slice() == selected, name)
                .clicked()
            {
                edits.push(Edit::Pick(path.clone()));
            }
            if at > 0
                && ui
                    .small_button("^")
                    .on_hover_text("One place earlier")
                    .clicked()
            {
                edits.push(Edit::Up(path.clone()));
            }
            if ui
                .small_button("+")
                .on_hover_text("A slice inside: a folder")
                .clicked()
            {
                edits.push(Edit::Inside(path.clone()));
            }
            if ui.small_button("x").on_hover_text("Take it out").clicked() {
                edits.push(Edit::Out(path.clone()));
            }
        });
        tree(ui, &slice.slices, path, selected, edits);
        path.pop();
    }
}

/// The slice's fields; `in_folder`, it may be the folder's Back.
fn fields(ui: &mut egui::Ui, slice: &mut Slice, in_folder: bool) {
    egui::Grid::new("controller-slice")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Label");
            ui.text_edit_singleline(&mut slice.label)
                .on_hover_text("What the slice shows on the wheel");
            ui.end_row();
            let inert = slice.back || slice.is_none_type();
            if !slice.is_folder() {
                ui.label("Sends");
                ui.add_enabled(!inert, egui::TextEdit::singleline(&mut slice.command))
                    .on_hover_text("The command sent when the slice fires");
                ui.end_row();
                ui.label("Fires");
                let mut fire = slice.fire_type.clone().unwrap_or_default();
                egui::ComboBox::from_id_salt("controller-slice-fire")
                    .selected_text(
                        if fire.is_empty() {
                            "as the tuning says"
                        } else {
                            fire.as_str()
                        }
                        .to_owned(),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut fire, String::new(), "as the tuning says");
                        for mode in ["release", "edge", "retract", "none"] {
                            ui.selectable_value(&mut fire, mode.to_owned(), mode);
                        }
                    })
                    .response
                    .on_hover_text(
                        "When it fires: as the stick is let go, as it reaches the edge, as it \
                         comes back, or never",
                    );
                slice.fire_type = (!fire.is_empty()).then_some(fire);
                ui.end_row();
            }
            ui.label("Colour");
            ui.horizontal(|ui| {
                let mut tinted = slice.color.is_some();
                ui.checkbox(&mut tinted, "")
                    .on_hover_text("A colour of its own; unticked, the wheel's");
                if tinted {
                    let mut rgb = slice
                        .color
                        .as_deref()
                        .and_then(|hex| egui::Color32::from_hex(hex).ok())
                        .unwrap_or(egui::Color32::from_rgb(0x46, 0x82, 0xb4));
                    egui::color_picker::color_edit_button_srgba(
                        ui,
                        &mut rgb,
                        egui::color_picker::Alpha::Opaque,
                    );
                    slice.color = Some(format!("#{:02x}{:02x}{:02x}", rgb.r(), rgb.g(), rgb.b()));
                } else {
                    slice.color = None;
                }
            });
            ui.end_row();
            ui.label("Width");
            optional(
                ui,
                &mut slice.span,
                (MIN_SPAN, 360.0),
                ("°", "How wide the slice is, in degrees"),
                "a share of what is left",
            );
            ui.end_row();
            ui.label("Floor");
            let mut inner = slice.inner.map(f32::from);
            optional(
                ui,
                &mut inner,
                (5.0, 95.0),
                (
                    " %",
                    "How far the stick must move before this slice is aimed at",
                ),
                "the dead zone",
            );
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a percent, 5 to 95"
            )]
            {
                slice.inner = inner.map(|inner| inner.round() as u8);
            }
            ui.end_row();
            if in_folder && !slice.is_folder() {
                ui.label("Back");
                ui.checkbox(&mut slice.back, "Aimed, it goes up out of the folder")
                    .on_hover_text("This slice leaves the folder instead of firing a command");
                ui.end_row();
            }
        });
}

/// An optional number: ticked, its value in `range`, `hover` what it is;
/// not, `otherwise`.
fn optional(
    ui: &mut egui::Ui,
    value: &mut Option<f32>,
    range: (f32, f32),
    (suffix, hover): (&str, &str),
    otherwise: &str,
) {
    ui.horizontal(|ui| {
        let mut set = value.is_some();
        ui.checkbox(&mut set, "")
            .on_hover_text(format!("{hover}; unticked, {otherwise}"));
        if set {
            let mut now = value.unwrap_or(range.0);
            ui.add(
                egui::DragValue::new(&mut now)
                    .range(range.0..=range.1)
                    .suffix(suffix),
            );
            *value = Some(now);
        } else {
            *value = None;
            crate::form::hint(ui, otherwise);
        }
    });
}

/// What is wrong with the widths and Backs of `ring`, wheel `name`, and of
/// its folders': the ring is laid out anyway, but not as written.
#[must_use]
pub(crate) fn problems(name: &str, ring: &[Slice]) -> Vec<String> {
    let mut said = Vec::new();
    ring_problems(name, ring, false, &mut said);
    said
}

fn ring_problems(name: &str, ring: &[Slice], in_folder: bool, said: &mut Vec<String>) {
    let backs = ring.iter().filter(|slice| slice.back).count();
    if !in_folder && backs > 0 {
        said.push(format!("{name}: a Back at the top goes nowhere."));
    }
    if backs > 1 {
        said.push(format!("{name}: {backs} Backs; one is enough."));
    }
    let widths: f32 = ring
        .iter()
        .filter_map(|slice| slice.span)
        .map(|span| span.max(MIN_SPAN))
        .sum();
    let free = ring.iter().filter(|slice| slice.span.is_none()).count();
    if widths > 360.0 + 1e-3 {
        said.push(format!(
            "{name}: the widths come to {widths:.0}°, past 360; they are shrunk to fit."
        ));
    } else if free == 0 && !ring.is_empty() && (widths - 360.0).abs() > 1e-3 {
        said.push(format!(
            "{name}: the widths come to {widths:.0}°; they are stretched to close the ring."
        ));
    }
    #[expect(clippy::cast_precision_loss, reason = "a few slices")]
    let share = if free > 0 {
        (360.0 - widths) / free as f32
    } else {
        MIN_SPAN
    };
    if free > 0 && share < MIN_SPAN {
        said.push(format!(
            "{name}: the slices with no width get {share:.0}°, narrow to aim at."
        ));
    }
    for slice in ring.iter().filter(|slice| slice.is_folder()) {
        let label = if slice.label.is_empty() {
            "?"
        } else {
            &slice.label
        };
        ring_problems(&format!("{name} › {label}"), &slice.slices, true, said);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(label: &str) -> Slice {
        Slice {
            label: label.into(),
            command: label.into(),
            ..Slice::default()
        }
    }

    /// The tree's edits: a slice moved up, a folder made, one taken out.
    #[test]
    fn the_tree_is_changed_in_place() {
        let mut editor = WheelEditor {
            ring: vec![leaf("a"), leaf("b"), leaf("c")],
            ..WheelEditor::default()
        };
        editor.edit(Edit::Up(vec![2]));
        let labels = |ring: &[Slice]| {
            ring.iter()
                .map(|slice| slice.label.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&editor.ring), ["a", "c", "b"]);
        assert_eq!(editor.selected, vec![1]);
        editor.edit(Edit::Inside(vec![0]));
        assert!(editor.ring[0].is_folder());
        assert!(editor.ring[0].command.is_empty(), "a folder sends nothing");
        assert_eq!(editor.selected, vec![0, 0]);
        editor.edit(Edit::Out(vec![0, 0]));
        assert!(!editor.ring[0].is_folder());
        editor.edit(Edit::Out(vec![2]));
        assert_eq!(labels(&editor.ring), ["a", "c"]);
    }

    /// Widths past 360, a slice squeezed, a Back at the top and two in a
    /// folder are said; a ring as written is not.
    #[test]
    fn a_ring_not_laid_out_as_written_is_said() {
        assert!(problems("w", &[leaf("a"), leaf("b")]).is_empty());
        let wide = |span| Slice {
            span: Some(span),
            ..leaf("w")
        };
        assert_eq!(problems("w", &[wide(300.0), wide(100.0)]).len(), 1);
        assert_eq!(
            problems("w", &[wide(340.0), leaf("a")]).len(),
            1,
            "squeezed"
        );
        let back = Slice {
            back: true,
            ..leaf("back")
        };
        assert_eq!(problems("w", &[back.clone(), leaf("a")]).len(), 1);
        let folder = Slice {
            slices: vec![back.clone(), back],
            ..leaf("f")
        };
        let said = problems("w", &[folder]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("w › f"));
    }

    /// The tab as drawn on Hydra's default wheel, a slice in its folder
    /// picked.
    #[test]
    fn the_wheels_tab_as_drawn() {
        use egui_kittest::Harness;
        let (file, _) = super::super::ControllerFile::hydras();
        let mut editor = WheelEditor::default();
        let mut harness = Harness::builder().with_size((760.0, 560.0)).build_ui(|ui| {
            let view = ControllerView {
                file: &file,
                beneath: None,
                from: "",
                connected: false,
                captured: None,
                sticks: None,
            };
            let _ = editor.show(ui, &view);
            if editor.selected.is_empty() {
                editor.selected = vec![7, 0];
            }
        });
        harness.run();
        crate::fixture::picture(&mut harness, "controller_wheels");
    }
}
