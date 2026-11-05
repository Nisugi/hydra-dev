//! The hub's cards: every character's card drawn from one design, which the
//! player arranges as a custom window's inside is arranged.
//!
//! A design is a custom window's inside (`layout::Custom`): widgets in
//! cells, each a free rect, the inside's size the card's. Any widget of the
//! catalog draws on a card from the character's seat -- its snapshot and
//! story -- and the card's own parts ([`CardPart`]) are the hub's: the name
//! and how it is connected, together or each alone, where it is and who
//! with, and its buttons. A
//! Field shows any one value of the game state (`widget/field.rs`), every
//! field of a card read from one print of its character's state, its words
//! and the ground behind them in the colours its cell was given. Each line
//! of a card is drawn in a row, so they all sit at one height. A
//! widget that needs a play window's own -- its options, its hotbars, its
//! map -- draws as it does with none. A bar on a card says its label and
//! percent, not its numbers: a card is small.
//!
//! The editor is Settings' *Cards* page, which the Menu opens: the
//! catalog to add from, a field picked from the game state among it, the
//! card's size, and the card itself, drawn for a character chosen and
//! arranged as a custom window is (`play::arrange`): a cell dragged moves,
//! an edge dragged sizes it, and one let go off the card is taken away.
//! Under the card, each field on it takes a colour for its words and one
//! behind them, or the theme's again.
//! The design is kept in the data folder's `cards.json` as it changes; with
//! no file, or one that does not read, the card is Hydra's own
//! (`hydra_board::card`, which keeps it).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{Id, Rect, Vec2, pos2};
pub(crate) use hydra_board::card::hydras;
use hydra_model::state::group::Leader;
use hydra_session::{Snapshot, State};
use hydra_ui::{HubRequest, PlayView};

use crate::hub::HubAction;
use crate::layout::{CellRect, Custom, CustomGeometry, Placed, Taking};
use crate::play::arrange::CellGesture;
use crate::seat::Seat;
use crate::theme;
use crate::widget::{BarLook, CardPart, Chosen, Clicked, Drawn, Group, Seen, Widget};

/// The grid a cell snaps to while it is arranged, in points.
const GRID: f32 = 4.0;

/// The smallest and largest a card is made, across and down.
const SMALLEST: Vec2 = Vec2::new(120.0, 20.0);
const LARGEST: Vec2 = Vec2::new(1600.0, 1200.0);

/// The design every card is drawn from, where it is kept, and its editor.
#[derive(Debug)]
pub(crate) struct Cards {
    /// The design.
    pub(crate) design: Custom,
    /// Where it is written; `None`, and it is only held.
    file: Option<PathBuf>,
    /// The writes, off the window's thread.
    saves: crate::store::Later,
    /// The editor.
    pub(crate) editor: Editor,
}

/// The cards' editor: whether it is open, the character its card shows,
/// and a cell being moved or sized.
#[derive(Debug, Default)]
pub(crate) struct Editor {
    pub(crate) open: bool,
    /// The character the card in the editor is drawn for, by its seat;
    /// `None`, the first.
    shows: Option<u32>,
    gesture: Option<CellGesture>,
}

impl Default for Cards {
    fn default() -> Self {
        Self {
            design: hydras(),
            file: None,
            saves: crate::store::Later::default(),
            editor: Editor::default(),
        }
    }
}

/// A card's size as its file gives it, held to the smallest and largest a
/// card is made, as the editor holds it: the hub lays its cards out by it.
/// One that is not a size is Hydra's own card's.
fn held(inside: Vec2) -> Vec2 {
    if inside.is_finite() {
        inside.clamp(SMALLEST, LARGEST)
    } else {
        hydra_board::card::hydras().inside()
    }
}

impl Cards {
    /// The design kept in `data`, the data folder; Hydra's own card with
    /// none, or one that does not read.
    #[must_use]
    pub(crate) fn load(data: &Path) -> Self {
        let mut design = hydra_board::card::load(data);
        design.keep(held(design.inside()));
        Self {
            design,
            file: Some(data.join(hydra_board::card::FILE)),
            ..Self::default()
        }
    }

    /// Write the design, with the next batch of saves.
    fn save(&mut self) {
        let Some(file) = &self.file else { return };
        let Some(data) = file.parent() else { return };
        hydra_board::card::save(&mut self.saves, data, &self.design);
    }

    /// The editor's inside, over the characters `seats`, the first of them
    /// unless another is chosen: the catalog, the card's size, and the card,
    /// arranged. Kept as it changes.
    pub(crate) fn edit(&mut self, ui: &mut egui::Ui, seats: &[Arc<Seat>]) {
        let before = self.design.clone();
        let shown = seats
            .iter()
            .find(|seat| Some(seat.id) == self.editor.shows)
            .or_else(|| seats.first())
            .map(AsRef::as_ref);
        egui::Panel::left(Id::new("cards-catalog"))
            .resizable(true)
            .default_size(260.0)
            .show(ui, |ui| self.catalog(ui, shown));
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Drawn for");
                egui::ComboBox::from_id_salt("cards-shows")
                    .selected_text(shown.map_or("nobody playing", |seat| seat.name.as_str()))
                    .show_ui(ui, |ui| {
                        for seat in seats {
                            ui.selectable_value(
                                &mut self.editor.shows,
                                Some(seat.id),
                                seat.name.as_str(),
                            );
                        }
                    });
                ui.separator();
                let mut size = self.design.inside();
                ui.label("Width");
                ui.add(egui::DragValue::new(&mut size.x).range(SMALLEST.x..=LARGEST.x));
                ui.label("Height");
                ui.add(egui::DragValue::new(&mut size.y).range(SMALLEST.y..=LARGEST.y));
                if size != self.design.inside() {
                    self.design.keep(size);
                }
                ui.separator();
                if ui
                    .button("Hydra's card")
                    .on_hover_text("Start again from the card Hydra comes with")
                    .clicked()
                {
                    self.design = hydras();
                }
            });
            crate::form::hint(
                ui,
                "Every character's card is drawn from this one. Drag a part to move it, \
                 an edge to size it; let it go off the card to take it away.",
            );
            ui.add_space(8.0);
            egui::ScrollArea::both()
                .id_salt("cards-card")
                .auto_shrink(false)
                .show(ui, |ui| {
                    self.arranged(ui, shown);
                    ui.add_space(8.0);
                    field_colors(ui, &mut self.design);
                });
        });
        if self.design != before {
            self.save();
        }
    }

    /// The card in the editor, drawn for `shown`, arranged.
    fn arranged(&mut self, ui: &mut egui::Ui, shown: Option<&Seat>) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            let (inside, _) = ui.allocate_exact_size(self.design.inside(), egui::Sense::hover());
            if let Some(seat) = shown {
                // Drawn to look at: nothing on it acts while it is arranged.
                cells(ui, seat, &self.design, inside, false);
            }
            // A card's tabs are given no widths: they share its strip.
            let released = crate::play::arrange::cells(
                ui,
                &mut self.design,
                (0, &std::collections::BTreeMap::new()),
                inside,
                crate::layout::Guides {
                    grid: GRID,
                    ..Default::default()
                },
                &mut self.editor.gesture,
            );
            // Let go off the card: taken away.
            if let Some(released) = released {
                match released.taking {
                    Taking::Tab(placed) => drop(self.design.take(placed)),
                    Taking::Cell(placed) => drop(self.design.take_cell(placed)),
                }
            }
        });
    }

    /// The catalog to add from: the card's own parts, then every widget a
    /// play window's list offers but the command line, by its groups, then
    /// any one value of the game state, picked from `shown`'s.
    fn catalog(&mut self, ui: &mut egui::Ui, shown: Option<&Seat>) {
        egui::ScrollArea::vertical()
            .id_salt("cards-catalog-list")
            .show(ui, |ui| {
                ui.strong("Add to the card");
                let mut chosen = None;
                egui::CollapsingHeader::new(Group::Card.name())
                    .default_open(true)
                    .show(ui, |ui| {
                        for part in CardPart::ALL {
                            let widget = Widget::Card(part);
                            if ui.button(widget.name()).clicked() {
                                chosen = Some(widget);
                            }
                        }
                    });
                let every = Widget::all();
                // A custom indicator's rule is set on a play window's page,
                // which a card has none of.
                let offered = |kind: &Widget| {
                    !kind.is_hidden() && !matches!(kind, Widget::Input | Widget::CustomIndicator)
                };
                for group in Group::ALL {
                    let kinds: Vec<&Widget> = every
                        .iter()
                        .filter(|kind| kind.group() == group && offered(kind))
                        .collect();
                    if kinds.is_empty() {
                        continue;
                    }
                    egui::CollapsingHeader::new(group.name()).show(ui, |ui| {
                        for kind in kinds {
                            if ui.button(kind.name()).clicked() {
                                chosen = Some(kind.clone());
                            }
                        }
                    });
                }
                egui::CollapsingHeader::new("A value from the game state").show(ui, |ui| {
                    let snapshot = shown.and_then(Seat::snapshot);
                    let state = snapshot.as_deref().map(|snapshot| &snapshot.state);
                    let key = shown.map_or(Id::new("card-state"), printed);
                    if let Some(path) = crate::widget::field::pick(ui, state, key) {
                        chosen = Some(Widget::Field(path));
                    }
                });
                if let Some(widget) = chosen {
                    self.add(widget);
                }
            });
    }

    /// `widget` put on the card below everything on it, the card grown to
    /// hold it.
    fn add(&mut self, widget: Widget) {
        let design = &mut self.design;
        let id = design
            .cells
            .iter()
            .flat_map(|cell| &cell.tabs)
            .map(|placed| placed.id)
            .max()
            .unwrap_or(0)
            + 1;
        let bottom = design
            .cells
            .iter()
            .map(|cell| cell.rect().max.y)
            .fold(0.0, f32::max);
        let inside = design.inside();
        let asks = Vec2::from(widget.size());
        let grown = Vec2::new(
            inside.x.max(asks.x.min(LARGEST.x)),
            inside.y.max(bottom + asks.y).min(LARGEST.y),
        );
        design.keep(grown);
        design.land(vec![Placed { id, widget }], 0, pos2(0.0, bottom));
    }
}

/// `seat`'s card drawn from `design`, with how quick its window is when
/// `perf`: what the player asked of the hub, if anything.
pub(crate) fn card(
    ui: &mut egui::Ui,
    seat: &Seat,
    design: &Custom,
    perf: bool,
) -> Option<HubAction> {
    let (frame, framed) = surround(ui);
    let shown = frame.show(ui, |ui| {
        let (inside, _) = ui.allocate_exact_size(design.inside(), egui::Sense::hover());
        let asked = cells(ui, seat, design, inside, true);
        if perf {
            let (perf, lichs_text) = {
                let story = seat.story();
                let lichs_text =
                    story.lich_running() && story.view() == hydra_session::lich::View::Lich;
                (story.perf.clone(), lichs_text)
            };
            crate::hub::stages(ui, seat.id, &perf, lichs_text);
        }
        asked
    });
    if let Some(framed) = framed {
        framed.paint(ui.painter(), shown.response.rect);
    }
    shown.inner
}

/// What a card is drawn in: the theme's frame round it, with the room it
/// needs, when the theme names one; egui's group frame otherwise.
pub(crate) fn surround(ui: &egui::Ui) -> (egui::Frame, Option<crate::frames::Worn>) {
    match crate::frames::worn(ui.ctx()) {
        Some(framed) => (
            egui::Frame::new().inner_margin(framed.margin()),
            Some(framed),
        ),
        None => (egui::Frame::group(ui.style()), None),
    }
}

/// `design`'s cells drawn for `seat` at `inside`, each kept to its own rect.
/// What the player asked of the hub, if anything; nothing, and nothing sent,
/// unless the card `acts`.
fn cells(
    ui: &mut egui::Ui,
    seat: &Seat,
    design: &Custom,
    inside: Rect,
    acts: bool,
) -> Option<HubAction> {
    let snapshot = seat.snapshot();
    let mut asked = None;
    for cell in &design.cells {
        let Some(placed) = cell.shown() else { continue };
        let at = cell
            .rect()
            .translate(inside.min.to_vec2())
            .intersect(inside);
        if at.width() < 1.0 || at.height() < 1.0 {
            continue;
        }
        let layout = egui::Layout::top_down(egui::Align::Min);
        let mut drawn = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(layout));
        drawn.set_clip_rect(at.intersect(ui.clip_rect()));
        let id = Id::new(("card", seat.id, placed.id));
        match &placed.widget {
            Widget::Field(path) => {
                let state = snapshot.as_deref().map(|snapshot| &snapshot.state);
                if let Some(fill) = cell.fill {
                    drawn
                        .painter()
                        .rect_filled(at, 0.0, crate::theme::rgb(fill));
                }
                let color = cell.text.map(crate::theme::rgb);
                crate::widget::field::draw(&mut drawn, state, path, printed(seat), color);
            }
            Widget::Card(part) => {
                let done = own(&mut drawn, seat, *part, snapshot.as_deref());
                if acts {
                    asked = asked.or(done);
                }
            }
            widget => {
                let line = drawn_widget(&mut drawn, seat, widget, snapshot.as_deref(), id);
                if let (true, Some(line)) = (acts, line) {
                    seat.send(&line);
                }
            }
        }
    }
    asked
}

/// The editor's colours: each Field cell of `design` named, with a colour
/// for its words and one behind them, each the theme's until picked and
/// put back with its × button. Nothing with no field on the card.
fn field_colors(ui: &mut egui::Ui, design: &mut Custom) {
    let fields: Vec<usize> = design
        .cells
        .iter()
        .enumerate()
        .filter(|(_, cell)| {
            cell.shown()
                .is_some_and(|placed| matches!(placed.widget, Widget::Field(_)))
        })
        .map(|(at, _)| at)
        .collect();
    if fields.is_empty() {
        return;
    }
    let own_text = crate::widget::described::rgb_of(ui.visuals().text_color());
    let own_fill = crate::widget::described::rgb_of(ui.visuals().panel_fill);
    ui.strong("Field colours");
    crate::form::hint(ui, "Each field's words, and the ground behind them.");
    egui::Grid::new("cards-field-colours")
        .num_columns(5)
        .show(ui, |ui| {
            for at in fields {
                let cell = &mut design.cells[at];
                let name = cell
                    .shown()
                    .map(|placed| placed.widget.name().into_owned())
                    .unwrap_or_default();
                ui.label(name);
                ui.label("Words");
                color_choice(ui, &mut cell.text, own_text, ("text", at));
                ui.label("Behind");
                color_choice(ui, &mut cell.fill, own_fill, ("fill", at));
                ui.end_row();
            }
        });
}

/// One colour to pick: the button shows `chosen`, or `own` until one is;
/// a × beside a chosen one puts it back.
fn color_choice(
    ui: &mut egui::Ui,
    chosen: &mut Option<hydra_ui::theme::Rgb>,
    own: hydra_ui::theme::Rgb,
    salt: (&str, usize),
) {
    ui.horizontal(|ui| {
        ui.push_id(salt, |ui| {
            let mut rgb = chosen.unwrap_or(own);
            if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                *chosen = Some(rgb);
            }
            if chosen.is_some()
                && ui
                    .small_button("×")
                    .on_hover_text("The theme's colour again")
                    .clicked()
            {
                *chosen = None;
            }
        });
    });
}

/// Where `seat`'s game state's print is kept: one print for every field of
/// its card, and for the editor's picker.
fn printed(seat: &Seat) -> Id {
    Id::new(("card-state", seat.id))
}

/// One of the catalog's widgets drawn from `seat`: a line it asked sent,
/// if one was.
fn drawn_widget(
    ui: &mut egui::Ui,
    seat: &Seat,
    widget: &Widget,
    snapshot: Option<&Snapshot>,
    id: Id,
) -> Option<String> {
    let trainer = (*widget == Widget::Trainer).then(|| seat.trainer());
    let story = seat.story();
    let seen = Seen {
        snapshot,
        story: &story,
        who: None,
        open: &[],
        hydra: false,
        tags: None,
        minimap: None,
        travel: None,
        notes: None,
        trainer: trainer.as_ref(),
    };
    // A bar says its label and percent: a card is small.
    let look = widget.bar_look().map(|mut look| {
        look.says.numbers = false;
        look
    });
    let chosen = Chosen {
        look,
        ..Chosen::default()
    };
    match widget.draw_with(ui, &seen, id, &chosen) {
        Some(Clicked::Send(line)) => Some(line),
        _ => None,
    }
}

/// One of the card's own parts, drawn from `seat`: what the player asked
/// of the hub, if anything.
fn own(
    ui: &mut egui::Ui,
    seat: &Seat,
    part: CardPart,
    snapshot: Option<&Snapshot>,
) -> Option<HubAction> {
    let lifecycle = seat.lifecycle();
    match part {
        CardPart::Name => {
            ui.horizontal(|ui| {
                ui.strong(&seat.name);
                connection(ui, lifecycle);
            });
            None
        }
        CardPart::Character => {
            ui.horizontal(|ui| ui.strong(&seat.name));
            None
        }
        CardPart::Connection => {
            ui.horizontal(|ui| connection(ui, lifecycle));
            None
        }
        CardPart::Whereabouts => {
            let said = if lifecycle == State::Closed {
                // Why it closed: Hydra's last word on it, a refused login, say.
                seat.story().said.back().cloned().unwrap_or_default()
            } else {
                whereabouts(snapshot, lifecycle)
            };
            // In a row, as the name and a field are: every line of a card
            // sits at the same height.
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(said.as_str()).truncate())
                    .on_hover_text(said.as_str());
            });
            None
        }
        CardPart::Buttons => {
            let mut asked = None;
            ui.horizontal(|ui| {
                if lifecycle == State::Closed {
                    if ui.button("Reconnect").clicked() {
                        asked = Some(HubAction::Ask(HubRequest::Reconnect(seat.id)));
                    }
                    if ui.button("Remove").clicked() {
                        asked = Some(HubAction::Ask(HubRequest::Remove(seat.id)));
                    }
                    if ui.button("Log").clicked() {
                        asked = Some(HubAction::Log(seat.id));
                    }
                    return;
                }
                if ui.button("Window").clicked() {
                    asked = Some(HubAction::Show(seat.id));
                }
                if ui.button("Log").clicked() {
                    asked = Some(HubAction::Log(seat.id));
                }
                if ui.button("Quit").clicked() {
                    asked = Some(HubAction::Ask(HubRequest::Remove(seat.id)));
                }
            });
            asked
        }
    }
}

/// How the character is connected, a word in its colour.
fn connection(ui: &mut egui::Ui, lifecycle: State) {
    let (word, token) = crate::hub::connection(lifecycle);
    ui.colored_label(theme::color(ui.ctx(), token), word);
}

/// Where the character is and who with: its round time, the room, whom it
/// leads or follows.
fn whereabouts(snapshot: Option<&Snapshot>, lifecycle: State) -> String {
    let state = snapshot.map(|snapshot| &snapshot.state);
    let view = state.map(|state| PlayView::project(state, lifecycle, state.game_time_now()));
    let mut facts = Vec::new();
    if let Some(seconds) = view
        .as_ref()
        .and_then(|view| view.roundtime)
        .filter(|s| *s > 0)
    {
        facts.push(format!("RT {seconds}s"));
    }
    facts.push(
        view.as_ref()
            .and_then(|view| view.room.title.clone())
            .unwrap_or_else(|| "Room unknown".to_owned()),
    );
    if let Some(group) = state.and_then(group_text) {
        facts.push(group);
    }
    facts.join(" · ")
}

/// Who a character leads or follows; nothing alone, or while nobody has
/// said.
fn group_text(state: &hydra_model::GameState) -> Option<String> {
    let group = &state.group;
    match group.leader() {
        Leader::Unknown => None,
        Leader::You if group.is_empty() => None,
        Leader::You => Some(format!(
            "leading {}",
            group
                .members()
                .iter()
                .map(|member| member.noun.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
        Leader::Other(leader) => Some(format!("following {}", leader.noun)),
    }
}

#[cfg(test)]
mod tests;
