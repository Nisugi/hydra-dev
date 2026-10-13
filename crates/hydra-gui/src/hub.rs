//! The hub: every character Hydra runs, at a glance, in four tabs --
//! *Live*, the characters whose connection is open or being retried;
//! *Offline*, every other: those that stopped by themselves this run, with
//! why, to reconnect or remove, then the roster's characters not running
//! (`launch.rs`); *Teams*, roster characters started together (`teams.rs`);
//! and *New login*, a login by account (`launch.rs`).
//!
//! A card is drawn from its seat:
//! who, how it is connected, its four gauges, and what else a player glances
//! at -- roundtime, the room, the group. Cards tile across the tab, each as
//! wide as its four bars until a side is dragged, which sets every card's
//! width.
//!
//! At the header's right, *Shut down*, and beside it *Menu*: Hydra's editors,
//! its settings, and two switches. *Performance* adds to each live card how
//! quick its window is, stage by stage (`hydra_ui::perf`), for every live
//! character while it is on; *Web page* shows the page's address and a code
//! a phone scans.
//!
//! Under the header, a newer release of Hydra once one is out: *What's new*
//! opens its page, *Update* fetches it, and a bar shows the fetch. Fetched,
//! it runs from Hydra's next start, or at once with *Restart now*, which
//! names the characters it will disconnect and offers to start them again.

use hydra_board::{Fetch, Update};
use hydra_session::State;
use hydra_ui::{HubRequest, Listing, RosterCard, TeamCard};

use crate::seat::Seat;
use crate::theme::{self, T};

/// Which of the hub's tabs is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    /// Characters whose connection is open, or being retried.
    #[default]
    Live,
    /// Every other character: those that ended this run, then the roster's
    /// not on the table.
    Offline,
    /// The teams kept, and their editor.
    Teams,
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
    /// Open this session's character's log window.
    Log(u32),
    /// Open the settings menu on Hydra's own pages.
    Settings,
    /// Open the theme editor.
    Theme,
    /// Open the highlights editor.
    Highlights,
    /// Open the Survey window.
    Survey,
    /// Open the hotbar editor.
    Hotbars,
    /// Open the Map Explorer.
    Map,
    /// Open the cards' editor.
    Cards,
    /// Fetch the newer release out.
    Update,
}

/// The hub's *Menu*: Hydra's editors, its settings, and the *Performance*
/// and *Web page* switches, in the order read; the editor chosen. `served`,
/// whether the web page is, which its switch needs.
fn menu(ui: &mut egui::Ui, (perf, web): (&mut bool, &mut bool), served: bool) -> Option<HubAction> {
    let mut asked = None;
    ui.menu_button("Menu", |ui| {
        let mut open = |ui: &mut egui::Ui, name: &str, hover: &str, action: HubAction| {
            if ui.button(name).on_hover_text(hover).clicked() {
                asked = Some(action);
                ui.close();
            }
        };
        open(
            ui,
            "Cards",
            "What every character's card on the hub shows, and how it is laid out",
            HubAction::Cards,
        );
        open(
            ui,
            "Triggers",
            "What the game says, coloured, hidden or answered: a sound, a banner, a timer, \
             a command sent",
            HubAction::Highlights,
        );
        open(
            ui,
            "Hotbars",
            "Your own bars of buttons, restyled by the character's state",
            HubAction::Hotbars,
        );
        open(
            ui,
            "Map",
            "The whole map: any area, a room found, and where everyone stands",
            HubAction::Map,
        );
        if ui
            .checkbox(perf, "Performance")
            .on_hover_text(
                "How quick each character's window is, stage by stage; logged every 10 \
                 seconds while on, in the data folder's perf folder",
            )
            .changed()
        {
            ui.close();
        }
        open(
            ui,
            "Settings",
            "Hydra's own settings, the keys, and each character's",
            HubAction::Settings,
        );
        open(
            ui,
            "Survey",
            "The map a survey is making, drawn as its rooms are walked",
            HubAction::Survey,
        );
        open(
            ui,
            "Theme",
            "Make a theme: its colours and its shape",
            HubAction::Theme,
        );
        if ui
            .add_enabled(served, egui::Checkbox::new(web, "Web page"))
            .on_hover_text("The web page's address, and a code a phone scans to open it")
            .on_disabled_hover_text(
                "The web page is not served: Settings, on the Window page, switches it on",
            )
            .changed()
        {
            ui.close();
        }
    });
    asked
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
    /// Every team kept.
    pub(crate) teams: &'a [TeamCard],
    /// The last account whose characters the login service listed.
    pub(crate) listing: Option<&'a Listing>,
    /// What the binary answered the last request, while it is shown.
    pub(crate) said: Option<&'a str>,
    /// Where the web page's server is, while it is wanted.
    pub(crate) web_at: Option<&'a crate::WebAt>,
    /// A newer release, once one is out, and how far it has come.
    pub(crate) update: Option<&'a Update>,
    /// The design every character's card is drawn from (`crate::card`).
    pub(crate) card: &'a crate::layout::Custom,
    /// The shared streams merged across every character, for the Chat
    /// card (`crate::chat`).
    pub(crate) merged: &'a hydra_ui::MergedHistory,
}

/// The hub's own state, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct Hub {
    /// The tab showing.
    pub(crate) tab: Tab,
    /// The Chat card, above or below the Live tab's cards.
    pub(crate) chat: crate::chat::Chat,
    /// Asking whether to shut Hydra down.
    confirming: bool,
    /// What the roster cards and the New login tab are typing, and the
    /// account logged in.
    launch: crate::launch::Launch,
    /// The team the Teams tab is making or changing.
    teams: crate::teams::Teams,
    /// What the window itself last had to say: a setting not kept.
    told: Option<String>,
    /// Each live card shows how quick its window is.
    pub(crate) perf: bool,
    /// The web page's address and its code are shown.
    web: bool,
    /// Asking whether to restart Hydra now, characters playing: whether
    /// to start them again afterwards, as the box says.
    restarting: Option<bool>,
}

/// A card's width inside its frame: the card design's
/// (`crate::card`), which a roster character's card takes too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CardWidth(pub(crate) f32);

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
        let offline = closed.len() + crate::launch::waiting(view).len();
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Live, format!("Live ({})", live.len()));
            ui.selectable_value(&mut self.tab, Tab::Offline, format!("Offline ({offline})"));
            ui.selectable_value(
                &mut self.tab,
                Tab::Teams,
                format!("Teams ({})", view.teams.len()),
            );
            ui.selectable_value(&mut self.tab, Tab::NewLogin, "New login");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // With nothing playing there is nothing to lose, so it does
                // not ask. Closing the window never asks: it only hides it,
                // or lets Hydra rest.
                if ui.button("Shut down").clicked() {
                    if playing {
                        self.confirming = true;
                    } else {
                        asked = Some(HubAction::Ask(HubRequest::Shutdown));
                    }
                }
                let switches = (&mut self.perf, &mut self.web);
                if let Some(action) = menu(ui, switches, view.web_at.is_some()) {
                    asked = Some(action);
                }
            });
        });
        if let Some(update) = view.update
            && let Some(action) = update_line(ui, update, &live, &mut self.restarting)
        {
            asked = Some(action);
        }
        if self.web
            && let Some(at) = view.web_at
        {
            web_page(ui, at);
        }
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
            let perf = self.perf;
            match self.tab {
                Tab::Live => {
                    self.chat.show(ui, view, view.merged, &mut asked);
                    list(
                        ui,
                        (&live, view.card),
                        ("No character is running.", perf),
                        &mut asked,
                    );
                }
                Tab::Offline => {
                    let launch = &mut self.launch;
                    egui::ScrollArea::vertical()
                        .id_salt("hub-offline")
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            if offline == 0 {
                                ui.label("Every character is playing. New login adds another.");
                            }
                            cards(ui, (&closed, view.card), false, &mut asked);
                            if !closed.is_empty() {
                                ui.add_space(ui.spacing().item_spacing.y);
                            }
                            let width = CardWidth(view.card.inside().x);
                            launch.cards(ui, view, width, &mut asked);
                        });
                }
                Tab::Teams => self.teams.show(ui, view, &mut asked),
                Tab::NewLogin => self.launch.show_login(ui, view, &mut asked),
            }
        });
        asked
    }
}

/// A newer release, and how far it has come: *What's new* opens its page,
/// *Update* asks for it, and *Try again* after a fetch failed. Fetched,
/// *Restart now* restarts Hydra into it: at once with nothing playing; with
/// `live` characters playing, once the player says so (`restarting`), with
/// them started again afterwards unless the box is unticked.
fn update_line(
    ui: &mut egui::Ui,
    update: &Update,
    live: &[&Seat],
    restarting: &mut Option<bool>,
) -> Option<HubAction> {
    let version = &update.version;
    let mut asked = None;
    let restart = |again| Some(HubAction::Ask(HubRequest::Restart { again }));
    ui.horizontal(|ui| match &update.fetch {
        Fetch::Out => {
            ui.label(format!("Hydra {version} is out."));
            ui.hyperlink_to("What's new", &update.page);
            if ui.button("Update").clicked() {
                asked = Some(HubAction::Update);
            }
        }
        Fetch::Fetching(got, total) => {
            ui.label(format!("Fetching Hydra {version}"));
            // In thousandths, which a u16 holds and an f32 takes whole.
            let done = u16::try_from(got.saturating_mul(1000) / (*total).max(1))
                .unwrap_or(1000)
                .min(1000);
            ui.add(
                egui::ProgressBar::new(f32::from(done) / 1000.0)
                    .desired_width(160.0)
                    .show_percentage(),
            );
        }
        Fetch::Ready => {
            ui.label(format!("Hydra {version} runs from Hydra's next start."));
            ui.hyperlink_to("What's new", &update.page);
            if restarting.is_none() && ui.button("Restart now").clicked() {
                if live.is_empty() {
                    asked = restart(false);
                } else {
                    *restarting = Some(true);
                }
            }
        }
        Fetch::Failed(why) => {
            ui.colored_label(
                theme::color(ui.ctx(), T::Wrong),
                format!("Hydra {version} could not be fetched: {why}"),
            );
            if ui.button("Try again").clicked() {
                asked = Some(HubAction::Update);
            }
        }
    });
    if update.fetch == Fetch::Ready
        && let Some(mut again) = *restarting
    {
        let names: Vec<&str> = live.iter().map(|seat| seat.name.as_str()).collect();
        let (who, them) = match names.as_slice() {
            [] => (String::new(), "them"),
            [one] => ((*one).to_owned(), "it"),
            [rest @ .., last] => (format!("{} and {last}", rest.join(", ")), "them"),
        };
        ui.horizontal(|ui| {
            ui.label(format!("Restart Hydra now? {who} will be disconnected."));
            ui.checkbox(&mut again, format!("Start {them} again afterwards"));
            *restarting = Some(again);
            if ui.button("Restart").clicked() {
                asked = restart(again);
                *restarting = None;
            }
            if ui.button("Cancel").clicked() {
                *restarting = None;
            }
        });
    }
    asked
}

/// The web page's address, its pairing in it, and the same as a code a
/// phone's camera opens; or why it is not served.
pub(crate) fn web_page(ui: &mut egui::Ui, at: &crate::WebAt) {
    match at {
        crate::WebAt::Failed(why) => {
            ui.colored_label(theme::color(ui.ctx(), T::Wrong), why);
        }
        crate::WebAt::Listening(address) => {
            ui.horizontal(|ui| {
                qr(ui, address);
                ui.vertical(|ui| {
                    ui.label(
                        "Open this on a phone or tablet on the home network, or scan the code:",
                    );
                    ui.add(
                        egui::Label::new(egui::RichText::new(address).monospace()).selectable(true),
                    );
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(address.clone());
                    }
                    ui.weak("The address holds the pairing: give it only to your own devices.");
                });
            });
        }
    }
}

/// `text` as a QR code, dark on light whatever the theme, so a camera
/// reads it.
fn qr(ui: &mut egui::Ui, text: &str) {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else {
        return;
    };
    let width = code.width();
    let colors = code.to_colors();
    // A quiet zone of four modules round it, as readers want.
    let modules = width + 8;
    let module = 3.0;
    #[expect(
        clippy::cast_precision_loss,
        reason = "a code is under 200 modules wide"
    )]
    let side = modules as f32 * module;
    let (area, response) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, "Web page code"));
    let painter = ui.painter();
    painter.rect_filled(area, 0.0, egui::Color32::WHITE);
    for (at, color) in colors.iter().enumerate() {
        if *color != qrcode::Color::Dark {
            continue;
        }
        #[expect(clippy::cast_precision_loss, reason = "as above")]
        let (x, y) = (((at % width) + 4) as f32, ((at / width) + 4) as f32);
        painter.rect_filled(
            egui::Rect::from_min_size(
                area.min + egui::vec2(x * module, y * module),
                egui::vec2(module, module),
            ),
            0.0,
            egui::Color32::BLACK,
        );
    }
}

/// The cards of one tab, drawn from `design` and tiled as many to a row as
/// fit, or what an empty one says; each with how quick its window is, when
/// `perf`.
fn list(
    ui: &mut egui::Ui,
    seats: (&[&Seat], &crate::layout::Custom),
    (none, perf): (&str, bool),
    asked: &mut Option<HubAction>,
) {
    if seats.0.is_empty() {
        ui.label(none);
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("hub-cards")
        .auto_shrink(false)
        .show(ui, |ui| cards(ui, seats, perf, asked));
}

/// `seats`' cards drawn from `design`, tiled; each with how quick its window
/// is, when `perf`.
fn cards(
    ui: &mut egui::Ui,
    (seats, design): (&[&Seat], &crate::layout::Custom),
    perf: bool,
    asked: &mut Option<HubAction>,
) {
    tiled(ui, seats, CardWidth(design.inside().x), |ui, seat| {
        // Each card keyed by its session, not its place, so a card keeps its
        // widgets' state as others come and go.
        let id = egui::Id::new(("hub-card", seat.id));
        let drawn = card_scope(ui, id, |ui| crate::card::card(ui, seat, design, perf));
        if let Some(action) = drawn.inner {
            *asked = Some(action);
        }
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
    let outer = width.0 + crate::card::surround(ui).0.total_margin().sum().x;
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

/// How quick a character's window is: each stage's median and slow end
/// over its last samples, coloured by how they read, and how often it fell
/// behind. A stage's name says, under the pointer, what it measures.
pub(crate) fn stages(ui: &mut egui::Ui, id: u32, perf: &hydra_ui::perf::Perf, lichs_text: bool) {
    use hydra_ui::perf::{Grade, took};
    let colour = |ui: &egui::Ui, grade: Grade| graded(ui.ctx(), grade);
    egui::Grid::new(("perf", id))
        .num_columns(4)
        .spacing([10.0, 2.0])
        .show(ui, |ui| {
            ui.weak("Stage");
            ui.weak("median");
            ui.weak("95%");
            ui.weak("of");
            ui.end_row();
            for (stage, samples) in perf.stages(lichs_text) {
                ui.label(stage.name).on_hover_text(stage.help);
                if let Some((median, slow)) = samples.spread() {
                    for time in [median, slow] {
                        let text = egui::RichText::new(took(time))
                            .monospace()
                            .color(colour(ui, stage.grade(time)));
                        ui.label(text);
                    }
                } else {
                    ui.weak("—");
                    ui.weak("—");
                }
                ui.weak(samples.len().to_string());
                ui.end_row();
            }
        });
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("quick").color(colour(ui, Grade::Quick)));
        ui.label(egui::RichText::new("noticeable").color(colour(ui, Grade::Noticeable)));
        ui.label(egui::RichText::new("slow").color(colour(ui, Grade::Slow)));
        ui.weak("· a stage's name says what it measures");
    });
    if perf.gaps > 0 {
        ui.colored_label(
            theme::color(ui.ctx(), T::Wrong),
            format!("Fell behind {} times", perf.gaps),
        );
    }
}

/// The colour a time is said in, as it reads: the green a connection is
/// said in, the warning's, the error's.
pub(crate) fn graded(context: &egui::Context, grade: hydra_ui::perf::Grade) -> egui::Color32 {
    use hydra_ui::perf::Grade;
    theme::color(
        context,
        match grade {
            Grade::Quick => T::Stamina,
            Grade::Noticeable => T::Warning,
            Grade::Slow => T::Wrong,
        },
    )
}

pub use hydra_board::connection;

#[cfg(test)]
pub(crate) mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use hydra_board::{Fetch, Update};
    use hydra_ui::{HubRequest, Listing, RosterCard};

    use super::{Hub, HubAction, HubView, Tab};

    fn card(character: &str, kept: bool, favourite: bool) -> RosterCard {
        RosterCard {
            character: character.to_owned(),
            account: format!("{}acct", character.to_lowercase()),
            game: "GS3".to_owned(),
            kept,
            favourite,
            nickname: None,
        }
    }

    /// The hub over a roster of two, nobody running, and what it asked.
    pub(crate) struct Scene {
        hub: Hub,
        roster: Vec<RosterCard>,
        listing: Option<Listing>,
        update: Option<Update>,
        asked: Vec<HubAction>,
    }

    pub(crate) fn harness<'a>(tab: Tab) -> Harness<'a, Scene> {
        let scene = Scene {
            hub: Hub {
                tab,
                ..Hub::default()
            },
            roster: vec![card("Nerten", false, false), card("Nisugi", true, true)],
            listing: None,
            update: None,
            asked: Vec::new(),
        };
        let design = crate::card::hydras();
        let mut harness = Harness::builder().with_size((700.0, 500.0)).build_ui_state(
            move |ui, scene: &mut Scene| {
                let merged = hydra_ui::MergedHistory::default();
                let view = HubView {
                    merged: &merged,
                    seats: &[],
                    offered: &["Nisugi".to_owned()],
                    roster: &scene.roster,
                    teams: &[],
                    listing: scene.listing.as_ref(),
                    said: None,
                    web_at: None,
                    update: scene.update.as_ref(),
                    card: &design,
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

    /// Performance, switched on, puts each live card's stages on it; off,
    /// none.
    #[test]
    fn performance_shows_each_live_cards_stages() {
        let (seat, _lines) = crate::seat::Seat::idle(1, "Ashryn");
        seat.story()
            .perf
            .reply
            .push(std::time::Duration::from_millis(120));
        let seats = vec![seat];
        let design = crate::card::hydras();
        let mut harness = Harness::builder().with_size((700.0, 500.0)).build_ui_state(
            |ui, hub: &mut Hub| {
                let merged = hydra_ui::MergedHistory::default();
                let view = HubView {
                    merged: &merged,
                    seats: &seats,
                    offered: &[],
                    roster: &[],
                    teams: &[],
                    listing: None,
                    said: None,
                    web_at: None,
                    update: None,
                    card: &design,
                };
                hub.show(ui, &view);
            },
            Hub::default(),
        );
        harness.run();
        assert!(harness.query_by_label("Sent -> reply").is_none(), "off");
        harness.get_by_label("Menu").click();
        harness.run();
        harness.get_by_label("Performance").click();
        harness.run();
        assert!(harness.query_by_label("Sent -> reply").is_some());
        assert_eq!(
            harness.query_all_by_label("120 ms").count(),
            2,
            "one sample: its median and its slow end"
        );
    }

    /// The roster's characters not running, starred first: one with its
    /// password kept starts with a click; one without asks for it.
    #[test]
    fn offline_starts_a_kept_character_and_asks_for_the_rest() {
        let mut harness = harness(Tab::Offline);
        assert!(harness.query_by_label("Offline (2)").is_some());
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

    /// Offline holds every character not playing: one that ended this run,
    /// first, then the roster's not on the table. A live one is not there.
    #[test]
    fn offline_holds_the_closed_and_the_roster_not_running() {
        let (closed, _lines) = crate::seat::Seat::idle(1, "Ashryn");
        closed.end();
        let (live, _live_lines) = crate::seat::Seat::idle(2, "Dicate");
        let seats = vec![closed, live];
        let roster = vec![card("Nisugi", true, true)];
        let design = crate::card::hydras();
        let mut harness = Harness::builder().with_size((700.0, 500.0)).build_ui_state(
            |ui, hub: &mut Hub| {
                let merged = hydra_ui::MergedHistory::default();
                let view = HubView {
                    merged: &merged,
                    seats: &seats,
                    offered: &["Nisugi".to_owned()],
                    roster: &roster,
                    teams: &[],
                    listing: None,
                    said: None,
                    web_at: None,
                    update: None,
                    card: &design,
                };
                hub.show(ui, &view);
            },
            Hub {
                tab: Tab::Offline,
                ..Hub::default()
            },
        );
        harness.run();
        assert!(harness.query_by_label("Live (1)").is_some());
        assert!(harness.query_by_label("Offline (2)").is_some());
        let tops: Vec<f32> = ["Ashryn", "Nisugi"]
            .map(|name| harness.get_by_label(name).rect().top())
            .to_vec();
        assert!(tops[0] < tops[1], "the closed first");
        assert!(harness.query_by_label("Dicate").is_none(), "live, not here");
    }

    /// A newer release out is said under the header, and *Update* asks for
    /// it; fetching, a bar shows how far; fetched, when it runs; failed,
    /// why, and *Try again* asks again.
    #[test]
    fn a_newer_release_is_offered_fetched_and_said_ready() {
        let mut harness = harness(Tab::Live);
        assert!(harness.query_by_label("Update").is_none(), "none out");
        let out = |fetch| Update {
            version: "0.1.0-beta.3".to_owned(),
            page: "https://github.com/Nisugi/hydra/releases/tag/v0.1.0-beta.3".to_owned(),
            fetch,
        };
        harness.state_mut().update = Some(out(Fetch::Out));
        harness.run();
        assert!(
            harness
                .query_by_label("Hydra 0.1.0-beta.3 is out.")
                .is_some()
        );
        assert!(harness.query_by_label("What's new").is_some());
        harness.get_by_label("Update").click();
        harness.run();
        assert_eq!(harness.state().asked, [HubAction::Update]);

        harness.state_mut().update = Some(out(Fetch::Fetching(5, 10)));
        harness.run();
        assert!(
            harness
                .query_by_label("Fetching Hydra 0.1.0-beta.3")
                .is_some()
        );
        assert!(harness.query_by_label("Update").is_none(), "asked already");

        harness.state_mut().update = Some(out(Fetch::Ready));
        harness.run();
        assert!(
            harness
                .query_by_label("Hydra 0.1.0-beta.3 runs from Hydra's next start.")
                .is_some()
        );

        harness.state_mut().update = Some(out(Fetch::Failed("the network went quiet".to_owned())));
        harness.run();
        assert!(
            harness
                .query_by_label("Hydra 0.1.0-beta.3 could not be fetched: the network went quiet")
                .is_some()
        );
        harness.get_by_label("Try again").click();
        harness.run();
        assert_eq!(
            harness.state().asked,
            [HubAction::Update, HubAction::Update]
        );
    }

    /// With nothing playing, *Restart now* restarts at once.
    #[test]
    fn restart_now_with_nothing_playing_asks_nothing() {
        let mut harness = harness(Tab::Live);
        harness.state_mut().update = Some(Update {
            version: "0.1.0-beta.3".to_owned(),
            page: String::new(),
            fetch: Fetch::Ready,
        });
        harness.run();
        harness.get_by_label("Restart now").click();
        harness.run();
        assert_eq!(
            harness.state().asked,
            [HubAction::Ask(HubRequest::Restart { again: false })]
        );
    }

    /// With characters playing, *Restart now* names them and asks first;
    /// they start again afterwards unless the box is unticked, and Cancel
    /// asks nothing.
    #[test]
    fn restart_now_names_who_plays_and_offers_them_again() {
        let (ashryn, _ashryn_lines) = crate::seat::Seat::idle(1, "Ashryn");
        let (dicate, _dicate_lines) = crate::seat::Seat::idle(2, "Dicate");
        let seats = vec![ashryn, dicate];
        let update = Update {
            version: "0.1.0-beta.3".to_owned(),
            page: String::new(),
            fetch: Fetch::Ready,
        };
        let design = crate::card::hydras();
        let mut harness = Harness::builder().with_size((900.0, 500.0)).build_ui_state(
            |ui, (hub, asked): &mut (Hub, Vec<HubAction>)| {
                let merged = hydra_ui::MergedHistory::default();
                let view = HubView {
                    merged: &merged,
                    seats: &seats,
                    offered: &[],
                    roster: &[],
                    teams: &[],
                    listing: None,
                    said: None,
                    web_at: None,
                    update: Some(&update),
                    card: &design,
                };
                asked.extend(hub.show(ui, &view));
            },
            (Hub::default(), Vec::new()),
        );
        harness.run();
        let question = "Restart Hydra now? Ashryn and Dicate will be disconnected.";
        harness.get_by_label("Restart now").click();
        harness.run();
        assert!(harness.query_by_label(question).is_some());
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(harness.query_by_label(question).is_none());
        assert!(harness.state().1.is_empty(), "cancelled");

        harness.get_by_label("Restart now").click();
        harness.run();
        harness.get_by_label("Restart").click();
        harness.run();
        harness.get_by_label("Restart now").click();
        harness.run();
        harness.get_by_label("Start them again afterwards").click();
        harness.run();
        harness.get_by_label("Restart").click();
        harness.run();
        assert_eq!(
            harness.state().1,
            [
                HubAction::Ask(HubRequest::Restart { again: true }),
                HubAction::Ask(HubRequest::Restart { again: false }),
            ]
        );
    }

    /// The Menu holds Hydra's editors and its settings: one chosen is
    /// asked for, and the menu closes.
    #[test]
    fn the_menu_opens_an_editor() {
        let mut harness = harness(Tab::Live);
        assert!(harness.query_by_label("Map").is_none(), "in the menu");
        harness.get_by_label("Menu").click();
        harness.run();
        for name in [
            "Cards",
            "Triggers",
            "Hotbars",
            "Map",
            "Performance",
            "Settings",
            "Survey",
            "Theme",
            "Web page",
        ] {
            assert!(harness.query_by_label(name).is_some(), "{name}");
        }
        harness.get_by_label("Map").click();
        harness.run();
        assert_eq!(harness.state().asked, [HubAction::Map]);
        assert!(harness.query_by_label("Triggers").is_none(), "closed");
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
