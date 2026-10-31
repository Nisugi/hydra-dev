//! The Hotbar widget: one of the character's hotbars (`crate::hotbars`),
//! chosen on its page, as the bar's grid of slots.
//!
//! **Each button** is drawn at the bar's button size, whatever its face:
//! its label wrapped and made smaller until it fits, its colours, dimmed,
//! and the seconds it counts down in its corner, as its state now has them
//! (`hydra_ui::hotbar::Button::look`). A click sends the command its state
//! chooses, as if typed in the window: Hydra's and Lich's commands too.
//! Another character's bar only shows.
//!
//! **Ctrl (Cmd on a Mac) held**, the empty slots show, and a button dragged
//! to another slot moves there, trading places with one there; the move is
//! written to the bar's file.

use std::fmt::Write as _;

use egui::{Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};
use hydra_model::GameState;
use hydra_ui::condition::{Flags, World};
use hydra_ui::hotbar::{Bar, Look};
use hydra_ui::settings::{Row, RowKind, Value};
use serde::{Deserialize, Serialize};

use super::Clicked;

mod face;

pub(crate) use face::{Icons, paint_icon};

/// A button's size when its bar does not say, in points.
const WIDTH: u16 = 72;
const HEIGHT: u16 = 28;

/// Between two slots.
const GAP: f32 = 4.0;

/// The smallest a label is made to fit.
const SMALLEST: f32 = 8.0;

/// Its page's key: the bar shown.
const BAR: &str = "bar";

/// A Hotbar widget's own settings, kept with the layout.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HotbarLook {
    /// The bar it shows, by name; the first there is unless chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) bar: Option<String>,
}

/// What a Hotbar widget is given to draw.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shown {
    /// The bar it shows, when there is one.
    pub(crate) bar: Option<Bar>,
    /// The bar it was set to show, when the files have none of that name.
    pub(crate) missing: Option<String>,
    /// Why the hotbars files do not read, when they do not.
    pub(crate) problem: Option<String>,
    /// Each of its buttons' hotkeys, by id: the key, or why it presses
    /// nothing.
    pub(crate) hotkeys: std::collections::BTreeMap<String, Result<String, String>>,
    /// The icons folder and its sheets, and the bar's icons' edge.
    pub(crate) icons: Icons,
    /// The macros its buttons may name, for how each looks.
    pub(crate) macros: hydra_ui::macros::MacroFile,
}

impl Shown {
    /// What the widget set to `look` shows of `hotbars`.
    pub(crate) fn of(hotbars: &crate::hotbars::Hotbars, look: Option<&HotbarLook>) -> Self {
        let chosen = look.and_then(|look| look.bar.as_deref());
        let bar = match chosen {
            Some(name) => hotbars.file.bar(name),
            None => hotbars.file.bars.first(),
        };
        let hotkeys = bar
            .into_iter()
            .flat_map(|bar| {
                bar.buttons.iter().filter_map(|button| {
                    let hotkey = hotbars.hotkey_of(&bar.name, &button.id)?;
                    Some((button.id.clone(), hotkey))
                })
            })
            .collect();
        Self {
            bar: bar.cloned(),
            missing: chosen.filter(|_| bar.is_none()).map(str::to_owned),
            problem: hotbars.problem(),
            hotkeys,
            icons: Icons {
                dir: hotbars.icons_dir(),
                sheets: hotbars.sheets.clone(),
                size: bar.and_then(|bar| bar.icon_size),
            },
            macros: hotbars.macros.clone(),
        }
    }
}

/// The page's rows: the bar shown, among `names`.
pub(crate) fn rows(look: Option<&HotbarLook>, names: &[String]) -> Vec<Row> {
    let chosen = look.and_then(|look| look.bar.clone());
    vec![Row {
        key: BAR.to_owned(),
        label: "Bar".to_owned(),
        help: "The hotbar it shows, from hotbars.toml in the data folder or the \
               character's own beside its layout; the first there is unless chosen."
            .to_owned(),
        kind: RowKind::Choice(
            names
                .iter()
                .map(|name| (name.clone(), name.clone()))
                .collect(),
        ),
        here: chosen.is_some(),
        value: chosen.map_or(Value::Unset, Value::Text),
        from: None,
        needs: None,
    }]
}

/// Set `key` to `to` on `look`, as the settings page writes it; `None` back
/// to the first bar.
///
/// # Errors
///
/// A key it does not have.
pub(crate) fn set(look: &mut HotbarLook, key: &str, to: Option<&str>) -> Result<(), String> {
    match key {
        BAR => look.bar = to.map(str::to_owned).filter(|name| !name.trim().is_empty()),
        _ => return Err(format!("the hotbar has no {key}")),
    }
    Ok(())
}

/// Draw `shown` for the character in `state`, its flags and statuses
/// `marks`; clicks sent only when it is the window's `own`.
pub(crate) fn hotbar(
    ui: &mut egui::Ui,
    shown: &Shown,
    (state, marks): (Option<&GameState>, Option<(&Flags, &Flags)>),
    own: bool,
    id: Id,
) -> Option<Clicked> {
    if let Some(problem) = &shown.problem {
        ui.colored_label(ui.visuals().warn_fg_color, problem);
    }
    let Some(bar) = &shown.bar else {
        ui.weak(shown.missing.as_ref().map_or_else(
            || "No hotbars yet: hotbars.toml in the data folder holds them.".to_owned(),
            |name| format!("There is no hotbar {name}."),
        ));
        return None;
    };
    let unknown = GameState::default();
    let none = Flags::default();
    let (flags, statuses) = marks.unwrap_or((&none, &none));
    let world = World {
        state: state.unwrap_or(&unknown),
        flags,
        statuses,
        unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| {
                i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
            }),
    };
    let mut clicked = None;
    egui::ScrollArea::both()
        .id_salt(id.with("hotbar"))
        .auto_shrink([true, true])
        .show(ui, |ui| {
            clicked = grid(ui, (bar, shown), &world, own, id);
        });
    clicked
}

/// The bar's grid, each slot its button or empty.
fn grid(
    ui: &mut egui::Ui,
    (bar, shown): (&Bar, &Shown),
    world: &World<'_>,
    own: bool,
    id: Id,
) -> Option<Clicked> {
    let (hotkeys, icons) = (&shown.hotkeys, &shown.icons);
    let grid = bar.grid();
    let size = Vec2::new(
        f32::from(bar.button_width.unwrap_or(WIDTH).max(8)),
        f32::from(bar.button_height.unwrap_or(HEIGHT).max(8)),
    );
    let (columns, rows) = (f32::from(grid.columns), f32::from(grid.rows));
    let whole = Vec2::new(
        columns * size.x + (columns - 1.0) * GAP,
        rows * size.y + (rows - 1.0) * GAP,
    );
    let (area, _) = ui.allocate_exact_size(whole, Sense::hover());
    let slot_rect = |slot: usize| {
        let width = usize::from(grid.columns);
        let (row, column) = (slot / width, slot % width);
        #[expect(clippy::cast_precision_loss, reason = "a grid's slots are few")]
        let at = area.min + Vec2::new(column as f32, row as f32) * (size + Vec2::splat(GAP));
        Rect::from_min_size(at, size)
    };
    let moving = own && ui.input(|input| input.modifiers.command);
    let dragging = Id::new(id.with("hotbar-dragging"));
    let from: Option<u16> = ui.data(|data| data.get_temp(dragging));
    let pointer = ui.ctx().pointer_latest_pos();
    let mut clicked = None;
    for (slot, place) in grid.slots.iter().enumerate() {
        let rect = slot_rect(slot);
        let here = u16::try_from(slot).ok();
        let Some(place) = place else {
            if moving || from.is_some() {
                empty(
                    ui,
                    rect,
                    from.is_some() && pointer.is_some_and(|at| rect.contains(at)),
                );
            }
            continue;
        };
        let button = &bar.buttons[*place];
        let look = hydra_ui::macros::button_look(button, world, &shown.macros);
        let response = ui.interact(
            rect,
            id.with(("hotbar-slot", slot)),
            Sense::click_and_drag(),
        );
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, own, &look.label));
        let lifted = from.is_some() && from == here;
        face(
            ui,
            (rect, icons),
            &look,
            (
                response.hovered() || lifted,
                from.is_some() && !lifted && pointer.is_some_and(|at| rect.contains(at)),
            ),
        );
        if response.drag_started()
            && moving
            && let Some(here) = here
        {
            ui.data_mut(|data| data.insert_temp(dragging, here));
        }
        if response.drag_stopped() && lifted {
            ui.data_mut(|data| data.remove::<u16>(dragging));
            let to = pointer
                .and_then(|at| (0..grid.slots.len()).find(|slot| slot_rect(*slot).contains(at)));
            if let (Some(from), Some(to)) = (here, to.and_then(|to| u16::try_from(to).ok()))
                && from != to
            {
                clicked = Some(Clicked::MoveButton {
                    bar: bar.name.clone(),
                    from,
                    to,
                });
            }
        } else if response.clicked() && own && !moving {
            clicked = Some(Clicked::Press {
                bar: bar.name.clone(),
                id: button.id.clone(),
            });
        }
        response.on_hover_text(hover(button, &look, (hotkeys.get(&button.id), own)));
    }
    // Let go off every button: the drag is over.
    if from.is_some() && !ui.input(|input| input.pointer.any_down()) {
        ui.data_mut(|data| data.remove::<u16>(dragging));
    }
    if let (Some(from), Some(at)) = (from, pointer)
        && let Some(place) = grid.slots.get(usize::from(from)).copied().flatten()
    {
        let look = hydra_ui::macros::button_look(&bar.buttons[place], world, &shown.macros);
        let ghost = Rect::from_center_size(at, size);
        let above = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            id.with("hotbar-ghost"),
        ));
        paint(&above, ui, (ghost, icons), &look, (true, false), 0.7);
    }
    clicked
}

/// What a button says on hover: its tooltip or label, its key, and how
/// it moves when it is the window's own.
fn hover(
    button: &hydra_ui::hotbar::Button,
    look: &Look,
    (hotkey, own): (Option<&Result<String, String>>, bool),
) -> String {
    let mut hover = button.tooltip.clone().unwrap_or_else(|| look.label.clone());
    match hotkey {
        Some(Ok(key)) => {
            let _ = write!(hover, " ({key})");
        }
        Some(Err(why)) => {
            let _ = write!(
                hover,
                "
Note: {why}."
            );
        }
        None => {}
    }
    if own {
        hover.push_str(
            "
Ctrl and drag to move it.",
        );
    }
    hover
}

/// An empty slot, while buttons may be moved: marked when one would land.
fn empty(ui: &egui::Ui, rect: Rect, target: bool) {
    let visuals = ui.visuals();
    let stroke = if target {
        visuals.selection.stroke
    } else {
        Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.5))
    };
    ui.painter().rect_stroke(
        rect,
        visuals.widgets.inactive.corner_radius,
        stroke,
        egui::StrokeKind::Inside,
    );
}

/// A button's face in `rect`, hovered or marked as where one would land.
fn face(ui: &egui::Ui, at: (Rect, &Icons), look: &Look, marks: (bool, bool)) {
    paint(ui.painter(), ui, at, look, marks, 1.0);
}

fn paint(
    painter: &egui::Painter,
    ui: &egui::Ui,
    (rect, icons): (Rect, &Icons),
    look: &Look,
    (hovered, target): (bool, bool),
    opacity: f32,
) {
    let visuals = ui.visuals();
    let widget = if hovered {
        &visuals.widgets.hovered
    } else {
        &visuals.widgets.inactive
    };
    let colour = |hex: Option<&String>| {
        hex.and_then(|hex| hydra_ui::theme::parse_hex(hex))
            .map(|[red, green, blue]| Color32::from_rgb(red, green, blue))
    };
    let dim = if look.dim { 0.45 } else { 1.0 } * opacity;
    let fill = colour(look.bg.as_ref())
        .unwrap_or(widget.weak_bg_fill)
        .gamma_multiply(dim);
    let text = colour(look.fg.as_ref())
        .unwrap_or(widget.fg_stroke.color)
        .gamma_multiply(dim);
    let stroke = if target {
        visuals.selection.stroke
    } else {
        widget.bg_stroke
    };
    painter.rect(
        rect,
        widget.corner_radius,
        fill,
        stroke,
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(3.0);
    let room = match face::icon(painter, inner, look, icons, opacity) {
        face::Label::Whole => Some(inner),
        face::Label::In(beside) => Some(beside),
        face::Label::Not => None,
    };
    if let Some(inner) = room.filter(|room| room.width() > 4.0) {
        let galley = fitted(painter, ui, &look.label, inner, text);
        let at = inner.center() - galley.size() / 2.0;
        painter.galley(Pos2::new(at.x.max(inner.left()), at.y), galley, text);
    }
    if let Some(seconds) = look.countdown {
        let size = (rect.height() * 0.45).clamp(SMALLEST, 14.0);
        // The timer's own colour, else the theme's.
        let colour = look
            .countdown_colour
            .as_deref()
            .and_then(hydra_ui::theme::parse_hex)
            .map_or(visuals.warn_fg_color, |[r, g, b]| {
                egui::Color32::from_rgb(r, g, b)
            });
        painter.text(
            rect.right_top() + Vec2::new(-3.0, 2.0),
            Align2::RIGHT_TOP,
            seconds.to_string(),
            FontId::monospace(size),
            colour.gamma_multiply(opacity),
        );
    }
}

/// `label` laid out to fit `inside`: wrapped, and smaller until it fits or
/// is as small as it goes.
fn fitted(
    painter: &egui::Painter,
    ui: &egui::Ui,
    label: &str,
    inside: Rect,
    colour: Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut size = egui::TextStyle::Button.resolve(ui.style()).size;
    let width = inside.width().max(1.0);
    loop {
        let font = FontId::proportional(size);
        // Wrapped between words only: a word wider than the face is made
        // smaller, never cut.
        let widest = label
            .split_whitespace()
            .map(|word| {
                painter
                    .layout_no_wrap(word.to_owned(), font.clone(), colour)
                    .size()
                    .x
            })
            .fold(0.0_f32, f32::max);
        let galley = painter.layout(label.to_owned(), font, colour, width);
        let fits = widest <= width + 0.5
            && galley.size().x <= width + 0.5
            && galley.size().y <= inside.height() + 0.5;
        if fits || size <= SMALLEST {
            return galley;
        }
        size = (size - 1.0).max(SMALLEST);
    }
}

#[cfg(test)]
mod tests;
