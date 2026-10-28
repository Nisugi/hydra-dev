//! The pictures scripts place in the story, drawn there: fetched, read and
//! decoded off the window's thread, and kept.
//!
//! What a `src` may lead to is [`hydra_ui::picture`]'s rule, with the
//! pictures folder Hydra's General page sets ([`set_rules`]). Then:
//!
//! - An **https** picture is fetched within [`TIMEOUT`], following a
//!   redirect only to another https address; a **data URI**'s is decoded
//!   from its base64; a **file**'s is read once its real path is found to
//!   lie in the folder.
//! - None is taken past [`MOST_BYTES`], nor decoded past [`MOST_SIDE`]
//!   pixels a side: a picture is never what fills the memory.
//! - PNG, JPEG, GIF (its first frame) and WebP are read, by what the bytes
//!   are, whatever the name says.
//!
//! One thread of its own does the work, a picture at a time, so a host
//! slow to answer holds up other pictures, never a frame. Each picture is
//! kept by where it came from, the newest [`KEPT`] of them; one that failed
//! says why, and is not tried again while it is kept.
//!
//! A picture is drawn at the size it asked for, one side scaled by the
//! other when only one was given, else at its own; never wider than the
//! story, nor longer than [`IMAGE_MOST`] a side. Until it has come, its words
//! stand in its place.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::time::Duration;

use base64::Engine as _;
use egui::{ColorImage, TextureHandle, TextureOptions, Vec2};
use hydra_protocol::frame::{IMAGE_MOST, InlineImage};
use hydra_ui::picture::{self, Source};

/// The most bytes a picture is taken at.
pub(crate) const MOST_BYTES: u64 = 8 * 1024 * 1024;

/// The most pixels a side a picture is decoded at.
pub(crate) const MOST_SIDE: u32 = 4096;

/// How many pictures are kept, the newest.
const KEPT: usize = 64;

/// How long an https picture has to come.
const TIMEOUT: Duration = Duration::from_secs(15);

/// Whether pictures are shown, and the folder a script's files may be read
/// from: Hydra's General page's, set each frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Rules {
    /// Pictures are shown.
    pub(crate) shown: bool,
    /// The pictures folder; `None`, and no file is read.
    pub(crate) folder: Option<PathBuf>,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            shown: true,
            folder: None,
        }
    }
}

fn rules_id() -> egui::Id {
    egui::Id::new("story-picture-rules")
}

/// The rules every window's story draws pictures by, from now.
pub(crate) fn set_rules(context: &egui::Context, rules: Rules) {
    context.data_mut(|data| data.insert_temp(rules_id(), rules));
}

/// The rules the story draws pictures by now.
pub(crate) fn rules(context: &egui::Context) -> Rules {
    context
        .data(|data| data.get_temp(rules_id()))
        .unwrap_or_default()
}

/// One picture, as far as it has come.
enum Kept {
    /// Asked for, and not yet come.
    Coming,
    /// Read, and not yet made a texture.
    Read(ColorImage),
    /// Drawn before: its texture.
    Drawn(TextureHandle),
    /// Why it cannot be shown.
    Failed(String),
}

/// The pictures one window's context keeps, by where each came from, and
/// the order they were last drawn in, the longest undrawn first.
#[derive(Default)]
struct Pictures {
    kept: HashMap<String, Kept>,
    order: VecDeque<String>,
}

impl Pictures {
    /// `key` drawn now: the last to be let go. Drawn each frame, a picture
    /// in view is never the one let go, however many came after it.
    fn touch(&mut self, key: &str) {
        if let Some(at) = self.order.iter().position(|kept| kept == key)
            && let Some(key) = self.order.remove(at)
        {
            self.order.push_back(key);
        }
    }

    /// Let go of the longest undrawn past [`KEPT`], but one still coming:
    /// let go, it would only be asked for again as it is drawn.
    fn trim(&mut self) {
        let mut looked = 0;
        while self.order.len() > KEPT && looked < self.order.len() {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if matches!(self.kept.get(&oldest), Some(Kept::Coming)) {
                self.order.push_back(oldest);
                looked += 1;
            } else {
                self.kept.remove(&oldest);
            }
        }
    }
}

type Shared = Arc<Mutex<Pictures>>;

fn shared(context: &egui::Context) -> Shared {
    context.data_mut(|data| {
        data.get_temp_mut_or_default::<Shared>(egui::Id::new("story-pictures"))
            .clone()
    })
}

fn lock(pictures: &Shared) -> std::sync::MutexGuard<'_, Pictures> {
    pictures.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A picture to read, and where to keep it.
struct Job {
    key: String,
    source: Source,
    folder: Option<PathBuf>,
    into: Shared,
    context: egui::Context,
}

/// `picture` drawn in `ui`: itself once it has come, its words till then,
/// and why, on a hover, when it cannot be shown.
pub(crate) fn draw(ui: &mut egui::Ui, picture: &InlineImage) {
    let rules = rules(ui.ctx());
    let words = picture.alt.as_deref();
    let source = match picture::source(&picture.src, rules.folder.as_deref()) {
        Ok(source) => source,
        Err(why) => {
            not_shown(ui, words, &why);
            return;
        }
    };
    let key = key(&source);
    match texture(ui.ctx(), &key, source, rules.folder) {
        Ok(Some(texture)) => {
            let size = fit(
                texture.size_vec2(),
                (picture.width, picture.height),
                ui.available_width(),
            );
            let response = ui.add(egui::Image::new((texture.id(), size)));
            if let Some(words) = words {
                response.on_hover_text(words);
            }
        }
        Ok(None) => {
            ui.weak(words.map_or_else(
                || "A picture is coming…".to_owned(),
                |words| format!("[{words}]"),
            ));
        }
        Err(why) => not_shown(ui, words, &why),
    }
}

/// That a picture is not shown: its words, or that it is not, and why on a
/// hover.
fn not_shown(ui: &mut egui::Ui, words: Option<&str>, why: &str) {
    let said = words.map_or_else(
        || "A picture is not shown.".to_owned(),
        |words| format!("[{words}]"),
    );
    ui.weak(said).on_hover_text(format!("Not shown: {why}."));
}

/// What a picture is kept by: its address or path, or, for a data URI, a
/// digest of it rather than the whole.
fn key(source: &Source) -> String {
    match source {
        Source::Https(address) => address.clone(),
        Source::File(path) => format!("file:{}", path.display()),
        Source::Data { base64, .. } => {
            let mut hasher = DefaultHasher::new();
            base64.hash(&mut hasher);
            format!("data:{:016x}:{}", hasher.finish(), base64.len())
        }
    }
}

/// The texture of the picture kept as `key`, once it has come; `Ok(None)`
/// while it is coming, asked for the first time it is drawn.
fn texture(
    context: &egui::Context,
    key: &str,
    source: Source,
    folder: Option<PathBuf>,
) -> Result<Option<TextureHandle>, String> {
    let pictures = shared(context);
    let asked = {
        let mut kept = lock(&pictures);
        if kept.kept.contains_key(key) {
            kept.touch(key);
            false
        } else {
            kept.kept.insert(key.to_owned(), Kept::Coming);
            kept.order.push_back(key.to_owned());
            kept.trim();
            true
        }
    };
    if asked {
        ask(Job {
            key: key.to_owned(),
            source,
            folder,
            into: Arc::clone(&pictures),
            context: context.clone(),
        });
    }
    let mut kept = lock(&pictures);
    let Some(entry) = kept.kept.get_mut(key) else {
        return Ok(None);
    };
    if matches!(entry, Kept::Read(_))
        && let Kept::Read(image) = std::mem::replace(entry, Kept::Coming)
    {
        let texture = context.load_texture(key, image, TextureOptions::LINEAR);
        *entry = Kept::Drawn(texture.clone());
        return Ok(Some(texture));
    }
    match entry {
        Kept::Coming | Kept::Read(_) => Ok(None),
        Kept::Failed(why) => Err(why.clone()),
        Kept::Drawn(texture) => Ok(Some(texture.clone())),
    }
}

/// `job` done: on the pictures' own thread, or, under test, at once.
fn ask(job: Job) {
    static THREAD: OnceLock<Option<Mutex<mpsc::Sender<Job>>>> = OnceLock::new();
    if cfg!(test) {
        done(&job);
        return;
    }
    let thread = THREAD.get_or_init(|| {
        let (sender, jobs) = mpsc::channel::<Job>();
        let started = std::thread::Builder::new()
            .name("story-pictures".into())
            .spawn(move || {
                hydra_mem::part(hydra_mem::Part::WindowThreads, || {
                    for job in jobs {
                        done(&job);
                    }
                });
            });
        match started {
            Ok(_) => Some(Mutex::new(sender)),
            Err(e) => {
                eprintln!("[story-pictures] no pictures in the story: {e}");
                None
            }
        }
    });
    match thread {
        Some(sender) => {
            let sent = sender
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(job);
            if let Err(mpsc::SendError(job)) = sent {
                lock(&job.into)
                    .kept
                    .insert(job.key, Kept::Failed("Hydra could not fetch it".to_owned()));
            }
        }
        None => {
            lock(&job.into)
                .kept
                .insert(job.key, Kept::Failed("Hydra could not fetch it".to_owned()));
        }
    }
}

/// `job` read, and kept where it asked; its window asked to draw again.
fn done(job: &Job) {
    let made = read(&job.source, job.folder.as_deref()).map_or_else(Kept::Failed, Kept::Read);
    let mut kept = lock(&job.into);
    // Fallen out while it was read: not kept again.
    if let Some(entry) = kept.kept.get_mut(&job.key) {
        *entry = made;
    }
    drop(kept);
    job.context.request_repaint();
}

/// The picture `source` leads to, read and decoded; or why not.
pub(crate) fn read(source: &Source, folder: Option<&Path>) -> Result<ColorImage, String> {
    let bytes = match source {
        Source::Https(address) => fetched(address)?,
        Source::Data { base64, .. } => decoded(base64)?,
        Source::File(path) => file(path, folder)?,
    };
    picture_of(&bytes)
}

fn too_large() -> String {
    format!("it is larger than {} MB", MOST_BYTES / (1024 * 1024))
}

/// The bytes at `address`, fetched; a redirect followed only to https.
fn fetched(address: &str) -> Result<Vec<u8>, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(concat!("Hydra/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.url().scheme() == "https" && attempt.previous().len() < 5 {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(address)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|e| format!("{address} did not give it: {e}"))?;
    if response
        .content_length()
        .is_some_and(|length| length > MOST_BYTES)
    {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    response
        .take(MOST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{address} broke off: {e}"))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MOST_BYTES {
        return Err(too_large());
    }
    Ok(bytes)
}

/// A data URI's picture, from its base64.
fn decoded(base64: &str) -> Result<Vec<u8>, String> {
    if u64::try_from(base64.len()).unwrap_or(u64::MAX) / 4 * 3 > MOST_BYTES {
        return Err(too_large());
    }
    base64::engine::general_purpose::STANDARD
        .decode(base64)
        .map_err(|e| format!("its base64 does not read: {e}"))
}

/// The file at `path`, read when its real path lies in `folder`.
fn file(path: &Path, folder: Option<&Path>) -> Result<Vec<u8>, String> {
    if !folder.is_some_and(|folder| picture::within(path, folder)) {
        return Err(format!(
            "{} is not a file in the pictures folder",
            path.display()
        ));
    }
    let length = std::fs::metadata(path)
        .map_err(|e| format!("{} cannot be read: {e}", path.display()))?
        .len();
    if length > MOST_BYTES {
        return Err(too_large());
    }
    std::fs::read(path).map_err(|e| format!("{} cannot be read: {e}", path.display()))
}

/// `bytes` decoded as a picture, by what they are.
fn picture_of(bytes: &[u8]) -> Result<ColorImage, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MOST_SIDE);
    limits.max_image_height = Some(MOST_SIDE);
    limits.max_alloc = Some(u64::from(MOST_SIDE) * u64::from(MOST_SIDE) * 8);
    reader.limits(limits);
    let rgba = reader
        .decode()
        .map_err(|e| format!("it is not a picture Hydra reads: {e}"))?
        .to_rgba8();
    let size = [
        usize::try_from(rgba.width()).unwrap_or_default(),
        usize::try_from(rgba.height()).unwrap_or_default(),
    ];
    Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

/// The size a picture of `natural` size is drawn at, asked for `width` and
/// `height`, in `room` points across: one side scaled by the other when only
/// one is asked, its own when neither is; then no wider than `room`, nor
/// longer than [`IMAGE_MOST`] a side.
pub(crate) fn fit(natural: Vec2, (width, height): (Option<u32>, Option<u32>), room: f32) -> Vec2 {
    let points = |n: u32| f32::from(u16::try_from(n).unwrap_or(u16::MAX));
    let aspect = if natural.y > 0.0 {
        natural.x / natural.y
    } else {
        1.0
    };
    let mut size = match (width, height) {
        (Some(width), Some(height)) => Vec2::new(points(width), points(height)),
        (Some(width), None) => Vec2::new(points(width), points(width) / aspect),
        (None, Some(height)) => Vec2::new(points(height) * aspect, points(height)),
        (None, None) => natural,
    };
    let most = points(IMAGE_MOST);
    let longest = size.x.max(size.y);
    if longest > most {
        size *= most / longest;
    }
    let room = room.max(1.0);
    if size.x > room {
        size *= room / size.x;
    }
    size
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    /// The pictures kept are the last drawn, not the first come: one drawn
    /// every frame stays however many come after it, and one still coming
    /// is not let go to be asked for again.
    #[test]
    fn the_pictures_let_go_are_the_longest_undrawn_and_never_one_coming() {
        let mut pictures = Pictures::default();
        let keep = |pictures: &mut Pictures, key: &str, kept: Kept| {
            pictures.kept.insert(key.to_owned(), kept);
            pictures.order.push_back(key.to_owned());
            pictures.trim();
        };
        for n in 0..KEPT {
            keep(&mut pictures, &format!("p{n}"), Kept::Failed(String::new()));
        }
        pictures.touch("p0");
        keep(&mut pictures, "late", Kept::Failed(String::new()));
        assert!(pictures.kept.contains_key("p0"), "drawn again, kept");
        assert!(
            !pictures.kept.contains_key("p1"),
            "the longest undrawn let go"
        );
        assert_eq!(pictures.kept.len(), KEPT);

        let mut coming = Pictures::default();
        for n in 0..=KEPT {
            keep(&mut coming, &format!("c{n}"), Kept::Coming);
        }
        assert_eq!(coming.kept.len(), KEPT + 1, "all still coming, all kept");
    }

    /// A small picture, as PNG bytes: four squares, two of them gold.
    fn png() -> Vec<u8> {
        let image = image::RgbaImage::from_fn(8, 8, |x, y| {
            if (x < 4) == (y < 4) {
                image::Rgba([230, 160, 40, 255])
            } else {
                image::Rgba([40, 40, 48, 255])
            }
        });
        let mut bytes = Vec::new();
        image
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .expect("encoded");
        bytes
    }

    fn data_uri() -> String {
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png())
        )
    }

    fn placed(src: &str, size: Option<u32>) -> InlineImage {
        InlineImage {
            stream: String::new(),
            src: src.to_owned(),
            alt: Some("A checkered tile".to_owned()),
            width: size,
            height: size,
            attrs: Vec::new(),
        }
    }

    /// A picture is drawn at the size asked for, one side by the other when
    /// only one is; at its own when neither; never past the room or the most.
    #[test]
    fn a_picture_is_drawn_at_the_size_it_asked() {
        let natural = Vec2::new(200.0, 100.0);
        assert_eq!(
            fit(natural, (Some(64), Some(32)), 500.0),
            Vec2::new(64.0, 32.0)
        );
        assert_eq!(
            fit(natural, (Some(100), None), 500.0),
            Vec2::new(100.0, 50.0)
        );
        assert_eq!(fit(natural, (None, Some(20)), 500.0), Vec2::new(40.0, 20.0));
        assert_eq!(fit(natural, (None, None), 500.0), natural);
        assert_eq!(
            fit(natural, (None, None), 100.0),
            Vec2::new(100.0, 50.0),
            "the room"
        );
        assert_eq!(
            fit(Vec2::new(4000.0, 2000.0), (None, None), 5000.0),
            Vec2::new(1024.0, 512.0),
            "the most a side"
        );
    }

    /// Each source is read: a data URI's picture, and a file in the folder;
    /// one outside it is not, nor bytes that are no picture.
    #[test]
    fn each_source_is_read_as_its_rule_says() {
        let image = read(
            &picture::source(&data_uri(), None).expect("a data URI"),
            None,
        )
        .expect("read");
        assert_eq!(image.size, [8, 8]);

        let root =
            std::env::temp_dir().join(format!("hydra-story-pictures-{}", std::process::id()));
        let folder = root.join("pictures");
        std::fs::create_dir_all(folder.join("ebon")).expect("made");
        std::fs::write(folder.join("ebon").join("tile.png"), png()).expect("written");
        std::fs::write(root.join("outside.png"), png()).expect("written");
        std::fs::write(folder.join("words.png"), b"not a picture").expect("written");
        let inside = picture::source("ebon/tile.png", Some(&folder)).expect("taken");
        assert!(read(&inside, Some(&folder)).is_ok());
        let outside = Source::File(root.join("outside.png"));
        assert!(read(&outside, Some(&folder)).is_err(), "outside the folder");
        assert!(read(&inside, None).is_err(), "no folder");
        let words = picture::source("words.png", Some(&folder)).expect("taken");
        assert!(read(&words, Some(&folder)).is_err(), "not a picture");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Drawn, a picture is itself once it has come; one that cannot be shown
    /// says so, by its words.
    #[test]
    fn a_picture_is_drawn_or_says_why_not() {
        let shown = placed(&data_uri(), Some(32));
        let harness = Harness::builder()
            .with_size((200.0, 80.0))
            .build_ui(move |ui| draw(ui, &shown));
        assert!(
            harness.query_by_label("[A checkered tile]").is_none(),
            "drawn"
        );

        let refused = placed("http://example.com/a.png", None);
        let harness = Harness::builder()
            .with_size((200.0, 80.0))
            .build_ui(move |ui| draw(ui, &refused));
        assert!(
            harness.query_by_label("[A checkered tile]").is_some(),
            "its words"
        );
    }

    /// A picture in the story as a player sees it, between two lines,
    /// compared with the committed image.
    #[test]
    fn a_picture_in_the_story_as_drawn() {
        let shown = placed(&data_uri(), Some(48));
        let mut harness = Harness::builder()
            .with_size((240.0, 120.0))
            .renderer(crate::test_gpu::renderer())
            .build_ui(move |ui| {
                ui.label("A gnomish tinker sets out her wares.");
                draw(ui, &shown);
                ui.label("The lanterns flicker.");
            });
        harness.run();
        crate::fixture::picture(&mut harness, "story_picture");
    }
}
