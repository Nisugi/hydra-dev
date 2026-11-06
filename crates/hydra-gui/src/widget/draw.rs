//! How each widget draws itself.

use egui::{Id, RichText};
use hydra_model::Hand;
use hydra_model::{GameState, RoomItem, Vital};
use hydra_session::Snapshot;
use hydra_ui::StyledRun;

use super::{BarLook, Seen, Widget, character, labels, lists, room, status};
use crate::bar::{self, Amount, Bar};
use crate::theme::{self, T};

/// Draw `widget` for `seen` into `ui`. Following another character, a
/// one-line widget puts its name before what it says, and the rest a line
/// with its name above. A line to send, when the player asked for one.
#[allow(
    clippy::too_many_lines,
    reason = "the catalog's table: one arm per kind, each a call; split, it would hide which kind draws how"
)]
pub(super) fn draw(
    widget: &Widget,
    ui: &mut egui::Ui,
    seen: &Seen<'_>,
    id: Id,
    chosen: &super::Chosen,
) -> Option<super::Clicked> {
    let state = seen.snapshot.map(|snapshot| &snapshot.state);
    // A panel shows its stat's emblem: the widget says which.
    let look = chosen
        .look
        .clone()
        .or_else(|| widget.bar_look())
        .map(|mut look| {
            look.stat = widget.emblem(look.second_emblem);
            look
        });
    let lines = chosen.lines.unwrap_or_default();
    let look = look.as_ref();
    let named = |label: &str| {
        seen.who
            .map_or_else(|| label.to_owned(), |who| format!("{who} {label}"))
    };
    let scrolled = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
        scrolled(ui, id, |ui| {
            if let Some(who) = seen.who {
                ui.weak(who);
            }
            add(ui);
        });
    };
    match widget {
        // Never for another character's compass: a click would move this
        // window's character. A set's pictures once they are read, and words
        // till then.
        Widget::Compass => {
            let goes = seen.who.is_none();
            let pictured = chosen
                .compass
                .as_deref()
                .and_then(|set| crate::compass_art::compass(ui, state, set, goes));
            let went = pictured.map_or_else(|| room::compass(ui, state, goes), |drawn| drawn.went);
            return went.map(super::Clicked::Send);
        }
        Widget::Combat => {
            let mut clicked = None;
            let own = seen.who.is_none();
            scrolled(ui, &mut |ui| clicked = room::combat(ui, state, own));
            return clicked;
        }
        Widget::Injuries => {
            #[cfg(feature = "doll-infinite")]
            if chosen
                .doll
                .as_ref()
                .is_some_and(|look| look.style == super::doll::Style::Infinite)
                && let (true, set) = hydra_mem::part(hydra_mem::Part::Doll, || {
                    super::infinite::infinite(ui, state, id, chosen.doll.as_ref())
                })
            {
                return set;
            }
            let injuries = state.map(|state| &state.character.injuries);
            if chosen
                .doll
                .as_ref()
                .is_some_and(|look| look.style == super::doll::Style::Text)
            {
                scrolled(ui, &mut |ui| super::doll_text::text(ui, injuries));
            } else {
                super::doll::doll(ui, injuries, chosen.doll.as_ref());
            }
        }
        Widget::Uberbar => {
            let shown = chosen.uberbar.clone().unwrap_or_default();
            scrolled(ui, &mut |ui| super::uberbar::draw(ui, state, &shown));
        }
        Widget::EnhanciveTimers => {
            let look = chosen.enhancive_timers.clone().unwrap_or_default();
            scrolled(ui, &mut |ui| {
                super::enhancive_timers::draw(ui, state, &look);
            });
        }
        // Another character's minimap only shows.
        Widget::Minimap => {
            let look = chosen.minimap.unwrap_or_default();
            return super::minimap::minimap(ui, seen.minimap, id, seen.who.is_none(), look);
        }
        // Kept so a layout holding one loads; the hunt pane waits on Lich.
        Widget::Hunt => {
            ui.weak("Not in Hydra yet.");
        }
        // Another character's room only shows: its ids are not this
        // window's character's to send.
        Widget::Room => {
            let mut clicked = None;
            let own = seen.who.is_none();
            scrolled(ui, &mut |ui| {
                clicked = super::described::room(
                    ui,
                    seen.snapshot,
                    chosen.room.unwrap_or_default(),
                    (own, seen.tags),
                );
            });
            return clicked;
        }
        Widget::Spellbook => {
            let mut clicked = None;
            let own = seen.who.is_none();
            scrolled(ui, &mut |ui| clicked = lists::spellbook(ui, state, own));
            return clicked;
        }
        Widget::Quick => {
            let look = chosen.quick.clone().unwrap_or_default();
            return super::quick::quick(ui, state, &look, seen.who.is_none());
        }
        Widget::Hotbar => {
            let shown = chosen.hotbar.clone().unwrap_or_default();
            let own = seen.who.is_none();
            let marks = own.then_some((&seen.story.flags, &seen.story.statuses));
            return super::hotbar::hotbar(ui, &shown, (state, marks), own, id);
        }
        Widget::Reserve => {
            let mut clicked = None;
            let own = seen.who.is_none();
            let label = labels::label(widget, chosen.label.as_ref());
            scrolled(ui, &mut |ui| {
                clicked = lists::reserve(ui, state, own, &label);
            });
            return clicked;
        }
        // Only the window's own character's: another's has none here.
        Widget::Trainer => {
            let mut clicked = None;
            scrolled(ui, &mut |ui| {
                clicked =
                    super::trainer::trainer(ui, seen.trainer, chosen.profiles.as_deref(), false);
            });
            return clicked;
        }
        // Another character's only shows: its ids are not this window's to
        // send.
        Widget::Inventory => {
            let mut clicked = None;
            let own = seen.who.is_none();
            scrolled(ui, &mut |ui| {
                clicked = super::inventory::inventory(ui, state, own);
            });
            return clicked;
        }
        Widget::Containers => {
            let mut clicked = None;
            let own = seen.who.is_none();
            scrolled(ui, &mut |ui| {
                clicked = match &chosen.containers {
                    Some(shown) if own => super::containers::containers(ui, state, shown, id),
                    _ => lists::containers(ui, state, own),
                };
            });
            return clicked;
        }
        Widget::Bestiary => {
            let mut clicked = None;
            let own = seen.who.is_none();
            scrolled(ui, &mut |ui| {
                clicked = super::bestiary::bestiary(ui, id, state, own);
            });
            return clicked;
        }
        Widget::Pulse => status::pulse(ui, state, &named("Pulse"), look),
        Widget::Dialog(dialog_id) => {
            let mut sent = None;
            let own = seen.who.is_none();
            scrolled(ui, &mut |ui| {
                sent = super::dialog::dialog(ui, state, dialog_id, own);
            });
            return sent;
        }
        Widget::WorldEvents => scrolled(ui, &mut |ui| status::world_events(ui, state)),
        // Another character's links only show: its ids are not this
        // window's to send.
        Widget::EbonGateMerchants => {
            let mut clicked = None;
            let own = seen.who.is_none();
            scrolled(ui, &mut |ui| {
                clicked = super::merchants::merchants(ui, id, state, own);
            });
            return clicked;
        }
        Widget::Story => {
            return super::lines::story(ui, seen.story, (seen.open, seen.hydra), (id, lines));
        }
        Widget::Stream(stream_id) => {
            return super::lines::stream(ui, seen, stream_id, (id, lines));
        }
        Widget::Hydra => hydra(ui, &seen.story.said, id),
        // A play window draws its command line here itself (`play/draw.rs`);
        // drawn anywhere else, it only holds the room.
        Widget::Input => {
            ui.allocate_space(ui.available_size());
        }
        // The hub draws its cards' own parts from the seat, which a widget
        // does not see.
        Widget::Card(_) => {
            ui.weak("Drawn on the hub's cards");
        }
        Widget::Field(path) => super::field::draw(ui, state, path, id, None),
        Widget::GameState => super::state::game_state(ui, state, seen.who, id),
        Widget::Lag => lag(ui, seen.story, &named("Lag")),
        Widget::Travel => return super::travel::travel(ui, seen.travel, seen.who.is_none()),
        Widget::Notes => return super::notes::notes(ui, id, seen.notes, seen.who.is_none()),
        Widget::Health => vital(
            ui,
            &named("HP"),
            state.and_then(GameState::health),
            T::Health,
            look,
        ),
        Widget::Mana => vital(
            ui,
            &named("MP"),
            state.and_then(GameState::mana),
            T::Mana,
            look,
        ),
        Widget::Stamina => vital(
            ui,
            &named("SP"),
            state.and_then(GameState::stamina),
            T::Stamina,
            look,
        ),
        Widget::Spirit => vital(
            ui,
            &named("Sp"),
            state.and_then(GameState::spirit),
            T::Spirit,
            look,
        ),
        Widget::Vitals => vitals_stack(ui, state, look, chosen.rows.as_ref()),
        Widget::FieldExperience => vital(
            ui,
            &named("Field"),
            state.and_then(hydra_ui::sheet::field_experience),
            T::Mind,
            look,
        ),
        Widget::BloodPoints => vital(
            ui,
            &named("Blood Points"),
            state.and_then(hydra_ui::sheet::blood_points),
            T::Blood,
            look,
        ),
        Widget::RightHand => {
            let hand = state.map(|state| &state.right_hand);
            let label = named(&labels::label(widget, chosen.label.as_ref()));
            let clicked = held(ui, &label, hand, seen.who.is_none());
            return clicked.or_else(|| place(ui, id, "right", hand));
        }
        Widget::LeftHand => {
            let hand = state.map(|state| &state.left_hand);
            let label = named(&labels::label(widget, chosen.label.as_ref()));
            let clicked = held(ui, &label, hand, seen.who.is_none());
            return clicked.or_else(|| place(ui, id, "left", hand));
        }
        Widget::Roundtime => countdown(
            ui,
            &named("RT"),
            (
                state.and_then(GameState::roundtime_remaining),
                state.and_then(|state| state.roundtime_length),
            ),
            (T::Warning, look, widget),
        ),
        Widget::Stun => stun(ui, &named("ST"), state, (look, widget)),
        // Where the character aims, as the game last said, and until it
        // has said this run, as remembered from the last; the game's aim
        // timer has not been seen in practice, so it is not drawn from.
        Widget::Aim => {
            let shown = chosen.aim.clone().unwrap_or_default();
            let at = match state {
                Some(state) if state.aim_said => state.aiming.as_deref(),
                _ => shown.remembered.as_deref(),
            };
            let label = |at: &str| {
                if shown.look.label {
                    format!("Aim: {at}")
                } else {
                    at.to_owned()
                }
            };
            line(
                ui,
                match at {
                    Some(at) => {
                        RichText::new(named(&label(at))).color(theme::color(ui.ctx(), T::Accent))
                    }
                    None => RichText::new(named(&label("\u{2014}"))).weak(),
                },
            );
        }
        Widget::CastTime => countdown(
            ui,
            &named("CT"),
            (
                state.and_then(GameState::casttime_remaining),
                state.and_then(|state| state.cast_time_length),
            ),
            (T::Mana, look, widget),
        ),
        Widget::RoomTitle => line(
            ui,
            RichText::new(named(
                state
                    .and_then(|state| state.room.title.as_deref())
                    .unwrap_or("Room unknown"),
            ))
            .color(theme::color(ui.ctx(), T::RoomName))
            .strong(),
        ),
        // Another character's description only shows, as its room does.
        Widget::RoomDescription => {
            let mut clicked = None;
            let own = seen.who.is_none();
            scrolled(ui, &mut |ui| {
                clicked = super::described::description(ui, state, own);
            });
            return clicked;
        }
        // The hostile creatures and the players, each stacked with what the
        // game says of it (`roster.rs`).
        Widget::Creatures => {
            let (look, own) = (
                chosen.roster.clone().unwrap_or_default(),
                seen.who.is_none(),
            );
            let mut clicked = None;
            scrolled(ui, &mut |ui| {
                clicked = super::roster::draw_targets(ui, seen.snapshot, seen.tags, &look, own);
            });
            return clicked;
        }
        Widget::Players => {
            let (look, own) = (
                chosen.roster.clone().unwrap_or_default(),
                seen.who.is_none(),
            );
            let mut clicked = None;
            scrolled(ui, &mut |ui| {
                clicked = super::roster::draw_players(ui, state, &look, own);
            });
            return clicked;
        }
        Widget::Npcs | Widget::Objects => {
            let items = room_list(ui.ctx(), widget, seen.snapshot, seen.tags);
            let (listing, own) = (chosen.list.unwrap_or_default(), seen.who.is_none());
            let mut clicked = None;
            scrolled(ui, &mut |ui| {
                clicked = super::listed::list(ui, items.clone(), listing, own);
            });
            return clicked;
        }
        Widget::Stance => character::stance(ui, state, &named, look),
        Widget::Encumbrance => character::encumbrance(ui, state, &named, look),
        Widget::EncumbranceDetail => line(
            ui,
            named(
                state
                    .and_then(|state| state.character.encumbrance.detail.as_deref())
                    .unwrap_or("Encumbrance unknown"),
            ),
        ),
        Widget::Mind => character::mind(ui, state, &named, look),
        Widget::NextLevel => character::next_level(ui, state, &named, look),
        Widget::Level => line(ui, named(&hydra_ui::sheet::level(state))),
        Widget::TrainingPoints => line(ui, named(&hydra_ui::sheet::training(state))),
        Widget::ConvertedTrainingPoints => {
            line(ui, named(&hydra_ui::sheet::converted_training(state)));
        }
        Widget::ExperienceTotals => {
            let looks = chosen.rows.clone().unwrap_or_default();
            scrolled(ui, &mut |ui| character::experience(ui, state, &looks));
        }
        Widget::Prepared => {
            let label = named(&labels::label(widget, chosen.label.as_ref()));
            return spell_hand(ui, &label, state, seen.who.is_none());
        }
        Widget::Society => line(ui, named(&hydra_ui::sheet::society(state))),
        Widget::Resources => {
            let looks = chosen.rows.clone().unwrap_or_default();
            scrolled(ui, &mut |ui| character::resources(ui, state, &looks));
        }
        Widget::Objectives => scrolled(ui, &mut |ui| character::objectives(ui, state)),
        Widget::Indicator(indicator) => {
            status::indicator(
                ui,
                *indicator,
                state,
                &named(indicator.name()),
                chosen.indicator.as_ref(),
            );
        }
        // Another character's is lit by its state alone: its flags and
        // custom statuses are its own window's.
        Widget::CustomIndicator => {
            let custom = chosen.custom.as_ref();
            let name = custom.map_or(super::custom_indicator::UNNAMED, |custom| custom.name());
            let marks = seen
                .who
                .is_none()
                .then_some((&seen.story.flags, &seen.story.statuses));
            super::custom_indicator::draw(
                ui,
                custom,
                (state, marks),
                (&named(name), chosen.indicator.as_ref()),
                id,
            );
        }
        Widget::Statuses => {
            let now = state.and_then(hydra_model::GameState::game_time_now);
            scrolled(ui, &mut |ui| {
                status::statuses(ui, &seen.story.statuses, now);
            });
        }
        Widget::Effects(category) => {
            let mut clicked = None;
            let look = chosen.effects.clone().unwrap_or_default();
            scrolled(ui, &mut |ui| {
                clicked = super::effects::list(
                    ui,
                    *category,
                    state,
                    (chosen.tracked.as_ref(), chosen.circles.as_ref()),
                    &look,
                );
            });
            return clicked;
        }
        Widget::Missing => {
            let mut clicked = None;
            scrolled(ui, &mut |ui| {
                clicked = super::effects::missing(ui, state, chosen.tracked.as_ref());
            });
            return clicked;
        }
        Widget::Chip => {
            super::chip::draw(ui, id, chosen.chip.as_ref(), state, chosen.tracked.as_ref());
            return None;
        }
        Widget::Timers => {
            let mut clicked = None;
            let look = chosen.timers.clone().unwrap_or_default();
            let rows = chosen.effects.clone().unwrap_or_default();
            scrolled(ui, &mut |ui| {
                clicked = super::effects::timers(
                    ui,
                    state,
                    (chosen.tracked.as_ref(), chosen.circles.as_ref()),
                    (&look, &rows),
                );
            });
            return clicked;
        }
        Widget::Exits => {
            return super::described::exits(ui, state, seen.who, seen.who.is_none());
        }
    }
    None
}

/// One line of a one-line widget: never wrapped onto a second, which its
/// cell has no room for, but cut short with an ellipsis, the whole of it
/// shown when the pointer rests on it.
/// How many of the newest answers the Lag widget says the median of.
const LAG_OF: usize = 10;

/// The game's lag, as its last [`LAG_OF`] answers to what was typed had it,
/// in the colour its time reads in; under the pointer, the slow end, and
/// what it measures. A dash before anything is typed.
fn lag(ui: &mut egui::Ui, story: &hydra_ui::Story, label: &str) {
    use hydra_ui::perf::{LAG, took};
    let samples = &story.perf.reply;
    let Some((median, slow)) = samples.last_spread(LAG_OF) else {
        ui.add(egui::Label::new(RichText::new(format!("{label} —")).weak()).truncate())
            .on_hover_text("Lag: how long the game takes to answer what you type. Type something.");
        return;
    };
    let colour = crate::hub::graded(ui.ctx(), LAG.grade(median));
    let of = samples.len().min(LAG_OF);
    let said = RichText::new(format!("{label} {}", took(median))).color(colour);
    ui.add(egui::Label::new(said).truncate())
        .on_hover_text(format!(
            "Lag: the median of your last {of} commands, from sent to the game's answer -- \
         the network and the game, not Hydra. The slowest of them: {}.",
            took(slow)
        ));
}

pub(super) fn line(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) {
    ui.add(egui::Label::new(text).truncate());
}

/// A widget whose content may be taller than it is given: it scrolls rather
/// than growing what holds it, and asks for no height of its own, which is
/// the layout's to say.
/// Scrolled as a key asked, when it is the window in use.
fn scrolled(ui: &mut egui::Ui, id: Id, add: impl FnOnce(&mut egui::Ui)) {
    let scroll = super::split::asked(ui, id);
    egui::ScrollArea::vertical()
        .min_scrolled_height(0.0)
        .id_salt(id.with("scroll"))
        .auto_shrink(false)
        .show(ui, |ui| super::split::keyed(ui, scroll, add));
}

/// A vital as a bar fitted to what it is given, drawn as `look` says.
pub(super) fn vital(
    ui: &mut egui::Ui,
    label: &str,
    vital: Option<Vital>,
    token: T,
    look: Option<&bar::Look>,
) {
    let amount = vital.map(|vital| Amount {
        percent: vital.percent,
        current: vital.current,
        max: vital.max,
    });
    let color = theme::color(ui.ctx(), token);
    let drawn = as_looks(ui, Bar::new(label, amount).fill(color), look);
    ui.add(drawn.fitted(ui));
}

/// The vitals stacked (`bar::stack`): the spirit orb in the centre, the
/// health, mana and stamina rings round it, in the largest square the
/// widget has, centred. The rings draw with `look`'s fill strip, strip
/// background and track; the orb with the glass Hydra ships.
fn vitals_stack(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    look: Option<&bar::Look>,
    rows: Option<&hydra_board::rows::RowLooks>,
) {
    use bar::stack::{Art, Part, Stack};
    let rows = rows.cloned().unwrap_or_default();
    // Each ring's colour is its row's: by how full, or chosen, or the
    // theme's.
    let part = |vital: Option<Vital>, (key, token): (&str, T)| {
        let amount = vital.map(|vital| Amount {
            percent: vital.percent,
            current: vital.current,
            max: vital.max,
        });
        let ring = rows.of(key);
        Part {
            amount,
            color: super::rows::fill_at(&ring, amount)
                .or(ring.color)
                .map_or_else(|| theme::color(ui.ctx(), token), theme::rgb),
        }
    };
    let fill = look
        .and_then(|look| look.fill_image.as_deref())
        .and_then(|path| crate::pictures::strip(ui.ctx(), path))
        .map(|image| (image.id(), image.size_vec2()));
    let background = look
        .and_then(|look| look.background.as_deref())
        .and_then(|path| {
            let image = crate::pictures::strip(ui.ctx(), path)?;
            Some(bar::Background::Strip {
                image: image.id(),
                size: image.size_vec2(),
                span: crate::pictures::strip_spans(ui.ctx(), path),
            })
        });
    let stack = Stack {
        spirit: part(state.and_then(GameState::spirit), ("spirit", T::Spirit)),
        rings: [
            part(state.and_then(GameState::health), ("health", T::Health)),
            part(state.and_then(GameState::mana), ("mana", T::Mana)),
            part(state.and_then(GameState::stamina), ("stamina", T::Stamina)),
        ],
        art: Art {
            fill,
            background,
            track: look.map_or_else(bar::Track::default, |look| look.track),
            glass: bar::orb_glass(ui.ctx()),
        },
    };
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
    let words = stack.words();
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::ProgressIndicator,
            ui.is_enabled(),
            words.clone(),
        )
    });
    if ui.is_rect_visible(rect) {
        stack.paint(ui.painter(), rect);
    }
}

/// `bar` as `look` says, its images among it.
pub(super) fn as_looks<'a>(ui: &egui::Ui, bar: Bar<'a>, look: Option<&bar::Look>) -> Bar<'a> {
    let Some(look) = look else {
        return bar;
    };
    let mut drawn = bar.look(look);
    // An orb's overlay is its rim, whole, or a vessel, whose inside is the
    // orb's fill seen through its mask; a panel's an emblem style, its
    // stat's picture in it; a ring's or a bar's a kit folder.
    if let Some(path) = look.overlay.as_deref() {
        if look.fills == bar::Fills::Panel {
            let picture = look.stat.and_then(|stat| {
                let file = std::path::Path::new(path).join(format!("{stat}.png"));
                image(ui, &file.to_string_lossy())
            });
            if let Some(picture) = picture {
                drawn = drawn.emblem(picture.id());
            }
        } else if look.fills != bar::Fills::Orb {
            if let Some(kit) = crate::pictures::kit(ui.ctx(), path) {
                drawn = drawn.kit(kit);
            }
        } else if crate::pictures::is_vessel(path) {
            let fill = look.fill_image.as_deref();
            if let Some(vessel) = crate::pictures::vessel(ui.ctx(), path, fill) {
                drawn = drawn.vessel(vessel);
            }
        } else if let Some(overlay) = overlay(ui, path) {
            drawn = drawn.overlay(overlay);
        }
    }
    // An orb's background is its glass, whole; a ring's or a bar's a strip
    // from a pack, which says whether it spans.
    if let Some(path) = look.background.as_deref() {
        if look.fills == bar::Fills::Orb {
            if let Some(image) = image(ui, path) {
                drawn = drawn.background(image.id());
            }
        } else if let Some(image) = crate::pictures::strip(ui.ctx(), path) {
            let span = crate::pictures::strip_spans(ui.ctx(), path);
            drawn = drawn.track_strip(image.id(), image.size_vec2(), span);
        }
    }
    // A ring's or a bar's fill is a strip, wrapped round or laid along it:
    // read so it repeats. An orb's is laid over its square.
    let fill = look.fill_image.as_deref().and_then(|path| {
        if look.fills == bar::Fills::Orb {
            image(ui, path)
        } else {
            crate::pictures::strip(ui.ctx(), path)
        }
    });
    if let Some(image) = fill {
        drawn = drawn.fill_image(image.id(), image.size_vec2());
    }
    drawn
}

/// The image at `path`, as an overlay stretched over a bar.
pub(super) fn overlay(ui: &egui::Ui, path: &str) -> Option<bar::Overlay> {
    image(ui, path).map(|texture| bar::Overlay::stretched(texture.id(), texture.size_vec2()))
}

/// The image at `path` (`pictures.rs`), `None` when it cannot be read.
fn image(ui: &egui::Ui, path: &str) -> Option<egui::TextureHandle> {
    crate::pictures::picture(ui.ctx(), path)
}

/// What a hand holds, after which hand: `?` until the game has said.
/// An object carried and let go on a hand, put `onto` it (`carry.rs`);
/// the hand's own item, let go on it, nothing. Another character's widget
/// asks nothing of this window: the play window draws it and sends nothing
/// (`play/draw.rs`).
fn place(ui: &mut egui::Ui, id: Id, onto: &str, hand: Option<&Hand>) -> Option<super::Clicked> {
    let holding = hand.and_then(Hand::id);
    crate::carry::target(ui, id, onto, holding).map(super::Clicked::Quietly)
}

/// What a hand holds, after which hand. On the window's `own` character's it is
/// a link, as the game sends it -- left, right and spell alike: a click asks
/// for the item's menu, as a click on it in the story does, and with the drag
/// key held the item is carried from it (`carry.rs`). The link clicked, if it
/// was.
fn held(ui: &mut egui::Ui, which: &str, hand: Option<&Hand>, own: bool) -> Option<super::Clicked> {
    let holds = match hand {
        None | Some(Hand::Unknown) => "?",
        Some(Hand::Empty) => "empty",
        Some(Hand::Holding { name, .. }) => name,
    };
    let label = egui::Label::new(labels::before(which, None, holds))
        .truncate()
        .selectable(false);
    match hand {
        Some(Hand::Holding {
            id: Some(id),
            noun,
            name,
        }) if own => {
            let carrying = crate::carry::held(ui);
            let sense = if carrying {
                crate::carry::sense(ui)
            } else {
                egui::Sense::click()
            };
            let response = ui.add(label.sense(sense));
            crate::carry::source(
                &response,
                crate::carry::Carried {
                    exist: id.clone(),
                    name: name.clone(),
                },
            );
            linked(&response, id, noun.as_deref().unwrap_or_default())
        }
        _ => {
            ui.add(label);
            None
        }
    }
}

/// The spell prepared, after `which`: on the window's `own` character's a
/// link to it, `#spell`, as the game sends it, whose menu a click asks for.
/// Never carried: a spell is not put anywhere. The link clicked, if it was.
fn spell_hand(
    ui: &mut egui::Ui,
    which: &str,
    state: Option<&GameState>,
    own: bool,
) -> Option<super::Clicked> {
    let spell = match state.map(|state| state.prepared.as_deref()) {
        None => "?",
        Some(None) => "none",
        Some(Some(spell)) if spell.eq_ignore_ascii_case("none") => "none",
        Some(Some(spell)) => spell,
    };
    let label = egui::Label::new(labels::before(which, None, spell))
        .truncate()
        .selectable(false);
    match state.and_then(|state| state.prepared_id.as_deref()) {
        Some(id) if own => {
            let response = ui.add(label.sense(egui::Sense::click()));
            linked(&response, id, "")
        }
        _ => {
            ui.add(label);
            None
        }
    }
}

/// A hand's words as a link to the object `id` (`noun`): the hand shown on
/// hover, a click its link, where the pointer was.
fn linked(response: &egui::Response, id: &str, noun: &str) -> Option<super::Clicked> {
    let response = response
        .clone()
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.clicked().then(|| {
        let at = response
            .interact_pointer_pos()
            .unwrap_or(response.rect.center());
        super::Clicked::Link(
            hydra_ui::RunLink::Object {
                exist: id.to_owned(),
                noun: noun.to_owned(),
                coord: None,
            },
            at,
        )
    })
}

/// A clock counting down, in whole seconds, or that none runs.
fn clock(ui: &mut egui::Ui, label: &str, seconds: Option<u32>, token: T) {
    match seconds.filter(|seconds| *seconds > 0) {
        Some(seconds) => line(
            ui,
            RichText::new(format!("{label} {seconds}s")).color(theme::color(ui.ctx(), token)),
        ),
        None => line(ui, RichText::new(format!("{label} —")).weak()),
    }
}

/// Whether `widget`, a clock, is drawn as its words alone, as `look` says
/// or as its kind does without one.
fn as_clock(look: Option<&bar::Look>, widget: &Widget) -> bool {
    look.map_or_else(
        || widget.bar_look().is_some_and(|own| own.clock),
        |look| look.clock,
    )
}

/// A clock counting `seconds` down from the `length` it was set for: its
/// words alone, or a bar draining as `look` says, its label and its
/// seconds of the length over it (`RT 3/5`), in `token`'s colour unless
/// the look says.
fn countdown(
    ui: &mut egui::Ui,
    label: &str,
    (seconds, length): (Option<u32>, Option<u32>),
    (token, look, widget): (T, Option<&bar::Look>, &Widget),
) {
    if as_clock(look, widget) {
        return clock(ui, label, seconds, token);
    }
    let amount = seconds.map(|seconds| {
        let length = length.unwrap_or(seconds).max(1);
        Amount {
            percent: (seconds.min(length) * 100 / length),
            current: i32::try_from(seconds).ok(),
            max: i32::try_from(length).ok(),
        }
    });
    let color = theme::color(ui.ctx(), token);
    let drawn = as_looks(ui, Bar::new(label, amount).fill(color), look);
    ui.add(drawn.fitted(ui));
}

/// The stun left, as a clock: its seconds while the rounds the game gave
/// run, and `stunned` while the indicator stays lit past them or the game
/// gave none (`hydra_model`'s `state/stun.rs`); or a bar, as its look
/// says, full while the indicator stays lit past the rounds.
fn stun(
    ui: &mut egui::Ui,
    label: &str,
    state: Option<&GameState>,
    (look, widget): (Option<&bar::Look>, &Widget),
) {
    let left = state.and_then(GameState::stun_remaining).unwrap_or(0);
    let lit = state.is_some_and(|state| state.status.get("stunned"));
    if !as_clock(look, widget) {
        let seconds = match (left, lit) {
            (0, false) => None,
            (0, true) => Some(0),
            (left, _) => Some(left),
        };
        let length = state.and_then(|state| state.stun_length);
        return countdown(ui, label, (seconds, length), (T::Wrong, look, widget));
    }
    let wrong = theme::color(ui.ctx(), T::Wrong);
    if left > 0 {
        line(ui, RichText::new(format!("{label} {left}s")).color(wrong));
    } else if lit {
        line(ui, RichText::new(format!("{label}: stunned")).color(wrong));
    } else {
        line(ui, RichText::new(format!("{label} —")).weak());
    }
}

/// The names a room list shows, each its runs: the creatures that are not
/// hostile, or the objects, once the game has said what is here. `None`
/// until the game has said.
fn room_list(
    ctx: &egui::Context,
    widget: &Widget,
    snapshot: Option<&Snapshot>,
    tags: Option<hydra_model::targetid::Style>,
) -> Option<Vec<Vec<StyledRun>>> {
    let state = &snapshot?.state;
    state.room.component("room objs")?;
    let things = |items: Vec<&RoomItem>, token, tags| {
        let color = super::described::rgb_of(theme::color(ctx, token));
        items
            .into_iter()
            .map(|item| hydra_ui::room::item_runs(item, color, tags, None))
            .collect()
    };
    if *widget == Widget::Objects {
        return Some(things(state.room.objects.iter().collect(), T::Object, None));
    }
    // Hostile when the game first said, whatever it says now: a sympathied
    // creature still is, and is the Targets list's.
    Some(things(
        hydra_ui::room::npcs(state),
        T::Creature,
        tags.map(|style| (state, style)),
    ))
}

/// Hydra's own messages, the newest at the bottom.
fn hydra(ui: &mut egui::Ui, said: &std::collections::VecDeque<String>, id: Id) {
    egui::ScrollArea::vertical()
        .min_scrolled_height(0.0)
        .id_salt(id.with("said"))
        .stick_to_bottom(true)
        .auto_shrink(false)
        .show(ui, |ui| {
            if said.is_empty() {
                ui.weak("Nothing yet.");
            }
            for line in said {
                ui.label(line);
            }
        });
}
