//! Where each window was, kept: the hub, every play window and every log
//! window open where the player last left them, at the size they left them.
//!
//! One file in the data folder, `windows.json`, a place per window by a key:
//! `hub`, `settings`, `play:GS3:nisugi`, `log:GS3:nisugi`. A play window is
//! kept by game and name, as its layout is, so it comes back after a restart
//! as well as after a close.
//!
//! A character started with a team keeps its windows where that team puts
//! them, under the team's own key: `team:hunt:play:GS3:nisugi`. The first
//! time a team starts it, a window opens where the character's own goes.
//!
//! # A window is placed once, as it opens
//!
//! egui sends a window its builder's position and size again whenever the
//! builder changes. So the place a window opened with is the one its builder
//! keeps for as long as it stays open ([`Placements::builder`]), and where
//! the player moves it is only noted ([`Placements::note`]). Were the
//! builder to follow the window, every drag would be answered with a move to
//! where it already was, a frame late.
//!
//! # Kept with its zoom
//!
//! egui's points are the system's divided by the zoom, and a window is made
//! at the zoom egui draws at that moment: the hub's before Hydra's zoom is
//! worn, at 1, and a play window opened in the first frame too, as a team
//! started while Hydra rests opens them. So a place is kept with the zoom
//! it was noted at ([`Place::zoom`]) and opens converted to the zoom the
//! window is made at ([`Placements::drawn_at`]); kept as points alone, a
//! window made at 1 and noted at 1.1 came back a tenth smaller, and nearer
//! the screen's corner, each time.
//!
//! # Kept on top
//!
//! Every window shown through [`Placements::show`] -- the settings menu and
//! each editor -- has *Keep on top* along its top: ticked, the window stays
//! above every other window on the screen, so it is not lost behind a play
//! window. It is kept with the window's place ([`Place::on_top`]), and the
//! window opens on top again next time.
//!
//! # Written a moment after it settles
//!
//! A drag is many frames. The file is written once the place has been still
//! for [`SETTLE`], and when a window closes; not on every frame.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The file, in the data folder.
pub(crate) const FILE: &str = "windows.json";

/// How long a place must stay still before it is written.
pub(crate) const SETTLE: Duration = Duration::from_secs(1);

/// Where one window was, in egui points at [`Self::zoom`]: its outer
/// corner, its inner size, and whether it was maximised.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Place {
    /// The outer top-left corner, across all monitors.
    pub(crate) x: f32,
    /// The outer top-left corner, across all monitors.
    pub(crate) y: f32,
    /// The inner width.
    pub(crate) width: f32,
    /// The inner height.
    pub(crate) height: f32,
    /// Maximised: the corner and size are where it goes when it is not.
    #[serde(default)]
    pub(crate) maximized: bool,
    /// The zoom egui drew at as the place was noted. `None` in a place
    /// kept before the zoom was: noted at the zoom worn when it is read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) zoom: Option<f32>,
    /// Kept above every other window on the screen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) on_top: bool,
}

impl Place {
    /// This place in points at `zoom`, the zoom a window is made at;
    /// `worn`, the zoom it was noted at when it does not say.
    fn at(self, zoom: f32, worn: f32) -> Self {
        let scale = self.zoom.unwrap_or(worn) / zoom;
        Self {
            x: self.x * scale,
            y: self.y * scale,
            width: self.width * scale,
            height: self.height * scale,
            maximized: self.maximized,
            zoom: Some(zoom),
            on_top: self.on_top,
        }
    }
}

/// Every window's place, kept.
#[derive(Debug, Default)]
pub(crate) struct Placements {
    /// Where they are written; `None`, and they are only held.
    file: Option<PathBuf>,
    kept: BTreeMap<String, Place>,
    /// The zoom worn as the file was read, which a place kept without its
    /// own was noted at; `None`, 1.
    worn: Option<f32>,
    /// The zoom egui draws at this frame: what a window opening now is
    /// made at, and what a place noted now is in; `None`, 1.
    drawing: Option<f32>,
    /// The place each open window opened with, fixed until it closes.
    opened: BTreeMap<String, Option<Place>>,
    /// The viewport of each open window, by key, so every one can be moved.
    ids: BTreeMap<String, egui::ViewportId>,
    /// The windows kept on top, by key: what the places say as the file is
    /// read, and what the player ticks since, a window with no place yet
    /// among them.
    pinned: BTreeSet<String>,
    /// A place changed and is not yet written: when.
    changed: Option<Instant>,
    /// The writes, off the window's thread.
    saves: crate::store::Later,
}

/// The key a character's window is kept by: `play:GS3:nisugi`.
#[must_use]
pub(crate) fn key(kind: &str, game: &str, name: &str) -> String {
    format!("{kind}:{game}:{}", name.to_lowercase())
}

/// The key `seat`'s window of `kind` is kept by: its character's own
/// ([`key`]), or, started with a team, the team's: `team:hunt:play:GS3:nisugi`.
#[must_use]
pub(crate) fn seat_key(kind: &str, seat: &crate::seat::Seat) -> String {
    let own = key(kind, &seat.game, &seat.name);
    match seat.team() {
        Some(team) => format!("team:{}:{own}", team.to_lowercase()),
        None => own,
    }
}

/// The character's own key under a team's (`team:hunt:play:GS3:nisugi` is
/// `play:GS3:nisugi`): where its window opens the first time the team
/// starts it.
fn own_key(key: &str) -> Option<&str> {
    let (_team, own) = key.strip_prefix("team:")?.split_once(':')?;
    Some(own)
}

impl Placements {
    /// The places kept in `data`'s file. A missing or unreadable file keeps
    /// nothing, and every window opens at its default.
    #[must_use]
    pub(crate) fn load(data: &Path) -> Self {
        let file = data.join(FILE);
        let kept: BTreeMap<String, Place> = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let pinned = kept
            .iter()
            .filter(|(_, place)| place.on_top)
            .map(|(key, _)| key.clone())
            .collect();
        Self {
            file: Some(file),
            kept,
            pinned,
            worn: Some(crate::own::Own::load(data).zoom()),
            ..Self::default()
        }
    }

    /// egui draws at `zoom` this frame: said each frame, before any window
    /// is shown. Until it is, 1, as eframe makes the hub's window.
    pub(crate) fn drawn_at(&mut self, zoom: f32) {
        self.drawing = Some(zoom);
    }

    /// The builder for the window `key`: where it was last, or `size` at the
    /// system's choice of place the first time. A team's window with no
    /// place yet opens where its character's own was. Its place is fixed
    /// while it stays open; whether it is on top follows the player's tick,
    /// which egui sends to the open window as it changes.
    pub(crate) fn builder(&mut self, key: &str, size: [f32; 2]) -> egui::ViewportBuilder {
        let (kept, zoom, worn) = (
            &self.kept,
            self.drawing.unwrap_or(1.0),
            self.worn.unwrap_or(1.0),
        );
        let place = *self.opened.entry(key.to_owned()).or_insert_with(|| {
            kept.get(key)
                .or_else(|| own_key(key).and_then(|own| kept.get(own)))
                .map(|place| place.at(zoom, worn))
        });
        let level = if self.pinned.contains(key) {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        let builder = egui::ViewportBuilder::default()
            .with_window_level(level)
            .with_icon(crate::badge::icon());
        match place {
            Some(place) => builder
                .with_position([place.x, place.y])
                .with_inner_size([place.width, place.height])
                .with_maximized(place.maximized),
            None => builder.with_inner_size(size),
        }
    }

    /// Show the framed window `key`, `size` the first time and where it
    /// was since, `draw` run on each of egui's passes, and say whether the
    /// system asked to close it: its place is noted after the passes, and
    /// written when it closes. Every framed window is shown through here.
    ///
    /// **What every pass asks, `draw` keeps.** egui may draw a window's
    /// frame more than once and keep only the last pass
    /// (`Context::run_ui`), as when a layout settles -- a new window's
    /// first frame -- and a click or a key is in the first pass alone. A
    /// request made in a pass thrown away would be noted as asked for and
    /// never sent: the settings menu's first opening would wait for a
    /// character's pages that never come. So `draw` adds what it asks to
    /// something outside itself, and the caller takes it after.
    pub(crate) fn show(
        &mut self,
        context: &egui::Context,
        key: &str,
        id: egui::ViewportId,
        (size, title): ([f32; 2], String),
        mut draw: impl FnMut(&mut egui::Ui),
    ) -> bool {
        let builder = self.builder(key, size).with_title(title);
        self.opened_as(key, id);
        let (mut closed, mut seen) = (false, None);
        let mut on_top = self.pinned.contains(key);
        context.show_viewport_immediate(id, builder, |ui, _class| {
            closed |= ui.input(|input| input.viewport().close_requested());
            seen = Some(ui.input(|input| input.viewport().clone()));
            keep_on_top(ui, key, &mut on_top);
            draw(ui);
        });
        let now = Instant::now();
        if on_top != self.pinned.contains(key) {
            self.pin(key, on_top, now);
        }
        if let Some(seen) = &seen {
            self.note(key, seen, now);
        }
        if closed {
            self.closed(key);
        }
        closed
    }

    /// Where the window `key` is now, as its viewport says: noted, and
    /// written once it settles. A minimised window, or one whose system
    /// will not say where it is (Wayland), changes nothing.
    pub(crate) fn note(&mut self, key: &str, seen: &egui::ViewportInfo, now: Instant) {
        if seen.minimized == Some(true) {
            return;
        }
        let maximized = seen.maximized == Some(true);
        // Maximised, the window fills the screen: keep where it goes back
        // to, and that it was maximised.
        let on_top = self.pinned.contains(key);
        let place = if let (true, Some(before)) = (maximized, self.kept.get(key)) {
            Place {
                maximized: true,
                on_top,
                ..*before
            }
        } else {
            let (Some(outer), Some(inner)) = (seen.outer_rect, seen.inner_rect) else {
                return;
            };
            Place {
                x: outer.min.x,
                y: outer.min.y,
                width: inner.width(),
                height: inner.height(),
                maximized,
                zoom: Some(self.drawing.unwrap_or(1.0)),
                on_top,
            }
        };
        if self.kept.get(key) != Some(&place) {
            self.kept.insert(key.to_owned(), place);
            self.changed = Some(now);
        }
    }

    /// The window `key` kept on top, or not: at once, and with its place
    /// once that settles.
    pub(crate) fn pin(&mut self, key: &str, on_top: bool, now: Instant) {
        if on_top {
            self.pinned.insert(key.to_owned());
        } else {
            self.pinned.remove(key);
        }
        if let Some(place) = self.kept.get_mut(key) {
            place.on_top = on_top;
            self.changed = Some(now);
        }
    }

    /// The window `key` closed: it opens where it was next time, and its
    /// place is written now.
    pub(crate) fn closed(&mut self, key: &str) {
        self.opened.remove(key);
        self.ids.remove(key);
        if self.changed.is_some() {
            self.save();
        }
    }

    /// The window `key` is open as the viewport `id`: a play window, which
    /// is shown by its own code rather than [`Self::show`].
    pub(crate) fn opened_as(&mut self, key: &str, id: egui::ViewportId) {
        self.ids.insert(key.to_owned(), id);
    }

    /// Every window brought back on the screen: the hub to the corner of
    /// the primary monitor, each open window a step further in, none
    /// maximised; and every kept place forgotten, so a window not open now
    /// opens where the system puts it. The places are noted again as the
    /// windows settle. How many windows were moved, the hub among them.
    pub(crate) fn gather(&mut self, context: &egui::Context, now: Instant) -> usize {
        const CORNER: f32 = 40.0;
        const STEP: f32 = 30.0;
        let at = |n: usize| {
            let offset = CORNER + STEP * f32::from(u8::try_from(n).unwrap_or(u8::MAX));
            egui::pos2(offset, offset)
        };
        context.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        context.send_viewport_cmd(egui::ViewportCommand::OuterPosition(at(0)));
        for (n, id) in self.ids.values().enumerate() {
            context.send_viewport_cmd_to(*id, egui::ViewportCommand::Maximized(false));
            context.send_viewport_cmd_to(*id, egui::ViewportCommand::OuterPosition(at(n + 1)));
        }
        self.kept.clear();
        self.changed = Some(now);
        self.ids.len() + 1
    }

    /// Write what changed if it has been still for [`SETTLE`]; otherwise
    /// how long until it will have been, for the window to wake then.
    pub(crate) fn save_due(&mut self, now: Instant) -> Option<Duration> {
        let changed = self.changed?;
        let left = SETTLE.saturating_sub(now.saturating_duration_since(changed));
        if left.is_zero() {
            self.save();
            None
        } else {
            Some(left)
        }
    }

    /// Write every place kept. A failure is not worth stopping for: the
    /// windows open at their defaults next time, as they did before.
    pub(crate) fn save(&mut self) {
        self.changed = None;
        let Some(file) = &self.file else { return };
        let Some(data) = file.parent() else { return };
        if let Ok(text) = serde_json::to_string_pretty(&self.kept) {
            // A file there that `load` could not read is kept beside, not
            // written over: a hand edit that broke it, or a later build's.
            self.saves
                .write_keeping_unread(data, file.clone(), text.into_bytes(), Self::reads);
        }
    }

    /// Whether `text` reads as the places this build keeps.
    fn reads(text: &str) -> bool {
        serde_json::from_str::<BTreeMap<String, Place>>(text).is_ok()
    }

    /// Where the window `key` was last, if anywhere.
    #[cfg(test)]
    pub(crate) fn kept(&self, key: &str) -> Option<Place> {
        self.kept.get(key).copied()
    }
}

/// *Keep on top*, along the top of the window `key`, ticking `on_top`.
fn keep_on_top(ui: &mut egui::Ui, key: &str, on_top: &mut bool) {
    egui::Panel::top(egui::Id::new(("keep-on-top", key))).show(ui, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.checkbox(on_top, "Keep on top")
                .on_hover_text("Keep this window above every other window on the screen.");
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ticked, a window is on top at once, stays so as it is moved, and
    /// opens on top after Hydra starts again; unticked, it is not.
    #[test]
    fn a_window_kept_on_top_opens_on_top_again() {
        let data = folder("on-top");
        let key = "settings";
        let now = Instant::now();
        let level = |places: &mut Placements| places.builder(key, [760.0, 560.0]).window_level;
        let mut places = Placements::load(&data);
        assert_eq!(level(&mut places), Some(egui::WindowLevel::Normal));
        places.note(key, &seen(100.0, 100.0, 760.0, 560.0), now);
        places.pin(key, true, now);
        assert_eq!(
            level(&mut places),
            Some(egui::WindowLevel::AlwaysOnTop),
            "at once"
        );
        places.note(key, &seen(140.0, 120.0, 760.0, 560.0), now);
        places.closed(key);
        let mut restarted = Placements::load(&data);
        assert_eq!(
            level(&mut restarted),
            Some(egui::WindowLevel::AlwaysOnTop),
            "kept with its place"
        );
        restarted.pin(key, false, now);
        restarted.save();
        let mut again = Placements::load(&data);
        assert_eq!(level(&mut again), Some(egui::WindowLevel::Normal));
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A window ticked before it has a place is on top all the same.
    #[test]
    fn a_window_with_no_place_yet_is_kept_on_top() {
        let mut places = Placements::default();
        places.pin("cards", true, Instant::now());
        assert_eq!(
            places.builder("cards", [700.0, 500.0]).window_level,
            Some(egui::WindowLevel::AlwaysOnTop)
        );
    }

    fn seen(x: f32, y: f32, w: f32, h: f32) -> egui::ViewportInfo {
        egui::ViewportInfo {
            outer_rect: Some(egui::Rect::from_min_size(
                egui::pos2(x, y),
                egui::vec2(w + 16.0, h + 39.0),
            )),
            inner_rect: Some(egui::Rect::from_min_size(
                egui::pos2(x + 8.0, y + 31.0),
                egui::vec2(w, h),
            )),
            minimized: Some(false),
            maximized: Some(false),
            ..egui::ViewportInfo::default()
        }
    }

    fn folder(name: &str) -> PathBuf {
        let data =
            std::env::temp_dir().join(format!("hydra-placement-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        data
    }

    /// Moved, sized and closed, a window opens there again: after a close,
    /// and after Hydra is started again.
    #[test]
    fn a_window_opens_where_it_was_left() {
        let data = folder("left");
        let key = key("play", "GS3", "Nisugi");
        let now = Instant::now();
        let mut places = Placements::load(&data);
        let first = places.builder(&key, [980.0, 680.0]);
        assert_eq!(first.position, None, "the first time, the system places it");
        assert_eq!(first.inner_size, Some(egui::vec2(980.0, 680.0)));

        places.note(&key, &seen(1200.0, -300.0, 700.0, 900.0), now);
        places.closed(&key);

        let again = places.builder(&key, [980.0, 680.0]);
        assert_eq!(again.position, Some(egui::pos2(1200.0, -300.0)));
        assert_eq!(again.inner_size, Some(egui::vec2(700.0, 900.0)));

        let restarted = Placements::load(&data).builder(&key, [980.0, 680.0]);
        assert_eq!(
            restarted.position,
            Some(egui::pos2(1200.0, -300.0)),
            "written at close"
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A character started with a team keeps its windows under the team's
    /// key. The first time, a window opens where the character's own went;
    /// moved, it is kept for that team, and the character's own place is
    /// left where it was.
    #[test]
    fn a_teams_window_opens_where_its_own_went_then_keeps_its_own_place() {
        let (seat, _lines) = crate::seat::Seat::idle(1, "Nisugi");
        let own = seat_key("play", &seat);
        assert_eq!(own, "play:GS3:nisugi");
        seat.in_team("Hunt".to_owned());
        let team = seat_key("play", &seat);
        assert_eq!(team, "team:hunt:play:GS3:nisugi");

        let now = Instant::now();
        let mut places = Placements::default();
        places.builder(&own, [980.0, 680.0]);
        places.note(&own, &seen(100.0, 50.0, 800.0, 600.0), now);
        places.closed(&own);

        let first = places.builder(&team, [980.0, 680.0]);
        assert_eq!(
            first.position,
            Some(egui::pos2(100.0, 50.0)),
            "where its own went"
        );
        places.note(&team, &seen(900.0, 50.0, 500.0, 400.0), now);
        places.closed(&team);

        let again = places.builder(&team, [980.0, 680.0]);
        assert_eq!(
            again.position,
            Some(egui::pos2(900.0, 50.0)),
            "the team's own"
        );
        let alone = places.builder(&own, [980.0, 680.0]);
        assert_eq!(
            alone.position,
            Some(egui::pos2(100.0, 50.0)),
            "its own, unmoved"
        );
    }

    /// Noted at one zoom and made in a frame drawn at another, as the hub
    /// and a resting team's windows are made at 1, a window opens where it
    /// was: egui makes it at points times the zoom.
    #[test]
    fn a_window_made_at_another_zoom_opens_where_it_was() {
        let key = key("play", "GS3", "Nisugi");
        let now = Instant::now();
        let mut places = Placements::default();
        places.drawn_at(1.25);
        places.builder(&key, [980.0, 680.0]);
        places.note(&key, &seen(100.0, 40.0, 800.0, 600.0), now);
        places.closed(&key);

        places.drawn_at(1.0);
        let made = places.builder(&key, [980.0, 680.0]);
        assert_eq!(made.position, Some(egui::pos2(125.0, 50.0)));
        assert_eq!(made.inner_size, Some(egui::vec2(1000.0, 750.0)));
        places.closed(&key);

        places.drawn_at(1.25);
        let again = places.builder(&key, [980.0, 680.0]);
        assert_eq!(again.position, Some(egui::pos2(100.0, 40.0)), "unchanged");
    }

    /// A place kept before places said their zoom is taken at the zoom worn
    /// as the file is read.
    #[test]
    fn a_place_kept_without_its_zoom_is_at_the_zoom_worn() {
        let data = folder("worn");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join(crate::own::FILE), "zoom = 1.25\n").unwrap();
        std::fs::write(
            data.join(FILE),
            r#"{"hub": {"x": 100.0, "y": 40.0, "width": 400.0, "height": 300.0}}"#,
        )
        .unwrap();
        // eframe makes the hub at 1.
        let hub = Placements::load(&data).builder("hub", [660.0, 520.0]);
        assert_eq!(hub.position, Some(egui::pos2(125.0, 50.0)));
        assert_eq!(hub.inner_size, Some(egui::vec2(500.0, 375.0)));
        let _ = std::fs::remove_dir_all(&data);
    }

    /// While a window stays open its builder does not follow it, or every
    /// drag would be answered with a move a frame late.
    #[test]
    fn an_open_windows_builder_stays_as_it_opened() {
        let key = key("log", "GS3", "Nisugi");
        let now = Instant::now();
        let mut places = Placements::default();
        let opened = places.builder(&key, [1000.0, 640.0]);
        places.note(&key, &seen(10.0, 20.0, 500.0, 400.0), now);
        assert_eq!(places.builder(&key, [1000.0, 640.0]), opened);
        assert_eq!(
            places.kept(&key).map(|p| (p.x, p.y)),
            Some((10.0, 20.0)),
            "but where it went is noted"
        );
    }

    /// Minimised says nothing of where it will come back; maximised keeps
    /// where it goes back to.
    #[test]
    fn minimised_changes_nothing_and_maximised_keeps_where_it_returns() {
        let key = "settings";
        let now = Instant::now();
        let mut places = Placements::default();
        places.note(key, &seen(100.0, 100.0, 760.0, 560.0), now);

        let mut minimised = seen(-32000.0, -32000.0, 160.0, 28.0);
        minimised.minimized = Some(true);
        places.note(key, &minimised, now);
        assert_eq!(places.kept(key).map(|p| p.x), Some(100.0));

        let mut maximised = seen(0.0, 0.0, 2560.0, 1400.0);
        maximised.maximized = Some(true);
        places.note(key, &maximised, now);
        let kept = places.kept(key).expect("kept");
        assert!(kept.maximized);
        assert_eq!((kept.x, kept.width), (100.0, 760.0));
    }

    /// A drag is written once it has been still a moment, not every frame.
    #[test]
    fn a_place_is_written_once_it_settles() {
        let data = folder("settle");
        let now = Instant::now();
        let mut places = Placements::load(&data);
        places.note("hub", &seen(5.0, 5.0, 560.0, 720.0), now);
        assert_eq!(places.save_due(now), Some(SETTLE));
        assert!(!data.join(FILE).exists());
        assert_eq!(places.save_due(now + SETTLE), None);
        assert!(data.join(FILE).exists());
        assert_eq!(
            places.save_due(now + SETTLE * 2),
            None,
            "nothing more to write"
        );
        let _ = std::fs::remove_dir_all(&data);
    }
}

#[cfg(test)]
mod unread_tests {
    use super::*;

    /// A places file that does not read is kept beside as `.unread` when the
    /// next save lands, never written over.
    #[test]
    fn a_places_file_that_does_not_read_is_kept_aside() {
        let data = std::env::temp_dir().join(format!("hydra-places-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).expect("its folder");
        std::fs::write(data.join(FILE), "not json").expect("broken");
        let mut placements = Placements::load(&data);
        assert!(placements.kept.is_empty(), "read as nothing");
        placements.save();
        crate::store::flush();
        let aside = hydra_board::kept::unread(&data.join(FILE));
        assert_eq!(
            std::fs::read_to_string(&aside).ok().as_deref(),
            Some("not json")
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A gather moves the hub and every open window to the corner, each a
    /// step in, and forgets every kept place.
    #[test]
    fn a_gather_moves_every_open_window_and_forgets_the_places() {
        let mut placements = Placements::default();
        placements.kept.insert(
            "play:GS3:ashryn".to_owned(),
            Place {
                x: 9000.0,
                y: 9000.0,
                width: 900.0,
                height: 600.0,
                maximized: false,
                zoom: None,
                on_top: false,
            },
        );
        placements.opened_as("play:GS3:ashryn", egui::ViewportId::from_hash_of("ashryn"));
        placements.opened_as("settings", egui::ViewportId::from_hash_of("settings"));
        let context = egui::Context::default();
        let moved = placements.gather(&context, Instant::now());
        assert_eq!(moved, 3, "the hub and two windows");
        assert!(placements.kept.is_empty());
        assert!(placements.changed.is_some(), "written once it settles");
        placements.closed("settings");
        assert_eq!(placements.gather(&context, Instant::now()), 2);
    }
}
