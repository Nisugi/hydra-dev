//! A pressed key's macro, done: commands sent on the
//! character as if typed, the command input filled, or one of Hydra's
//! actions asked of the window as its own button would ask it. A send
//! macro's commands after a wait are kept here and sent when it is over,
//! each frame sending those due and asking for a frame at the next.
//!
//! **The keys the fork catches**: the numpad's, through
//! its numpad channel, and those egui has no name for -- Pause, Scroll Lock
//! and the rest -- through its key capture, pinned at `ed8b264`. Each is told
//! only the bound keys, so an unbound one still types or reaches egui; while
//! the Keys page waits for a key it is told every one, and the first press
//! goes to the page. On macOS the Clear key, which winit calls `NumLock`, is
//! always caught: it switches the numpad between typing and sending its
//! keys, as `NumLock` does elsewhere. Each is told the keys of the play
//! window that last had the keyboard, its character's own among them.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::NumpadCaptureMode;
use winit::keyboard::KeyCode;

use super::App;
use crate::PlayWindow as _;
use crate::keys::binding::Step;
use crate::keys::page::{KeyChange, Place};
use crate::keys::{self, Action, KeyFile, Macro, Whose};
use crate::play::{Asked, Play};
use crate::seat::Seat;

/// How the fork catches the numpad: everything while the Keys page waits
/// for a key, so none is typed as its digit; on macOS, which has no
/// `NumLock`, all of it or none as the Clear key last switched it; elsewhere
/// `NumLock` decides, unless the keybinds file says `numpad = "always"`.
///
/// `clear` is how Clear last switched the numpad, on a Mac; `None`
/// elsewhere.
pub(super) fn numpad_mode(waiting: bool, clear: Option<bool>, always: bool) -> NumpadCaptureMode {
    match (waiting, clear) {
        (true, _) | (false, Some(true)) => NumpadCaptureMode::Always,
        (false, Some(false)) => NumpadCaptureMode::Off,
        (false, None) if always => NumpadCaptureMode::Always,
        (false, None) => NumpadCaptureMode::NumLockAware,
    }
}

/// The macros the keys pressed in a play window this frame do, and whether
/// it has the keyboard: those egui saw, taken from its input before anything
/// draws so no widget sees a bound key, then, while it has the keyboard,
/// those the fork `caught`. One on the command input while something else
/// has the keyboard is left to that.
pub(super) fn pressed(
    ui: &egui::Ui,
    keys: keys::Keys<'_>,
    play: &mut Play,
    caught: &mut Vec<keys::Chord>,
) -> (Vec<Macro>, bool) {
    let typing = play.typing(ui.ctx());
    let aside = |made: &Macro| matches!(made, Macro::Act(action) if action.on_input() && !typing);
    let mut pressed = ui.ctx().input_mut(|input| keys.take(input, aside));
    // A hotbar button's own key, when no keybind holds it.
    let bound = |chord: &keys::Chord| keys.does(chord).is_some();
    let hotbars = play.hotbars_mut();
    hotbars.keybinds_hold(bound);
    pressed.extend(ui.ctx().input_mut(|input| hotbars.take(input, bound)));
    let focused = ui.input(|input| input.focused);
    if focused {
        pressed.extend(
            caught
                .drain(..)
                .filter_map(|chord| keys.does(&chord).cloned())
                .filter(|made| !aside(made)),
        );
    }
    (pressed, focused)
}

/// A command a send macro sends once its wait is over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Later {
    /// When.
    at: Instant,
    /// On which character's session.
    session: u32,
    /// The command.
    line: String,
}

/// What a play window asks for when a key performs `action`: what its own
/// button asks. An action on its command input or its windows it does
/// itself (`Play::act`), and a line it sends is asked to be sent.
pub(super) fn asked(context: &egui::Context, window: &mut Play, action: Action) -> Option<Asked> {
    Some(match action {
        Action::Set(set) => Asked::UseSet(set),
        Action::Character(n) => Asked::Character(n),
        _ => return window.act(context, action).map(Asked::Send),
    })
}

impl App {
    /// Read the keybinds file again, and say what it bound; each
    /// character's own is read again off the window's thread, and replaces
    /// what is held once it has been. A file a change of the player's waits
    /// to be written to is taken as Hydra holds it.
    pub(super) fn read_keys(&mut self) {
        let every = self.keys_file.clone();
        for path in self.mine.keys() {
            crate::disk::Disk::hydras().look_again(&mine_key(path));
        }
        if !crate::store::pending(&every) {
            self.key_texts.remove(&every);
        }
        if !self.key_texts.contains_key(&every) {
            self.key_texts
                .insert(every.clone(), std::fs::read_to_string(&every).ok());
        }
        let text = self.key_texts.get(&every).cloned().flatten();
        self.take_keys(text.as_deref().unwrap_or_default());
    }

    /// Every character's keys, as `text` says, in force; what they bound
    /// said.
    fn take_keys(&mut self, text: &str) {
        let file = &self.keys_file;
        let (keys, problems) = crate::keys::Keybinds::read(text);
        self.keys_said = std::iter::once(match keys.changed() {
            0 => format!(
                "{} keys bound, all Hydra's: change them here, and the changes are kept in {}.",
                keys.len(),
                file.display()
            ),
            changed => format!(
                "{} keys bound, {changed} of them yours, from {}.",
                keys.len(),
                file.display()
            ),
        })
        .chain(problems)
        .collect();
        self.clear_sends = keys.numpad_always();
        self.keys = keys;
        self.catch_again = true;
    }

    /// The keys file of `seat`'s character, beside its layout.
    pub(super) fn mine_path(&self, seat: &Seat) -> PathBuf {
        keys::character_path(&self.layouts, seat.instance.as_deref(), &seat.name)
    }

    /// The keys file of the character on game `game` called `name`, seated
    /// or not: the settings menu shows any roster character's.
    pub(super) fn mine_path_of(&self, game: &str, name: &str) -> PathBuf {
        keys::character_path(&self.layouts, hydra_net::instance(game), name)
    }

    /// The character's keys file at `file`, as last read: off the window's
    /// thread (`crate::disk`), so until it has been the character has none
    /// of its own. A newer read replaces what is held, unless a change of
    /// the player's waits to be written to it, and the keys caught natively
    /// are worked out again.
    pub(super) fn load_mine(&mut self, file: Option<&Path>) {
        let Some(file) = file else {
            return;
        };
        let read = crate::disk::Disk::hydras().kept(&mine_key(file), file, None, |path| {
            Some(Arc::new(std::fs::read_to_string(path).ok()))
        });
        let Some((generation, text)) = read else {
            return;
        };
        let newer = self
            .mine_read
            .get(file)
            .is_none_or(|&read| generation > read);
        if !newer || crate::store::pending(file) {
            return;
        }
        let text = Option::clone(&text);
        let mine = KeyFile::read(text.as_deref().unwrap_or_default(), Whose::Character);
        self.mine.insert(file.to_owned(), mine);
        self.mine_read.insert(file.to_owned(), generation);
        self.key_texts.insert(file.to_owned(), text);
        self.catch_again = true;
    }

    /// The character's keys file at `path` read now, when it has not been
    /// read yet: an import writes into a character whose window is not
    /// open. A read off the window's thread that comes after replaces it
    /// as [`Self::load_mine`] says.
    pub(super) fn mine_now(&mut self, path: &Path) {
        if path == self.keys_file || self.key_texts.contains_key(path) {
            return;
        }
        let text = std::fs::read_to_string(path).ok();
        let mine = KeyFile::read(text.as_deref().unwrap_or_default(), Whose::Character);
        self.mine.insert(path.to_owned(), mine);
        self.key_texts.insert(path.to_owned(), text);
        self.catch_again = true;
    }

    /// The text Hydra holds of the keys file at `path`, nothing for none;
    /// a character's asked for when it has not been.
    ///
    /// # Errors
    ///
    /// It has not been read yet.
    fn key_text(&mut self, path: &Path) -> Result<String, String> {
        if path != self.keys_file {
            self.load_mine(Some(path));
        }
        match self.key_texts.get(path) {
            Some(text) => Ok(text.clone().unwrap_or_default()),
            None => Err("Nothing was changed: the keys file is still being read.".to_owned()),
        }
    }

    /// The keys file at `path` made `text`: in force at once, and `redo`
    /// made to the file with the next batch of saves.
    pub(super) fn keys_written(&mut self, path: &Path, text: String, redo: crate::store::Edit) {
        if path == self.keys_file {
            self.take_keys(&text);
        } else {
            let mine = KeyFile::read(&text, Whose::Character);
            self.mine.insert(path.to_owned(), mine);
            self.catch_again = true;
        }
        self.key_texts.insert(path.to_owned(), Some(text));
        let dir = path.parent().unwrap_or(Path::new(".")).to_owned();
        crate::store::edit(&dir, path, redo);
    }

    /// What a play window says of its keys: every character's, then how
    /// many of `name`'s own there are and the set it uses, and what is
    /// wrong in its file.
    pub(super) fn keys_said(
        &self,
        mine: Option<&(KeyFile, Vec<String>)>,
        name: &str,
    ) -> Vec<String> {
        let mut said = self.keys_said.clone();
        if let Some((mine, problems)) = mine {
            if mine.len() > 0 {
                said.push(format!("{} of {name}'s own.", mine.len()));
            }
            if mine.chosen != 0 {
                said.push(format!("Macro set {} in use, over set 0.", mine.chosen));
            }
            said.extend(problems.iter().cloned());
        }
        said
    }

    /// The play window of `session`, whose character's keys file is
    /// `file`, has the keyboard: the fork catches its keys, and is told so
    /// when it did not have it before.
    pub(super) fn took_keyboard(&mut self, session: u32, file: PathBuf) {
        self.keyboard_now = Some(session);
        if self.focused.as_ref().map(|(had, _)| *had) != Some(session) {
            self.focused = Some((session, file));
            self.catch_again = true;
        }
    }

    /// The play window of `seats`' `n`th character, from 1, opened and
    /// given the keyboard; nothing past the last.
    pub(super) fn bring(&mut self, context: &egui::Context, seats: &[Arc<Seat>], n: u8) {
        let Some(seat) = usize::from(n).checked_sub(1).and_then(|at| seats.get(at)) else {
            return;
        };
        if let Some(character) = self.characters.get_mut(&seat.id) {
            character.open = true;
        }
        context.send_viewport_cmd_to(seat.viewport(), egui::ViewportCommand::Focus);
    }

    /// No play window had the keyboard this frame: the hub or another
    /// program has it, and the fork is told to catch none of the play
    /// windows' keys, so a bound `NumpadEnter` still sends the hub's login
    /// form.
    pub(super) fn left_keyboard(&mut self) {
        if self.keyboard_now.is_none() && self.focused.take().is_some() {
            self.catch_again = true;
        }
    }

    /// `made`, a send macro, on `seat` from `now`: its commands before any
    /// wait sent at once, the rest kept until their waits are over.
    pub(super) fn send_macro(&mut self, seat: &Seat, made: &Macro, now: Instant) {
        let Ok(steps) = made.steps() else {
            return;
        };
        let mut at = now;
        for step in steps {
            match step {
                Step::Wait(wait) => at += wait,
                Step::Line(line) if at <= now => seat.send(&line),
                Step::Line(line) => self.later.push(Later {
                    at,
                    session: seat.id,
                    line,
                }),
            }
        }
    }

    /// The kept commands whose wait is over by `now`, sent in the order
    /// they were kept, to their characters among `seats`; one whose
    /// character has gone is dropped. How long until the next is due.
    pub(super) fn send_due(&mut self, seats: &[Arc<Seat>], now: Instant) -> Option<Duration> {
        let (due, kept): (Vec<Later>, Vec<Later>) =
            self.later.drain(..).partition(|later| later.at <= now);
        self.later = kept;
        for later in due {
            if let Some(seat) = seats.iter().find(|seat| seat.id == later.session) {
                seat.send(&later.line);
            }
        }
        self.later
            .iter()
            .map(|later| later.at.saturating_duration_since(now))
            .min()
    }

    /// Whether the Keys page is waiting for a key to be pressed.
    fn page_waiting(&self) -> bool {
        self.settings.waiting_for_key()
    }

    /// Tell the fork which keys to catch, when that has changed: the Keys
    /// page began or stopped waiting for a key, the keybinds were read
    /// again, Clear switched the numpad, or the keyboard went to another
    /// play window or to none.
    pub(super) fn catch(&mut self, frame: &mut eframe::Frame) {
        let waiting = self.page_waiting();
        if waiting != self.page_waits {
            self.page_waits = waiting;
            self.catch_again = true;
        }
        if !std::mem::take(&mut self.catch_again) {
            return;
        }
        let mac = cfg!(target_os = "macos");
        frame.set_numpad_capture_mode(numpad_mode(
            waiting,
            mac.then_some(self.clear_sends),
            self.keys.numpad_always(),
        ));
        let (numpad, captured) = self.keys_to_catch(waiting, mac);
        frame.set_numpad_capture_keys(numpad);
        frame.set_key_capture(captured);
    }

    /// What the fork is to catch: the numpad keys by the fork's names, all
    /// of them for `None`, and the keys egui has no name for. While the
    /// Keys page is `waiting` for a key, every one; while a play window has
    /// the keyboard, those its keys bind; while none has, none of them. On
    /// a Mac (`mac`), always Clear, the numpad's switch.
    pub(super) fn keys_to_catch(
        &mut self,
        waiting: bool,
        mac: bool,
    ) -> (Option<HashSet<String>>, HashSet<KeyCode>) {
        let file = self.focused.as_ref().map(|(_, file)| file.clone());
        self.load_mine(file.as_deref());
        let mine = file
            .as_ref()
            .and_then(|file| self.mine.get(file))
            .map(|(mine, _)| mine);
        let keys = self.keys.of(mine);
        let (numpad, mut captured) = match (waiting, self.focused.is_some()) {
            (true, _) => (None, keys::capturable()),
            (false, true) => (Some(keys.numpad_caught()), keys.key_capture()),
            (false, false) => (Some(HashSet::new()), HashSet::new()),
        };
        if mac {
            captured.insert(keys::NUM_LOCK);
        }
        (numpad, captured)
    }

    /// The fork's presses this frame, of the numpad (`numpad`) and of the
    /// keys egui has no name for (`captured`): `NumLock` as the numpad's
    /// show it; on a Mac (`mac`), Clear switching the numpad; the bound
    /// ones, for the play window with the keyboard to do; or, while the
    /// Keys page waits for a key, the first press, for it.
    pub(super) fn caught_pressed(
        &mut self,
        numpad: &[eframe::NumpadKeyEvent],
        captured: &[eframe::CapturedKeyEvent],
        mac: bool,
    ) {
        if let Some(on) = numpad.iter().rev().find_map(|event| event.numlock_on) {
            self.numlock = Some(on);
        }
        let clear = winit::keyboard::PhysicalKey::Code(keys::NUM_LOCK);
        let (switches, captured): (Vec<_>, Vec<_>) = captured
            .iter()
            .partition(|event| event.physical_key == clear);
        if mac && switches.iter().any(|event| event.pressed && !event.repeat) {
            self.clear_sends = !self.clear_sends;
            self.catch_again = true;
        }
        if self.page_waiting() {
            self.caught.clear();
            let numpad = numpad
                .iter()
                .filter(|event| !event.repeat)
                .find_map(keys::numpad_chord);
            let other = captured
                .iter()
                .filter(|event| !event.repeat)
                .find_map(|event| keys::captured_chord(event));
            self.caught_for_page = numpad.or(other).map(|chord| chord.written());
            return;
        }
        self.caught_for_page = None;
        let mine = self
            .focused
            .as_ref()
            .and_then(|(_, file)| self.mine.get(file))
            .map(|(mine, _)| mine);
        let keys = self.keys.of(mine);
        // A held key's repeats only do a send again (`keys::repeats`).
        self.caught = numpad
            .iter()
            .filter_map(|event| Some((keys::numpad_caught(event)?, event.repeat)))
            .chain(
                captured
                    .iter()
                    .filter_map(|event| Some((keys::captured_chord(event)?, event.repeat))),
            )
            .filter(|(chord, repeat)| {
                keys.does(chord)
                    .is_some_and(|made| !repeat || keys::repeats(made))
            })
            .map(|(chord, _)| chord)
            .collect();
    }

    /// Make `change`, asked on the Keys page or by a key, to the file it is
    /// for: every character's keybinds file, or `seat`'s character's own.
    /// What was done, in words for the player; then the keys are read
    /// again.
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    pub(super) fn key_change(&mut self, seat: &Seat, change: &KeyChange) -> Result<String, String> {
        let mine = (self.mine_path(seat), seat.name.clone());
        self.key_change_for(Some(&mine), change)
    }

    /// [`Self::key_change`], to the keys of the character whose own file
    /// and name are `mine`, or every character's alone (`None`).
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    pub(super) fn key_change_for(
        &mut self,
        mine: Option<&(PathBuf, String)>,
        change: &KeyChange,
    ) -> Result<String, String> {
        self.key_change_made(mine, change)
    }

    fn key_change_made(
        &mut self,
        mine: Option<&(PathBuf, String)>,
        change: &KeyChange,
    ) -> Result<String, String> {
        let every = self.keys_file.clone();
        let file = |place_every: bool| match (place_every, mine) {
            (true, _) => Ok((
                (every.clone(), Whose::Every),
                "Every character's keys".to_owned(),
            )),
            (false, Some((mine, name))) => {
                Ok(((mine.clone(), Whose::Character), format!("{name}'s keys")))
            }
            (false, None) => Err("Pick a character to change its own keys.".to_owned()),
        };
        let place_every = match change {
            KeyChange::Bind { place, .. }
            | KeyChange::Unbind { place, .. }
            | KeyChange::Restore { place, .. } => place.every,
            KeyChange::NumpadAlways(_) => true,
            KeyChange::Choose(_) => false,
            KeyChange::Share {
                key,
                does,
                set,
                every: to_every,
            } => {
                let ((to, to_whose), said) = file(*to_every)?;
                let ((from, from_whose), _) = file(!*to_every)?;
                let place = |every| Place { set: *set, every };
                let bound = KeyChange::Bind {
                    key: key.clone(),
                    does: does.clone(),
                    was: None,
                    place: place(*to_every),
                };
                let taken = KeyChange::Restore {
                    key: key.clone(),
                    place: place(!*to_every),
                };
                let (to_name, from_name) = (name_of(&to), name_of(&from));
                let (old_to, old_from) = (self.key_text(&to)?, self.key_text(&from)?);
                let (new_to, new_from, _) = keys::write::made_pair(
                    ((&to_name, &old_to), to_whose, &bound),
                    ((&from_name, &old_from), from_whose, &taken),
                    (&self.keys, &said),
                )?;
                let keys = self.keys.clone();
                for (path, text, name, whose, made) in [
                    (to, new_to, to_name, to_whose, bound),
                    (from, new_from, from_name, from_whose, taken),
                ] {
                    let (keys, said) = (keys.clone(), said.clone());
                    let redo = Box::new(move |now: &str| {
                        keys::write::made(now, (&name, whose), &made, (&keys, &said))
                            .map(|(text, _)| text)
                    });
                    self.keys_written(&path, text, redo);
                }
                return Ok(format!(
                    "{said}: {key} is {} now.",
                    if *to_every {
                        "every character's"
                    } else {
                        "only this character's"
                    }
                ));
            }
        };
        let ((path, whose), said) = file(place_every)?;
        let name = name_of(&path);
        let old = self.key_text(&path)?;
        let (text, done) = keys::write::made(&old, (&name, whose), change, (&self.keys, &said))?;
        let (keys, made) = (self.keys.clone(), change.clone());
        let redo = Box::new(move |now: &str| {
            keys::write::made(now, (&name, whose), &made, (&keys, &said)).map(|(text, _)| text)
        });
        self.keys_written(&path, text, redo);
        Ok(done)
    }

    /// The text Hydra holds of the keys file at `path`, for an import.
    ///
    /// # Errors
    ///
    /// It has not been read yet.
    pub(super) fn keys_text(&mut self, path: &Path) -> Result<String, String> {
        self.key_text(path)
    }
}

/// A file's name, for what is said of it.
pub(super) fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

impl App {}

/// What a character's keys file is kept under in the disk cache.
fn mine_key(file: &Path) -> String {
    format!("keys:{}", file.display())
}
