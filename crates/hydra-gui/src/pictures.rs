//! Pictures the window draws from the player's files: a bar's images, a
//! doll's picture and its overlays, a hotbar's icons.
//!
//! Read and decoded off the window's thread (`crate::disk`): a picture is
//! drawn from what was last read of it, and the first time it is asked for
//! it is not drawn until it has been. A picture the player changes is read
//! again, and one that failed to load -- not there yet, or half copied --
//! is tried again: its file's modification time is looked at **at most
//! once a second**, and the picture read again only when that changed.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Instant;

#[cfg(test)]
use crate::disk::LOOK_AGAIN;

/// What every picture is kept under in Hydra's disk, before the number of
/// the windows it was made for.
const KEPT: &str = "picture@";

/// The number of the windows `context` draws: a texture is theirs, so one
/// made for windows since closed is never given to those opened after.
/// The first time new windows ask, what windows gone made is let go.
fn windows(context: &egui::Context) -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    /// Each windows' number, and a mark they hold: gone with them.
    static LIVE: Mutex<Vec<(u64, Weak<()>)>> = Mutex::new(Vec::new());
    let id = egui::Id::new("hydra-windows-number");
    let (number, new) = context.data_mut(|data| {
        if let Some((number, _)) = data.get_temp::<(u64, Arc<()>)>(id) {
            (number, None)
        } else {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let mark = Arc::new(());
            let held = Arc::downgrade(&mark);
            data.insert_temp(id, (number, mark));
            (number, Some(held))
        }
    });
    if let Some(held) = new {
        let mut live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
        let gone: Vec<u64> = live
            .iter()
            .filter(|(_, mark)| mark.strong_count() == 0)
            .map(|(number, _)| *number)
            .collect();
        live.retain(|(_, mark)| mark.strong_count() > 0);
        live.push((number, held));
        drop(live);
        if !gone.is_empty() {
            crate::disk::Disk::hydras().forget_where(|key| {
                key.strip_prefix(KEPT)
                    .and_then(|rest| rest.split_once(':'))
                    .and_then(|(number, _)| number.parse::<u64>().ok())
                    .is_some_and(|number| gone.contains(&number))
            });
        }
    }
    number
}

/// The picture at `path` as a texture, or `None` when it cannot be read.
pub(crate) fn picture(context: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    picture_at(context, path, Instant::now())
}

/// [`picture`], grey: a hotbar's icon drawn so, or dimmed.
pub(crate) fn grey_picture(context: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    let owned = context.clone();
    kept_at(context, "grey-picture", path, Instant::now(), move |path| {
        read_as(&owned, path, Read::GREY)
    })
}

/// [`picture`], repeating: a strip whose right end meets its left, drawn
/// round a ring or along a bar as many times as fit, so a mesh's texture
/// coordinates may run past one and wrap.
pub(crate) fn strip(context: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    let owned = context.clone();
    kept_at(context, "strip", path, Instant::now(), move |path| {
        read_as(&owned, path, Read::STRIP)
    })
}

/// Whether the strip background at `path` spans its ring or bar once over,
/// as the `backgrounds.toml` beside it says of the picture's name (`span =
/// true`); not said, and it repeats, as a fill strip does. Read as a
/// picture is: again only when the file changes.
pub(crate) fn strip_spans(context: &egui::Context, path: &str) -> bool {
    let picture = Path::new(path);
    let Some(folder) = picture.parent() else {
        return false;
    };
    let name = picture
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let list = folder
        .join("backgrounds.toml")
        .to_string_lossy()
        .into_owned();
    let spans: Option<std::sync::Arc<std::collections::BTreeMap<String, bool>>> =
        kept_at(context, "backgrounds", &list, Instant::now(), |list| {
            let text = std::fs::read_to_string(list).ok()?;
            let table: toml::Table = toml::from_str(&text).ok()?;
            Some(std::sync::Arc::new(
                table
                    .into_iter()
                    .map(|(name, entry)| {
                        let span = entry
                            .get("span")
                            .and_then(toml::Value::as_bool)
                            .unwrap_or(false);
                        (name, span)
                    })
                    .collect(),
            ))
        });
    spans.is_some_and(|spans| spans.get(&name).copied().unwrap_or(false))
}

/// The overlay kit in `folder`: its rails read so they repeat, its caps,
/// and the rail and cap depths its `kit.toml` gives; none when any is
/// missing. Each file is read as a picture is: again only when it changes.
pub(crate) fn kit(context: &egui::Context, folder: &str) -> Option<crate::bar::Kit> {
    let folder = Path::new(folder);
    let path = |name: &str| folder.join(name).to_string_lossy().into_owned();
    let measures: Option<(f32, f32)> =
        kept_at(context, "kit", &path("kit.toml"), Instant::now(), |list| {
            let text = std::fs::read_to_string(list).ok()?;
            let table: toml::Table = toml::from_str(&text).ok()?;
            let number = |key: &str| {
                table.get(key).and_then(|value| {
                    value.as_float().or_else(|| {
                        value
                            .as_integer()
                            .and_then(|whole| i32::try_from(whole).ok())
                            .map(f64::from)
                    })
                })
            };
            #[allow(clippy::cast_possible_truncation)]
            Some((number("rail")? as f32, number("cap")? as f32))
        });
    let (rail, cap) = measures?;
    let rails = strip(context, &path("rails.png"))?;
    let cap_left = picture(context, &path("cap_left.png"))?;
    let cap_right = picture(context, &path("cap_right.png"))?;
    Some(crate::bar::Kit {
        rails: (rails.id(), rails.size_vec2()),
        cap_left: (cap_left.id(), cap_left.size_vec2()),
        cap_right: (cap_right.id(), cap_right.size_vec2()),
        rail,
        cap,
    })
}

/// Whether the picture at `path` is a vessel: an hourglass, a flask or a
/// lantern from a vessel pack, `vessels/<pack>/<style>/<vessel>.png`, its
/// mask beside it.
pub(crate) fn is_vessel(path: &str) -> bool {
    let picture = Path::new(path);
    picture
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .is_some_and(|folder| folder == "vessels")
}

/// The mask beside the vessel at `path`: `<vessel>_mask.png`.
fn mask_of(path: &str) -> Option<String> {
    let picture = Path::new(path);
    let stem = picture.file_stem()?.to_string_lossy();
    Some(
        picture
            .with_file_name(format!("{stem}_mask.png"))
            .to_string_lossy()
            .into_owned(),
    )
}

/// The vessel at `path` ready to draw, its inside the orb fill at `fill`
/// (none, white, for a plain colour) seen through its mask; none while it
/// is being read, or when the vessel or its mask does not read. The inside
/// is made once for each fill and mask, and again when the mask changes.
pub(crate) fn vessel(
    context: &egui::Context,
    path: &str,
    fill: Option<&str>,
) -> Option<crate::bar::Vessel> {
    let picture = picture(context, path)?;
    let mask = mask_of(path)?;
    let key = format!("{mask}|{}", fill.unwrap_or(""));
    let owned = context.clone();
    let fill = fill.map(str::to_owned);
    let (inside, rows) = kept_watching(context, "vessel-inside", &key, &mask, move |mask| {
        vessel_inside(&owned, mask, fill.as_deref())
    })?;
    Some(crate::bar::Vessel {
        picture: picture.id(),
        inside: inside.id(),
        rows,
    })
}

/// A vessel's inside: the fill at `fill`, grey, its coverage the mask's at
/// `mask` (and the fill's own), the fill sized to the mask; and the mask's
/// running coverage by row.
fn vessel_inside(
    context: &egui::Context,
    mask: &str,
    fill: Option<&str>,
) -> Option<(egui::TextureHandle, std::sync::Arc<[f32]>)> {
    let mask_image = image::open(mask).ok()?.to_luma8();
    let (width, height) = mask_image.dimensions();
    let fill_image = fill.and_then(|fill| image::open(fill).ok()).map(|fill| {
        let fill = fill.to_rgba8();
        if fill.dimensions() == (width, height) {
            fill
        } else {
            image::imageops::resize(&fill, width, height, image::imageops::FilterType::Triangle)
        }
    });
    let mut inside = image::RgbaImage::new(width, height);
    for (x, y, pixel) in inside.enumerate_pixels_mut() {
        let cover = u32::from(mask_image.get_pixel(x, y).0[0]);
        let (grey, alpha) = fill_image.as_ref().map_or((255, 255), |fill| {
            let [red, green, blue, alpha] = fill.get_pixel(x, y).0;
            let grey =
                (u32::from(red) * 299 + u32::from(green) * 587 + u32::from(blue) * 114) / 1000;
            (grey, u32::from(alpha))
        });
        let alpha = cover * alpha / 255;
        let grey = u8::try_from(grey).unwrap_or(u8::MAX);
        pixel.0 = [grey, grey, grey, u8::try_from(alpha).unwrap_or(u8::MAX)];
    }
    let size = [usize::try_from(width).ok()?, usize::try_from(height).ok()?];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, inside.as_raw());
    let name = format!("{mask}#inside#{}", fill.unwrap_or(""));
    let texture = context.load_texture(name, pixels, egui::TextureOptions::LINEAR);
    let rows = crate::bar::vessel::running(mask_image.as_raw(), size[0]);
    Some((texture, rows.into()))
}

/// How a picture is read: as it is, grey, or repeating.
#[derive(Clone, Copy)]
struct Read {
    grey: bool,
    repeats: bool,
}

impl Read {
    const PLAIN: Self = Self {
        grey: false,
        repeats: false,
    };
    const GREY: Self = Self {
        grey: true,
        repeats: false,
    };
    const STRIP: Self = Self {
        grey: false,
        repeats: true,
    };
}

/// The doll calibration of the picture at `path` (`calibration.rs`), kept
/// as a picture is.
pub(crate) fn calibration(context: &egui::Context, path: &str) -> crate::calibration::Calibration {
    kept_at(context, "calibration", path, Instant::now(), |path| {
        Some(crate::calibration::Calibration::of_picture(Path::new(path)))
    })
    .unwrap_or_default()
}

/// How solid the picture at `path` is, here and there: for what lies
/// under the pointer on a picture drawn over others (`compass_art.rs`).
pub(crate) fn solid(context: &egui::Context, path: &str) -> Option<std::sync::Arc<Solid>> {
    kept_at(context, "solid", path, Instant::now(), |path| {
        Solid::read(Path::new(path)).map(std::sync::Arc::new)
    })
}

/// A picture's opacity, kept a quarter its size each way: each kept value
/// the most solid of the pixels it stands for, so a thin line is not lost.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Solid {
    width: usize,
    height: usize,
    alpha: Vec<u8>,
}

/// How many of a picture's pixels, each way, one value of a [`Solid`]
/// stands for.
const SOLID_STEP: u32 = 4;

impl Solid {
    /// The opacity of the picture at `path`; none when it cannot be read.
    fn read(path: &Path) -> Option<Self> {
        let image = image::open(path).ok()?.to_rgba8();
        Some(Self::of(&image))
    }

    /// `image`'s opacity, kept a quarter its size.
    pub(crate) fn of(image: &image::RgbaImage) -> Self {
        let width = image.width().div_ceil(SOLID_STEP);
        let height = image.height().div_ceil(SOLID_STEP);
        let mut alpha = vec![0u8; usize::try_from(width * height).unwrap_or(0)];
        for (x, y, pixel) in image.enumerate_pixels() {
            let at = usize::try_from((y / SOLID_STEP) * width + x / SOLID_STEP).unwrap_or(0);
            if let Some(kept) = alpha.get_mut(at) {
                *kept = (*kept).max(pixel.0[3]);
            }
        }
        Self {
            width: usize::try_from(width).unwrap_or(0),
            height: usize::try_from(height).unwrap_or(0),
            alpha,
        }
    }

    /// How solid it is at `(across, down)`, each a fraction of its width
    /// and height: 0 outside it.
    pub(crate) fn at(&self, (across, down): (f32, f32)) -> u8 {
        if !(0.0..1.0).contains(&across) || !(0.0..1.0).contains(&down) {
            return 0;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a fraction of a few hundred, checked in range above"
        )]
        let (x, y) = (
            (across * self.width as f32) as usize,
            (down * self.height as f32) as usize,
        );
        self.alpha.get(y * self.width + x).copied().unwrap_or(0)
    }

    /// The part of it at least `least` solid, as fractions of its width and
    /// height; none when no part is.
    pub(crate) fn bounds(&self, least: u8) -> Option<egui::Rect> {
        let mut found: Option<(usize, usize, usize, usize)> = None;
        for (at, alpha) in self.alpha.iter().enumerate() {
            if *alpha < least {
                continue;
            }
            let (x, y) = (at % self.width.max(1), at / self.width.max(1));
            found = Some(found.map_or((x, y, x, y), |(left, top, right, bottom)| {
                (left.min(x), top.min(y), right.max(x), bottom.max(y))
            }));
        }
        let (left, top, right, bottom) = found?;
        #[expect(
            clippy::cast_precision_loss,
            reason = "a picture is a few hundred cells"
        )]
        let fraction = |cell: usize, of: usize| cell as f32 / of.max(1) as f32;
        Some(egui::Rect::from_min_max(
            egui::pos2(fraction(left, self.width), fraction(top, self.height)),
            egui::pos2(
                fraction(right + 1, self.width),
                fraction(bottom + 1, self.height),
            ),
        ))
    }
}

/// [`picture`], at `now`.
fn picture_at(context: &egui::Context, path: &str, now: Instant) -> Option<egui::TextureHandle> {
    let owned = context.clone();
    kept_at(context, "picture", path, now, move |path| {
        read(&owned, path)
    })
}

/// What `read` makes of the file at `path`, kept by egui under `kind` and
/// read again only when the file's modification time has changed, looked
/// at no oftener than [`LOOK_AGAIN`].
fn kept_at<T: Clone + Send + Sync + 'static>(
    context: &egui::Context,
    kind: &'static str,
    path: &str,
    now: Instant,
    read: impl FnOnce(&str) -> Option<T> + Send + 'static,
) -> Option<T> {
    kept_watching_at(context, (kind, path), path, now, read)
}

/// What `read` makes of `watched`, kept by egui under `kind` and `key` and
/// read again when `watched`'s modification time has changed: a folder's,
/// for what is in it (`doll_art.rs`).
pub(crate) fn kept_watching<T: Clone + Send + Sync + 'static>(
    context: &egui::Context,
    kind: &'static str,
    key: &str,
    watched: &str,
    read: impl FnOnce(&str) -> Option<T> + Send + 'static,
) -> Option<T> {
    kept_watching_at(context, (kind, key), watched, Instant::now(), read)
}

fn kept_watching_at<T: Clone + Send + Sync + 'static>(
    context: &egui::Context,
    (kind, key): (&'static str, &str),
    path: &str,
    now: Instant,
    read: impl FnOnce(&str) -> Option<T> + Send + 'static,
) -> Option<T> {
    let windows = windows(context);
    crate::disk::Disk::hydras()
        .kept_at(
            &format!("{KEPT}{windows}:{kind}:{key}"),
            Path::new(path),
            (now, Some(&crate::repaint(context))),
            move |path| read(&path.to_string_lossy()),
        )
        .map(|(_, made)| made)
}

/// Whether the picture at `path` has been read: for a test that a picture
/// not shown is never decoded.
#[cfg(test)]
pub(crate) fn was_read(context: &egui::Context, path: &str) -> bool {
    let windows = windows(context);
    crate::disk::Disk::hydras().made(&format!("{KEPT}{windows}:picture:{path}"))
}

/// A picture built into Hydra, `(name, bytes)`, as a texture: decoded once
/// per window and kept under its name. A build that passed its tests has
/// no unreadable picture; were one, a clear pixel stands in.
pub(crate) fn built_in(
    context: &egui::Context,
    (name, bytes): (&'static str, &'static [u8]),
) -> egui::TextureHandle {
    let key = egui::Id::new(("built-in-picture", name));
    if let Some(kept) = context.data(|data| data.get_temp::<egui::TextureHandle>(key)) {
        return kept;
    }
    let pixels = image::load_from_memory(bytes)
        .ok()
        .and_then(|image| {
            let image = image.to_rgba8();
            let size = [
                usize::try_from(image.width()).ok()?,
                usize::try_from(image.height()).ok()?,
            ];
            Some(egui::ColorImage::from_rgba_unmultiplied(
                size,
                image.as_raw(),
            ))
        })
        .unwrap_or_else(|| egui::ColorImage::filled([1, 1], egui::Color32::TRANSPARENT));
    let texture = context.load_texture(name, pixels, egui::TextureOptions::LINEAR);
    context.data_mut(|data| data.insert_temp(key, texture.clone()));
    texture
}

/// A PNG, or any picture the `image` crate reads, as a texture.
fn read(context: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    read_as(context, path, Read::PLAIN)
}

/// The picture at `path` as a texture, read as `how` says.
fn read_as(context: &egui::Context, path: &str, how: Read) -> Option<egui::TextureHandle> {
    let Read { grey, repeats } = how;
    let bytes = std::fs::read(Path::new(path)).ok()?;
    let mut image = image::load_from_memory(&bytes).ok()?;
    // **No larger than a texture can be**: egui asserts it and the GPU refuses it, either way on the
    // window thread, which every character's session shares.
    let most = u32::try_from(context.input(|input| input.max_texture_side)).unwrap_or(u32::MAX);
    if image.width() > most || image.height() > most {
        image = image.resize(most, most, image::imageops::FilterType::Triangle);
    }
    let mut image = image.to_rgba8();
    if grey {
        for pixel in image.pixels_mut() {
            let [red, green, blue, alpha] = pixel.0;
            let luma =
                (u32::from(red) * 299 + u32::from(green) * 587 + u32::from(blue) * 114) / 1000;
            let luma = u8::try_from(luma).unwrap_or(u8::MAX);
            pixel.0 = [luma, luma, luma, alpha];
        }
    }
    let size = [
        usize::try_from(image.width()).ok()?,
        usize::try_from(image.height()).ok()?,
    ];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    let name = match (grey, repeats) {
        (true, _) => format!("{path}#grey"),
        (false, true) => format!("{path}#strip"),
        (false, false) => path.to_owned(),
    };
    let options = if repeats {
        egui::TextureOptions::LINEAR_REPEAT
    } else {
        egui::TextureOptions::LINEAR
    };
    Some(context.load_texture(name, pixels, options))
}

#[cfg(test)]
mod tests {
    use super::{LOOK_AGAIN, picture_at, was_read};
    use std::time::Duration;
    use std::time::{Instant, SystemTime};

    /// A `width` by 1 PNG at `path`, stamped `modified`.
    fn png(path: &std::path::Path, width: u32, modified: SystemTime) -> Option<()> {
        image::RgbaImage::new(width, 1).save(path).ok()?;
        std::fs::File::options()
            .write(true)
            .open(path)
            .ok()?
            .set_modified(modified)
            .ok()
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-pictures-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    /// Windows opened after others closed read their pictures for
    /// themselves: what the others made is let go, never handed on.
    #[test]
    fn windows_opened_again_read_their_own_pictures() {
        let dir = folder("windows");
        let path = dir.join("a.png");
        png(&path, 3, SystemTime::now()).unwrap();
        let at = path.to_string_lossy().into_owned();
        let closed = egui::Context::default();
        assert!(picture_at(&closed, &at, Instant::now()).is_some());
        assert!(was_read(&closed, &at));
        let number = super::windows(&closed);
        drop(closed);
        let opened = egui::Context::default();
        let theirs = picture_at(&opened, &at, Instant::now()).expect("read again");
        assert_eq!(theirs.size()[0], 3);
        assert!(was_read(&opened, &at));
        let theirs_before = format!("{}{number}:picture:{at}", super::KEPT);
        assert!(
            !crate::disk::Disk::hydras().made(&theirs_before),
            "the closed windows' let go"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_changed_picture_is_read_again_and_an_unchanged_one_kept() {
        let dir = folder("changed");
        let path = dir.join("a.png");
        let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        png(&path, 2, then).unwrap();
        let (context, start) = (egui::Context::default(), Instant::now());
        let at = path.to_string_lossy().into_owned();

        let first = picture_at(&context, &at, start).unwrap();
        let later = start + LOOK_AGAIN * 2;
        let kept = picture_at(&context, &at, later).unwrap();
        assert_eq!(kept.id(), first.id(), "unchanged: the same texture");

        png(&path, 5, then + Duration::from_mins(1)).unwrap();
        let soon = picture_at(&context, &at, later + Duration::from_millis(10)).unwrap();
        assert_eq!(soon.size()[0], 2, "not looked at again within the second");
        let again = picture_at(&context, &at, later + LOOK_AGAIN * 2).unwrap();
        assert_eq!(again.size()[0], 5, "changed: read again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A picture wider than the largest texture the window can hold would
    /// kill the window thread, and with it every character; its path is
    /// saved, so again at every start. It is shrunk to fit.
    #[test]
    fn a_picture_too_big_for_a_texture_is_shrunk_to_fit() {
        let dir = folder("big");
        let path = dir.join("big.png");
        let context = egui::Context::default();
        let most = context.input(|input| input.max_texture_side);
        let wide = u32::try_from(most).unwrap() + 1000;
        png(&path, wide, SystemTime::now()).unwrap();
        let at = path.to_string_lossy().into_owned();
        let read = picture_at(&context, &at, Instant::now()).expect("read");
        assert!(read.size()[0] <= most, "{:?} within {most}", read.size());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picture_that_was_not_there_is_read_once_it_is() {
        let dir = folder("missing");
        let path = dir.join("late.png");
        let (context, start) = (egui::Context::default(), Instant::now());
        let at = path.to_string_lossy().into_owned();
        assert!(picture_at(&context, &at, start).is_none());
        png(&path, 3, SystemTime::now()).unwrap();
        let read = picture_at(&context, &at, start + LOOK_AGAIN * 2);
        assert_eq!(read.map(|t| t.size()[0]), Some(3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A vessel is a picture three folders under `vessels`, its mask beside
    /// it by name; its inside is the fill's grey where the mask covers, the
    /// fill sized to the mask, and its rows the mask's running coverage.
    #[test]
    fn a_vessels_inside_is_the_fill_through_its_mask() {
        let dir = folder("vessel");
        let style = dir.join("vessels").join("vessels_craft").join("rope");
        std::fs::create_dir_all(&style).expect("made");
        let flask = style.join("flask.png");
        let path = flask.to_string_lossy().into_owned();
        assert!(super::is_vessel(&path));
        assert!(!super::is_vessel(&dir.join("rim.png").to_string_lossy()));
        assert_eq!(
            super::mask_of(&path).map(std::path::PathBuf::from),
            Some(style.join("flask_mask.png"))
        );
        // A mask of four rows, the bottom two covered; a fill half its size.
        let mut mask = image::GrayImage::new(4, 4);
        for y in 2..4 {
            for x in 0..4 {
                mask.put_pixel(x, y, image::Luma([255]));
            }
        }
        let mask_path = style.join("flask_mask.png");
        mask.save(&mask_path).expect("saved");
        let fill_path = dir.join("fill.png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([100, 100, 100, 255]))
            .save(&fill_path)
            .expect("saved");
        let context = egui::Context::default();
        let (inside, rows) = super::vessel_inside(
            &context,
            &mask_path.to_string_lossy(),
            Some(&fill_path.to_string_lossy()),
        )
        .expect("made");
        assert_eq!(inside.size(), [4, 4], "the mask's size");
        assert_eq!(&rows[..], &[0.0, 0.0, 0.0, 0.5, 1.0]);
        let plain = super::vessel_inside(&context, &mask_path.to_string_lossy(), None);
        assert!(plain.is_some(), "no fill: white through the mask");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
