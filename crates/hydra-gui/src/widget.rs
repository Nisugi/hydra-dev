//! A widget: one thing a player reads about one character, drawn bare -- no
//! title, no frame -- into the space it is given. Its frame comes from what
//! holds it: a standalone window gives it one, and a custom window holds it
//! bare beside others.
//!
//! Widgets are individual things: a bar for health is a widget, a bar for
//! stamina is another, and each hand is its own. So the catalog is of small
//! things, and composite panels are presets built from them.
//!
//! A closed enum, not a trait: every kind lives here, and a trait object
//! would buy nothing. Each kind says its name, the size it would like, and
//! draws itself; what holds it decides where.

pub(crate) mod aim;
mod bestiary;
pub(crate) mod character;
pub(crate) mod chip;
pub(crate) mod containers;
pub(crate) mod custom_indicator;
pub(crate) mod described;
mod dialog;
pub(crate) mod doll;
mod doll_text;
mod draw;
pub(crate) mod effects;
pub(crate) mod enhancive_timers;
pub(crate) mod field;
pub(crate) mod find;
pub(crate) mod hotbar;
#[cfg(feature = "doll-infinite")]
pub(crate) mod infinite;
mod inventory;
mod kind;
pub(crate) mod labels;
pub(crate) mod lines;
mod listed;
mod lists;
mod merchants;
pub(crate) mod minimap;
pub(crate) mod notes;
pub(crate) mod quick;
mod room;
pub(crate) mod roster;
pub(crate) mod rows;
mod split;
pub(crate) mod tab;
pub(crate) mod trainer;
pub(crate) mod uberbar;
pub(crate) use split::{Scroll, ask as ask_scroll};
mod state;
pub(crate) mod status;
pub(crate) mod travel;

use std::sync::Arc;

use egui::Id;
use hydra_session::Snapshot;
use hydra_ui::Story;

pub(crate) use described::RoomParts;
pub(crate) use hydra_ui::widget::LINE;
pub(crate) use kind::{BarLook, CardPart, Group, Widget};
pub(crate) use lines::{Lines, Stamps};
pub(crate) use listed::Listing;
pub(crate) use status::{Category, EveryIndicator, Indicator, IndicatorLook, IndicatorShown};

/// What a widget draws from: one character, as its play window has it.
#[derive(Clone, Copy)]
pub(crate) struct Seen<'a> {
    /// What it knows, once its feed has seen anything.
    pub(crate) snapshot: Option<&'a Snapshot>,
    /// Its story and Hydra's messages.
    pub(crate) story: &'a Story,
    /// Whose it is, when the widget follows another character than its
    /// window's, which it then names.
    pub(crate) who: Option<&'a str>,
    /// The streams a widget in this window shows, whose lines the story
    /// then leaves out.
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
    /// Every note, for a Notes widget; `None` on another character's
    /// window.
    pub(crate) notes: Option<&'a notes::NotesView>,
    /// Its skill trainer, for a Skill trainer widget; `None` on another
    /// character's window.
    pub(crate) trainer: Option<&'a crate::trainer::TrainerView>,
}

/// Another character Hydra runs, as a widget that follows it sees
/// it: a party's vitals, say, in the Advanced place. Never its story, which no
/// other window shows.
#[derive(Clone, Debug)]
pub(crate) struct Character {
    /// Its name.
    pub(crate) name: String,
    /// The game it is on, by its code (`GS3`): one name may be on two.
    pub(crate) game: String,
    /// What it knows, once its feed has seen anything.
    pub(crate) snapshot: Option<Arc<Snapshot>>,
    /// Where it is on the map, as a minimap draws it.
    pub(crate) minimap: Option<hydra_map::MinimapView>,
}

impl Character {
    /// How a widget that follows it names it, among `all`: its name, or
    /// `GAME:Name` when another of them has the same name.
    pub(crate) fn key(&self, all: &[Character]) -> String {
        let shared = all
            .iter()
            .filter(|other| other.name.eq_ignore_ascii_case(&self.name))
            .count()
            > 1;
        if shared {
            format!("{}:{}", self.game, self.name)
        } else {
            self.name.clone()
        }
    }

    /// Whether `who`, a name or `GAME:Name`, is this character.
    pub(crate) fn is(&self, who: &str) -> bool {
        match who.split_once(':') {
            Some((game, name)) => {
                game.eq_ignore_ascii_case(&self.game) && name.eq_ignore_ascii_case(&self.name)
            }
            None => who.eq_ignore_ascii_case(&self.name),
        }
    }
}

/// A widget as a play window draws it: what it has said, and itself.
pub(crate) trait Drawn {
    /// How much it has said, ever, when it is a stream of lines: a tab not
    /// showing counts what came since it last did. `None`
    /// for the rest, which have nothing to count.
    fn count(&self, seen: &Seen<'_>) -> Option<u64>;

    /// Draw it into `ui`, bare, filling what it is given. `id` is its own,
    /// so two of one kind keep apart what they remember -- a scroll, say.
    /// A line the player asked it to send, as if typed -- a compass's
    /// direction -- if one was.
    #[cfg(test)]
    fn draw(&self, ui: &mut egui::Ui, seen: &Seen<'_>, id: Id) -> Option<Clicked>;

    /// [`Self::draw`], as the player chose on its own page (each kind's own
    /// otherwise).
    fn draw_with(
        &self,
        ui: &mut egui::Ui,
        seen: &Seen<'_>,
        id: Id,
        chosen: &Chosen,
    ) -> Option<Clicked>;
}

impl Drawn for Widget {
    fn count(&self, seen: &Seen<'_>) -> Option<u64> {
        match self {
            Widget::Story => Some(seen.story.heard),
            Widget::Hydra => Some(seen.story.told),
            Widget::Stream(id) => Some(seen.story.streams.get(id).map_or(0, |kept| kept.heard)),
            _ => None,
        }
    }

    #[cfg(test)]
    fn draw(&self, ui: &mut egui::Ui, seen: &Seen<'_>, id: Id) -> Option<Clicked> {
        draw::draw(self, ui, seen, id, &Chosen::default())
    }

    fn draw_with(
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
    /// A hotbar's button clicked: pressed as `.hotbar` presses it, its
    /// chain run as its state chooses.
    Press {
        /// The bar.
        bar: String,
        /// The button's id.
        id: String,
    },
    /// A line the game gave, to send when clicked: a dialog's button, its
    /// own quick link. Checked before it goes ([`Asked::FromGame`]).
    ///
    /// [`Asked::FromGame`]: crate::play::Asked::FromGame
    FromGame(String),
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
    /// A change to the character's containers' choices, or to a label kept
    /// for every character, from the Containers widget.
    Containers(containers::Contained),
    /// The window of its own the widget is drawn in closes: nothing, for a
    /// widget in a layout.
    Close,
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
    /// What the Skill trainer widget asks of the character's trainer.
    Trainer(crate::trainer::Ask),
    /// A hotbar's button in slot `from` moved to slot `to`.
    MoveButton {
        /// The bar, by name.
        bar: String,
        from: u16,
        to: u16,
    },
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
    /// An Uberbar widget's rows, the day's numbers and its doll's picture.
    pub(crate) uberbar: Option<uberbar::UberbarShown>,
    /// Each of its rows' looks, for a widget of several rows.
    pub(crate) rows: Option<hydra_board::rows::RowLooks>,
    /// The Enhancive timers widget's look.
    pub(crate) enhancive_timers: Option<hydra_board::enhancive_timers::EnhanciveTimersLook>,
    /// A hand, spell hand or reserve widget's label, when the player wrote
    /// one.
    pub(crate) label: Option<labels::LabelLook>,
    /// The Aim widget's look and the aim remembered from the last run:
    /// none for another character's.
    pub(crate) aim: Option<aim::AimShown>,
    /// How a room list lays out its names.
    pub(crate) list: Option<listed::Listing>,
    /// The Targets or Players list's own: its arm count, its group marks.
    pub(crate) roster: Option<roster::RosterLook>,
    /// The quick bar's own links and the page picked.
    pub(crate) quick: Option<hydra_ui::quick::QuickLook>,
    /// The hotbar a Hotbar widget shows.
    pub(crate) hotbar: Option<hotbar::Shown>,
    /// The character's tracked effects, for an effect list of its own: none
    /// for another character's.
    pub(crate) tracked: Option<crate::tracked::TrackedEffects>,
    /// The spell circles' colours, for an effect list.
    pub(crate) circles: Option<hydra_ui::effects::Circles>,
    /// The Timers panel's lists and how it merges them.
    pub(crate) timers: Option<effects::TimersLook>,
    /// An effect list's or the Timers panel's rows as drawn: spells by
    /// number or name, the bars' height and gap; its own over every effects
    /// window's.
    pub(crate) effects: Option<effects::EffectRows>,
    /// A Chip widget's chip.
    pub(crate) chip: Option<hydra_board::chips::Chip>,
    /// The minimap's zooms and how many maps out it draws.
    pub(crate) minimap: Option<minimap::MinimapLook>,
    /// An indicator's look: a pill or an icon, hidden while off or not.
    pub(crate) indicator: Option<status::IndicatorShown>,
    /// A custom indicator's name, rule and look.
    pub(crate) custom: Option<custom_indicator::CustomIndicator>,
    /// A Compass widget's set, by its folder's path; none, in words.
    pub(crate) compass: Option<String>,
    /// The character's goal profiles' names, for its own Skill trainer:
    /// none for another character's.
    pub(crate) profiles: Option<Vec<String>>,
    /// The character's containers' choices, for its own Containers widget:
    /// none for another character's.
    pub(crate) containers: Option<containers::ContainersShown>,
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod character_tests {
    use super::Character;

    fn on(game: &str, name: &str) -> Character {
        Character {
            name: name.to_owned(),
            game: game.to_owned(),
            snapshot: None,
            minimap: None,
        }
    }

    /// One name on two games is told apart by its game; a name alone
    /// stays as it was.
    #[test]
    fn a_name_on_two_games_is_named_with_its_game() {
        let all = [
            on("GS3", "Nisugi"),
            on("GSF", "Nisugi"),
            on("GS3", "Baelor"),
        ];
        assert_eq!(all[0].key(&all), "GS3:Nisugi");
        assert_eq!(all[1].key(&all), "GSF:Nisugi");
        assert_eq!(all[2].key(&all), "Baelor");
        assert!(all[1].is("GSF:Nisugi"));
        assert!(!all[0].is("GSF:Nisugi"));
        assert!(all[2].is("baelor"), "a bare name, as layouts kept it");
    }
}
