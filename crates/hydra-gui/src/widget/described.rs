//! The room as the game describes it, in one widget, laid out as the game's
//! room window is:
//!
//! ```text
//! [Rawknuckle's, Watering Hole] (7503251)
//! Low eaves, stained black with smoke, ...  You also see a tree hawk-eagle
//! that is flying around, a raw-boned halfling tavernkeeper and a gaunt
//! masked artificer.
//! Also here: Regyy
//! Obvious exits: east, out
//! ```
//!
//! Each part can be turned off on the widget's own page ([`RoomParts`]), and
//! the creatures stand apart from the objects when asked: the objects are
//! split into creatures and objects by the `pushBold` wrapping each, each on
//! its own line.
//!
//! **Its links are the story's**: the game's own, in what is here and the
//! exits, and each creature, object and player drawn apart a link to it by
//! its id. A click opens its menu, and an object is carried from it with the
//! drag key, as in the story; only in the window's own character's widget,
//! whose ids are its to send.

use egui::{Color32, RichText};
use hydra_model::targetid::Style as Tags;
use hydra_model::{GameState, RoomItem};
use hydra_session::Snapshot;
use hydra_ui::StyledRun;
use hydra_ui::room::WaysOut;
use hydra_ui::theme::Rgb;
use serde::{Deserialize, Serialize};

use crate::text;
use crate::theme::{self, T};

/// Which parts of the room the Room widget shows, and whether the creatures
/// stand apart from the objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a page of switches: each part on or off on its own, as the player picks"
)]
pub(crate) struct RoomParts {
    /// Its name, and the game's number for it.
    pub(crate) title: bool,
    /// What it looks like.
    pub(crate) description: bool,
    /// What else is here: the game's *You also see*.
    pub(crate) objects: bool,
    /// The creatures, the bold ones among what is here; drawn on their own
    /// only when `apart`.
    pub(crate) creatures: bool,
    /// Who else is here.
    pub(crate) players: bool,
    /// The ways out.
    pub(crate) exits: bool,
    /// The creatures and the objects each on a line of their own, rather
    /// than the game's sentence run on after the description.
    pub(crate) apart: bool,
}

impl Default for RoomParts {
    /// Every part, as the game joins them.
    fn default() -> Self {
        Self {
            title: true,
            description: true,
            objects: true,
            creatures: true,
            players: true,
            exits: true,
            apart: false,
        }
    }
}

/// The room in `snapshot`, its `parts`; its links live when `own`, the
/// window's own character's. The link clicked, if one was.
pub(super) fn room(
    ui: &mut egui::Ui,
    snapshot: Option<&Snapshot>,
    parts: RoomParts,
    (own, tags): (bool, Option<Tags>),
) -> Option<super::Clicked> {
    let Some(snapshot) = snapshot else {
        ui.weak("Room unknown");
        return None;
    };
    let mut clicked = None;
    let mut said = |ui: &mut egui::Ui, runs: &[StyledRun]| {
        clicked = clicked.take().or_else(|| say(ui, runs, own));
    };
    let room = &snapshot.state.room;
    if parts.title {
        ui.label(
            RichText::new(hydra_ui::room::heading(room))
                .color(theme::color(ui.ctx(), T::RoomName))
                .strong(),
        );
    }
    let mut prose = hydra_ui::room::prose(room, (parts.description, parts.objects && !parts.apart));
    hydra_ui::room::tag_prose(&mut prose, &snapshot.state, tags);
    if !prose.is_empty() {
        said(ui, &prose);
    }
    if parts.apart && room.component("room objs").is_some() {
        if parts.objects {
            let object = theme::color(ui.ctx(), T::Object);
            listed(&mut said, ui, "You also see", &room.objects, (object, None));
        }
        if parts.creatures {
            let creature = theme::color(ui.ctx(), T::Creature);
            listed(
                &mut said,
                ui,
                "Creatures",
                &room.creatures,
                (creature, tags.map(|style| (&snapshot.state, style))),
            );
        }
    }
    if parts.players && !room.players.is_empty() {
        let player = rgb_of(theme::color(ui.ctx(), T::Player));
        said(ui, &hydra_ui::room::players(room, player));
    }
    if parts.exits {
        match hydra_ui::room::ways_out(Some(room)) {
            WaysOut::Runs(runs) => said(ui, &runs),
            WaysOut::None => {
                ui.label(hydra_ui::room::NO_EXITS);
            }
            WaysOut::Unknown => {
                ui.weak("Exits unknown");
            }
        }
    }
    clicked
}

/// `runs` drawn, their links drawn as links; a click on one is the link's
/// when `own`, the window's own character's, and another's only shows.
pub(super) fn say(ui: &mut egui::Ui, runs: &[StyledRun], own: bool) -> Option<super::Clicked> {
    let job = text::job(runs, ui.style(), &theme::palette(ui.ctx()));
    if own && runs.iter().any(|run| run.link.is_some()) {
        text::linked(ui, job, runs).map(super::Clicked::from)
    } else {
        ui.label(job);
        None
    }
}

/// The description of the room in `state`, as the game gave it: its links
/// live when `own`.
pub(super) fn description(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    own: bool,
) -> Option<super::Clicked> {
    let Some(description) = state.and_then(hydra_ui::room_description) else {
        ui.weak("Description unknown");
        return None;
    };
    say(ui, &description, own)
}

/// The ways out of the room in `state`, each a link, as the game gave
/// them, after `who` when following another character; its links live
/// when `own`. One line, cut short where it does not fit.
pub(super) fn exits(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    who: Option<&str>,
    own: bool,
) -> Option<super::Clicked> {
    ui.scope(|ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        ways_out_line(ui, state, who, own)
    })
    .inner
}

/// [`exits`], in a `ui` that keeps it to one line.
fn ways_out_line(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    who: Option<&str>,
    own: bool,
) -> Option<super::Clicked> {
    let mut runs: Vec<StyledRun> = who
        .map(|who| plain(&format!("{who} ")))
        .into_iter()
        .collect();
    match hydra_ui::room::ways_out(state.map(|state| &state.room)) {
        WaysOut::Runs(exits) => runs.extend(exits),
        WaysOut::None => runs.push(plain(hydra_ui::room::NO_EXITS)),
        WaysOut::Unknown => {
            runs.push(plain("Exits unknown"));
            ui.weak(runs.iter().map(|run| run.text.as_str()).collect::<String>());
            return None;
        }
    }
    say(ui, &runs, own)
}

/// `color` as a run's colour.
pub(super) fn rgb_of(color: Color32) -> Rgb {
    [color.r(), color.g(), color.b()]
}

/// Words with no style of their own.
pub(super) fn plain(text: &str) -> StyledRun {
    StyledRun {
        text: text.to_owned(),
        ..StyledRun::default()
    }
}

/// `items` on one line after `label`, in `color`, each a link to it, its
/// tag after it when `tags`; drawn by `said`; nothing when there are none.
fn listed(
    said: &mut impl FnMut(&mut egui::Ui, &[StyledRun]),
    ui: &mut egui::Ui,
    label: &str,
    items: &[RoomItem],
    (color, tags): (Color32, Option<(&GameState, Tags)>),
) {
    if items.is_empty() {
        return;
    }
    let mut runs = vec![plain(&format!("{label}: "))];
    for (at, item) in items.iter().enumerate() {
        if at > 0 {
            runs.push(plain(", "));
        }
        runs.extend(hydra_ui::room::item_runs(item, rgb_of(color), tags, None));
    }
    said(ui, &runs);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use hydra_protocol::Frame;
    use hydra_protocol::frame::Style;
    use hydra_protocol::runs::{Run, Runs};
    use hydra_ui::RunLink;

    /// Text in runs, each bold (a creature) or not.
    fn runs(parts: &[(&str, bool)]) -> Runs {
        let runs = parts
            .iter()
            .map(|(text, bold)| Run {
                text: (*text).to_owned(),
                style: Style {
                    bold_depth: u16::from(*bold),
                    ..Style::default()
                },
                link: None,
                inner_link: None,
            })
            .collect();
        Runs { runs }
    }

    fn item(text: &str) -> RoomItem {
        RoomItem {
            id: text.len().to_string(),
            noun: text.rsplit(' ').next().unwrap_or(text).to_owned(),
            text: text.to_owned(),
            before: None,
            after: None,
            status: None,
        }
    }

    /// The room of the module's example, as the game sends it.
    fn watering_hole() -> Snapshot {
        let mut snapshot = crate::fixture::snapshot();
        let state = &mut snapshot.state;
        state.apply(&Frame::Component {
            id: "room objs".to_owned(),
            body: runs(&[
                ("You also see ", false),
                ("a tree hawk-eagle", true),
                (" that is flying around, a raw-boned halfling tavernkeeper and a gaunt masked artificer.", false),
            ]),
        });
        state.apply(&Frame::Component {
            id: "room exits".to_owned(),
            body: runs(&[("Obvious exits: east, out", false)]),
        });
        let room = &mut state.room;
        room.id = Some("7503251".to_owned());
        room.title = Some("Rawknuckle's, Watering Hole - 7503251".to_owned());
        room.description = Some(runs(&[(
            "Low eaves, stained black with smoke, do little to keep out the icy chill.",
            false,
        )]));
        room.creatures = vec![item("a tree hawk-eagle")];
        room.objects = vec![
            item("a raw-boned halfling tavernkeeper"),
            item("a gaunt masked artificer"),
        ];
        room.players = vec![item("Regyy")];
        snapshot
    }

    fn drawn(parts: RoomParts) -> Harness<'static, ()> {
        let snapshot = watering_hole();
        let mut harness = Harness::builder()
            .with_size((420.0, 260.0))
            .build_ui(move |ui| {
                let _ = room(ui, Some(&snapshot), parts, (true, None));
            });
        harness.run();
        harness
    }

    const JOINED: &str = "Low eaves, stained black with smoke, do little to keep out the icy chill.  You also see a tree hawk-eagle that is flying around, a raw-boned halfling tavernkeeper and a gaunt masked artificer.";

    /// As the game draws it: its name and number, the description with what
    /// is here run on after it, who else is here, and the ways out.
    #[test]
    fn the_room_is_drawn_as_the_game_joins_it() {
        let harness = drawn(RoomParts::default());
        for said in [
            "[Rawknuckle's, Watering Hole] (7503251)",
            JOINED,
            "Also here: Regyy",
            "Obvious exits: east, out",
        ] {
            assert!(harness.query_by_label(said).is_some(), "{said}");
        }
        assert!(harness.query_by_label_contains("Creatures:").is_none());
    }

    /// Each part turned off is left out, and nothing else moves.
    #[test]
    fn a_part_turned_off_is_left_out() {
        let harness = drawn(RoomParts {
            title: false,
            description: false,
            players: false,
            ..RoomParts::default()
        });
        assert!(harness.query_by_label_contains("Rawknuckle").is_none());
        assert!(harness.query_by_label_contains("Also here").is_none());
        assert!(
            harness
                .query_by_label("You also see a tree hawk-eagle that is flying around, a raw-boned halfling tavernkeeper and a gaunt masked artificer.")
                .is_some(),
            "what is here, alone"
        );
        assert!(harness.query_by_label("Obvious exits: east, out").is_some());
    }

    /// Apart, the objects and the creatures each have a line of their own,
    /// split by the game's bold, and each can be left out.
    #[test]
    fn creatures_apart_have_a_line_of_their_own() {
        let harness = drawn(RoomParts {
            apart: true,
            ..RoomParts::default()
        });
        assert!(
            harness
                .query_by_label(
                    "Low eaves, stained black with smoke, do little to keep out the icy chill."
                )
                .is_some(),
            "the description alone"
        );
        assert!(
            harness
                .query_by_label(
                    "You also see: a raw-boned halfling tavernkeeper, a gaunt masked artificer"
                )
                .is_some()
        );
        assert!(harness.query_by_label(CREATURES).is_some());
        let without = drawn(RoomParts {
            apart: true,
            creatures: false,
            ..RoomParts::default()
        });
        assert!(without.query_by_label_contains("Creatures").is_none());
        assert!(without.query_by_label_contains("You also see:").is_some());
        let without = drawn(RoomParts {
            apart: true,
            objects: false,
            ..RoomParts::default()
        });
        assert!(without.query_by_label_contains("You also see:").is_none());
        assert!(without.query_by_label(CREATURES).is_some());
    }

    /// The creatures' line, apart.
    const CREATURES: &str = "Creatures: a tree hawk-eagle";

    /// With `.targetid` on, each creature drawn apart has its tag after its
    /// name, the mark the registry handed it, and an object none.
    #[test]
    fn a_creature_apart_has_its_tag() {
        let mut snapshot = watering_hole();
        // The hawk-eagle, registered by its room link and its status, as
        // the game shows it: the first creature here, so its letter is `A`.
        snapshot.state.apply(&Frame::Component {
            id: "room objs".to_owned(),
            body: Runs {
                runs: vec![Run {
                    text: "a tree hawk-eagle".to_owned(),
                    style: Style {
                        bold_depth: 1,
                        ..Style::default()
                    },
                    link: Some(hydra_protocol::frame::Link {
                        kind: hydra_protocol::frame::LinkKind::Exist {
                            id: "17".to_owned(),
                            noun: "hawk-eagle".to_owned(),
                        },
                        text: "a tree hawk-eagle".to_owned(),
                        coord: None,
                    }),
                    inner_link: None,
                }],
            },
        });
        snapshot.state.apply(&Frame::CreatureStatus {
            id: "17".to_owned(),
            attrs: vec![
                ("exist".to_owned(), "17".to_owned()),
                ("hostile".to_owned(), "1".to_owned()),
            ],
        });
        let style = hydra_model::targetid::Style::default();
        let mark = snapshot
            .state
            .creatures()
            .get(17)
            .and_then(hydra_model::CreatureInstance::mark)
            .expect("registered");
        assert_eq!(mark.unique, 'A');
        let parts = RoomParts {
            apart: true,
            ..RoomParts::default()
        };
        let mut harness = Harness::builder()
            .with_size((420.0, 260.0))
            .build_ui(move |ui| {
                let _ = room(ui, Some(&snapshot), parts, (true, Some(style)));
            });
        harness.run();
        let tagged = format!(
            "Creatures: a tree hawk-eagle ({})",
            hydra_model::targetid::tag(mark, style, None)
        );
        assert!(harness.query_by_label(&tagged).is_some(), "{tagged}");
    }

    /// What a click at the right end of the words `label` asks, in a widget
    /// `drawn` asks of its own.
    fn clicked_at_end(
        label: &str,
        drawn: impl Fn(&mut egui::Ui) -> Option<crate::widget::Clicked> + 'static,
    ) -> Option<crate::widget::Clicked> {
        let mut harness = Harness::builder().with_size((420.0, 260.0)).build_ui_state(
            move |ui, clicked: &mut Option<crate::widget::Clicked>| {
                if let Some(now) = drawn(ui) {
                    *clicked = Some(now);
                }
            },
            None,
        );
        harness.run();
        let at = harness.get_by_label(label).rect().right_center() - egui::vec2(4.0, 0.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        harness.hover_at(at);
        harness.step();
        harness.event(button(true));
        harness.step();
        harness.event(button(false));
        harness.run();
        harness.state().clone()
    }

    /// A room as the game sends it, its description and ways out with
    /// links in them.
    fn smithy() -> hydra_model::GameState {
        let wire = concat!(
            "<compDef id='room desc'>Smoke belches from a nearby ",
            "<a exist=\"-483342\" noun=\"smithy\">smithy</a></compDef>\r\n",
            "<compDef id='room exits'>Obvious paths: <d>north</d>, <d>out</d></compDef>\r\n",
        );
        let mut state = hydra_model::GameState::default();
        for frame in hydra_protocol::Parser::new().push_bytes(wire.as_bytes()) {
            state.apply(&frame);
        }
        state
    }

    /// A link in the room's description, drawn on its own, is a link; in
    /// another character's, it only shows.
    #[test]
    fn a_link_in_the_description_is_a_link() {
        let clicked = |own: bool| {
            let state = smithy();
            clicked_at_end("Smoke belches from a nearby smithy", move |ui| {
                description(ui, Some(&state), own)
            })
        };
        let Some(crate::widget::Clicked::Link(link, _)) = clicked(true) else {
            panic!("a link clicked");
        };
        assert_eq!(
            link,
            RunLink::Object {
                exist: "-483342".to_owned(),
                noun: "smithy".to_owned(),
                coord: None,
            }
        );
        assert_eq!(clicked(false), None, "another's description only shows");
    }

    /// The ways out, drawn on their own, are links, as the game gave them;
    /// another character's only show, after its name.
    #[test]
    fn a_way_out_is_a_link() {
        let clicked = |who: Option<&'static str>| {
            let state = smithy();
            let label = format!(
                "{}Obvious paths: north, out",
                who.map_or(String::new(), |who| format!("{who} "))
            );
            clicked_at_end(&label, move |ui| {
                exits(ui, Some(&state), who, who.is_none())
            })
        };
        let Some(crate::widget::Clicked::Link(link, _)) = clicked(None) else {
            panic!("a link clicked");
        };
        assert_eq!(
            link,
            RunLink::Command {
                command: "out".to_owned()
            }
        );
        assert_eq!(clicked(Some("Regyy")), None, "another's ways out only show");
    }

    #[test]
    fn a_creature_in_the_room_is_a_link() {
        let clicked = |own: bool| {
            let snapshot = watering_hole();
            let parts = RoomParts {
                apart: true,
                ..RoomParts::default()
            };
            let mut harness = Harness::builder().with_size((420.0, 260.0)).build_ui_state(
                move |ui, clicked: &mut Option<crate::widget::Clicked>| {
                    if let Some(now) = room(ui, Some(&snapshot), parts, (own, None)) {
                        *clicked = Some(now);
                    }
                },
                None,
            );
            harness.run();
            let at = harness.get_by_label(CREATURES).rect().right_center() - egui::vec2(8.0, 0.0);
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            harness.hover_at(at);
            harness.step();
            harness.event(button(true));
            harness.step();
            harness.event(button(false));
            harness.run();
            harness.state().clone()
        };
        let Some(crate::widget::Clicked::Link(link, _)) = clicked(true) else {
            panic!("a link clicked");
        };
        assert_eq!(
            link,
            RunLink::Object {
                exist: "17".to_owned(),
                noun: "hawk-eagle".to_owned(),
                coord: None,
            }
        );
        assert_eq!(clicked(false), None, "another's room only shows");
    }

    /// `parts` of the room, rendered and compared with the committed image
    /// `name`.
    fn rendered(name: &str, parts: RoomParts) {
        let snapshot = watering_hole();
        let mut harness = Harness::builder()
            .with_size((420.0, 220.0))
            .renderer(crate::test_gpu::renderer())
            .build_ui(move |ui| {
                let _ = room(ui, Some(&snapshot), parts, (true, None));
            });
        harness.run();
        crate::fixture::picture(&mut harness, name);
    }

    /// The Room widget as a player sees it, joined as the game joins it.
    #[test]
    fn the_room_as_drawn() {
        rendered("room_joined", RoomParts::default());
    }

    /// The same room with its creatures apart from its objects.
    #[test]
    fn the_room_apart_as_drawn() {
        rendered(
            "room_apart",
            RoomParts {
                apart: true,
                ..RoomParts::default()
            },
        );
    }
}
