//! A character's play window: one command input that sends on this
//! character, and its widgets -- the story, the room, the vitals, the
//! clocks, the injuries and the rest -- held by windows inside it that drag,
//! resize and snap, their layout kept by the character's name.
//!
//! The keys' actions are in `keyed.rs` and the Find bar in `find.rs`.
//!
//! A play window has one command input, and a command sent in it is sent on
//! that character. One window per character; closing it leaves the character
//! running, and the hub opens it again.
//!
//! What it shows are widgets, each one thing (`crate::widget`), held by
//! windows inside it -- a standalone window around one, or a custom window
//! of several, bare (`holders.rs`, `crate::layout`).
//!
//! **The focus rule**: a click nothing else took returns the
//! keyboard to the command input, so the player can type without clicking it.

pub(crate) mod arrange;
mod calibrator;
mod command_line;
mod draw;
mod drawers;
mod find;
mod history;
mod holders;
mod keyed;
mod links;
pub(crate) use links::MenuNav;
mod menu;
mod options;
mod stacking;
pub(crate) mod titlebar;
mod trainer_popup;

use std::path::PathBuf;
use std::sync::Arc;

use egui::Id;
use hydra_session::{Snapshot, State};
use hydra_ui::{History, Story, complete};

use crate::layout::{Drawers, Layout, Zones};
use crate::widget::Widget;
use holders::Engaged;
pub(crate) use options::{DRAWERS_PAGE, PREFIX as WIDGET_PAGE, Pictures, Shelved, thresholds};

pub(crate) use hydra_ui::game_line;

/// The height of macOS's own title bar, points: Hydra's bar is at least
/// as tall when the system's buttons sit on it.
const MAC_TITLE_BAR: f32 = 32.0;

/// What a play window asks for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asked {
    /// Send this line on the character, as typed.
    Send(String),
    /// Run this chain on the character (`hydra_session::steps`): a hotbar
    /// button's, a macro's.
    Chain(String),
    /// Press the hotbar `bar`'s button `id`, as a click on it does: its
    /// chain run as the button's state chooses now.
    Press {
        /// The bar.
        bar: String,
        /// The button's id.
        id: String,
    },
    /// Send this line the game gave -- a link's command, a dialog's button,
    /// an object menu's entry -- once checked ([`game_line`]): one line, a
    /// Hydra or Lich command included.
    FromGame(String),
    /// Send this line as `Send` does: a menu asked for on a click, which the
    /// player did not type, and the story does not echo (`_menu`).
    Quietly(String),
    /// Keep this custom window in the presets every character adds from.
    SavePreset(crate::layout::Preset),
    /// Forget the preset of this name.
    ForgetPreset(String),
    /// Use this macro set over set 0, kept for the character: a key's
    /// action.
    UseSet(u8),
    /// Bring up the play window of the hub's first to ninth character: a
    /// key's action.
    Character(u8),
    /// Open the settings menu on this character, at this page when one is
    /// named: its keys, or a widget's own page.
    Settings(Option<String>),
    /// Read the keybinds files again.
    ReloadKeys,
    /// Open the character's log window.
    Log,
    /// What the title bar's Menu was asked for, from this character.
    Menu(crate::main_menu::Choice),
    /// Step the zoom of every window up (`1`) or down (`-1`): the title
    /// bar's − or +.
    Zoom(i8),
    /// Say a room of the map in the character's story, from its minimap:
    /// its number and title alone when `brief`.
    Room {
        /// The map's room number.
        id: u32,
        /// Only its number and title.
        brief: bool,
    },
    /// Run this on the character's own command line, its command symbol
    /// put before it: a travel command from its minimap.
    Command(String),
    /// Do this with the character's skill trainer.
    Trainer(crate::trainer::Ask),
    /// Bring this rule, made from a line, to the Streams page to be looked
    /// over and saved: *Send lines like this to*.
    StreamRule(Box<crate::stream_editor::Brought>),
    /// Fights kept in the story as well as combat (`true`), or moved out
    /// of it: the stream rule that takes them changed.
    KeepCombat(bool),
    /// The lines like this one are part of a fight (`true`), or not: the
    /// player's word, kept for the chunk kinds.
    FightPart(bool, Vec<hydra_ui::StyledRun>),
}

/// What a play window shows this frame.
pub(crate) struct PlayView<'a> {
    /// The character.
    pub(crate) name: &'a str,
    /// How it is connected.
    pub(crate) lifecycle: State,
    /// What it knows, once its feed has seen anything.
    pub(crate) snapshot: Option<&'a Snapshot>,
    /// Its story and Hydra's messages.
    pub(crate) story: &'a Story,
    /// The other characters running, which a widget may follow.
    pub(crate) others: &'a [crate::widget::Character],
    /// The presets a player saved, which every character adds from.
    pub(crate) presets: &'a crate::layout::Library,
    /// `NumLock` as the numpad's last press showed it; `None` before one.
    pub(crate) numlock: Option<bool>,
    /// What the keybinds say: how many, from where, and what is wrong.
    pub(crate) keys: &'a [String],
    /// The macro set the character uses over set 0; 0 for set 0 alone.
    pub(crate) set: u8,
    /// Where it is on the map, as its minimap draws it; `None` with no map.
    pub(crate) minimap: Option<&'a hydra_map::MinimapView>,
    /// What its Travel widget shows; `None` with none placed.
    pub(crate) travel: Option<&'a crate::widget::travel::TravelView>,
    /// What its Notes widget shows; `None` with none placed.
    pub(crate) notes: Option<&'a crate::widget::notes::NotesView>,
    /// What its skill trainer shows.
    pub(crate) trainer: Option<&'a crate::trainer::TrainerView>,
    /// How its creatures' tags look, while `.targetid` shows them.
    pub(crate) tags: Option<hydra_model::targetid::Style>,
    /// Its command symbol, once its session has one.
    pub(crate) symbol: Option<char>,
    /// Its commands' first words, which Tab completes after the symbol.
    pub(crate) commands: &'a [String],
    /// The streams the stream rules make, offered for a window beside the
    /// game's and those it has heard.
    pub(crate) streams: &'a [String],
    /// Whether fights stay in the story as well as combat; `None` while no
    /// stream rule takes them.
    pub(crate) combat_kept: Option<bool>,
}

/// How banners are shown now, as the *Banners* page says: set each frame
/// for every play window to draw by.
pub(crate) fn set_banner(context: &egui::Context, look: hydra_board::banner::Look) {
    context.data_mut(|data| data.insert_temp(banner_id(), look));
}

/// How banners are shown now; the page's defaults before anything set it.
pub(crate) fn banner(context: &egui::Context) -> hydra_board::banner::Look {
    context
        .data(|data| data.get_temp(banner_id()))
        .unwrap_or_else(|| hydra_board::banner::BannerFile::default().look())
}

fn banner_id() -> egui::Id {
    egui::Id::new("banner-look")
}

/// A play window's own state, which outlives a frame.
#[derive(Debug)]
pub(crate) struct Play {
    /// Which session: every id in the window is its own.
    session: u32,
    /// The character, whose name its layout is kept by.
    name: String,
    /// The game it is on, by its code: its layout is kept by game and name.
    instance: Option<String>,
    /// Where layouts are kept; `None`, and nothing is saved.
    layouts: Option<PathBuf>,
    /// Where its windows sit: saved, or fitted to the window when first drawn.
    layout: Option<Layout>,
    /// The character's tracked effects, kept beside its layout.
    tracked: crate::tracked::TrackedEffects,
    /// The character's goal profiles, kept beside its layout.
    profiles: crate::trainer::GoalProfiles,
    /// The character's containers' choices, kept beside its layout, and the
    /// labels kept for every character.
    containers: crate::widget::containers::ContainersShown,
    /// Where the character aimed when the game last said, kept beside its
    /// layout for the Aim widget until the game says again.
    remembered: crate::widget::aim::Remembered,
    /// The day's numbers for an Uberbar widget, read from the ledger off the
    /// window's thread and kept here.
    uberbar_facts: crate::widget::uberbar::FactsKeeper,
    /// The character's hotbars.
    hotbars: crate::hotbars::Hotbars,
    /// The windows let go for a drag or resize under way.
    engaged: Vec<Engaged>,
    /// Arrange is on: a custom window's cells take the pointer
    /// (`arrange.rs`). Never saved: a play window opens with it off.
    arranging: bool,
    /// What the gesture under way has done to the windows it let go: the
    /// grid and the guides show once one has moved or changed its size,
    /// not merely been clicked (`holders.rs`).
    moving: holders::Moving,
    /// Fitted with the room's parts in a custom window, for the tests of
    /// arranging cells (`Layout::with_room_parts`).
    #[cfg(test)]
    pub(super) room_parts: bool,
    /// The cell being moved or resized, with Arrange on.
    cell: Option<arrange::CellGesture>,
    /// Each custom window's inside as last drawn, from the play area's top
    /// left: where its cells were when a press comes.
    insides: Vec<(u32, egui::Rect)>,
    /// How tall each window's title strip was last drawn, by holder id:
    /// what hiding its title takes off its top (`holders.rs`).
    title_bands: std::collections::HashMap<u32, f32>,
    /// Windows whose title was just hidden or shown again, each with which,
    /// their strip to be taken off or given back when next drawn.
    retitled: Vec<(u32, bool)>,
    /// Where the main area and each open drawer lie this frame.
    zones: Zones,
    /// How far each widget that counts what it says was read, by its id: a
    /// tab not showing shows what came since (`draw.rs`, `unread`).
    read: std::collections::HashMap<u32, u64>,
    /// The Add-a-widget list, while open (`menu.rs`).
    adding: Option<menu::Adding>,
    /// A window's or widget's right-click menu, while open (`menu.rs`).
    menu: Option<menu::Menu>,
    /// An Injuries widget's calibrator, while open (`calibrator.rs`).
    calibrating: Option<calibrator::Calibrator>,
    /// An object's menu, asked of the game on a click, until it is chosen
    /// from or closed (`links.rs`).
    asking: Option<links::Asking>,
    /// The character's object menus asked, by every window, terminal and
    /// page: the next request's number.
    menus_asked: Arc<std::sync::atomic::AtomicU32>,
    /// What a menu asked of the app this frame, which the window hands on.
    out: Option<Asked>,
    /// Why the layout could not be saved, until it can.
    unsaved: Option<String>,
    /// `Some` while a pointer button is held -- a slider or a window being
    /// dragged, whose every step would otherwise write the layout -- and
    /// `Some(true)` once the layout changed meanwhile, to be written when
    /// it is let go.
    save_held: Option<bool>,
    /// When the player last clicked the banners away: those before it are
    /// not shown again.
    banners_gone: Option<std::time::Instant>,
    /// The line being typed.
    input: String,
    /// What was typed, for up and down.
    history: History,
    /// Up or down filled the input, or a key did: its cursor goes to the
    /// end.
    walked: bool,
    /// What finishes the input on Tab, and the ghost after it
    /// (`hydra_ui::complete`).
    completing: complete::Completing,
    /// The window in use, by its placed id: the widget last clicked in,
    /// which the scrolling and tab keys act on (`keyed.rs`).
    in_use: Option<u32>,
    /// The tabs not showing that have lines unread, by placed id, in the
    /// order drawn.
    unread_tabs: Vec<u32>,
    /// The creatures the game lists to attack, and the one targeted: what
    /// Tab goes round.
    targets: (Vec<i64>, Option<i64>),
    /// The Find bar, while it is open (`find.rs`).
    find: Option<find::FindBar>,
    /// The trainer's window of its own (`trainer_popup.rs`).
    trainer_popup: trainer_popup::TrainerPopup,
    /// Where each widget showing was drawn last frame, by placed id: where
    /// the Find bar goes.
    shown_rects: Vec<(u32, egui::Rect)>,
    /// The history's writes, off the window's thread, and why the last
    /// failed (`history.rs`).
    history_saves: crate::store::Later,
    /// The layout's writes, off the window's thread.
    layout_saves: crate::store::Later,
}

impl Play {
    /// A play window for session `session`, the character `name` on the
    /// game `instance` names, with its layout from `layouts` when one was
    /// saved there.
    pub(crate) fn new(
        session: u32,
        name: &str,
        instance: Option<String>,
        layouts: Option<PathBuf>,
    ) -> Self {
        // A change to one of its files still waiting to be written is
        // written first, so none is read as it was: a character started
        // again within the minute a save waits.
        if let Some(dir) = layouts.as_deref()
            && crate::store::pending_for(&crate::layout::character_file(
                dir,
                instance.as_deref(),
                name,
            ))
        {
            crate::store::flush();
        }
        let layout = layouts
            .as_deref()
            .and_then(|dir| Layout::load(dir, instance.as_deref(), name));
        let history = layouts.as_deref().map_or_else(History::default, |dir| {
            history::load(dir, instance.as_deref(), name)
        });
        let tracked = layouts.as_deref().map_or_else(Default::default, |dir| {
            crate::tracked::TrackedEffects::load(dir, instance.as_deref(), name)
        });
        let profiles = layouts.as_deref().map_or_else(Default::default, |dir| {
            crate::trainer::GoalProfiles::load(dir, instance.as_deref(), name)
        });
        let containers = crate::widget::containers::ContainersShown {
            who: name.to_owned(),
            choices: layouts.as_deref().map_or_else(Default::default, |dir| {
                hydra_board::containers::Containers::load(dir, instance.as_deref(), name)
            }),
            shared: layouts.as_deref().map_or_else(
                Default::default,
                hydra_board::containers::SharedLabels::load,
            ),
        };
        let hotbars = layouts.as_deref().map_or_else(Default::default, |dir| {
            crate::hotbars::Hotbars::load(dir, instance.as_deref(), name)
        });
        let remembered = layouts.as_deref().map_or_else(Default::default, |dir| {
            crate::widget::aim::Remembered::load(dir, instance.as_deref(), name)
        });
        Self {
            session,
            name: name.to_owned(),
            instance,
            layouts,
            layout,
            tracked,
            profiles,
            containers,
            remembered,
            hotbars,
            uberbar_facts: crate::widget::uberbar::FactsKeeper::default(),
            engaged: Vec::new(),
            arranging: false,
            moving: holders::Moving::Not,
            #[cfg(test)]
            room_parts: false,
            cell: None,
            insides: Vec::new(),
            title_bands: std::collections::HashMap::new(),
            retitled: Vec::new(),
            zones: Zones::default(),
            read: std::collections::HashMap::new(),
            adding: None,
            menu: None,
            calibrating: None,
            asking: None,
            menus_asked: Arc::default(),
            out: None,
            unsaved: None,
            save_held: None,
            banners_gone: None,
            input: String::new(),
            history,
            walked: false,
            completing: complete::Completing::default(),
            in_use: None,
            unread_tabs: Vec::new(),
            targets: (Vec::new(), None),
            find: None,
            trainer_popup: trainer_popup::TrainerPopup::default(),
            shown_rects: Vec::new(),
            history_saves: crate::store::Later::default(),
            layout_saves: crate::store::Later::default(),
        }
    }

    /// `.savelayout <name>`: this window's whole layout, every window
    /// sized and placed as it is, saved under `name` for any character to
    /// take. What was done.
    ///
    /// # Errors
    ///
    /// No layout yet, nowhere to keep it, or it could not be written.
    pub(crate) fn save_layout_as(&self, name: &str) -> Result<String, String> {
        let dir = self
            .layouts
            .as_deref()
            .ok_or_else(|| "Layouts are not kept anywhere.".to_owned())?;
        let layout = self
            .layout
            .as_ref()
            .ok_or_else(|| "The window has no layout yet.".to_owned())?;
        let path = layout.save_named(dir, name)?;
        Ok(format!("Layout saved as {}.", path.display()))
    }

    /// `.loadlayout <name>`: the layout saved as `name` becomes this
    /// window's, kept under the character's name from now. What was done.
    ///
    /// # Errors
    ///
    /// Nowhere layouts are kept, or no layout of that name reads.
    pub(crate) fn load_layout_named(&mut self, name: &str) -> Result<String, String> {
        let dir = self
            .layouts
            .as_deref()
            .ok_or_else(|| "Layouts are not kept anywhere.".to_owned())?;
        let loaded = Layout::load_named(dir, name).ok_or_else(|| {
            let names = crate::layout::named_layouts(dir);
            if names.is_empty() {
                format!("There is no layout saved as {name}; .savelayout <name> saves this one.")
            } else {
                format!(
                    "There is no layout saved as {name}. Saved: {}.",
                    names.join(", ")
                )
            }
        })?;
        self.layout = Some(loaded);
        self.arranging = false;
        self.save_now();
        Ok(format!("Layout {name} loaded."))
    }

    /// `.loadlayout` alone: the layouts saved, by name.
    pub(crate) fn named_layouts(&self) -> Vec<String> {
        self.layouts
            .as_deref()
            .map(crate::layout::named_layouts)
            .unwrap_or_default()
    }

    /// Whether the window wears Hydra's own title bar, and so no system
    /// frame.
    pub(crate) fn own_title_bar(&self) -> bool {
        self.layout.as_ref().is_some_and(|layout| layout.title.own)
    }

    /// Put `text` in the command input, not sent: a fill macro's key.
    pub(crate) fn fill(&mut self, text: &str) {
        text.clone_into(&mut self.input);
        self.history.reset();
        self.walked = true;
    }

    /// Whether its windows are locked; `None` before it is laid out.
    #[cfg(test)]
    pub(crate) fn locked(&self) -> Option<bool> {
        self.layout.as_ref().map(|layout| layout.locked)
    }

    /// The command input's id.
    pub(crate) fn input_id(&self) -> Id {
        Id::new(("play-input", self.session))
    }

    /// What the top bar asked, done: whether the layout changed, and what
    /// the window is to do.
    fn top_done(&mut self, top: Option<draw::Top>, drawers: Drawers) -> (bool, Option<Asked>) {
        let asked = match top {
            Some(draw::Top::Keys) => Asked::Menu(crate::main_menu::Choice::Editor(
                crate::editors_menu::Editor::Keybinds,
            )),
            Some(draw::Top::Settings) => Asked::Settings(None),
            Some(draw::Top::LayoutSettings) => Asked::Settings(Some(titlebar::PAGE.to_owned())),
            Some(draw::Top::ReloadKeys) => Asked::ReloadKeys,
            Some(draw::Top::Log) => Asked::Log,
            Some(draw::Top::Menu(choice)) => Asked::Menu(choice),
            Some(draw::Top::Zoom(by)) => Asked::Zoom(by),
            Some(draw::Top::AddWidget) => {
                self.adding = Some(menu::Adding::default());
                return (false, None);
            }
            Some(draw::Top::Fit) => {
                self.layout = None;
                return (true, None);
            }
            Some(draw::Top::Drawers) => {
                let layout = self.layout.as_mut();
                return (
                    layout.map(|layout| layout.drawers = drawers).is_some(),
                    None,
                );
            }
            Some(draw::Top::NewCustom) => {
                let Some(layout) = &mut self.layout else {
                    return (false, None);
                };
                layout.new_custom();
                self.arranging = !layout.locked;
                return (true, None);
            }
            None => return (false, None),
        };
        (false, Some(asked))
    }

    /// Draw the window into `ui` -- a viewport's whole area -- and return
    /// what the player asked for, if anything.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, view: &PlayView<'_>) -> Option<Asked> {
        // Held here, or in the settings menu: a widget's page there changes
        // this window's layout too.
        let held = ui.input(|input| input.pointer.any_down())
            || ui
                .ctx()
                .input_for(crate::settings_menu::viewport(), |input| {
                    input.pointer.any_down()
                });
        if held {
            self.save_held.get_or_insert(false);
        } else if self.save_held.take() == Some(true) {
            self.save_now();
        }
        let mut asked = None;
        self.hotbars.fresh(Some(ui.ctx()));
        // An Uberbar placed wants the day's numbers: read when due.
        if let Some(layout) = &self.layout
            && layout.wants_uberbar_facts()
            && let Some(data) = self.layouts.as_deref().and_then(std::path::Path::parent)
            && let Some(instance) = self.instance.as_deref()
        {
            self.uberbar_facts.fresh(
                ui.ctx(),
                data,
                hydra_ledger::Who::new(instance, self.name.as_str()),
            );
        }
        self.completing.symbol = view.symbol;
        if self.completing.words != view.commands {
            self.completing.words = view.commands.to_vec();
        }
        let session = self.session;
        let (mut changed, top_asked) = self.top_bar(ui, view);
        asked = asked.or(top_asked);
        draw::alerts(ui, session, view.story, &mut self.banners_gone);
        // The command line: at the foot of the window, unless a Command line
        // widget is placed, when that widget draws it.
        let placed_input = self.layout.as_ref().is_some_and(Layout::has_input);
        if !placed_input {
            egui::Panel::bottom(Id::new(("play-input-panel", session))).show(ui, |ui| {
                if let Some(line) = self.input(ui) {
                    asked = Some(Asked::Send(line));
                }
            });
        }
        let area = ui.available_rect_before_wrap();
        if let Some(snapshot) = view.snapshot {
            let targeting = &snapshot.state.targeting;
            self.targets = (targeting.ids().to_vec(), targeting.current());
        }
        self.ask_find(ui.ctx());
        // A Command line widget's line, entered, is sent with what the
        // widgets asked (`holders.rs`).
        changed |= self.arrange(ui, view);
        self.find_bar(ui.ctx(), area);
        self.trainer_popup(ui.ctx(), area, view.trainer);
        let heard: Vec<&str> = view.story.streams.ids().collect();
        let made = (view.streams.iter().map(String::as_str)).filter(|id| !heard.contains(id));
        let received: Vec<Widget> = (heard.iter().copied().chain(made))
            .map(|id| Widget::Stream(id.to_owned()))
            .chain(view.snapshot.into_iter().flat_map(|snapshot| {
                (snapshot.state.dialogs.iter()).map(|(id, _)| Widget::Dialog(id.to_owned()))
            }))
            .collect();
        let state = view.snapshot.map(|snapshot| &snapshot.state);
        changed |= self.add_list(
            ui.ctx(),
            area,
            (view.others, state),
            view.presets,
            &received,
        );
        changed |= self.right_click(
            ui.ctx(),
            area,
            (view.others, &received, view.streams, view.combat_kept),
        );
        self.object_menu(ui.ctx(), view);
        self.calibrator(ui.ctx());
        crate::carry::show(ui.ctx(), session);
        asked = asked.or(self.out.take());
        if changed {
            self.save();
        }
        // The focus rule: nothing holds the keyboard, so the input takes it.
        if ui.ctx().memory(|memory| memory.focused().is_none()) {
            let id = self.input_id();
            ui.ctx().memory_mut(|memory| memory.request_focus(id));
        }
        asked
    }

    /// Whether its layout holds a minimap.
    pub(crate) fn maps(&self) -> bool {
        self.layout.as_ref().is_some_and(Layout::maps)
    }

    /// Whether its layout holds a Travel widget.
    pub(crate) fn travels(&self) -> bool {
        self.layout.as_ref().is_some_and(Layout::travels)
    }

    /// Whether a Notes widget is placed: the notes file is read once one is.
    pub(crate) fn notes(&self) -> bool {
        self.layout.as_ref().is_some_and(Layout::notes)
    }

    /// What the window asked and has not yet given up: taken.
    #[cfg(test)]
    pub(crate) fn take_out(&mut self) -> Option<Asked> {
        self.out.take()
    }

    /// Change the tracked effects, and keep them, when the change changed
    /// anything.
    pub(crate) fn track(&mut self, change: crate::tracked::Change) {
        if !self.tracked.apply(change) {
            return;
        }
        let Some(dir) = &self.layouts else {
            return;
        };
        self.unsaved = self
            .tracked
            .save(dir, self.instance.as_deref(), &self.name)
            .err()
            .map(|why| why.to_string());
    }

    /// Change the character's containers' choices, or a label kept for every
    /// character, and keep them, when the change changed anything.
    pub(crate) fn contain(&mut self, change: crate::widget::containers::Contained) {
        use crate::widget::containers::Contained;
        let saved = match change {
            Contained::Own(change) => {
                if !self.containers.choices.apply(change) {
                    return;
                }
                self.layouts.as_ref().map(|dir| {
                    self.containers
                        .choices
                        .save(dir, self.instance.as_deref(), &self.name)
                })
            }
            Contained::Shared(name, label) => {
                if !self.containers.shared.set(name, label) {
                    return;
                }
                self.layouts
                    .as_ref()
                    .map(|dir| self.containers.shared.save(dir))
            }
        };
        if let Some(saved) = saved {
            self.unsaved = saved.err().map(|why| why.to_string());
        }
    }

    /// The game has said where the character aims (`GameState::aim_said`):
    /// kept for the next run when it is news.
    fn remember_aim(&mut self, state: Option<&hydra_model::GameState>) {
        let Some(state) = state.filter(|state| state.aim_said) else {
            return;
        };
        if !self.remembered.heard(state.aiming.as_deref()) {
            return;
        }
        if let Some(dir) = &self.layouts {
            self.remembered
                .save(dir, self.instance.as_deref(), &self.name);
        }
    }

    /// The character's object menus numbered by `menus`, its seat's
    /// count, which every window, terminal and page on it shares.
    pub(crate) fn share_menus(&mut self, menus: Arc<std::sync::atomic::AtomicU32>) {
        self.menus_asked = menus;
    }

    /// The character's hotbars.
    /// This window now `session`'s: the character reconnected, a new
    /// session, and keeps its window as it was -- its history, its layout,
    /// its tracked effects -- rather than reading each from a file a save
    /// may not have reached.
    pub(crate) fn reseat(&mut self, session: u32) {
        self.session = session;
    }

    /// The history's lines, oldest first.
    #[cfg(test)]
    pub(crate) fn history_lines(&self) -> &[String] {
        self.history.lines()
    }

    /// `line` typed and entered, as the player would.
    #[cfg(test)]
    pub(crate) fn type_line(&mut self, line: &str) -> Option<String> {
        self.input = line.to_owned();
        self.enter()
    }

    pub(crate) fn hotbars_mut(&mut self) -> &mut crate::hotbars::Hotbars {
        &mut self.hotbars
    }

    /// Its hotbars and their icons, to read.
    pub(crate) fn hotbars(&self) -> &crate::hotbars::Hotbars {
        &self.hotbars
    }

    /// What pressing the hotbar `bar`'s button `key` sends in `world`, as
    /// `.hotbar` asks; or why nothing is.
    pub(crate) fn hotbar_press(
        &mut self,
        (bar, key): (&str, &str),
        world: &hydra_ui::condition::World<'_>,
    ) -> Result<String, String> {
        self.hotbars.fresh(None);
        let hotbars = &mut self.hotbars;
        crate::hotbars::press(
            &hotbars.file,
            (&hotbars.macros, &mut hotbars.runs),
            bar,
            key,
            world,
        )
    }

    /// The chain the macro `name` runs in `world`, as a key or `.macro`
    /// asks; or why nothing is.
    pub(crate) fn macro_run(
        &mut self,
        name: &str,
        world: &hydra_ui::condition::World<'_>,
    ) -> Result<String, String> {
        self.hotbars.fresh(None);
        let hotbars = &mut self.hotbars;
        hydra_board::macro_chain(
            &hotbars.macros,
            name,
            world,
            (&mut hotbars.runs, std::time::Instant::now()),
        )
    }

    /// A goal profile saved or deleted, and kept; or loaded, which is the
    /// change to ask of the character's trainer.
    pub(crate) fn profiled(
        &mut self,
        profiled: crate::trainer::Profiled,
    ) -> Option<crate::trainer::Ask> {
        use crate::trainer::{Ask, Change, Profiled};
        match profiled {
            Profiled::Load(name) => {
                let goals = self.profiles.profiles.get(&name)?.clone();
                return Some(Ask::Change(Change::Aim { name, goals }));
            }
            Profiled::Save { name, goals } => {
                self.profiles.profiles.insert(name.clone(), goals.clone());
                self.change_profile(&name, Some(goals));
            }
            Profiled::Delete(name) => {
                self.profiles.profiles.remove(&name)?;
                self.change_profile(&name, None);
            }
        }
        None
    }

    /// The profile `name` kept as `goals`, or deleted, in the character's
    /// file as it stands, beside what a web page keeps there.
    fn change_profile(&self, name: &str, goals: Option<std::collections::BTreeMap<u32, i64>>) {
        if let Some(dir) = &self.layouts {
            crate::trainer::GoalProfiles::change(
                dir,
                self.instance.as_deref(),
                &self.name,
                (name, goals),
            );
        }
    }

    /// Keep the layout under the character's name, or say why it could not
    /// be: at once, unless a pointer button is held, when it is kept once
    /// the button is let go.
    fn save(&mut self) {
        if let Some(due) = self.save_held.as_mut() {
            *due = true;
            return;
        }
        self.save_now();
    }

    /// Write a layout change still waiting on a held button: the window is
    /// closing, and will not see the button let go.
    pub(crate) fn keep_waiting_layout(&mut self) {
        if self.save_held.take() == Some(true) {
            self.save_now();
        }
    }

    fn save_now(&mut self) {
        let (Some(dir), Some(layout)) = (&self.layouts, &self.layout) else {
            return;
        };
        layout.save_later(
            &mut self.layout_saves,
            dir,
            (self.instance.as_deref(), &self.name),
        );
    }

    /// How large its window draws everything: its layout's own zoom, held
    /// in Hydra's bounds; none, Hydra's zoom.
    pub(crate) fn zoom(&self) -> Option<f32> {
        self.layout
            .as_ref()
            .and_then(|layout| layout.zoom)
            .filter(|zoom| zoom.is_finite())
            .map(|zoom| zoom.clamp(hydra_board::own::ZOOM_LEAST, hydra_board::own::ZOOM_MOST))
    }

    /// Its window drawn `by` steps larger, smaller below 0, from `from`, the
    /// zoom it is drawn at now: held in Hydra's bounds, rounded to a
    /// hundredth, and kept with its layout. What it is; none with no layout
    /// yet.
    pub(crate) fn zoom_by(&mut self, by: i8, from: f32) -> Option<f32> {
        use hydra_board::own::{ZOOM_LEAST, ZOOM_MOST, ZOOM_STEP};
        let layout = self.layout.as_mut()?;
        let zoom = from + f32::from(by) * ZOOM_STEP;
        let zoom = (zoom.clamp(ZOOM_LEAST, ZOOM_MOST) * 100.0).round() / 100.0;
        layout.zoom = Some(zoom);
        self.save();
        Some(zoom)
    }

    /// The top bar, drawn and its asks done: whether the layout changed,
    /// and what the window is to do.
    fn top_bar(&mut self, ui: &mut egui::Ui, view: &PlayView<'_>) -> (bool, Option<Asked>) {
        let session = self.session;
        let unsaved = self
            .unsaved
            .clone()
            .or_else(|| self.layout_saves.failed())
            .map(|why| format!("Layout not saved: {why}"))
            .or_else(|| {
                (self.history_saves.failed()).map(|why| format!("History not saved: {why}"))
            });
        let mut arranging = self.arranging;
        let mut locked = self.layout.as_ref().is_some_and(|layout| layout.locked);
        let set_guides = self
            .layout
            .as_ref()
            .map(crate::layout::Layout::guides)
            .unwrap_or_default();
        let mut guides = set_guides;
        let mut drawers = self
            .layout
            .as_ref()
            .map_or_else(Drawers::default, |layout| layout.drawers);
        let title = self
            .layout
            .as_ref()
            .map(|layout| layout.title.clone())
            .unwrap_or_default();
        let mut panel = egui::Panel::top(Id::new(("play-top", session)));
        // On macOS the system's buttons sit on a taller title bar than
        // Hydra's: the bar is made as tall, its words centred beside them.
        if title.own && cfg!(target_os = "macos") {
            panel = panel.min_size(MAC_TITLE_BAR);
        }
        let top = panel
            .show(ui, |ui| {
                draw::top(
                    ui,
                    view,
                    &title,
                    &mut drawers,
                    (&mut arranging, &mut locked, &mut guides),
                    unsaved.as_deref(),
                )
            })
            .inner;
        // On macOS the window keeps the system's edges.
        if title.own && !cfg!(target_os = "macos") {
            draw::resize_edges(ui.ctx());
        }
        self.arranging = arranging && !locked;
        if let Some(layout) = &mut self.layout
            && layout.locked != locked
        {
            layout.locked = locked;
            self.save();
        }
        if let Some(layout) = &mut self.layout
            && guides != set_guides
        {
            layout.set_guides(guides);
            self.save();
        }
        self.top_done(top, drawers)
    }

    /// The command input at the window's foot: Enter sends. Up and down
    /// walk what was sent as keys bind them (`keyed.rs`).
    fn input(&mut self, ui: &mut egui::Ui) -> Option<String> {
        let id = self.input_id();
        let mut typing = command_line::Typing {
            input: &mut self.input,
            walked: &mut self.walked,
            history: &self.history,
            id,
        };
        if command_line::command_line(ui, &mut typing) {
            self.enter()
        } else {
            None
        }
    }
}

impl Drop for Play {
    /// Hydra closing mid-drag keeps the layout change it was waiting on.
    fn drop(&mut self) {
        self.keep_waiting_layout();
    }
}

#[cfg(test)]
pub(crate) mod tests;
