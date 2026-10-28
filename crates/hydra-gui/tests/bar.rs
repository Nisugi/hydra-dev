//! The progress bar: both ways of
//! filling, any size, an overlay, and its text inside, on any side, or none,
//! saying any mix of label, numbers and percent. The last test renders every
//! kind at once and compares it with `tests/snapshots/bars.png`.

#[cfg(test)]
#[path = "../src/test_gpu.rs"]
mod test_gpu;

use hydra_gui::bar::{Amount, Bar, Fills, Overlay, Place, Says};
use hydra_ui::theme::Token;

/// A vital's colour before any theme, as the gallery's bars fill.
fn bare(token: Token) -> egui::Color32 {
    let [red, green, blue] = token.bare();
    egui::Color32::from_rgb(red, green, blue)
}
const HEALTH: Token = Token::Health;
const MANA: Token = Token::Mana;
const STAMINA: Token = Token::Stamina;
const SPIRIT: Token = Token::Spirit;
use egui::{Color32, Rect, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

/// Take `harness`'s picture as `name`, compared with the snapshot kept: in
/// CI, which draws on other machines, twice a row and a column's worth of
/// pixels may differ, as the crate's own pictures allow. Another rasterizer
/// shades the edge of a shape that falls between two pixels the other way.
fn picture<State>(harness: &mut Harness<'_, State>, name: &str) {
    let mut options = egui_kittest::SnapshotOptions::default();
    if std::env::var_os("CI").is_some() {
        let size = harness.ctx.content_rect().size() * harness.ctx.pixels_per_point();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a picture's sides: whole, and some hundreds of pixels"
        )]
        let edges = (size.x + size.y).round() as usize;
        options.failed_pixel_count_threshold = options.failed_pixel_count_threshold.max(2 * edges);
    }
    harness.snapshot_options(name, &options);
}

fn amount(percent: u32) -> Amount {
    Amount {
        percent,
        current: i32::try_from(percent * 4).ok(),
        max: Some(400),
    }
}

const ALL: Says = Says {
    label: true,
    numbers: true,
    percent: true,
    words: false,
};

/// Where each bar landed, in the order drawn.
#[derive(Default)]
struct Drawn {
    rects: Vec<Rect>,
    frame: Option<egui::TextureHandle>,
}

/// A frame to lay over a bar: a two-pixel gold border, clear inside.
fn frame(ctx: &egui::Context) -> egui::TextureHandle {
    let (width, height) = (24, 12);
    let mut image = egui::ColorImage::filled([width, height], Color32::TRANSPARENT);
    for y in 0..height {
        for x in 0..width {
            if x < 2 || y < 2 || x >= width - 2 || y >= height - 2 {
                image[(x, y)] = Color32::from_rgb(0xd4, 0xaf, 0x37);
            }
        }
    }
    ctx.load_texture("frame", image, egui::TextureOptions::NEAREST)
}

fn gallery(ui: &mut egui::Ui, drawn: &mut Drawn) {
    let texture = drawn.frame.get_or_insert_with(|| frame(ui.ctx())).clone();
    drawn.rects.clear();
    let mut add = |ui: &mut egui::Ui, bar: Bar<'_>| drawn.rects.push(ui.add(bar).rect);
    ui.horizontal(|ui| {
        add(
            ui,
            Bar::new("HP", Some(amount(87)))
                .fill(bare(HEALTH))
                .says(ALL)
                .size([160.0, 20.0]),
        );
        add(
            ui,
            Bar::new("MP", Some(amount(40)))
                .fill(bare(MANA))
                .text(Place::Right),
        );
        add(
            ui,
            Bar::new("SP", None).fill(bare(STAMINA)).text(Place::Left),
        );
    });
    ui.horizontal(|ui| {
        add(
            ui,
            Bar::new("Sp", Some(amount(100)))
                .fill(bare(SPIRIT))
                .text(Place::Above),
        );
        add(
            ui,
            Bar::new("Stance", Some(amount(30)))
                .text(Place::Below)
                .fills(Fills::Left),
        );
        add(
            ui,
            Bar::new("Hidden", Some(amount(60)))
                .fill(bare(MANA))
                .text(Place::Hidden),
        );
        add(
            ui,
            Bar::new("Framed", Some(amount(55)))
                .fill(bare(HEALTH))
                .size([120.0, 22.0])
                .overlay(Overlay::framed(
                    texture.id(),
                    Vec2::new(24.0, 12.0),
                    [2.0, 2.0, 2.0, 2.0],
                )),
        );
    });
    ui.horizontal(|ui| {
        add(
            ui,
            Bar::new("HP", Some(amount(75)))
                .fill(bare(HEALTH))
                .fills(Fills::Up)
                .text(Place::Below),
        );
        add(
            ui,
            Bar::new("MP", Some(amount(25)))
                .fill(bare(MANA))
                .fills(Fills::Down)
                .text(Place::Right),
        );
        add(
            ui,
            Bar::new("Tall", Some(amount(50)))
                .fill(bare(STAMINA))
                .fills(Fills::Up)
                .size([30.0, 100.0])
                .says(Says {
                    label: false,
                    numbers: false,
                    percent: true,
                    words: false,
                }),
        );
    });
}

fn harness<'a>() -> Harness<'a, Drawn> {
    Harness::builder()
        .with_size((460.0, 280.0))
        .build_ui_state(gallery, Drawn::default())
}

/// Each bar is found by what it says, wherever the words are drawn, and a
/// bar with its text hidden still says it to a screen reader.
#[test]
fn every_bar_says_its_words() {
    let harness = harness();
    for words in [
        "HP 348/400 87%",
        "MP 40%",
        "SP ?",
        "Sp 100%",
        "Stance 30%",
        "Hidden 60%",
        "Framed 55%",
        "HP 75%",
        "MP 25%",
        "50%",
    ] {
        assert!(harness.query_by_label(words).is_some(), "{words}");
    }
}

/// A bar is the size it was given; text outside it adds to the space it
/// takes, text inside does not.
#[test]
fn a_bar_is_the_size_it_was_given() {
    let harness = harness();
    let rects = &harness.state().rects;
    assert_eq!(rects[0].size(), Vec2::new(160.0, 20.0), "inside");
    assert_eq!(rects[5].size(), Vec2::new(72.0, 18.0), "hidden text");
    assert_eq!(rects[9].size(), Vec2::new(30.0, 100.0), "upright");
    assert!(rects[1].width() > 72.0, "text to the right widens it");
    assert!(rects[3].height() > 18.0, "text above heightens it");
}

#[test]
fn the_bars_as_drawn() {
    let mut harness = Harness::builder()
        .with_size((460.0, 280.0))
        .renderer(test_gpu::renderer())
        .build_ui_state(gallery, Drawn::default());
    harness.run();
    picture(&mut harness, "bars");
}

/// Words at a bar's end: its time at the right in one column down a list,
/// its name at the left cut short before it, and with no end its name at
/// the left all the same. A screen reader hears both.
#[test]
fn a_bars_end_is_at_its_right_and_its_name_cut_short_before_it() {
    let rows: [(&str, &str, u32); 3] = [
        (
            "A very long effect name that will never fit here",
            "1:24:55",
            70,
        ),
        ("Celerity", "1:44", 20),
        ("Heroism", "", 50),
    ];
    let mut harness = Harness::builder()
        .with_size((220.0, 80.0))
        .renderer(test_gpu::renderer())
        .build_ui(move |ui| {
            for (name, end, percent) in rows {
                ui.add(
                    Bar::new(name, Some(amount(percent)))
                        .fill(bare(SPIRIT))
                        .size([200.0, 18.0])
                        .says(Says {
                            label: true,
                            numbers: false,
                            percent: false,
                            words: false,
                        })
                        .end(end),
                );
            }
        });
    harness.run();
    for words in [
        "A very long effect name that will never fit here 1:24:55",
        "Celerity 1:44",
        "Heroism",
    ] {
        assert!(harness.query_by_label(words).is_some(), "{words}");
    }
    picture(&mut harness, "bar_ends");
}

/// Fitted, a bar takes the room it is given, across or upright: the whole
/// room, so the space is its shape: a bar filling across and made taller
/// grows taller. With its text outside, the text's room is left for it.
#[test]
fn a_fitted_bar_takes_its_room() {
    let room = Vec2::new(160.0, 100.0);
    let fitted = |fills: Fills, place: Place| {
        let mut harness = Harness::builder().with_size((300.0, 200.0)).build_ui_state(
            move |ui, drawn: &mut Option<Rect>| {
                ui.allocate_ui(room, |ui| {
                    ui.set_min_size(room);
                    let bar = Bar::new("HP", Some(amount(50)))
                        .fills(fills)
                        .text(place)
                        .says(ALL);
                    *drawn = Some(ui.add(bar.fitted(ui)).rect);
                });
            },
            None,
        );
        harness.run();
        harness.state().unwrap_or(Rect::NOTHING)
    };
    for fills in [Fills::Right, Fills::Up] {
        let whole = fitted(fills, Place::Inside);
        assert!((whole.size() - room).length() < 0.5, "{fills:?}: {whole:?}");
    }
    for place in [Place::Below, Place::Left] {
        let with_text = fitted(Fills::Up, place);
        assert!(
            with_text.width() <= room.x + 0.5 && with_text.height() <= room.y + 0.5,
            "{place:?}: {with_text:?} fits in {room:?}"
        );
        assert!(
            with_text.width() > room.x - 1.0 || with_text.height() > room.y - 1.0,
            "{place:?}: {with_text:?} fills the room"
        );
    }
}

/// Art for a round bar, made here rather than read from a file: a liquid
/// that darkens downward, with a band across it and bubbles down it, a dark
/// glass disc, and a gold rim clear inside.
/// A grey strip that loops: a wave along it, brighter at its top, with a
/// dark seam every so often to count the repeats by; 96 by 8 pixels, the
/// shape of the strips the packs ship at twelve times the size.
fn strip_art(ctx: &egui::Context) -> egui::TextureHandle {
    let (long, tall) = (96, 8);
    let mut image = egui::ColorImage::filled([long, tall], Color32::TRANSPARENT);
    for y in 0..tall {
        for x in 0..long {
            let (fx, fy) = (
                f32::from(u16::try_from(x).unwrap_or(0)),
                f32::from(u16::try_from(y).unwrap_or(0)),
            );
            let wave = f32::midpoint((fx / 16.0 * std::f32::consts::TAU).sin(), 1.0);
            let shade = 0.92 - fy / 8.0 * 0.5 - wave * 0.2;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let grey = (shade.clamp(0.0, 1.0) * 255.0) as u8;
            image[(x, y)] = if x % 48 == 0 {
                Color32::from_gray(0x20)
            } else {
                Color32::from_gray(grey)
            };
        }
    }
    ctx.load_texture("strip", image, egui::TextureOptions::LINEAR_REPEAT)
}

/// A kit at 8 tall: rails 48 long, a dark line along each edge over a
/// clear middle; caps 6 wide, solid, gold; the channel 2 in from each side
/// and 4 in from each end.
fn kit_art(ctx: &egui::Context) -> (hydra_gui::bar::Kit, [egui::TextureHandle; 3]) {
    let tall = 8;
    let mut rails = egui::ColorImage::filled([48, tall], Color32::TRANSPARENT);
    for x in 0..48 {
        for y in [0, 1, 6, 7] {
            rails[(x, y)] = Color32::from_rgb(0x80, 0x60, 0x20);
        }
        if x % 24 == 0 {
            rails[(x, 2)] = Color32::WHITE;
        }
    }
    let cap = egui::ColorImage::filled([6, tall], Color32::from_rgb(0xd4, 0xaf, 0x37));
    let rails = ctx.load_texture("kit-rails", rails, egui::TextureOptions::LINEAR_REPEAT);
    let left = ctx.load_texture("kit-left", cap.clone(), egui::TextureOptions::LINEAR);
    let right = ctx.load_texture("kit-right", cap, egui::TextureOptions::LINEAR);
    let kit = hydra_gui::bar::Kit {
        rails: (rails.id(), rails.size_vec2()),
        cap_left: (left.id(), left.size_vec2()),
        cap_right: (right.id(), right.size_vec2()),
        rail: 2.0,
        cap: 4.0,
    };
    (kit, [rails, left, right])
}

/// An orb's three layers, grey liquid, glass and rim.
fn round_art(ctx: &egui::Context) -> [egui::TextureHandle; 3] {
    let side = 48;
    let centre = 23.5_f32;
    let make = |name: &str, pixel: &dyn Fn(usize, usize, f32) -> Color32| {
        let mut image = egui::ColorImage::filled([side, side], Color32::TRANSPARENT);
        for y in 0..side {
            for x in 0..side {
                let (fx, fy) = (
                    f32::from(u16::try_from(x).unwrap_or(0)),
                    f32::from(u16::try_from(y).unwrap_or(0)),
                );
                let out = ((fx - centre).powi(2) + (fy - centre).powi(2)).sqrt();
                image[(x, y)] = pixel(x, y, out);
            }
        }
        ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
    };
    // Grey, brightest 0.92, as a pack's liquid is: the bar's colour is
    // multiplied in as it is drawn.
    let liquid = make("liquid", &|x, y, _| {
        if (20..24).contains(&y) || x % 12 < 2 {
            Color32::from_gray(0xeb)
        } else {
            let fall = u8::try_from(y * 3).unwrap_or(u8::MAX);
            Color32::from_gray(0xc0_u8.saturating_sub(fall))
        }
    });
    let glass = make("glass", &|_, _, out| {
        if out < 24.0 {
            Color32::from_rgb(0x20, 0x24, 0x30)
        } else {
            Color32::TRANSPARENT
        }
    });
    let rim = make("rim", &|_, _, out| {
        if (21.5..24.0).contains(&out) {
            Color32::from_rgb(0xd4, 0xaf, 0x37)
        } else {
            Color32::TRANSPARENT
        }
    });
    [liquid, glass, rim]
}

/// Orbs and rings, as health and mana orbs: plain, with art under, in and
/// over the fill, a thicker ring with a strip wrapped round it over the
/// strip's ghost between a kit's rails, a plain ring on its tube, an orb in
/// a wide space, round in its middle, and a bar across with the strip laid
/// along it over a tinted tube in a kit's channel, its caps at the ends.
fn round_gallery(ui: &mut egui::Ui, art: &mut Option<RoundArt>) {
    let (kit, [liquid, glass, rim, strip, ..]) = art
        .get_or_insert_with(|| {
            let [liquid, glass, rim] = round_art(ui.ctx());
            let (kit, [rails, left, right]) = kit_art(ui.ctx());
            (
                kit,
                [liquid, glass, rim, strip_art(ui.ctx()), rails, left, right],
            )
        })
        .clone();
    let rim = Overlay::stretched(rim.id(), rim.size_vec2());
    let thick = hydra_gui::bar::Look {
        fills: Fills::Ring,
        place: Place::Inside,
        says: Says::default(),
        color: Some([0x55, 0xb8, 0x6c]),
        overlay: None,
        background: None,
        track: hydra_gui::bar::Track::Ghost,
        fill_image: None,
        ring: 50,
        clock: false,
        thresholds: Vec::new(),
        text_color: None,
        outline_color: None,
        outline: hydra_gui::bar::Look::OUTLINE,
        second_emblem: false,
        stat: None,
    };
    let round = |label, percent, fills| {
        Bar::new(label, Some(amount(percent)))
            .fills(fills)
            .size([80.0, 80.0])
    };
    ui.horizontal(|ui| {
        ui.add(round("HP", 30, Fills::Orb).fill(bare(HEALTH)));
        ui.add(round("MP", 75, Fills::Orb).fill(bare(MANA)).says(ALL));
        ui.add(
            round("HP", 60, Fills::Orb)
                .fill(bare(HEALTH))
                .fill_image(liquid.id(), liquid.size_vec2())
                .background(glass.id())
                .overlay(rim),
        );
    });
    ui.horizontal(|ui| {
        ui.add(round("Sp", 40, Fills::Ring).fill(bare(SPIRIT)));
        ui.add(
            round("SP", 70, Fills::Ring)
                .look(&thick)
                .fill_image(strip.id(), strip.size_vec2())
                .kit(kit),
        );
        ui.add(
            Bar::new("MP", Some(amount(50)))
                .fills(Fills::Orb)
                .fill(bare(MANA))
                .size([140.0, 60.0])
                .overlay(rim),
        );
    });
    ui.add(
        Bar::new("HP", Some(amount(50)))
            .fill(bare(HEALTH))
            .fill_image(strip.id(), strip.size_vec2())
            .track(hydra_gui::bar::Track::Tinted)
            .kit(kit)
            .size([280.0, 20.0]),
    );
}

/// The gallery's art, made once: the kit, and the textures it and the orbs
/// draw with.
type RoundArt = (hydra_gui::bar::Kit, [egui::TextureHandle; 7]);

#[test]
fn the_orbs_and_rings_as_drawn() {
    let mut harness = Harness::builder()
        .with_size((300.0, 220.0))
        .renderer(test_gpu::renderer())
        .build_ui_state(round_gallery, None);
    harness.run();
    picture(&mut harness, "orbs");
}
