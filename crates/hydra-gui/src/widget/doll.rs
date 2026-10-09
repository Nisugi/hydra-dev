//! The injury doll: the Injuries widget.
//!
//! This is its first style, the **Doll**, over a body drawn in code: each
//! hurt part a dot at its place, coloured by what shows there and numbered
//! with its rank. Both tracks show always, a wound over a scar over nothing,
//! and a foot is folded into its leg everywhere.
//!
//! The dots take the palette's colour for their level, not one colour for
//! every wound, and a part's tooltip is built only while it is pointed at.

use std::collections::BTreeMap;

use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use hydra_model::Injury;
use serde::{Deserialize, Serialize};

use crate::theme::{self, T, readable_on};

use hydra_ui::injuries::rank_text;
pub(crate) use hydra_ui::injuries::{ASPECT, PARTS, Part, Shape, Shown, level_token, said, shown};

use crate::calibration::Calibration;

/// The colour of `level`, 0 whole, 1 to 3 a wound, 4 to 6 a scar.
pub(crate) fn level_color(ctx: &egui::Context, level: usize) -> Color32 {
    theme::color(ctx, level_token(level))
}

/// What the player chose for one Injuries widget on its own page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DollLook {
    /// The picture the doll is drawn over, a PNG in the data folder's
    /// `dolls`; with none, the body drawn in code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) picture: Option<String>,
    /// Its style: the Doll (a picture's overlays make it the Doll plus), or
    /// Infinite, `gs_studio`'s puppet, where this build has it.
    #[serde(default, skip_serializing_if = "Style::is_doll")]
    pub(crate) style: Style,
    /// The figure the Infinite puppet is drawn as: one of the playable
    /// races' figures `gs_studio` installed, by its form (`half_elf_male`);
    /// with none, the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) figure: Option<String>,
    /// What stands behind the Infinite puppet.
    #[serde(default, skip_serializing_if = "Backdrop::is_day")]
    pub(crate) backdrop: Backdrop,
    /// The colour behind it when `backdrop` is a solid colour, `#rrggbb`;
    /// black with none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) colour: Option<String>,
    /// Where the Infinite puppet's light comes from, degrees round it: 0 from
    /// the front (behind the viewer), 90 from screen-right, -90 from the
    /// left, 180 from behind; none, its backdrop's own. Not under the sky,
    /// whose sun and moons stand where they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) light_from: Option<i16>,
    /// How high that light stands, degrees over the horizon (0 to 90).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) light_height: Option<i16>,
    /// How strong the light on the puppet is, percent of its backdrop's own
    /// (0 to 300): the sky's too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) light_strength: Option<u16>,
    /// The hour the Infinite puppet's sky is lit at, minutes from midnight
    /// (Elanthian): the sun where it stands then; none, the game's own hour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) hour: Option<u16>,
    /// Statuses the Infinite puppet shows whatever the character is under,
    /// each by its id (`webbed`): to see how one looks. Never kept: put on
    /// from its page while Settings is open, all taken off as it closes
    /// (`Play::forget_shown`).
    #[serde(skip)]
    pub(crate) shown: Vec<String>,
    /// How far the Infinite puppet is turned, degrees: 0 faces the viewer,
    /// 90 its front to screen-right, -90 to the left, 180 away. The slider
    /// under it and `;doll face` set it; none = facing the viewer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) facing: Option<i16>,
}

/// What stands behind the Infinite puppet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Backdrop {
    /// The game's own sky now, looking south: its sun and moons where they
    /// stand at this hour (a steady day before the game's clock is known).
    #[default]
    Day,
    /// `gs_studio`'s display: a plain dark backdrop under a white key
    /// light, the same at any hour.
    Display,
    /// Black.
    Black,
    /// One colour of the player's choosing.
    Colour,
}

impl Backdrop {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands a reference"
    )]
    fn is_day(&self) -> bool {
        *self == Self::Day
    }
}

/// An Injuries widget's style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Style {
    /// Dots, over a picture or the body drawn in code; with a picture's
    /// overlays, the Doll plus.
    #[default]
    Doll,
    /// `gs_studio`'s puppet (`infinite.rs`); the Doll where it cannot be drawn,
    /// or this build has it not.
    Infinite,
    /// A line a part (`doll_text.rs`).
    Text,
}

impl Style {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands a reference"
    )]
    fn is_doll(&self) -> bool {
        *self == Self::Doll
    }
}

/// How the dots are drawn: where each part's sits, how wide, how opaque.
struct Dots<'a> {
    calibration: Option<&'a Calibration>,
    /// A dot's radius, in points.
    radius: f32,
    opacity: f32,
}

impl Dots<'_> {
    fn anchor(&self, part: &Part) -> (f32, f32) {
        self.calibration
            .map_or(part.anchor, |calibration| calibration.anchor(part))
    }
}

/// Draw the doll for `injuries` in what is left of `ui`, over the picture
/// `look` names when it can be read, and over the body drawn in code when
/// not.
pub(super) fn doll(
    ui: &mut egui::Ui,
    injuries: Option<&BTreeMap<String, Injury>>,
    look: Option<&DollLook>,
) {
    let chosen = look.and_then(|look| look.picture.as_deref());
    let picture = chosen.and_then(|path| crate::pictures::picture(ui.ctx(), path));
    let calibration = chosen
        .filter(|_| picture.is_some())
        .map(|path| crate::pictures::calibration(ui.ctx(), path));
    let layers = chosen
        .filter(|_| picture.is_some())
        .map(|path| crate::doll_art::layers(ui.ctx(), path));
    let over = match (&picture, &calibration, &layers) {
        (Some(texture), Some(calibration), Some(layers)) => Some(Over {
            texture,
            calibration,
            layers,
        }),
        _ => None,
    };
    let _ = drawn(ui, injuries, over, egui::Sense::hover());
}

/// A doll picture as drawn: the picture, where its parts sit, and its
/// overlays (`doll_art.rs`).
#[derive(Clone, Copy)]
pub(crate) struct Over<'a> {
    /// The picture.
    pub(crate) texture: &'a egui::TextureHandle,
    /// Where its parts sit, and how its dots look.
    pub(crate) calibration: &'a Calibration,
    /// Its overlays, drawn in place of a part's dot.
    pub(crate) layers: &'a crate::doll_art::Layers,
}

/// Draw the doll for `injuries` in what is left of `ui`: over a picture,
/// where `over`'s calibration puts each part, or over the body drawn in
/// code. The rect it was drawn in, the picture's or the body's, and its
/// response as `sense` asks: the widget only points; the calibrator clicks
/// (`play/calibrator.rs`), and draws with the calibration it has not saved.
pub(crate) fn drawn(
    ui: &mut egui::Ui,
    injuries: Option<&BTreeMap<String, Injury>>,
    over: Option<Over<'_>>,
    sense: egui::Sense,
) -> (Rect, egui::Response) {
    // Before the game has said, the body is drawn whole. (An empty map
    // allocates nothing.)
    let whole = BTreeMap::new();
    let injuries = injuries.unwrap_or(&whole);
    let aspect = over.map_or(ASPECT, |over| {
        let [width, height] = over.texture.size();
        #[expect(
            clippy::cast_precision_loss,
            reason = "a picture's size in pixels, far inside f32's exact range"
        )]
        let aspect = width as f32 / height.max(1) as f32;
        aspect
    });
    let avail = ui.available_size();
    let mut height = avail.y.max(60.0);
    let mut width = height * aspect;
    if width > avail.x.max(40.0) {
        width = avail.x.max(40.0);
        height = width / aspect;
    }
    let (outer, response) = ui.allocate_exact_size(Vec2::new(avail.x.max(width), height), sense);
    let rect = Rect::from_center_size(outer.center(), Vec2::new(width, height));
    let painter = ui.painter().with_clip_rect(outer);
    let at = |(x, y): (f32, f32)| rect.min + Vec2::new(x * rect.width(), y * rect.height());
    let scale = rect.height();

    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    let dots = if let Some(Over {
        texture,
        calibration,
        ..
    }) = over
    {
        painter.image(texture.id(), rect, uv, Color32::WHITE);
        Dots {
            calibration: Some(calibration),
            radius: (calibration.diameter * scale * 0.5).max(4.0),
            opacity: calibration.opacity,
        }
    } else {
        body(&painter, &at, scale);
        Dots {
            calibration: None,
            radius: (scale * 0.035).max(5.0),
            opacity: 1.0,
        }
    };

    for part in &PARTS {
        let center = at(dots.anchor(part));
        let shows = shown(injuries, part);
        // The picture's own art for what the part shows, over all of the
        // picture (`doll_art.rs`); a dot where it has none.
        let level = shows.map_or(0, Shown::level);
        let art = over
            .and_then(|over| over.layers.get(&(part.id, level)))
            .and_then(|path| crate::pictures::picture(ui.ctx(), path));
        if let Some(art) = art {
            painter.image(art.id(), rect, uv, Color32::WHITE);
        } else if let Some(shows) = shows {
            dot(&painter, center, &dots, shows);
        }
        // Pointed at: a part's own shape on the body, its dot's
        // neighbourhood on a picture.
        let hover = match (&dots.calibration, part.shape) {
            (None, shape) => shape_rect(shape, &at, scale),
            (Some(_), _) => {
                Rect::from_center_size(center, Vec2::splat(dots.radius.max(scale * 0.04) * 2.0))
            }
        };
        ui.interact(
            hover,
            ui.id().with(("injury", part.id)),
            egui::Sense::hover(),
        )
        .on_hover_ui(|ui| {
            ui.label(format!("{}: {}", part.name, said(shows)));
        });
    }
    (rect, response)
}

/// The body drawn in code, every part in its colour.
fn body(painter: &egui::Painter, at: &impl Fn((f32, f32)) -> Pos2, scale: f32) {
    let letters = egui::FontId::proportional((scale * 0.09).clamp(10.0, 18.0));
    let flesh = theme::color(painter.ctx(), T::Body);
    for part in &PARTS {
        match part.shape {
            Shape::Circle { c, r } => {
                painter.circle_filled(at(c), r * scale, flesh);
            }
            Shape::Block { min, max } => {
                painter.rect_filled(Rect::from_min_max(at(min), at(max)), scale * 0.02, flesh);
            }
            Shape::Line { a, b, w } => {
                painter.line_segment([at(a), at(b)], Stroke::new(w * scale, flesh));
            }
            Shape::Letter { c, letter } => {
                painter.text(
                    at(c),
                    egui::Align2::CENTER_CENTER,
                    letter,
                    letters.clone(),
                    flesh,
                );
            }
        }
    }
}

/// Where a part's shape on the body is, for pointing at it.
fn shape_rect(shape: Shape, at: &impl Fn((f32, f32)) -> Pos2, scale: f32) -> Rect {
    match shape {
        Shape::Circle { c, r } => Rect::from_center_size(at(c), Vec2::splat(r * scale * 2.0)),
        Shape::Block { min, max } => Rect::from_min_max(at(min), at(max)),
        Shape::Line { a, b, w } => Rect::from_two_pos(at(a), at(b)).expand(w * scale * 0.5),
        Shape::Letter { c, .. } => Rect::from_center_size(at(c), Vec2::splat(scale * 0.11)),
    }
}

/// A part's dot: its level's colour, its rank in it.
fn dot(painter: &egui::Painter, center: Pos2, dots: &Dots<'_>, shows: Shown) {
    let level = level_color(painter.ctx(), shows.level());
    let fill = level.gamma_multiply(dots.opacity);
    // The rank in whichever of black and white reads on the dot, its edge
    // in the other.
    let numeral = readable_on(level);
    let edge = readable_on(numeral).gamma_multiply(dots.opacity);
    painter.circle(center, dots.radius, fill, Stroke::new(1.0, edge));
    // The rank, when there is room to read it.
    if dots.radius >= 5.5 {
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            rank_text(shows.rank()),
            egui::FontId::proportional(dots.radius * 1.3),
            numeral.gamma_multiply(dots.opacity),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{PARTS, Shown, shown};
    use hydra_model::Injury;
    use std::collections::BTreeMap;

    fn injuries(parts: &[(&str, u8, u8)]) -> BTreeMap<String, Injury> {
        parts
            .iter()
            .map(|(id, wound, scar)| {
                (
                    (*id).to_owned(),
                    Injury {
                        wound: *wound,
                        scar: *scar,
                    },
                )
            })
            .collect()
    }

    fn part(id: &str) -> &'static super::Part {
        PARTS.iter().find(|p| p.id == id).unwrap_or(&PARTS[0])
    }

    #[test]
    fn a_wound_shows_over_a_scar_and_a_foot_folds_into_its_leg() {
        let hurt = injuries(&[
            ("head", 1, 3),
            ("chest", 0, 2),
            ("leftFoot", 2, 0),
            ("leftLeg", 1, 1),
        ]);
        assert_eq!(shown(&hurt, part("head")), Some(Shown::Wound(1)));
        assert_eq!(shown(&hurt, part("chest")), Some(Shown::Scar(2)));
        assert_eq!(
            shown(&hurt, part("leftLeg")),
            Some(Shown::Wound(2)),
            "the worse, the foot's"
        );
        assert_eq!(shown(&hurt, part("rightLeg")), None);
    }

    fn drawn(hurt: BTreeMap<String, Injury>) -> egui_kittest::Harness<'static, ()> {
        egui_kittest::Harness::builder()
            .with_size((180.0, 240.0))
            .build_ui(move |ui| super::doll(ui, Some(&hurt), None))
    }

    /// The body alone, before anything hurts.
    #[test]
    fn a_whole_body() {
        let mut harness = drawn(BTreeMap::new());
        harness.run();
        crate::fixture::picture(&mut harness, "injuries_whole");
    }

    /// Each rank of wound and scar once, the back and the nerves in their
    /// corners, and a foot's wound on its leg.
    #[test]
    fn a_dot_for_each_hurt_part_coloured_and_numbered() {
        let mut harness = drawn(injuries(&[
            ("head", 1, 0),
            ("chest", 2, 1),
            ("rightArm", 3, 0),
            ("leftHand", 0, 1),
            ("abdomen", 0, 2),
            ("leftEye", 0, 3),
            ("back", 2, 0),
            ("nsys", 0, 2),
            ("rightFoot", 1, 0),
        ]));
        harness.run();
        crate::fixture::picture(&mut harness, "injuries_hurt");
    }

    /// A picture of the test's own, with its calibration file beside it:
    /// its dots where the calibration says, sized
    /// and faded as it says.
    #[test]
    fn a_dot_for_each_hurt_part_on_a_picture_where_it_is_calibrated() {
        let dir = std::env::temp_dir().join(format!("hydra-doll-picture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let path = dir.join("tall.png");
        let mut art = image::RgbaImage::from_pixel(60, 120, image::Rgba([40, 60, 90, 255]));
        for y in 10..110 {
            for x in 25..35 {
                art.put_pixel(x, y, image::Rgba([200, 190, 170, 255]));
            }
        }
        art.save(&path).expect("saved");
        std::fs::write(
            dir.join("tall.toml"),
            "kind = \"doll\"
[anchors]
head = [0.5, 0.1]
chest = [0.5, 0.35]
             leftleg = [0.5, 0.8]
[dots]
opacity = 0.8
diameter = 0.1
",
        )
        .expect("calibrated");
        let look = super::DollLook {
            picture: Some(path.to_string_lossy().into_owned()),
            style: super::Style::Doll,
            figure: None,
            backdrop: super::Backdrop::Day,
            colour: None,
            light_from: None,
            light_height: None,
            light_strength: None,
            hour: None,
            shown: Vec::new(),
            facing: None,
        };
        let hurt = injuries(&[("head", 2, 0), ("chest", 0, 3), ("leftFoot", 1, 0)]);
        let mut harness = egui_kittest::Harness::builder()
            .with_size((180.0, 240.0))
            .build_ui(move |ui| super::doll(ui, Some(&hurt), Some(&look)));
        harness.run();
        crate::fixture::picture(&mut harness, "injuries_picture");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The Doll plus: a picture with the chest's art for a middling wound
    /// and for a scar. The wound's art is drawn in place of the chest's
    /// dot; the head, with no art, keeps its dot; the scar's art, not
    /// shown, is never read.
    #[test]
    fn a_parts_art_is_drawn_in_place_of_its_dot_and_art_not_shown_never_read() {
        let dir = std::env::temp_dir().join(format!("hydra-doll-plus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let base = dir.join("plus.png");
        image::RgbaImage::from_pixel(60, 120, image::Rgba([40, 60, 90, 255]))
            .save(&base)
            .expect("saved");
        let mut art = image::RgbaImage::new(60, 120);
        for y in 30..55 {
            for x in 18..42 {
                art.put_pixel(x, y, image::Rgba([40, 200, 60, 255]));
            }
        }
        art.save(dir.join("plus_chest_injury2.png")).expect("saved");
        let scar = dir.join("plus_chest_scar1.png");
        art.save(&scar).expect("saved");
        let look = super::DollLook {
            picture: Some(base.to_string_lossy().into_owned()),
            style: super::Style::Doll,
            figure: None,
            backdrop: super::Backdrop::Day,
            colour: None,
            light_from: None,
            light_height: None,
            light_strength: None,
            hour: None,
            shown: Vec::new(),
            facing: None,
        };
        let hurt = injuries(&[("chest", 2, 1), ("head", 1, 0)]);
        let mut harness = egui_kittest::Harness::builder()
            .with_size((180.0, 240.0))
            .build_ui(move |ui| super::doll(ui, Some(&hurt), Some(&look)));
        harness.run();
        crate::fixture::picture(&mut harness, "injuries_plus");
        assert!(!crate::pictures::was_read(
            &harness.ctx,
            &scar.to_string_lossy()
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_doll_has_fourteen_parts_every_one_the_models() {
        let ids: Vec<&str> = PARTS.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), 14);
        for id in ids {
            assert!(
                hydra_model::state::character::body::ALL_PARTS.contains(&id),
                "{id}"
            );
        }
    }
}
