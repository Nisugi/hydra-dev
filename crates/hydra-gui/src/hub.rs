//! The hub: every character this Hydra runs, at a glance, in four tabs --
//! *Live*, the characters whose connection is open or being retried;
//! *Closed*, those that stopped by themselves this run, with why, to
//! reconnect or remove; *Not launched*, the roster's characters not running;
//! and *New login*, a login by account (`launch.rs`).
//!
//! Blueprint: Cena's `cena-gui/src/hub.rs`, as the aborted Hydra had it,
//! less the merged feed and the Settings, Triggers, Theme, Log and Lich
//! buttons, which come with what they open. A card is drawn from its seat:
//! who, how it is connected, its four gauges, and what else a player glances
//! at -- roundtime, the room, the group. Cards tile across the tab, each as
//! wide as its four bars until a side is dragged, which sets every card's
//! width.

use hydra_model::state::group::Leader;
use hydra_session::State;
use hydra_ui::{HubRequest, Listing, PlayView, RosterCard};

use crate::bar::{Amount, Bar};
use crate::seat::Seat;
use crate::theme::{self, T};

/// Which of the hub's tabs is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    /// Characters whose connection is open, or being retried.
    #[default]
    Live,
    /// Characters that ended this run.
    Closed,
    /// The roster's characters not on the table.
    NotLaunched,
    /// A login by account, and the kept passwords.
    NewLogin,
}

/// What the player asked the hub for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HubAction {
    /// Something for the binary, the owner of the session table.
    Ask(HubRequest),
    /// Bring this session's play window up: open it, or to the front.
    Show(u32),
    /// Record the raw stream of each session started from now, or not.
    Record(bool),
    /// Open this session's character's log window.
    Log(u32),
    /// Keep each session's player log from its next login, or not.
    PlayerLog(bool),
}

/// What the hub shows this frame.
pub(crate) struct HubView<'a> {
    /// Every character seated, in the order it was started.
    pub(crate) seats: &'a [std::sync::Arc<Seat>],
    /// Characters the binary can start: on the roster, with a kept password,
    /// not running.
    pub(crate) offered: &'a [String],
    /// Every character on the roster.
    pub(crate) roster: &'a [RosterCard],
    /// The last account whose characters the login service listed.
    pub(crate) listing: Option<&'a Listing>,
    /// What the binary answered the last request, while it is shown.
    pub(crate) said: Option<&'a str>,
    /// Sessions started now record their raw stream.
    pub(crate) recording: bool,
    /// Sessions started now keep their player log.
    pub(crate) logging: bool,
}

/// The hub's own state, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct Hub {
    /// The tab showing.
    pub(crate) tab: Tab,
    /// Asking whether to shut Hydra down.
    confirming: bool,
    /// What the Not launched and New login tabs are typing, and the account
    /// logged in.
    launch: crate::launch::Launch,
    /// Every card's width, as the player last dragged it.
    pub(crate) card_width: CardWidth,
    /// What the window itself last had to say: a setting not kept.
    told: Option<String>,
}

/// A card's width inside its frame: its four bars and the gaps between
/// them, until the player drags a side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CardWidth(pub(crate) f32);

impl CardWidth {
    /// Four bars of 72 (`Bar`'s own width) and the three gaps between them.
    pub(crate) const FOUR_BARS: Self = Self(4.0 * 72.0 + 3.0 * 8.0);
    /// The narrowest a card is dragged to: its bars wrap below the default.
    pub(crate) const NARROWEST: f32 = 160.0;
}

impl Default for CardWidth {
    fn default() -> Self {
        Self::FOUR_BARS
    }
}

impl Hub {
    /// Say `why` under the header until it is said again: a setting the
    /// window could not keep.
    pub(crate) fn tell(&mut self, why: String) {
        self.told = Some(why);
    }
}

/// What the shut-down question says.
pub(crate) const SHUT_DOWN_QUESTION: &str = "Shut Hydra down? Every character will quit.";

impl Hub {
    /// Draw the hub over `view`, and return what the player asked for, if
    /// anything.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, view: &HubView<'_>) -> Option<HubAction> {
        let mut asked = None;
        let (closed, live): (Vec<&Seat>, Vec<&Seat>) = view
            .seats
            .iter()
            .map(AsRef::as_ref)
            .partition(|seat| seat.lifecycle() == State::Closed);
        let playing = !live.is_empty();
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Live, format!("Live ({})", live.len()));
            ui.selectable_value(
                &mut self.tab,
                Tab::Closed,
                format!("Closed ({})", closed.len()),
            );
            ui.selectable_value(
                &mut self.tab,
                Tab::NotLaunched,
                format!("Not launched ({})", crate::launch::waiting(view).len()),
            );
            ui.selectable_value(&mut self.tab, Tab::NewLogin, "New login");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // With nothing playing there is nothing to lose, so it does
                // not ask, as closing the window does not (author, 2026-09-27).
                if ui.button("Shut down").clicked() {
                    if playing {
                        self.confirming = true;
                    } else {
                        asked = Some(HubAction::Ask(HubRequest::Shutdown));
                    }
                }
                let mut logging = view.logging;
                if ui
                    .checkbox(&mut logging, "Player log")
                    .on_hover_text(
                        "Keep what each character reads, a file a day, from its next login.",
                    )
                    .changed()
                {
                    asked = Some(HubAction::PlayerLog(logging));
                }
                let mut recording = view.recording;
                if ui
                    .checkbox(&mut recording, "Record")
                    .on_hover_text(
                        "Write each session's raw game stream to a .bytes file in the logs                          folder, from its next login. On in a development build.",
                    )
                    .changed()
                {
                    asked = Some(HubAction::Record(recording));
                }
            });
        });
        if self.confirming {
            ui.horizontal(|ui| {
                ui.label(SHUT_DOWN_QUESTION);
                if ui.button("Shut down every character").clicked() {
                    self.confirming = false;
                    asked = Some(HubAction::Ask(HubRequest::Shutdown));
                }
                if ui.button("Keep playing").clicked() {
                    self.confirming = false;
                }
            });
        }
        if let Some(said) = view.said {
            ui.weak(said);
        }
        if let Some(told) = &self.told {
            ui.colored_label(theme::color(ui.ctx(), T::Wrong), told);
        }
        ui.separator();
        // Below the header, an id of its own: a line appearing above -- the
        // answer, the shut-down question -- would otherwise renumber every
        // widget under it, which a debug build draws as red boxes.
        let body = egui::UiBuilder::new().id(ui.id().with("hub-body"));
        ui.scope_builder(body, |ui| {
            let width = &mut self.card_width;
            match self.tab {
                Tab::Live => list(ui, &live, "No character is running.", width, &mut asked),
                Tab::Closed => list(
                    ui,
                    &closed,
                    "No character has closed this run.",
                    width,
                    &mut asked,
                ),
                Tab::NotLaunched => self.launch.show(ui, view, width, &mut asked),
                Tab::NewLogin => self.launch.show_login(ui, view, &mut asked),
            }
        });
        asked
    }

    /// Ask whether to shut Hydra down, as the Shut down button does: the
    /// window was asked to close while characters play.
    pub(crate) fn confirm_shutdown(&mut self) {
        self.tab = Tab::Live;
        self.confirming = true;
    }
}

/// The cards of one tab, tiled as many to a row as fit, or what an empty
/// one says.
fn list(
    ui: &mut egui::Ui,
    seats: &[&Seat],
    none: &str,
    width: &mut CardWidth,
    asked: &mut Option<HubAction>,
) {
    if seats.is_empty() {
        ui.label(none);
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("hub-cards")
        .auto_shrink(false)
        .show(ui, |ui| {
            tiled(ui, seats, *width, |ui, seat| {
                // Each card keyed by its session, not its place, so a card
                // keeps its widgets' state as others come and go.
                let id = egui::Id::new(("hub-card", seat.id));
                let drawn = card_scope(ui, id, |ui| draw(ui, seat, *width));
                if let Some(action) = drawn.inner {
                    *asked = Some(action);
                }
                side(ui, drawn.response.rect, id, width);
            });
        });
}

/// Lay `items` out as cards `width` wide, as many to a row as fit, each
/// row's cards aligned at their tops.
pub(crate) fn tiled<I>(
    ui: &mut egui::Ui,
    items: &[I],
    width: CardWidth,
    mut card: impl FnMut(&mut egui::Ui, &I),
) {
    let outer = width.0 + egui::Frame::group(ui.style()).total_margin().sum().x;
    let gap = ui.spacing().item_spacing.x;
    let room = ui.available_width();
    let (mut per_row, mut used) = (1, outer);
    while used + gap + outer <= room {
        used += gap + outer;
        per_row += 1;
    }
    for row in items.chunks(per_row) {
        ui.horizontal_top(|ui| {
            for item in row {
                card(ui, item);
            }
        });
    }
}

/// A card's own area: an id of its own, laid out top to bottom.
pub(crate) fn card_scope<R>(
    ui: &mut egui::Ui,
    id: egui::Id,
    card: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let own = egui::UiBuilder::new()
        .id(id)
        .layout(egui::Layout::top_down(egui::Align::Min));
    ui.scope_builder(own, card)
}

/// A card's right side, which dragged sets every card's width.
pub(crate) fn side(ui: &egui::Ui, card: egui::Rect, id: egui::Id, width: &mut CardWidth) {
    let grip = egui::Rect::from_x_y_ranges(card.right() - 3.0..=card.right() + 3.0, card.y_range());
    let grip = ui
        .interact(grip, id.with("side"), egui::Sense::drag())
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    grip.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Card width"));
    if grip.dragged() {
        let widest = ui.max_rect().width().max(CardWidth::NARROWEST);
        width.0 = (width.0 + grip.drag_delta().x).clamp(CardWidth::NARROWEST, widest);
    }
}

/// One card: who, how it is connected, its four gauges, a line of what else
/// a player glances at, and what can be done with it.
fn draw(ui: &mut egui::Ui, seat: &Seat, width: CardWidth) -> Option<HubAction> {
    let mut asked = None;
    let lifecycle = seat.lifecycle();
    let snapshot = seat.snapshot();
    let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
    let view = state.map(|state| PlayView::project(state, lifecycle, state.game_time_now()));
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(width.0);
        ui.horizontal(|ui| {
            ui.strong(&seat.name);
            let (word, token) = connection(lifecycle);
            ui.colored_label(theme::color(ui.ctx(), token), word);
        });
        ui.horizontal_wrapped(|ui| {
            let vitals = view.as_ref().map(|view| view.vitals);
            let gauges = [
                ("HP", T::Health),
                ("MP", T::Mana),
                ("SP", T::Stamina),
                ("Sp", T::Spirit),
            ];
            for (at, (label, token)) in gauges.into_iter().enumerate() {
                let vital = vitals.and_then(|vitals| vitals[at].vital);
                let amount = vital.map(|vital| Amount {
                    percent: vital.percent,
                    current: vital.current,
                    max: vital.max,
                });
                ui.add(Bar::new(label, amount).fill(theme::color(ui.ctx(), token)));
            }
        });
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
        ui.label(facts.join(" · "));
        if lifecycle == State::Closed {
            // Why it closed: Hydra's last word on it, a refused login, say.
            if let Some(why) = seat.story().said.back() {
                ui.weak(why);
            }
        }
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
    });
    asked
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

/// What a card calls a connection, and the colour it says it in.
pub(crate) const fn connection(lifecycle: State) -> (&'static str, T) {
    match lifecycle {
        State::Connecting => ("Connecting", T::Accent),
        State::Syncing => ("Logging in", T::Accent),
        State::Ready => ("Connected", T::Stamina),
        State::Reconnecting => ("Reconnecting", T::Warning),
        State::Closed => ("Closed", T::Wrong),
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use hydra_ui::{HubRequest, Listing, RosterCard};

    use super::{Hub, HubAction, HubView, Tab};

    fn card(character: &str, kept: bool, favourite: bool) -> RosterCard {
        RosterCard {
            character: character.to_owned(),
            account: format!("{}acct", character.to_lowercase()),
            game: "GS3".to_owned(),
            kept,
            favourite,
        }
    }

    /// The hub over a roster of two, nobody running, and what it asked.
    struct Scene {
        hub: Hub,
        roster: Vec<RosterCard>,
        listing: Option<Listing>,
        asked: Vec<HubAction>,
    }

    fn harness<'a>(tab: Tab) -> Harness<'a, Scene> {
        let scene = Scene {
            hub: Hub {
                tab,
                ..Hub::default()
            },
            roster: vec![card("Nerten", false, false), card("Nisugi", true, true)],
            listing: None,
            asked: Vec::new(),
        };
        let mut harness = Harness::builder().with_size((700.0, 500.0)).build_ui_state(
            |ui, scene: &mut Scene| {
                let view = HubView {
                    seats: &[],
                    offered: &["Nisugi".to_owned()],
                    roster: &scene.roster,
                    listing: scene.listing.as_ref(),
                    said: None,
                    recording: false,
                    logging: true,
                };
                if let Some(asked) = scene.hub.show(ui, &view) {
                    scene.asked.push(asked);
                }
            },
            scene,
        );
        harness.run();
        harness
    }

    /// The roster's characters not running, starred first: one with its
    /// password kept starts with a click; one without asks for it.
    #[test]
    fn not_launched_starts_a_kept_character_and_asks_for_the_rest() {
        let mut harness = harness(Tab::NotLaunched);
        assert!(harness.query_by_label("Not launched (2)").is_some());
        assert!(harness.query_by_label("Start Nisugi").is_some());
        assert!(
            harness.query_by_label("Log Nerten in").is_some(),
            "a password to type"
        );
        harness.get_by_label("Start Nisugi").click();
        harness.run();
        assert_eq!(
            harness.state().asked,
            [HubAction::Ask(HubRequest::Add("Nisugi".to_owned()))]
        );
        let starred: Vec<f32> = ["Nisugi", "Nerten"]
            .map(|name| harness.get_by_label(name).rect().top())
            .to_vec();
        assert!(starred[0] < starred[1], "the favourite first");
    }

    /// A login by account asks for its characters; the listing that comes
    /// back offers each to play.
    #[test]
    fn a_new_login_lists_the_accounts_characters_to_play() {
        let mut harness = harness(Tab::NewLogin);
        for (role, text) in [
            (egui::accesskit::Role::TextInput, "ashacct"),
            (egui::accesskit::Role::PasswordInput, "hunter2"),
        ] {
            harness.get_by_role(role).click();
            harness.run();
            harness.get_by_role(role).type_text(text);
            harness.run();
        }
        harness.get_by_label("Log in").click();
        harness.run();
        let asked = &harness.state().asked;
        assert!(
            matches!(&asked[..], [HubAction::Ask(HubRequest::Characters(account))]
                if account.account == "ashacct" && account.password.expose() == "hunter2"),
            "{asked:?}"
        );
        harness.state_mut().listing = Some(Listing {
            account: "ashacct".to_owned(),
            game: "GS3".to_owned(),
            characters: vec!["Ashryn".to_owned()],
        });
        harness.run();
        harness.get_by_label("Play").click();
        harness.run();
        assert!(
            matches!(harness.state().asked.last(), Some(HubAction::Ask(HubRequest::Login(login)))
                if login.character == "Ashryn" && login.password.expose() == "hunter2"),
            "{:?}",
            harness.state().asked
        );
    }
}
