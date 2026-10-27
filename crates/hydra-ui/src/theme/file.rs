//! A theme as a file, and the themes Hydra has: a name, a base it takes
//! what it does not say from, a recipe, and pins. The palette is computed
//! from them when the theme is looked up, never saved.
//!
//! Two themes are built in: **Despana**, Hydra's plain colours with a dark
//! slate chrome round them, and **Light**, generated from a light
//! background. A file in the `themes` folder adds one more, holding only
//! what it says.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::shape::{Shape, ShapeFile};
use super::typeface::{Type, TypeFile};
use super::{Palette, PromptLook, Recipe, Rgb, Scheme, Token, generate, hex, parse_hex};

/// What a theme resolves to when it is worn: its palette, its shape and
/// its type.
#[derive(Clone, Debug, PartialEq)]
pub struct Outfit {
    /// Every token's colour.
    pub palette: Palette,
    /// Each kind of thing's corners, the edges, the spacing and the rest.
    pub shape: Shape,
    /// The fonts and their sizes.
    pub kind: Type,
    /// The frame drawn round its windows, by its kit's name, `pack/style`
    /// (`crate::frame`); none, a plain edge.
    pub frame: Option<String>,
}

impl Default for Outfit {
    /// No theme: the bare palette, Hydra's plain shape, egui's own type.
    fn default() -> Self {
        Self {
            palette: Palette::bare(),
            shape: Shape::default(),
            kind: Type::default(),
            frame: None,
        }
    }
}

/// A character's own look, its settings file's `theme` section: the theme
/// its play window wears in place of Hydra's, and its own accent over
/// whichever that is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Chosen {
    /// The theme's name; none, Hydra's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// The accent, `#rrggbb`; none, the theme's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
}

impl Chosen {
    /// The section's name in the settings file.
    pub const SECTION: &str = "theme";
}

/// One theme: what it says, over its base.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// What the player calls it.
    pub name: String,
    /// The theme it takes what it does not say from; none, the defaults.
    pub base: Option<String>,
    /// The parts of the recipe it sets.
    pub recipe: RecipeFile,
    /// Tokens kept as written.
    pub pins: BTreeMap<Token, Rgb>,
    /// Kinds of line drawn as the story's own text: pinned to `none`.
    pub plain: BTreeSet<Token>,
    /// Lines of a kind named one by one given a colour of their own, by
    /// their preset (`flare:acid`); `None`, drawn as the story's own text.
    /// A name no table has now is kept as written.
    pub names: BTreeMap<String, Option<Rgb>>,
    /// Prompt characters given a look of their own (`[prompt]`).
    pub prompt: BTreeMap<char, PromptLook>,
    /// The parts of the shape it sets.
    pub shape: ShapeFile,
    /// The parts of the type it sets.
    pub kind: TypeFile,
    /// The frame round its windows, by its kit's name, `pack/style`; left
    /// out, the base's; empty, none though the base has one.
    pub frame: Option<String>,
}

/// The recipe as a file writes it: a dial left out is the base's.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeFile {
    /// The seed colour, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    /// The background, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// The scheme by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
    /// The hue spread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variance: Option<f64>,
    /// The contrast floor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contrast: Option<f64>,
    /// The least distance between two tokens of a group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separation: Option<f64>,
    /// The room's name's contrast on its plate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_spread: Option<f64>,
}

/// The file's whole form.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<String>,
    #[serde(default, skip_serializing_if = "RecipeFile::is_empty")]
    recipe: RecipeFile,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pins: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    names: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    prompt: BTreeMap<String, PromptFile>,
    #[serde(default, skip_serializing_if = "ShapeFile::is_empty")]
    shape: ShapeFile,
    #[serde(default, rename = "type", skip_serializing_if = "TypeFile::is_empty")]
    kind: TypeFile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    frame: Option<String>,
}

impl RecipeFile {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// What `recipe` says that `base` does not, as a file writes it; the
    /// pins are the theme's own and not here.
    #[must_use]
    pub fn differing(recipe: &Recipe, base: &Recipe) -> Self {
        let differs = |a: f64, b: f64| ((a - b).abs() > 1e-9).then_some(a);
        Self {
            seed: (recipe.seed != base.seed).then(|| hex(recipe.seed)),
            background: (recipe.background != base.background).then(|| hex(recipe.background)),
            scheme: (recipe.scheme != base.scheme).then(|| recipe.scheme.name().to_owned()),
            variance: differs(recipe.variance, base.variance),
            contrast: differs(recipe.contrast, base.contrast),
            separation: differs(recipe.separation, base.separation),
            room_spread: differs(recipe.room_spread, base.room_spread),
        }
    }

    /// `recipe` with what this file sets laid over it.
    ///
    /// # Errors
    ///
    /// A colour or a scheme that does not read, named.
    fn over(&self, mut recipe: Recipe) -> Result<Recipe, String> {
        if let Some(seed) = &self.seed {
            recipe.seed =
                parse_hex(seed).ok_or_else(|| format!("seed `{seed}` is not a colour"))?;
        }
        if let Some(background) = &self.background {
            recipe.background = parse_hex(background)
                .ok_or_else(|| format!("background `{background}` is not a colour"))?;
        }
        if let Some(scheme) = &self.scheme {
            recipe.scheme =
                Scheme::parse(scheme).ok_or_else(|| format!("`{scheme}` is not a scheme"))?;
        }
        recipe.variance = self.variance.unwrap_or(recipe.variance);
        recipe.contrast = self.contrast.unwrap_or(recipe.contrast);
        recipe.separation = self.separation.unwrap_or(recipe.separation);
        recipe.room_spread = self.room_spread.unwrap_or(recipe.room_spread);
        Ok(recipe)
    }
}

impl Theme {
    /// The name of the theme worn unless one is chosen.
    pub const DEFAULT: &str = "Despana";
    /// The name of the built-in light theme.
    pub const LIGHT: &str = "Light";

    /// **Despana**: a dark slate chrome round Hydra's plain colours
    /// ([`Token::bare`]), every one pinned but those plain until a theme
    /// pins them ([`Token::plain_unless_pinned`]).
    #[must_use]
    pub fn despana() -> Self {
        let mut pins: BTreeMap<Token, Rgb> = Token::ALL
            .into_iter()
            .filter(|token| !token.plain_unless_pinned())
            .map(|t| (t, t.bare()))
            .collect();
        for (token, css) in [
            (Token::Canvas, [0x0d, 0x11, 0x15]),
            (Token::Surface, [0x18, 0x1e, 0x24]),
            (Token::Raised, [0x20, 0x27, 0x2e]),
            (Token::Inset, [0x11, 0x16, 0x1b]),
            (Token::Line, [0x35, 0x40, 0x4a]),
            (Token::LineStrong, [0x76, 0x5f, 0x39]),
            (Token::Text, [0xdd, 0xdc, 0xd7]),
            (Token::Muted, [0xa4, 0xae, 0xb7]),
            (Token::Selection, [0x3b, 0x4a, 0x5a]),
        ] {
            pins.insert(token, css);
        }
        Self {
            name: Self::DEFAULT.to_owned(),
            base: None,
            recipe: RecipeFile {
                seed: Some(hex([0xd7, 0xad, 0x63])),
                background: Some(hex([0x0d, 0x11, 0x15])),
                scheme: Some(Scheme::Compound.name().to_owned()),
                ..RecipeFile::default()
            },
            pins,
            plain: BTreeSet::new(),
            names: BTreeMap::new(),
            prompt: BTreeMap::new(),
            shape: ShapeFile::default(),
            kind: TypeFile::default(),
            frame: None,
        }
    }

    /// **Light**: generated from Despana's link blue on a warm white.
    #[must_use]
    pub fn light() -> Self {
        Self {
            name: Self::LIGHT.to_owned(),
            base: None,
            recipe: RecipeFile {
                seed: Some(hex([0x47, 0x7a, 0xb3])),
                background: Some(hex([0xf4, 0xf1, 0xea])),
                scheme: Some(Scheme::Triadic.name().to_owned()),
                ..RecipeFile::default()
            },
            pins: BTreeMap::new(),
            plain: BTreeSet::new(),
            names: BTreeMap::new(),
            prompt: BTreeMap::new(),
            shape: ShapeFile::default(),
            kind: TypeFile::default(),
            frame: None,
        }
    }

    /// Read from `text`, a theme file; `stem` names it when it does not
    /// name itself.
    ///
    /// # Errors
    ///
    /// Why it does not read.
    pub fn parse(text: &str, stem: &str) -> Result<Self, String> {
        let file: File = toml::from_str(text).map_err(|why| why.to_string())?;
        let mut pins = BTreeMap::new();
        let mut plain = BTreeSet::new();
        for (name, colour) in &file.pins {
            let token = Token::named(name).ok_or_else(|| format!("`{name}` is not a token"))?;
            if colour.eq_ignore_ascii_case("none") {
                if !token.may_be_plain() {
                    return Err(format!(
                        "{name} = `none`: only a kind of line can be left plain"
                    ));
                }
                plain.insert(token);
                continue;
            }
            let rgb =
                parse_hex(colour).ok_or_else(|| format!("{name} = `{colour}` is not a colour"))?;
            pins.insert(token, rgb);
        }
        let names = names_read(&file.names)?;
        let prompt = prompt_read(&file.prompt)?;
        file.recipe.over(Recipe::default())?;
        Ok(Self {
            name: file.name.unwrap_or_else(|| stem.to_owned()),
            base: file.base,
            recipe: file.recipe,
            pins,
            plain,
            names,
            prompt,
            shape: file.shape,
            kind: file.kind,
            frame: file.frame,
        })
    }

    /// As a theme file writes it.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let file = File {
            name: Some(self.name.clone()),
            base: self.base.clone(),
            recipe: self.recipe.clone(),
            pins: self
                .pins
                .iter()
                .map(|(token, rgb)| (token.name().to_owned(), hex(*rgb)))
                .chain(
                    self.plain
                        .iter()
                        .map(|token| (token.name().to_owned(), "none".to_owned())),
                )
                .collect(),
            names: names_written(&self.names),
            prompt: prompt_written(&self.prompt),
            shape: self.shape.clone(),
            kind: self.kind.clone(),
            frame: self.frame.clone(),
        };
        toml::to_string(&file).unwrap_or_default()
    }
}

/// The themes Hydra has: the built-ins, and each file in the `themes`
/// folder.
#[derive(Clone, Debug, Default)]
pub struct Themes {
    themes: Vec<Theme>,
    /// Files that did not read, each with why.
    pub problems: Vec<String>,
}

/// Vellum's terminal themes, as Hydra themes: each its own seed and
/// background, every dial written, the colours Vellum gives pinned and the
/// rest harmonised from them. By file name, in Vellum's order.
const VELLUM: [(&str, &str); 36] = [
    ("dark", include_str!("vellum/dark.toml")),
    ("light", include_str!("vellum/light.toml")),
    ("nord", include_str!("vellum/nord.toml")),
    ("dracula", include_str!("vellum/dracula.toml")),
    ("solarized-dark", include_str!("vellum/solarized-dark.toml")),
    (
        "solarized-light",
        include_str!("vellum/solarized-light.toml"),
    ),
    ("monokai", include_str!("vellum/monokai.toml")),
    ("gruvbox-dark", include_str!("vellum/gruvbox-dark.toml")),
    ("night-owl", include_str!("vellum/night-owl.toml")),
    ("catppuccin", include_str!("vellum/catppuccin.toml")),
    ("cyberpunk", include_str!("vellum/cyberpunk.toml")),
    ("retro-terminal", include_str!("vellum/retro-terminal.toml")),
    ("apex", include_str!("vellum/apex.toml")),
    (
        "minimalist-warm",
        include_str!("vellum/minimalist-warm.toml"),
    ),
    ("forest-creek", include_str!("vellum/forest-creek.toml")),
    ("synthwave", include_str!("vellum/synthwave.toml")),
    ("ocean-depths", include_str!("vellum/ocean-depths.toml")),
    ("forest-canopy", include_str!("vellum/forest-canopy.toml")),
    (
        "sunset-boulevard",
        include_str!("vellum/sunset-boulevard.toml"),
    ),
    ("arctic-night", include_str!("vellum/arctic-night.toml")),
    ("cyberpunk-neon", include_str!("vellum/cyberpunk-neon.toml")),
    (
        "sepia-parchment",
        include_str!("vellum/sepia-parchment.toml"),
    ),
    (
        "lavender-dreams",
        include_str!("vellum/lavender-dreams.toml"),
    ),
    ("cherry-blossom", include_str!("vellum/cherry-blossom.toml")),
    (
        "slate-professional",
        include_str!("vellum/slate-professional.toml"),
    ),
    ("autumn-harvest", include_str!("vellum/autumn-harvest.toml")),
    (
        "high-contrast-light",
        include_str!("vellum/high-contrast-light.toml"),
    ),
    (
        "high-contrast-dark",
        include_str!("vellum/high-contrast-dark.toml"),
    ),
    ("deuteranopia", include_str!("vellum/deuteranopia.toml")),
    ("protanopia", include_str!("vellum/protanopia.toml")),
    ("tritanopia", include_str!("vellum/tritanopia.toml")),
    ("monochrome", include_str!("vellum/monochrome.toml")),
    ("low-blue-light", include_str!("vellum/low-blue-light.toml")),
    ("photophobia", include_str!("vellum/photophobia.toml")),
    ("adhd-focus", include_str!("vellum/adhd-focus.toml")),
    ("reduced-motion", include_str!("vellum/reduced-motion.toml")),
];

impl Themes {
    /// The built-ins alone.
    #[must_use]
    pub fn built_in() -> Self {
        let mut themes = vec![Theme::despana(), Theme::light()];
        // Vellum's themes, each a recipe of its own; one that would not read
        // is a fault of the build, caught by its test, and left out.
        themes.extend(
            VELLUM
                .iter()
                .filter_map(|(stem, text)| Theme::parse(text, stem).ok()),
        );
        Self {
            themes,
            problems: Vec::new(),
        }
    }

    /// The built-ins and every `.toml` in `folder`. A file named as a
    /// built-in is is read after it and wins.
    #[must_use]
    pub fn load(folder: &Path) -> Self {
        let mut themes = Self::built_in();
        let Ok(entries) = std::fs::read_dir(folder) else {
            return themes;
        };
        let mut files: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
            .collect();
        files.sort();
        for path in files {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let read = std::fs::read_to_string(&path)
                .map_err(|why| why.to_string())
                .and_then(|text| Theme::parse(&text, &stem));
            match read {
                Ok(theme) => themes.add(theme),
                Err(why) => themes.problems.push(format!("{}: {why}", path.display())),
            }
        }
        themes
    }

    /// The `.toml` files in the themes folder `folder`, each with when it
    /// was last changed, in order: what [`Themes::load`] reads, to see
    /// whether it has changed before reading it whole.
    #[must_use]
    pub fn files(folder: &Path) -> Vec<(std::path::PathBuf, Option<std::time::SystemTime>)> {
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| {
                        let modified = entry.metadata().and_then(|m| m.modified()).ok();
                        (entry.path(), modified)
                    })
                    .filter(|(path, _)| path.extension().is_some_and(|ext| ext == "toml"))
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        files
    }

    /// Add `theme`, in place of one of its name.
    pub fn add(&mut self, theme: Theme) {
        self.themes
            .retain(|t| !t.name.eq_ignore_ascii_case(&theme.name));
        self.themes.push(theme);
    }

    /// Every theme's name, the built-ins first.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.themes.iter().map(|t| t.name.clone()).collect()
    }

    /// The theme named `name`, ignoring case.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Theme> {
        self.themes
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
    }

    /// The recipe and pins of the theme named `name`, its base's under it,
    /// and its shape and type the same way.
    ///
    /// # Errors
    ///
    /// No theme of that name, a base that is missing or circular, or a
    /// value that does not read.
    pub fn resolve(&self, name: &str) -> Result<(Recipe, Shape, Type), String> {
        let chain = self.chain(name)?;
        let mut recipe = Recipe::default();
        let mut shape = Shape::default();
        let mut kind = Type::default();
        for theme in chain.iter().rev() {
            recipe = theme
                .recipe
                .over(recipe)
                .map_err(|why| format!("{}: {why}", theme.name))?;
            recipe.pins.extend(theme.pins.iter().map(|(t, c)| (*t, *c)));
            // A theme's own word on a kind of line, a colour or none, over
            // its base's.
            for token in theme.pins.keys() {
                recipe.plain.remove(token);
            }
            for token in &theme.plain {
                recipe.pins.remove(token);
                recipe.plain.insert(*token);
            }
            recipe.names.extend(
                theme
                    .names
                    .iter()
                    .map(|(name, color)| (name.clone(), *color)),
            );
            recipe
                .prompt
                .extend(theme.prompt.iter().map(|(c, look)| (*c, *look)));
            shape = theme.shape.over(shape);
            kind = theme.kind.over(kind);
        }
        Ok((recipe, shape, kind))
    }

    /// The theme named `name` and its bases after it, the root last.
    fn chain(&self, name: &str) -> Result<Vec<&Theme>, String> {
        let mut chain: Vec<&Theme> = Vec::new();
        let mut next = Some(name);
        while let Some(name) = next {
            if chain.len() >= 8 {
                return Err(format!("`{name}`'s bases go round in a circle"));
            }
            let theme = self
                .get(name)
                .ok_or_else(|| format!("there is no theme `{name}`"))?;
            next = theme.base.as_deref();
            chain.push(theme);
        }
        Ok(chain)
    }

    /// The frame the theme named `name` wears: the nearest in its chain
    /// that says, an empty name being none.
    ///
    /// # Errors
    ///
    /// As [`Themes::resolve`].
    pub fn frame(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self
            .chain(name)?
            .iter()
            .find_map(|theme| theme.frame.as_deref())
            .filter(|frame| !frame.trim().is_empty())
            .map(str::to_owned))
    }

    /// What the theme named `name` is worn as.
    ///
    /// # Errors
    ///
    /// As [`Themes::resolve`].
    pub fn outfit(&self, name: &str) -> Result<Outfit, String> {
        let (recipe, shape, kind) = self.resolve(name)?;
        Ok(Outfit {
            palette: generate(&recipe),
            shape,
            kind,
            frame: self.frame(name)?,
        })
    }

    /// What a character's window wears: `chosen`'s theme, or `hydras`, with
    /// `chosen`'s accent pinned over it.
    ///
    /// # Errors
    ///
    /// As [`Themes::resolve`], or an accent that is not a colour.
    pub fn outfit_for(&self, hydras: &str, chosen: &Chosen) -> Result<Outfit, String> {
        let name = chosen.theme.as_deref().unwrap_or(hydras);
        let (mut recipe, shape, kind) = self.resolve(name)?;
        if let Some(accent) = &chosen.accent {
            let rgb =
                parse_hex(accent).ok_or_else(|| format!("accent `{accent}` is not a colour"))?;
            recipe.pins.insert(Token::Accent, rgb);
        }
        Ok(Outfit {
            palette: generate(&recipe),
            shape,
            kind,
            frame: self.frame(name)?,
        })
    }
}

/// One `[prompt]` entry: a colour alone, or a colour and a ground.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
enum PromptFile {
    /// `R = "#e05050"`.
    Fg(String),
    /// `S = { fg = "#e0a030", bg = "#302010" }`.
    Both {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fg: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bg: Option<String>,
    },
}

/// A file's `[prompt]` table as each character's look.
fn prompt_read(table: &BTreeMap<String, PromptFile>) -> Result<BTreeMap<char, PromptLook>, String> {
    let colour = |key: &str, written: &str| {
        parse_hex(written).ok_or_else(|| format!("[prompt] {key} = `{written}` is not a colour"))
    };
    let mut looks = BTreeMap::new();
    for (key, entry) in table {
        let mut chars = key.chars();
        let (Some(character), None) = (chars.next(), chars.next()) else {
            return Err(format!(
                "[prompt] `{key}`: one character of the prompt, as R or !"
            ));
        };
        let look = match entry {
            PromptFile::Fg(fg) => PromptLook {
                fg: Some(colour(key, fg)?),
                bg: None,
            },
            PromptFile::Both { fg, bg } => PromptLook {
                fg: fg.as_deref().map(|fg| colour(key, fg)).transpose()?,
                bg: bg.as_deref().map(|bg| colour(key, bg)).transpose()?,
            },
        };
        looks.insert(character, look);
    }
    Ok(looks)
}

/// Each character's look as a file's `[prompt]` table.
fn prompt_written(looks: &BTreeMap<char, PromptLook>) -> BTreeMap<String, PromptFile> {
    looks
        .iter()
        .map(|(character, look)| {
            let entry = match (look.fg, look.bg) {
                (Some(fg), None) => PromptFile::Fg(hex(fg)),
                (fg, bg) => PromptFile::Both {
                    fg: fg.map(hex),
                    bg: bg.map(hex),
                },
            };
            (character.to_string(), entry)
        })
        .collect()
}

/// A file's `[names.<kind>]` tables as presets and their colours.
///
/// # Errors
///
/// A kind not named one by one, or a colour that does not read.
fn names_read(
    file: &BTreeMap<String, BTreeMap<String, String>>,
) -> Result<BTreeMap<String, Option<Rgb>>, String> {
    let mut names = BTreeMap::new();
    for (kind, colors) in file {
        if !crate::combat_line::NAMED
            .iter()
            .any(|(named, _)| named == kind)
        {
            return Err(format!(
                "[names.{kind}]: only a flare and a status on you are coloured by name"
            ));
        }
        for (name, color) in colors {
            let color =
                if color.eq_ignore_ascii_case("none") {
                    None
                } else {
                    Some(parse_hex(color).ok_or_else(|| {
                        format!("[names.{kind}] {name} = `{color}` is not a colour")
                    })?)
                };
            names.insert(format!("{kind}:{name}"), color);
        }
    }
    Ok(names)
}

/// Presets and their colours as a file's `[names.<kind>]` tables.
fn names_written(
    names: &BTreeMap<String, Option<Rgb>>,
) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut file: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (preset, color) in names {
        let Some((kind, name)) = preset.split_once(':') else {
            continue;
        };
        file.entry(kind.to_owned()).or_default().insert(
            name.to_owned(),
            color.map_or_else(|| "none".to_owned(), hex),
        );
    }
    file
}

/// The file a theme named `name` is written to in the themes folder: its
/// name in lower case, each character not a letter or digit a `-`.
#[must_use]
pub fn file_stem(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every one of Vellum's themes reads, is worn, and has a name of its
    /// own; Dracula wears the colours Vellum gives it, and what Vellum
    /// leaves out comes from its own seed, not Despana.
    #[test]
    fn vellums_themes_are_built_in_and_worn_as_vellum_has_them() {
        for (stem, text) in VELLUM {
            assert!(Theme::parse(text, stem).is_ok(), "{stem} reads");
        }
        let themes = Themes::built_in();
        let mut names: Vec<String> = themes.names();
        assert_eq!(names.len(), 2 + VELLUM.len());
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 2 + VELLUM.len(), "every name its own");
        let dracula = themes.outfit("Dracula").expect("worn").palette;
        assert_eq!(dracula.get(Token::Canvas), [0x28, 0x2a, 0x36]);
        assert_eq!(dracula.get(Token::Accent), [0xff, 0x79, 0xc6]);
        let despana = themes.outfit(Theme::DEFAULT).expect("worn").palette;
        assert_ne!(dracula.get(Token::Creature), despana.get(Token::Creature));
    }

    #[test]
    fn despana_is_what_hydra_drew_with_the_pages_chrome_round_it() {
        let themes = Themes::built_in();
        let palette = themes.outfit(Theme::DEFAULT).unwrap().palette;
        assert_eq!(palette.get(Token::Health), Token::Health.bare());
        assert_eq!(palette.get(Token::Accent), Token::Accent.bare());
        assert_eq!(palette.get(Token::Canvas), [0x0d, 0x11, 0x15]);
        assert_eq!(palette.get(Token::Text), [0xdd, 0xdc, 0xd7]);
    }

    #[test]
    fn light_is_light() {
        let palette = Themes::built_in().outfit(Theme::LIGHT).unwrap().palette;
        let [l, ..] = super::super::oklch::to_lch(palette.get(Token::Canvas));
        assert!(l > 0.9, "canvas lightness {l}");
        let [l, ..] = super::super::oklch::to_lch(palette.get(Token::Text));
        assert!(l < 0.5, "text lightness {l}");
    }

    #[test]
    fn a_file_says_only_what_it_changes_over_its_base() {
        let theme = Theme::parse(
            "base = \"Despana\"\n[recipe]\nseed = \"#c9733a\"\n[pins]\nhealth = \"#112233\"\n[shape]\nbar_thickness = 14\n[shape.corners]\nbars = 0\n[type]\nstory_font = \"Iosevka\"\n",
            "ember",
        )
        .unwrap();
        assert_eq!(theme.name, "ember");
        let mut themes = Themes::built_in();
        themes.add(theme.clone());
        let (recipe, shape, kind) = themes.resolve("Ember").unwrap();
        assert_eq!(kind.story_font.as_deref(), Some("Iosevka"));
        assert!((kind.ui_size - 13.0).abs() < f32::EPSILON, "the default");
        assert_eq!(shape.corners.bars, 0);
        assert_eq!(shape.corners.windows, 6, "the default");
        assert!((shape.bar_thickness - 14.0).abs() < f32::EPSILON);
        assert_eq!(recipe.seed, [0xc9, 0x73, 0x3a]);
        assert_eq!(recipe.background, [0x0d, 0x11, 0x15], "the base's");
        assert_eq!(recipe.scheme, Scheme::Compound, "the base's");
        assert_eq!(recipe.pins.get(&Token::Health), Some(&[0x11, 0x22, 0x33]));
        assert_eq!(
            recipe.pins.get(&Token::Mana),
            Some(&Token::Mana.bare()),
            "the base's pin"
        );
        // Round trip.
        let again = Theme::parse(&theme.to_toml(), "x").unwrap();
        assert_eq!(again, theme);
    }

    #[test]
    fn what_does_not_read_is_said() {
        assert!(
            Theme::parse("[pins]\nhealt = \"#112233\"\n", "x")
                .unwrap_err()
                .contains("healt")
        );
        assert!(
            Theme::parse("[recipe]\nseed = \"red\"\n", "x")
                .unwrap_err()
                .contains("red")
        );
        assert!(Theme::parse("volume = 3\n", "x").is_err());
        let mut themes = Themes::built_in();
        assert!(themes.resolve("Nope").unwrap_err().contains("Nope"));
        themes.add(Theme {
            name: "a".to_owned(),
            base: Some("b".to_owned()),
            recipe: RecipeFile::default(),
            pins: BTreeMap::new(),
            plain: BTreeSet::new(),
            names: BTreeMap::new(),
            prompt: BTreeMap::new(),
            shape: ShapeFile::default(),
            kind: TypeFile::default(),
            frame: None,
        });
        themes.add(Theme {
            name: "b".to_owned(),
            base: Some("a".to_owned()),
            recipe: RecipeFile::default(),
            pins: BTreeMap::new(),
            plain: BTreeSet::new(),
            names: BTreeMap::new(),
            prompt: BTreeMap::new(),
            shape: ShapeFile::default(),
            kind: TypeFile::default(),
            frame: None,
        });
        assert!(themes.resolve("a").unwrap_err().contains("circle"));
    }

    #[test]
    fn a_frame_is_the_nearest_said_and_an_empty_one_is_none() {
        let mut themes = Themes::built_in();
        let framed = Theme::parse("base = \"Despana\"\nframe = \"rangerly\"\n", "framed").unwrap();
        assert_eq!(framed.frame.as_deref(), Some("rangerly"));
        assert!(framed.to_toml().contains("frame = \"rangerly\""));
        themes.add(framed);
        themes.add(Theme::parse("base = \"framed\"\n", "quiet").unwrap());
        themes.add(Theme::parse("base = \"framed\"\nframe = \"\"\n", "bare").unwrap());
        assert_eq!(
            themes.outfit("framed").unwrap().frame.as_deref(),
            Some("rangerly")
        );
        assert_eq!(
            themes.outfit("quiet").unwrap().frame.as_deref(),
            Some("rangerly"),
            "the base's"
        );
        assert_eq!(themes.outfit("bare").unwrap().frame, None, "said empty");
        assert_eq!(themes.outfit(Theme::DEFAULT).unwrap().frame, None);
    }

    #[test]
    fn a_folder_of_files_is_read_and_a_bad_one_reported() {
        let dir = std::env::temp_dir().join(format!("hydra-themes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ember.toml"), "base = \"Light\"\n").unwrap();
        std::fs::write(dir.join("bad.toml"), "name = 3\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "not a theme").unwrap();
        let themes = Themes::load(&dir);
        let names = themes.names();
        assert_eq!(names.len(), 2 + VELLUM.len() + 1, "the built-ins and ember");
        assert_eq!(names.last().map(String::as_str), Some("ember"));
        assert_eq!(themes.problems.len(), 1, "{:?}", themes.problems);
        assert!(themes.problems[0].contains("bad.toml"));
        assert!(Themes::load(&dir.join("missing")).get("Light").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_characters_own_theme_and_accent_are_worn_over_hydras() {
        let themes = Themes::built_in();
        let accent = Some("#c9733a".to_owned());
        let light = themes
            .outfit_for(
                Theme::DEFAULT,
                &Chosen {
                    theme: Some(Theme::LIGHT.to_owned()),
                    accent: accent.clone(),
                },
            )
            .unwrap()
            .palette;
        assert_eq!(light.get(Token::Accent), [0xc9, 0x73, 0x3a]);
        assert_eq!(
            light.get(Token::Canvas),
            themes
                .outfit(Theme::LIGHT)
                .unwrap()
                .palette
                .get(Token::Canvas)
        );
        let own = themes
            .outfit_for(
                Theme::DEFAULT,
                &Chosen {
                    theme: None,
                    accent,
                },
            )
            .unwrap()
            .palette;
        assert_eq!(own.get(Token::Accent), [0xc9, 0x73, 0x3a]);
        assert_eq!(own.get(Token::Canvas), [0x0d, 0x11, 0x15], "Hydra's");
        let bad = Chosen {
            theme: None,
            accent: Some("orange".to_owned()),
        };
        assert!(themes.outfit_for(Theme::DEFAULT, &bad).is_err());
        assert_eq!(file_stem(" Nishi Front 21 "), "nishi-front-21");
    }

    /// A kind of line pinned to `none` is drawn as the story's own text; a
    /// theme over that base can colour it again; the file keeps it; and
    /// `none` for what is no kind of line is refused.
    #[test]
    fn a_kind_of_line_can_be_left_plain() {
        let plain = Theme::parse(
            "base = \"Despana\"\n[pins]\ncreature_death = \"none\"\n",
            "Plain",
        )
        .unwrap();
        assert!(plain.plain.contains(&Token::CreatureDeath));
        assert_eq!(Theme::parse(&plain.to_toml(), "x").unwrap(), plain);
        let coloured = Theme::parse(
            "base = \"Plain\"\n[pins]\ncreature_death = \"#ff0000\"\n",
            "Coloured",
        )
        .unwrap();
        let mut themes = Themes::built_in();
        themes.add(plain);
        themes.add(coloured);
        let palette = themes.outfit("Plain").unwrap().palette;
        assert_eq!(
            palette.get(Token::CreatureDeath),
            palette.get(Token::Text),
            "drawn as the text"
        );
        assert_ne!(palette.get(Token::CreaturePrep), palette.get(Token::Text));
        let palette = themes.outfit("Coloured").unwrap().palette;
        assert_eq!(palette.get(Token::CreatureDeath), [0xff, 0x00, 0x00]);
        assert!(
            Theme::parse("[pins]\nhealth = \"none\"\n", "x")
                .unwrap_err()
                .contains("only a kind of line")
        );
    }

    /// The prompt's characters: a colour alone or a colour and a ground,
    /// read and written back, over the base's, the four defaults from the
    /// theme's own colours where a theme says nothing, `>` left faint.
    #[test]
    fn prompt_characters_are_coloured_by_the_theme() {
        let based = Theme::parse(
            concat!(
                "[prompt]\n",
                "R = \"#e05050\"\n",
                "S = { fg = \"#e0a030\", bg = \"#302010\" }\n",
            ),
            "Based",
        )
        .unwrap();
        assert_eq!(
            based.prompt.get(&'S'),
            Some(&PromptLook {
                fg: Some([0xe0, 0xa0, 0x30]),
                bg: Some([0x30, 0x20, 0x10])
            })
        );
        assert_eq!(Theme::parse(&based.to_toml(), "x").unwrap(), based);
        let over = Theme::parse(
            "base = \"Based\"
[prompt]
H = \"#8080ff\"\n",
            "Over",
        )
        .unwrap();
        let mut themes = Themes::built_in();
        themes.add(based);
        themes.add(over);
        let palette = themes.outfit("Over").unwrap().palette;
        assert_eq!(
            palette.prompt('R').and_then(|look| look.fg),
            Some([0xe0, 0x50, 0x50]),
            "the base's"
        );
        assert_eq!(
            palette.prompt('H').and_then(|look| look.fg),
            Some([0x80, 0x80, 0xff]),
            "its own"
        );
        assert_eq!(
            palette.prompt('!').and_then(|look| look.fg),
            Some(palette.get(Token::Wrong)),
            "the default: as an error"
        );
        assert_eq!(palette.prompt('>'), None, "faint");
        assert!(
            Theme::parse(
                "[prompt]
RS = \"#ffffff\"\n",
                "x"
            )
            .is_err(),
            "one character"
        );
    }

    /// A flare or a status on the character coloured by its name: read and
    /// written back, laid over its base's names, `none` drawn as the text,
    /// a name no table has kept, and a kind not named one by one refused.
    #[test]
    fn a_line_can_be_coloured_by_its_name() {
        let named = Theme::parse(
            concat!(
                "base = \"Despana\"\n",
                "[names.flare]\nacid = \"#00ff00\"\nnot_yet_a_flare = \"#0000ff\"\n",
                "[names.status_you]\nstunned = \"none\"\n",
            ),
            "Named",
        )
        .unwrap();
        assert_eq!(
            named.names.get("flare:acid"),
            Some(&Some([0x00, 0xff, 0x00]))
        );
        assert_eq!(named.names.get("status_you:stunned"), Some(&None));
        assert!(named.names.contains_key("flare:not_yet_a_flare"), "kept");
        assert_eq!(Theme::parse(&named.to_toml(), "x").unwrap(), named);
        let over = Theme::parse(
            "base = \"Named\"\n[names.flare]\nacid = \"#ff0000\"\n",
            "Over",
        )
        .unwrap();
        let mut themes = Themes::built_in();
        themes.add(named);
        themes.add(over);
        let palette = themes.outfit("Over").unwrap().palette;
        assert_eq!(
            palette.named("flare:acid"),
            Some([0xff, 0x00, 0x00]),
            "its own"
        );
        assert_eq!(
            palette.named("flare:not_yet_a_flare"),
            Some([0x00, 0x00, 0xff]),
            "its base's"
        );
        assert_eq!(
            palette.named("status_you:stunned"),
            Some(palette.get(Token::Text))
        );
        assert_eq!(palette.named("flare:fire"), None, "its kind's");
        assert!(
            Theme::parse("[names.speech]\nhello = \"#ffffff\"\n", "x")
                .unwrap_err()
                .contains("[names.speech]")
        );
    }
}
