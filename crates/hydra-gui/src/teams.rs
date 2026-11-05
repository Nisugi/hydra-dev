//! The hub's Teams tab: the teams kept, each started with a click, and the
//! editor that makes and changes them.
//!
//! A team is roster characters started together, each of its windows kept
//! where it was put for that team (`crate::placement::seat_key`). One
//! character per account, since an account plays one at a time: once one is
//! ticked, the others on its account cannot be. Each team starts its
//! characters in its own mode: their play windows, headless, or for the
//! web page (`TeamMode`). A team playing has its members' windows brought
//! up together from its card, as a character's card brings up its own.

use hydra_ui::{HubRequest, RosterCard, TeamCard, TeamMode};

use crate::hub::{HubAction, HubView};
use crate::launch::{game_name, on_table, roster_name};

/// The seats of `team`'s members on the table, in the team's order.
fn seated(view: &HubView<'_>, team: &TeamCard) -> Vec<u32> {
    team.members
        .iter()
        .filter_map(|member| member.split_once(':'))
        .filter_map(|(game, name)| {
            view.seats
                .iter()
                .find(|seat| {
                    seat.game.eq_ignore_ascii_case(game) && seat.name.eq_ignore_ascii_case(name)
                })
                .map(|seat| seat.id)
        })
        .collect()
}

/// What the Teams tab is editing, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct Teams {
    /// The team being made or changed; `None` while none is.
    draft: Option<Draft>,
}

/// A team being made or changed.
#[derive(Debug, Default)]
struct Draft {
    /// The name of the team it changes; `None` for a new one.
    was: Option<String>,
    name: String,
    /// The characters ticked, each as the roster names it: `GAME:Name`.
    members: Vec<String>,
    mode: TeamMode,
}

impl Draft {
    /// `team`, to change.
    fn of(team: &TeamCard) -> Self {
        Self {
            was: Some(team.name.clone()),
            name: team.name.clone(),
            members: team.members.clone(),
            mode: team.mode,
        }
    }

    fn has(&self, member: &str) -> bool {
        self.members.iter().any(|m| m.eq_ignore_ascii_case(member))
    }

    /// Whether it can be kept: a name a key can hold, and a character.
    fn ready(&self) -> bool {
        let name = self.name.trim();
        !name.is_empty() && !name.contains(':') && !self.members.is_empty()
    }
}

/// What the editor was asked, this frame.
enum Edited {
    Save,
    Cancel,
}

/// The roster card `member` (`GAME:Name`) is, when it is on the roster.
fn card_of<'a>(roster: &'a [RosterCard], member: &str) -> Option<&'a RosterCard> {
    roster
        .iter()
        .find(|card| roster_name(&card.game, &card.character).eq_ignore_ascii_case(member))
}

/// `member` (`GAME:Name`) as the hub says it: its name alone.
fn said(member: &str) -> &str {
    member.split_once(':').map_or(member, |(_, name)| name)
}

impl Teams {
    /// Draw the Teams tab over `view`; what the player asked for goes in
    /// `asked`.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &HubView<'_>,
        asked: &mut Option<HubAction>,
    ) {
        egui::ScrollArea::vertical()
            .id_salt("hub-teams")
            .auto_shrink(false)
            .show(ui, |ui| {
                if let Some(draft) = &mut self.draft {
                    match edit(ui, draft, view.roster) {
                        Some(Edited::Save) => {
                            *asked = Some(HubAction::Ask(HubRequest::SaveTeam {
                                was: draft.was.clone(),
                                team: TeamCard {
                                    name: draft.name.trim().to_owned(),
                                    members: draft.members.clone(),
                                    mode: draft.mode,
                                },
                            }));
                            self.draft = None;
                        }
                        Some(Edited::Cancel) => self.draft = None,
                        None => {}
                    }
                    ui.separator();
                } else if ui.button("New team").clicked() {
                    self.draft = Some(Draft::default());
                }
                if view.teams.is_empty() {
                    ui.weak(
                        "No team yet. A team starts its characters together, \
                         each window where you put it for that team.",
                    );
                }
                for team in view.teams {
                    if let Some(action) = self.card(ui, team, view) {
                        *asked = Some(action);
                    }
                }
            });
    }

    /// One team: its name and characters, and Launch, Windows (for every
    /// member playing), Edit and Forget.
    fn card(
        &mut self,
        ui: &mut egui::Ui,
        team: &TeamCard,
        view: &HubView<'_>,
    ) -> Option<HubAction> {
        let mut asked = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong(&team.name);
            let members: Vec<String> = team
                .members
                .iter()
                .map(|member| {
                    let playing = member
                        .split_once(':')
                        .is_some_and(|(game, name)| on_table(view, game, name));
                    if playing {
                        format!("{} (playing)", said(member))
                    } else {
                        said(member).to_owned()
                    }
                })
                .collect();
            ui.weak(format!("{} · {}", members.join(", "), team.mode.said()));
            ui.horizontal(|ui| {
                if ui.button(format!("Launch {}", team.name)).clicked() {
                    asked = Some(HubAction::Ask(HubRequest::LaunchTeam(team.name.clone())));
                }
                let playing = seated(view, team);
                if ui
                    .add_enabled(!playing.is_empty(), egui::Button::new("Windows"))
                    .on_hover_text("Bring up the play window of every member playing")
                    .on_disabled_hover_text("Nobody on the team is playing")
                    .clicked()
                {
                    asked = Some(HubAction::ShowEach(playing));
                }
                if ui.button("Edit").clicked() {
                    self.draft = Some(Draft::of(team));
                }
                if ui.button("Forget").clicked() {
                    asked = Some(HubAction::Ask(HubRequest::ForgetTeam(team.name.clone())));
                }
            });
        });
        asked
    }
}

/// The editor: the team's name, and the roster to tick its characters
/// from, one per account; then Save and Cancel.
fn edit(ui: &mut egui::Ui, draft: &mut Draft, roster: &[RosterCard]) -> Option<Edited> {
    ui.strong(if draft.was.is_some() {
        "Change the team"
    } else {
        "A new team"
    });
    ui.horizontal(|ui| {
        let label = ui.label("Name");
        ui.text_edit_singleline(&mut draft.name)
            .labelled_by(label.id);
    });
    if draft.name.contains(':') {
        ui.weak("A team's name cannot hold a colon.");
    }
    ui.horizontal(|ui| {
        ui.label("Starts with");
        for mode in TeamMode::ALL {
            ui.radio_value(&mut draft.mode, mode, mode.said())
                .on_hover_text(mode.help());
        }
    });
    ui.weak("One character per account: an account plays one at a time.");
    let mut cards: Vec<&RosterCard> = roster.iter().collect();
    cards.sort_by_key(|card| (!card.favourite, card.character.to_lowercase()));
    for card in cards {
        let name = roster_name(&card.game, &card.character);
        let ticked = draft.has(&name);
        // Another ticked character on this account, which this one cannot
        // join.
        let taken = draft
            .members
            .iter()
            .filter(|member| !member.eq_ignore_ascii_case(&name))
            .filter_map(|member| card_of(roster, member))
            .find(|other| other.account.eq_ignore_ascii_case(&card.account));
        let mut on = ticked;
        let text = format!(
            "{} — {} · {}",
            card.character,
            game_name(&card.game),
            card.account
        );
        let response = ui.add_enabled(
            ticked || taken.is_none(),
            egui::Checkbox::new(&mut on, text),
        );
        if let Some(other) = taken {
            response
                .on_disabled_hover_text(format!("{} is on this account already", other.character));
        }
        if on && !ticked {
            draft.members.push(name);
        } else if !on && ticked {
            draft
                .members
                .retain(|member| !member.eq_ignore_ascii_case(&name));
        }
    }
    // A character the team keeps that the roster has since forgotten, to
    // untick.
    let gone: Vec<String> = draft
        .members
        .iter()
        .filter(|member| card_of(roster, member).is_none())
        .cloned()
        .collect();
    for member in gone {
        let mut on = true;
        ui.checkbox(&mut on, format!("{} — not on the roster", said(&member)));
        if !on {
            draft.members.retain(|kept| *kept != member);
        }
    }
    let mut done = None;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(draft.ready(), egui::Button::new("Save team"))
            .clicked()
        {
            done = Some(Edited::Save);
        }
        if ui.button("Cancel").clicked() {
            done = Some(Edited::Cancel);
        }
    });
    done
}

#[cfg(test)]
pub(crate) mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use hydra_ui::{HubRequest, RosterCard, TeamCard, TeamMode};

    use super::Teams;
    use crate::hub::{HubAction, HubView};

    fn card(character: &str, account: &str) -> RosterCard {
        RosterCard {
            character: character.to_owned(),
            account: account.to_owned(),
            game: "GS3".to_owned(),
            kept: true,
            favourite: false,
            nickname: None,
        }
    }

    pub(crate) struct Scene {
        teams: Teams,
        roster: Vec<RosterCard>,
        kept: Vec<TeamCard>,
        /// Characters on the table.
        seats: Vec<std::sync::Arc<crate::seat::Seat>>,
        asked: Vec<HubAction>,
    }

    pub(crate) fn harness<'a>(kept: Vec<TeamCard>) -> Harness<'a, Scene> {
        harness_with(kept, Vec::new())
    }

    /// The tab over `kept`, with `seats` playing.
    fn harness_with<'a>(
        kept: Vec<TeamCard>,
        seats: Vec<std::sync::Arc<crate::seat::Seat>>,
    ) -> Harness<'a, Scene> {
        let scene = Scene {
            teams: Teams::default(),
            // Nisugi and Nerten share an account; Ashryn has her own.
            roster: vec![
                card("Nisugi", "one"),
                card("Nerten", "one"),
                card("Ashryn", "two"),
            ],
            kept,
            seats,
            asked: Vec::new(),
        };
        let design = crate::card::hydras();
        let mut harness = Harness::builder().with_size((700.0, 600.0)).build_ui_state(
            move |ui, scene: &mut Scene| {
                let merged = hydra_ui::MergedHistory::default();
                let view = HubView {
                    merged: &merged,
                    seats: &scene.seats,
                    offered: &[],
                    roster: &scene.roster,
                    teams: &scene.kept,
                    listing: None,
                    said: None,
                    update: None,
                    card: &design,
                };
                let mut asked = None;
                scene.teams.show(ui, &view, &mut asked);
                scene.asked.extend(asked);
            },
            scene,
        );
        harness.run();
        harness
    }

    /// A new team: once Nisugi is ticked, Nerten on the same account cannot
    /// be; Ashryn can, and the team is kept with the two, headless as
    /// chosen.
    #[test]
    fn a_team_takes_one_character_per_account() {
        let mut harness = harness(Vec::new());
        harness.get_by_label("New team").click();
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::TextInput)
            .click();
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::TextInput)
            .type_text("Hunt");
        harness.run();
        harness.get_by_label("Nisugi — Prime · one").click();
        harness.run();
        // Nisugi has the account: Nerten does not tick.
        harness.get_by_label("Nerten — Prime · one").click();
        harness.run();
        harness.get_by_label("Ashryn — Prime · two").click();
        harness.run();
        harness.get_by_label("headless").click();
        harness.run();
        harness.get_by_label("Save team").click();
        harness.run();
        assert_eq!(
            harness.state().asked,
            [HubAction::Ask(HubRequest::SaveTeam {
                was: None,
                team: TeamCard {
                    name: "Hunt".to_owned(),
                    members: vec!["GS3:Nisugi".to_owned(), "GS3:Ashryn".to_owned()],
                    mode: TeamMode::Headless,
                },
            })]
        );
    }

    /// A team kept is launched, changed and forgotten from its card, which
    /// says how it starts.
    #[test]
    fn a_kept_team_launches_from_its_card() {
        let hunt = TeamCard {
            name: "Hunt".to_owned(),
            members: vec!["GS3:Nisugi".to_owned(), "GS3:Ashryn".to_owned()],
            mode: TeamMode::Web,
        };
        let mut harness = harness(vec![hunt]);
        assert!(
            harness
                .query_by_label("Nisugi, Ashryn · web page")
                .is_some()
        );
        harness.get_by_label("Launch Hunt").click();
        harness.run();
        harness.get_by_label("Forget").click();
        harness.run();
        assert_eq!(
            harness.state().asked,
            [
                HubAction::Ask(HubRequest::LaunchTeam("Hunt".to_owned())),
                HubAction::Ask(HubRequest::ForgetTeam("Hunt".to_owned())),
            ]
        );
        harness.get_by_label("Edit").click();
        harness.run();
        assert!(
            harness.query_by_label("Change the team").is_some(),
            "the editor opens on it"
        );
    }

    /// A team's Windows button brings up the window of every member on the
    /// table, and none of anyone else's; with nobody on the team playing it
    /// does nothing.
    #[test]
    fn a_teams_windows_come_up_together() {
        let hunt = TeamCard {
            name: "Hunt".to_owned(),
            members: vec!["GS3:Nisugi".to_owned(), "GS3:Ashryn".to_owned()],
            mode: TeamMode::Gui,
        };
        let mut harness = harness(vec![hunt.clone()]);
        harness.get_by_label("Windows").click();
        harness.run();
        assert_eq!(harness.state().asked, [], "nobody playing: nothing asked");
        let (ashryn, _ashryn_lines) = crate::seat::Seat::idle(7, "Ashryn");
        let (nerten, _nerten_lines) = crate::seat::Seat::idle(8, "Nerten");
        let mut harness = harness_with(vec![hunt], vec![ashryn, nerten]);
        harness.get_by_label("Windows").click();
        harness.run();
        assert_eq!(harness.state().asked, [HubAction::ShowEach(vec![7])]);
    }
}
