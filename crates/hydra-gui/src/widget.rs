//! A widget: one thing a player reads about one character, drawn bare -- no
//! title, no frame -- into the space it is given (`plan/49` §2). Its frame
//! comes from what holds it: a standalone window gives it one, and a custom
//! window holds it bare beside others (`plan/28` §7d, §7d.3).
//!
//! The author: *"individual things, a bar for health is a widget, a bar for
//! stamina is a widget, each hands are their own widget"* (`plan/49` §1). So
//! the catalog is of small things, and Saga's composite panels are presets
//! built from them.
//!
//! A closed enum, not a trait: every kind lives here, and a trait object
//! would buy nothing (`plan/05` §−1). Each kind says its name, the size it
//! would like, and draws itself; what holds it decides where.
//!
//! Blueprint: Cena's `cena-gui/src/widget.rs`, as the aborted Hydra had it.
//! Not here: the minimap and the hunt pane, and the Find bar.

mod character;
mod described;
mod dialog;
pub(crate) mod doll;
mod doll_text;
mod draw;
pub(crate) mod effects;
pub(crate) mod find;
#[cfg(feature = "doll-infinite")]
pub(crate) mod infinite;
mod kind;
mod lines;
mod listed;
mod lists;
pub(crate) mod minimap;
pub(crate) mod quick;
mod room;
mod split;
pub(crate) use split::{Scroll, ask as ask_scroll};
mod state;
pub(crate) mod status;
pub(crate) mod travel;

use std::sync::Arc;

use egui::Id;
use hydra_session::Snapshot;
use hydra_ui::Story;

pub(crate) use described::RoomParts;
pub(crate) use kind::{Group, Widget};
pub(crate) use lines::{Lines, Stamps};
pub(crate) use listed::Listing;
pub(crate) use status::{Category, Indicator};

/// What a widget draws from: one character, as its play window has it.
#[derive(Clone, Copy)]
pub(crate) struct Seen<'a> {
    /// What it knows, once its feed has seen anything.
    pub(crate) snapshot: Option<&'a Snapshot>,
    /// Its story and Hydra's messages.
    pub(crate) story: &'a Story,
    /// Whose it is, when the widget follows another character than its
    /// window's, which it then names (`plan/49` §1 row 3).
    pub(crate) who: Option<&'a str>,
    /// The streams a widget in this window shows, whose lines the story
    /// then leaves out (`plan/49` Stage B step 4).
    pub(crate) open: &'a [String],
    /// A Hydra widget in this window shows Hydra's messages, which the
    /// story then leaves out; without one the story shows them.
    pub(crate) hydra: bool,
    /// How long each creature's tag after its name is, when shown
    /// (`hydra_model::targetid`); `None` until the T commands that set it
    /// are built.
    pub(crate) tags: Option<hydra_model::targetid::Style>,
    /// Where it is on the map, as its minimap draws it; `None` with no map.
    pub(crate) minimap: Option<&'a hydra_map::MinimapView>,
    /// Its saved places and the way travel shows, for a Travel widget;
    /// `None` on another character's window.
    pub(crate) travel: Option<&'a travel::TravelView>,
}

/// Another character running in this Hydra, as a widget that follows it
/// sees it: a party's vitals, say, in the Advanced place (`plan/49` §1 row
/// 3). Never its story, which no other window shows.
#[derive(Clone, Debug)]
pub(crate) struct Character {
    /// Its name.
    pub(crate) name: String,
    /// What it knows, once its feed has seen anything.
    pub(crate) snapshot: Option<Arc<Snapshot>>,
    /// Where it is on the map, as a minimap draws it.
    pub(crate) minimap: Option<hydra_map::MinimapView>,
}

impl Widget {
    /// How much it has said, ever, when it is a stream of lines: a tab not
    /// showing counts what came since it last did (`plan/49` §2). `None`
    /// for the rest, which have nothing to count.
    pub(crate) fn count(&self, seen: &Seen<'_>) -> Option<u64> {
        match self {
            Widget::Story => Some(seen.story.heard),
            Widget::Hydra => Some(seen.story.told),
            Widget::Stream(id) => Some(seen.story.streams.get(id).map_or(0, |kept| kept.heard)),
            _ => None,
        }
    }

    /// Draw it into `ui`, bare, filling what it is given. `id` is its own,
    /// so two of one kind keep apart what they remember -- a scroll, say.
    /// A line the player asked it to send, as if typed -- a compass's
    /// direction -- if one was.
    #[cfg(test)]
    pub(crate) fn draw(&self, ui: &mut egui::Ui, seen: &Seen<'_>, id: Id) -> Option<Clicked> {
        draw::draw(self, ui, seen, id, &Chosen::default())
    }

    /// [`Self::draw`], as the player chose on its own page (each kind's own
    /// otherwise).
    pub(crate) fn draw_with(
        &self,
        ui: &mut egui::Ui,
        seen: &Seen<'_>,
        id: Id,
        chosen: &Chosen,
    ) -> Option<Clicked> {
        draw::draw(self, ui, seen, id, chosen)
    }
}

/// What a click in a widget asked for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Clicked {
    /// A line to send, as if typed: a compass's direction.
    Send(String),
    /// A line to send without an echo: an object carried and let go,
    /// `_drag #<item> <onto>` (`carry.rs`).
    Quietly(String),
    /// A link in a line of the game's, clicked at a place on the screen.
    Link(hydra_ui::RunLink, egui::Pos2),
    /// A setting of the widget's own page changed from the widget itself:
    /// the doll's facing from the slider under it. The window applies it
    /// as the settings page would (`play/options.rs`).
    Set {
        /// The page's key.
        key: String,
        /// Its new value, as the page writes it.
        to: String,
    },
    /// A change to the character's tracked effects, from an effect row's
    /// menu (`crate::tracked`).
    Track(crate::tracked::Change),
    /// A room of the map said in the story, from the minimap: its number
    /// and title alone when `brief`.
    Room {
        /// The map's room number.
        id: u32,
        /// Only its number and title.
        brief: bool,
    },
    /// A line for the character's own command line, its command symbol
    /// put before it: the minimap's `route2` and `go2`.
    Command(String),
}

impl From<crate::text::Acted> for Clicked {
    fn from(acted: crate::text::Acted) -> Self {
        match acted {
            crate::text::Acted::Clicked(link, at) => Self::Link(link, at),
            crate::text::Acted::Quietly(line) => Self::Quietly(line),
        }
    }
}

/// What the player chose for one placed widget on its own page, whichever
/// its kind takes: a bar's look, the Room's parts, how lines are drawn.
#[derive(Clone, Debug, Default)]
pub(crate) struct Chosen {
    /// A bar's look.
    pub(crate) look: Option<crate::bar::Look>,
    /// The Room widget's parts.
    pub(crate) room: Option<RoomParts>,
    /// How the story or a stream draws its lines.
    pub(crate) lines: Option<Lines>,
    /// The injury doll's picture.
    pub(crate) doll: Option<doll::DollLook>,
    /// How a room list lays out its names.
    pub(crate) list: Option<listed::Listing>,
    /// The quick bar's own links and the page picked.
    pub(crate) quick: Option<quick::QuickLook>,
    /// The character's tracked effects, for an effect list of its own: none
    /// for another character's.
    pub(crate) tracked: Option<crate::tracked::TrackedEffects>,
    /// The Timers panel's lists and how it merges them.
    pub(crate) timers: Option<effects::TimersLook>,
    /// The minimap's zooms and how many maps out it draws.
    pub(crate) minimap: Option<minimap::MinimapLook>,
}

/// One line of text, or a bar: what a one-line widget asks for.
pub(crate) const LINE: f32 = 20.0;

#[cfg(test)]
mod tests;
