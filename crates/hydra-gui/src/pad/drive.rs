//! The pad's frame done on the play window with the keyboard: its presses
//! and its two sticks.
//!
//! **While a menu is open** the pad moves in it: the d-pad up and down,
//! South chooses, East closes; in an object's menu the entry marked is
//! Hydra's own, in any other egui's keyboard focus moves. A button bound to
//! `menu_up`, `menu_down`, `menu_left`, `menu_right`, `interact_select` or
//! `menu_cancel` takes that part from the d-pad, South or East; East closes
//! a menu whatever else it is bound to. No stick walks while one is open.
//!
//! **In interact mode** the d-pad steps the focus, up and down within a
//! kind and left and right from kind to kind; South (or `interact_select`)
//! acts on it, East (or `menu_cancel`) leaves, as does the `interact_mode`
//! button. The other stick steps it too, up and down from kind to kind and
//! left and right within one. The mode's line shows at the window's foot,
//! and the focused thing's links are marked wherever they are drawn.
//!
//! **Otherwise** a press does its bind; a macro naming `<target_id>` or
//! `<target_noun>` is the thing in interact mode's focus, and with none is
//! not sent. The walking stick walks a step each time it is pushed a new
//! way, eight ways; the other scrolls the window in use, faster further
//! out, unless the pointer's wheel is scrolling. A stick a pad has just
//! connected scrolls only once seen in the middle, and one whose place has
//! not changed at all for [`STUCK`] does not: a driver can leave a stick
//! reading pushed when it is not.

use std::time::{Duration, Instant};

use egui::{Id, Key};
use hydra_session::Snapshot;
use hydra_ui::Story;

use super::interact::{Act, Interact, placed};
use super::{Binds, Bound, Menu, Pad, stick};
use crate::keys::Macro;
use crate::play::{MenuNav, Play};
use crate::widget::Scroll;

/// How long a stick may read the very same place before it is taken for
/// stuck.
const STUCK: Duration = Duration::from_secs(2);

/// The scrolling stick: seen in the middle since a pad connected, and its
/// last place and since when.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Aim {
    centred: bool,
    last: Option<((f32, f32), Instant)>,
}

impl Aim {
    /// Whether the stick at `at` may scroll, at `now`.
    fn trusted(&mut self, at: (f32, f32), now: Instant) -> bool {
        if stick::magnitude(at) < 0.15 {
            self.centred = true;
        }
        let since = match self.last {
            Some((was, since)) if was == at => since,
            _ => {
                self.last = Some((at, now));
                now
            }
        };
        self.centred && now.duration_since(since) < STUCK
    }
}

/// The window the pad drives, as the frame has it.
pub(crate) struct Window<'a> {
    /// Its session.
    pub(crate) session: u32,
    /// Its character's state.
    pub(crate) snapshot: Option<&'a Snapshot>,
    /// Its story.
    pub(crate) story: &'a Story,
    /// The ways out of its room the map knows, as the portals wheel's
    /// slices.
    pub(crate) portals: &'a [super::Slice],
}

/// What the pad did on the window: the macros to do as a key's, and what
/// to say in its story.
#[derive(Debug, Default)]
pub(crate) struct Driven {
    pub(crate) made: Vec<Macro>,
    /// Hydra's own commands, to run with the command symbol before them.
    pub(crate) hydra: Vec<String>,
    pub(crate) said: Vec<String>,
}

/// Where the thing interact mode has in focus is kept, for the window of
/// `viewport`, for its links to be marked.
pub(crate) fn focus_id(viewport: egui::ViewportId) -> Id {
    Id::new("interact-focus").with(viewport)
}

/// The id of the thing interact mode has in focus on `context`'s window.
pub(crate) fn focus_of(context: &egui::Context) -> Option<String> {
    let id = focus_id(context.viewport_id());
    context.data(|data| data.get_temp::<String>(id))
}

/// A part a button plays in a menu or in interact mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Up,
    Down,
    Left,
    Right,
    Select,
    Cancel,
}

/// The part `button` plays, by `binds`: the one it is bound to, or, for a
/// d-pad button, South or East, its own unless another button took it.
fn part(binds: &Binds, button: &str) -> Option<Part> {
    let of = |bound: &Bound| match bound {
        Bound::Menu(Menu::Up) => Some(Part::Up),
        Bound::Menu(Menu::Down) => Some(Part::Down),
        Bound::Menu(Menu::Left) => Some(Part::Left),
        Bound::Menu(Menu::Right) => Some(Part::Right),
        Bound::Menu(Menu::Cancel) => Some(Part::Cancel),
        Bound::InteractSelect => Some(Part::Select),
        _ => None,
    };
    if let Some(part) = binds.by_key.get(button).and_then(of) {
        return Some(part);
    }
    let own = match button {
        "dpad_up" => Part::Up,
        "dpad_down" => Part::Down,
        "dpad_left" => Part::Left,
        "dpad_right" => Part::Right,
        "south" => Part::Select,
        "east" => Part::Cancel,
        _ => return None,
    };
    let taken = binds.by_key.values().filter_map(of).any(|part| part == own);
    (!taken).then_some(own)
}

impl Pad {
    /// The pad's frame done on the play window `play`, by `binds`.
    pub(crate) fn drive(
        &mut self,
        context: &egui::Context,
        binds: &Binds,
        play: &mut Play,
        window: &Window<'_>,
    ) -> Driven {
        let mut driven = Driven::default();
        let state = window.snapshot.map(|snapshot| &snapshot.state);
        if self
            .interact
            .as_ref()
            .is_some_and(|(session, _)| *session != window.session)
        {
            self.interact = None;
        }
        let menu = play.menu_open(context);
        let now = self.now.unwrap_or_else(Instant::now);
        let world = (window.portals, state);
        let mut fired = super::wheeling::Fired::default();
        self.wheel_frame(binds, world, now, &mut fired);
        for press in std::mem::take(&mut self.presses) {
            if self.wheel_press(binds, press.button, world, now, &mut fired) {
                continue;
            }
            let bound = binds.pressed(press.button, &press.held).cloned();
            if menu {
                if let Some(part) = part(binds, press.button) {
                    in_menu(context, play, part);
                    continue;
                }
                if press.button == "east" {
                    in_menu(context, play, Part::Cancel);
                    continue;
                }
            }
            if bound == Some(Bound::InteractMode) {
                self.interact = if self.interact.take().is_some() {
                    None
                } else {
                    let begun = state.and_then(Interact::begin);
                    if begun.is_none() {
                        driven.said.push("Interact: nothing here.".to_owned());
                    }
                    begun.map(|begun| (window.session, begun))
                };
                continue;
            }
            if self.interact.is_some()
                && let Some(state) = state
                && let Some(part) = part(binds, press.button)
            {
                self.interacting(context, play, window, state, part, &mut driven);
                continue;
            }
            match bound {
                Some(Bound::Does(Macro::Send(text))) => {
                    let focus = self.focused(state);
                    match placed(&text, focus.as_ref()) {
                        Some(text) => driven.made.push(Macro::Send(text)),
                        None => driven
                            .said
                            .push("That needs a thing in interact mode's focus.".to_owned()),
                    }
                }
                Some(Bound::Does(Macro::Act(action)))
                    if action.on_input() && !play.typing(context) => {}
                Some(Bound::Does(made)) => driven.made.push(made),
                Some(Bound::Overlay) => self.legend = !self.legend,
                _ => {}
            }
        }
        self.wheel_aim(binds, world, now, &mut fired);
        self.sticks(context, binds, play, (state, menu, now), &mut driven);
        driven.made.extend(fired.sent);
        driven.hydra = fired.hydra;
        driven.said.extend(fired.said);
        let focus = self
            .interact
            .as_mut()
            .zip(state)
            .and_then(|((_, interact), state)| interact.exist(state));
        let id = focus_id(context.viewport_id());
        context.data_mut(|data| match focus {
            Some(exist) => {
                data.insert_temp(id, exist);
            }
            None => data.remove::<String>(id),
        });
        driven
    }

    /// The thing in interact mode's focus, in the room `state` knows.
    pub(super) fn focused(
        &mut self,
        state: Option<&hydra_model::GameState>,
    ) -> Option<super::interact::Thing> {
        let (_, interact) = self.interact.as_mut()?;
        interact.focus(state?).map(|(.., thing)| thing)
    }

    /// A button's `part` in interact mode.
    fn interacting(
        &mut self,
        context: &egui::Context,
        play: &mut Play,
        window: &Window<'_>,
        state: &hydra_model::GameState,
        part: Part,
        driven: &mut Driven,
    ) {
        let Some((_, interact)) = self.interact.as_mut() else {
            return;
        };
        match part {
            Part::Up => interact.step(state, -1),
            Part::Down => interact.step(state, 1),
            Part::Left => interact.step_kind(state, -1),
            Part::Right => interact.step_kind(state, 1),
            Part::Cancel => self.interact = None,
            Part::Select => match interact.focus(state).map(|(.., thing)| thing.act) {
                Some(Act::Menu { exist, noun }) => {
                    let at = context.content_rect().center();
                    play.ask_menu(
                        context,
                        (&exist, &noun, at),
                        (window.snapshot, window.story),
                    );
                }
                Some(Act::Walk(way)) => {
                    driven.made.push(Macro::Send(way));
                    self.interact = None;
                }
                None => {}
            },
        }
    }

    /// The sticks this frame: the walking one walks, the other steps
    /// interact mode or scrolls; neither while a menu is open.
    fn sticks(
        &mut self,
        context: &egui::Context,
        binds: &Binds,
        play: &Play,
        (state, menu, now): (Option<&hydra_model::GameState>, bool, Instant),
        driven: &mut Driven,
    ) {
        let Some((left, right)) = self.sticks else {
            return;
        };
        let (walk, other) = if binds.tuning.walk_right {
            (right, left)
        } else {
            (left, right)
        };
        let walked = self.walking.step(walk, 8);
        let stepped = self.aiming.step(other, 4);
        if menu {
            return;
        }
        if let Some(way) = walked.filter(|_| !self.wheel_has_walk(binds, now)) {
            driven
                .made
                .push(Macro::Send(stick::COMPASS[way].to_owned()));
        }
        if !binds.tuning.other_scrolls || self.wheel_has_aim() {
            return;
        }
        if let Some((_, interact)) = self.interact.as_mut()
            && let Some(state) = state
        {
            // Up and down from kind to kind, left and right within one.
            match stepped {
                Some(0) => interact.step_kind(state, -1),
                Some(1) => interact.step(state, 1),
                Some(2) => interact.step_kind(state, 1),
                Some(3) => interact.step(state, -1),
                _ => {}
            }
            return;
        }
        let wheeled = context.input(|input| input.smooth_scroll_delta.y != 0.0);
        if self.aim.trusted(other, now) && !wheeled {
            let points = stick::scroll(other.1);
            if points != 0 {
                play.scroll_in_use(context, Scroll::By(points));
                context.request_repaint();
            }
        }
    }

    /// Interact mode's line at the foot of `context`'s window, when it is on
    /// for `session`.
    pub(crate) fn interact_line(
        &mut self,
        context: &egui::Context,
        session: u32,
        state: Option<&hydra_model::GameState>,
    ) {
        let Some((on, interact)) = self.interact.as_mut() else {
            return;
        };
        if *on != session {
            return;
        }
        let line = state.map_or_else(|| "Nothing here.".to_owned(), |state| interact.line(state));
        egui::Area::new(Id::new("interact-line"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -48.0))
            .interactable(false)
            .show(context, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("Interact");
                        ui.separator();
                        ui.label(line);
                        ui.separator();
                        ui.weak("d-pad or stick to move · South acts · East leaves");
                    });
                });
            });
    }
}

/// A button's `part` in the menu open on `play`: Hydra's own in an object's
/// menu, egui's keyboard focus in any other.
fn in_menu(context: &egui::Context, play: &mut Play, part: Part) {
    if play.object_menu_shown() {
        let nav = match part {
            Part::Up | Part::Left => MenuNav::Up,
            Part::Down | Part::Right => MenuNav::Down,
            Part::Select => MenuNav::Choose,
            Part::Cancel => MenuNav::Close,
        };
        play.menu_nav(nav);
        return;
    }
    let key = |key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    match part {
        Part::Up | Part::Left => {
            context.memory_mut(|memory| memory.move_focus(egui::FocusDirection::Previous));
        }
        Part::Down | Part::Right => {
            context.memory_mut(|memory| memory.move_focus(egui::FocusDirection::Next));
        }
        Part::Select => context.input_mut(|input| input.events.push(key(Key::Enter))),
        Part::Cancel => context.input_mut(|input| input.events.push(key(Key::Escape))),
    }
}
