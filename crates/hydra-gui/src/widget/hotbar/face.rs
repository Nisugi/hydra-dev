//! A button's icon drawn on its face: a sheet's cell, or an image scaled to
//! fit keeping its shape; the whole face with `icon`, or a square at the
//! left with its label beside it with `icon_and_label`; grey when the icon
//! says, or the button is dimmed; and its border, one colour or two run
//! one way into the other.

use std::path::PathBuf;

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use hydra_ui::hotbar::{GradientDir, Icon, IconMode, Look, Sheets};

/// The icons folder and its sheets, and the bar's icons' edge.
#[derive(Clone, Debug, Default)]
pub(crate) struct Icons {
    pub(crate) dir: PathBuf,
    pub(crate) sheets: Sheets,
    /// The bar's icons' edge in points; as big as a button allows when
    /// none.
    pub(crate) size: Option<u32>,
}

/// Where a face's label goes once its icon is drawn.
pub(super) enum Label {
    /// Over the whole face: it has no icon, or its icon could not be drawn.
    Whole,
    /// Here, beside its icon.
    In(Rect),
    /// Nowhere: its icon is its face.
    Not,
}

/// The icon `look` shows, drawn in `inner` with `painter` at `opacity`:
/// where its label goes.
pub(super) fn icon(
    painter: &egui::Painter,
    inner: Rect,
    look: &Look,
    icons: &Icons,
    opacity: f32,
) -> Label {
    let Some(icon) = look.icon.as_ref().filter(|_| look.face != IconMode::Text) else {
        return Label::Whole;
    };
    let Some((texture, uv)) = texture(painter.ctx(), icon, icons, look.dim) else {
        return Label::Whole;
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "an icon is a few hundred points"
    )]
    let most = icons.size.map_or(f32::INFINITY, |size| size as f32);
    let (place, label) = if look.face == IconMode::IconAndLabel {
        {
            let edge = inner.height().min(inner.width() / 2.0).min(most);
            let place = Rect::from_min_size(
                Pos2::new(inner.left(), inner.center().y - edge / 2.0),
                Vec2::splat(edge),
            );
            let rest = Rect::from_min_max(
                Pos2::new(place.right() + 4.0, inner.top()),
                inner.right_bottom(),
            );
            (place, Label::In(rest))
        }
    } else {
        let edge = inner.width().min(inner.height()).min(most);
        (
            Rect::from_center_size(inner.center(), Vec2::splat(edge)),
            Label::Not,
        )
    };
    // An image keeps its shape inside the square; a cell is square.
    let size = texture.size_vec2() * uv.size();
    let scale = (place.width() / size.x).min(place.height() / size.y);
    let drawn = Rect::from_center_size(place.center(), size * scale);
    let tint = Color32::WHITE.gamma_multiply(if look.dim { 0.6 } else { 1.0 } * opacity);
    painter.image(texture.id(), drawn, uv, tint);
    border(painter, drawn, icon, opacity);
    label
}

/// `icon` drawn in `place` keeping its shape, grey when it says or `grey`,
/// at `opacity`, with its border: `false` when its picture is not there to
/// draw yet, or at all.
pub(crate) fn paint_icon(
    painter: &egui::Painter,
    place: Rect,
    icon: &Icon,
    icons: &Icons,
    (grey, opacity): (bool, f32),
) -> bool {
    let Some((texture, uv)) = texture(painter.ctx(), icon, icons, grey) else {
        return false;
    };
    let size = texture.size_vec2() * uv.size();
    let scale = (place.width() / size.x).min(place.height() / size.y);
    let drawn = Rect::from_center_size(place.center(), size * scale);
    painter.image(
        texture.id(),
        drawn,
        uv,
        Color32::WHITE.gamma_multiply(opacity),
    );
    border(painter, drawn, icon, opacity);
    true
}

/// The texture `icon` is drawn from, grey when it says or `dim`, and the
/// part of it that is the icon.
fn texture(
    context: &egui::Context,
    icon: &Icon,
    icons: &Icons,
    dim: bool,
) -> Option<(egui::TextureHandle, Rect)> {
    let (file, cell) = hydra_ui::hotbar::source(&icon.art, &icons.dir, &icons.sheets)?;
    let file = file.to_string_lossy();
    let texture = if icon.grayscale || dim {
        crate::pictures::grey_picture(context, &file)
    } else {
        crate::pictures::picture(context, &file)
    }?;
    let uv = match cell {
        None => Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Some((cell, edge)) => {
            let [width, height] = texture.size();
            let size = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
            let [left, top, right, bottom] = hydra_ui::hotbar::cell_in(cell, edge, size)?;
            Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom))
        }
    };
    Some((texture, uv))
}

fn colour(hex: Option<&String>) -> Option<Color32> {
    hex.and_then(|hex| hydra_ui::theme::parse_hex(hex))
        .map(|[red, green, blue]| Color32::from_rgb(red, green, blue))
}

/// The icon's border over `rect`, when it has one.
fn border(painter: &egui::Painter, rect: Rect, icon: &Icon, opacity: f32) {
    let Some(start) = colour(icon.border.as_ref()) else {
        return;
    };
    let width = f32::from(icon.border_width.unwrap_or(2).clamp(1, 10));
    let start = start.gamma_multiply(opacity);
    let Some(end) = colour(icon.border_end.as_ref()).map(|end| end.gamma_multiply(opacity)) else {
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(width, start),
            egui::StrokeKind::Inside,
        );
        return;
    };
    painter.add(ring(rect, width, (start, end), icon.border_dir));
}

/// A border `width` wide inside `rect`, run from `start` to `end` along
/// `dir`: a ring of eight pieces, each corner and each side's middle its
/// own colour.
fn ring(rect: Rect, width: f32, (start, end): (Color32, Color32), dir: GradientDir) -> Mesh {
    let around = |rect: Rect| {
        let (min, max, mid) = (rect.min, rect.max, rect.center());
        [
            Pos2::new(min.x, min.y),
            Pos2::new(mid.x, min.y),
            Pos2::new(max.x, min.y),
            Pos2::new(max.x, mid.y),
            Pos2::new(max.x, max.y),
            Pos2::new(mid.x, max.y),
            Pos2::new(min.x, max.y),
            Pos2::new(min.x, mid.y),
        ]
    };
    let shade = |at: Pos2| {
        let u = ((at.x - rect.min.x) / rect.width().max(1.0)).clamp(0.0, 1.0);
        let v = ((at.y - rect.min.y) / rect.height().max(1.0)).clamp(0.0, 1.0);
        let t = match dir {
            GradientDir::Horizontal => u,
            GradientDir::Vertical => v,
            GradientDir::DiagonalDown => u.midpoint(v),
            GradientDir::DiagonalUp => u.midpoint(1.0 - v),
            GradientDir::Radial => ((u - 0.5).hypot(v - 0.5) / 0.5_f32.hypot(0.5)).min(1.0),
            GradientDir::Square => ((u - 0.5).abs().max((v - 0.5).abs()) * 2.0).min(1.0),
        };
        lerp(start, end, t)
    };
    let mut mesh = Mesh::default();
    let (outer, inner) = (around(rect), around(rect.shrink(width)));
    for (outer, inner) in outer.iter().zip(inner) {
        for at in [*outer, inner] {
            mesh.vertices.push(Vertex {
                pos: at,
                uv: WHITE_UV,
                color: shade(at),
            });
        }
    }
    for piece in 0..8_u32 {
        let (here, next) = (piece * 2, ((piece + 1) % 8) * 2);
        mesh.add_triangle(here, here + 1, next);
        mesh.add_triangle(next, here + 1, next + 1);
    }
    mesh
}

/// `start` run `t` of the way to `end`.
fn lerp(start: Color32, end: Color32, t: f32) -> Color32 {
    let mix = |from: u8, to: u8| {
        let mixed = f32::from(from) + (f32::from(to) - f32::from(from)) * t;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a channel, clamped to a byte"
        )]
        let mixed = mixed.round().clamp(0.0, 255.0) as u8;
        mixed
    };
    Color32::from_rgba_premultiplied(
        mix(start.r(), end.r()),
        mix(start.g(), end.g()),
        mix(start.b(), end.b()),
        mix(start.a(), end.a()),
    )
}
