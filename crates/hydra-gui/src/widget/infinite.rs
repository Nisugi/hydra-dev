//! The injury doll's **Infinite** style: `gs_studio`'s puppet, posed and
//! moving as the character is.
//!
//! `gs_studio` takes the game's words, not Hydra's types (`gs_field`'s
//! `DollState::from_game`): each part's wound and scar by the injury
//! window's id, and the names of what the character is under. So this is an
//! adapter and nothing more. The feet it folds into the legs itself. The
//! character is drawn as one of the playable races' figures `gs_studio`
//! installed in Hydra's data folder (`global/bodies` and `global/puppets`:
//! `gs-studio --install-doll <data folder>`), the one the player chose
//! ([`races`]), the first with none chosen: a modelled body, drawn as its
//! trained splats.
//!
//! Built only with the `doll-infinite` feature, on by default. Each doll is its
//! own view of `gs_studio`'s GPU pass, named for its widget, so two characters'
//! dolls in one frame do not draw over each other. Where there is no figure
//! (none installed), or it cannot be drawn, the widget falls back to the Doll.

use std::sync::Arc;

use gs_field::doll_roster::DollRace;
use gs_field::doll_sky::{DollSky, display, doll_sky, hex_linear};
use gs_field::doll_state::DollState;
use gs_field::lighting::Sky;
use gs_field_egui::creature_puppet::PuppetCache;
use gs_field_egui::{doll_view, field_gpu};
use hydra_model::GameState;

use super::Clicked;
use super::doll::{Backdrop, DollLook};

/// The strip under the doll that its facing slider takes, points.
const SLIDER_HEIGHT: f32 = 20.0;

/// The playable races `gs_studio` installed in Hydra's data folder, each
/// with its figures in their order.
pub(crate) fn races() -> Vec<DollRace> {
    gs_field::doll_roster::races()
}

/// The figure (its form) drawn for `chosen`: that one where it is one of
/// `races`', else the first race's first; none where there are none.
pub(crate) fn figure(races: &[DollRace], chosen: Option<&str>) -> Option<String> {
    let mut all = races.iter().flat_map(|race| &race.figures);
    let first = all.clone().next();
    chosen
        .and_then(|chosen| all.find(|one| one.form == chosen))
        .or(first)
        .map(|one| one.form.clone())
}

/// The light and background the doll stands in, as `look` asks: a steady
/// day, `gs_studio`'s display, or the display's lights over black or one
/// colour. The doll view draws a flat colour dimmed (its sky at 0.55, its
/// ground at 0.7) with a vignette toward the corners, so the colour is
/// raised by as much first: the middle of the window shows the colour as
/// picked.
fn sky(look: Option<&DollLook>) -> DollSky {
    let look = look.cloned().unwrap_or_default();
    let solid = |rgb: [f32; 3]| DollSky {
        sky_top: rgb.map(|c| c / 0.55),
        sky_horizon: rgb.map(|c| c / 0.55),
        ground: rgb.map(|c| c / 0.7),
        ..display()
    };
    match look.backdrop {
        Backdrop::Day => doll_sky(None, &Sky::default(), true),
        Backdrop::Display => display(),
        Backdrop::Black => solid([0.0; 3]),
        Backdrop::Colour => solid(hex_linear(look.colour.as_deref().unwrap_or("#000000"))),
    }
}

/// What the character is, as `gs_studio` reads it.
fn doll_state(state: &GameState) -> DollState {
    let injuries = &state.character.injuries;
    let wounds = injuries
        .iter()
        .filter(|(_, injury)| injury.wound > 0)
        .map(|(part, injury)| (part.as_str(), injury.wound));
    let scars = injuries
        .iter()
        .filter(|(_, injury)| injury.scar > 0)
        .map(|(part, injury)| (part.as_str(), injury.scar));
    let now = state.game_time_now();
    let statuses = state
        .status
        .iter()
        .filter(|(_, on)| *on)
        .map(|(name, _)| name)
        .chain(
            state
                .effects
                .in_category("Debuffs")
                .filter(|(id, _)| {
                    now.is_none_or(|now| state.effects.active_in("Debuffs", id, now) != Some(false))
                })
                .map(|(_, effect)| effect.text.as_str()),
        );
    DollState::from_game(wounds, scars, statuses)
}

/// Draw the puppet for `state` in what is left of `ui`, as the doll `id`
/// looking as `look` says, with the facing slider under it, and its
/// injuries in words over it while it is held with the left button;
/// `false` when it could not be, and nothing was. The slider moved = a
/// `Clicked::Set` of the widget's `facing`.
pub(super) fn infinite(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    id: egui::Id,
    look: Option<&DollLook>,
) -> (bool, Option<Clicked>) {
    let chosen = look.and_then(|look| look.figure.as_deref());
    let Some(state) = state else {
        return (false, None);
    };
    let Some(form) = figure(&races(), chosen) else {
        return (false, None);
    };
    let whole = ui.available_rect_before_wrap();
    let (rect, strip) = whole.split_top_bottom_at_y(whole.max.y - SLIDER_HEIGHT);
    let facing = look.and_then(|look| look.facing).unwrap_or(0);
    let context = ui.ctx().clone();
    let form: Arc<str> = context.data_mut(|data| {
        data.get_temp_mut_or_insert_with(egui::Id::new(("infinite-form", &form)), || {
            Arc::<str>::from(form.as_str())
        })
        .clone()
    });
    let doll = doll_state(state);
    let sky = sky(look);
    let shared = PuppetCache::shared(&context);
    let mut cache = shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // The widget's own name, for its breathing and its turns, and its own
    // view of the pass.
    let name = format!("doll:{}", id.value());
    let key = doll_view::key_for(&doll).with_facing(f32::from(facing));
    let drawn = doll_view::paint_in_view(
        ui,
        rect,
        &mut cache,
        &form,
        key,
        &sky,
        Some(&name),
        field_gpu::available(&context),
        id.value(),
    );
    drop(cache);
    if !drawn {
        return (false, None);
    }
    // Held with the left button, the puppet gives way to its injuries in
    // words, the Text style's, while the button is down.
    let held = ui.interact(rect, id.with("infinite-hold"), egui::Sense::drag());
    if held.is_pointer_button_down_on() {
        in_words(ui, rect, state);
    }
    // The slider: the middle faces the viewer, right turns its front to
    // the right. Dragging sets the widget's own setting, so it is kept.
    // Centred under the puppet, whatever the strip's width.
    let mut deg = facing;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(strip));
    let width = (strip.width() - 8.0).max(20.0);
    child.spacing_mut().slider_width = width;
    let slid = child
        .horizontal(|ui| {
            // Drawn as a slider is anywhere else, only moved over to sit
            // in the middle of the strip.
            ui.add_space((strip.width() - width) / 2.0);
            ui.add(
                egui::Slider::new(&mut deg, -180..=180)
                    .show_value(false)
                    .step_by(5.0),
            )
        })
        .inner;
    let slid = slid.on_hover_text(format!(
        "Turned {deg}\u{b0}: drag to turn the doll, 0 faces you"
    ));
    let set = (slid.changed() && deg != facing).then(|| Clicked::Set {
        key: "facing".to_owned(),
        to: deg.to_string(),
    });
    (true, set)
}

/// The injuries in words over `rect`, on a dimmed sheet so they read over
/// the puppet: what the Text style says, shown while the puppet is held.
fn in_words(ui: &mut egui::Ui, rect: egui::Rect, state: &GameState) {
    let sheet = ui.visuals().window_fill.gamma_multiply(0.85);
    ui.painter().rect_filled(rect, 4.0, sheet);
    let inner = rect.shrink(6.0);
    let mut words = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    words.set_clip_rect(inner);
    super::doll_text::text(&mut words, Some(&state.character.injuries));
}

/// `gs_studio`'s GPU pass, set up once as the window opens: without it the
/// puppet is drawn unlit on grey. And `gs_studio`'s own files kept in
/// Hydra's data folder, not the library's default one.
pub(crate) fn open(creation: &eframe::CreationContext<'_>, data: &std::path::Path) {
    gs_field::data_dirs::set_base_dir(data.to_path_buf());
    if let Some(render) = &creation.wgpu_render_state {
        field_gpu::init(&creation.egui_ctx, render);
    }
}

#[cfg(test)]
mod tests {
    use super::{doll_state, figure, sky};
    use crate::widget::doll::{Backdrop, DollLook};

    /// The doll stands in the day, the display, or the display's light
    /// over black or the colour picked.
    #[test]
    fn the_doll_stands_before_the_chosen_backdrop() {
        let with = |backdrop, colour: Option<&str>| DollLook {
            backdrop,
            colour: colour.map(str::to_owned),
            ..DollLook::default()
        };
        assert!(!sky(None).indoor, "a day outdoors");
        assert!(sky(Some(&with(Backdrop::Display, None))).indoor);
        let black = sky(Some(&with(Backdrop::Black, None)));
        let dark = |c: [f32; 3]| c.iter().all(|c| c.abs() < f32::EPSILON);
        assert!(dark(black.sky_top) && dark(black.ground), "{black:?}");
        assert!(!black.lights.is_empty(), "lit all the same");
        let red = sky(Some(&with(Backdrop::Colour, Some("#ff0000"))));
        assert!(red.sky_top[0] > 1.0 && red.sky_top[1] == 0.0, "{red:?}");
        assert!(
            dark(sky(Some(&with(Backdrop::Colour, None))).sky_top),
            "black with no colour"
        );
    }
    use hydra_model::GameState;
    use hydra_protocol::Frame;

    /// The doll is the figure the player chose of the races `gs_studio`
    /// installed, the first when none was chosen or the chosen one is
    /// gone, and nothing when there are none.
    #[test]
    fn the_doll_is_the_chosen_figure() {
        use gs_field::doll_roster::{DollFigure, DollRace, FigureDraw, FigureKind};
        let one = |form: &str, variant: &str| DollFigure {
            form: form.to_owned(),
            label: variant.to_owned(),
            kind: FigureKind::Race,
            draw: FigureDraw::Splats,
            order: 100,
            made_splats: None,
            race: Some("Half-elf".to_owned()),
            variant: variant.to_owned(),
        };
        let races = [DollRace {
            name: "Half-elf".to_owned(),
            figures: vec![
                one("half_elf_male", "Male"),
                one("grid_figure", "Male - grid"),
            ],
        }];
        assert_eq!(
            figure(&races, Some("grid_figure")).as_deref(),
            Some("grid_figure")
        );
        assert_eq!(figure(&races, None).as_deref(), Some("half_elf_male"));
        assert_eq!(
            figure(&races, Some("humanoid")).as_deref(),
            Some("half_elf_male")
        );
        assert_eq!(figure(&[], Some("half_elf_male")), None);
    }

    /// The character's wounds, scars and what it is under, as `gs_studio`
    /// reads them: its foot on its leg, its stun and its debuff.
    #[test]
    fn the_character_is_told_to_gs_studio_in_its_words() {
        let mut state = GameState::default();
        let image = |part: &str, name: &str| Frame::InjuryImage {
            id: part.to_owned(),
            name: name.to_owned(),
            dialog: Some("injuries".to_owned()),
            attrs: Vec::new(),
        };
        state.apply(&image("leftFoot", "Injury2"));
        state.apply(&image("chest", "Scar1"));
        state.status.set("stunned", true);
        state.status.set("prone", false);
        let told = doll_state(&state);
        assert!(
            told.wounds
                .iter()
                .any(|(part, rank)| part == "leftLeg" && *rank == 2),
            "{told:?}"
        );
        assert!(
            told.scars
                .iter()
                .any(|(part, rank)| part == "chest" && *rank == 1),
            "{told:?}"
        );
        let status = |s| told.statuses.has(s);
        assert!(status(gs_field::doll_state::Status::Stunned), "{told:?}");
        assert!(
            !status(gs_field::doll_state::Status::Prone),
            "not on: {told:?}"
        );
    }
}
