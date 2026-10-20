//! Who is grouped with you.
//!
//! Every wire line here is a real capture rather than an invented one.

use hydra_model::GameState;
use hydra_model::state::group::{Group, Leader, Member};
use hydra_protocol::Parser;

fn state_after(lines: &[&str]) -> GameState {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    for line in lines {
        for frame in parser.parse_line(line) {
            state.apply(&frame);
        }
    }
    for frame in parser.parse_line("<prompt time=\"1\">&gt;</prompt>") {
        state.apply(&frame);
    }
    state
}

/// The leader, when it is someone else.
fn other(group: &Group) -> Option<&Member> {
    match group.leader() {
        Leader::Other(member) => Some(member),
        Leader::Unknown | Leader::You => None,
    }
}

/// Someone joining your group.
const OREH_JOINS: &str = r#"<a exist="-10467645" noun="Oreh">Oreh</a> joins your group."#;
const OREH_LEAVES: &str = r#"<a exist="-10467645" noun="Oreh">Oreh</a> leaves your group."#;

#[test]
fn someone_joining_is_a_member() {
    let group = state_after(&[OREH_JOINS]).group;
    assert_eq!(group.members().len(), 1);
    assert_eq!(group.members()[0].id, "-10467645", "the id is the identity");
    assert_eq!(group.members()[0].noun, "Oreh");
}

#[test]
fn someone_leaving_is_removed() {
    let group = state_after(&[OREH_JOINS, OREH_LEAVES]).group;
    assert!(group.is_empty());
}

#[test]
fn joining_twice_is_one_member() {
    // `AlreadyMember` adds the member: the game is stating membership, which is worth believing even though the command
    // failed.
    let group = state_after(&[
        OREH_JOINS,
        r#"But <a exist="-10467645" noun="Oreh">Oreh</a> is already a member of your group!"#,
    ])
    .group;
    assert_eq!(group.members().len(), 1);
}

#[test]
fn you_adding_and_removing_are_read() {
    let group =
        state_after(&[r#"You add <a exist="-10467645" noun="Oreh">Oreh</a> to your group."#]).group;
    assert_eq!(group.members().len(), 1);

    let group = state_after(&[
        r#"You add <a exist="-10467645" noun="Oreh">Oreh</a> to your group."#,
        r#"You remove <a exist="-10467645" noun="Oreh">Oreh</a> from the group."#,
    ])
    .group;
    assert!(group.is_empty());
}

/// Taking someone's hand, in all four demeanors of the same line.
#[test]
fn taking_a_hand_adds_them_whatever_the_demeanor() {
    const DICATE: &str = r#"<a exist="-10070682" noun="Dicate">Dicate's</a>"#;
    for (start, end) in [
        ("You grab ", " hand."),
        ("You reach out and hold ", " hand."),
        ("You gently take hold of ", " hand."),
        ("You clasp ", " hand tenderly."),
    ] {
        let group = state_after(&[&format!("{start}{DICATE}{end}")]).group;
        assert_eq!(group.members().len(), 1, "{start}");
        assert_eq!(group.members()[0].id, "-10070682");
        assert_eq!(
            group.members()[0].text,
            "Dicate",
            "a name, not a possessive"
        );
    }
    // Someone else's hand being taken is not yours: two people, not one.
    let watched =
        r#"<a exist="-1" noun="Oreh">Oreh</a> grabs <a exist="-2" noun="Szan">Szan's</a> hand."#;
    assert!(state_after(&[watched]).group.is_empty());
}

#[test]
fn disbanding_empties_the_group() {
    let group = state_after(&[OREH_JOINS, "You disband your group."]).group;
    assert!(group.is_empty());
    assert_eq!(*group.leader(), Leader::You, "you lead an empty group");
}

mod leadership {
    use super::{Leader, OREH_JOINS, other, state_after};

    /// Someone handing you the lead.
    const ETANAMIR_MAKES_YOU_LEADER: &str = concat!(
        r#"<a exist="-10488845" noun="Etanamir">Etanamir</a> designates you "#,
        "as the new leader of the group.",
    );

    #[test]
    fn being_made_leader_makes_the_leader_you() {
        // "You" is prose, not a link, so the LINE says who. It must not read
        // as unknown, which means "nobody has said" -- and setting the leader
        // to the person who GAVE it away would be wrong.
        let group = state_after(&[OREH_JOINS, ETANAMIR_MAKES_YOU_LEADER]).group;
        assert_eq!(*group.leader(), Leader::You);
        assert_eq!(group.members().len(), 1, "membership is untouched");
    }

    /// One person passing the lead to another.
    const ETANAMIR_TO_ONDREIAN: &str = concat!(
        r#"<a exist="-10488845" noun="Etanamir">Etanamir</a> designates "#,
        r#"<a exist="-10778599" noun="Ondreian">Ondreian</a> as the new leader of the group."#,
    );
    const JOIN_ETANAMIR: &str = r#"You join <a exist="-10488845" noun="Etanamir">Etanamir</a>."#;

    #[test]
    fn a_swap_names_the_new_leader_not_the_old() {
        // The LINKS say who, in order: the old leader, then the new.
        let group = state_after(&[JOIN_ETANAMIR, ETANAMIR_TO_ONDREIAN]).group;
        assert_eq!(
            other(&group).map(|m| m.id.as_str()),
            Some("-10778599"),
            "the second link, not the first"
        );
        let ids: Vec<&str> = group.members().iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["-10488845", "-10778599"], "both are members");
    }

    #[test]
    fn a_swap_in_a_strangers_group_leaves_ours_alone() {
        // Setting the leader on any swap would be wrong: heard in a room where
        // another group passes the lead, that would make a stranger our
        // leader, and the hunt's role would read "follow".
        let group = state_after(&[
            r#"You are leading <a exist="-10467645" noun="Oreh">Oreh</a>."#,
            ETANAMIR_TO_ONDREIAN,
        ])
        .group;
        assert_eq!(*group.leader(), Leader::You);
        let nouns: Vec<&str> = group.members().iter().map(|m| m.noun.as_str()).collect();
        assert_eq!(nouns, ["Oreh"], "nor are the strangers members");
    }

    #[test]
    fn a_swap_naming_our_member_as_the_new_leader_is_ours() {
        // The guard reads either name: a member we hold taking the lead from
        // someone the roster has not named yet.
        let group = state_after(&[
            OREH_JOINS,
            concat!(
                r#"<a exist="-10488845" noun="Etanamir">Etanamir</a> designates "#,
                r#"<a exist="-10467645" noun="Oreh">Oreh</a> as the new leader of the group."#,
            ),
        ])
        .group;
        assert_eq!(other(&group).map(|m| m.noun.as_str()), Some("Oreh"));
    }

    #[test]
    fn giving_leadership_away_names_who_has_it() {
        let group = state_after(&[concat!(
            r#"You designate <a exist="-10778599" noun="Ondreian">Ondreian</a> "#,
            "as the new leader of the group.",
        )])
        .group;
        assert_eq!(other(&group).map(|m| m.noun.as_str()), Some("Ondreian"));
        assert_eq!(group.members().len(), 1, "and a member");
    }
}

mod joining_someone_elses {
    use super::{other, state_after};

    #[test]
    fn being_added_replaces_whatever_was_held() {
        // You are in THEIR group now, and its other members are unknown until
        // the game names them. Keeping the old roster would show members of a
        // group you left.
        let group = state_after(&[
            r#"<a exist="-1" noun="Oreh">Oreh</a> joins your group."#,
            concat!(
                r#"<a exist="-10488845" noun="Etanamir">Etanamir</a> adds you to "#,
                r#"<a exist="-10488845" noun="Etanamir">his</a> group."#,
            ),
        ])
        .group;
        assert_eq!(group.members().len(), 1, "Oreh's group is gone");
        assert_eq!(other(&group).map(|m| m.noun.as_str()), Some("Etanamir"));
    }

    #[test]
    fn you_joining_someone_names_them_leader() {
        let group =
            state_after(&[r#"You join <a exist="-10488845" noun="Etanamir">Etanamir</a>."#]).group;
        assert_eq!(other(&group).map(|m| m.noun.as_str()), Some("Etanamir"));
        assert!(group.contains("-10488845"));
    }

    #[test]
    fn the_possessive_pronoun_is_a_link_and_is_not_a_third_member() {
        // **The distinction the link COUNT makes.** `<X> adds you to <his>
        // group.` is two links and `<X> adds <Y> to <his> group.` is three,
        // and the prose either side of the middle name is identical -- so the
        // count is what tells them apart.
        //
        // In Etanamir's group first: an add counts only when the leader is
        // ours, which the next test pins.
        let group = state_after(&[
            ETANAMIR_JOINED,
            concat!(
                r#"<a exist="-10488845" noun="Etanamir">Etanamir</a> adds "#,
                r#"<a exist="-10974229" noun="Szan">Szan</a> to "#,
                r#"<a exist="-10488845" noun="Etanamir">his</a> group."#,
            ),
        ])
        .group;
        assert_eq!(
            group.members().len(),
            2,
            "Etanamir and Szan, not a third member called `his`"
        );
        assert!(group.contains("-10974229"));
    }

    /// You join Etanamir's group: he is its leader and its one known member.
    const ETANAMIR_JOINED: &str = r#"You join <a exist="-10488845" noun="Etanamir">Etanamir</a>."#;

    #[test]
    fn a_stranger_adding_someone_to_their_own_group_is_not_ours() {
        // A leader adding someone counts only if the leader is in our group:
        // the line reaches everyone in the room, so a leader we are not
        // grouped with adding someone is THEIR news. Adding unconditionally
        // would put strangers on our roster.
        let group = state_after(&[concat!(
            r#"<a exist="-10488845" noun="Etanamir">Etanamir</a> adds "#,
            r#"<a exist="-10974229" noun="Szan">Szan</a> to "#,
            r#"<a exist="-10488845" noun="Etanamir">his</a> group."#,
        )])
        .group;
        assert!(group.is_empty(), "neither of them is in our group");
    }

    #[test]
    fn a_leader_removing_someone_removes_them() {
        let group = state_after(&[
            ETANAMIR_JOINED,
            concat!(
                r#"<a exist="-10488845" noun="Etanamir">Etanamir</a> adds "#,
                r#"<a exist="-10974229" noun="Szan">Szan</a> to "#,
                r#"<a exist="-10488845" noun="Etanamir">his</a> group."#,
            ),
            concat!(
                r#"<a exist="-10488845" noun="Etanamir">Etanamir</a> removes "#,
                r#"<a exist="-10974229" noun="Szan">Szan</a> from the group."#,
            ),
        ])
        .group;
        assert!(!group.contains("-10974229"));
    }
}

#[test]
fn an_unrelated_line_with_a_link_is_not_a_group_event() {
    let group = state_after(&[r#"<a exist="-10467645" noun="Oreh">Oreh</a> waves at you."#]).group;
    assert!(group.is_empty());
}

#[test]
fn the_group_is_forgotten_on_a_reconnect() {
    // Its members are other people, each held by an `exist` id a behavior can
    // target, and they leave while we are gone -- the same reason
    // `room.players` is cleared. Asking the game again with `group` rebuilds
    // it.
    let mut state = state_after(&[OREH_JOINS]);
    assert_eq!(state.group.members().len(), 1, "guard: known first");
    state.invalidate_for_reconnect();
    assert!(state.group.is_empty());
}

mod emptied {
    //! Besides `disband` and a reconnect, the group empties on three more
    //! signals, and the `group` command's roster replaces it.

    use super::{Leader, OREH_JOINS, other, state_after};

    #[test]
    fn the_joined_indicator_going_dark_empties_the_group() {
        // `<indicator id='IconJOINED' visible='n'/>`.
        let group = state_after(&[OREH_JOINS, r#"<indicator id="IconJOINED" visible="n"/>"#]).group;
        assert!(group.is_empty());
        assert_eq!(*group.leader(), Leader::You, "the leader is you again");
    }

    #[test]
    fn the_indicator_lighting_up_changes_nothing() {
        let group = state_after(&[OREH_JOINS, r#"<indicator id="IconJOINED" visible="y"/>"#]).group;
        assert_eq!(group.members().len(), 1);
    }

    #[test]
    fn not_being_in_a_group_empties_it() {
        // `^You are not currently in a group`.
        let group = state_after(&[OREH_JOINS, "You are not currently in a group."]).group;
        assert!(group.is_empty());
    }

    #[test]
    fn a_player_saying_it_is_not_the_game_saying_it() {
        // The pattern is anchored at the start of the line.
        let group = state_after(&[
            OREH_JOINS,
            r#"<a exist="-5" noun="Bob">Bob</a> says, "You are not currently in a group.""#,
        ])
        .group;
        assert_eq!(group.members().len(), 1);
    }

    #[test]
    fn the_group_roster_replaces_the_members() {
        // The roster is a complete list, so Oreh -- held from before and not named -- has gone.
        let group = state_after(&[
            OREH_JOINS,
            concat!(
                r#"You are grouped with <a exist="-10488845" noun="Etanamir">Etanamir</a>, "#,
                r#"<a exist="-10974229" noun="Szan">Szan</a>."#,
            ),
        ])
        .group;
        let nouns: Vec<&str> = group.members().iter().map(|m| m.noun.as_str()).collect();
        assert_eq!(nouns, ["Etanamir", "Szan"]);
        assert_eq!(
            other(&group).map(|m| m.noun.as_str()),
            Some("Etanamir"),
            "`grouped with` names the leader first"
        );
    }

    #[test]
    fn leading_the_roster_makes_the_leader_you() {
        let group = state_after(&[concat!(
            r#"You are leading <a exist="-10467645" noun="Oreh">Oreh</a>, "#,
            r#"<a exist="-10974229" noun="Szan">Szan</a>."#,
        )])
        .group;
        assert_eq!(group.members().len(), 2);
        assert_eq!(*group.leader(), Leader::You, "you, which is not a link");
    }
}

/// Leading is a status, as the game's indicators are: unknown until a line
/// says who leads -- someone joining says only that they joined -- on while
/// you lead someone, off once someone else leads or the group empties.
mod leader_status {
    use super::{OREH_JOINS, state_after};

    const ETANAMIR_LEADS: &str = r#"You join <a exist="-10488845" noun="Etanamir">Etanamir</a>."#;
    const MADE_LEADER: &str = concat!(
        r#"<a exist="-10488845" noun="Etanamir">Etanamir</a> designates you "#,
        "as the new leader of the group.",
    );

    #[test]
    fn leading_someone_is_the_leader_status() {
        assert!(
            !state_after(&[]).status.is_known("leader"),
            "nobody has said"
        );
        assert!(
            !state_after(&[OREH_JOINS]).status.is_known("leader"),
            "a join says nothing of who leads"
        );
        let leading = state_after(&[OREH_JOINS, MADE_LEADER]);
        assert_eq!(leading.status.known().leader(), Some(true));
        let led = state_after(&[ETANAMIR_LEADS]);
        assert_eq!(led.status.known().leader(), Some(false));
        let disbanded = state_after(&[OREH_JOINS, MADE_LEADER, "You disband your group."]);
        assert_eq!(
            disbanded.status.known().leader(),
            Some(false),
            "leading nobody is no group"
        );
        let emptied = state_after(&[
            OREH_JOINS,
            MADE_LEADER,
            r#"<indicator id="IconJOINED" visible="n"/>"#,
        ]);
        assert_eq!(emptied.status.known().leader(), Some(false));
    }
}
