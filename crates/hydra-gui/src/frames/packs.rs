//! Packs of art published in the studio's catalogue -- dolls, compasses,
//! gauge pieces and frame kits -- fetched on a click and installed by the
//! studio's own pack module into the data folder, the pool every pack of
//! art goes into.
//!
//! The catalogue, `packs.toml` at the top of the studio's assets
//! repository, lists every pack with its kind, version, size, SHA-256 and
//! zip; Hydra lists those of the kinds it reads ([`KINDS`]): dolls, compass
//! sets, the gauge art -- orb and strip fills, backgrounds and overlays,
//! vessels and emblems -- indicator icons, and frame kits. A pack's files land under `global/` where
//! the zip puts them (a doll's picture in `images/dolls/`, a compass set's
//! in `images/compass/<set>/`, an orb fill's in `images/fills/orb/<id>/`),
//! its version in the pool's ledger. Nothing is fetched without a click,
//! and what is installed keeps working offline.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use serde::Deserialize;

/// Where the catalogue is, unless `HYDRA_PACKS_URL` says otherwise.
pub(crate) const CATALOGUE_URL: &str =
    "https://raw.githubusercontent.com/Nisugi/studio_assets/main/packs.toml";

/// The kinds of pack Hydra reads, in the order the list shows them: doll
/// pictures, compass sets, the gauge art, and frame kits. Frame packs of
/// recipes are not listed: frame kits take their place.
pub(crate) const KINDS: [&str; 12] = [
    "dolls",
    "compass",
    "orb_fills",
    "orb_backgrounds",
    "orb_overlays",
    "vessels",
    "emblems",
    "indicators",
    "strip_fills",
    "strip_backgrounds",
    "strip_overlays",
    "frame_kits",
];

/// How long a fetch may take.
const TIMEOUT: Duration = Duration::from_mins(2);

/// The most a pack zip may be, in bytes, however big the catalogue says.
const MOST: u64 = 512 * 1024 * 1024;

/// The catalogue's URL: the environment's, else [`CATALOGUE_URL`].
pub(crate) fn catalogue_url() -> String {
    std::env::var("HYDRA_PACKS_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .unwrap_or_else(|| CATALOGUE_URL.to_owned())
}

/// One pack as the catalogue lists it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Offered {
    /// Its id: lower snake case, its name in the ledger and its folder.
    pub(crate) id: String,
    /// What the player sees it called.
    #[serde(default)]
    pub(crate) title: String,
    /// What it holds: `frames` is this module's.
    #[serde(default)]
    pub(crate) kind: String,
    /// Its version, as written; another means an update.
    #[serde(default)]
    pub(crate) version: String,
    /// Its zip's size in bytes, shown before fetching.
    #[serde(default)]
    pub(crate) size: u64,
    /// Its zip's SHA-256, checked before it is installed.
    #[serde(default)]
    pub(crate) sha256: String,
    /// Its zip.
    pub(crate) url: String,
    /// A small picture of it, by URL; empty when it has none.
    #[serde(default)]
    pub(crate) preview: String,
}

/// The most a preview may be, in bytes: a gauge pack's is a contact sheet,
/// every piece in seven colours.
const MOST_PREVIEW: u64 = 8 * 1024 * 1024;

/// Where a pack's preview is kept under `pool`, once fetched; beside it,
/// `<id>.url` says which URL it came from, so a changed one is fetched
/// again and an unchanged one is not.
pub(crate) fn preview_path(pool: &Path, id: &str) -> std::path::PathBuf {
    pool.join("packs")
        .join("previews")
        .join(format!("{id}.png"))
}

/// The previews `packs` name, fetched where one is not kept yet or came
/// from another URL; `repaint` after each.
fn fetch_previews(packs: &[Offered], pool: &Path, repaint: &impl Fn()) {
    for pack in packs {
        let url = pack.preview.trim();
        if url.is_empty() || !plain_id(&pack.id) {
            continue;
        }
        let path = preview_path(pool, &pack.id);
        let from = path.with_extension("url");
        let kept = std::fs::read_to_string(&from).ok();
        if path.is_file() && kept.as_deref() == Some(url) {
            continue;
        }
        let Ok(bytes) = fetch_bytes(url, MOST_PREVIEW) else {
            continue;
        };
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if std::fs::write(&path, bytes).is_ok() {
            let _ = std::fs::write(&from, url);
            repaint();
        }
    }
}

impl Offered {
    /// What the player sees: the title, or the id.
    pub(crate) fn shown(&self) -> &str {
        if self.title.trim().is_empty() {
            &self.id
        } else {
            &self.title
        }
    }
}

/// The catalogue as written.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct Catalogue {
    /// Every pack offered, of every kind.
    #[serde(default, rename = "pack")]
    pub(crate) packs: Vec<Offered>,
}

impl Catalogue {
    /// Read from `text`; a pack whose id would not make a folder is
    /// refused.
    ///
    /// # Errors
    ///
    /// Why it does not read.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let catalogue: Catalogue = toml::from_str(text).map_err(|why| why.to_string())?;
        for pack in &catalogue.packs {
            if !plain_id(&pack.id) {
                return Err(format!("{:?} is not a pack id.", pack.id));
            }
        }
        Ok(catalogue)
    }

    /// The packs of a kind Hydra reads, as listed.
    pub(crate) fn hydras(&self) -> impl Iterator<Item = &Offered> {
        self.packs
            .iter()
            .filter(|pack| KINDS.contains(&pack.kind.as_str()))
    }
}

/// Whether `id` is plain enough to be a folder: lower-case letters,
/// digits, `-` and `_`, not empty.
fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Every pack among `kept`, those the pool's ledger says are installed,
/// by id, with its version.
pub(crate) fn installed(kept: &BTreeMap<String, Kept>) -> BTreeMap<String, String> {
    kept.iter()
        .map(|(id, pack)| (id.clone(), pack.version.clone()))
        .collect()
}

/// A pack installed, as the pool's ledger has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    /// Its version, as written.
    pub(crate) version: String,
    /// What it holds: one of [`KINDS`].
    pub(crate) kind: String,
    /// Its first picture in the pool, to stand for it where no preview is
    /// kept.
    pub(crate) picture: Option<std::path::PathBuf>,
}

/// Every pack of a kind Hydra reads that the pool's ledger says is
/// installed, by id: its version, its kind, its first picture.
pub(crate) fn kept(pool: &Path) -> BTreeMap<String, Kept> {
    gs_base::packs::ledger(pool)
        .map(|ledger| {
            ledger
                .pack
                .into_iter()
                .filter(|(_, pack)| KINDS.contains(&pack.kind.as_str()))
                .map(|(id, pack)| {
                    let picture = pack
                        .files
                        .keys()
                        .find(|file| file.to_ascii_lowercase().ends_with(".png"))
                        .map(|file| pool.join(file));
                    let kept = Kept {
                        version: pack.version,
                        kind: pack.kind,
                        picture,
                    };
                    (id, kept)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What a pack installed is called under its kind's heading: its id
/// without the kind it starts with and without its underscores, the
/// first letter a capital. `doll_amber` of the dolls is *Amber*;
/// `orb_fills_arcane` of the orb fills, *Arcane*.
pub(crate) fn kept_name(id: &str, kind: &str) -> String {
    let rest = [kind, kind.trim_end_matches('s')]
        .iter()
        .find_map(|start| {
            id.strip_prefix(start)
                .and_then(|rest| rest.strip_prefix('_'))
                .filter(|rest| !rest.is_empty())
        })
        .unwrap_or(id);
    let mut name = rest.replace('_', " ");
    if let Some(first) = name.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    name
}

/// Where the catalogue stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Listing {
    /// Not asked for yet.
    #[default]
    Idle,
    /// Being fetched.
    Fetching,
    /// Fetched.
    Ready(Catalogue),
    /// Could not be fetched or read: why.
    Failed(String),
}

/// Where one pack's fetch stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fetch {
    /// Being fetched and installed.
    Fetching,
    /// Could not be: why.
    Failed(String),
    /// Landed: what the install did, in a line.
    Landed(String),
}

/// What the windows see of the packs: the catalogue, and each fetch under
/// way, failed or just landed.
#[derive(Debug, Default)]
pub(crate) struct State {
    pub(crate) listing: Listing,
    pub(crate) fetches: BTreeMap<String, Fetch>,
    /// The packs whose previews were asked for since the catalogue was
    /// last fetched, by id: each is fetched once.
    pub(crate) previews: std::collections::BTreeSet<String>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(State::default()))
}

/// Counted up when a pack lands or is removed, so a listing keyed on it is
/// read again.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// How many times a pack has landed or gone.
pub(crate) fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

fn changed() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// A copy of where things stand.
pub(crate) fn snapshot() -> (Listing, BTreeMap<String, Fetch>) {
    let state = state().lock().unwrap_or_else(PoisonError::into_inner);
    (state.listing.clone(), state.fetches.clone())
}

/// Fetch the catalogue on a thread of its own; `repaint` is called when it
/// lands. Nothing happens while one is already being fetched.
pub(crate) fn list(repaint: impl Fn() + Send + 'static) {
    {
        let mut state = state().lock().unwrap_or_else(PoisonError::into_inner);
        if state.listing == Listing::Fetching {
            return;
        }
        state.listing = Listing::Fetching;
        // Looked at again once the catalogue is: a preview may have changed.
        state.previews.clear();
    }
    let url = catalogue_url();
    let _ = std::thread::Builder::new()
        .name("hydra-packs".to_owned())
        .spawn(move || {
            let listing = match fetch_text(&url) {
                Ok(text) => match Catalogue::parse(&text) {
                    Ok(catalogue) => Listing::Ready(catalogue),
                    Err(why) => Listing::Failed(format!("{url} does not read: {why}")),
                },
                Err(why) => Listing::Failed(why),
            };
            state()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .listing = listing;
            repaint();
        });
}

/// The previews of `packs`, fetched on a thread of its own where they are
/// not kept yet: those a group of the list shows as it is opened, not the
/// whole catalogue's. Each pack's is asked for once until the catalogue is
/// fetched again; `repaint` after each lands.
pub(crate) fn previews(packs: &[&Offered], pool: &Path, repaint: impl Fn() + Send + 'static) {
    let asked: Vec<Offered> = {
        let mut state = state().lock().unwrap_or_else(PoisonError::into_inner);
        packs
            .iter()
            .filter(|pack| state.previews.insert(pack.id.clone()))
            .map(|pack| (*pack).clone())
            .collect()
    };
    if asked.iter().all(|pack| pack.preview.trim().is_empty()) {
        return;
    }
    let pool = pool.to_path_buf();
    let _ = std::thread::Builder::new()
        .name("hydra-pack-previews".to_owned())
        .spawn(move || fetch_previews(&asked, &pool, &repaint));
}

/// Whether the preview of the pack `id` has been asked for.
#[cfg(test)]
pub(crate) fn preview_asked(id: &str) -> bool {
    state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .previews
        .contains(id)
}

/// What a kind of pack is called in the list: `compass`, Compasses; a
/// strip kind says it serves rings and bars both.
pub(crate) fn kind_title(kind: &str) -> String {
    match kind {
        "dolls" => "Dolls".to_owned(),
        "compass" => "Compasses".to_owned(),
        "orb_fills" => "Orb fills".to_owned(),
        "orb_backgrounds" => "Orb backgrounds".to_owned(),
        "orb_overlays" => "Orb overlays".to_owned(),
        "vessels" => "Vessels (orb overlays)".to_owned(),
        "emblems" => "Emblems (panel overlays)".to_owned(),
        "indicators" => "Indicators".to_owned(),
        "strip_fills" => "Strip fills (rings and bars)".to_owned(),
        "strip_backgrounds" => "Strip backgrounds (rings and bars)".to_owned(),
        "strip_overlays" => "Strip overlays (rings and bars)".to_owned(),
        "frame_kits" => "Frame kits".to_owned(),
        other => {
            let mut letters = other.chars();
            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect::<String>())
                .unwrap_or_default()
                .replace('_', " ")
        }
    }
}

/// Fetch `pack` and install it into `pool` on a thread of its own, its
/// SHA-256 checked when the catalogue gave one; `repaint` is called when it
/// lands or fails. Nothing happens while it is being fetched already.
pub(crate) fn get(pack: &Offered, pool: &Path, repaint: impl Fn() + Send + 'static) {
    {
        let mut state = state().lock().unwrap_or_else(PoisonError::into_inner);
        if state.fetches.get(&pack.id) == Some(&Fetch::Fetching) {
            return;
        }
        state.fetches.insert(pack.id.clone(), Fetch::Fetching);
    }
    let (pack, pool) = (pack.clone(), pool.to_path_buf());
    let _ = std::thread::Builder::new()
        .name("hydra-packs".to_owned())
        .spawn(move || {
            let sha = Some(pack.sha256.trim()).filter(|sha| !sha.is_empty());
            let landed = fetch_bytes(&pack.url, MOST).and_then(|bytes| {
                gs_base::packs::install_zip(&bytes, sha, &pool)
                    .map(|report| report.summary())
                    .map_err(|why| format!("{}: {why:#}", pack.id))
            });
            let mut state = state().lock().unwrap_or_else(PoisonError::into_inner);
            let fetch = match landed {
                Ok(summary) => {
                    changed();
                    Fetch::Landed(summary)
                }
                Err(why) => Fetch::Failed(why),
            };
            state.fetches.insert(pack.id.clone(), fetch);
            drop(state);
            repaint();
        });
}

/// Take the pack `id` out of `pool`: every file of it still as it left it.
///
/// # Errors
///
/// It could not be removed: why.
pub(crate) fn remove(pool: &Path, id: &str) -> Result<String, String> {
    let report = gs_base::packs::remove(id, pool).map_err(|why| format!("{id}: {why:#}"))?;
    changed();
    state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .fetches
        .remove(id);
    Ok(report.summary())
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(concat!("hydra/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|why| why.to_string())
}

fn fetch_text(url: &str) -> Result<String, String> {
    client()?
        .get(url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .and_then(reqwest::blocking::Response::text)
        .map_err(|why| format!("{url}: {why}"))
}

/// The bytes at `url`, at most `most`.
fn fetch_bytes(url: &str, most: u64) -> Result<Vec<u8>, String> {
    let response = client()?
        .get(url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|why| format!("{url}: {why}"))?;
    let mut bytes = Vec::new();
    response
        .take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|why| format!("{url}: {why}"))?;
    if bytes.len() as u64 > most {
        return Err(format!("{url} is over {most} bytes."));
    }
    Ok(bytes)
}

/// `bytes` said in a round unit.
pub(crate) fn sized(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 1.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{} KB", bytes / 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalogue_reads_and_the_packs_hydra_reads_are_picked_out() {
        let catalogue = Catalogue::parse(
            "[[pack]]\nid = \"rangerly\"\ntitle = \"Rangerly\"\nkind = \"frames\"\nversion = \"1.0.0\"\n\
             size = 18400000\nsha256 = \"ab\"\nurl = \"https://x/r.zip\"\n\
             [[pack]]\nid = \"forms\"\nkind = \"forms\"\nversion = \"2\"\nurl = \"https://x/f.zip\"\n\
             [[pack]]\nid = \"ember\"\nkind = \"frames\"\nurl = \"https://x/e.zip\"\n\
             [[pack]]\nid = \"doll_nishi\"\ntitle = \"nishi\"\nkind = \"dolls\"\nversion = \"1\"\n\
             size = 915910\nsha256 = \"adb8\"\nurl = \"https://x/n.zip\"\n\
             preview = \"https://x/previews/doll_nishi.png\"\n\
             [[pack]]\nid = \"compass_amber\"\ntitle = \"amber\"\nkind = \"compass\"\nversion = \"1\"\n\
             url = \"https://x/a.zip\"\n\
             [[pack]]\nid = \"orb_fill_lava\"\nkind = \"orb_fills\"\nversion = \"1\"\nurl = \"https://x/l.zip\"\n\
             [[pack]]\nid = \"strip_ov_vine\"\nkind = \"strip_overlays\"\nversion = \"1\"\n\
             url = \"https://x/v.zip\"\n",
        )
        .unwrap();
        assert_eq!(catalogue.packs.len(), 7);
        assert_eq!(
            catalogue.packs[3].preview,
            "https://x/previews/doll_nishi.png"
        );
        assert_eq!(catalogue.packs[0].preview, "", "none: empty");
        assert!(
            preview_path(Path::new("d"), "doll_nishi").ends_with("packs/previews/doll_nishi.png")
        );
        let hydras: Vec<&str> = catalogue.hydras().map(|pack| pack.id.as_str()).collect();
        assert_eq!(
            hydras,
            [
                "doll_nishi",
                "compass_amber",
                "orb_fill_lava",
                "strip_ov_vine"
            ],
            "dolls, compass sets and the gauge art; frame recipes and forms are not Hydra's"
        );
        assert_eq!(kind_title("strip_fills"), "Strip fills (rings and bars)");
        assert!(KINDS.contains(&"vessels"), "vessels are listed");
        assert!(KINDS.contains(&"emblems"), "emblems are listed");
        assert!(KINDS.contains(&"indicators"), "indicators are listed");
        assert_eq!(kind_title("some_new_kind"), "Some new kind");
        assert_eq!(catalogue.packs[0].shown(), "Rangerly");
        assert_eq!(catalogue.packs[2].shown(), "ember", "untitled: its id");
        assert_eq!(catalogue.packs[2].size, 0, "left out");
        assert!(Catalogue::parse("[[pack]]\nid = \"../up\"\nurl = \"u\"\n").is_err());
        assert!(
            Catalogue::parse("[[pack]]\nid = \"Up\"\nurl = \"u\"\n").is_err(),
            "lower case"
        );
        assert!(Catalogue::parse("").unwrap().packs.is_empty());
        assert_eq!(sized(18_400_000), "18 MB");
        assert_eq!(sized(90_000), "90 KB");
    }

    #[test]
    fn the_ledger_says_which_of_hydras_packs_are_installed() {
        let pool = std::env::temp_dir().join(format!("hydra-packs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pool);
        std::fs::create_dir_all(pool.join("packs")).unwrap();
        assert!(installed(&kept(&pool)).is_empty(), "no ledger yet");
        std::fs::write(
            gs_base::packs::ledger_path(&pool),
            "[pack.rangerly]\nversion = \"1.0.0\"\nkind = \"frames\"\n\
             [pack.forms]\nversion = \"3\"\nkind = \"forms\"\n\
             [pack.doll_nishi]\nversion = \"1\"\nkind = \"dolls\"\n\
             [pack.orb_fill_lava]\nversion = \"2\"\nkind = \"orb_fills\"\n",
        )
        .unwrap();
        let have = installed(&kept(&pool));
        assert!(
            !have.contains_key("rangerly"),
            "a frame recipe pack is not listed"
        );
        assert_eq!(have.get("orb_fill_lava").map(String::as_str), Some("2"));
        assert_eq!(have.get("doll_nishi").map(String::as_str), Some("1"));
        assert!(!have.contains_key("forms"));
        assert!(remove(&pool, "nope").unwrap_err().contains("nope"));
        let _ = std::fs::remove_dir_all(&pool);
    }
}
