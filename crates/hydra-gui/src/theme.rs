//! The palette as egui draws it: a token's colour, the theme worn, and the
//! one place in this crate a colour is made from a palette.
//!
//! Every widget asks here for a colour by its meaning ([`color`]) and never
//! writes one. The app [`wear`]s a theme: its outfit is kept in egui's own
//! data, where [`palette`] reads it, and egui's visuals are set from its
//! surfaces and text, so every stock control follows. Until one is worn,
//! [`palette`] answers with a bare palette ([`Palette::bare`]).

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Visuals};
use hydra_ui::theme::{Buttons, Face, Outfit, Palette, Rgb, Shape, Type};

pub(crate) use hydra_ui::theme::Token as T;

/// Where the outfit worn is kept in egui's data.
fn key() -> egui::Id {
    egui::Id::new("theme")
}

/// The outfit worn for the window `ctx` is drawing: its character's own
/// ([`wearing`]), else Hydra's, else Hydra's before it had themes. Shared,
/// not copied: a frame asks for it at every colour it draws.
pub(crate) fn outfit(ctx: &egui::Context) -> Arc<Outfit> {
    let viewport = ctx.viewport_id();
    ctx.data(|data| {
        data.get_temp::<Arc<Outfit>>(key().with(viewport))
            .or_else(|| data.get_temp::<Arc<Outfit>>(key()))
    })
    .unwrap_or_default()
}

/// The palette in force for what `ctx` is drawing.
pub(crate) fn palette(ctx: &egui::Context) -> Palette {
    outfit(ctx).palette.clone()
}

/// The story's text style: the theme's story font at its story size.
pub(crate) fn story_style() -> TextStyle {
    TextStyle::Name("story".into())
}

/// The story's font, as `style` has it; the body's where no theme set it.
pub(crate) fn story_font(style: &egui::Style) -> FontId {
    style
        .text_styles
        .get(&story_style())
        .cloned()
        .unwrap_or_else(|| TextStyle::Body.resolve(style))
}

/// The family a theme's font `named` is drawn in: its own once egui has it
/// (`families`, [`crate::fonts::loaded`]), else `or`.
fn family(named: Option<&String>, or: FontFamily, families: &BTreeSet<String>) -> FontFamily {
    match named {
        Some(name) if families.contains(name) => FontFamily::Name(name.as_str().into()),
        _ => or,
    }
}

/// `style`'s text styles from `kind`: the UI's font at its size for the
/// body, the buttons and, scaled, the small and the headings; the fixed
/// width font at its size; and the story's ([`story_style`]). A font egui
/// does not have yet (`families`) is its own.
pub(crate) fn typed(style: &mut egui::Style, kind: &Type, families: &BTreeSet<String>) {
    let ui = family(kind.ui_font.as_ref(), FontFamily::Proportional, families);
    let story = family(
        kind.story_font.as_ref().or(kind.ui_font.as_ref()),
        FontFamily::Proportional,
        families,
    );
    let mono = family(kind.mono_font.as_ref(), FontFamily::Monospace, families);
    let scale = kind.ui_size / 13.0;
    style.text_styles = [
        (TextStyle::Small, FontId::new(9.0 * scale, ui.clone())),
        (TextStyle::Body, FontId::new(kind.ui_size, ui.clone())),
        (TextStyle::Button, FontId::new(kind.ui_size, ui.clone())),
        (TextStyle::Heading, FontId::new(18.0 * scale, ui)),
        (TextStyle::Monospace, FontId::new(kind.mono_size, mono)),
        (story_style(), FontId::new(kind.story_size, story)),
    ]
    .into();
}

/// The face a widget of kind `key` draws its words in: the theme's for the
/// kind, with `own`, the widget's own page's, over it; `None` when neither
/// says anything.
pub(crate) fn face(ctx: &egui::Context, key: &str, own: Option<&Face>) -> Option<Face> {
    let outfit = outfit(ctx);
    let theirs = outfit.kind.widgets.get(key).cloned().unwrap_or_default();
    let face = own.map_or_else(|| theirs.clone(), |own| theirs.under(own));
    (!face.is_empty()).then_some(face)
}

/// `style` with `face` worn for one widget: its body, buttons and story in
/// the face's font and size, where it sets them.
pub(crate) fn faced(style: &mut egui::Style, face: &Face, families: &BTreeSet<String>) {
    for text in [TextStyle::Body, TextStyle::Button, story_style()] {
        let mut font = text.resolve(style);
        if let Some(size) = face.size {
            font.size = size;
        }
        if face.font.is_some() {
            font.family = family(face.font.as_ref(), font.family.clone(), families);
        }
        style.text_styles.insert(text, font);
    }
}

/// Points added between two lines of the story and its streams.
pub(crate) fn line_spacing(ctx: &egui::Context) -> f32 {
    outfit(ctx).kind.line_spacing
}

/// The shape in force for what `ctx` is drawing.
pub(crate) fn shape(ctx: &egui::Context) -> Shape {
    outfit(ctx).shape
}

/// The corner radius of what Hydra draws in a pane -- an indicator, a
/// compass cell, a find's hit, the window in use's outline -- as a painter
/// takes it.
pub(crate) fn corner(ctx: &egui::Context) -> f32 {
    f32::from(shape(ctx).corners.panes)
}

/// A bar's corner radius.
pub(crate) fn bar_corner(ctx: &egui::Context) -> CornerRadius {
    CornerRadius::same(shape(ctx).corners.bars)
}

/// The height of a cell's tab strip: the theme's title height, or `line`.
pub(crate) fn tab_height(ctx: &egui::Context, line: f32) -> f32 {
    let height = shape(ctx).title_height;
    if height > 0.0 { height } else { line }
}

/// `token`'s colour, in the palette in force for `ctx`.
pub(crate) fn color(ctx: &egui::Context, token: T) -> Color32 {
    rgb(palette(ctx).get(token))
}

/// Wear `outfit`: every token answers from its palette, and egui's style
/// is set from it -- the visuals from its surfaces and text, the corners,
/// edges, spacing and buttons from its shape -- so every stock control
/// follows.
pub(crate) fn wear(ctx: &egui::Context, outfit: &Outfit) {
    ctx.data_mut(|data| data.insert_temp(key(), Arc::new(outfit.clone())));
    let style = style(ctx, outfit);
    // egui keeps a style for dark and one for light and picks by its own
    // theme; ours decides which, so the computer's mode changing does not
    // swap the visuals out from under the palette.
    let theme = if style.visuals.dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(theme);
    ctx.set_style_of(theme, style);
}

/// egui's style for `outfit`: its visuals from the palette, its shape and
/// its type, in the fonts egui has now.
fn style(ctx: &egui::Context, outfit: &Outfit) -> egui::Style {
    let mut style = (*ctx.global_style()).clone();
    style.visuals = visuals(&outfit.palette);
    shaped(&mut style, &outfit.shape);
    typed(&mut style, &outfit.kind, &crate::fonts::loaded(ctx));
    style
}

/// `outfit` worn by the window `ctx` is drawing until the [`Worn`] is
/// dropped: the outfit answers for that window, and egui's style is the
/// outfit's meanwhile and put back after, so a play window wears its
/// character's own theme while the rest wear Hydra's. With no outfit,
/// nothing changes.
pub(crate) fn wearing(ctx: &egui::Context, outfit: Option<&Outfit>) -> Option<Worn> {
    let outfit = outfit?;
    let viewport = ctx.viewport_id();
    let theme = ctx.theme();
    let before = ctx.global_style();
    let style = style(ctx, outfit);
    ctx.data_mut(|data| data.insert_temp(key().with(viewport), Arc::new(outfit.clone())));
    ctx.set_style_of(theme, style);
    Some(Worn {
        ctx: ctx.clone(),
        viewport,
        theme,
        before,
    })
}

/// An outfit worn by one window, put off when dropped.
pub(crate) struct Worn {
    ctx: egui::Context,
    viewport: egui::ViewportId,
    theme: egui::Theme,
    before: std::sync::Arc<egui::Style>,
}

impl Drop for Worn {
    fn drop(&mut self) {
        self.ctx.set_style_of(self.theme, (*self.before).clone());
        self.ctx
            .data_mut(|data| data.remove::<Arc<Outfit>>(key().with(self.viewport)));
    }
}

/// `style`, from egui's own spacing, given `shape`: each kind's corners,
/// the edges' width, the room inside a window's edge, the density, the
/// scrollbar, the shadows, and how a button is drawn at rest.
pub(crate) fn shaped(style: &mut egui::Style, shape: &Shape) {
    let factor = shape.density.factor();
    let plain = egui::style::Spacing::default();
    let spacing = &mut style.spacing;
    spacing.item_spacing = plain.item_spacing * factor;
    spacing.button_padding = plain.button_padding * factor;
    spacing.scroll.bar_width = shape.scrollbar;
    spacing.window_margin =
        egui::Margin::same(i8::try_from(shape.window_margin).unwrap_or(i8::MAX));
    let visuals = &mut style.visuals;
    let windows = CornerRadius::same(shape.corners.windows);
    visuals.window_corner_radius = windows;
    visuals.menu_corner_radius = windows;
    visuals.window_stroke.width = shape.stroke;
    if !shape.shadows {
        visuals.window_shadow = egui::Shadow::NONE;
        visuals.popup_shadow = egui::Shadow::NONE;
    }
    let controls = CornerRadius::same(shape.corners.controls);
    for state in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        state.corner_radius = controls;
        state.bg_stroke.width = shape.stroke;
    }
    // A button's ground at rest is egui's weak fill; under the pointer it
    // fills in every style.
    let rest = &mut visuals.widgets.inactive;
    match shape.buttons {
        Buttons::Filled => {}
        Buttons::Outlined => rest.weak_bg_fill = Color32::TRANSPARENT,
        Buttons::Flat => {
            rest.weak_bg_fill = Color32::TRANSPARENT;
            rest.bg_stroke = Stroke::NONE;
        }
    }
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

    /// A theme worn answers every token, and sets egui's visuals light or
    /// dark by its canvas.
    #[test]
    fn a_theme_worn_is_the_palette_in_force() {
        let ctx = egui::Context::default();
        let themes = hydra_ui::theme::Themes::built_in();
        let light = themes
            .outfit(hydra_ui::theme::Theme::LIGHT)
            .expect("built in");
        wear(&ctx, &light);
        assert_eq!(palette(&ctx), light.palette);
        assert!(!ctx.global_style().visuals.dark_mode);
        assert_eq!(ctx.theme(), egui::Theme::Light);
    }

    /// The shape reaches egui's style and Hydra's own corners; its defaults
    /// are what Hydra drew before.
    #[test]
    fn the_shape_reaches_egui_and_hydras_corners() {
        let ctx = egui::Context::default();
        assert!((corner(&ctx) - 3.0).abs() < f32::EPSILON, "as before");
        let mut style = egui::Style::default();
        let before = style.clone();
        shaped(&mut style, &Shape::default());
        assert_eq!(
            style.visuals.window_corner_radius,
            before.visuals.window_corner_radius
        );
        assert_eq!(
            style.visuals.widgets.inactive.corner_radius,
            before.visuals.widgets.inactive.corner_radius
        );
        assert_eq!(style.spacing.item_spacing, before.spacing.item_spacing);
        assert_eq!(style.spacing.window_margin, before.spacing.window_margin);

        let mut outfit = Outfit::default();
        outfit.shape.window_margin = 0;
        outfit.shape.corners.panes = 0;
        outfit.shape.corners.windows = 12;
        outfit.shape.density = hydra_ui::theme::Density::Roomy;
        outfit.shape.shadows = false;
        outfit.shape.buttons = Buttons::Flat;
        wear(&ctx, &outfit);
        assert!(corner(&ctx).abs() < f32::EPSILON);
        let style = ctx.global_style();
        assert_eq!(style.visuals.window_corner_radius, CornerRadius::same(12));
        assert_eq!(style.spacing.window_margin, egui::Margin::ZERO);
        assert_eq!(style.visuals.popup_shadow, egui::Shadow::NONE);
        assert_eq!(
            style.visuals.widgets.inactive.weak_bg_fill,
            Color32::TRANSPARENT
        );
        assert_eq!(style.visuals.widgets.inactive.bg_stroke, Stroke::NONE);
        assert!(style.spacing.item_spacing.y > before.spacing.item_spacing.y);
    }

    /// The type sets the text styles, naming only a font egui has; a
    /// widget's face lays its font and size over its kind's.
    #[test]
    fn the_type_sets_the_text_styles_and_a_face_is_laid_over() {
        let mut kind = Type::default();
        let mut plain = egui::Style::default();
        let before = plain.text_styles.clone();
        typed(&mut plain, &kind, &BTreeSet::new());
        assert_eq!(
            plain.text_styles.get(&TextStyle::Body),
            before.get(&TextStyle::Body)
        );
        assert_eq!(
            story_font(&plain),
            TextStyle::Body.resolve(&plain),
            "as before"
        );

        kind.story_font = Some("Hack2".to_owned());
        kind.story_size = 15.0;
        kind.mono_font = Some("Gone".to_owned());
        let families: BTreeSet<String> = ["Hack2".to_owned()].into();
        let mut style = egui::Style::default();
        typed(&mut style, &kind, &families);
        assert_eq!(
            story_font(&style),
            FontId::new(15.0, FontFamily::Name("Hack2".into()))
        );
        assert_eq!(
            TextStyle::Monospace.resolve(&style).family,
            FontFamily::Monospace,
            "a font egui does not have is its own"
        );
        faced(
            &mut style,
            &Face {
                font: None,
                size: Some(10.0),
            },
            &families,
        );
        assert_eq!(
            story_font(&style),
            FontId::new(10.0, FontFamily::Name("Hack2".into())),
            "its size, the story's font"
        );
        assert!((TextStyle::Body.resolve(&style).size - 10.0).abs() < f32::EPSILON);
    }

    #[test]
    fn text_on_a_colour_is_black_or_white_as_reads() {
        assert_eq!(readable_on(Color32::WHITE), Color32::BLACK);
        assert_eq!(readable_on(Color32::BLACK), Color32::WHITE);
    }
}
