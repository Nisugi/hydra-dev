use super::*;

fn vital(cmp: Cmp, value: u32) -> Condition {
    Condition::Vital {
        vital: VitalKind::Health,
        cmp,
        value,
        unit: VitalUnit::Percent,
    }
}

fn holding(when: Condition) -> ButtonState {
    ButtonState {
        when,
        style: Style::default(),
        countdown: hydra_ui::hotbar::Countdowns::default(),
        command: None,
    }
}

#[test]
fn a_condition_is_said_as_a_sentence() {
    assert_eq!(condition(&Condition::RtActive), "in roundtime");
    assert_eq!(condition(&vital(Cmp::Lt, 50)), "health below 50%");
    assert_eq!(
        condition(&Condition::Not {
            condition: Box::new(Condition::Indicator {
                id: "hidden".to_owned(),
                active: true,
            }),
        }),
        "not hidden"
    );
    assert_eq!(
        condition(&Condition::Not {
            condition: Box::new(Condition::SpellAffordable { number: 909 }),
        }),
        "909 Tremors is not affordable"
    );
    assert_eq!(
        condition(&Condition::Any {
            conditions: vec![Condition::RtActive, Condition::CtActive],
        }),
        "in roundtime or in casttime"
    );
    assert_eq!(
        condition(&Condition::All {
            conditions: vec![Condition::RtActive],
        }),
        "in roundtime"
    );
}

#[test]
fn a_state_is_said_with_its_look() {
    let dim = ButtonState {
        when: Condition::RtActive,
        style: Style {
            dim: true,
            label: Some("Wait".to_owned()),
            ..Style::default()
        },
        countdown: Some(Countdown::Roundtime).into(),
        command: Some("stance defensive".to_owned()),
    };
    assert_eq!(
        state(&dim),
        "While in roundtime: dimmed, reads \u{201c}Wait\u{201d}, counts down roundtime, sends \
         \u{201c}stance defensive\u{201d}."
    );
    assert_eq!(
        look(
            &Style::default(),
            &hydra_ui::hotbar::Countdowns::default(),
            None
        ),
        "plain"
    );
}

#[test]
fn a_spells_command_suggests_what_it_needs() {
    let names: Vec<String> = suggested("incant 909", &[])
        .into_iter()
        .map(|offered| offered.name)
        .collect();
    assert_eq!(
        names,
        [
            "Dim when 909 Tremors can't be afforded",
            "Dim during casttime",
            "Count down Tremors while it is up",
        ]
    );
    // One the button has already is not suggested again.
    let has = [holding(Condition::CtActive)];
    assert_eq!(suggested("prep 909", &has).len(), 2);
    let hide: Vec<String> = suggested("hide", &[])
        .into_iter()
        .map(|offered| offered.name)
        .collect();
    assert_eq!(hide, ["Light up while hidden", "Dim during roundtime"]);
    assert_eq!(
        suggested("stance defensive", &[])[0].name,
        "Light up while in stance defensive"
    );
    assert!(suggested("look", &[]).is_empty());
}

#[test]
fn the_add_menu_offers_its_states_for_the_command() {
    let offered = offered("incant 909");
    assert!(offered.iter().any(|one| one.name == "Dim during roundtime"));
    let afford = offered
        .iter()
        .find(|one| one.name.starts_with("Dim when a spell"))
        .unwrap();
    assert_eq!(afford.state.when, not_affordable(909));
}

#[test]
fn a_state_below_one_that_always_holds_with_it_never_wins() {
    // Health below 50% above below 25%: the second never wins.
    let states = [holding(vital(Cmp::Lt, 50)), holding(vital(Cmp::Lt, 25))];
    assert_eq!(shadowed(&states), [None, Some(0)]);
    // The narrow one first: both can win.
    let states = [holding(vital(Cmp::Lt, 25)), holding(vital(Cmp::Lt, 50))];
    assert_eq!(shadowed(&states), [None, None]);
    // `< 50` above `<= 49`, on whole numbers: the same.
    let states = [holding(vital(Cmp::Lt, 50)), holding(vital(Cmp::Le, 49))];
    assert_eq!(shadowed(&states), [None, Some(0)]);
    // The same test twice, and a test below `always`.
    let states = [
        holding(Condition::RtActive),
        holding(Condition::RtActive),
        holding(Condition::All {
            conditions: Vec::new(),
        }),
        holding(Condition::CtActive),
    ];
    assert_eq!(shadowed(&states), [None, Some(0), None, Some(2)]);
    // An injury of 1 or worse above 3 or worse.
    let injury = |level| Condition::Injury {
        area: "head".to_owned(),
        cmp: Cmp::Ge,
        level,
    };
    let states = [holding(injury(1)), holding(injury(3))];
    assert_eq!(shadowed(&states), [None, Some(0)]);
}
