//! The lists and the room, filled from a character's state: the
//! targets, the players, the room's objects, the room window, the
//! experience panel and the quick bar. Each is built for the frame and
//! drawn into the inside of its window's frame; a click on what it drew is
//! found by asking the widget what a click there would do.

use hydra_model::GameState;
use hydra_ui::RunLink;
use hydra_ui::quick::{BarLink, BarPart, QuickLook};
use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::support::{
    Creature, CreatureFlags, GS4ExperienceState, Player, QuickbarEntry, RoomObject, SpanType,
    TargetListConfig, TextSegment,
};
use super::{gs4_experience, items, players, quickbar, room_window, targets};
use crate::hits::{Hits, Target};
use crate::layout::vellum_schema::{
    GS4ExperienceWidgetData, RoomWidgetData, TargetsWidgetData, WindowBase,
};
use crate::widgets::{PRESS, Seen};

/// A colour as the widgets take it, `#rrggbb`.
fn hex(color: ratatui::style::Color) -> String {
    match color {
        ratatui::style::Color::Rgb(red, green, blue) => {
            format!("#{red:02x}{green:02x}{blue:02x}")
        }
        _ => "#ffffff".to_owned(),
    }
}

/// The colour a window's settings give its text, else the theme's.
fn text_color(base: &WindowBase, seen: &Seen<'_>) -> String {
    base.text_color
        .clone()
        .unwrap_or_else(|| hex(seen.colors.color(Token::Text)))
}

/// The creatures in the room, as the targets list takes them.
fn creatures(state: &GameState) -> Vec<Creature> {
    use hydra_model::state::creature::status::Classification as C;
    let now = state.game_time_now();
    state
        .creatures()
        .in_room()
        .map(|creature| {
            let flag = |class: C| creature.flag(class);
            Creature {
                name: creature.name.clone(),
                noun: creature.noun.clone(),
                id: format!("#{}", creature.id),
                status: None,
                flags: Some(CreatureFlags {
                    statuses: creature
                        .statuses(now)
                        .into_iter()
                        .map(hydra_ui::room::status_word)
                        .collect(),
                    hostile: creature.hostile_when_first_seen() == Some(true),
                    disengaged: flag(C::Disengaged),
                    dead: creature.dead(),
                    sympathetic: flag(C::Sympathetic),
                    ascended: flag(C::Ascended),
                    inferior: flag(C::Inferior),
                    ascension_boss: flag(C::AscensionBoss),
                    mini_boss: flag(C::MiniBoss),
                    challenging: flag(C::Challenging),
                    rider: flag(C::Rider),
                    mount: flag(C::Mount),
                    ..CreatureFlags::default()
                }),
            }
        })
        .collect()
}

/// A targets window drawn: the room's creatures, the one targeted marked.
pub fn targets(
    (base, data): (&WindowBase, &TargetsWidgetData),
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let mut widget = targets::Targets::new("");
    widget.set_border_config(false, None, None);
    widget.set_show_body_part_count(data.show_body_part_count);
    widget.set_text_color(Some(text_color(base, seen)));
    widget.set_transparent_background(true);
    if let Some(state) = seen.state() {
        let current = state
            .targeting
            .current()
            .map(|id| format!("#{id}"))
            .unwrap_or_default();
        let listed: Vec<String> = state
            .targeting
            .ids()
            .iter()
            .map(|id| format!("#{id}"))
            .collect();
        widget.update_from_state(
            &creatures(state),
            &current,
            &listed,
            &TargetListConfig::default(),
            area.width,
            data.status_position.as_deref(),
        );
    }
    widget.render(area, buf);
    if seen.own {
        for y in area.y..area.y + area.height {
            if let Some(command) = widget.handle_click(y, area) {
                hits.add(
                    Rect::new(area.x, y, area.width, 1),
                    Target::Button(format!("{PRESS}typed:{command}")),
                );
            }
        }
    }
}

/// A players window drawn: who else is in the room.
pub fn players(
    base: &WindowBase,
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let mut widget = players::Players::new("");
    widget.set_border_config(false, None, None);
    widget.set_text_color(Some(text_color(base, seen)));
    widget.set_transparent_background(true);
    if let Some(state) = seen.state() {
        let listed: Vec<Player> = state
            .room
            .players
            .iter()
            .map(|player| Player {
                name: player.text.clone(),
                id: player.id.clone(),
                primary_status: player.before.clone(),
                secondary_status: player.after.clone(),
                dead: hydra_ui::room::appears_dead(player),
            })
            .collect();
        widget.update_from_state(&listed, &TargetListConfig::default());
    }
    widget.render(area, buf);
    if seen.own {
        for y in area.y..area.y + area.height {
            if let Some(link) = widget.handle_click(y, area) {
                hits.add(
                    Rect::new(area.x, y, area.width, 1),
                    Target::Link {
                        seat: seen.seat,
                        link: super::text::run_link(&link),
                    },
                );
            }
        }
    }
}

/// An items window drawn: what else is in the room.
pub fn items(base: &WindowBase, buf: &mut Buffer, area: Rect, seen: &Seen<'_>) {
    let mut widget = items::Items::new("");
    widget.set_border_config(false, None, None);
    widget.set_text_color(Some(text_color(base, seen)));
    widget.set_transparent_background(true);
    if let Some(state) = seen.state() {
        let listed: Vec<RoomObject> = state
            .room
            .objects
            .iter()
            .map(|object| RoomObject {
                name: object.text.clone(),
                noun: Some(object.noun.clone()),
                id: object.id.clone(),
            })
            .collect();
        widget.update_from_state(&listed);
    }
    widget.render(area, buf);
}

/// One of Hydra's runs as a widget's segment, coloured as the theme colours
/// it.
fn segment(run: &hydra_ui::StyledRun, seen: &Seen<'_>) -> TextSegment {
    let style = seen.colors.run(run);
    let link = run
        .link
        .as_ref()
        .map(|link| super::text::link_data(link, &run.text));
    TextSegment {
        text: run.text.clone(),
        fg: style.fg.map(hex),
        bg: None,
        bold: run.bold,
        mono: run.monospace,
        span_type: if link.is_some() {
            SpanType::Link
        } else {
            SpanType::Normal
        },
        link_data: link,
        custom_emoji: None,
        inline_image: None,
    }
}

/// A room window drawn: its name over the game's components, each shown
/// or not as the window says.
pub fn room(
    (base, data): (&WindowBase, &RoomWidgetData),
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let mut widget = room_window::RoomWindow::new(String::new());
    widget.set_border_config(false, None, None);
    widget.set_text_color(Some(text_color(base, seen)));
    widget.set_component_visible("room desc", data.show_desc);
    widget.set_component_visible("room objs", data.show_objs);
    widget.set_component_visible("room players", data.show_players);
    widget.set_component_visible("room exits", data.show_exits);
    widget.set_show_name(data.show_name);
    if let Some(state) = seen.state() {
        let room = &state.room;
        widget.set_title(hydra_ui::room::heading(room));
        let player = seen.colors.palette().get(Token::Player);
        let components: [(&str, Vec<hydra_ui::StyledRun>); 4] = [
            (
                "room desc",
                room.description
                    .as_ref()
                    .map(|runs| hydra_ui::room::component(runs, false))
                    .unwrap_or_default(),
            ),
            (
                "room objs",
                room.component("room objs")
                    .map(|runs| hydra_ui::room::component(runs, true))
                    .unwrap_or_default(),
            ),
            ("room players", hydra_ui::room::players(room, player)),
            (
                "room exits",
                match hydra_ui::room::ways_out(Some(room)) {
                    hydra_ui::room::WaysOut::Runs(runs) => runs,
                    _ => Vec::new(),
                },
            ),
        ];
        for (id, runs) in components {
            widget.start_component(id.to_owned());
            if !runs.is_empty() {
                for run in &runs {
                    widget.add_segment(segment(run, seen));
                }
                widget.finish_line();
            }
            widget.finish_component();
        }
    }
    widget.update_inner_size(area.width, area.height);
    widget.render(area, buf);
    if seen.own {
        room_links(&widget, area, (seen, hits));
    }
}

/// The links of the room window's lines as drawn, each found by a click.
fn room_links(widget: &room_window::RoomWindow, area: Rect, (seen, hits): (&Seen<'_>, &mut Hits)) {
    let lines = widget.get_wrapped_lines();
    let shown = lines.iter().skip(widget.get_start_line());
    for (y, line) in (area.y..area.bottom()).zip(shown) {
        let mut x = area.x;
        for segment in line {
            let width = u16::try_from(unicode_width::UnicodeWidthStr::width(segment.text.as_str()))
                .unwrap_or(u16::MAX);
            let fits = width.min(area.right().saturating_sub(x));
            if let Some(link) = segment.link_data.as_ref().filter(|_| fits > 0) {
                hits.add(
                    Rect::new(x, y, fits, 1),
                    Target::Link {
                        seat: seen.seat,
                        link: super::text::run_link(link),
                    },
                );
            }
            x = x.saturating_add(width);
        }
    }
}

/// An experience window drawn: the level, the mind and the experience.
pub fn experience(
    (base, data): (&WindowBase, &GS4ExperienceWidgetData),
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
) {
    let mut widget = gs4_experience::GS4Experience::new("", &data.align);
    widget.set_show_border(false);
    widget.set_show_title(false);
    widget.set_show_level(data.show_level);
    widget.set_show_exp_bar(data.show_exp_bar);
    widget.set_show_mind_bar(data.show_mind_bar);
    if let Some(color) = base
        .text_color
        .as_deref()
        .and_then(super::support::parse_color_to_ratatui)
    {
        widget.set_text_color(color);
    }
    if let Some(state) = seen.state() {
        let experience = &state.character.experience;
        widget.update_from_state(&GS4ExperienceState {
            level_text: experience
                .level
                .as_deref()
                .map(|level| format!("Level {level}"))
                .unwrap_or_default(),
            mind_state_value: experience.mind_percent.unwrap_or(0),
            mind_state_text: experience.mind_state.clone().unwrap_or_default(),
            next_level_value: experience.next_level_percent.unwrap_or(0),
            next_level_text: experience.next_level.clone().unwrap_or_default(),
            field_exp: experience.field_experience.map(u64::from),
            max_field_exp: experience.field_experience_max.map(u64::from),
            exp: experience.experience,
            ascension_exp: experience.ascension_experience,
            until_next: experience.until_next.map(u64::from),
            generation: 1,
            ..GS4ExperienceState::default()
        });
    }
    widget.render(area, buf);
}

/// The quick bar's entries for the page shown, as the bar takes them.
fn quick_entries(state: &GameState) -> Vec<QuickbarEntry> {
    let shown = hydra_ui::quick::showing(Some(state), &QuickLook::default());
    let Some(dialog) = state.dialogs.get(&shown) else {
        return Vec::new();
    };
    hydra_ui::quick::parts(dialog)
        .into_iter()
        .enumerate()
        .map(|(at, part)| match part {
            BarPart::Label(words) => QuickbarEntry::Label {
                id: at.to_string(),
                value: words,
            },
            BarPart::Separator(_) => QuickbarEntry::Separator,
            BarPart::Link { words, does } => match does {
                BarLink::Typed(command) | BarLink::Game(command) => QuickbarEntry::Link {
                    id: at.to_string(),
                    value: words,
                    cmd: command,
                    echo: None,
                },
                BarLink::Url(href) => QuickbarEntry::Link {
                    id: at.to_string(),
                    value: words,
                    cmd: href,
                    echo: None,
                },
            },
        })
        .collect()
}

/// A quick bar drawn: the game's bar shown, each link a button.
pub fn quick(
    base: &WindowBase,
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let mut widget = quickbar::Quickbar::new("");
    widget.set_border_config(false, None, None);
    widget.set_text_color(Some(text_color(base, seen)));
    widget.set_transparent_background(true);
    widget.set_entries(seen.state().map(quick_entries).unwrap_or_default());
    widget.render(area, buf, false);
    if !seen.own {
        return;
    }
    // Each cell of the bar's row, asked of the bar as it was drawn.
    for x in area.x..area.x + area.width {
        let target = match widget.handle_click(x, area.y, area) {
            Some(quickbar::QuickbarAction::ExecuteCommand(command)) => {
                Target::Button(format!("{PRESS}typed:{command}"))
            }
            Some(quickbar::QuickbarAction::MenuRequest { exist, noun }) => Target::Link {
                seat: seen.seat,
                link: RunLink::Object {
                    exist,
                    noun,
                    coord: None,
                },
            },
            _ => continue,
        };
        hits.add(Rect::new(x, area.y, 1, 1), target);
    }
}
