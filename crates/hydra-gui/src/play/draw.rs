//! What a play window draws: its top bar, and what each of its windows
//! holds -- one widget, framed by its window, or a custom window's widgets,
//! bare in their cells.

use std::collections::{BTreeMap, HashMap};

use egui::{Id, UiBuilder};
use hydra_ui::theme::TabStyle;

use super::PlayView;
use crate::layout::{CellRect, CustomGeometry, Holds, Placed, tabs_and_body};
use crate::theme::{self, T};
use crate::widget::{Character, Drawn, Seen};

use super::titlebar::{Item, Side, TitleBar};

/// What a play window's widgets are drawn with, this frame.
pub(super) struct Drawing<'a> {
    /// The window's own character.
    pub(super) seen: Seen<'a>,
    /// The other characters running, which a widget may follow.
    pub(super) others: &'a [Character],
    /// Which widget follows which of them, by id (`Layout::follows`).
    pub(super) follows: &'a BTreeMap<u32, String>,
    /// How each bar widget draws its bar, by id (`Layout::looks`).
    pub(super) looks: &'a BTreeMap<u32, crate::bar::Look>,
    /// Which parts each Room widget shows, by id (`Layout::rooms`).
    pub(super) rooms: &'a BTreeMap<u32, crate::widget::RoomParts>,
    /// How each story or stream widget draws its lines, by id
    /// (`Layout::lines`).
    pub(super) lines: &'a BTreeMap<u32, crate::widget::Lines>,
    /// The spell circles' colours, when chosen (`Layout::circles`).
    pub(super) circles: Option<&'a hydra_ui::effects::Circles>,
    /// The indicator style the layout wears, its folder
    /// (`Layout::indicator_style`).
    pub(super) indicator_style: Option<&'a String>,
    /// What every indicator follows (`Layout::every_indicator`).
    pub(super) every_indicator: &'a crate::widget::EveryIndicator,
    /// What every effects window follows (`Layout::every_effects`).
    pub(super) every_effects: &'a crate::widget::effects::EveryEffects,
    /// Each Injuries widget's picture, by id (`Layout::dolls`).
    pub(super) dolls: &'a BTreeMap<u32, crate::widget::doll::DollLook>,
    /// Each Uberbar widget's rows, by id (`Layout::uberbars`).
    pub(super) uberbars: &'a BTreeMap<u32, hydra_board::uberbar::UberbarLook>,
    /// Each widget's rows' looks, by id (`Layout::row_looks`).
    pub(super) row_looks: &'a BTreeMap<u32, hydra_board::rows::RowLooks>,
    /// Each Enhancive timers widget's look, by id
    /// (`Layout::enhancive_timers`).
    pub(super) enhancive_timers:
        &'a BTreeMap<u32, hydra_board::enhancive_timers::EnhanciveTimersLook>,
    /// The day's numbers for the window's character, as last read from the
    /// ledger; none until read.
    pub(super) uberbar_facts: Option<hydra_board::uberbar::Facts>,
    /// Each Aim widget's look, by id (`Layout::aims`).
    pub(super) aims: &'a BTreeMap<u32, crate::widget::aim::AimLook>,
    /// The window's character's aim, as remembered from the last run.
    pub(super) remembered_aim: Option<&'a str>,
    /// Each tab's own, by id (`Layout::tabs`).
    pub(super) tabs: &'a BTreeMap<u32, crate::widget::tab::TabLook>,
    /// Each hand, spell hand or reserve widget's label, by id
    /// (`Layout::labels`).
    pub(super) labels: &'a BTreeMap<u32, crate::widget::labels::LabelLook>,
    /// Each Targets or Players widget's own, by id (`Layout::rosters`).
    pub(super) rosters: &'a BTreeMap<u32, crate::widget::roster::RosterLook>,
    /// How each room list lays out its names, by id (`Layout::lists`).
    pub(super) lists: &'a BTreeMap<u32, crate::widget::Listing>,
    /// Each Quick widget's links and page picked, by id (`Layout::quicks`).
    pub(super) quicks: &'a BTreeMap<u32, hydra_ui::quick::QuickLook>,
    /// Each Hotbar widget's bar, by id (`Layout::hotbars`).
    pub(super) hotbar_looks: &'a BTreeMap<u32, crate::widget::hotbar::HotbarLook>,
    /// The window's character's hotbars.
    pub(super) hotbars: &'a crate::hotbars::Hotbars,
    /// Each Timers panel's lists, by id (`Layout::timers`).
    pub(super) timers: &'a BTreeMap<u32, crate::widget::effects::TimersLook>,
    /// Each effect list's own rows, by id (`Layout::effects`).
    pub(super) effects: &'a BTreeMap<u32, crate::widget::effects::OwnRows>,
    pub(super) chips: &'a BTreeMap<u32, hydra_board::chips::Chip>,
    /// Each minimap's zooms and maps next door, by id (`Layout::minimaps`).
    pub(super) minimaps: &'a BTreeMap<u32, crate::widget::minimap::MinimapLook>,
    /// Each widget's own font or size, by id (`Layout::faces`).
    pub(super) faces: &'a BTreeMap<u32, hydra_ui::theme::Face>,
    /// Each widget's own colours, by id (`Layout::colours`).
    pub(super) colours: &'a BTreeMap<u32, hydra_board::colours::Colours>,
    /// Each indicator widget's look, by id (`Layout::indicators`).
    pub(super) indicators: &'a BTreeMap<u32, crate::widget::IndicatorLook>,
    /// Each custom indicator's name, rule and look, by id
    /// (`Layout::customs`).
    pub(super) customs: &'a BTreeMap<u32, crate::widget::custom_indicator::CustomIndicator>,
    /// Each Compass widget's picture, by id (`Layout::compasses`).
    pub(super) compasses: &'a BTreeMap<u32, crate::compass_art::CompassLook>,
    /// The window's character's tracked effects.
    pub(super) tracked: &'a crate::tracked::TrackedEffects,
    /// The window's character's goal profiles.
    pub(super) profiles: &'a crate::trainer::GoalProfiles,
    /// The window's character's containers' choices.
    pub(super) containers: &'a crate::widget::containers::ContainersShown,
    /// Which session: every id in the window is its own.
    pub(super) session: u32,
    /// How far each widget that counts what it says was read, by id.
    pub(super) read: &'a mut HashMap<u32, u64>,
    /// A line a widget asked to send this frame, as if typed.
    pub(super) sent: Option<crate::widget::Clicked>,
    /// A setting a widget changed on its own page this frame: the placed
    /// id, the key, the value (`Clicked::Set`).
    pub(super) set: Option<(u32, String, String)>,
    /// The window in use, by placed id, which is marked.
    pub(super) in_use: Option<u32>,
    /// Arrange is on: a window resized leaves its widgets their size.
    pub(super) arranging: bool,
    /// The widget pressed in this frame, by placed id: the window in use
    /// from now.
    pub(super) pressed: Option<u32>,
    /// The tabs not showing that have lines unread, by placed id.
    pub(super) unread: Vec<u32>,
    /// The command line, lent to a Command line widget to draw; none when
    /// no such widget is placed, and the window's foot has it.
    pub(super) typing: Option<super::command_line::Typing<'a>>,
    /// Enter was pressed in the Command line widget's line this frame.
    pub(super) entered: bool,
    /// Where each widget showing was drawn, by placed id.
    pub(super) rects: Vec<(u32, egui::Rect)>,
    /// A tab was dragged to a new place in its strip, or another tab of a
    /// stack clicked to show: the layout changed.
    pub(super) reordered: bool,
}

impl Drawing<'_> {
    /// How effect list or Timers panel `widget`, placed as `placed`, draws
    /// its rows: its own choices over every effects window's.
    fn rows_of(
        &self,
        placed: u32,
        widget: &crate::widget::Widget,
    ) -> Option<crate::widget::effects::EffectRows> {
        let own = match widget {
            crate::widget::Widget::Effects(_) => self.effects.get(&placed).cloned(),
            crate::widget::Widget::Timers => self.timers.get(&placed).map(|look| look.rows.clone()),
            _ => return None,
        };
        Some(own.unwrap_or_default().over(&self.every_effects.rows))
    }

    /// What the player chose for the widget placed as `placed` on its own
    /// page.
    fn chosen(&self, placed: &Placed) -> crate::widget::Chosen {
        let (placed, widget) = (placed.id, &placed.widget);
        crate::widget::Chosen {
            look: self
                .looks
                .get(&placed)
                .cloned()
                .zip(widget.bar_token())
                .map(|(look, token)| look.themed(token)),
            room: self.rooms.get(&placed).copied(),
            lines: self.lines.get(&placed).copied(),
            doll: self.dolls.get(&placed).cloned(),
            // The Uberbar's doll wears the picture of the first Injuries
            // widget placed, when one is; its numbers are the window's own
            // character's day, so another's shows none.
            uberbar: (*widget == crate::widget::Widget::Uberbar).then(|| {
                crate::widget::uberbar::UberbarShown {
                    look: self.uberbars.get(&placed).cloned().unwrap_or_default(),
                    facts: (!self.follows.contains_key(&placed))
                        .then_some(self.uberbar_facts)
                        .flatten(),
                    doll: self.dolls.values().next().cloned(),
                }
            }),
            enhancive_timers: self.enhancive_timers.get(&placed).cloned(),
            rows: self.row_looks.get(&placed).cloned(),
            // The window's own character's aim is remembered; another's
            // is only what its own window has heard.
            aim: (*widget == crate::widget::Widget::Aim).then(|| crate::widget::aim::AimShown {
                look: self.aims.get(&placed).copied().unwrap_or_default(),
                remembered: (!self.follows.contains_key(&placed))
                    .then(|| self.remembered_aim.map(str::to_owned))
                    .flatten(),
            }),
            list: self.lists.get(&placed).copied(),
            label: self.labels.get(&placed).cloned(),
            roster: self.rosters.get(&placed).cloned(),
            quick: self.quicks.get(&placed).cloned(),
            hotbar: (*widget == crate::widget::Widget::Hotbar).then(|| {
                crate::widget::hotbar::Shown::of(self.hotbars, self.hotbar_looks.get(&placed))
            }),
            // The window's own character's: another's are its window's.
            tracked: (widget.is_effects() && !self.follows.contains_key(&placed))
                .then(|| self.tracked.clone()),
            circles: widget.is_effects().then(|| {
                self.circles
                    .cloned()
                    .unwrap_or_else(hydra_ui::effects::circle_palette)
            }),
            timers: self.timers.get(&placed).cloned(),
            effects: self.rows_of(placed, widget),
            chip: self.chips.get(&placed).cloned(),
            minimap: self.minimaps.get(&placed).copied(),
            indicator: match widget {
                // Every game indicator follows what every indicator does,
                // its look or none.
                crate::widget::Widget::Indicator(_) => {
                    Some(self.indicators.get(&placed).cloned().unwrap_or_default())
                }
                crate::widget::Widget::CustomIndicator => {
                    self.customs.get(&placed).map(|custom| custom.look.clone())
                }
                _ => None,
            }
            .map(|look| crate::widget::IndicatorShown {
                look,
                every: self.every_indicator.clone(),
                icons: crate::widget::hotbar::Icons {
                    dir: self.hotbars.icons_dir(),
                    sheets: self.hotbars.sheets.clone(),
                    size: None,
                },
                styled: match (widget, self.indicator_style) {
                    (crate::widget::Widget::Indicator(which), Some(style)) => Some(
                        std::path::Path::new(style)
                            .join(format!("{}.png", which.id()))
                            .to_string_lossy()
                            .into_owned(),
                    ),
                    _ => None,
                },
            }),
            custom: self.customs.get(&placed).cloned(),
            compass: self
                .compasses
                .get(&placed)
                .and_then(|look| look.picture.clone()),
            profiles: (*widget == crate::widget::Widget::Trainer
                && !self.follows.contains_key(&placed))
            .then(|| self.profiles.names()),
            containers: (*widget == crate::widget::Widget::Containers
                && !self.follows.contains_key(&placed))
            .then(|| self.containers.clone()),
        }
    }
}

/// What the top bar was asked this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Top {
    /// The layout was to be fitted afresh.
    Fit,
    /// Settings at the window's own page was asked for.
    LayoutSettings,
    /// A drawer was opened, shut, or changed.
    Drawers,
    /// A new custom window was asked for.
    NewCustom,
    /// The Add-a-widget list was asked for.
    AddWidget,
    /// The *Keys* page was asked for.
    Keys,
    /// The character's settings were asked for.
    Settings,
    /// The keybinds were to be read again.
    ReloadKeys,
    /// The character's log window was asked for.
    Log,
    /// The zoom was to step: up (`1`) or down (`-1`) by a tenth.
    Zoom(i8),
    /// The Menu was asked for this.
    Menu(crate::main_menu::Choice),
}

/// The top bar: who, how connected, the keys, and the layout's controls:
/// its menu, the drawers, Arrange and Lock. What the hands hold and the clocks are
/// widgets, in the layout with the rest.
/// The story's banners, a highlight's alerts, floating over every window
/// as the *Banners* page says -- where, how wide, how solid, their colours,
/// how long -- the newest last; nothing under them moves. A click takes
/// them away, and they are not shown again (`gone`). The window is drawn
/// again when the oldest is due to go.
pub(super) fn alerts(
    ui: &mut egui::Ui,
    session: u32,
    story: &hydra_ui::Story,
    gone: &mut Option<std::time::Instant>,
) {
    use hydra_board::banner::{Across, Down};
    let now = std::time::Instant::now();
    let look = crate::play::banner(ui.ctx());
    let lasting = std::time::Duration::from_secs(u64::from(look.seconds));
    let alerts: Vec<_> = story
        .alerts_within(now, lasting)
        .into_iter()
        .filter(|(at, _)| gone.is_none_or(|gone| *at > gone))
        .collect();
    let Some(oldest) = alerts.first().map(|(at, _)| *at) else {
        return;
    };
    let ctx = ui.ctx().clone();
    let ground = look
        .ground
        .map_or_else(|| theme::color(&ctx, T::Warning), theme::rgb);
    let words = look
        .text
        .map_or_else(|| theme::readable_on(ground), theme::rgb);
    let ground = ground.gamma_multiply(look.opacity);
    let screen = ctx.content_rect();
    let width = (screen.width() * look.width).max(120.0);
    let align = match (look.across, look.down) {
        (Across::Left, Down::Top) => egui::Align2::LEFT_TOP,
        (Across::Centre, Down::Top) => egui::Align2::CENTER_TOP,
        (Across::Right, Down::Top) => egui::Align2::RIGHT_TOP,
        (Across::Left, Down::Middle) => egui::Align2::LEFT_CENTER,
        (Across::Centre, Down::Middle) => egui::Align2::CENTER_CENTER,
        (Across::Right, Down::Middle) => egui::Align2::RIGHT_CENTER,
        (Across::Left, Down::Bottom) => egui::Align2::LEFT_BOTTOM,
        (Across::Centre, Down::Bottom) => egui::Align2::CENTER_BOTTOM,
        (Across::Right, Down::Bottom) => egui::Align2::RIGHT_BOTTOM,
    };
    // Clear of the top bar and the command line, and of the window's edge.
    let offset = match look.down {
        Down::Top => egui::vec2(0.0, 36.0),
        Down::Middle => egui::Vec2::ZERO,
        Down::Bottom => egui::vec2(0.0, -40.0),
    } + match look.across {
        Across::Left => egui::vec2(8.0, 0.0),
        Across::Centre => egui::Vec2::ZERO,
        Across::Right => egui::vec2(-8.0, 0.0),
    };
    let shown = egui::Area::new(egui::Id::new(("play-alerts", session)))
        .order(egui::Order::Foreground)
        .anchor(align, offset)
        .interactable(true)
        .show(&ctx, |ui| {
            ui.set_width(width);
            for (_, text) in &alerts {
                egui::Frame::new()
                    .fill(ground)
                    .inner_margin(6.0)
                    .corner_radius(theme::corner(&ctx))
                    .show(ui, |ui| {
                        ui.set_width(width - 12.0);
                        ui.colored_label(words, *text);
                    });
            }
        });
    let clicked = ui
        .interact(
            shown.response.rect,
            egui::Id::new(("play-alerts-click", session)),
            egui::Sense::click(),
        )
        .on_hover_text("Click to take it away")
        .clicked();
    if clicked || shown.response.clicked() {
        *gone = Some(now);
        ctx.request_repaint();
        return;
    }
    let left = lasting.saturating_sub(now.saturating_duration_since(oldest));
    ctx.request_repaint_after(left);
}

pub(super) fn top(
    ui: &mut egui::Ui,
    view: &PlayView<'_>,
    title: &TitleBar,
    drawers: &mut crate::layout::Drawers,
    (arranging, locked, guides): (&mut bool, &mut bool, &mut crate::layout::Guides),
    unsaved: Option<&str>,
) -> Option<Top> {
    let mut asked = None;
    // As Hydra's own title bar, the bar's own ground moves the window when
    // dragged and maximizes it when double-clicked: taken before the
    // buttons, which, added after, win the press where they are.
    if title.own {
        title_ground(ui);
    }
    // Three sides across the bar: the left reads from its edge, the right
    // from its edge back, the window's own buttons outermost; the centre on
    // the bar's middle, slid aside only as far as it must to clear them.
    let middle = ui.max_rect().center().x;
    ui.horizontal(|ui| {
        // On macOS the system's own buttons stay, drawn over the bar's left.
        if title.own && cfg!(target_os = "macos") {
            ui.add_space(MAC_BUTTONS);
        }
        for item in title.on(Side::Left) {
            let pressed = bar_item(ui, view, item, drawers, (arranging, locked, guides));
            asked = asked.or(pressed);
        }
        let left_end = ui.cursor().min.x;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if title.own && !cfg!(target_os = "macos") {
                window_buttons(ui);
            }
            for item in title.on(Side::Right).iter().rev() {
                let pressed = bar_item(ui, view, item, drawers, (arranging, locked, guides));
                asked = asked.or(pressed);
            }
            if let Some(why) = unsaved {
                ui.colored_label(theme::color(ui.ctx(), T::Wrong), why);
            }
            if let Some(on) = view.numlock {
                ui.weak(if on { "NumLock on" } else { "NumLock off" });
            }
            if view.set != 0 {
                ui.weak(format!("Set {}", view.set)).on_hover_text(
                    "The macro set in use over set 0; Alt+0 goes back to set 0 alone",
                );
            }
            let center = title.on(Side::Center);
            if !center.is_empty() {
                let right_start = ui.cursor().max.x;
                let row = ui.max_rect().y_range();
                let placed = centre_at(ui, middle, (left_end, right_start), row, |ui| {
                    for item in center {
                        let pressed =
                            bar_item(ui, view, item, drawers, (arranging, locked, guides));
                        asked = asked.or(pressed);
                    }
                });
                ui.advance_cursor_after_rect(placed);
            }
        });
    });
    asked
}

/// Draw the title bar's centre with `draw`, its middle at `middle`, slid
/// right or left just far enough to stay between `left_end` and
/// `right_start`, the sides' items; with no room for it there, right after
/// the left side. Its width is the last frame's, kept in egui's memory,
/// since a group's width is known only once drawn; a changed width asks for
/// another frame. Where it drew.
fn centre_at(
    ui: &mut egui::Ui,
    middle: f32,
    (left_end, right_start): (f32, f32),
    row: egui::Rangef,
    draw: impl FnOnce(&mut egui::Ui),
) -> egui::Rect {
    let key = ui.id().with("title-centre-width");
    let wide = ui.data(|data| data.get_temp::<f32>(key)).unwrap_or(0.0);
    let gap = ui.spacing().item_spacing.x;
    let (least, most) = (left_end, right_start - gap - wide);
    let from = if least <= most {
        (middle - wide / 2.0).clamp(least, most)
    } else {
        least
    };
    let room = egui::Rect::from_x_y_ranges(from..=right_start.max(from), row);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(room)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    draw(&mut child);
    let drawn = child.min_rect();
    if (drawn.width() - wide).abs() > 0.5 {
        ui.data_mut(|data| data.insert_temp(key, drawn.width()));
        ui.ctx().request_repaint();
    }
    drawn
}

/// As Hydra's own title bar, the bar's ground moves the window when
/// dragged and maximizes it when double-clicked.
fn title_ground(ui: &mut egui::Ui) {
    let bar = ui.available_rect_before_wrap();
    let ground = ui.interact(
        bar,
        ui.id().with("title-ground"),
        egui::Sense::click_and_drag(),
    );
    if ground.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if ground.double_clicked_by(egui::PointerButton::Primary) {
        let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
}

/// `item` as a word of the bar, when it is one: whether it was.
fn word(ui: &mut egui::Ui, view: &PlayView<'_>, item: &Item) -> bool {
    let state = view.snapshot.map(|snapshot| &snapshot.state);
    match item {
        Item::Character => {
            ui.strong(view.name);
        }
        Item::Profession => {
            let profession = state.and_then(|state| state.character.identity.profession.as_deref());
            ui.weak(profession.unwrap_or("?"));
        }
        Item::Connection => {
            let (word, token) = crate::hub::connection(view.lifecycle);
            ui.colored_label(theme::color(ui.ctx(), token), word);
        }
        Item::Room => {
            let room = state.and_then(|state| state.room.title.as_deref());
            ui.colored_label(
                theme::color(ui.ctx(), T::RoomName),
                room.unwrap_or("Room unknown"),
            );
        }
        Item::Number => {
            let number = state.and_then(|state| state.room.id.as_deref());
            ui.weak(number.unwrap_or("?"));
        }
        // A game value: its name, and its number as the model works it
        // out now, whole when it is whole.
        Item::Value(name) => {
            let value = state.and_then(|state| state.evaluate(name));
            let said = match value {
                Some(n) if n.fract() == 0.0 => format!("{name} {n:.0}"),
                Some(n) => format!("{name} {n:.1}"),
                None => format!("{name} ?"),
            };
            ui.weak(said);
        }
        _ => return false,
    }
    true
}

/// The − and + that step the zoom of every window, reading − then + whichever
/// way the side lays them out: what was pressed.
fn zoom_buttons(ui: &mut egui::Ui) -> Option<Top> {
    let plain = |ui: &mut egui::Ui, glyph: &str, said: &str, by: i8| {
        ui.add(egui::Button::new(glyph).frame(false))
            .on_hover_text(said)
            .clicked()
            .then_some(Top::Zoom(by))
    };
    let smaller = ("\u{2212}", "Draw everything smaller", -1);
    let larger = ("+", "Draw everything larger", 1);
    let (first, second) = if ui.layout().main_dir() == egui::Direction::RightToLeft {
        (larger, smaller)
    } else {
        (smaller, larger)
    };
    plain(ui, first.0, first.1, first.2).or_else(|| plain(ui, second.0, second.1, second.2))
}

/// What a *Layout* entry asks of the window.
fn layout_top(ask: crate::main_menu::LayoutAsk) -> Top {
    use crate::main_menu::LayoutAsk;
    match ask {
        LayoutAsk::AddWidget => Top::AddWidget,
        LayoutAsk::NewCustom => Top::NewCustom,
        LayoutAsk::Afresh => Top::Fit,
        LayoutAsk::Settings => Top::LayoutSettings,
    }
}

/// One item of the bar: a word, or a button, and what the button asked
/// when pressed.
fn bar_item(
    ui: &mut egui::Ui,
    view: &PlayView<'_>,
    item: &Item,
    drawers: &mut crate::layout::Drawers,
    (arranging, locked, guides): (&mut bool, &mut bool, &mut crate::layout::Guides),
) -> Option<Top> {
    if word(ui, view, item) {
        return None;
    }
    let mut asked = None;
    match item {
        Item::Settings => {
            if ui
                .button("Settings")
                .on_hover_text("This character's settings, its keys and its widgets' pages")
                .clicked()
            {
                asked = Some(Top::Settings);
            }
        }
        Item::Zoom => asked = zoom_buttons(ui),
        Item::Menu => {
            let place = crate::main_menu::Place::Play {
                arranging: &mut *arranging,
                locked: &mut *locked,
                guides: &mut *guides,
            };
            asked = crate::main_menu::show(ui, place).map(|choice| match choice {
                crate::main_menu::Choice::Layout(ask) => layout_top(ask),
                other => Top::Menu(other),
            });
        }
        Item::Log => {
            if ui
                .button("Log")
                .on_hover_text("What this character read, kept a file a day")
                .clicked()
            {
                asked = Some(Top::Log);
            }
        }
        Item::Keys => {
            ui.menu_button("Keys", |ui| {
                for said in view.keys {
                    ui.label(said);
                }
                if ui.button("Read the keybinds again").clicked() {
                    asked = Some(Top::ReloadKeys);
                    ui.close();
                }
                if ui.button("Change the keys...").clicked() {
                    asked = Some(Top::Keys);
                    ui.close();
                }
            });
        }
        Item::Layout => {
            asked = crate::main_menu::menu_button(ui, "Layout", |ui| {
                crate::main_menu::layout_entries(ui, (arranging, locked), guides)
            })
            .flatten()
            .map(layout_top);
        }
        Item::Drawers => {
            crate::main_menu::menu_button(ui, "Drawers", |ui| {
                if super::drawers::menu(ui, drawers) {
                    asked = Some(Top::Drawers);
                }
            });
        }
        // On the bar, lit while it is on, so the mode is seen
        // and left in one click: a new custom window turns it
        // on, and with the switch only in the Layout menu a
        // player could be left stuck in it.
        Item::Arrange => {
            ui.add_enabled_ui(!*locked, |ui| {
                ui.toggle_value(arranging, "Arrange")
                    .on_hover_text("Move, resize and drag widgets in and out of custom windows");
            });
        }
        Item::Lock => {
            ui.toggle_value(locked, "Lock")
                .on_hover_text("Keep every window where it is: none is dragged or resized");
        }
        Item::TopDrawer | Item::BottomDrawer | Item::LeftDrawer | Item::RightDrawer => {
            if let Some(zone) = item.drawer()
                && let Some(drawer) = drawers.get_mut(zone)
                && drawer_icon(ui, zone, drawer.open)
            {
                drawer.open = !drawer.open;
                asked = Some(Top::Drawers);
            }
        }
        Item::Character
        | Item::Profession
        | Item::Connection
        | Item::Room
        | Item::Number
        | Item::Value(_) => {}
    }
    asked
}

/// Drawer `zone`'s icon on the bar: a small box with the drawer's edge
/// filled, in the accent while it is `open`, faint while it is shut.
/// Whether it was clicked.
fn drawer_icon(ui: &mut egui::Ui, zone: crate::layout::Zone, open: bool) -> bool {
    use crate::layout::Zone;
    let size = egui::Vec2::splat(ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let name = zone.name();
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, open, name));
    let hover = if open {
        format!("Shut the {}", name.to_lowercase())
    } else {
        format!("Open the {}", name.to_lowercase())
    };
    let response = response.on_hover_text(hover);
    let visuals = ui.style().interact(&response);
    let edge = visuals.fg_stroke.color;
    let fill = if open {
        theme::color(ui.ctx(), T::Accent)
    } else {
        ui.visuals().weak_text_color()
    };
    let painter = ui.painter();
    let box_ = rect.shrink(3.0);
    painter.rect_stroke(
        box_,
        1.0,
        egui::Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    let thick = (box_.width() / 3.0).round();
    let strip = match zone {
        Zone::Top => egui::Rect::from_min_size(box_.min, egui::vec2(box_.width(), thick)),
        Zone::Bottom => {
            egui::Rect::from_min_max(egui::pos2(box_.min.x, box_.max.y - thick), box_.max)
        }
        Zone::Left => egui::Rect::from_min_size(box_.min, egui::vec2(thick, box_.height())),
        Zone::Right | Zone::Main => {
            egui::Rect::from_min_max(egui::pos2(box_.max.x - thick, box_.min.y), box_.max)
        }
    };
    painter.rect_filled(strip, 1.0, fill);
    response.clicked()
}

/// How much of the bar's left the system's close, minimize and full-screen
/// buttons take on macOS, points.
const MAC_BUTTONS: f32 = 70.0;

/// The window's own buttons at the bar's right end, right to left: close,
/// maximize or restore, minimize. Not on macOS, where the system's stay.
fn window_buttons(ui: &mut egui::Ui) {
    let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
    let plain = |ui: &mut egui::Ui, glyph: &str, said: &str| {
        ui.add(egui::Button::new(glyph).frame(false))
            .on_hover_text(said)
            .clicked()
    };
    if plain(
        ui,
        "\u{2715}",
        "Close this window; the character keeps playing",
    ) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }
    if maximized {
        if plain(ui, "\u{2750}", "Restore") {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        }
    } else if plain(ui, "\u{25a1}", "Maximize") {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(true));
    }
    if plain(ui, "\u{2014}", "Minimize") {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }
}

/// How close to the window's edge a press resizes it, points.
const EDGE: f32 = 6.0;

/// With no system frame, the window's edges resize it: the pointer near
/// one shows the resize cursor, and a press there begins the resize.
pub(super) fn resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon, ResizeDirection, ViewportCommand};
    let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
    if maximized {
        return;
    }
    let Some(at) = ctx.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    let screen = ctx.viewport_rect();
    let (left, right) = (at.x - screen.min.x < EDGE, screen.max.x - at.x < EDGE);
    let (top, bottom) = (at.y - screen.min.y < EDGE, screen.max.y - at.y < EDGE);
    let (direction, cursor) = match (left, right, top, bottom) {
        (true, _, true, _) => (ResizeDirection::NorthWest, CursorIcon::ResizeNwSe),
        (_, true, true, _) => (ResizeDirection::NorthEast, CursorIcon::ResizeNeSw),
        (true, _, _, true) => (ResizeDirection::SouthWest, CursorIcon::ResizeNeSw),
        (_, true, _, true) => (ResizeDirection::SouthEast, CursorIcon::ResizeNwSe),
        (true, _, _, _) => (ResizeDirection::West, CursorIcon::ResizeHorizontal),
        (_, true, _, _) => (ResizeDirection::East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (ResizeDirection::North, CursorIcon::ResizeVertical),
        (_, _, _, true) => (ResizeDirection::South, CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|input| input.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

/// A widget's egui id: its own in every play window, whatever holds it.
pub(super) fn widget_id(session: u32, placed: u32) -> Id {
    Id::new(("play-widget", session, placed))
}

/// What a window holds, filling it: its window is the size its layout says,
/// never its content's. One widget is given everything; a custom window's
/// widgets are drawn bare in their cells, once the cells are kept to the
/// inside it has now (`Custom::fit`). Nothing spills out of its cell: a
/// one-line widget stays one line, and the rest scroll. A tab stack shows a
/// tab for each of its widgets, a click on one showing it, each not showing
/// with what it has said since it last showed. Its inside, where it drew.
pub(super) fn holder(
    ui: &mut egui::Ui,
    holds: &mut Holds,
    drawing: &mut Drawing<'_>,
) -> egui::Rect {
    let inside = ui.available_rect_before_wrap();
    ui.set_min_size(inside.size());
    let area = inside;
    match holds {
        Holds::One(placed) => shown(ui, placed, drawing),
        Holds::Custom(custom) => {
            // Not to the pass egui lays a window out in at its narrowest as
            // a resize begins, then discards: kept to it, a narrow cell came
            // back from the scaling at its smallest, not its width.
            // Resized with Arrange on, a window leaves its widgets their
            // size, room made or taken for arranging them; with it off they
            // scale with the window.
            if ui.is_sizing_pass() {
            } else if drawing.arranging {
                custom.keep(area.size());
            } else {
                custom.fit(area.size());
            }
            if custom.cells.is_empty() {
                ui.new_child(UiBuilder::new().max_rect(area.shrink(4.0)))
                    .weak("Empty. With Arrange on, in the Layout menu, drop widgets here.");
            }
            let gap = theme::shape(ui.ctx()).pane_gap;
            let strip = theme::tab_height(ui.ctx(), crate::widget::LINE);
            for cell in &mut custom.cells {
                let whole = cell.rect().translate(area.min.to_vec2()).intersect(area);
                // Half the gap off each side: the gap between two.
                let at = whole.shrink(gap / 2.0);
                if !at.is_positive() {
                    continue;
                }
                let widths = crate::widget::tab::widths(&cell.tabs, drawing.tabs);
                let height = cell.tab_height.map_or(strip, f32::from);
                let (tabs, body) = tabs_and_body(at, &widths, height, cell.bar);
                let reorder = tab_strip(ui, cell, &tabs, drawing);
                if let Some((at, to)) = reorder
                    && cell.move_tab(at, to)
                {
                    drawing.reordered = true;
                }
                let Some(placed) = cell.shown() else {
                    continue;
                };
                let mut child =
                    ui.new_child(UiBuilder::new().max_rect(body).id_salt(("cell", placed.id)));
                shown(&mut child, placed, drawing);
            }
            ui.advance_cursor_after_rect(inside);
        }
    }
    inside
}

/// `cell`'s tab strip drawn, a tab for each of its widgets at `tabs`: a
/// click shows that tab, and a tab dragged along the strip and let go asks
/// to move, as (from, to). With Arrange on the strip is arranging's.
fn tab_strip(
    ui: &mut egui::Ui,
    cell: &mut crate::layout::Cell,
    tabs: &[egui::Rect],
    drawing: &mut Drawing<'_>,
) -> Option<(usize, usize)> {
    let bar = cell.bar;
    let style = cell.look.unwrap_or_else(|| theme::shape(ui.ctx()).tabs);
    let mut reorder = None;
    for (index, (tab, rect)) in cell.tabs.iter().zip(tabs.iter().copied()).enumerate() {
        let showing = index == cell.showing;
        let look = drawing.tabs.get(&tab.id);
        let quiet = look.is_some_and(|look| look.quiet);
        // A tab showing is read; a quiet one is never counted.
        let unread = unread(drawing.read, tab, &drawing.seen).filter(|_| !showing && !quiet);
        if unread.is_some() {
            drawing.unread.push(tab.id);
        }
        let name = crate::widget::tab::name(look, &tab.widget.name(), unread);
        let color = match (showing, unread.is_some()) {
            (true, _) => look.and_then(|look| look.showing),
            (false, true) => look.and_then(|look| look.unread),
            (false, false) => None,
        };
        let name = match color {
            Some([r, g, b]) => egui::RichText::new(name).color(egui::Color32::from_rgb(r, g, b)),
            None => egui::RichText::new(name),
        };
        // Text taller than its tab is drawn smaller, to fit.
        let font = egui::TextStyle::Button.resolve(ui.style());
        let row = ui.fonts_mut(|fonts| fonts.row_height(&font));
        let room = rect.height() - 2.0 * ui.spacing().button_padding.y;
        let name = if row > room && room > 0.0 {
            name.size(font.size * room / row)
        } else {
            name
        };
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(("tab", tab.id)));
        // A button is never shorter than egui's interact size: a tab is its
        // strip's height, however short.
        let least = &mut child.spacing_mut().interact_size.y;
        *least = least.min(rect.height());
        let button = match style {
            TabStyle::Plain | TabStyle::Separated => egui::Button::selectable(showing, name),
            TabStyle::Boxed | TabStyle::Filled => {
                tab_ground(ui, rect, style, showing);
                egui::Button::new(name).frame(false)
            }
        }
        .wrap_mode(egui::TextWrapMode::Truncate);
        let response = child.add_sized(rect.size(), button);
        if response.clicked() && cell.showing != index {
            cell.showing = index;
            // The tab shown is kept with the layout, as a key turning it is.
            drawing.reordered = true;
        }
        if drawing.arranging {
            continue;
        }
        let response = response.interact(egui::Sense::drag());
        if let Some(at) = response.interact_pointer_pos()
            && let Some(to) = crate::layout::tab_at(tabs, at, bar.vertical())
            && to != index
        {
            if response.dragged() {
                slot_mark(ui, tabs, index, to, bar.vertical());
            }
            if response.drag_stopped() {
                reorder = Some((index, to));
            }
        }
    }
    if style == TabStyle::Separated {
        tab_separators(ui, tabs, bar.vertical());
    }
    reorder
}

/// A tab at `rect` given its ground and edge under its words, as `style`
/// draws a tab `showing` or not: boxed, an edge round it and the shown one
/// on its ground; filled, every one on the tab ground and the shown one on
/// its own. Under the pointer a tab not shown takes the raised ground.
fn tab_ground(ui: &egui::Ui, rect: egui::Rect, style: TabStyle, showing: bool) {
    let ctx = ui.ctx();
    let rect = rect.shrink(1.0);
    let corner = f32::from(theme::shape(ctx).corners.controls);
    let pointed = !showing && ui.rect_contains_pointer(rect);
    let fill = match (style, showing, pointed) {
        (_, true, _) => theme::color(ctx, T::TabShown),
        (_, false, true) => theme::color(ctx, T::Raised),
        (TabStyle::Filled, false, false) => theme::color(ctx, T::Tab),
        _ => egui::Color32::TRANSPARENT,
    };
    let edge = match style {
        TabStyle::Boxed => egui::Stroke::new(1.0, theme::color(ctx, T::Line)),
        _ => egui::Stroke::NONE,
    };
    ui.painter()
        .rect(rect, corner, fill, edge, egui::StrokeKind::Inside);
}

/// A line between each two of the strip's tabs at `tabs`: across a strip
/// down a side (`vertical`), else upright.
fn tab_separators(ui: &egui::Ui, tabs: &[egui::Rect], vertical: bool) {
    let stroke = egui::Stroke::new(1.0, theme::color(ui.ctx(), T::Line));
    for pair in tabs.windows(2) {
        let tab = pair[0];
        if vertical {
            ui.painter()
                .hline(tab.x_range().shrink(4.0), tab.max.y, stroke);
        } else {
            ui.painter()
                .vline(tab.max.x, tab.y_range().shrink(3.0), stroke);
        }
    }
}

/// The place in the strip a tab dragged from `from` would take at `to`,
/// marked: a line at the edge of that tab it would go beside, across the
/// strip when it runs down a side (`vertical`).
pub(super) fn slot_mark(
    ui: &egui::Ui,
    tabs: &[egui::Rect],
    from: usize,
    to: usize,
    vertical: bool,
) {
    let Some(rect) = tabs.get(to) else {
        return;
    };
    let stroke = egui::Stroke::new(2.0, theme::color(ui.ctx(), T::Accent));
    if vertical {
        let y = if to > from { rect.max.y } else { rect.min.y };
        ui.painter().hline(rect.x_range(), y, stroke);
    } else {
        let x = if to > from { rect.max.x } else { rect.min.x };
        ui.painter().vline(x, rect.y_range(), stroke);
    }
}

/// `placed` drawn into `ui`, showing: so what it has said is read, up to
/// now. The one way a widget is drawn, standalone, alone in a cell or a tab.
/// One that follows another character draws from that character, named on
/// it, or says that character is not running; a story never follows.
fn shown(ui: &mut egui::Ui, placed: &Placed, drawing: &mut Drawing<'_>) {
    let rect = ui.max_rect();
    drawing.rects.push((placed.id, rect));
    if ui.input(|input| input.pointer.primary_pressed()) && ui.rect_contains_pointer(rect) {
        drawing.pressed = Some(placed.id);
    }
    if drawing.in_use == Some(placed.id) {
        // The window in use, which a scrolling key acts on.
        let stroke = egui::Stroke::new(1.0, theme::color(ui.ctx(), T::Accent).gamma_multiply(0.5));
        ui.painter().rect_stroke(
            rect,
            theme::corner(ui.ctx()),
            stroke,
            egui::StrokeKind::Inside,
        );
    }
    // Its own ground, under everything it draws; its border, over.
    let colours = drawing.colours.get(&placed.id);
    if let Some(background) = colours.and_then(|colours| colours.background) {
        ui.painter()
            .rect_filled(rect, theme::corner(ui.ctx()), theme::rgb(background));
    }
    // The theme's room round the widget, inside its pane.
    let inside = padded(rect, theme::shape(ui.ctx()).pane_padding);
    if inside == rect {
        drawn(ui, placed, drawing);
    } else {
        let mut inner = ui.new_child(UiBuilder::new().max_rect(inside));
        drawn(&mut inner, placed, drawing);
        ui.advance_cursor_after_rect(rect);
    }
    if let Some(border) = colours.and_then(|colours| colours.border) {
        ui.painter().rect_stroke(
            rect,
            theme::corner(ui.ctx()),
            egui::Stroke::new(1.0, theme::rgb(border)),
            egui::StrokeKind::Inside,
        );
    }
}

/// `rect` with `padding` taken off each side, but never so much that less
/// than a line is left either way: the theme's room round a widget gives
/// way in a pane too small for both, so a one-line widget keeps its line.
pub(super) fn padded(rect: egui::Rect, padding: f32) -> egui::Rect {
    let room = |size: f32| padding.min((size - crate::widget::LINE) / 2.0).max(0.0);
    rect.shrink2(egui::vec2(room(rect.width()), room(rect.height())))
}

/// `placed` drawn, as [`shown`] says: in its face, when its kind or it has
/// one of its own, an effects window's own over every effects window's;
/// and in its own words' colour, when it has one.
fn drawn(ui: &mut egui::Ui, placed: &Placed, drawing: &mut Drawing<'_>) {
    let key = placed.widget.type_key();
    let own = drawing.faces.get(&placed.id);
    let every = &drawing.every_effects.face;
    let followed = (placed.widget.is_effects_window() && !every.is_empty())
        .then(|| own.map_or_else(|| every.clone(), |own| every.under(own)));
    let face = theme::face(ui.ctx(), &key, followed.as_ref().or(own));
    let text = drawing
        .colours
        .get(&placed.id)
        .and_then(|colours| colours.text);
    if face.is_none() && text.is_none() {
        drawn_in(ui, placed, drawing);
        return;
    }
    ui.scope(|ui| {
        if let Some(face) = &face {
            let families = crate::fonts::loaded(ui.ctx());
            theme::faced(ui.style_mut(), face, &families);
        }
        if let Some(text) = text {
            ui.style_mut().visuals.override_text_color = Some(theme::rgb(text));
        }
        drawn_in(ui, placed, drawing);
    });
}

/// `placed` drawn in the face `ui` has.
fn drawn_in(ui: &mut egui::Ui, placed: &Placed, drawing: &mut Drawing<'_>) {
    let id = widget_id(drawing.session, placed.id);
    // The window's own command line, whoever else the widget would follow.
    if placed.widget == crate::widget::Widget::Input
        && let Some(typing) = &mut drawing.typing
    {
        drawing.entered |= super::command_line::command_line(ui, typing);
        return;
    }
    let follows = drawing
        .follows
        .get(&placed.id)
        .filter(|_| !placed.widget.is_story());
    let Some(who) = follows else {
        if let Some(count) = placed.widget.count(&drawing.seen) {
            drawing.read.insert(placed.id, count);
        }
        let chosen = drawing.chosen(placed);
        match placed.widget.draw_with(ui, &drawing.seen, id, &chosen) {
            Some(crate::widget::Clicked::Set { key, to }) => {
                drawing.set = Some((placed.id, key, to));
            }
            Some(line) => drawing.sent = Some(line),
            None => {}
        }
        return;
    };
    // A bare name two characters share -- one name on two games -- names
    // neither: which is meant is for the player to say.
    let mut named = drawing.others.iter().filter(|other| other.is(who));
    let (one, another) = (named.next(), named.next());
    if another.is_some() {
        ui.weak(format!(
            "More than one {who} is running: choose which in this window's Show for."
        ));
        return;
    }
    match one {
        Some(other) => {
            let seen = Seen {
                snapshot: other.snapshot.as_deref(),
                // Named by its game too when the follow does: one name
                // may be on two games.
                who: Some(if who.contains(':') { who } else { &other.name }),
                minimap: other.minimap.as_ref(),
                travel: None,
                notes: None,
                trainer: None,
                ..drawing.seen
            };
            // Another character's widget sends nothing on this one's.
            let chosen = drawing.chosen(placed);
            let _ = placed.widget.draw_with(ui, &seen, id, &chosen);
        }
        None => {
            ui.weak(format!("{who} is not running."));
        }
    }
}

/// A window's title: its widget's name, a custom indicator's its own in
/// `customs`, and whose when it follows another character; or the custom
/// window's own.
pub(super) fn title(
    holds: &Holds,
    follows: &BTreeMap<u32, String>,
    customs: &BTreeMap<u32, crate::widget::custom_indicator::CustomIndicator>,
) -> String {
    match holds {
        Holds::One(placed) => {
            // A custom indicator's window is called by its own name.
            let name = customs.get(&placed.id).map_or_else(
                || placed.widget.name(),
                |custom| std::borrow::Cow::Borrowed(custom.name()),
            );
            match follows.get(&placed.id) {
                Some(who) if !placed.widget.is_story() => format!("{name} ({who})"),
                _ => name.into_owned(),
            }
        }
        Holds::Custom(custom) => custom.title.clone(),
    }
}

/// What `placed` has said since it last showed, when it counts and that is
/// something. A widget first seen here is read up to now, so a tab counts
/// from when it was stacked.
pub(super) fn unread(
    read: &mut HashMap<u32, u64>,
    placed: &Placed,
    seen: &Seen<'_>,
) -> Option<u64> {
    let count = placed.widget.count(seen)?;
    let last = *read.entry(placed.id).or_insert(count);
    Some(count.saturating_sub(last)).filter(|unread| *unread > 0)
}
