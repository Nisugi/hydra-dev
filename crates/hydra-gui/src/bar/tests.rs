//! The bar's own tests: its words, its fill, its frame, its text.

use egui::Rect;

use super::overlay::nine_slice;
use super::shape::{Paint, filled, frame, paint, segment, share};
use super::*;

fn amount(percent: u32) -> Amount {
    Amount {
        percent,
        current: i32::try_from(percent * 4).ok(),
        max: Some(400),
    }
}

#[test]
fn the_words_are_any_combination_in_one_order() {
    let says = |label, numbers, percent| Says {
        label,
        numbers,
        percent,
        words: false,
    };
    let bar = |s| Bar::new("HP", Some(amount(87))).says(s).words();
    assert_eq!(bar(says(true, true, true)), "HP 348/400 87%");
    assert_eq!(bar(says(true, false, false)), "HP");
    assert_eq!(bar(says(false, true, false)), "348/400");
    assert_eq!(bar(says(false, false, true)), "87%");
    assert_eq!(bar(says(false, false, false)), "");
}

#[test]
fn unknown_is_a_question_and_missing_numbers_are_left_out() {
    let all = Says {
        label: true,
        numbers: true,
        percent: true,
        words: false,
    };
    assert_eq!(Bar::new("HP", None).says(all).words(), "HP ?");
    let percent_only = Some(Amount {
        percent: 50,
        current: None,
        max: None,
    });
    assert_eq!(Bar::new("MP", percent_only).says(all).words(), "MP 50%");
}

#[test]
fn each_direction_fills_from_its_own_edge() {
    let bar = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(100.0, 40.0));
    let quarter = share(25);
    assert_eq!(
        filled(bar, Fills::Right, quarter),
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(25.0, 40.0))
    );
    assert_eq!(
        filled(bar, Fills::Left, quarter),
        Rect::from_min_max(egui::pos2(75.0, 0.0), egui::pos2(100.0, 40.0))
    );
    assert_eq!(
        filled(bar, Fills::Up, quarter),
        Rect::from_min_max(egui::pos2(0.0, 30.0), egui::pos2(100.0, 40.0))
    );
    assert_eq!(
        filled(bar, Fills::Down, quarter),
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 10.0))
    );
    assert_eq!(
        filled(bar, Fills::Right, share(250)),
        bar,
        "past 100 is full"
    );
}

/// A round shape sits in the square in the middle of its space, so it stays
/// round; a bar takes the whole of it.
#[test]
fn a_round_shape_keeps_to_its_square() {
    let wide = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(120.0, 60.0));
    let square = Rect::from_min_size(egui::pos2(30.0, 0.0), Vec2::splat(60.0));
    assert_eq!(frame(Fills::Orb, wide), square);
    assert_eq!(frame(Fills::Ring, wide), square);
    assert_eq!(frame(Fills::Up, wide), wide);
}

/// Whether the fill covers the middle, where text inside sits and takes its
/// colour from: past half for an orb or a bar, never for a ring's hole.
#[test]
fn the_fill_covers_the_middle_past_half() {
    let covers = |fills: Fills, percent: u32| {
        let mut covered = None;
        let mut harness = egui_kittest::Harness::new_ui(|ui| {
            let area = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::splat(60.0));
            let colours = Paint {
                trough: Color32::BLACK,
                fill: Color32::WHITE,
                background: None,
                fill_image: None,
                ring: 0.25,
            };
            covered = Some(paint(ui.painter(), fills, area, share(percent), &colours));
        });
        harness.run();
        drop(harness);
        covered
    };
    for fills in [Fills::Orb, Fills::Right, Fills::Up] {
        assert_eq!(covers(fills, 60), Some(true), "{fills:?}");
        assert_eq!(covers(fills, 40), Some(false), "{fills:?}");
    }
    assert_eq!(covers(Fills::Ring, 100), Some(false), "a ring's hole");
}

/// An orb fills as a flask does: its fill is the part of the circle under
/// a level that far up it, from edge to edge, never above the level.
#[test]
fn an_orb_fills_to_its_level() {
    let centre = egui::pos2(50.0, 50.0);
    let near = |a: egui::Pos2, b: egui::Pos2| (a - b).length() < 0.01;
    let half = segment(centre, 40.0, 0.5);
    assert!(near(half[0], egui::pos2(90.0, 50.0)), "{:?}", half[0]);
    assert!(near(half[half.len() - 1], egui::pos2(10.0, 50.0)));
    assert!(half.iter().all(|at| at.y >= 50.0 - 0.01), "the lower half");
    let quarter = segment(centre, 40.0, 0.25);
    assert!(
        quarter.iter().all(|at| at.y >= 70.0 - 0.01),
        "under a level a quarter of the way up"
    );
    assert!(
        quarter.iter().any(|at| near(*at, egui::pos2(50.0, 90.0))),
        "to the bottom"
    );
    let full = segment(centre, 40.0, 1.0);
    assert!(near(full[0], egui::pos2(50.0, 10.0)) && near(full[full.len() - 1], full[0]));
    assert!(
        full.iter()
            .all(|at| ((*at - centre).length() - 40.0).abs() < 0.01)
    );
}

/// A frame's corners keep their size and its middle is left clear,
/// however long the bar.
#[test]
fn a_frame_keeps_its_corners_and_leaves_the_middle_clear() {
    let bar = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(200.0, 20.0));
    let patches = nine_slice(Vec2::new(24.0, 12.0), [2.0, 2.0, 2.0, 2.0], bar);
    assert_eq!(patches.len(), 8, "no centre");
    let (corner, uv) = patches[0];
    assert_eq!(corner.size(), Vec2::new(2.0, 2.0));
    assert_eq!(uv.max, egui::pos2(2.0 / 24.0, 2.0 / 12.0));
    assert!(
        patches.iter().all(|(dest, _)| !dest.contains(bar.center())),
        "the fill shows through"
    );
    let squeezed = nine_slice(
        Vec2::new(24.0, 12.0),
        [8.0, 2.0, 8.0, 2.0],
        Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(200.0, 8.0)),
    );
    let (top_left, _) = squeezed[0];
    assert!(
        (top_left.height() - 4.0).abs() < f32::EPSILON,
        "shrunk to fit"
    );
}

#[test]
fn text_reads_on_light_and_dark() {
    assert_eq!(readable_on(Color32::WHITE), Color32::BLACK);
    assert_eq!(readable_on(Color32::from_rgb(20, 20, 20)), Color32::WHITE);
    let bare = |token: crate::theme::T| crate::theme::rgb(token.bare());
    assert_eq!(readable_on(bare(crate::theme::T::Spirit)), Color32::BLACK);
    assert_eq!(readable_on(bare(crate::theme::T::Health)), Color32::WHITE);
}

/// A bar the game words says its word after its label, which takes a colon
/// only when the word follows it; a bar with no word says none.
#[test]
fn the_games_word_follows_the_label() {
    let says = |label, words, percent| Says {
        label,
        numbers: false,
        percent,
        words,
    };
    let bar = |s| {
        Bar::new("Stance", Some(amount(80)))
            .state(Some("offensive"))
            .says(s)
            .words()
    };
    assert_eq!(bar(says(true, true, true)), "Stance: offensive 80%");
    assert_eq!(bar(says(true, false, true)), "Stance 80%");
    assert_eq!(bar(says(false, true, false)), "offensive");
    assert_eq!(
        Bar::new("HP", Some(amount(87)))
            .says(says(true, true, true))
            .words(),
        "HP 87%"
    );
}

/// A bar with thresholds fills in the colour of the highest its percent
/// has reached; below them all, in its own colour; unknown, in its own.
#[test]
fn a_bar_takes_the_colour_of_the_threshold_it_has_reached() {
    let look = Look {
        color: Some([1, 1, 1]),
        thresholds: vec![
            Threshold {
                from: 50,
                color: [5, 5, 5],
            },
            Threshold {
                from: 20,
                color: [2, 2, 2],
            },
            Threshold {
                from: 80,
                color: [8, 8, 8],
            },
        ],
        ..crate::widget::Widget::Encumbrance
            .bar_look()
            .expect("a bar")
    };
    let fill = |value: Option<Amount>| Bar::new("Encumbrance", value).look(&look).fill;
    let rgb = |n| Some(Color32::from_rgb(n, n, n));
    assert_eq!(fill(Some(amount(0))), rgb(1), "below them all");
    assert_eq!(fill(Some(amount(19))), rgb(1));
    assert_eq!(fill(Some(amount(20))), rgb(2), "from its threshold");
    assert_eq!(fill(Some(amount(64))), rgb(5));
    assert_eq!(fill(Some(amount(80))), rgb(8));
    assert_eq!(fill(Some(amount(100))), rgb(8));
    assert_eq!(fill(None), rgb(1), "unknown");
}

/// Encumbrance is green to 20, yellow to 40 and red from 41 unless the
/// player sets its own; no other bar has thresholds of its own.
#[test]
fn encumbrance_is_green_yellow_then_red_and_no_other_bar_is_graded() {
    use crate::widget::Widget;
    let look = Widget::Encumbrance.bar_look().expect("a bar");
    let fill = |percent| {
        Bar::new("Encumbrance", Some(amount(percent)))
            .look(&look)
            .fill
    };
    let (green, yellow, red) = (
        Some(Color32::from_rgb(0x40, 0xa0, 0x40)),
        Some(Color32::from_rgb(0xd0, 0xb0, 0x00)),
        Some(Color32::from_rgb(0xc0, 0x30, 0x30)),
    );
    assert_eq!([fill(0), fill(20)], [green, green]);
    assert_eq!([fill(21), fill(40)], [yellow, yellow]);
    assert_eq!([fill(41), fill(60), fill(100)], [red, red, red]);
    for widget in [Widget::Health, Widget::Mana, Widget::Stance, Widget::Pulse] {
        let look = widget.bar_look().expect("a bar");
        assert!(look.thresholds.is_empty(), "{widget:?}");
    }
}

/// An outline is drawn a point each way at its default width, each way and
/// each corner at every point out to a wider one, and not at all at 0.
#[test]
fn an_outline_is_as_wide_as_chosen() {
    assert!(outline_offsets(0).is_empty(), "none");
    assert_eq!(outline_offsets(1).len(), 4, "a point each way");
    assert_eq!(outline_offsets(2).len(), 16, "eight at each of two points");
    let widest = outline_offsets(Look::OUTLINE_MOST);
    let out = widest
        .iter()
        .map(|offset| offset.x.abs().max(offset.y.abs()))
        .fold(0.0, f32::max);
    assert!((out - f32::from(Look::OUTLINE_MOST)).abs() < f32::EPSILON);
}

/// A bar's words as the player coloured them: as its kind draws them; gold
/// with a wide purple outline; with no outline; and beside the bar, in its
/// own colour with the outline chosen.
#[test]
fn a_bars_words_as_coloured() {
    let look = |text_color, outline_color, outline, place| Look {
        place,
        text_color,
        outline_color,
        outline,
        ..crate::widget::Widget::Health
            .bar_look()
            .expect("a bar's look")
    };
    let gold = Some([0xf0, 0xd0, 0x40]);
    let purple = Some([0x50, 0x10, 0x70]);
    let looks = [
        look(None, None, Look::OUTLINE, Place::Inside),
        look(gold, purple, 3, Place::Inside),
        look(gold, None, 0, Place::Inside),
        look(gold, purple, 2, Place::Right),
    ];
    let mut harness = egui_kittest::Harness::builder()
        .with_size((340.0, 140.0))
        .build_ui(move |ui| {
            for look in &looks {
                ui.add(
                    Bar::new("HP", Some(amount(60)))
                        .look(look)
                        .size([200.0, 24.0]),
                );
            }
        });
    harness.run();
    crate::fixture::picture(&mut harness, "bar_text_colours");
}
