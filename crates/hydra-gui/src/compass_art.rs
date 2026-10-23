//! A compass set's pictures, for the Compass widget: the rose at rest, and
//! over it a lit layer for each way out the room has.
//!
//! **A set is a folder**: `compass.toml`, `rose.png`, and a picture for each
//! way its `ways` lists, named by the way -- `n`, `ne`, `e`, `se`, `s`, `sw`,
//! `w`, `nw`, `up`, `down`, `out` -- each the rose's own size and drawn over
//! all of it:
//!
//! ```toml
//! layout = "hub"
//! ways = ["n", "ne", "e", "se", "s", "sw", "w", "nw", "up", "down", "out"]
//! ```
//!
//! A pack installs its set in the data folder's `global/images/compass/<set>/`
//! (`frames/packs.rs`), and a player's own set may go there too. A way the
//! file leaves out has no layer; a file that names no ways has all eleven.
//!
//! **Two layouts, read alike.** In a `hub` set the eight points meet at a
//! centre disc that is `out`, with `up` and `down` in a column beside them;
//! in a `column` set the points meet at a bare centre that is no way's, and
//! `out` is the disc in the column between `up` and `down`. Each way's
//! picture is where the art puts it, so Hydra draws and answers both the
//! same, and does not read `layout` at all.
//!
//! **A click goes to the way whose layer is most solid under the pointer.**
//! A point's glow reaches into its neighbours near the middle, so a layer a
//! click only touches does not say which way it is on; each way's own part
//! is solid where its glow is faint. Where no layer is solid enough, a
//! click goes nowhere.
//!
//! Until a set's file and its rose are read, and for a set that cannot be,
//! the compass is drawn in words (`widget/room.rs`).

use std::path::{Path, PathBuf};

use egui::{Color32, Pos2, Rect, Sense, pos2};
use hydra_model::GameState;
use hydra_ui::settings::{Row, RowKind, Value};
use serde::{Deserialize, Serialize};

/// The ways a set may light, as its files are named.
pub(crate) const WAYS: [&str; 11] = [
    "n", "ne", "e", "se", "s", "sw", "w", "nw", "up", "down", "out",
];

/// How solid a layer must be under the pointer for the pointer to be on its
/// way, out of 255: a glow's faint edge is not.
const SOLID: u8 = 32;

/// The key of the Compass widget's page row for its picture.
pub(crate) const PICTURE: &str = "compass_picture";

/// How a Compass widget is drawn, chosen on its page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CompassLook {
    /// The compass set it is drawn as, by its folder's path; none, in
    /// words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) picture: Option<String>,
}

/// Where packs install compass sets under the data folder `data`.
pub(crate) fn pool(data: &Path) -> PathBuf {
    data.join("global").join("images").join("compass")
}

/// Every compass set in `data`'s pool: each folder holding a
/// `compass.toml`, in name order.
pub(crate) fn sets(data: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(pool(data))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.join("compass.toml").is_file())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

/// What a set is called: its folder's name, words apart.
pub(crate) fn name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().replace('_', " "))
}

/// A set's file, as read: the ways it has layers for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Set {
    /// Its ways, each one [`WAYS`] names, in the file's order.
    pub(crate) ways: Vec<String>,
}

impl Set {
    /// Read from a set's `compass.toml`; a way it does not know is left
    /// out, and no ways at all means every one. None when it is not TOML.
    pub(crate) fn of_toml(text: &str) -> Option<Self> {
        let table = text.parse::<toml::Table>().ok()?;
        let named: Vec<String> = table
            .get("ways")
            .and_then(toml::Value::as_array)
            .map(|ways| {
                ways.iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_ascii_lowercase)
                    .filter(|way| WAYS.contains(&way.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        let ways = if named.is_empty() {
            WAYS.map(str::to_owned).to_vec()
        } else {
            named
        };
        Some(Self { ways })
    }
}

/// The Compass widget's page rows: its picture, words or a set.
pub(crate) fn rows(look: Option<&CompassLook>, sets: &[PathBuf]) -> Vec<Row> {
    let picture = look.and_then(|look| look.picture.clone());
    let mut choices = vec![(String::new(), "Words".to_owned())];
    choices.extend(
        sets.iter()
            .map(|path| (path.display().to_string(), name(path))),
    );
    vec![Row {
        key: PICTURE.to_owned(),
        label: "Picture".to_owned(),
        help: "Words, or a compass set: its rose, with each way out the room has lit. A set \
               is a folder in global/images/compass in Hydra's data folder, where a pack \
               puts it."
            .to_owned(),
        kind: RowKind::Choice(choices),
        value: Value::Text(picture.clone().unwrap_or_default()),
        here: picture.is_some(),
        from: None,
        needs: None,
    }]
}

/// `key`, the Compass widget's page row, set to `to` in `look`; back to
/// words with none.
///
/// # Errors
///
/// The key is not the compass's.
pub(crate) fn set(look: &mut CompassLook, key: &str, to: Option<&str>) -> Result<(), String> {
    if key != PICTURE {
        return Err(format!("The compass has no `{key}`."));
    }
    look.picture = to
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(str::to_owned);
    Ok(())
}

/// One way of a set, as drawn: what it is called, whether the room has it,
/// and how solid its layer is.
struct Layer {
    word: &'static str,
    open: bool,
    solid: Option<std::sync::Arc<crate::pictures::Solid>>,
}

/// What a set's compass did as it was drawn.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Drawn {
    /// The way a click went, if one did.
    pub(crate) went: Option<String>,
}

/// The compass for the character in `state`, drawn as the set in the
/// folder `dir`: the rose, each way the room has lit over it. A click on a
/// lit way goes that way when `goes`; never for another character's. None
/// when the set or its rose cannot be drawn yet, for the words compass
/// instead.
pub(crate) fn compass(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    dir: &str,
    goes: bool,
) -> Option<Drawn> {
    let folder = Path::new(dir);
    let toml = folder.join("compass.toml");
    let set = crate::pictures::kept_watching(
        ui.ctx(),
        "compass-set",
        dir,
        &toml.to_string_lossy(),
        |path| {
            std::fs::read_to_string(path)
                .ok()
                .and_then(|text| Set::of_toml(&text))
        },
    )?;
    let rose = crate::pictures::picture(ui.ctx(), &folder.join("rose.png").to_string_lossy())?;
    let exits = state.and_then(|state| state.room.exits.as_ref());

    // The rose as large as the widget lets it be, keeping its shape.
    let room = ui.available_size();
    let size = rose.size_vec2();
    let scale = (room.x / size.x).min(room.y / size.y).max(0.0);
    let sense = if goes { Sense::click() } else { Sense::hover() };
    let (area, rose_response) = ui.allocate_exact_size(size * scale, sense);
    if exits.is_none() {
        rose_response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, "Exits unknown")
        });
    }
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().image(rose.id(), area, whole, Color32::WHITE);

    let mut layers = Vec::with_capacity(set.ways.len());
    for way in &set.ways {
        let path = folder.join(format!("{way}.png"));
        let path = path.to_string_lossy();
        let word = word(way);
        let open =
            exits.is_some_and(|exits| exits.iter().any(|exit| hydra_ui::exit_word(exit) == word));
        if open && let Some(lit) = crate::pictures::picture(ui.ctx(), &path) {
            ui.painter().image(lit.id(), area, whole, Color32::WHITE);
        }
        layers.push(Layer {
            word,
            open,
            solid: crate::pictures::solid(ui.ctx(), &path),
        });
    }
    Some(Drawn {
        went: clicked(ui, area, (&rose_response, &layers), goes),
    })
}

/// What a way is called, as the game's exits are said in full.
fn word(way: &str) -> &'static str {
    match way {
        "n" => "north",
        "ne" => "northeast",
        "e" => "east",
        "se" => "southeast",
        "s" => "south",
        "sw" => "southwest",
        "w" => "west",
        "nw" => "northwest",
        "up" => "up",
        "down" => "down",
        _ => "out",
    }
}

/// The way whose layer is most solid at `at` on the compass drawn in
/// `area`, and whether the room has it; none where no layer is solid
/// enough.
fn under(at: Pos2, area: Rect, layers: &[Layer]) -> Option<(&'static str, bool)> {
    let fraction = (
        (at.x - area.min.x) / area.width().max(1.0),
        (at.y - area.min.y) / area.height().max(1.0),
    );
    layers
        .iter()
        .filter_map(|layer| {
            let solid = layer.solid.as_ref()?.at(fraction);
            (solid >= SOLID).then_some((solid, layer.word, layer.open))
        })
        .max_by_key(|(solid, ..)| *solid)
        .map(|(_, word, open)| (word, open))
}

/// Each way a button over its layer, for a screen reader and a pointer
/// alike, and the rose's own response: the lit way a click went, when
/// `goes`. A click is the way under the pointer's, whichever button took
/// it; one with no pointer, a screen reader's, is its own button's.
fn clicked(
    ui: &egui::Ui,
    area: Rect,
    (rose, layers): (&egui::Response, &[Layer]),
    goes: bool,
) -> Option<String> {
    let pointer = ui.ctx().pointer_interact_pos();
    let beneath = pointer.and_then(|at| under(at, area, layers));
    let mut went = rose.clicked().then_some(beneath).flatten();
    if rose.hovered()
        && let Some((word, _)) = beneath
    {
        rose.clone().on_hover_text(word);
    }
    let sense = if goes { Sense::click() } else { Sense::hover() };
    for layer in layers {
        let Some(bounds) = layer.solid.as_ref().and_then(|solid| solid.bounds(SOLID)) else {
            continue;
        };
        let rect = Rect::from_min_max(
            area.min + bounds.min.to_vec2() * area.size(),
            area.min + bounds.max.to_vec2() * area.size(),
        );
        let response = ui.interact(rect, rose.id.with(layer.word), sense);
        let (word, open) = (layer.word, layer.open);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, open, word));
        if response.hovered()
            && let Some((under, _)) = beneath
        {
            response.clone().on_hover_text(under);
        }
        if response.clicked() {
            went = if pointer.is_some() {
                beneath
            } else {
                Some((word, open))
            };
        }
    }
    went.filter(|(_, open)| *open && goes)
        .map(|(word, _)| word.to_owned())
}

#[cfg(test)]
mod tests;
