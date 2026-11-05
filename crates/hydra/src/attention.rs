//! A highlight's sound, speech and notification, played on a thread of its
//! own: the audio device is opened, and lives, on one thread; so does the
//! computer's voice.
//!
//! **Speech** is the computer's own voice (`tts`), opened at the first
//! words as the audio device is at the first sound, and said at the
//! window's volume. A build without the `speech` feature says nothing.
//!
//! **One occurrence, several characters.** Three characters in one room hear
//! one shout. A call another character made within a second -- the same
//! highlight, sound and words -- is that occurrence again, and passes
//! silently. The same character calling twice is two occurrences, which its
//! cooldown has already let through.
//!
//! **The sound** is found by its file name in the sounds folder,
//! `<data>/sounds`, as written or with `.wav`, `.mp3`, `.ogg` or `.flac`
//! after it. A path is never followed ([`hydra_ui::highlight::sound`]). The
//! audio device is opened at the first sound, not before: opening it can take
//! ten seconds on a machine with none.
//!
//! **A notification** is the computer's own: on macOS from its notification
//! centre, as Hydra's (`mac`); elsewhere through `notify-rust`.

use std::collections::VecDeque;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac;

use hydra_board::Called;
use hydra_ui::highlight::sound;
#[cfg(test)]
use hydra_ui::story::Call;

/// How long one thing seen by several characters counts as one.
const SAME: Duration = Duration::from_secs(1);

/// The extensions a sound named without one is tried with.
const EXTENSIONS: [&str; 4] = ["wav", "mp3", "ogg", "flac"];

/// How loud `called`'s sound plays: the highlight's percent of the
/// window's percent, as a factor of the sound's own loudness.
fn loudness(called: &Called) -> f32 {
    let own = f32::from(called.call.volume.unwrap_or(100)) / 100.0;
    let master = f32::from(called.master.min(100)) / 100.0;
    own * master
}

/// Where the sound `named` is: the file of that name in `sounds`, as
/// written or with one of [`EXTENSIONS`]. `None` when it is nowhere, and,
/// before anything is looked for, when `named` is not a file name.
pub(crate) fn found(sounds: &Path, named: &str) -> Option<PathBuf> {
    if sound::refused(named).is_some() {
        return None;
    }
    let file = named.trim();
    let here = sounds.join(file);
    if here.is_file() {
        return Some(here);
    }
    if Path::new(file).extension().is_some() {
        return None;
    }
    EXTENSIONS
        .iter()
        .map(|extension| sounds.join(format!("{file}.{extension}")))
        .find(|path| path.is_file())
}

/// Start the desk on a thread of its own, for the sounds under the data
/// folder `dir`. It stops when every sender is gone.
pub(crate) fn start(dir: &Path) -> Sender<Called> {
    let (desk, calls) = channel();
    let sounds = dir.join("sounds");
    let started = std::thread::Builder::new()
        .name("attention".into())
        .spawn(move || hydra_mem::part(hydra_mem::Part::WindowThreads, || run(&calls, &sounds)));
    if let Err(e) = started {
        eprintln!("[attention] no sounds or notifications: {e}");
    }
    desk
}

/// The desk: each call that passes is played and shown.
fn run(calls: &Receiver<Called>, sounds: &Path) {
    let mut once = Once::default();
    let mut speaker = Speaker::default();
    #[cfg(target_os = "macos")]
    let mut notifier = mac::Notifier::default();
    for called in calls {
        if !once.admit(&called, Instant::now()) {
            continue;
        }
        if let Some(sound) = &called.call.sound {
            speaker.play(sounds, sound, loudness(&called));
        }
        if let Some(words) = &called.call.notify {
            #[cfg(target_os = "macos")]
            notifier.notify(&called.character, words);
            #[cfg(not(target_os = "macos"))]
            notify(&called.character, words);
        }
        if let Some(words) = &called.call.speak {
            speaker.say(words, f32::from(called.master.min(100)) / 100.0);
        }
    }
}

/// What passes the desk: a call, unless another character made the same
/// call within [`SAME`].
#[derive(Debug, Default)]
pub(crate) struct Once {
    recent: VecDeque<(Instant, Called)>,
}

impl Once {
    /// Whether `called` at `now` passes.
    pub(crate) fn admit(&mut self, called: &Called, now: Instant) -> bool {
        while self
            .recent
            .front()
            .is_some_and(|(at, _)| now.saturating_duration_since(*at) >= SAME)
        {
            self.recent.pop_front();
        }
        let seen = self.recent.iter().any(|(_, earlier)| {
            earlier.character != called.character && earlier.call == called.call
        });
        if !seen {
            self.recent.push_back((now, called.clone()));
        }
        !seen
    }
}

/// The audio device, opened at the first sound, and what has been said
/// about it, so each trouble is said once.
#[derive(Default)]
struct Speaker {
    sink: Option<rodio::MixerDeviceSink>,
    /// The device would not open; no sound is tried again.
    broken: bool,
    /// Sounds found nowhere, already said.
    missing: Vec<String>,
    /// The computer's voice, opened at the first words.
    #[cfg(feature = "speech")]
    voice: Option<tts::Tts>,
    /// The voice would not open; no words are tried again.
    mute: bool,
}

impl Speaker {
    /// Play the sound `named` from `sounds` at `loudness`, 1 its own.
    fn play(&mut self, sounds: &Path, named: &str, loudness: f32) {
        let Some(path) = found(sounds, named) else {
            if !self.missing.iter().any(|said| said == named) {
                match sound::refused(named) {
                    Some(why) => eprintln!("[attention] sound `{named}` not played: it {why}"),
                    None => eprintln!(
                        "[attention] no sound `{named}`: put it in {}",
                        sounds.display()
                    ),
                }
                self.missing.push(named.to_owned());
            }
            return;
        };
        if self.broken {
            return;
        }
        if self.sink.is_none() {
            match rodio::DeviceSinkBuilder::open_default_sink() {
                Ok(mut sink) => {
                    sink.log_on_drop(false);
                    self.sink = Some(sink);
                }
                Err(e) => {
                    eprintln!("[attention] no sound: the audio device would not open: {e}");
                    self.broken = true;
                    return;
                }
            }
        }
        let Some(sink) = &self.sink else {
            return;
        };
        let started = File::open(&path)
            .map_err(|e| e.to_string())
            .and_then(|file| {
                rodio::play(sink.mixer(), BufReader::new(file)).map_err(|e| e.to_string())
            });
        match started {
            Ok(sounding) => {
                sounding.set_volume(loudness);
                sounding.detach();
            }
            Err(e) => eprintln!("[attention] {}: {e}", path.display()),
        }
    }
}

impl Speaker {
    /// Say `words` aloud at `volume`, 1 the voice's own.
    #[cfg(feature = "speech")]
    fn say(&mut self, words: &str, volume: f32) {
        if self.mute {
            return;
        }
        if self.voice.is_none() {
            match tts::Tts::default() {
                Ok(voice) => self.voice = Some(voice),
                Err(e) => {
                    eprintln!("[attention] no speech: the computer's voice would not open: {e}");
                    self.mute = true;
                    return;
                }
            }
        }
        let Some(voice) = self.voice.as_mut() else {
            return;
        };
        let _ = voice.set_volume(volume.clamp(0.0, 1.0));
        if let Err(e) = voice.speak(words, false) {
            eprintln!("[attention] not spoken: {e}");
        }
    }

    /// A build without speech: nothing is said, once.
    #[cfg(not(feature = "speech"))]
    fn say(&mut self, _words: &str, _volume: f32) {
        if !self.mute {
            eprintln!("[attention] no speech: this build has none");
            self.mute = true;
        }
    }
}

/// Show `words` as a notification from the computer, for `character`.
#[cfg(not(target_os = "macos"))]
fn notify(character: &str, words: &str) {
    let shown = notify_rust::Notification::new()
        .appname("Hydra")
        .summary(&format!("Hydra: {character}"))
        .body(words)
        .show();
    if let Err(e) = shown {
        eprintln!("[attention] notification not shown: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn called(character: &str, sound: &str) -> Called {
        Called {
            character: character.to_owned(),
            call: Call {
                name: "shout".to_owned(),
                sound: Some(sound.to_owned()),
                volume: None,
                notify: None,
                push: None,
                speak: None,
                rumble: None,
            },
            master: 100,
        }
    }

    /// A sound's loudness is its highlight's percent of the window's.
    #[test]
    fn loudness_is_the_highlights_share_of_the_windows() {
        let mut called = called("Ashryn", "ding");
        assert!((loudness(&called) - 1.0).abs() < f32::EPSILON);
        called.master = 50;
        assert!((loudness(&called) - 0.5).abs() < f32::EPSILON);
        called.call.volume = Some(50);
        assert!((loudness(&called) - 0.25).abs() < f32::EPSILON);
        called.master = 0;
        assert!(loudness(&called).abs() < f32::EPSILON);
    }

    #[test]
    fn one_shout_heard_by_three_sounds_once() {
        let mut once = Once::default();
        let now = Instant::now();
        assert!(once.admit(&called("Ashryn", "ding"), now));
        assert!(!once.admit(&called("Dicate", "ding"), now + Duration::from_millis(300)));
        assert!(
            once.admit(&called("Ashryn", "ding"), now + Duration::from_millis(400)),
            "its own again"
        );
        assert!(once.admit(&called("Dicate", "chime"), now), "another sound");
        assert!(once.admit(&called("Nisugi", "ding"), now + Duration::from_secs(2)));
    }

    #[test]
    fn a_sound_is_found_by_its_name_in_the_folder_and_never_by_a_path() {
        let dir = std::env::temp_dir().join(format!("hydra-sounds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ding.wav"), b"RIFF").unwrap();
        assert_eq!(found(&dir, "ding.wav"), Some(dir.join("ding.wav")));
        assert_eq!(found(&dir, "ding"), Some(dir.join("ding.wav")));
        assert_eq!(found(&dir, "ding.mp3"), None);
        let path = dir.join("ding.wav").display().to_string();
        assert_eq!(found(&dir, &path), None, "a path, though it is there");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
