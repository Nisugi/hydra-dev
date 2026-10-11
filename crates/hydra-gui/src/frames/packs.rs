//! Frame packs: libraries of parts and recipes published in the studio's
//! catalogue, fetched on a click and installed by the studio's own pack
//! module into the data folder, the pool every pack of art goes into.
//!
//! The catalogue, `packs.toml` at the top of the studio's assets
//! repository, lists every pack with its kind, version, size, SHA-256 and
//! zip; the frame packs are those of kind `frames`. A pack's files land
//! under `global/images/frames/packs/<id>/`, its version in the pool's
//! ledger. Nothing is fetched without a click, and what is installed keeps
//! working offline.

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

/// The kind of pack this is about.
const KIND: &str = "frames";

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

    /// The frame packs alone.
    pub(crate) fn frames(&self) -> impl Iterator<Item = &Offered> {
        self.packs.iter().filter(|pack| pack.kind == KIND)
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

/// Every frame pack the pool's ledger says is installed, by id, with its
/// version.
pub(crate) fn installed(pool: &Path) -> BTreeMap<String, String> {
    gs_base::packs::ledger(pool)
        .map(|ledger| {
            ledger
                .pack
                .into_iter()
                .filter(|(_, pack)| pack.kind == KIND)
                .map(|(id, pack)| (id, pack.version))
                .collect()
        })
        .unwrap_or_default()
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
            let landed = fetch_bytes(&pack.url, pack.size).and_then(|bytes| {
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

/// The bytes at `url`: at most `expected` or [`MOST`], whichever is more.
fn fetch_bytes(url: &str, expected: u64) -> Result<Vec<u8>, String> {
    let response = client()?
        .get(url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|why| format!("{url}: {why}"))?;
    let most = MOST.max(expected);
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
    fn a_catalogue_reads_and_the_frame_packs_are_picked_out() {
        let catalogue = Catalogue::parse(
            "[[pack]]\nid = \"rangerly\"\ntitle = \"Rangerly\"\nkind = \"frames\"\nversion = \"1.0.0\"\n\
             size = 18400000\nsha256 = \"ab\"\nurl = \"https://x/r.zip\"\n\
             [[pack]]\nid = \"forms\"\nkind = \"forms\"\nversion = \"2\"\nurl = \"https://x/f.zip\"\n\
             [[pack]]\nid = \"ember\"\nkind = \"frames\"\nurl = \"https://x/e.zip\"\n",
        )
        .unwrap();
        assert_eq!(catalogue.packs.len(), 3);
        let frames: Vec<&str> = catalogue.frames().map(|pack| pack.id.as_str()).collect();
        assert_eq!(
            frames,
            ["rangerly", "ember"],
            "the forms pack is not a frame pack"
        );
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
    fn the_ledger_says_which_frame_packs_are_installed() {
        let pool = std::env::temp_dir().join(format!("hydra-packs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pool);
        std::fs::create_dir_all(pool.join("packs")).unwrap();
        assert!(installed(&pool).is_empty(), "no ledger yet");
        std::fs::write(
            gs_base::packs::ledger_path(&pool),
            "[pack.rangerly]\nversion = \"1.0.0\"\nkind = \"frames\"\n\
             [pack.forms]\nversion = \"3\"\nkind = \"forms\"\n",
        )
        .unwrap();
        let have = installed(&pool);
        assert_eq!(have.get("rangerly").map(String::as_str), Some("1.0.0"));
        assert!(!have.contains_key("forms"));
        assert!(remove(&pool, "nope").unwrap_err().contains("nope"));
        let _ = std::fs::remove_dir_all(&pool);
    }
}
