//! The wheel on the window with the keyboard: opened while its button is
//! held, aimed with a stick, fired, and drawn (`wheel.rs` is the ring and
//! its aiming).
//!
//! **Held, not pressed.** A button bound to `controller_wheel` (the default
//! wheel) or `controller_wheel:<name>` holds that wheel open; an analog
//! trigger opens it pulled past `trigger_open_pct` and lets it go only
//! under `trigger_close_pct`, so a trigger resting near the point does not
//! flicker it. Once open it stays at least `wheel_min_open_ms`: a button
//! that bounces is one hold.
//!
//! **Let go**, the committed leaf fires. A leaf fired keeps the wheel shut
//! for the rest of the hold, and nothing is aimed again until the stick has
//! been back in the middle. A fire inside `fire_debounce_ms` of the last
//! (never under 50) is not sent. While a wheel is open South acts on what
//! the stick is over now and East goes up out of a folder; every other
//! button is the wheel's, doing nothing.
//!
//! **The sticks.** A wheel is aimed by its own `stick`, else the one that
//! does not walk. While the wheel aiming with the walking stick is open,
//! and for `release_grace_ms` after it closes, that stick does not walk;
//! the stick that aimed does nothing else until it has been back in the
//! middle.
//!
//! **The portals wheel** is the room's ways out that are not the
//! compass's, from the map (a crossing Hydra walks itself fired as its
//! `go2`), and its doors, gates and the like by their nouns.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use super::interact::placed;
use super::wheel::{self, Open, Slice, View};
use super::{Binds, Bound, Pad, stick};
use crate::keys::Macro;

/// The least between two fires, whatever the tuning says.
const DEBOUNCE_FLOOR: Duration = Duration::from_millis(50);

/// The nouns a thing in the room is a way through by.
const PORTAL_NOUNS: [&str; 18] = [
    "door", "gate", "arch", "archway", "portal", "stair", "stairs", "stairway", "steps", "ladder",
    "trapdoor", "opening", "entrance", "path", "trail", "bridge", "ramp", "curtain",
];

/// The stick the last wheel was aimed with: the right, and the walking one.
#[derive(Clone, Copy, Debug, Default)]
struct Aimed {
    right: bool,
    walking: bool,
}

/// The wheel's own part of a frame.
#[derive(Debug, Default)]
pub(crate) struct Wheeling {
    /// The wheel open.
    pub(crate) open: Option<Open>,
    /// A leaf fired this hold: the wheel stays shut until its button is
    /// let go.
    fired: bool,
    /// The stick that aimed has not been back in the middle since a fire:
    /// a wheel opened now aims nothing until it is.
    spent: bool,
    opened_at: Option<Instant>,
    closed_at: Option<Instant>,
    last_fire: Option<Instant>,
    /// The stick that aimed has not been back in the middle since the
    /// wheel closed: it does nothing else.
    recentre: bool,
    /// The last wheel was aimed with the right stick, and with the walking
    /// one.
    aimed: Aimed,
    /// The analog triggers, `l2` and `r2`, 0 to 1.
    pub(super) triggers: (f32, f32),
}

/// What the wheel did: commands to send, Hydra's own to run, and words
/// for the story.
#[derive(Debug, Default)]
pub(crate) struct Fired {
    pub(crate) sent: Vec<Macro>,
    pub(crate) hydra: Vec<String>,
    pub(crate) said: Vec<String>,
}

/// The wheel named in `bound`: the default for none.
fn wheel_name(bound: &Bound) -> Option<&str> {
    match bound {
        Bound::Wheel(None) => Some(wheel::DEFAULT),
        Bound::Wheel(Some(name)) => Some(name),
        _ => None,
    }
}

impl Pad {
    /// The wheel whose button is held: by `held`, an analog trigger by how
    /// far it is pulled -- past the point to open, the wheel open or just
    /// fired kept while it is over the point to let go.
    pub(super) fn held_wheel(&self, binds: &Binds, held: &BTreeSet<&str>) -> Option<String> {
        let (open_at, close_at) = binds.tuning.trigger();
        let open_name = self.wheeling.open.as_ref().map(|open| open.name.as_str());
        binds.by_key.iter().find_map(|(key, bound)| {
            let name = wheel_name(bound)?;
            let pulled = match key.as_str() {
                "l2" => Some(self.wheeling.triggers.0),
                "r2" => Some(self.wheeling.triggers.1),
                _ => None,
            };
            let down = match pulled {
                Some(value) if open_name == Some(name) || self.wheeling.fired => value > close_at,
                Some(value) => value >= open_at,
                None => held.contains(key.as_str()),
            };
            down.then(|| name.to_owned())
        })
    }

    /// The ring of wheel `name` at `path` as shown; none for a wheel with
    /// no slices. The portals wheel is `portals` and the room's nouns.
    pub(super) fn view(
        binds: &Binds,
        name: &str,
        path: &[usize],
        (portals, state): (&[Slice], Option<&hydra_model::GameState>),
    ) -> Option<View> {
        let slices: Vec<Slice> = if name == wheel::PORTALS {
            if !path.is_empty() {
                return None;
            }
            portal_slices(portals, state)
        } else {
            binds.wheels.level(name, path)?.to_vec()
        };
        if slices.is_empty() {
            return None;
        }
        let start = binds
            .wheels
            .meta
            .get(name)
            .and_then(|meta| meta.start)
            .unwrap_or(0.0);
        Some(View::build(
            &slices,
            !path.is_empty(),
            &binds.tuning.back_slice,
            start,
        ))
    }

    /// Whether wheel `name` is aimed with the right stick.
    pub(super) fn aims_right(binds: &Binds, name: &str) -> bool {
        match binds
            .wheels
            .meta
            .get(name)
            .and_then(|meta| meta.stick.as_deref())
        {
            Some("right") => true,
            Some("left") => false,
            _ => !binds.tuning.walk_right,
        }
    }

    /// The wheel this frame, before the presses: opened while its button is
    /// held, let go and its committed leaf fired.
    pub(super) fn wheel_frame(
        &mut self,
        binds: &Binds,
        world: (&[Slice], Option<&hydra_model::GameState>),
        now: Instant,
        fired: &mut Fired,
    ) {
        let held = self.held.clone();
        let held_name = self.held_wheel(binds, &held);
        if held_name.is_none() && self.wheeling.fired {
            self.wheeling.fired = false;
        }
        let min_open = Duration::from_millis(u64::from(binds.tuning.wheel_min_open_ms));
        match (self.wheeling.open.is_some(), held_name) {
            (false, Some(name)) => {
                if !self.wheeling.fired && Self::view(binds, &name, &[], world).is_some() {
                    self.wheeling.open = Some(Open::new(&name, self.wheeling.spent));
                    self.wheeling.opened_at = Some(now);
                    self.wheeling.aimed.right = Self::aims_right(binds, &name);
                    self.wheeling.aimed.walking =
                        self.wheeling.aimed.right == binds.tuning.walk_right;
                }
            }
            (true, None) => {
                let bounce = self
                    .wheeling
                    .opened_at
                    .is_some_and(|at| now.duration_since(at) < min_open);
                if !bounce && let Some(open) = self.wheeling.open.take() {
                    let leaf = Self::view(binds, &open.name, &open.path, world)
                        .and_then(|view| open.aimed.and_then(|shown| view.leaf(shown).cloned()));
                    if let Some(leaf) = leaf {
                        self.fire(binds, &leaf, world.1, (now, fired));
                    }
                    self.wheeling.recentre = true;
                    self.wheeling.closed_at = Some(now);
                }
            }
            _ => {}
        }
    }

    /// The wheel aimed with the stick this frame, after the presses; a leaf
    /// that fires now (edge or retract) fired, the wheel shut.
    pub(super) fn wheel_aim(
        &mut self,
        binds: &Binds,
        world: (&[Slice], Option<&hydra_model::GameState>),
        now: Instant,
        fired: &mut Fired,
    ) {
        let Some((left, right)) = self.sticks else {
            return;
        };
        let aim = if self.wheeling.aimed.right {
            right
        } else {
            left
        };
        if self.wheeling.open.is_some() {
            let timing = binds.tuning.timing();
            let Some(open) = self.wheeling.open.as_mut() else {
                return;
            };
            let Some(view) = Self::view(binds, &open.name, &open.path, world) else {
                return;
            };
            if let Some(shown) = open.aim(&view, &timing, aim, now) {
                self.close_and_fire(binds, &view, shown, world.1, (now, fired));
            }
        }
        if stick::magnitude(aim) < stick::RELEASE {
            self.wheeling.recentre = false;
            self.wheeling.spent = false;
        }
    }

    /// A press while the wheel is open: South acts on what the stick is
    /// over, East goes up a folder; any other does nothing. Whether the
    /// wheel took it.
    pub(super) fn wheel_press(
        &mut self,
        binds: &Binds,
        button: &str,
        world: (&[Slice], Option<&hydra_model::GameState>),
        now: Instant,
        fired: &mut Fired,
    ) -> bool {
        let Some(open) = self.wheeling.open.as_mut() else {
            return false;
        };
        match button {
            "south" => {
                if let Some(view) = Self::view(binds, &open.name, &open.path, world)
                    && let Some(shown) = open.south(&view)
                {
                    self.close_and_fire(binds, &view, shown, world.1, (now, fired));
                }
            }
            "east" => {
                open.up();
            }
            _ => {}
        }
        true
    }

    /// The wheel open, drawn over `context`'s window.
    pub(crate) fn draw_wheel(
        &self,
        context: &egui::Context,
        binds: &Binds,
        window: &super::Window<'_>,
    ) {
        let Some(open) = &self.wheeling.open else {
            return;
        };
        let state = window.snapshot.map(|snapshot| &snapshot.state);
        if let Some(view) = Self::view(binds, &open.name, &open.path, (window.portals, state)) {
            draw(
                context,
                open,
                &view,
                &binds.tuning.timing(),
                self.wheeling.aimed.right,
            );
        }
    }

    /// Whether the wheel has the stick it aims with: open, or just fired,
    /// or closed and the stick not yet back in the middle.
    pub(super) fn wheel_has_aim(&self) -> bool {
        self.wheeling.open.is_some() || self.wheeling.fired || self.wheeling.recentre
    }

    /// Whether the walking stick is the wheel's now: it aims the wheel
    /// open, or the wheel it aimed closed under `release_grace_ms` ago.
    pub(super) fn wheel_has_walk(&self, binds: &Binds, now: Instant) -> bool {
        let up = self.wheeling.open.is_some() || self.wheeling.fired;
        let grace = Duration::from_millis(u64::from(binds.tuning.release_grace_ms));
        let in_grace = self
            .wheeling
            .closed_at
            .is_some_and(|at| now.duration_since(at) < grace);
        self.wheeling.aimed.walking && (up || in_grace)
    }

    fn close_and_fire(
        &mut self,
        binds: &Binds,
        view: &View,
        shown: usize,
        state: Option<&hydra_model::GameState>,
        (now, fired): (Instant, &mut Fired),
    ) {
        let Some(leaf) = view.leaf(shown).cloned() else {
            return;
        };
        self.wheeling.open = None;
        self.wheeling.fired = true;
        self.wheeling.recentre = true;
        self.wheeling.closed_at = Some(now);
        self.fire(binds, &leaf, state, (now, fired));
    }

    /// `leaf` fired: its command sent, the thing in interact mode's focus
    /// put in it, unless the last fire was too soon.
    fn fire(
        &mut self,
        binds: &Binds,
        leaf: &Slice,
        state: Option<&hydra_model::GameState>,
        (now, fired): (Instant, &mut Fired),
    ) {
        self.wheeling.spent = true;
        let debounce =
            Duration::from_millis(u64::from(binds.tuning.fire_debounce_ms)).max(DEBOUNCE_FLOOR);
        if self
            .wheeling
            .last_fire
            .is_some_and(|last| now.duration_since(last) < debounce)
        {
            return;
        }
        let focus = self.focused(state);
        let Some(command) = placed(&leaf.command, focus.as_ref()) else {
            fired
                .said
                .push("That slice needs a thing in interact mode's focus.".to_owned());
            return;
        };
        self.wheeling.last_fire = Some(now);
        if leaf.hydra {
            fired.hydra.push(command);
        } else {
            fired.sent.push(Macro::Send(command));
        }
    }
}

/// The portals wheel's slices: the map's `portals`, and the room's things
/// whose nouns are ways through, `go <noun>`, each once.
fn portal_slices(portals: &[Slice], state: Option<&hydra_model::GameState>) -> Vec<Slice> {
    let mut seen: BTreeSet<String> = portals
        .iter()
        .map(|slice| slice.label.to_ascii_lowercase())
        .collect();
    let mut slices = portals.to_vec();
    for item in state.iter().flat_map(|state| &state.room.objects) {
        let noun = item.noun.to_ascii_lowercase();
        if PORTAL_NOUNS.contains(&noun.as_str()) && seen.insert(noun.clone()) {
            slices.push(Slice {
                label: noun.clone(),
                command: format!("go {noun}"),
                ..Slice::default()
            });
        }
    }
    slices
}

/// The wheel open drawn over `context`'s window: its ring, the slice
/// committed strong, and a hint at its hub.
pub(crate) fn draw(
    context: &egui::Context,
    open: &Open,
    view: &View,
    timing: &wheel::Timing,
    right: bool,
) {
    let rect = context.content_rect();
    let centre = rect.center();
    let radius = (rect.height() * 0.28).clamp(90.0, 220.0);
    let selected = open.aimed;
    egui::Area::new(egui::Id::new("controller-wheel"))
        .order(egui::Order::Foreground)
        .fixed_pos(centre - egui::vec2(radius + 70.0, radius + 40.0))
        .interactable(false)
        .show(context, |ui| {
            let painter = ui.painter();
            let visuals = ui.visuals();
            let background = visuals.window_fill.gamma_multiply(0.92);
            let (outer, hub) = (radius + 34.0, 46.0);
            painter.circle_filled(centre, outer, background);
            painter.circle_stroke(
                centre,
                outer,
                egui::Stroke::new(1.0, visuals.window_stroke.color),
            );
            ring(
                painter,
                visuals,
                (centre, outer, hub, radius),
                view,
                selected,
                timing.deadzone,
            );
            painter.circle_filled(centre, hub, background);
            let stick = if right { "right stick" } else { "left stick" };
            let hint = match selected.and_then(|at| view.slices.get(at)) {
                Some(slice) if slice.is_folder() => format!("{}: hold to open", slice.label),
                Some(slice) => format!("let go to fire: {}", slice.command),
                None if !open.path.is_empty() => {
                    "hold on a slice · let go fires · middle cancels".to_owned()
                }
                None => format!("aim with the {stick}"),
            };
            painter.text(
                centre,
                egui::Align2::CENTER_CENTER,
                hint,
                egui::FontId::proportional(13.0),
                visuals.weak_text_color(),
            );
        });
}

/// A ring's wedges: each slice's tint from its floor to the rim (faint at
/// rest, strong while `selected`), the lines between them, the labels, and
/// an arc where a slice's own floor is further out than `deadzone`.
pub(super) fn ring(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    (centre, outer, hub, label_radius): (egui::Pos2, f32, f32, f32),
    view: &View,
    selected: Option<usize>,
    deadzone: f32,
) {
    // Screen angles are 0 along +x, y down; the ring's 0 is straight up.
    let angle = |at: usize| view.seats[at].centre().to_radians() - std::f32::consts::FRAC_PI_2;
    let width = |at: usize| view.seats[at].span.to_radians();
    let count = view.slices.len();
    for (at, slice) in view.slices.iter().enumerate() {
        let here = selected == Some(at);
        let tint = slice
            .color
            .as_deref()
            .and_then(|hex| egui::Color32::from_hex(hex).ok());
        let fill = match (tint, here) {
            (Some(tint), true) => tint.gamma_multiply(0.85),
            (Some(tint), false) => tint.gamma_multiply(0.22),
            (None, true) => visuals.selection.bg_fill,
            (None, false) => continue,
        };
        let floor = slice
            .inner
            .map_or(deadzone, |inner| f32::from(inner) / 100.0)
            .clamp(0.0, 1.0);
        let floor = hub + (outer - hub) * floor;
        let (from, to, steps) = if count == 1 {
            (0.0, std::f32::consts::TAU, 48)
        } else {
            (angle(at) - width(at) / 2.0, angle(at) + width(at) / 2.0, 16)
        };
        let mut mesh = egui::Mesh::default();
        for step in 0..=steps {
            #[expect(clippy::cast_precision_loss, reason = "a few steps")]
            let a = from + (to - from) * step as f32 / steps as f32;
            let towards = egui::vec2(a.cos(), a.sin());
            mesh.colored_vertex(centre + towards * floor, fill);
            mesh.colored_vertex(centre + towards * outer, fill);
            if step > 0 {
                let base = 2 * step;
                mesh.add_triangle(base - 2, base - 1, base);
                mesh.add_triangle(base - 1, base + 1, base);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }
    for (at, slice) in view.slices.iter().enumerate() {
        if count > 1 {
            let edge = angle(at) - width(at) / 2.0;
            let towards = egui::vec2(edge.cos(), edge.sin());
            painter.line_segment(
                [centre + towards * hub, centre + towards * outer],
                egui::Stroke::new(1.0, visuals.window_stroke.color),
            );
        }
        let here = selected == Some(at);
        let (color, size) = if slice.is_none_type() && !here {
            (visuals.weak_text_color(), 14.0)
        } else if here {
            (visuals.strong_text_color(), 18.0)
        } else {
            (visuals.text_color(), 14.0)
        };
        let label = if slice.is_folder() {
            format!("{} >", slice.label)
        } else if slice.is_none_type() && slice.label.is_empty() {
            "·".to_owned()
        } else {
            slice.label.clone()
        };
        let at_label = centre + egui::vec2(angle(at).cos(), angle(at).sin()) * label_radius;
        painter.text(
            at_label,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(size),
            color,
        );
    }
    let floor_stroke = egui::Stroke::new(1.5, visuals.warn_fg_color.gamma_multiply(0.8));
    for (at, slice) in view.slices.iter().enumerate() {
        let Some(inner) = slice.inner else {
            continue;
        };
        let floor = (f32::from(inner) / 100.0).clamp(0.0, 1.0);
        if floor <= deadzone + 1e-3 {
            continue;
        }
        let radius = hub + (outer - hub) * floor;
        let (from, to) = (angle(at) - width(at) / 2.0, angle(at) + width(at) / 2.0);
        let points: Vec<egui::Pos2> = (0..=12)
            .map(|step| {
                #[expect(clippy::cast_precision_loss, reason = "twelve steps")]
                let a = from + (to - from) * step as f32 / 12.0;
                centre + egui::vec2(a.cos(), a.sin()) * radius
            })
            .collect();
        painter.add(egui::Shape::line(points, floor_stroke));
    }
}
