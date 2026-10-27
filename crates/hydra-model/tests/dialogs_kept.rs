//! The game's dialogs that nothing else reads, kept for a viewer
//! (`hydra_model::state::dialogs`), from real traffic: the Betrayer panel
//! and the combat panel. The claimed ones are not kept twice.

use hydra_model::GameState;
use hydra_model::state::dialogs::{MAX_DIALOGS, MAX_PARTS, Part};
use hydra_protocol::Parser;

fn read(markup: &str) -> GameState {
    let mut state = GameState::default();
    for frame in Parser::new().push_bytes(markup.as_bytes()) {
        state.apply(&frame);
    }
    state
}

/// The Betrayer panel's blood points and items, as the event sent them.
#[test]
fn the_betrayer_panel_is_kept() {
    let state = read(include_str!("fixtures/arch_kill.xml"));
    let panel = state.dialogs.get("BetrayerPanel").expect("the panel");
    assert!(panel.open);
    let labels: Vec<(&str, &Part)> = panel
        .parts
        .iter()
        .map(|(id, part)| (id.as_str(), part))
        .collect();
    assert!(
        matches!(
            labels.first(),
            Some(&("lblBPs", Part::Label { text, .. })) if text == "Blood Points: 1"
        ),
        "{labels:?}"
    );
    assert!(
        labels.iter().any(|(id, part)| *id == "lblitem1"
            && matches!(part, Part::Label { text, .. } if text.contains("dwarf skin backpack"))),
        "{labels:?}"
    );
}

/// The combat panel keeps its title and its buttons with their commands;
/// the vitals, experience and effects are read elsewhere and not kept.
#[test]
fn the_combat_panel_is_kept_and_the_claimed_ones_are_not() {
    let state = read(concat!(
        include_str!("../../hydra-protocol/tests/fixtures/m2_model.xml"),
        include_str!("../../hydra-protocol/tests/fixtures/vitals.xml"),
    ));
    let combat = state.dialogs.get("combat").expect("the combat panel");
    assert_eq!(combat.title.as_deref(), Some("Combat"));
    let unsheathe = combat
        .parts
        .iter()
        .find(|(id, _)| id == "unsheathe")
        .map(|(_, part)| part);
    let Some(Part::Widget { kind, attrs }) = unsheathe else {
        panic!("the unsheathe button: {:?}", combat.parts);
    };
    assert_eq!(kind, "image");
    assert!(
        attrs
            .iter()
            .any(|(k, v)| k == "cmd" && v == "_ready weapon")
    );
    for claimed in ["minivitals", "expr", "encum", "stance", "Buffs"] {
        assert!(state.dialogs.get(claimed).is_none(), "{claimed} kept twice");
    }
}

/// A label again replaces its part; a clear empties the dialog; a close
/// leaves what it held; the aim timer is an end time until it is `0`.
#[test]
fn a_dialog_changes_as_the_game_says() {
    let mut state = read(concat!(
        "<openDialog type='dynamic' id='Event' title='Event'></openDialog>",
        "<dialogData id='Event'><label id='a' value='one'/><label id='b' value='two'/></dialogData>",
        "<dialogData id='Event'><label id='a' value='three'/></dialogData>\n",
    ));
    let parts = |state: &GameState| {
        state.dialogs.get("Event").map(|dialog| {
            dialog
                .parts
                .iter()
                .map(|(id, part)| match part {
                    Part::Label { text, .. } => format!("{id}={text}"),
                    other => format!("{id}:{other:?}"),
                })
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(parts(&state), Some(vec!["a=three".into(), "b=two".into()]));
    for frame in Parser::new().push_bytes(
        b"<dialogData id='Event' clear='t'></dialogData><closeDialog id='Event'/>\n\
          <dialogData id='AimTimerDialog'><timer id='aimTimer' value='1790045900'/></dialogData>\n",
    ) {
        state.apply(&frame);
    }
    let event = state.dialogs.get("Event").expect("kept when closed");
    assert!(!event.open);
    assert!(event.parts.is_empty(), "cleared");
    assert_eq!(state.dialogs.aim_ends, Some(1_790_045_900));
    assert!(
        state.dialogs.get("AimTimerDialog").is_none(),
        "read, not kept"
    );
    for frame in Parser::new().push_bytes(b"<timer id='aimTimer' value='0'/>\n") {
        state.apply(&frame);
    }
    assert_eq!(state.dialogs.aim_ends, None);
}

/// Past the bound, the dialog changed longest ago goes first.
#[test]
fn the_dialogs_kept_are_bounded() {
    use std::fmt::Write;
    let mut markup = String::new();
    for n in 0..=MAX_DIALOGS {
        let _ = writeln!(
            markup,
            "<dialogData id='d{n}'><label id='x' value='{n}'/></dialogData>"
        );
    }
    let state = read(&markup);
    assert_eq!(state.dialogs.iter().count(), MAX_DIALOGS);
    assert!(state.dialogs.get("d0").is_none());
    assert!(state.dialogs.get(&format!("d{MAX_DIALOGS}")).is_some());
}

/// Past its bound a dialog takes no new part, and a part it has is still
/// changed in place.
#[test]
fn a_dialogs_parts_are_bounded_and_the_ones_kept_still_change() {
    use std::fmt::Write;
    let mut markup = String::from("<dialogData id='wide'>");
    for n in 0..MAX_PARTS + 5 {
        let _ = write!(markup, "<label id='p{n}' value='{n}'/>");
    }
    markup.push_str(
        "</dialogData>\n<dialogData id='wide'><label id='p0' value='changed'/></dialogData>\n",
    );
    let state = read(&markup);
    let wide = state.dialogs.get("wide").expect("kept");
    assert_eq!(wide.parts.len(), MAX_PARTS);
    assert!(
        !wide
            .parts
            .iter()
            .any(|(id, _)| *id == format!("p{MAX_PARTS}")),
        "the one past the bound is not taken"
    );
    assert!(
        matches!(
            wide.parts.first(),
            Some((id, Part::Label { text, .. })) if id == "p0" && text == "changed"
        ),
        "full, and its first part still follows the game"
    );
}
/// A quick bar is kept as a dialog of links, each its words and command, and
/// the bar the game switches to is remembered. The links are the game's own
/// `quick-simu` bar, as it sent it.
#[test]
fn a_quick_bar_is_kept_and_the_switch_remembered() {
    let state = read(concat!(
        "<openDialog id='quick-simu' location='quickBar' title='information'>",
        "<dialogData id='quick-simu' clear='true'>",
        "<link id='1' value='policy' cmd='policy' echo='policy'/><sep/>",
        "<link id='2' value='news' cmd='url:/gs4/news.asp'/>",
        "</dialogData></openDialog>\n",
        "<switchQuickBar id=\"quick-simu\"/>\n",
    ));
    let bar = state.dialogs.get("quick-simu").expect("the bar");
    assert_eq!(bar.title.as_deref(), Some("information"));
    let links: Vec<(&str, &str)> = bar
        .parts
        .iter()
        .filter_map(|(_, part)| match part {
            Part::Widget { kind, attrs } if kind == "link" => {
                let get = |name: &str| {
                    attrs
                        .iter()
                        .find(|(key, _)| key == name)
                        .map_or("", |(_, value)| value.as_str())
                };
                Some((get("value"), get("cmd")))
            }
            _ => None,
        })
        .collect();
    assert_eq!(links, [("policy", "policy"), ("news", "url:/gs4/news.asp")]);
    assert_eq!(state.dialogs.quick_bar.as_deref(), Some("quick-simu"));
}

/// A script's quick bar, as foreach.lic opens it: its place, every part
/// in order -- labels, separators, links -- and closed when it is done.
#[test]
fn a_scripts_quick_bar_is_kept_with_its_place() {
    let bar = "<openDialog id=\"quick-foreach-1\" location=\"quickBar\" title=\"foreach\"><dialogData id=\"quick-foreach-1\" clear=\"true\"><label id=\"foreachLabel-1\" value=\"Foreach: \"/><label id=\"foreachStatusLabel-1\" value=\"Running\"/><sep/><link id=\"foreachKill-1\" value=\"stop\" cmd=\";kill foreach\"/><sep/><link id=\"foreachPauseResume-1\" value=\"pause\" cmd=\";pause foreach\"/><sep/><sep id=\"foreachItemData-1\" value=\"[1/3] (33%) #123 &quot;a gold ring&quot; (jewelry)\"/></dialogData></openDialog><switchQuickBar id=\"quick-foreach-1\" />\n";
    let state = read(bar);
    let dialog = state.dialogs.get("quick-foreach-1").expect("the bar");
    assert!(dialog.open);
    assert_eq!(dialog.location(), Some("quickBar"));
    assert_eq!(dialog.title.as_deref(), Some("foreach"));
    assert_eq!(state.dialogs.quick_bar.as_deref(), Some("quick-foreach-1"));
    let kinds: Vec<String> = dialog
        .parts
        .iter()
        .map(|(id, part)| match part {
            Part::Label { text, .. } => format!("label {text}"),
            Part::Widget { kind, .. } => format!("{kind} {id}"),
            Part::Bar { .. } => "bar".to_owned(),
        })
        .collect();
    assert!(kinds.contains(&"label Running".to_owned()), "{kinds:?}");
    assert!(
        kinds.contains(&"link foreachKill-1".to_owned()),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&"sep foreachItemData-1".to_owned()),
        "{kinds:?}"
    );
    let seps = dialog
        .parts
        .iter()
        .filter(|(_, part)| matches!(part, Part::Widget { kind, .. } if kind == "sep"))
        .count();
    assert_eq!(
        seps, 4,
        "every separator, the three without an id among them"
    );
    // Sent again, cleared first: the same parts, not twice as many.
    let again = read(&format!("{bar}{bar}"));
    let twice = again.dialogs.get("quick-foreach-1").expect("the bar");
    assert_eq!(twice.parts.len(), dialog.parts.len());
    let state = read(&format!("{bar}<closeDialog id=\"quick-foreach-1\" />\n"));
    assert!(!state.dialogs.get("quick-foreach-1").expect("kept").open);
}
