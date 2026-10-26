//! The sorter over real container looks, as the story finishes them.
//!
//! `hydra-protocol/tests/fixtures/container_looks.xml` is five looks from
//! the author's play, each with the prompt after it: a mahogany box (line
//! 1), a plumille cloak (3), a dwarf skin backpack (5), a shop's wooden shelf
//! (7) and the herb kit (9); `container_look_long_names.xml` is the cloak
//! again, its things described past their names. Each goes through the parser and the story, so the
//! sorter sees the runs the story would place: the `<container>` and `<inv>`
//! preamble stays out of the story, and the look's links reach it with their
//! nouns. The `<inv>` lines are kept in a [`Listed`], as the story keeps
//! them. The types asserted are the item data's answers.
#![expect(
    clippy::expect_used,
    reason = "the helpers fail the test on a look that is not there, as a test does"
)]

use hydra_protocol::Parser;
use hydra_protocol::frame::Frame;
use hydra_session::Event;
use hydra_ui::sorter::{Listed, MAX_SORTED_RUNS, is_container_look};
use hydra_ui::story::Shown;
use hydra_ui::{RunLink, Story, StyledRun};

const WIRE: &str = include_str!("../../hydra-protocol/tests/fixtures/container_looks.xml");
const LONG_NAMES: &str =
    include_str!("../../hydra-protocol/tests/fixtures/container_look_long_names.xml");

/// The last game line the story places from `wire`, and what its `<inv>`
/// lines said.
fn heard(wire: &str) -> Option<(Vec<StyledRun>, Listed)> {
    let mut story = Story::default();
    let mut listed = Listed::default();
    let mut parser = Parser::new();
    for frame in parser.push_bytes(format!("{wire}\n").as_bytes()) {
        if let Frame::Prompt { text, .. } = &frame {
            story.hear(&Event::Prompt(text.clone()));
        }
        listed.hear(&frame);
        story.hear(&Event::Frame(Box::new(frame)));
    }
    let line = story
        .lines
        .iter()
        .rev()
        .find_map(|(_, shown)| match shown {
            Shown::Game(runs) if hydra_ui::story::visible(runs) => Some(runs.clone()),
            _ => None,
        })?;
    Some((line, listed))
}

/// The last game line the story places from `wire`.
fn finished(wire: &str) -> Option<Vec<StyledRun>> {
    heard(wire).map(|(line, _)| line)
}

/// `line` sorted with nothing listed: named as the look names them.
fn sort(line: &[StyledRun], width: Option<u16>) -> Option<Vec<Vec<StyledRun>>> {
    hydra_ui::sorter::sort(line, width, Some(&Listed::default()))
}

/// Fixture line `index`'s look, counting from 0.
fn look(index: usize) -> Option<Vec<StyledRun>> {
    finished(WIRE.lines().nth(index)?)
}

fn text(runs: &[StyledRun]) -> String {
    runs.iter().map(|run| run.text.as_str()).collect()
}

fn texts(lines: &[Vec<StyledRun>]) -> Vec<String> {
    lines.iter().map(|line| text(line)).collect()
}

/// Fixture line `index`'s look, sorted as a list.
fn sorted(index: usize) -> Vec<String> {
    let look = look(index).expect("a look");
    texts(&sort(&look, None).expect("sorted"))
}

#[test]
fn a_box_files_each_item_under_its_type() {
    let look = look(0).expect("the box");
    let lines = sort(&look, None).expect("sorted");
    assert_eq!(
        texts(&lines),
        [
            "In the mahogany box:",
            "valuable (1): a bright gold ingot.",
            "other (1): some silver coins.",
            "wand (1): a smooth amber wand.",
            "gem (3): a pinch of electrum dust, a piece of brown jade, a tar black tourmaline.",
            "lockpick (1): a steel lockpick.",
        ]
    );
    // The label is bold, as the game's own; the items are not.
    assert_eq!(lines[4][0].text, "gem (3):");
    assert!(lines[4][0].bold);
    assert!(lines[4][1..].iter().all(|run| !run.bold));
}

#[test]
fn sorted_items_keep_their_links() {
    let lines = sort(&look(0).expect("the box"), None).expect("sorted");
    let linked = |line: &[StyledRun]| {
        line.iter()
            .filter(|run| matches!(run.link, Some(RunLink::Object { .. })))
            .count()
    };
    assert_eq!(linked(&lines[0]), 1, "the header keeps its container");
    assert_eq!(linked(&lines[4]), 3, "each gem keeps its link");
}

#[test]
fn duplicates_collapse_to_a_count_in_last_word_order() {
    assert_eq!(
        sorted(2),
        [
            "In the plumille cloak:",
            "other (8): a slender wooden rod (2), a material swatch (5), a strand of veniom thread.",
            "magic (1): a small statue.",
        ]
    );
}

#[test]
fn an_item_of_two_types_is_filed_under_both_joined() {
    assert_eq!(
        sorted(4),
        [
            "In the dwarf skin backpack:",
            "other (1): a tumbler of black cherry whiskey.",
            "uncommon (3): a nacreous disir feather (2), a stygian valravn quill.",
            "gem (1): a carved basalt teardrop.",
            "magic (1): a shimmering green orb.",
            "armor,uncommon (1): a scratched spiked vultite greathelm.",
            "jewelry (1): an alexandrite inset mithril circlet.",
        ]
    );
}

#[test]
fn a_surface_sorts_and_an_items_own_text_stays_with_it() {
    let lines = sorted(6);
    assert_eq!(lines[0], "On the wooden shelf:");
    assert!(
        lines.iter().any(|line| line
            .contains("smooth turquoise leather journal embossed with a peacock feather")),
        "the journal keeps what follows its link: {lines:?}"
    );
    // Nothing is lost: the labels count all sixteen things on the shelf.
    let counted: usize = lines[1..]
        .iter()
        .filter_map(|line| {
            line.split_once(" (")?
                .1
                .split_once(')')?
                .0
                .parse::<usize>()
                .ok()
        })
        .sum();
    assert_eq!(counted, 16, "{lines:?}");
}

/// A specialized container goes on past its list about what it holds in
/// its own way -- a survivalist's kit, its doses and tinctures, each herb
/// linked. Its items are sorted; the rest of its look follows the list on
/// a line of its own, links kept, as the game's own sorted view puts it.
#[test]
fn the_herb_kit_sorts_its_items_and_keeps_its_herbs_after() {
    let kit = look(8).expect("the kit");
    assert!(is_container_look(&text(&kit)));
    let sorted = sort(&kit, None).expect("sorted");
    let lines = texts(&sorted);
    let last = lines.last().expect("a line");
    assert!(last.starts_with("  The kit contains DOSEs"), "{lines:#?}");
    assert!(last.contains("wolifrew (143)"), "{lines:#?}");
    assert!(
        lines[..lines.len() - 1]
            .iter()
            .all(|line| !line.contains("wolifrew")),
        "no herb filed as an item: {lines:#?}"
    );
    let herb_linked = sorted
        .last()
        .expect("a line")
        .iter()
        .any(|run| run.text == "wolifrew" && run.link.is_some());
    assert!(herb_linked, "the herbs keep their links");
}

/// A sentence after the list is not the last item's own text: it follows
/// the sorted list on its own line.
#[test]
fn a_sentence_after_the_list_follows_it() {
    let line = finished(
        "In the <a exist=\"1\" noun=\"box\">box</a> you see a \
         <a exist=\"2\" noun=\"rod\">slender wooden rod</a>.  It glows.",
    )
    .expect("a line");
    let lines = texts(&sort(&line, None).expect("sorted"));
    assert_eq!(
        lines.last().map(String::as_str),
        Some("  It glows."),
        "{lines:#?}"
    );
    assert!(lines.iter().any(|line| line.contains("slender wooden rod")));
}

/// A room's container has a negative id; the line is sorted all the same.
/// Its container XML first stays out of the story, and a look the game sent
/// without it is sorted alike.
#[test]
fn a_room_container_and_a_bare_look_sort() {
    let bench = "<container id='-49715' title='Benches' target='#-49715' location='right'/>\
                 <clearContainer id=\"-49715\"/><inv id='-49715'>On the \
                 <a exist=\"-49715\" noun=\"benches\">benches</a>:</inv>";
    let look = "On the <a exist=\"-49715\" noun=\"benches\">wide stone benches</a> you see \
                <a exist=\"688512006\" noun=\"clove\">some sovyn clove</a>.";
    for wire in [format!("{bench}{look}"), look.to_owned()] {
        let line = finished(&wire).expect("a line");
        let lines = texts(&sort(&line, None).expect("sorted"));
        assert_eq!(lines[0], "On the wide stone benches:", "{wire}");
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[1].ends_with("some sovyn clove."), "{lines:?}");
    }
}

#[test]
fn non_looks_pass_through() {
    for wire in [
        "You pick up a rock.",
        "On the <a exist=\"1\" noun=\"table\">table</a> In the corner you see a thing.",
        "In the <a exist=\"5\" noun=\"counter\">counter</a> you see a \
         <a exist=\"6\" noun=\"rock\">rock</a>. On the \
         <a exist=\"5\" noun=\"counter\">counter</a> you see a \
         <a exist=\"7\" noun=\"rock\">rock</a>.",
        "In the <a exist=\"9\" noun=\"pouch\">pouch</a> you see nothing.",
    ] {
        let line = finished(wire).expect("a line");
        assert_eq!(sort(&line, None), None, "{wire}");
    }
}

#[test]
fn a_look_already_sorted_passes_through() {
    let look = look(0).expect("the box");
    for line in sort(&look, None).expect("sorted") {
        assert_eq!(sort(&line, None), None, "{}", text(&line));
    }
}

/// With a width, each type's label is a line of its own and its items sit
/// under it in columns of the fixed-width font that fit the width.
#[test]
fn a_width_lays_the_items_out_in_columns() {
    let look = look(6).expect("the shelf");
    let lines = sort(&look, Some(160)).expect("sorted");
    let shown = texts(&lines);
    assert_eq!(shown[0], "On the wooden shelf:");
    for line in &lines[1..] {
        let said = text(line);
        if said.starts_with("    ") {
            assert!(line.iter().all(|run| run.monospace), "{said}");
            assert!(said.trim_end().chars().count() <= 160, "{said}");
        }
    }
    let rows = shown.iter().filter(|line| line.starts_with("    ")).count();
    let items = shown
        .iter()
        .filter(|line| line.starts_with("    "))
        .map(|line| {
            line.split("  ")
                .filter(|cell| !cell.trim().is_empty())
                .count()
        })
        .sum::<usize>();
    assert!(items > rows, "more than one column somewhere: {shown:?}");
    assert!(
        shown.iter().any(String::is_empty),
        "a blank line after a type"
    );
}

/// Past [`MAX_SORTED_RUNS`] the look is shown as it came; a shorter one of
/// the same shape sorts, so the bound is what decided.
#[test]
fn a_look_too_long_to_sort_is_shown_as_it_came() {
    let wire = |items: usize| {
        let mut line = String::from("In the <a exist=\"1\" noun=\"locker\">locker</a> you see ");
        for index in 0..items {
            let separator = match index {
                0 => "a ",
                last if last + 1 == items => " and a ",
                _ => ", a ",
            };
            line.push_str(separator);
            line.push_str("<a exist=\"2\" noun=\"rock\">rock</a>");
        }
        line.push('.');
        line
    };
    let short = finished(&wire(100)).expect("a line");
    assert_eq!(
        texts(&sort(&short, None).expect("sorted"))[1],
        "other (100): a rock (100)."
    );
    let long = finished(&wire(600)).expect("a line");
    assert!(long.len() > MAX_SORTED_RUNS, "{}", long.len());
    assert_eq!(sort(&long, None), None);
}

/// The look names each thing short; the `<inv>` lines before it say what
/// follows each name. The sorted list keeps it, orders by its last word,
/// and each thing still links to itself.
#[test]
fn what_follows_a_name_in_the_listing_is_kept() {
    let (line, listed) = heard(LONG_NAMES).expect("the cloak");
    let sorted = hydra_ui::sorter::sort(&line, None, Some(&listed)).expect("sorted");
    let lines = texts(&sorted);
    assert_eq!(lines[0], "In the plumille cloak:");
    let jewelry = "jewelry (4): a pair of heavy pewter earrings with a cluster of striated \
                   black and grey jasper accents, a chiseled emerald barrette, a hammered \
                   sterling silver ring inlaid with a trio of aquamarine cabochons, an \
                   opulent ironwood ring inscribed with sigils.";
    assert!(lines.iter().any(|said| said == jewelry), "{lines:?}");
    assert!(
        lines
            .iter()
            .any(|said| said == "other (7): a wrapped swaddling cloth (7)."),
        "{lines:?}"
    );
    // Long names off: each thing by its name alone.
    let short = texts(&hydra_ui::sorter::sort(&line, None, None).expect("sorted"));
    assert!(
        short.iter().any(|said| said
            == "jewelry (4): chiseled emerald barrette, pair of heavy pewter earrings, \
                opulent ironwood ring, hammered sterling silver ring."),
        "{short:?}"
    );
    let earrings = sorted
        .iter()
        .flatten()
        .find(|run| run.text == "pair of heavy pewter earrings")
        .expect("the earrings' link");
    assert!(matches!(&earrings.link, Some(RunLink::Object { exist, .. }) if exist == "712236209"));
}
