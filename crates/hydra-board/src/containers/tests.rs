use super::*;

const SATCHEL: &str = "a shaggy dark grey wolf fur satchel";
const OLD: &str = "a scuffed leather satchel";

/// A label is the character's own over a shared one, and a blank label is
/// no label.
#[test]
fn a_characters_own_label_is_used_over_a_shared_one() {
    let mut shared = SharedLabels::default();
    assert!(shared.set(SATCHEL.to_owned(), Some("Satchel".to_owned())));
    assert!(shared.set(OLD.to_owned(), Some("Old".to_owned())));
    let mut mine = Containers::default();
    assert!(mine.apply(Change::Label(SATCHEL.to_owned(), Some("Fur".to_owned()))));
    assert_eq!(mine.label(SATCHEL, &shared), Some("Fur"));
    assert_eq!(mine.label(OLD, &shared), Some("Old"));
    assert!(mine.apply(Change::Label(SATCHEL.to_owned(), Some("  ".to_owned()))));
    assert_eq!(mine.label(SATCHEL, &shared), Some("Satchel"));
}

/// Hidden and folded are each the container's own, by full name, and a
/// change that changes nothing says so.
#[test]
fn hiding_and_folding_go_by_full_name() {
    let mut mine = Containers::default();
    assert!(mine.apply(Change::Hide(OLD.to_owned())));
    assert!(!mine.apply(Change::Hide(OLD.to_owned())));
    assert!(mine.apply(Change::Fold(SATCHEL.to_owned(), true)));
    assert!(mine.hidden.contains(OLD) && !mine.hidden.contains(SATCHEL));
    assert!(mine.folded.contains(SATCHEL));
    assert!(mine.apply(Change::Unhide(OLD.to_owned())));
    assert!(mine.apply(Change::Fold(SATCHEL.to_owned(), false)));
    assert_eq!(mine, Containers::default());
}

/// A move swaps a container with its neighbour among those shown, and that
/// becomes the order; the first moved up, or the last down, stays.
#[test]
fn a_move_swaps_with_the_neighbour_shown() {
    let shown = || vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
    let mut mine = Containers::default();
    mine.apply(Change::Move {
        name: "c".to_owned(),
        shown: shown(),
        up: true,
    });
    assert_eq!(mine.order, ["a", "c", "b"]);
    mine.apply(Change::Move {
        name: "a".to_owned(),
        shown: mine.order.clone(),
        up: true,
    });
    assert_eq!(mine.order, ["a", "c", "b"]);
    mine.apply(Change::Move {
        name: "b".to_owned(),
        shown: mine.order.clone(),
        up: false,
    });
    assert_eq!(mine.order, ["a", "c", "b"]);
}

/// What is saved reads back, and a file of another version reads as the
/// defaults; show-on-look is on when the file does not say.
#[test]
fn saved_choices_read_back() {
    let dir = std::env::temp_dir().join(format!("hydra-containers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut mine = Containers::default();
    mine.apply(Change::Layout(Layout::Tabs));
    mine.apply(Change::ShowOnLook(false));
    mine.apply(Change::Label(
        SATCHEL.to_owned(),
        Some("Satchel".to_owned()),
    ));
    mine.save(&dir, Some("GS3"), "Ashryn").unwrap();
    assert!(dir.join("gs3_ashryn.containers.json").exists());
    assert_eq!(Containers::load(&dir, Some("GS3"), "Ashryn"), mine);

    let bare: Containers = serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert!(bare.show_on_look);
    assert_eq!(bare.layout, Layout::List);
    let other = file(&dir, Some("GS3"), "Other");
    std::fs::write(&other, r#"{"version":99,"layout":"tabs"}"#).unwrap();
    assert_eq!(Containers::read(&other), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Shared labels save beside the layouts and read back.
#[test]
fn shared_labels_read_back() {
    let dir = std::env::temp_dir().join(format!("hydra-shared-labels-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut shared = SharedLabels::default();
    shared.set(SATCHEL.to_owned(), Some("Satchel".to_owned()));
    shared.save(&dir).unwrap();
    assert_eq!(SharedLabels::load(&dir), shared);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The game's containers, as the parser reads them into a state: each
/// declared with its title, holding one thing.
fn opened(titles: &[(&str, &str)]) -> hydra_model::GameState {
    let mut parser = hydra_protocol::Parser::new();
    let mut state = hydra_model::GameState::default();
    for (id, title) in titles {
        for line in [
            format!("<container id='{id}' title=\"{title}\" target='#{id}'/>"),
            format!("<inv id='{id}'> a <a exist=\"{id}0\" noun=\"gem\">gem</a></inv>"),
        ] {
            for frame in parser.parse_line(&line) {
                state.apply(&frame);
            }
        }
    }
    state
}

/// The same thing sent again into the container `id`, as a look in it is.
fn look_in(state: &mut hydra_model::GameState, id: &str) {
    let mut parser = hydra_protocol::Parser::new();
    for frame in parser.parse_line(&format!("<clearContainer id=\"{id}\"/>")) {
        state.apply(&frame);
    }
}

/// Labels are used, two shown alike are numbered, and those moved to the
/// top come first.
#[test]
fn containers_are_labelled_numbered_and_ordered() {
    let state = opened(&[("1", "Satchel"), ("2", "Pouch"), ("3", "Bag")]);
    let mut mine = Containers::default();
    mine.apply(Change::Label("Bag".to_owned(), Some("Satchel".to_owned())));
    mine.order = vec!["Pouch".to_owned()];
    let (shown, _) = mine.arrange("Ordered", &state, &SharedLabels::default());
    let names: Vec<&str> = shown.iter().map(|each| each.shown.as_str()).collect();
    assert_eq!(names, ["Pouch", "Satchel", "Satchel 2"]);
}

/// A hidden container stays hidden until the game sends it anew; then, with
/// show-on-look on, it is shown and named to unhide.
#[test]
fn a_hidden_container_comes_back_when_looked_in() {
    let mut state = opened(&[("1", "Satchel"), ("2", "Pouch")]);
    let mut mine = Containers::default();
    mine.apply(Change::Hide("Pouch".to_owned()));
    let (shown, unhide) = mine.arrange("Looker", &state, &SharedLabels::default());
    assert_eq!(shown.len(), 1);
    assert!(unhide.is_empty());
    look_in(&mut state, "2");
    let (shown, unhide) = mine.arrange("Looker", &state, &SharedLabels::default());
    assert_eq!(shown.len(), 2);
    assert_eq!(unhide, ["Pouch"]);

    let mut kept = Containers::default();
    kept.apply(Change::ShowOnLook(false));
    kept.apply(Change::Hide("Pouch".to_owned()));
    let _ = kept.arrange("Keeper", &state, &SharedLabels::default());
    look_in(&mut state, "2");
    let (shown, unhide) = kept.arrange("Keeper", &state, &SharedLabels::default());
    assert_eq!(shown.len(), 1);
    assert!(unhide.is_empty());
}
