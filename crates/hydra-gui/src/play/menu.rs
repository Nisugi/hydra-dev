//! A play window's two menus.
//!
//! **Add a widget**, from the Layout menu: every kind in one list, grouped
//! by what they show, each group a fold, closed until opened; each kind
//! says whether one is shown already. Typing finds a kind in every group
//! at once, listed under its group's name. A click adds it in a standalone
//! window of its own. Above them the presets, Hydra's and those saved: a
//! click places a copy. At the bottom, closed, the **Advanced** place: the
//! character what is added follows, when another than the window's own --
//! a party's vitals in one window, say.
//!
//! **A right-click** on a window or a widget in one opens its menu: remove
//! it, or add a tab beside it of a kind of its own group (a stream beside a
//! stream); on the combat stream, whether fights stay in the story too;
//! rename, save as a preset or remove a custom window; and one
//! **Advanced** entry, closed,
//! for the character the widget follows. On a line of the game's, it first
//! offers to send the lines like it to another stream: a stream rule made
//! from it, brought to the Streams page to be looked over and saved. Neither menu offers a story to
//! another character: no window mixes two characters' story.

use std::collections::HashSet;

use egui::{Id, Order, Pos2, Rect, RichText, vec2};

use super::{Asked, Play};
use crate::layout::{CellRect, Holds, Layout, Library, Preset};
use crate::widget::{Character, Group, Widget};

/// The Add-a-widget list, open.
#[derive(Debug, Default)]
pub(super) struct Adding {
    /// What was typed to find a widget.
    search: String,
    /// The character what is added follows, chosen in the Advanced place;
    /// `None`, the window's own.
    whose: Option<String>,
}

/// A window's or widget's right-click menu, open.
#[derive(Debug)]
pub(super) struct Menu {
    /// The window it is for.
    holder: u32,
    /// The widget it is for, when it was opened on one.
    placed: Option<u32>,
    /// Where it opened.
    at: Pos2,
    /// A custom window's new title, while it is being typed.
    renaming: Option<String>,
    /// The name a custom window is saved as a preset under, while typed.
    saving: Option<String>,
    /// The kinds a tab could be added of, listed.
    tabbing: bool,
    /// The line of the game's it was opened on, if it was.
    line: Option<crate::widget::lines::Pointed>,
    /// The streams the line could be sent to, listed.
    sending: bool,
}

/// What a menu was asked to do.
enum Act {
    Remove(u32),
    RemoveWindow,
    /// The window behind every other.
    SendToBack,
    Rename(String),
    Follow(u32, Option<String>),
    Save(String),
    /// The widget's own settings page.
    Settings(u32),
    /// The custom window's own settings page.
    WindowSettings,
    /// A tab of this kind beside the widget.
    AddTab(u32, Widget),
    /// The widget's tab moved along its strip.
    MoveTab(u32, crate::layout::Shift),
    /// The calibrator, on this Injuries widget's picture (`calibrator.rs`).
    Calibrate(u32, String),
    /// A rule sending the lines like the one it was opened on to this
    /// stream; one of the player's own to name, for none.
    SendLike(String),
    /// The lookout's line it was opened on forgotten (`forget`) or shown
    /// always (`always`): `.lookout`'s word.
    Lookout(&'static str),
    /// Fights kept in the story as well as combat (`true`), or moved.
    KeepCombat(bool),
    /// The line it was opened on is part of a fight (`true`), or not.
    FightPart(bool),
}

impl Play {
    /// The Add-a-widget list, while it is open, over the play `area`, with
    /// `others` the characters a widget could follow and `state` the
    /// character's, a field of which may be picked as a widget. Whether it
    /// changed the layout.
    pub(super) fn add_list(
        &mut self,
        context: &egui::Context,
        area: Rect,
        (others, state): (&[Character], Option<&hydra_model::GameState>),
        library: &Library,
        received: &[Widget],
    ) -> bool {
        let Some(shown) = self.layout.as_ref().map(kinds_shown) else {
            return false;
        };
        let Some(adding) = self.adding.as_mut() else {
            return false;
        };
        let every = kinds(received);
        let mut open = true;
        let mut chosen = None;
        let mut preset = None;
        let mut forget = None;
        // Above every widget window, those in the foreground among them,
        // so a window it adds to is never drawn over it.
        let shown = egui::Window::new("Add a widget")
            .id(Id::new(("add-widget", self.session)))
            .open(&mut open)
            .collapsible(false)
            .order(egui::Order::Foreground)
            .default_size([260.0, 420.0])
            .default_pos(area.right_top() + vec2(-290.0, 10.0))
            .show(context, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut adding.search).hint_text("Find a widget..."),
                );
                let search = adding.search.to_lowercase();
                // As wide as the window, so its bar is at the window's edge.
                egui::ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        presets(
                            ui,
                            (self.session, &search),
                            library,
                            &mut preset,
                            &mut forget,
                        );
                        let mut offer = |ui: &mut egui::Ui, kind: &Widget| {
                            ui.horizontal(|ui| {
                                let own_only = adding.whose.is_some() && kind.is_story();
                                if ui
                                    .add_enabled(!own_only, egui::Button::new(kind.name()))
                                    .clicked()
                                {
                                    chosen = Some(kind.clone());
                                }
                                if shown.contains(kind) {
                                    ui.weak("shown");
                                }
                            });
                        };
                        for group in Group::ALL {
                            let kinds: Vec<&Widget> = every
                                .iter()
                                .filter(|kind| kind.group() == group)
                                .filter(|kind| kind.name().to_lowercase().contains(&search))
                                .collect();
                            if kinds.is_empty() {
                                continue;
                            }
                            let heading = group.name().to_uppercase();
                            fold(ui, (self.session, &heading), &search, |ui| {
                                for kind in kinds {
                                    offer(ui, kind);
                                }
                            });
                        }
                        if let Some(field) = field_fold(ui, (self.session, &search), state) {
                            chosen = Some(field);
                        }
                        advanced(ui, &mut adding.whose, others);
                    });
            });
        if let Some(shown) = shown {
            context.move_to_top(shown.response.layer_id);
        }
        let whose = adding_whose(self.adding.as_ref());
        if !open {
            self.adding = None;
        }
        if let Some(name) = forget {
            self.out = Some(Asked::ForgetPreset(name));
        }
        let Some(layout) = self.layout.as_mut() else {
            return false;
        };
        if let Some(preset) = preset {
            layout.add_preset(&preset, whose.as_deref());
            return true;
        }
        let Some(kind) = chosen else {
            return false;
        };
        layout.add_widget(kind, whose);
        true
    }

    /// A right-click on a window or a widget in one, at the play `area`,
    /// opens its menu; the menu, while open, over everything. `own` are the
    /// streams of the player's own a line could be sent to; `combat_kept`
    /// whether fights stay in the story too, `None` with no rule taking
    /// them. Whether it changed the layout.
    pub(super) fn right_click(
        &mut self,
        context: &egui::Context,
        area: Rect,
        (others, received, own, combat_kept): (&[Character], &[Widget], &[String], Option<bool>),
    ) -> bool {
        let (secondary, pressed, pointer, escape) = context.input(|input| {
            (
                input.pointer.secondary_clicked(),
                input.pointer.primary_pressed(),
                input.pointer.interact_pos(),
                input.key_pressed(egui::Key::Escape),
            )
        });
        if escape {
            self.menu = None;
        }
        if secondary
            && let Some(at) = pointer
            && let Some((holder, placed)) = self.under(context, area, at)
        {
            self.menu = Some(Menu {
                holder,
                placed,
                at,
                renaming: None,
                saving: None,
                tabbing: false,
                line: crate::widget::lines::pointed(context),
                sending: false,
            });
        }
        let (Some(menu), Some(layout)) = (self.menu.as_mut(), self.layout.as_ref()) else {
            return false;
        };
        let mut act = None;
        let shown = egui::Area::new(Id::new(("play-menu", self.session)))
            .order(Order::Foreground)
            .fixed_pos(menu.at)
            .show(context, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(170.0);
                    act = items(ui, menu, layout, (others, received, own), combat_kept);
                });
            });
        let outside = pressed && pointer.is_some_and(|at| !shown.response.rect.contains(at));
        let Some(act) = act else {
            if outside {
                self.menu = None;
            }
            return false;
        };
        let holder = menu.holder;
        let line = menu.line.take();
        self.menu = None;
        if let Some(asked) = asked_of(&act, line.as_ref(), holder) {
            self.out = Some(asked);
            return false;
        }
        let Some(layout) = self.layout.as_mut() else {
            return false;
        };
        if let Act::Save(name) = &act {
            if let Some(Holds::Custom(custom)) = layout.holder(holder).map(|found| &found.holds) {
                self.out = Some(Asked::SavePreset(Preset::of(name, custom)));
            }
            return false;
        }
        if let Act::Calibrate(placed, picture) = act {
            self.calibrating = Some(super::calibrator::Calibrator::open(placed, picture));
            return false;
        }
        match act {
            Act::Remove(placed) => layout.remove_widget(holder, placed),
            Act::RemoveWindow => layout.remove_window(holder),
            Act::SendToBack => {
                layout.send_to_back(holder);
                sink(context, super::holders::id(self.session, holder));
            }
            Act::Rename(title) => layout.rename(holder, &title),
            Act::Follow(placed, who) => layout.follow(placed, who),
            Act::AddTab(beside, kind) => {
                let _ = layout.add_tab(holder, beside, kind);
            }
            Act::MoveTab(placed, shift) => {
                let _ = layout.move_tab(placed, shift);
            }
            Act::Save(_)
            | Act::Settings(_)
            | Act::WindowSettings
            | Act::Calibrate(..)
            | Act::SendLike(_)
            | Act::Lookout(_)
            | Act::KeepCombat(_)
            | Act::FightPart(_) => {}
        }
        true
    }

    /// The window at `at` on top, and the widget there in it, if any: a
    /// standalone window's own, or the cell's in a custom window.
    fn under(&self, context: &egui::Context, area: Rect, at: Pos2) -> Option<(u32, Option<u32>)> {
        let layout = self.layout.as_ref()?;
        let on_top = context.layer_id_at(at)?.id;
        let holder = layout
            .holders
            .iter()
            .find(|holder| on_top == super::holders::id(self.session, holder.id))?;
        let placed = match &holder.holds {
            Holds::One(placed) => Some(placed.id),
            Holds::Custom(custom) => {
                let inside = self
                    .insides
                    .iter()
                    .find(|(id, _)| *id == holder.id)
                    .map(|(_, inside)| inside.translate(area.min.to_vec2()))?;
                custom
                    .cells
                    .iter()
                    .rev()
                    .find(|cell| cell.rect().translate(inside.min.to_vec2()).contains(at))
                    .and_then(|cell| cell.shown().map(|shown| shown.id))
            }
        };
        Some((holder.id, placed))
    }
}

/// One group of the list, under `heading`, a fold closed until opened, in
/// play window `session`'s list; while `search` holds words, every group
/// lies open under its name, so all that is found shows at once.
fn fold(
    ui: &mut egui::Ui,
    (session, heading): (u32, &str),
    search: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    if search.is_empty() {
        egui::CollapsingHeader::new(RichText::new(heading).small())
            .id_salt(("add-widget-group", session, heading))
            .default_open(false)
            .show(ui, add_contents);
    } else {
        ui.label(RichText::new(heading).small().weak());
        add_contents(ui);
    }
}

/// The fold a value of the game state is picked under.
pub(crate) const FIELD_FOLD: &str = "A VALUE FROM THE GAME STATE";

/// Any one value of the game state, as a Field widget: the room's id, the
/// silver, a count; the one picked, if one was. Not while the list is
/// narrowed to something else: the picker has a filter of its own.
fn field_fold(
    ui: &mut egui::Ui,
    (session, search): (u32, &str),
    state: Option<&hydra_model::GameState>,
) -> Option<Widget> {
    let wanted =
        search.is_empty() || FIELD_FOLD.to_lowercase().contains(search) || "field".contains(search);
    if !wanted {
        return None;
    }
    let mut chosen = None;
    fold(ui, (session, FIELD_FOLD), search, |ui| {
        ui.weak("One value, on a line of its own: pick it from the game state.");
        let key = Id::new(("play-field-pick", session));
        if let Some(path) = crate::widget::field::pick(ui, state, key) {
            chosen = Some(Widget::Field(path));
        }
    });
    chosen
}

/// The presets, Hydra's and those saved, whose names hold `search`: a click
/// on one chooses it, a player's own can be forgotten.
fn presets(
    ui: &mut egui::Ui,
    (session, search): (u32, &str),
    library: &Library,
    chosen: &mut Option<Preset>,
    forget: &mut Option<String>,
) {
    let found = |preset: &&Preset| preset.name.to_lowercase().contains(search);
    let hydras = Preset::hydras();
    let hydras: Vec<&Preset> = hydras.iter().filter(found).collect();
    let saved: Vec<&Preset> = library.presets().iter().filter(found).collect();
    if hydras.is_empty() && saved.is_empty() {
        return;
    }
    fold(ui, (session, "PRESETS"), search, |ui| {
        for preset in hydras {
            if ui.button(&preset.name).clicked() {
                *chosen = Some(preset.clone());
            }
        }
        for preset in saved {
            ui.horizontal(|ui| {
                if ui.button(&preset.name).clicked() {
                    *chosen = Some(preset.clone());
                }
                if ui
                    .small_button("Forget")
                    .on_hover_text("Forget this preset; windows placed from it stay")
                    .clicked()
                {
                    *forget = Some(preset.name.clone());
                }
            });
        }
    });
    // Outside the fold, so it is seen with the fold closed.
    if let Some(why) = library.not_saved() {
        ui.colored_label(
            crate::theme::color(ui.ctx(), crate::theme::T::Wrong),
            format!("Presets not saved: {why}"),
        );
    }
}

/// The character the list's Advanced place chose, if another.
fn adding_whose(adding: Option<&Adding>) -> Option<String> {
    adding.and_then(|adding| adding.whose.clone())
}

/// Every kind shown somewhere in `layout`.
fn kinds_shown(layout: &Layout) -> HashSet<Widget> {
    layout
        .placed()
        .into_iter()
        .map(|placed| placed.widget.clone())
        .collect()
}

/// The Advanced place, closed until opened: which character `whose` is, of
/// this one and `others`.
fn advanced(ui: &mut egui::Ui, whose: &mut Option<String>, others: &[Character]) {
    egui::CollapsingHeader::new("Advanced")
        .default_open(false)
        .show(ui, |ui| {
            ui.label("Show for");
            ui.radio_value(whose, None, "This character");
            for other in others {
                let key = other.key(others);
                ui.radio_value(whose, Some(key.clone()), key);
            }
            if others.is_empty() {
                ui.weak("No other character is running.");
            }
            if whose.is_some() {
                ui.weak("A story stays with its own character.");
            }
        });
}

/// A menu's items, for what it was opened on; what was asked, if anything.
fn items(
    ui: &mut egui::Ui,
    menu: &mut Menu,
    layout: &Layout,
    (others, received, own): (&[Character], &[Widget], &[String]),
    combat_kept: Option<bool>,
) -> Option<Act> {
    let holder = layout.holder(menu.holder)?;
    let mut act = line_items(ui, menu, own);
    let widget = menu
        .placed
        .and_then(|placed| widget_in(layout, menu.holder, placed));
    if let (Some(placed), Some(widget)) = (menu.placed, widget) {
        act = act.or(widget_items(ui, menu, layout, (placed, widget), received));
        if *widget == Widget::Stream(hydra_session::stream_rules::COMBAT.to_owned())
            && let Some(kept) = combat_kept
        {
            let mut keep = kept;
            if ui
                .checkbox(&mut keep, "Keep fights in the story")
                .on_hover_text(
                    "Each fight's lines and prompt shown in the story as well as here;                      off, they leave the story while this window is open",
                )
                .changed()
            {
                act = Some(Act::KeepCombat(keep));
            }
        }
    }
    ui.separator();
    if ui
        .button("Send to back")
        .on_hover_text("This window behind every other")
        .clicked()
    {
        act = Some(Act::SendToBack);
    }
    if let Holds::Custom(custom) = &holder.holds {
        ui.weak(&custom.title);
        match &mut menu.renaming {
            Some(title) if menu.saving.is_none() => {
                // Enter is the menu's, taken before the field sees it: a
                // field that keeps the keyboard never loses it to Enter.
                let enter = ui
                    .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                ui.text_edit_singleline(title).request_focus();
                if enter {
                    act = Some(Act::Rename(title.clone()));
                }
            }
            _ => {
                if ui.button("Rename...").clicked() {
                    menu.renaming = Some(custom.title.clone());
                    menu.saving = None;
                }
            }
        }
        if ui
            .button("Window settings...")
            .on_hover_text(
                "This window's own settings: its name, its title, how solid it is, its layer",
            )
            .clicked()
        {
            act = Some(Act::WindowSettings);
        }
        match &mut menu.saving {
            Some(name) => {
                ui.label("Save as preset:");
                let enter = ui
                    .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                ui.text_edit_singleline(name).request_focus();
                if enter && !name.trim().is_empty() {
                    act = Some(Act::Save(name.clone()));
                }
            }
            None => {
                if ui.button("Save as preset...").clicked() {
                    menu.saving = Some(custom.title.clone());
                    menu.renaming = None;
                }
            }
        }
        if ui.button("Remove window").clicked() {
            act = Some(Act::RemoveWindow);
        }
    }
    if let (Some(placed), Some(widget)) = (menu.placed, widget)
        && !widget.is_story()
    {
        ui.separator();
        egui::CollapsingHeader::new("Advanced")
            .default_open(false)
            .show(ui, |ui| {
                let now = layout.follows.get(&placed).cloned();
                let mut whose = now.clone();
                ui.label("Show for");
                ui.radio_value(&mut whose, None, "This character");
                for other in others {
                    let key = other.key(others);
                    ui.radio_value(&mut whose, Some(key.clone()), key);
                }
                if whose != now {
                    act = Some(Act::Follow(placed, whose));
                }
            });
    }
    act
}

/// What `act`, chosen on the menu of `holder`'s window opened on `line`
/// when it was opened on one, asks of the window: a settings page, a stream
/// rule made from the line, or the lookout's word on it; `None` for an act
/// of the layout's.
fn asked_of(act: &Act, line: Option<&crate::widget::lines::Pointed>, holder: u32) -> Option<Asked> {
    match (act, line) {
        (Act::Settings(placed), _) => Some(Asked::Settings(Some(super::options::page_id(*placed)))),
        (Act::WindowSettings, _) => Some(Asked::Settings(Some(super::options::window_page_id(
            holder,
        )))),
        (Act::SendLike(to), Some(line)) => Some(Asked::StreamRule(Box::new(line.brought(to)))),
        (Act::KeepCombat(keep), _) => Some(Asked::KeepCombat(*keep)),
        (Act::FightPart(fight), Some(line)) => Some(Asked::FightPart(*fight, line.runs.clone())),
        (Act::Lookout(word), Some(line)) => {
            let text: String = line.runs.iter().map(|run| run.text.as_str()).collect();
            Some(Asked::Command(format!("lookout {word} {}", text.trim())))
        }
        _ => None,
    }
}

/// The items for the line of the game's the menu was opened on, if it was:
/// *Send lines like this to*, then the streams, `own` among them.
fn line_items(ui: &mut egui::Ui, menu: &mut Menu, own: &[String]) -> Option<Act> {
    let line = menu.line.as_ref()?;
    let mut act = None;
    if line.shown == hydra_ui::lookout_line::STREAM {
        if ui
            .button("Forget this line")
            .on_hover_text("Learned now: the lookout does not show it again")
            .clicked()
        {
            act = Some(Act::Lookout("forget"));
        }
        if ui
            .button("Always show this line")
            .on_hover_text("Shown in the lookout stream however often it comes")
            .clicked()
        {
            act = Some(Act::Lookout("always"));
        }
        ui.separator();
    }
    // A line of the story's or the combat stream's: the player's word on
    // whether the lines like it are a fight's.
    let main = hydra_session::player_log::MAIN;
    if line.shown == main || line.shown == hydra_session::stream_rules::COMBAT {
        if ui
            .button("Part of this fight")
            .on_hover_text(
                "Lines like this go with the fights they come in, or come alone in, from now on",
            )
            .clicked()
        {
            act = Some(Act::FightPart(true));
        }
        if ui
            .button("Not part of this fight")
            .on_hover_text("Lines like this stay where they are, whatever comes with them")
            .clicked()
        {
            act = Some(Act::FightPart(false));
        }
        ui.separator();
    }
    if menu.sending {
        ui.label("Send lines like this to:");
        act = crate::stream_editor::send_to(ui, Some(&line.shown), own).map(Act::SendLike);
    } else if ui
        .button("Send lines like this to...")
        .on_hover_text(
            "A stream rule made from this line, its names and numbers loosened, to look over \
             and save on the Streams page",
        )
        .clicked()
    {
        menu.sending = true;
    }
    ui.separator();
    act
}

/// The window whose area is `window` behind every other window of the play
/// area: every other is raised in its present order, which leaves this one
/// lowest. The windows' layers are the middle order; what floats above
/// them is left alone.
fn sink(context: &egui::Context, window: Id) {
    let others: Vec<egui::LayerId> = context.memory(|memory| {
        memory
            .layer_ids()
            .filter(|layer| layer.order == Order::Middle && layer.id != window)
            .collect()
    });
    for layer in others {
        context.move_to_top(layer);
    }
}

/// A widget's own items: its settings, a tab beside it, and removing it.
fn widget_items(
    ui: &mut egui::Ui,
    menu: &mut Menu,
    layout: &Layout,
    (placed, widget): (u32, &Widget),
    received: &[Widget],
) -> Option<Act> {
    let mut act = None;
    ui.weak(widget.name());
    if super::options::has_page(widget)
        && ui
            .button("Settings...")
            .on_hover_text("This widget's own settings: how it draws")
            .clicked()
    {
        act = Some(Act::Settings(placed));
    }
    if let Some(picture) = layout
        .dolls
        .get(&placed)
        .and_then(|look| look.picture.clone())
        && ui
            .button("Calibrate doll...")
            .on_hover_text("Where each part is on the doll's picture")
            .clicked()
    {
        act = Some(Act::Calibrate(placed, picture));
    }
    let beside = tab_kinds(layout, menu.holder, (placed, widget), received);
    if !beside.is_empty() {
        if menu.tabbing {
            ui.label("Add a tab:");
            for kind in beside {
                if ui.button(kind.name()).clicked() {
                    act = Some(Act::AddTab(placed, kind));
                }
            }
        } else if ui
            .button("Add a tab...")
            .on_hover_text("Another widget beside this one, a tab each")
            .clicked()
        {
            menu.tabbing = true;
        }
    }
    // In a stack of two or more, its tab moves along the strip.
    let stacked = match layout.holder(menu.holder).map(|found| &found.holds) {
        Some(Holds::Custom(custom)) => custom
            .cells
            .iter()
            .find(|cell| cell.tabs.iter().any(|tab| tab.id == placed))
            .map(|cell| {
                (
                    cell.tabs.len(),
                    cell.tabs.iter().position(|tab| tab.id == placed),
                )
            }),
        _ => None,
    };
    if let Some((tabs, Some(at))) = stacked
        && tabs > 1
    {
        use crate::layout::Shift;
        for (label, shift, can) in [
            ("Move tab left", Shift::Left, at > 0),
            ("Move tab right", Shift::Right, at + 1 < tabs),
            ("Move tab to front", Shift::Front, at > 0),
        ] {
            if ui.add_enabled(can, egui::Button::new(label)).clicked() {
                act = Some(Act::MoveTab(placed, shift));
            }
        }
    }
    if ui.button("Remove").clicked() {
        act = Some(Act::Remove(placed));
    }
    act
}

/// Every kind: the catalog's, the streams named among them, and any other
/// stream or game dialog this character has `received`: a stream that
/// comes with a position the game gives appears for the characters that
/// hold it, and a dialog once the game has sent it.
fn kinds(received: &[Widget]) -> Vec<Widget> {
    let mut every = Widget::all();
    for kind in received {
        if !every.contains(kind) && !kind.is_hidden() {
            every.push(kind.clone());
        }
    }
    every
}

/// The kinds a tab beside widget `placed` could be: of its own kin
/// (`Widget::kin`), the
/// story only for the window's own character, and none already beside it.
pub(super) fn tab_kinds(
    layout: &Layout,
    holder: u32,
    (placed, widget): (u32, &Widget),
    received: &[Widget],
) -> Vec<Widget> {
    let beside: Vec<&Widget> = match layout.holder(holder).map(|found| &found.holds) {
        Some(Holds::Custom(custom)) => custom
            .cells
            .iter()
            .find(|cell| cell.tabs.iter().any(|tab| tab.id == placed))
            .map(|cell| cell.tabs.iter().map(|tab| &tab.widget).collect())
            .unwrap_or_default(),
        Some(Holds::One(one)) => vec![&one.widget],
        None => Vec::new(),
    };
    let following = layout.follows.contains_key(&placed);
    kinds(received)
        .into_iter()
        .filter(|kind| widget.stacks() && kind.stacks() && !beside.contains(&kind))
        .filter(|kind| !(following && kind.is_story()))
        .collect()
}

/// The kind of widget `placed` in window `holder`.
fn widget_in(layout: &Layout, holder: u32, placed: u32) -> Option<&Widget> {
    layout
        .holder(holder)?
        .holds
        .placed()
        .find(|one| one.id == placed)
        .map(|one| &one.widget)
}
