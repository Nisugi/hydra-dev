//! A text widget's scrollback split. Scrolling up splits the widget: the
//! top is what you are scrolling, and it moves only when you scroll it, not
//! when new lines come in; the bottom sticks to the newest line as it comes
//! in. The separator is draggable to set their proportions, and a button on
//! it scrolls back to the bottom, removing the split.
//!
//! One pane, stuck to the newest line, until the player scrolls it back:
//! then two, the top where the player left it and the bottom following the
//! newest. The top closes the split too when scrolled back down to the
//! newest. The wheel scrolls the top wherever
//! over the widget it is turned, the bottom taking none.
//!
//! **The top holds its place when old lines go.** A story keeps its newest
//! thousand lines, so once full, each new line drops the oldest and the rest
//! move up by its height. The top is kept on its lines, not its offset: the
//! widget marks where each line starts ([`Tops`]), and each frame the top
//! moves down by the height of the lines dropped since the last.
//!
//! **The newest line holds the bottom in the frame lines come.** egui
//! takes a pane stuck to its newest line there only as the pane's frame
//! ends, after its lines are drawn where the pane was. A line that draws
//! nothing -- one routed to a stream whose window is open, Hydra's own
//! beside a Hydra widget -- still drops the oldest from a full story, and
//! would leave a blank under the newest line until the window next painted;
//! a new line would show a frame late. The frame is drawn again instead,
//! before it is shown ([`redrawn_at_newest`]).
//!
//! **Keys scroll it too**: a page or a line back opens
//! the split as the wheel does, and scrolls its top; forward scrolls the top
//! down, and to the newest line closes it, as its button does. A key's
//! scroll is asked of a widget by its id ([`ask`]) and done as it is next
//! drawn, by this or by any widget that scrolls ([`asked`]).
//!
//! **A selection dragged past its edge scrolls it**, as text does in an
//! editor: held above the widget, the pane the player scrolls goes back,
//! splitting as the wheel does; held below the top -- over the separator or
//! the bottom -- the top comes forward, to the newest line and one pane
//! again. The farther past the edge, the faster (`dragged_past`). Lines keep
//! their ids across the split (`Tops::line_id`), so the selection goes on
//! in the top; the bottom's lines take no part in it meanwhile, though the
//! pointer is over them. A selection begun in the bottom scrolls nothing.

use egui::{CursorIcon, Id, Rect, Sense, Stroke, vec2};

use crate::theme::{self, T};
#[cfg(test)]
use scroll::ASKED;
use scroll::steps;
pub(crate) use scroll::{Scroll, ask};
pub(super) use scroll::{Tops, asked, keyed};

/// How tall the separator is, to take a drag.
const BAR: f32 = 14.0;

/// The smallest share of the height either pane is left.
const LEAST: f32 = 0.1;

/// A widget's split, kept from frame to frame.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "four things known of the split, each on its own, not one state"
)]
struct Split {
    /// The top pane is open.
    open: bool,
    /// The top pane's share of the height.
    share: f32,
    /// The top pane's offset when last drawn.
    offset: f32,
    /// The top pane is to start at `offset`: it opened this frame, or old
    /// lines went.
    place: bool,
    /// The number of the first line kept when last drawn.
    first: u64,
    /// Where each line started when last drawn.
    ys: Vec<f32>,
    /// Times the split opened or closed: each pane's id takes it, so each
    /// begins afresh, and a fresh pane stuck to the newest line starts
    /// there. An offset set past the end is not pulled back by egui, and
    /// left the pane empty below its lines.
    turns: u64,
    /// The one pane has just come back and is not yet at the newest line:
    /// it takes no wheel until it is. A fresh pane starts at its top and is
    /// taken to its end as its first frame closes, which egui skips on a
    /// frame with a wheel turn in it -- and the rest of the turn that
    /// scrolled the top down to close the split is such a frame. It left
    /// the pane far back, and split it again.
    settling: bool,
    /// The pane the player scrolls -- the one, or the top -- as last drawn:
    /// how tall it is, and its offset at the newest line.
    height: f32,
    end: f32,
    /// The button held was pressed in the pane the player scrolls: a
    /// selection dragged from there scrolls it past its edge.
    from_player: bool,
}

impl Default for Split {
    fn default() -> Self {
        Self {
            open: false,
            share: 0.6,
            offset: 0.0,
            place: false,
            first: 0,
            ys: Vec::new(),
            turns: 0,
            settling: false,
            height: 0.0,
            end: 0.0,
            from_player: false,
        }
    }
}

/// A scrolled body of lines, newest at the bottom, split when the player
/// scrolls back. `first` is the number of the first line kept, which grows
/// as old lines are dropped; `wrap` whether lines wrap, or the body scrolls
/// sideways too; `scroll` what a key asked; `add` draws every line, marking
/// each on its [`Tops`], and may be drawn twice a frame, once a pane.
pub(super) fn scrolled(
    ui: &mut egui::Ui,
    id: Id,
    (first, wrap): (u64, bool),
    scroll: Option<Scroll>,
    mut add: impl FnMut(&mut egui::Ui, &mut Tops),
) {
    let state_id = id.with("split");
    let mut split: Split = ui
        .data_mut(|data| data.get_temp(state_id))
        .unwrap_or_default();
    let mut body = |ui: &mut egui::Ui, player: bool| {
        if !wrap {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        }
        // The theme's room between two lines.
        ui.spacing_mut().item_spacing.y += crate::theme::line_spacing(ui.ctx());
        // Where the content began: the pane's offset as it was drawn.
        let began = ui.max_rect().top();
        let lines = id.with(if player { "player" } else { "live" });
        let mut tops = Tops::at(ui, player, lines);
        add(ui, &mut tops);
        (tops.keep(ui), began)
    };
    if split.open {
        both(ui, id, &mut split, (first, wrap, scroll), &mut body);
    } else {
        let mut area = pane(wrap)
            .id_salt(id.with(("one", split.turns)))
            .stick_to_bottom(true);
        // A key back from the newest line: the pane goes there, and splits.
        // Scrolled from inside, at once: an offset given the pane is not
        // the player's scroll to egui, and sticking to the newest line
        // takes it straight back.
        let (line, page) = steps(ui, split.height);
        // A selection held above the pane takes it back, as a key does.
        let whole = ui.available_rect_before_wrap();
        pressed_in(ui, whole, &mut split.from_player);
        let dragged = dragged_past(ui, whole, split.from_player);
        let back = match scroll {
            Some(Scroll::PageUp) => Some(page),
            Some(Scroll::LineUp) => Some(line),
            Some(Scroll::Top) => Some(split.end),
            _ => (dragged < 0.0).then_some(-dragged),
        };
        let back = back.filter(|_| split.end > 0.0);
        if back.is_some() {
            split.settling = false;
        }
        if split.settling {
            area = area.scroll_source(egui::scroll_area::ScrollSource::NONE);
        }
        let shown = area.show(ui, |ui| {
            if let Some(back) = back {
                let now = egui::style::ScrollAnimation::none();
                ui.scroll_with_delta_animation(vec2(0.0, back), now);
            }
            body(ui, true)
        });
        redrawn_at_newest(ui, &shown);
        let newest = newest(&shown);
        split.height = shown.inner_rect.height();
        split.end = newest;
        let back = shown.state.offset.y < newest - 1.0;
        if split.settling {
            split.settling = back;
        } else if back {
            // Scrolled back: the top pane starts where the player is.
            split.open = true;
            split.offset = shown.state.offset.y;
            split.place = true;
            split.first = first;
            split.ys = shown.inner.0;
            split.turns += 1;
        }
    }
    ui.data_mut(|data| data.insert_temp(state_id, split));
}

/// Both panes and the separator between them.
fn both(
    ui: &mut egui::Ui,
    id: Id,
    split: &mut Split,
    (first, wrap, scroll): (u64, bool, Option<Scroll>),
    body: &mut impl FnMut(&mut egui::Ui, bool) -> (Vec<f32>, f32),
) {
    let whole = ui.available_rect_before_wrap();
    let panes = (whole.height() - BAR).max(0.0);
    let top_height = (panes * split.share).round();
    let top_rect = Rect::from_min_size(whole.min, vec2(whole.width(), top_height));
    let bar_rect = Rect::from_min_size(top_rect.left_bottom(), vec2(whole.width(), BAR));
    let bottom_rect = Rect::from_min_max(bar_rect.left_bottom(), whole.max);

    // A key scrolls the top, never past the newest line.
    let (line, page) = steps(ui, split.height);
    let moved = match scroll {
        Some(Scroll::PageUp) => Some(split.offset - page),
        Some(Scroll::PageDown) => Some(split.offset + page),
        Some(Scroll::LineUp) => Some(split.offset - line),
        Some(Scroll::LineDown) => Some(split.offset + line),
        Some(Scroll::Top) => Some(0.0),
        #[expect(clippy::cast_precision_loss, reason = "a few points a frame")]
        Some(Scroll::By(points)) => Some(split.offset - points as f32),
        Some(Scroll::Bottom) | None => None,
    };
    if let Some(to) = moved {
        split.offset = to.clamp(0.0, split.end.max(0.0));
        split.place = true;
    }
    // The wheel over the separator or the bottom, which takes none, scrolls
    // the top as over the top itself: where the pointer is does not matter.
    let below = Rect::from_min_max(bar_rect.min, whole.max);
    let wheel = ui.input(|input| {
        input
            .pointer
            .hover_pos()
            .filter(|at| below.contains(*at) && ui.clip_rect().contains(*at))
            .map_or(0.0, |_| input.smooth_scroll_delta.y)
    });
    if wheel != 0.0 {
        split.offset = (split.offset - wheel).clamp(0.0, split.end.max(0.0));
        split.place = true;
    }
    // A selection from the top held above it takes it back; below it, over
    // the separator or the bottom, on toward the newest line.
    pressed_in(ui, top_rect, &mut split.from_player);
    let dragged = dragged_past(ui, top_rect, split.from_player);
    if dragged != 0.0 {
        split.offset = (split.offset + dragged).clamp(0.0, split.end.max(0.0));
        split.place = true;
    }

    // The top: where the player left it, moved down by the lines dropped.
    let gone = usize::try_from(first.saturating_sub(split.first)).unwrap_or(usize::MAX);
    let shift = if gone == 0 {
        0.0
    } else {
        split.ys.get(gone).copied().unwrap_or(split.offset)
    };
    let mut top = pane(wrap).id_salt(id.with(("top", split.turns)));
    if std::mem::take(&mut split.place) || shift > 0.0 {
        top = top.vertical_scroll_offset((split.offset - shift).max(0.0));
    }
    let shown = ui
        .scope_builder(egui::UiBuilder::new().max_rect(top_rect), |ui| {
            top.show(ui, |ui| body(ui, true))
        })
        .inner;
    let at_newest = shown.state.offset.y >= newest(&shown) - 1.0;
    split.height = shown.inner_rect.height();
    split.end = newest(&shown);
    split.offset = shown.state.offset.y;
    split.first = first;
    split.ys = shown.inner.0;

    // The separator: dragged to share the height, its button back to the
    // newest line.
    let bar = ui.interact(bar_rect, id.with("bar"), Sense::drag());
    let bar = bar.on_hover_and_drag_cursor(CursorIcon::ResizeVertical);
    if bar.dragged() && panes > 0.0 {
        split.share = (split.share + bar.drag_delta().y / panes).clamp(LEAST, 1.0 - LEAST);
    }
    let line = if bar.hovered() || bar.dragged() {
        Stroke::new(2.0, theme::color(ui.ctx(), T::Accent))
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    ui.painter()
        .hline(bar_rect.x_range(), bar_rect.center().y, line);
    let button = egui::Button::new("⬇ Newest").small();
    let size = vec2(72.0, BAR);
    let back = ui
        .put(Rect::from_center_size(bar_rect.center(), size), button)
        .on_hover_text("Back to the newest line, and one pane again");

    // The bottom: always the newest, which neither the wheel nor a bar
    // takes it from.
    // A selection being dragged from the top: the bottom's lines, the same
    // words under other ids, take no part in it as the pointer crosses them.
    let from_top = split.from_player && ui.input(|input| input.pointer.primary_down());
    ui.scope_builder(egui::UiBuilder::new().max_rect(bottom_rect), |ui| {
        if from_top {
            ui.style_mut().interaction.selectable_labels = false;
        }
        let bottom = pane(wrap)
            .id_salt(id.with(("bottom", split.turns)))
            .stick_to_bottom(true)
            .scroll_source(egui::scroll_area::ScrollSource::NONE)
            .show(ui, |ui| body(ui, false));
        redrawn_at_newest(ui, &bottom);
    });
    ui.advance_cursor_after_rect(whole);

    if back.clicked() || at_newest || scroll == Some(Scroll::Bottom) {
        split.open = false;
        split.turns += 1;
        split.settling = true;
    }
}

/// A button pressed this frame: whether it was pressed in `pane`, the one
/// the player scrolls, kept in `from` until the next press.
fn pressed_in(ui: &egui::Ui, pane: Rect, from: &mut bool) {
    let pressed = ui.input(|input| {
        input
            .pointer
            .primary_pressed()
            .then(|| input.pointer.press_origin())
            .flatten()
    });
    if let Some(at) = pressed {
        *from = pane.contains(at);
    }
}

/// How far a selection being dragged scrolls the pane at `edge` this frame:
/// back (less than 0) with the pointer above it, forward below it, faster
/// the farther past; 0 with the pointer within, or with no selection being
/// dragged `from` the pane. Asks for the next frame while it scrolls, so a
/// pointer held still keeps scrolling.
fn dragged_past(ui: &egui::Ui, edge: Rect, from: bool) -> f32 {
    /// Points a second at the edge itself, and more for each point past it.
    const AT_EDGE: f32 = 120.0;
    const PER_POINT: f32 = 10.0;
    let (down, at, dt) = ui.input(|input| {
        (
            input.pointer.primary_down(),
            input.pointer.latest_pos(),
            input.stable_dt.min(0.1),
        )
    });
    // Begun in the pane, on its text: the text takes the drag, so it is
    // known by a selection being made, not by nothing else being dragged.
    let (true, true, Some(at)) = (from, down, at) else {
        return 0.0;
    };
    let selecting = ui
        .ctx()
        .with_plugin(
            |selection: &mut egui::text_selection::LabelSelectionState| selection.has_selection(),
        )
        .unwrap_or(false);
    if !selecting {
        return 0.0;
    }
    let past = if at.y < edge.top() {
        at.y - edge.top()
    } else if at.y > edge.bottom() {
        at.y - edge.bottom()
    } else {
        return 0.0;
    };
    let most = edge.height().max(AT_EDGE) * 2.0;
    let speed = (AT_EDGE + past.abs() * PER_POINT).min(most);
    ui.ctx().request_repaint();
    past.signum() * speed * dt
}

/// A pane of lines, as big as it is given.
fn pane(wrap: bool) -> egui::ScrollArea {
    let area = if wrap {
        egui::ScrollArea::vertical()
    } else {
        egui::ScrollArea::both()
    };
    area.min_scrolled_height(0.0).auto_shrink(false)
}

/// A pane stuck to its newest line that egui took there only as its frame
/// ended, `shown` with where its content began: the frame is drawn again,
/// before it is shown, so its lines are where they now are.
fn redrawn_at_newest(ui: &egui::Ui, shown: &egui::scroll_area::ScrollAreaOutput<(Vec<f32>, f32)>) {
    let drawn = shown.inner_rect.top() - shown.inner.1;
    let now = shown.state.offset.y;
    if now >= newest(shown) - 0.5 && (now - drawn).abs() > 0.5 {
        ui.ctx()
            .request_discard("a pane stuck to its newest line moved to it");
    }
}

/// The offset a pane is at when its newest line is at its bottom.
fn newest<R>(shown: &egui::scroll_area::ScrollAreaOutput<R>) -> f32 {
    (shown.content_size.y - shown.inner_rect.height()).max(0.0)
}

mod scroll;
#[cfg(test)]
mod tests;
