//! The bar's own tests: its words, its fill, its frame, its text.

use egui::Rect;

use super::overlay::nine_slice;
use super::shape::{Paint, filled, frame, paint, segment, share};
use super::*;
use crate::widget::BarLook;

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
                track: Track::default(),
                kit: None,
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
/// a level, from edge to edge, never above it, and the level is where that
/// part holds the share of the circle's area: a quarter full sits higher
/// than a quarter of the way up, since the circle is thin at its bottom.
#[test]
fn an_orb_fills_to_its_level() {
    let centre = egui::pos2(50.0, 50.0);
    let near = |a: egui::Pos2, b: egui::Pos2| (a - b).length() < 0.01;
    let half = segment(centre, 40.0, 0.5);
    assert!(near(half[0], egui::pos2(90.0, 50.0)), "{:?}", half[0]);
    assert!(near(half[half.len() - 1], egui::pos2(10.0, 50.0)));
    assert!(half.iter().all(|at| at.y >= 50.0 - 0.01), "the lower half");
    let quarter = segment(centre, 40.0, 0.25);
    let level = quarter[0].y;
    assert!(
        (66.0..67.0).contains(&level),
        "a quarter of the area is under a level about 0.4 of the way up, not 0.25: {level}"
    );
    assert!(
        quarter.iter().all(|at| at.y >= level - 0.01),
        "under the level"
    );
    assert!(
        quarter.iter().any(|at| near(*at, egui::pos2(50.0, 90.0))),
        "to the bottom"
    );
    for (share, sweep) in [
        (0.0, 0.0),
        (0.5, std::f32::consts::PI),
        (1.0, std::f32::consts::TAU),
    ] {
        assert!(
            (super::shape::sweep_for(share) - sweep).abs() < 0.001,
            "{share}"
        );
    }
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

/// An orb with no glass chosen wears the glass Hydra ships, and fills by
/// area: three orbs, empty, two fifths and full, in the health colour.
#[test]
fn an_orb_wears_the_shipped_glass_and_fills_by_area() {
    let mut harness = egui_kittest::Harness::builder()
        .with_size((400.0, 140.0))
        .renderer(crate::test_gpu::renderer())
        .build_ui(move |ui| {
            ui.horizontal(|ui| {
                for percent in [0, 40, 100] {
                    ui.add(
                        Bar::new("HP", Some(amount(percent)))
                            .fills(Fills::Orb)
                            .fill(Color32::from_rgb(0xc0, 0x30, 0x30))
                            .size([120.0, 120.0]),
                    );
                }
            });
        });
    harness.run();
    crate::fixture::picture(&mut harness, "orb_glass");
}

/// A strip goes round a ring a whole number of times, as many as the
/// band's middle circumference holds at the strip's own scale: never
/// fewer than once.
#[test]
fn a_strip_goes_round_a_ring_a_whole_number_of_times() {
    use super::shape::repeats;
    let strip = egui::vec2(2458.0, 96.0);
    // A band 20 wide, from 60 to 80: the strip is 512 long at that height,
    // the middle circumference 440: once round.
    assert_eq!(repeats((60.0, 80.0), strip), 1);
    // Twice as big a ring, half as thick a band: 4 times round.
    assert_eq!(repeats((150.0, 160.0), strip), 4);
    assert_eq!(repeats((1.0, 2.0), strip), 1, "never none");
}

/// A strip laid along a bar starts at the edge the bar fills from and runs
/// one strip-length per its own scale: a bar 20 tall takes a 100 by 10
/// strip 200 points at a time. Upright, the strip is turned, its length up
/// the bar and its top to the left.
#[test]
fn a_strip_is_laid_along_a_bar_from_the_edge_it_fills_from() {
    use super::shape::laid;
    let image = egui::TextureId::Managed(7);
    let size = egui::vec2(100.0, 10.0);
    let frame = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 20.0));
    let half = filled(frame, Fills::Right, 0.5);
    let mesh = laid(half, frame, Fills::Right, (image, size), Color32::WHITE);
    let uv: Vec<egui::Pos2> = mesh.vertices.iter().map(|vertex| vertex.uv).collect();
    assert_eq!(uv[0], egui::pos2(0.0, 0.0), "left top: the start, the top");
    assert_eq!(uv[1], egui::pos2(1.0, 0.0), "200 along: one strip");
    assert_eq!(uv[3], egui::pos2(1.0, 1.0), "right bottom");
    let from_right = laid(
        filled(frame, Fills::Left, 0.5),
        frame,
        Fills::Left,
        (image, size),
        Color32::WHITE,
    );
    assert_eq!(
        from_right.vertices[1].uv,
        egui::pos2(0.0, 0.0),
        "the right edge is the start"
    );
    let tall = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(20.0, 400.0));
    let up = laid(
        filled(tall, Fills::Up, 0.25),
        tall,
        Fills::Up,
        (image, size),
        Color32::WHITE,
    );
    let uv: Vec<egui::Pos2> = up.vertices.iter().map(|vertex| vertex.uv).collect();
    assert_eq!(
        uv[2],
        egui::pos2(0.0, 0.0),
        "left bottom: the start, the strip's top"
    );
    assert_eq!(uv[0], egui::pos2(0.5, 0.0), "a quarter up is half a strip");
    assert_eq!(
        uv[3],
        egui::pos2(0.0, 1.0),
        "right bottom: the strip's underside"
    );
}

/// A kit's channel is in from each long side by its rail and from each end
/// by its cap, at the scale the bar's thickness makes of the kit's height;
/// upright, the sides and ends swap.
#[test]
fn a_kits_channel_is_in_from_its_rails_and_caps_at_the_bars_scale() {
    use super::shape::channel;
    let picture = |wide: f32| (egui::TextureId::Managed(1), egui::vec2(wide, 96.0));
    let kit = Kit {
        rails: picture(480.0),
        cap_left: picture(40.0),
        cap_right: picture(40.0),
        rail: 12.0,
        cap: 36.0,
    };
    // A bar 24 tall is a quarter of the kit's 96: rail 3, cap 9.
    let bar = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 24.0));
    assert_eq!(
        channel(bar, Fills::Right, &kit),
        Rect::from_min_max(egui::pos2(9.0, 3.0), egui::pos2(191.0, 21.0))
    );
    let tall = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(24.0, 200.0));
    assert_eq!(
        channel(tall, Fills::Up, &kit),
        Rect::from_min_max(egui::pos2(3.0, 9.0), egui::pos2(21.0, 191.0))
    );
    let tiny = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(10.0, 24.0));
    assert!(
        channel(tiny, Fills::Right, &kit).is_positive(),
        "a point at least"
    );
}

/// The vitals stack: the spirit orb in its glass, the health, mana and
/// stamina rings round it on their tubes, each as full as its vital.
#[test]
fn the_vitals_stack_as_drawn() {
    use super::stack::{Art, Part, Stack};
    let mut harness = egui_kittest::Harness::builder()
        .with_size((220.0, 220.0))
        .renderer(crate::test_gpu::renderer())
        .build_ui(move |ui| {
            let part = |percent, color| Part {
                amount: Some(amount(percent)),
                color,
            };
            let stack = Stack {
                spirit: part(80, Color32::from_rgb(0xd0, 0xc0, 0x60)),
                rings: [
                    part(65, Color32::from_rgb(0xc0, 0x30, 0x30)),
                    part(40, Color32::from_rgb(0x30, 0x60, 0xd0)),
                    part(100, Color32::from_rgb(0x40, 0xb0, 0x60)),
                ],
                art: Art {
                    fill: None,
                    background: None,
                    track: Track::Tinted,
                    glass: super::orb_glass(ui.ctx()),
                },
            };
            let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
            stack.paint(ui.painter(), rect);
            assert_eq!(stack.words(), "Sp 80%, HP 65%, MP 40%, SP 100%");
        });
    harness.run();
    crate::fixture::picture(&mut harness, "vitals_stack");
}

/// A flask made here: a bulb below and a neck above, its mask the glass
/// inside, its picture a dark rim round both; empty, a third and full, in
/// the health colour, the ghost of the glass showing where it is empty.
#[test]
fn a_vessel_fills_by_its_glass_as_drawn() {
    use std::sync::Arc;
    let made = |ctx: &egui::Context| {
        let side = 64usize;
        let mut mask = vec![0u8; side * side];
        let mut picture = egui::ColorImage::filled([side, side], Color32::TRANSPARENT);
        let rim = Color32::from_rgb(0x50, 0x38, 0x20);
        #[allow(clippy::cast_precision_loss)]
        for y in 0..side {
            for x in 0..side {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let bulb = ((fx - 32.0).powi(2) + (fy - 42.0).powi(2)).sqrt();
                let neck = (fx - 32.0).abs() < 6.0 && (8.0..30.0).contains(&fy);
                if bulb < 18.0 || neck {
                    mask[y * side + x] = 255;
                } else if bulb < 21.0 || ((fx - 32.0).abs() < 9.0 && (5.0..30.0).contains(&fy)) {
                    picture[(x, y)] = rim;
                }
            }
        }
        let inside_image = egui::ColorImage::from_rgba_unmultiplied(
            [side, side],
            &mask
                .iter()
                .flat_map(|cover| [235, 235, 235, *cover])
                .collect::<Vec<u8>>(),
        );
        let inside = ctx.load_texture("vessel-inside", inside_image, egui::TextureOptions::LINEAR);
        let picture = ctx.load_texture("vessel", picture, egui::TextureOptions::LINEAR);
        let vessel = super::Vessel {
            picture: picture.id(),
            inside: inside.id(),
            rows: Arc::from(super::vessel::running(&mask, side)),
        };
        (vessel, [inside, picture])
    };
    let mut kept = None;
    let mut harness = egui_kittest::Harness::builder()
        .with_size((300.0, 110.0))
        .renderer(crate::test_gpu::renderer())
        .build_ui(move |ui| {
            let (vessel, _) = kept.get_or_insert_with(|| made(ui.ctx())).clone();
            ui.horizontal(|ui| {
                for percent in [0, 33, 100] {
                    ui.add(
                        Bar::new("HP", Some(amount(percent)))
                            .fills(Fills::Orb)
                            .fill(Color32::from_rgb(0xc0, 0x30, 0x30))
                            .says(Says {
                                label: false,
                                numbers: false,
                                percent: false,
                                words: false,
                            })
                            .vessel(vessel.clone())
                            .size([96.0, 96.0]),
                    );
                }
            });
        });
    harness.run();
    crate::fixture::picture(&mut harness, "vessel");
}

/// Emblem panels: the fill rising from the bottom over a tube, the emblem
/// square over the middle in its own colours, whatever the level, the
/// label above and the numbers in the lower right corner; empty, half and
/// full.
#[test]
fn an_emblem_panel_as_drawn() {
    let made = |ctx: &egui::Context| {
        // A star-ish mark in the middle 70 per cent, gold edged dark.
        let side = 64usize;
        let picture = egui::ColorImage::from_rgba_unmultiplied(
            [side, side],
            &(0..side * side)
                .flat_map(|at| {
                    #[allow(clippy::cast_precision_loss)]
                    let (x, y) = ((at % side) as f32 - 31.5, (at / side) as f32 - 31.5);
                    let (round, cross) = ((x * x + y * y).sqrt(), x.abs().min(y.abs()));
                    if round < 14.0 || (cross < 4.0 && round < 22.0) {
                        [0xe8, 0xc0, 0x40, 0xff]
                    } else if round < 16.0 || (cross < 6.0 && round < 23.0) {
                        [0x30, 0x20, 0x10, 0xff]
                    } else {
                        [0, 0, 0, 0]
                    }
                })
                .collect::<Vec<u8>>(),
        );
        ctx.load_texture("emblem", picture, egui::TextureOptions::LINEAR)
    };
    let mut kept = None;
    let mut harness = egui_kittest::Harness::builder()
        .with_size((330.0, 150.0))
        .renderer(crate::test_gpu::renderer())
        .build_ui(move |ui| {
            let emblem = kept.get_or_insert_with(|| made(ui.ctx())).clone();
            ui.horizontal(|ui| {
                for percent in [0, 50, 100] {
                    ui.add(
                        Bar::new("HP", Some(amount(percent)))
                            .fills(Fills::Panel)
                            .text(Place::Corner)
                            .says(Says {
                                label: true,
                                numbers: false,
                                percent: true,
                                words: false,
                            })
                            .fill(Color32::from_rgb(0xc0, 0x30, 0x30))
                            .emblem(emblem.id())
                            .size([96.0, 110.0]),
                    );
                }
            });
        });
    harness.run();
    crate::fixture::picture(&mut harness, "emblem_panel");
}

/// A panel's words split: what names it above, what measures it in the
/// corner; together, as any other bar says them.
#[test]
fn a_panels_words_split_into_name_and_measure() {
    let bar = Bar::new("HP", Some(amount(50)))
        .says(Says {
            label: true,
            numbers: true,
            percent: true,
            words: false,
        })
        .text(Place::Corner);
    assert_eq!(bar.words(), "HP 200/400 50%");
}
