//! A link clicked in a line of the game's, drawn in the preset highlights
//! and clickable, its menu popping up. It is acted on so:
//!
//! - a command link sends its command, as if typed;
//! - an object link whose `coord=` names a command sends that command;
//! - any other object link asks the game for the object's menu,
//!   `_menu #<id> <n>`, sent without an echo, and the menu the game answers
//!   with `id=<n>` pops up where the click was, labelled by the model's
//!   dictionary (`hydra_ui::object_menu`); an entry chosen sends its command.
//!   Only an answer that came after the request, on its connection: a
//!   reconnect closes the request, and a window reopened, its numbers
//!   begun again, takes no answer the story kept from before. One the game
//!   never answers is given up after [`WAIT`] seconds, or a press anywhere:
//!   until the menu shows, the keys stay the input's;
//! - a web address opens in the browser.
//!
//! A controller moves through an object's menu as it shows: up and down
//! mark an entry that can be sent, opening the group it is in, and the
//! marked one is chosen or the menu closed (`MenuNav`).

use egui::{Id, Order, Pos2};
use hydra_ui::{MenuGroup, RunLink, link_command, object_menu};

use super::{Asked, Play, PlayView};
use hydra_ui::Story;

/// Seconds an object's menu is waited for.
const WAIT: f64 = 10.0;

/// An object's menu, asked of the game, until it is chosen from or closed.
#[derive(Debug)]
pub(super) struct Asking {
    /// The request's number, which the game's answer carries as its `id`.
    number: u32,
    /// The object's id.
    exist: String,
    /// The object's noun, which a menu command's `@` becomes.
    noun: String,
    /// Where the click was, where the menu opens.
    at: Pos2,
    /// The connection it was asked on: another, and it is closed.
    generation: Option<hydra_session::Generation>,
    /// The answers the story had heard when it was asked: only one after
    /// them is its.
    after: Option<u64>,
    /// When it was asked, in egui's seconds.
    since: f64,
    /// The game answered, and the menu is showing: the keys are its.
    pub(super) shown: bool,
    /// The entry a controller marked, among those that can be sent.
    marked: Option<usize>,
    /// The commands of the entries that can be sent, in order, as last
    /// shown.
    offered: Vec<String>,
}

/// A controller's move in an object's menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuNav {
    /// The entry before marked.
    Up,
    /// The entry after.
    Down,
    /// The marked entry chosen.
    Choose,
    /// The menu closed.
    Close,
}

impl Play {
    /// Act on `link`, clicked at `at`, the character as `snapshot` has it,
    /// its story `story`.
    /// A link clicked in the character's log, done as one in its story.
    pub(crate) fn log_clicked(
        &mut self,
        context: &egui::Context,
        clicked: (RunLink, Pos2),
        seen: (Option<&hydra_session::Snapshot>, &Story),
    ) {
        self.clicked(context, clicked, seen);
    }

    pub(super) fn clicked(
        &mut self,
        context: &egui::Context,
        (link, at): (RunLink, Pos2),
        (snapshot, story): (Option<&hydra_session::Snapshot>, &Story),
    ) {
        let state = snapshot.map(|snapshot| &snapshot.state);
        match link {
            RunLink::Command { command } => self.out = Some(Asked::FromGame(command)),
            // Whichever list it came from -- the story, the log read back, a
            // note -- only a web address is opened.
            RunLink::Url { href } if hydra_ui::is_web(&href) => {
                context.open_url(egui::OpenUrl::new_tab(href));
            }
            RunLink::Url { .. } => {}
            RunLink::Object { exist, noun, coord } => {
                if let Some(command) = coord
                    .as_deref()
                    .and_then(|coord| link_command(coord, (&exist, &noun), state))
                {
                    self.out = Some(Asked::FromGame(command));
                    return;
                }
                self.menus_asked = self.menus_asked.wrapping_add(1);
                let number = self.menus_asked;
                self.out = Some(Asked::Quietly(format!("_menu #{exist} {number}")));
                self.asking = Some(Asking {
                    number,
                    exist,
                    noun,
                    at,
                    generation: snapshot.map(|snapshot| snapshot.generation),
                    after: story.menu.as_ref().map(|(count, _)| *count),
                    since: context.input(|input| input.time),
                    shown: false,
                    marked: None,
                    offered: Vec::new(),
                });
            }
        }
    }

    /// Ask the game for the menu of the object `exist`, called `noun`, to
    /// show at `at`, as a click on its link does.
    pub(crate) fn ask_menu(
        &mut self,
        context: &egui::Context,
        (exist, noun, at): (&str, &str, Pos2),
        (snapshot, story): (Option<&hydra_session::Snapshot>, &Story),
    ) {
        let link = RunLink::Object {
            exist: exist.to_owned(),
            noun: noun.to_owned(),
            coord: None,
        };
        self.clicked(context, (link, at), (snapshot, story));
    }

    /// Whether an object's menu is showing.
    pub(crate) fn object_menu_shown(&self) -> bool {
        self.asking.as_ref().is_some_and(|asking| asking.shown)
    }

    /// A controller's move in the object's menu showing.
    pub(crate) fn menu_nav(&mut self, nav: MenuNav) {
        let Some(asking) = self.asking.as_mut().filter(|asking| asking.shown) else {
            return;
        };
        let count = asking.offered.len();
        match nav {
            MenuNav::Close => self.asking = None,
            MenuNav::Choose => {
                if let Some(command) = asking.marked.and_then(|at| asking.offered.get(at)) {
                    self.out = Some(Asked::FromGame(command.clone()));
                    self.asking = None;
                }
            }
            MenuNav::Up | MenuNav::Down if count > 0 => {
                asking.marked = Some(match (asking.marked, nav) {
                    (None, MenuNav::Up) => count - 1,
                    (None, _) => 0,
                    (Some(at), MenuNav::Up) => (at + count - 1) % count,
                    (Some(at), _) => (at + 1) % count,
                });
            }
            MenuNav::Up | MenuNav::Down => {}
        }
    }

    /// The object's menu, once the game has answered the last asked, over
    /// everything where the click was: an entry chosen sends its command.
    /// Escape, or a press anywhere else, closes it.
    pub(super) fn object_menu(&mut self, context: &egui::Context, view: &PlayView<'_>) {
        let Some(asking) = &self.asking else {
            return;
        };
        if context.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.asking = None;
            return;
        }
        if view.snapshot.map(|snapshot| snapshot.generation) != asking.generation {
            self.asking = None;
            return;
        }
        let number = asking.number.to_string();
        let answer = view
            .story
            .menu
            .as_ref()
            .filter(|(count, menu)| Some(*count) > asking.after && menu.id == number);
        let Some((_, menu)) = answer else {
            // Not answered: given up once it has waited long enough, or
            // the player pressed elsewhere.
            let (now, pressed) =
                context.input(|input| (input.time, input.pointer.primary_pressed()));
            if pressed || now - asking.since > WAIT {
                self.asking = None;
            } else {
                context.request_repaint_after(std::time::Duration::from_secs(1));
            }
            return;
        };
        let state = view.snapshot.map(|snapshot| &snapshot.state);
        let groups = object_menu(menu, (&asking.exist, &asking.noun), state);
        let offered: Vec<String> = groups
            .iter()
            .flat_map(|group| &group.entries)
            .filter_map(|entry| entry.command.clone())
            .collect();
        let marked = asking.marked;
        let mut chosen = None;
        let shown = egui::Area::new(Id::new(("object-menu", self.session)))
            .order(Order::Foreground)
            .fixed_pos(asking.at)
            .show(context, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(180.0);
                    ui.weak(&asking.noun);
                    entries(ui, &groups, marked, &mut chosen);
                });
            });
        let elsewhere = context.input(|input| {
            input.pointer.primary_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|at| !shown.response.rect.contains(at))
        });
        if let Some(command) = chosen {
            self.out = Some(Asked::FromGame(command));
            self.asking = None;
        } else if elsewhere {
            self.asking = None;
        } else if let Some(asking) = &mut self.asking {
            asking.shown = true;
            asking.offered = offered;
        }
    }
}

/// `groups`' entries: a top-level category's in place, after a line from
/// the one before; one a level down under its name, closed until opened.
/// An entry that cannot be sent is shown, greyed. The `marked`th of those
/// that can be is drawn selected, and the group it is in open.
fn entries(
    ui: &mut egui::Ui,
    groups: &[MenuGroup],
    marked: Option<usize>,
    chosen: &mut Option<String>,
) {
    let mut offered = 0;
    for (index, group) in groups.iter().enumerate() {
        let first = offered;
        let sendable = group
            .entries
            .iter()
            .filter(|entry| entry.command.is_some())
            .count();
        offered += sendable;
        let list = |ui: &mut egui::Ui, chosen: &mut Option<String>| {
            let mut at = first;
            for entry in &group.entries {
                let here = entry.command.is_some() && marked == Some(at);
                if entry.command.is_some() {
                    at += 1;
                }
                let button = egui::Button::new(&entry.label).frame(false).selected(here);
                let response = ui.add_enabled(entry.command.is_some(), button);
                if here {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    chosen.clone_from(&entry.command);
                }
            }
        };
        if group.under.is_empty() {
            if index > 0 {
                ui.separator();
            }
            list(ui, chosen);
        } else {
            let holds_mark = marked.is_some_and(|marked| (first..offered).contains(&marked));
            egui::CollapsingHeader::new(group.under.join(" › "))
                .id_salt(("object-menu-group", index))
                .default_open(false)
                .open(holds_mark.then_some(true))
                .show(ui, |ui| list(ui, chosen));
        }
    }
}
