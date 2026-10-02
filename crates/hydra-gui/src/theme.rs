//! The palette as egui draws it: a token's colour, and the one place in this
//! crate a colour is made from a palette.
//!
//! Blueprint: Cena's `cena-gui/src/theme.rs`, the bare palette alone:
//! wearing a theme, its shape and type, and the theme editor are a later
//! step. Every widget asks here for a colour by its meaning ([`color`]) and
//! never writes one, so that step changes this file and not the widgets.

use egui::{Color32, FontId, Stroke, TextStyle, Visuals};
use hydra_ui::theme::{Palette, Rgb};

pub(crate) use hydra_ui::theme::Token as T;

/// A control's corner radius, in points: Hydra's before it had themes.
pub(crate) const CORNER: u8 = 3;

/// The palette in force: the bare one, until themes come.
pub(crate) fn palette(_ctx: &egui::Context) -> Palette {
    Palette::bare()
}

/// The story's font, as `style` has it.
pub(crate) fn story_font(style: &egui::Style) -> FontId {
    TextStyle::Body.resolve(style)
}

/// A control's corner radius, as a painter takes it.
pub(crate) fn corner(_ctx: &egui::Context) -> f32 {
    f32::from(CORNER)
}

/// `token`'s colour, in the palette in force for `ctx`.
pub(crate) fn color(ctx: &egui::Context, token: T) -> Color32 {
    rgb(palette(ctx).get(token))
}

/// Set egui's visuals from the palette, so every stock control follows it.
pub(crate) fn wear(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();
    style.visuals = visuals(&palette(ctx));
    ctx.set_global_style(style);
}

/// egui's visuals from `palette`: dark or light by its canvas, the
/// surfaces on every control, the text and lines, the selection, the
/// link, a warning and a wrong.
pub(crate) fn visuals(palette: &Palette) -> Visuals {
    let of = |token| rgb(palette.get(token));
    let (canvas, surface, raised, inset) =
        (of(T::Canvas), of(T::Surface), of(T::Raised), of(T::Inset));
    let (line, strong, text, muted) = (of(T::Line), of(T::LineStrong), of(T::Text), of(T::Muted));
    let dark = readable_on(canvas) == Color32::WHITE;
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.override_text_color = Some(text);
    visuals.weak_text_color = Some(muted);
    visuals.window_fill = canvas;
    visuals.panel_fill = canvas;
    visuals.faint_bg_color = surface;
    visuals.extreme_bg_color = inset;
    visuals.code_bg_color = inset;
    visuals.window_stroke = Stroke::new(1.0, strong);
    visuals.hyperlink_color = of(T::Link);
    visuals.warn_fg_color = of(T::Warning);
    visuals.error_fg_color = of(T::Wrong);
    visuals.selection.bg_fill = of(T::Selection);
    visuals.selection.stroke = Stroke::new(1.0, text);
    let widgets = &mut visuals.widgets;
    for (state, fill, edge) in [
        (&mut widgets.noninteractive, canvas, line),
        (&mut widgets.inactive, surface, line),
        (&mut widgets.hovered, raised, strong),
        (&mut widgets.active, raised, strong),
        (&mut widgets.open, surface, line),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(state.bg_stroke.width.max(1.0), edge);
        state.fg_stroke = Stroke::new(state.fg_stroke.width, text);
    }
    widgets.noninteractive.fg_stroke.color = muted;
    visuals
}

/// A palette's colour as egui's.
pub(crate) fn rgb([red, green, blue]: Rgb) -> Color32 {
    Color32::from_rgb(red, green, blue)
}

/// Black or white, whichever reads on `behind`: by its luminance, the ITU
/// weights.
pub(crate) fn readable_on(behind: Color32) -> Color32 {
    let [r, g, b, _] = behind.to_array();
    let luminance = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
    if luminance > 140.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_its_bare_colour() {
        let ctx = egui::Context::default();
        assert_eq!(color(&ctx, T::Health), Color32::from_rgb(0xcd, 0x4d, 0x4d));
        assert_eq!(color(&ctx, T::Accent), rgb(T::Accent.bare()));
    }

    #[test]
    fn the_bare_palette_is_dark_and_sets_the_visuals() {
        let visuals = visuals(&Palette::bare());
        assert!(visuals.dark_mode);
        assert_eq!(visuals.panel_fill, rgb(T::Canvas.bare()));
        assert_eq!(visuals.override_text_color, Some(rgb(T::Text.bare())));
    }

    #[test]
    fn text_on_a_colour_is_black_or_white_as_reads() {
        assert_eq!(readable_on(Color32::WHITE), Color32::BLACK);
        assert_eq!(readable_on(Color32::BLACK), Color32::WHITE);
    }
}
