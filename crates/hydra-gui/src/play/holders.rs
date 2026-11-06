//! A play window's windows, free inside it: each a standalone window around
//! one widget or a custom window of several, that drags by its title bar
//! and resizes by its edges, and lands snapped (`crate::snap`). What each
//! holds scrolls rather than grows, and a scroll area keeps its own
//! presses, so the title bar is where a window is moved from.
//!
//! How egui windows are held: while nobody presses on a window, it is
//! pinned to the rect the layout keeps -- its position fed and its size
//! held -- because egui's own memory of a window must never win. From a press that reaches it until the
//! release, egui owns it and every handle behaves natively; each frame the
//! rect egui drew is snapped and kept, and the release frame's is where it
//! lands. Shift snaps to nothing.
//!
//! **Every window a press reaches is let go, not only one.** Windows tile,
//! so two windows' resize handles meet on each shared edge, and it is egui
//! that picks which of them a press resizes -- the one on top. Latching one
//! window would need a page of rules to latch the same one egui chose; so
//! each window the press reaches is let go, and whichever egui moved is the
//! one kept. The others, let go but untouched, stay where they were.
//!
//! **A title hidden takes its strip off the window's top**, so what it
//! holds stays where it was, and shown again it is given back above it,
//! once drawn and so measured. Without its title a window can be as short
//! as one line.
//!
//! **Zones**: each window lives in the main area or a
//! drawer, drawn inside it (`crate::layout::Zones`). A window moved by a
//! drag lands in the zone it is let go over, a drawer before the main area
//! it lies on; one resized stays in its own. While a drag carries a window
//! it is drawn over every drawer, or one moved from the main area would
//! pass under the drawer it is being put in; a window resized is not, since
//! egui lets a resize handle go when its window changes layer.

use egui::{Id, LayerId, Order, Pos2, Rect, Stroke, Vec2, pos2};

use super::drawers::backdrop;

use super::{Play, PlayView, arrange, draw};
use crate::layout::{CellRect, Holder, Holds, Layout, SMALLEST, Zone, Zones};
use crate::snap::{self, Guide};
use crate::theme::{self, T};
use crate::widget::{Clicked, Seen};

/// How far outside a window its resize handles reach, so a press there
/// reaches it.
const EDGE: f32 = 8.0;

/// A window let go for a gesture: which, and where it was when the press
/// began. Its size is let go too, for a resize; a move cannot change it,
/// since what every window holds scrolls rather than growing it
/// (`draw.rs`, `holder`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Engaged {
    pub(super) holder: u32,
    pub(super) start: Rect,
}

/// A window's egui id: its own in every play window.
pub(super) fn id(session: u32, holder: u32) -> Id {
    Id::new(("play-window", session, holder))
}

/// What a gesture has done to the windows it let go, each more than the
/// last: once one is carried, the gesture carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Moving {
    /// Nothing yet: a press, perhaps a click.
    Not,
    /// One has changed its size, or moved as a resize from its left or top
    /// edge moves it: the grid and the guides show.
    Resized,
    /// One has moved, keeping its size: the grid shows, and it is drawn
    /// over every drawer until it is let go. Never for a resize, whose
    /// handle egui lets go when its window changes layer.
    Carried,
}

/// Windows drawn this frame, from the play area's top left: each held
/// window's rect as egui drew it, and each custom window's inside.
type Drawn = (Vec<(u32, Rect)>, Vec<(u32, Rect)>);

impl Play {
    /// Draw each window inside `ui`'s remaining area, following a drag or
    /// resize and snapping it, and, with Arrange on, a custom window's cells
    /// too (`arrange.rs`): a widget dragged out of one leaves it, and a
    /// standalone window dropped on one joins it. `true` when the layout
    /// changed, so it wants saving.
    pub(super) fn arrange(&mut self, ui: &mut egui::Ui, view: &PlayView<'_>) -> bool {
        let area = ui.available_rect_before_wrap();
        let context = ui.ctx().clone();
        if self.layout.is_none() {
            #[cfg(test)]
            let fitted = if self.room_parts {
                Layout::with_room_parts(area.size())
            } else {
                Layout::fitted(area.size())
            };
            #[cfg(not(test))]
            let fitted = Layout::fitted(area.size());
            self.layout = Some(fitted);
        }
        // A layout from a file that kept no area is arranged for this one.
        let adopted = self.layout.as_mut().is_some_and(|layout| {
            let none = layout.arranged().is_none();
            if none {
                layout.arranged_for(area.size());
            }
            none
        });
        let mut changed = self.drawers(&context, area) || adopted;
        let zones = self
            .layout
            .as_ref()
            .map(|layout| Zones::of(&layout.drawers, area.size(), layout.arranged()))
            .unwrap_or_default();
        // egui grows a window to the size it is pinned to a frame late, so
        // a drawer opened, shut or sized asks for the frame that settles it.
        if zones != self.zones {
            context.request_repaint();
            self.zones = zones;
        }
        self.press(&context, area);
        let open = self
            .layout
            .as_ref()
            .map(Layout::streams)
            .unwrap_or_default();
        let hydra = self.layout.as_ref().is_some_and(Layout::tells);
        self.remember_aim(view.snapshot.map(|snapshot| &snapshot.state));
        let seen = Seen {
            snapshot: view.snapshot,
            story: view.story,
            who: None,
            open: &open,
            tags: view.tags,
            minimap: view.minimap,
            travel: view.travel,
            notes: view.notes,
            trainer: view.trainer,
            hydra,
        };
        let ((drawn, insides), released) = self.draw_windows(&context, area, seen, view.others);
        if let (Some(out), Some(layout)) = (released, self.layout.as_mut()) {
            let at = out.at - area.min.to_vec2();
            layout.release(out.holder, out.taking, at, &insides, &self.zones);
            changed = true;
        }
        self.insides.clone_from(&insides);
        self.settle(&context, area, &drawn, &insides) || changed
    }

    /// A press this frame lets go of the windows it reaches (`reached`),
    /// unless, with Arrange on, it is on a cell, which is the cell's
    /// (`arrange.rs`): its window is not let go, nor the grid shown.
    fn press(&mut self, context: &egui::Context, area: Rect) {
        let Some(layout) = self.layout.as_ref().filter(|layout| !layout.locked) else {
            return;
        };
        let (pressed, origin) =
            context.input(|input| (input.pointer.any_pressed(), input.pointer.press_origin()));
        let Some(origin) = origin.filter(|_| pressed && self.engaged.is_empty()) else {
            return;
        };
        if self.arranging && on_cell(context, layout, &self.insides, area, origin, self.session) {
            return;
        }
        // A press while the layout is drawn scaled for this size makes the
        // size the arranged one, every window kept where it is drawn: what
        // is arranged now is arranged for the window as it is.
        if self.zones.scaled()
            && let Some(layout) = self.layout.as_mut()
        {
            layout.fit_to(area.size(), &self.zones);
            self.zones = Zones::of(&layout.drawers, area.size(), layout.arranged());
            context.request_repaint();
        }
        let Some(layout) = self.layout.as_ref() else {
            return;
        };
        let zones = &self.zones;
        self.engaged = reached(context, layout, zones, area, origin, self.session)
            .into_iter()
            .filter_map(|holder| {
                layout
                    .shown(holder, zones)
                    .map(|start| Engaged { holder, start })
            })
            .collect();
    }

    /// Each window, pinned or let go, with what it holds; with Arrange on, a
    /// custom window's cells arranged. What was drawn, and a widget let go
    /// outside its custom window, if one was.
    #[allow(
        clippy::too_many_lines,
        reason = "the drawing's struct literal: a field per widget kind's kept look, which grows with the catalog"
    )]
    fn draw_windows(
        &mut self,
        context: &egui::Context,
        area: Rect,
        seen: Seen<'_>,
        others: &[crate::widget::Character],
    ) -> (Drawn, Option<arrange::Released>) {
        let (session, arranging, offset) = (self.session, self.arranging, area.min.to_vec2());
        let input_id = self.input_id();
        let (zones, lifted) = (&self.zones, self.moving == Moving::Carried);
        let (snapshot, story) = (seen.snapshot, seen.story);
        let (mut drawn, mut insides) = (Vec::new(), Vec::new());
        let mut released = None;
        let in_use = self.in_use();
        let Some(layout) = self.layout.as_mut() else {
            return ((drawn, insides), released);
        };
        let (guides, locked) = (layout.guides(), layout.locked);
        // The theme's frame, when it names one: each window's border in
        // place of egui's own.
        let framed = crate::frames::worn(context);
        // The frame's room above what a window holds, under its title.
        let plain_top = egui::Frame::window(&context.global_style())
            .total_margin()
            .top;
        let mut retitled = false;
        // The windows above layer 0, and the drawers' backdrops under them,
        // stacked once every window is drawn (`stacking`).
        let (mut raised, mut under) = (Vec::new(), Vec::new());
        let mut drawing = draw::Drawing {
            seen,
            others,
            follows: &layout.follows,
            looks: &layout.looks,
            rooms: &layout.rooms,
            lines: &layout.lines,
            dolls: &layout.dolls,
            uberbars: &layout.uberbars,
            enhancive_timers: &layout.enhancive_timers,
            row_looks: &layout.row_looks,
            uberbar_facts: self.uberbar_facts.facts(),
            circles: layout.circles.as_ref(),
            indicator_style: layout.indicator_style.as_ref(),
            every_indicator: &layout.every_indicator,
            every_effects: &layout.every_effects,
            aims: &layout.aims,
            remembered_aim: self.remembered.aim.as_deref(),
            labels: &layout.labels,
            tabs: &layout.tabs,
            rosters: &layout.rosters,
            lists: &layout.lists,
            quicks: &layout.quicks,
            hotbar_looks: &layout.hotbars,
            hotbars: &self.hotbars,
            timers: &layout.timers,
            effects: &layout.effects,
            chips: &layout.chips,
            minimaps: &layout.minimaps,
            faces: &layout.faces,
            colours: &layout.colours,
            indicators: &layout.indicators,
            customs: &layout.customs,
            compasses: &layout.compasses,
            tracked: &self.tracked,
            profiles: &self.profiles,
            containers: &self.containers,
            session,
            read: &mut self.read,
            sent: None,
            set: None,
            in_use,
            arranging,
            pressed: None,
            unread: Vec::new(),
            rects: Vec::new(),
            reordered: false,
            typing: layout.has_input().then_some(super::command_line::Typing {
                input: &mut self.input,
                walked: &mut self.walked,
                history: &self.history,
                id: input_id,
            }),
            entered: false,
        };
        for holder in &mut layout.holders {
            // A title just hidden: its strip, as last drawn, off the top.
            if let Some(at) = self
                .retitled
                .iter()
                .position(|(one, back)| *one == holder.id && !back)
            {
                self.retitled.swap_remove(at);
                if let Some(&band) = self.title_bands.get(&holder.id) {
                    retitle(zones, holder, -band);
                    retitled = true;
                }
            }
            let Some(at) = zones.fit(holder.rect(), holder.zone) else {
                continue;
            };
            let at = at.translate(offset);
            let held = self
                .engaged
                .iter()
                .any(|engaged| engaged.holder == holder.id);
            let (id, title) = (
                holder.id,
                draw::title(&holder.holds, drawing.follows, drawing.customs),
            );
            // Its zone holds it, but a window under a gesture may be carried
            // anywhere in the play area.
            let within = if held {
                area
            } else {
                zones
                    .rect(holder.zone)
                    .map_or(area, |zone| zone.translate(offset))
            };
            // A drawer's window keeps its drawer's place: its layer counts
            // in the play window's main area alone.
            let layer = if holder.zone == Zone::Main {
                holder.layer()
            } else {
                0
            };
            let order = if holder.zone == Zone::Main && !(held && lifted) && layer == 0 {
                Order::Middle
            } else {
                Order::Foreground
            };
            let shape = crate::theme::shape(context);
            // Clear, a window is its widgets alone: no frame, no title, and
            // a click goes through it.
            let solidity = holder.solidity(arranging);
            let bare = solidity <= 0.0;
            // A clear window, its widgets alone, wears no frame.
            let worn = framed.filter(|_| !bare);
            let border = worn.map_or(0.0, |worn| worn.margin());
            let frame_top = if worn.is_some() { border } else { plain_top };
            let titled = holder.shows_title(arranging);
            // Its title in its own colour and size, where it has them.
            let mut title = egui::RichText::new(title);
            if let Some(color) = holder.title_color {
                title = title.color(crate::theme::rgb(color));
            }
            if let Some(size) = holder.title_size {
                title = title.size(size);
            }
            let least = held.then(|| smallest(context, titled, border));
            let mut window = holder_window(title, id, at, least, within, session, (&shape, border))
                .title_bar(titled)
                .order(order)
                .movable(!locked)
                .resizable(!locked)
                .interactable(!bare);
            let plain = if solidity < 1.0 {
                see_through(context, solidity)
            } else {
                egui::Frame::window(&context.global_style())
            };
            if worn.is_some() {
                window = window.frame(bordered(plain, border));
            } else if solidity < 1.0 {
                window = window.frame(plain);
            }
            let mut top = None;
            let shown = window.show(context, |ui| {
                top = Some(ui.max_rect().min.y);
                let inside = draw::holder(ui, &mut holder.holds, &mut drawing);
                if let Holds::Custom(custom) = &mut holder.holds {
                    insides.push((id, inside.translate(-offset)));
                    if arranging {
                        released = released.or_else(|| {
                            arrange::cells(
                                ui,
                                custom,
                                (id, drawing.tabs),
                                inside,
                                guides,
                                &mut self.cell,
                            )
                        });
                    }
                }
            });
            // Its frame, round the whole window and its title, over what it
            // holds: the window's own border.
            if let (Some(worn), Some(shown)) = (worn, &shown) {
                let painter = context.layer_painter(shown.response.layer_id);
                worn.paint_seen(&painter, shown.response.rect, solidity);
            }
            // How tall its title strip is drawn; a title just shown again,
            // given back above what it holds.
            if titled && let (Some(shown), Some(top)) = (&shown, top) {
                let band = top - shown.response.rect.min.y - frame_top;
                self.title_bands.insert(id, band);
                if let Some(at) = self
                    .retitled
                    .iter()
                    .position(|(one, back)| *one == id && *back)
                {
                    self.retitled.swap_remove(at);
                    retitle(zones, holder, band);
                    retitled = true;
                }
            }
            if holder.zone != Zone::Main && !(held && lifted) {
                let layer = LayerId::new(Order::Foreground, self::id(session, id));
                let drawer = backdrop(session, holder.zone);
                context.set_sublayer(drawer, layer);
                if !under.contains(&drawer) {
                    under.push(drawer);
                }
            } else if layer > 0
                && let Some(shown) = &shown
            {
                raised.push((shown.response.layer_id, layer));
            }
            if held && let Some(shown) = shown {
                drawn.push((id, shown.response.rect.translate(-offset)));
            }
        }
        super::stacking::restack(context, &raised, &under);
        if let Some(pressed) = drawing.pressed {
            self.in_use = Some(pressed);
        }
        self.unread_tabs = std::mem::take(&mut drawing.unread);
        self.shown_rects = std::mem::take(&mut drawing.rects);
        let set = drawing.set.take();
        let (reordered, entered) = (drawing.reordered, drawing.entered);
        match drawing.sent {
            Some(Clicked::Send(line)) => self.out = Some(super::Asked::Send(line)),
            Some(Clicked::Press { bar, id }) => self.out = Some(super::Asked::Press { bar, id }),
            Some(Clicked::FromGame(line)) => self.out = Some(super::Asked::FromGame(line)),
            Some(Clicked::Quietly(line)) => self.out = Some(super::Asked::Quietly(line)),
            Some(Clicked::Link(link, at)) => self.clicked(context, (link, at), (snapshot, story)),
            Some(Clicked::Track(change)) => self.track(change),
            Some(Clicked::Containers(change)) => self.contain(change),
            Some(Clicked::Room { id, brief }) => self.out = Some(super::Asked::Room { id, brief }),
            Some(Clicked::Command(line)) => self.out = Some(super::Asked::Command(line)),
            Some(Clicked::Trainer(crate::trainer::Ask::Profile(profiled))) => {
                self.out = self.profiled(profiled).map(super::Asked::Trainer);
            }
            Some(Clicked::Trainer(ask)) => self.out = Some(super::Asked::Trainer(ask)),
            Some(Clicked::MoveButton { bar, from, to }) => self.hotbars.move_button(&bar, from, to),
            // Set by its widget, never by a holder: `drawn` keeps it apart.
            // Close is a window of its own's, which a holder is not.
            Some(Clicked::Set { .. } | Clicked::Close) | None => {}
        }
        // The Command line widget's line, entered: sent and kept as the
        // window's foot sends it.
        if entered && let Some(line) = self.enter() {
            self.out = Some(super::Asked::Send(line));
        }
        // A widget's own setting changed from inside it (the doll's facing
        // slider), applied as its page would apply it.
        if let Some((placed, key, to)) = set {
            let _ = self.widget_change(&super::options::page_id(placed), &key, Some(&to));
        }
        if reordered || retitled {
            self.save();
        }
        ((drawn, insides), released)
    }

    /// The windows let go this frame, snapped where egui drew them, with the
    /// guides while the gesture lasts; at its end, with Arrange on, a window
    /// carried onto a custom window joins it. `true` when the gesture ended
    /// and changed the layout.
    fn settle(
        &mut self,
        context: &egui::Context,
        area: Rect,
        drawn: &[(u32, Rect)],
        insides: &[(u32, Rect)],
    ) -> bool {
        let Some(layout) = self.layout.as_mut() else {
            return false;
        };
        if self.engaged.is_empty() {
            return false;
        }
        let (down, shift, latest, dragging) = context.input(|input| {
            (
                input.pointer.any_down(),
                input.modifiers.shift,
                input.pointer.latest_pos(),
                input.pointer.is_decidedly_dragging(),
            )
        });
        let (zones, arranging) = (&self.zones, self.arranging);
        let pointer = latest.map(|at| at - area.min.to_vec2());
        let mut guides = Vec::new();
        let mut landed = Vec::new();
        // The zone the gesture will land in, where the grid is drawn.
        let mut target: Option<Rect> = None;
        for engaged in &self.engaged {
            let Some((_, now)) = drawn.iter().find(|(holder, _)| *holder == engaged.holder) else {
                continue;
            };
            // The grid shows once a window moves or changes its size under a
            // drag, never for a click: clicking is not an active drag. The
            // drag is egui's word -- the pointer
            // past a click's reach -- because a window egui draws off where
            // its layout keeps it has moved, by its rect, at a mere press.
            let moved = (now.min - engaged.start.min).length() > 0.5;
            let resized = (now.size() - engaged.start.size()).length() > 0.5;
            if dragging && (moved || resized) {
                let now = if resized {
                    Moving::Resized
                } else {
                    Moving::Carried
                };
                self.moving = self.moving.max(now);
            }
            if !moved && !resized {
                continue;
            }
            // A move lands in the zone under the pointer; a resize stays.
            let own = layout
                .holder(engaged.holder)
                .map_or(Zone::Main, |holder| holder.zone);
            let zone = match pointer {
                Some(at) if !resized => zones.at(at),
                _ => own,
            };
            let Some(bounds) = zones.rect(zone) else {
                continue;
            };
            target.get_or_insert(bounds);
            let siblings: Vec<Rect> = layout
                .holders
                .iter()
                .filter(|holder| holder.id != engaged.holder && holder.zone == zone)
                .filter_map(|holder| layout.shown(holder.id, zones))
                .collect();
            let (snapped, engaged_guides) = if shift {
                (*now, Vec::new())
            } else {
                let holder = layout.holder(engaged.holder);
                let titled = holder.is_none_or(|holder| holder.shows_title(arranging));
                let least = smallest(context, titled, border(context, holder, arranging));
                snap::snap(engaged.start, *now, bounds, &siblings, least, layout.grid)
            };
            layout.set_shown(engaged.holder, snapped, zones);
            landed.push((engaged.holder, zone, snapped));
            guides.extend(engaged_guides);
        }
        if down {
            if self.moving != Moving::Not
                && let Some(bounds) = target
            {
                let looks = layout.guides();
                guide(context, area, bounds, looks, &guides, self.session);
            }
            return false;
        }
        self.moving = Moving::Not;
        let changed = !landed.is_empty();
        for &(holder, zone, at) in &landed {
            layout.put(holder, zone, at, zones);
        }
        if self.arranging
            && let Some(at) = pointer
        {
            // A window moved, not resized, and let go over a custom window's
            // inside, joins it.
            for engaged in &self.engaged {
                let carried = landed.iter().any(|&(holder, _, now)| {
                    holder == engaged.holder && (now.size() - engaged.start.size()).length() < 0.5
                });
                if carried {
                    layout.join(engaged.holder, at, insides, zones);
                }
            }
        }
        self.engaged.clear();
        changed
    }
}

/// Whether a press at `origin` is on a cell of the custom window on top
/// there, its inside where `insides` last saw it.
fn on_cell(
    context: &egui::Context,
    layout: &Layout,
    insides: &[(u32, Rect)],
    area: Rect,
    origin: Pos2,
    session: u32,
) -> bool {
    let on_top = context.layer_id_at(origin).map(|layer| layer.id);
    insides.iter().any(|(holder, inside)| {
        let inside = inside.translate(area.min.to_vec2());
        on_top == Some(id(session, *holder))
            && matches!(
                layout.holder(*holder).map(|found| &found.holds),
                Some(Holds::Custom(custom)) if custom.cells.iter().any(|cell| {
                    cell.rect().translate(inside.min.to_vec2()).contains(origin)
                })
            )
    })
}

/// A window's frame drawn `solidity` solid, 0 to 1: its background, edge
/// and shadow faded together; at 0, none at all.
fn see_through(context: &egui::Context, solidity: f32) -> egui::Frame {
    if solidity <= 0.0 {
        return egui::Frame::NONE;
    }
    let frame = egui::Frame::window(&context.global_style());
    let mut shadow = frame.shadow;
    shadow.color = shadow.color.gamma_multiply(solidity);
    frame
        .fill(frame.fill.gamma_multiply(solidity))
        .stroke(egui::Stroke::new(
            frame.stroke.width,
            frame.stroke.color.gamma_multiply(solidity),
        ))
        .shadow(shadow)
}

/// A window's `plain` frame with the theme's frame kit as its border,
/// `border` thick: no edge or rounding of egui's, and its title and what it
/// holds kept `border` in, inside the kit.
fn bordered(plain: egui::Frame, border: f32) -> egui::Frame {
    plain
        .stroke(egui::Stroke::NONE)
        .corner_radius(egui::CornerRadius::ZERO)
        .inner_margin(border)
}

/// Window `holder`'s egui window at `at` inside `area`, titled `title`:
/// pinned to it, or, held by a gesture, let go, no smaller than `smallest`.
/// A window bordered by a frame `border` thick keeps its title that much
/// further down, below the frame.
fn holder_window(
    title: egui::RichText,
    holder: u32,
    at: Rect,
    smallest: Option<Vec2>,
    area: Rect,
    session: u32,
    (shape, border): (&hydra_ui::theme::Shape, f32),
) -> egui::Window<'static> {
    let title_height = shape.title_height;
    let align = match shape.title_align {
        hydra_ui::theme::TitleAlign::Left => egui::Align::Min,
        hydra_ui::theme::TitleAlign::Center => egui::Align::Center,
        hydra_ui::theme::TitleAlign::Right => egui::Align::Max,
    };
    // Dragged from anywhere: dragged by its title in
    // `TitleBar` mode the fork hands the move over apart from the area, and
    // the rect the window reports stays where the press began, so nothing
    // could be snapped. Content that takes its own presses keeps them.
    let window = egui::Window::new(title)
        .id(id(session, holder))
        .drag_area(egui::WindowDrag::Anywhere)
        .collapsible(false)
        .resizable(true)
        .constrain_to(area)
        .default_pos(at.min)
        .default_size(at.size())
        // The theme's height, or egui's own (`None`), the frame's above and
        // below the title.
        .title_bar_height((title_height > 0.0).then_some(title_height + 2.0 * border))
        .title_align(align);
    if let Some(smallest) = smallest {
        window.min_size(smallest)
    } else {
        window
            .current_pos(at.min)
            .min_size(at.size())
            .max_size(at.size())
    }
}

/// How thick the theme's frame round `holder` is, when the theme wears
/// one: nothing for a clear window, its widgets alone, which wears none.
fn border(context: &egui::Context, holder: Option<&Holder>, arranging: bool) -> f32 {
    crate::frames::worn(context)
        .filter(|_| holder.is_none_or(|holder| holder.solidity(arranging) > 0.0))
        .map_or(0.0, |worn| worn.margin())
}

/// The smallest a window can be made: with its title, [`SMALLEST`];
/// without, one line each way inside its frame, so an orb's window can be
/// square; the theme's room round a widget gives way ([`draw::padded`]). A
/// window bordered by a frame `border` thick is that much bigger each side,
/// so what it holds keeps its room.
fn smallest(context: &egui::Context, titled: bool, border: f32) -> Vec2 {
    let framed = Vec2::splat(2.0 * border);
    if titled {
        return SMALLEST + framed;
    }
    let frame = if border > 0.0 {
        0.0
    } else {
        egui::Frame::window(&context.global_style())
            .total_margin()
            .sum()
            .y
    };
    Vec2::splat(crate::widget::LINE + frame) + framed
}

/// `holder`'s title strip, `band` tall, given back above what it holds, or
/// taken off its top (`band` below 0), so what it holds stays where it is
/// and as big; where its zone has no room above, its bottom moves instead.
/// Never shorter than a line.
fn retitle(zones: &Zones, holder: &mut Holder, band: f32) {
    let (Some(at), Some(within)) = (
        zones.fit(holder.rect(), holder.zone),
        zones.rect(holder.zone),
    ) else {
        return;
    };
    let band = band.max((crate::widget::LINE - at.height()).min(0.0));
    let moved = if at.min.y - band >= within.min.y {
        Rect::from_min_max(pos2(at.min.x, at.min.y - band), at.max)
    } else {
        Rect::from_min_max(at.min, pos2(at.max.x, at.max.y + band))
    };
    if let Some(inside) = zones.inside(moved, holder.zone) {
        holder.set(zones.keep(inside, holder.zone));
    }
}

/// The windows a press at `origin` reaches: the one on top there, and every
/// window whose edges reach it, since a resize handle lies just outside a
/// window and two meet on a shared edge. A press on anything else on top --
/// a menu, a popup -- reaches none: without that, choosing from the Layout
/// menu over a window moved the window beneath.
fn reached(
    context: &egui::Context,
    layout: &Layout,
    zones: &Zones,
    area: Rect,
    origin: Pos2,
    session: u32,
) -> Vec<u32> {
    let on_top = context.layer_id_at(origin);
    let over_a_window = on_top.and_then(|layer| {
        layout
            .holders
            .iter()
            .map(|holder| holder.id)
            .find(|holder| layer.id == id(session, *holder))
    });
    if on_top.is_some_and(|layer| layer.order != Order::Background) && over_a_window.is_none() {
        return Vec::new();
    }
    layout
        .holders
        .iter()
        .filter(|holder| {
            Some(holder.id) == over_a_window
                || layout.shown(holder.id, zones).is_some_and(|shown| {
                    shown
                        .translate(area.min.to_vec2())
                        .expand(EDGE)
                        .contains(origin)
                })
        })
        .map(|holder| holder.id)
        .collect()
}

/// The grid over `zone`, from its top-left corner where snapping measures
/// it, as strong as the layout says; a pitch under four points draws
/// nothing, since it would only fill the zone.
pub(super) fn grid_lines(
    context: &egui::Context,
    painter: &egui::Painter,
    zone: Rect,
    looks: crate::layout::Guides,
) {
    if looks.grid < 4.0 || looks.lines <= 0.0 {
        return;
    }
    let stroke = Stroke::new(
        1.0,
        theme::color(context, T::Grid).gamma_multiply(looks.lines / 100.0),
    );
    let mut x = zone.min.x;
    while x <= zone.max.x {
        painter.vline(x, zone.y_range(), stroke);
        x += looks.grid;
    }
    let mut y = zone.min.y;
    while y <= zone.max.y {
        painter.hline(zone.x_range(), y, stroke);
        y += looks.grid;
    }
}

/// While a gesture lasts: the zone it will land in (`bounds`, within `area`)
/// outlined, the grid faint inside it alone -- from the zone's own corner,
/// where snapping measures it -- and a line for each snap it has engaged.
/// Carried over a drawer, the grid and outline move there: the cue that the
/// window will drop into it.
fn guide(
    context: &egui::Context,
    area: Rect,
    bounds: Rect,
    looks: crate::layout::Guides,
    guides: &[Guide],
    session: u32,
) {
    let zone = bounds.translate(area.min.to_vec2());
    let painter = context
        .layer_painter(LayerId::new(
            Order::Foreground,
            Id::new(("play-guides", session)),
        ))
        .with_clip_rect(zone);
    grid_lines(context, &painter, zone, looks);
    let accent = theme::color(context, T::Accent);
    painter.rect_stroke(
        zone.shrink(1.0),
        0.0,
        Stroke::new(2.0, accent.gamma_multiply(0.5)),
        egui::StrokeKind::Inside,
    );
    let line = Stroke::new(1.5, accent);
    for guide in guides {
        if guide.vertical {
            painter.vline(area.min.x + guide.at, zone.y_range(), line);
        } else {
            painter.hline(zone.x_range(), area.min.y + guide.at, line);
        }
    }
}
