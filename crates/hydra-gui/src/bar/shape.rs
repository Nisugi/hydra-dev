//! What a bar paints under its overlay and its text: its trough and its fill,
//! in its shape. Across and upright, a rectangle filled from one edge; an
//! orb, a circle filled from the bottom as a flask fills; a ring, a band
//! filled clockwise from the top: circle bars for health and mana orbs, so
//! custom overlays have every shape to work with.
//!
//! Each shape takes art of its own: an image under the fill in place of its
//! trough (an orb's glass), an image the fill uncovers in place of its
//! colour (a liquid, uncovered as it rises rather than squeezed), and the
//! overlay over both ([`super::Bar::overlay`]). A fill image is grey art,
//! multiplied by the bar's colour, so one liquid serves every bar. An orb's
//! is laid over the square the circle sits in, so art drawn round stays
//! round. A ring's and a bar's is a strip, which loops: wrapped round the
//! ring, or laid along the bar from the edge it fills from, as tall as the
//! bar and repeated along it, never stretched; an upright bar turns it a
//! quarter, its top to the left.
//!
//! Under a ring's or a bar's fill is its track, so the empty part always
//! shows: a strip background from a pack, wrapped or laid as a fill is, or
//! once over when it spans; or, with none chosen, what Hydra draws itself
//! ([`super::Track`]): a tube shaded across its width, or the fill strip
//! faint, the ghost of what fills it.
//!
//! An orb's three layers share one layout: the liquid is the circle
//! [`LIQUID`] of the way to the square's edge, the rest the rim its overlay
//! paints; and it fills by **area**, the level found where the circular
//! segment below it is the share asked, so a third full looks a third full
//! rather than a quarter.

use std::f32::consts::{FRAC_PI_2, TAU};

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Painter, Pos2, Rect, TextureId, Vec2, pos2};

use super::overlay::Kit;
use super::{Background, Fills, Track};

/// How a bar paints its trough and its fill.
#[derive(Clone, Copy, Debug)]
pub(super) struct Paint {
    /// The trough's colour, where no image is under the fill.
    pub(super) trough: Color32,
    /// The fill's colour, where no image is its own.
    pub(super) fill: Color32,
    /// An image under the fill, in place of the trough.
    pub(super) background: Option<Background>,
    /// What a ring or a bar shows under its fill with no background.
    pub(super) track: Track,
    /// An image the fill uncovers, in the fill's colour, with its size in
    /// pixels: a ring's is a strip, wrapped round it.
    pub(super) fill_image: Option<(TextureId, Vec2)>,
    /// A ring's thickness, as a share of its radius.
    pub(super) ring: f32,
    /// A kit over it, whose rails and caps the fill keeps between.
    pub(super) kit: Option<Kit>,
}

/// The channel of a bar `frame` under `kit`: in from each long side by the
/// kit's rail and from each end by its cap, at the kit's scale. Across a
/// bar the sides are top and bottom and the ends left and right; upright,
/// the other way. A frame too small for the channel keeps a point.
pub(super) fn channel(frame: Rect, fills: Fills, kit: &Kit) -> Rect {
    let scale = kit.scale(if fills.upright() {
        frame.width()
    } else {
        frame.height()
    });
    let (rail, cap) = (kit.rail * scale, kit.cap * scale);
    let (across, along) = if fills.upright() {
        (Vec2::new(rail, 0.0), Vec2::new(0.0, cap))
    } else {
        (Vec2::new(0.0, rail), Vec2::new(cap, 0.0))
    };
    let inset = frame.shrink2(across + along);
    if inset.is_positive() {
        inset
    } else {
        Rect::from_center_size(frame.center(), Vec2::splat(1.0))
    }
}

/// A ring's band under `kit`: in from its outer and inner edges by the
/// kit's rail at the kit's scale, which the band's width makes.
fn ring_channel((inner, outer): (f32, f32), kit: &Kit) -> (f32, f32) {
    let rail = kit.rail * kit.scale(outer - inner);
    let (from, to) = (inner + rail, outer - rail);
    if to > from {
        (from, to)
    } else {
        (inner, outer)
    }
}

/// `kit` over a bar or a ring in `frame`, after the fill: a bar's rails
/// repeated along its whole length from the left (the foot, upright), then
/// its caps over the ends, each at the kit's scale; a ring's rails wrapped
/// round it a whole number of times, the top rail outside, no caps. An
/// upright bar's kit is turned a quarter, its top to the left.
pub(super) fn kit(painter: &Painter, fills: Fills, frame: Rect, kit: &Kit, ring: f32) {
    if !frame.is_positive() {
        return;
    }
    match fills {
        Fills::Ring => {
            let outer = frame.width() / 2.0;
            let widths = (outer * (1.0 - ring.clamp(0.05, 1.0)), outer);
            let top = -FRAC_PI_2;
            let times = repeats(widths, kit.rails.1);
            painter.add(wrapped(
                frame,
                widths,
                (top, top + TAU),
                (kit.rails.0, times),
                Color32::WHITE,
            ));
        }
        Fills::Orb | Fills::Panel => {}
        Fills::Right | Fills::Left | Fills::Up | Fills::Down => {
            // Laid by the bar's orientation, not the edge it fills from:
            // the kit's left is the bar's left, or its foot.
            let laid_as = if fills.upright() {
                Fills::Up
            } else {
                Fills::Right
            };
            painter.add(laid_over(
                frame,
                frame,
                laid_as,
                kit.rails,
                None,
                Color32::WHITE,
            ));
            let scale = kit.scale(if fills.upright() {
                frame.width()
            } else {
                frame.height()
            });
            let (left, right) = (kit.cap_left, kit.cap_right);
            let (left_rect, right_rect) = if fills.upright() {
                let (foot, head) = (left.1.x * scale, right.1.x * scale);
                (
                    Rect::from_min_max(pos2(frame.min.x, frame.max.y - foot), frame.max),
                    Rect::from_min_max(frame.min, pos2(frame.max.x, frame.min.y + head)),
                )
            } else {
                let (foot, head) = (left.1.x * scale, right.1.x * scale);
                (
                    Rect::from_min_max(frame.min, pos2(frame.min.x + foot, frame.max.y)),
                    Rect::from_min_max(pos2(frame.max.x - head, frame.min.y), frame.max),
                )
            };
            cap(painter, left.0, left_rect, fills.upright());
            cap(painter, right.0, right_rect, fills.upright());
        }
    }
}

/// A cap picture over `rect`: as it is across a bar; `turned` a quarter
/// for an upright one, its left at the bottom and its top to the left.
fn cap(painter: &Painter, image: TextureId, rect: Rect, turned: bool) {
    if !turned {
        painter.image(image, rect, WHOLE, Color32::WHITE);
        return;
    }
    let mut mesh = Mesh::with_texture(image);
    // The picture's left edge runs up from the bottom, its top edge along
    // the left side.
    for (at, uv) in [
        (rect.left_bottom(), pos2(0.0, 0.0)),
        (rect.left_top(), pos2(1.0, 0.0)),
        (rect.right_bottom(), pos2(0.0, 1.0)),
        (rect.right_top(), pos2(1.0, 1.0)),
    ] {
        mesh.vertices.push(Vertex {
            pos: at,
            uv,
            color: Color32::WHITE,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(mesh);
}

/// Points along any arc: enough that an orb a window tall still looks round.
const STEPS: u16 = 96;

/// How far out an orb's liquid reaches, as a share of the square's half:
/// its overlay's opening is a little less, so the liquid's edge runs under
/// the rim with no seam.
pub(super) const LIQUID: f32 = 0.898;

/// The whole of an image.
const WHOLE: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// Where the shape sits in `area`: the whole of it across or upright; the
/// square in its middle for an orb or a ring, so a circle stays round.
pub(super) fn frame(fills: Fills, area: Rect) -> Rect {
    if fills.round() {
        Rect::from_center_size(area.center(), Vec2::splat(area.width().min(area.height())))
    } else {
        area
    }
}

/// The share of the way full a value of `percent` is: past 100 is full.
pub(super) fn share(percent: u32) -> f32 {
    f32::from(u16::try_from(percent.min(100)).unwrap_or(100)) / 100.0
}

/// Paint the trough and a fill `share` of the way full in `area`, shaped as
/// `fills` says. Whether the fill covers the middle, where text inside sits.
pub(super) fn paint(
    painter: &Painter,
    fills: Fills,
    area: Rect,
    share: f32,
    paint: &Paint,
) -> bool {
    let frame = frame(fills, area);
    if !frame.is_positive() {
        return false;
    }
    match fills {
        Fills::Orb => orb(painter, frame, share, paint),
        Fills::Ring => ring(painter, frame, share, paint),
        Fills::Right | Fills::Left | Fills::Up | Fills::Down | Fills::Panel => {
            across(painter, fills, frame, share, paint)
        }
    }
}

/// A rectangle filled from the edge `fills` says, in its kit's channel
/// when it wears one.
fn across(painter: &Painter, fills: Fills, frame: Rect, share: f32, paint: &Paint) -> bool {
    let corners = crate::theme::bar_corner(painter.ctx());
    let frame = paint
        .kit
        .as_ref()
        .map_or(frame, |kit| channel(frame, fills, kit));
    match paint.background {
        Some(Background::Whole(image)) => {
            painter.image(image, frame, WHOLE, Color32::WHITE);
        }
        Some(Background::Strip { image, size, span }) => {
            let length = span.then(|| along(frame, fills));
            painter.add(laid_over(
                frame,
                frame,
                fills,
                (image, size),
                length,
                Color32::WHITE,
            ));
        }
        None => match (paint.track, paint.fill_image) {
            (Track::Ghost, Some((image, size))) => {
                painter.add(laid(frame, frame, fills, (image, size), GHOST));
            }
            (track, _) => {
                painter.add(tube_bar(frame, fills, tube_shades(track, paint)));
            }
        },
    }
    let part = filled(frame, fills, share);
    if part.width() <= 0.0 || part.height() <= 0.0 {
        return false;
    }
    match paint.fill_image {
        // The strip from the edge the bar fills from, as far as the fill
        // reaches, in the bar's colour.
        Some((image, size)) => {
            painter.add(laid(part, frame, fills, (image, size), paint.fill));
        }
        None => {
            painter.rect_filled(part, corners, paint.fill);
        }
    }
    part.contains(frame.center())
}

/// How faint a ghost track is: white at this alpha, over the strip's grey.
const GHOST: Color32 = Color32::from_rgba_premultiplied(80, 80, 80, 80);

/// How long a bar `frame` is the way it fills.
fn along(frame: Rect, fills: Fills) -> f32 {
    if fills.upright() {
        frame.height()
    } else {
        frame.width()
    }
}

/// `part` of a bar `frame`, filling as `fills` says, in a strip of `size`
/// pixels laid along it: the strip's height is the bar's thickness, its
/// start at the edge the bar fills from, repeated as far as `part` reaches
/// (the texture must repeat). Upright, the strip is turned a quarter, its
/// top to the left. Along the strip is `u`, across it `v`.
pub(super) fn laid(
    part: Rect,
    frame: Rect,
    fills: Fills,
    (image, size): (TextureId, Vec2),
    color: Color32,
) -> Mesh {
    laid_over(part, frame, fills, (image, size), None, color)
}

/// [`laid`], the strip `length` points long when given -- the bar's whole
/// length for one that spans it -- else as long as its own scale makes it.
fn laid_over(
    part: Rect,
    frame: Rect,
    fills: Fills,
    (image, size): (TextureId, Vec2),
    length: Option<f32>,
    color: Color32,
) -> Mesh {
    let thickness = if fills.upright() {
        frame.width()
    } else {
        frame.height()
    };
    let length = length
        .unwrap_or(thickness * size.x / size.y.max(1.0))
        .max(1.0);
    // Each corner: how far along from the start edge, and across from
    // the strip's top.
    let corner = |at: Pos2| -> Pos2 {
        let (along, across) = match fills {
            Fills::Right => (at.x - frame.min.x, (at.y - frame.min.y) / frame.height()),
            Fills::Left => (frame.max.x - at.x, (at.y - frame.min.y) / frame.height()),
            Fills::Up | Fills::Panel => (frame.max.y - at.y, (at.x - frame.min.x) / frame.width()),
            Fills::Down => (at.y - frame.min.y, (at.x - frame.min.x) / frame.width()),
            Fills::Orb | Fills::Ring => (0.0, 0.0),
        };
        pos2(along / length, across)
    };
    let mut mesh = Mesh::with_texture(image);
    for at in [
        part.left_top(),
        part.right_top(),
        part.left_bottom(),
        part.right_bottom(),
    ] {
        mesh.vertices.push(Vertex {
            pos: at,
            uv: corner(at),
            color,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    mesh
}

/// The part of `bar` a fill `share` of the way full covers, from the side
/// `fills` says. An orb and a ring fill by [`segment`] and an arc instead.
pub(super) fn filled(bar: Rect, fills: Fills, share: f32) -> Rect {
    let mut part = bar;
    match fills {
        Fills::Right => part.max.x = bar.min.x + bar.width() * share,
        Fills::Left => part.min.x = bar.max.x - bar.width() * share,
        Fills::Up | Fills::Panel => part.min.y = bar.max.y - bar.height() * share,
        Fills::Down => part.max.y = bar.min.y + bar.height() * share,
        Fills::Orb | Fills::Ring => {}
    }
    part
}

/// A circle filled from the bottom, as a flask fills: the glass whole under
/// it, the liquid [`LIQUID`] of the way out, uncovered to the level its
/// share's area reaches.
fn orb(painter: &Painter, frame: Rect, share: f32, paint: &Paint) -> bool {
    let (centre, radius) = (frame.center(), frame.width() / 2.0 * LIQUID);
    match paint.background {
        // An orb's glass is whole; a strip given to an orb is laid over
        // its square all the same.
        Some(Background::Whole(image) | Background::Strip { image, .. }) => {
            painter.image(image, frame, WHOLE, Color32::WHITE);
        }
        None => {
            painter.circle_filled(centre, radius, paint.trough);
        }
    }
    if share > 0.0 {
        let outline = segment(centre, radius, share);
        let image = paint.fill_image.map(|(image, _)| image);
        painter.add(fan(&outline, frame, (image, paint.fill)));
    }
    share >= 0.5
}

/// A band filled clockwise from the top: its fill a colour, or a strip
/// wrapped round it ([`wrapped`]), over its track.
fn ring(painter: &Painter, frame: Rect, share: f32, paint: &Paint) -> bool {
    let outer = frame.width() / 2.0;
    let widths = (outer * (1.0 - paint.ring.clamp(0.05, 1.0)), outer);
    let widths = paint
        .kit
        .as_ref()
        .map_or(widths, |kit| ring_channel(widths, kit));
    let top = -FRAC_PI_2;
    let whole = (top, top + TAU);
    match paint.background {
        Some(Background::Whole(image)) => {
            painter.image(image, frame, WHOLE, Color32::WHITE);
        }
        Some(Background::Strip { image, size, span }) => {
            let times = if span { 1 } else { repeats(widths, size) };
            painter.add(wrapped(
                frame,
                widths,
                whole,
                (image, times),
                Color32::WHITE,
            ));
        }
        None => match (paint.track, paint.fill_image) {
            (Track::Ghost, Some((image, size))) => {
                let times = repeats(widths, size);
                painter.add(wrapped(frame, widths, whole, (image, times), GHOST));
            }
            (track, _) => {
                painter.add(tube_ring(frame, widths, tube_shades(track, paint)));
            }
        },
    }
    if share > 0.0 {
        let sweep = (top, top + TAU * share);
        match paint.fill_image {
            Some((image, size)) => {
                let times = repeats(widths, size);
                painter.add(wrapped(frame, widths, sweep, (image, times), paint.fill));
            }
            None => {
                painter.add(band(frame, widths, sweep, (None, paint.fill)));
            }
        }
    }
    false
}

/// How many times a strip of `size` pixels goes round a band of `widths`,
/// its height scaled to the band's: the whole number nearest to what the
/// band's middle circumference holds, so the strip keeps its own scale
/// and meets itself.
pub(super) fn repeats((inner, outer): (f32, f32), size: Vec2) -> u32 {
    let width = (outer - inner).max(1.0);
    let length = width * size.x / size.y.max(1.0);
    let around = f32::midpoint(inner, outer) * TAU;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let times = (around / length.max(1.0)).round() as u32;
    times.max(1)
}

/// The band between two circles about `frame`'s middle, from one angle to
/// another, in a strip wrapped round it `times` over: along the strip is
/// round the ring, clockwise from the top; across it is across the band,
/// the strip's top at the outer edge. The texture must repeat.
fn wrapped(
    frame: Rect,
    (inner, outer): (f32, f32),
    (from, to): (f32, f32),
    (image, times): (TextureId, u32),
    color: Color32,
) -> Mesh {
    let mut mesh = Mesh::with_texture(image);
    let centre = frame.center();
    #[allow(clippy::cast_precision_loss)]
    let times = times as f32;
    for step in 0..=STEPS {
        let along = f32::from(step) / f32::from(STEPS);
        let angle = from + (to - from) * along;
        // The strip's place is by the angle from the top, however short
        // the sweep, so the fill uncovers the strip rather than squeezing it.
        let u = times * (angle + FRAC_PI_2) / TAU;
        let direction = Vec2::angled(angle);
        for (radius, v) in [(outer, 0.0), (inner, 1.0)] {
            mesh.vertices.push(Vertex {
                pos: centre + radius * direction,
                uv: pos2(u, v),
                color,
            });
        }
    }
    for step in 0..u32::from(STEPS) {
        let at = step * 2;
        mesh.add_triangle(at, at + 1, at + 2);
        mesh.add_triangle(at + 1, at + 3, at + 2);
    }
    mesh
}

/// The part of a circle below the level that holds `share` of its area, as
/// points around its edge: from where the level meets its right side, round
/// the bottom, to where it meets its left.
pub(super) fn segment(centre: Pos2, radius: f32, share: f32) -> Vec<Pos2> {
    // Down the screen is positive, and the bottom is at π/2: the segment
    // is the arc `sweep` wide about it.
    let sweep = sweep_for(share);
    around(
        centre,
        radius,
        (FRAC_PI_2 - sweep / 2.0, FRAC_PI_2 + sweep / 2.0),
    )
}

/// The angle a circular segment spans at the centre when it holds `share`
/// of the circle's area: a segment of angle α has area ½r²(α − sin α),
/// found by bisection, since nothing inverts that in closed form.
pub(super) fn sweep_for(share: f32) -> f32 {
    // Flat at the ends, where bisection would land a hundredth off.
    if share <= 0.0 {
        return 0.0;
    }
    if share >= 1.0 {
        return TAU;
    }
    let wanted = share * TAU;
    let (mut low, mut high) = (0.0_f32, TAU);
    for _ in 0..40 {
        let mid = f32::midpoint(low, high);
        if mid - mid.sin() < wanted {
            low = mid;
        } else {
            high = mid;
        }
    }
    f32::midpoint(low, high)
}

/// Points on a circle from one angle to another, clockwise on the screen.
fn around(centre: Pos2, radius: f32, (from, to): (f32, f32)) -> Vec<Pos2> {
    (0..=STEPS)
        .map(|step| {
            let angle = from + (to - from) * f32::from(step) / f32::from(STEPS);
            centre + radius * Vec2::angled(angle)
        })
        .collect()
}

/// A convex outline filled: with a colour, or an image uncovered.
fn fan(outline: &[Pos2], frame: Rect, (image, color): (Option<TextureId>, Color32)) -> Mesh {
    let mut mesh = image.map_or_else(Mesh::default, Mesh::with_texture);
    for at in outline {
        mesh.vertices.push(vertex(*at, frame, image, color));
    }
    let count = u32::try_from(outline.len()).unwrap_or(0);
    for next in 1..count.saturating_sub(1) {
        mesh.add_triangle(0, next, next + 1);
    }
    mesh
}

/// The band between two circles about `frame`'s middle, from one angle to
/// another: with a colour, or an image uncovered.
fn band(
    frame: Rect,
    (inner, outer): (f32, f32),
    sweep: (f32, f32),
    (image, color): (Option<TextureId>, Color32),
) -> Mesh {
    let mut mesh = image.map_or_else(Mesh::default, Mesh::with_texture);
    let centre = frame.center();
    for (out, inside) in around(centre, outer, sweep)
        .into_iter()
        .zip(around(centre, inner, sweep))
    {
        mesh.vertices.push(vertex(out, frame, image, color));
        mesh.vertices.push(vertex(inside, frame, image, color));
    }
    for step in 0..u32::from(STEPS) {
        let at = step * 2;
        mesh.add_triangle(at, at + 1, at + 2);
        mesh.add_triangle(at + 1, at + 3, at + 2);
    }
    mesh
}

/// A tube's shades: its edges and its middle, from the trough's colour,
/// darker at the edges and lighter in the middle; tinted, from the trough
/// with a dull cast of the fill's colour first.
fn tube_shades(track: Track, paint: &Paint) -> (Color32, Color32) {
    let base = match track {
        Track::Tinted => paint.trough.lerp_to_gamma(paint.fill, 0.22),
        Track::Tube | Track::Ghost => paint.trough,
    };
    (
        base.lerp_to_gamma(Color32::BLACK, 0.45),
        base.lerp_to_gamma(Color32::WHITE, 0.14),
    )
}

/// A band about `frame`'s middle shaded across its width: `edge` at its
/// outer and inner edges, `middle` between.
fn tube_ring(frame: Rect, (inner, outer): (f32, f32), (edge, middle): (Color32, Color32)) -> Mesh {
    let mut mesh = Mesh::default();
    let centre = frame.center();
    let mid = f32::midpoint(inner, outer);
    for step in 0..=STEPS {
        let angle = TAU * f32::from(step) / f32::from(STEPS);
        let direction = Vec2::angled(angle);
        for (radius, color) in [(outer, edge), (mid, middle), (inner, edge)] {
            mesh.vertices.push(Vertex {
                pos: centre + radius * direction,
                uv: WHITE_UV,
                color,
            });
        }
    }
    for step in 0..u32::from(STEPS) {
        let at = step * 3;
        for row in 0..2 {
            let (a, b) = (at + row, at + row + 3);
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(a + 1, b + 1, b);
        }
    }
    mesh
}

/// A bar `frame` shaded across its width: `edge` along its two long sides,
/// `middle` down its centre line; across its height for a bar lying
/// across, across its width for one upright.
fn tube_bar(frame: Rect, fills: Fills, (edge, middle): (Color32, Color32)) -> Mesh {
    let mut mesh = Mesh::default();
    let (starts, ends) = if fills.upright() {
        (
            [frame.left_top(), frame.center_top(), frame.right_top()],
            [
                frame.left_bottom(),
                frame.center_bottom(),
                frame.right_bottom(),
            ],
        )
    } else {
        (
            [frame.left_top(), frame.left_center(), frame.left_bottom()],
            [
                frame.right_top(),
                frame.right_center(),
                frame.right_bottom(),
            ],
        )
    };
    let shades = [edge, middle, edge];
    for (at, color) in starts
        .into_iter()
        .chain(ends)
        .zip(shades.into_iter().cycle())
    {
        mesh.vertices.push(Vertex {
            pos: at,
            uv: WHITE_UV,
            color,
        });
    }
    for row in 0..2 {
        let (a, b) = (row, row + 3);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(a + 1, b + 1, b);
    }
    mesh
}

/// A corner of a mesh: coloured, or showing the image at its place
/// multiplied by the colour.
fn vertex(at: Pos2, frame: Rect, image: Option<TextureId>, color: Color32) -> Vertex {
    match image {
        Some(_) => Vertex {
            pos: at,
            uv: uv(at, frame),
            color,
        },
        None => Vertex {
            pos: at,
            uv: WHITE_UV,
            color,
        },
    }
}

/// `at`'s place in `whole`, 0 to 1 each way.
fn uv(at: Pos2, whole: Rect) -> Pos2 {
    pos2(
        (at.x - whole.min.x) / whole.width(),
        (at.y - whole.min.y) / whole.height(),
    )
}
