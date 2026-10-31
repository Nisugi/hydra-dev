//! The commands a play window does itself, since what they change is the
//! window's: `.vellum import`, Vellum's whole folder into Hydra; `.keys
//! import`, a Wrayth key set or Vellum's keybinds into this character's
//! keys or every character's, or Vellum's whole folder; and `.doll`, its Injuries widgets turned, or a
//! folder's doll pictures brought into Hydra's `dolls` folder; and
//! `.controller`, the settings menu opened at its page; `.hotbars`, the
//! hotbar editor opened, or the hotbars files read again. Answered in
//! the story, as a command is. And `.hotbar`, a hotbar's button pressed,
//! which the command line claims, typed or put by a script, and the window
//! presses on its character's hotbars.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use hydra_session::{Event, Notice, NoticeKind};

use super::App;
use crate::keys::page::{KeyChange, Place};
use crate::keys::{Imported, Whose, vellum, wrayth, write};
use crate::play::Asked;
use crate::seat::Seat;

use hydra_board::hotbars::{HELP as HOTBAR_HELP, is_macro_run};

/// Whether `rest`, a line's words after its command symbol, is `.hotbar`.
fn is_hotbar_word(rest: &str) -> bool {
    rest.split_whitespace()
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("hotbar"))
}

/// What `.doll` says when it is not given a word it knows.
const DOLL_HELP: &str = "doll face <degrees>: turn this window's Infinite doll (0 faces you, 90 \
                         turns its front to the right, -90 to the left, 180 away); doll import \
                         <folder>: the doll pictures in <folder> into Hydra's dolls folder, the \
                         calibration in a <picture>.toml beside each written into it. A pack's \
                         dolls need no import. Pick a picture on the Injuries widget's page.";

/// What `.vellum` says when it is not given `import`.
const VELLUM_HELP: &str = "vellum import [folder]: Vellum's folder, .vellum-fe in the home folder \
                           unless named, into Hydra: keys and highlights, every character's \
                           and each character's own; terminal layouts; the hotbars and the \
                           controller when Hydra has none; each character's history.";

/// What `.keys` says when it is not given `import` and a file.
const WIZARD_HELP: &str = "wizard import <folder>: a Wizard front end folder into Hydra: its                            scripts (.Cmd, .Wiz) as this character's aliases, its profile's                            macros (.Mac) as this character's keys, and its highlight strings                            and names (.His, .Nam, .Colors) as everyone's highlights. Folders                            one deep are looked in too.";

const USAGE: &str = "keys import <file>: a Wrayth settings file's key sets, or one of \
                     Vellum's keybinds.toml, into this character's keys; keys import global \
                     <file>: into every character's; keys import <Vellum's .vellum-fe \
                     folder>: its global keys into every character's, and each character's \
                     own into theirs. Keys Vellum ships as its defaults are left as Hydra \
                     has them.";

impl App {
    /// `line`, typed on `seat`'s window, done here when it is `.keys` or
    /// `.doll` with the character's own command symbol: whether it was.
    pub(super) fn window_command(&mut self, seat: &Seat, line: &str) -> bool {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(self.symbol_of(seat)) else {
            return false;
        };
        // An alias named like one of these runs in its place.
        if seat.handle().is_some_and(|handle| handle.alias_fits(line)) {
            return false;
        }
        let (word, rest) = rest
            .trim_start()
            .split_once(char::is_whitespace)
            .unwrap_or((rest.trim_start(), ""));
        let rest = rest.trim();
        let said = if word.eq_ignore_ascii_case("vellum") {
            self.vellum_command(seat, rest)
        } else if word.eq_ignore_ascii_case("keys") {
            self.keys_command(seat, rest)
        } else if word.eq_ignore_ascii_case("wizard") {
            self.wizard_command(seat, rest)
        } else if word.eq_ignore_ascii_case("alias")
            && let Some(trigger) = rest.strip_prefix("edit")
            && (trigger.is_empty() || trigger.starts_with(char::is_whitespace))
        {
            // `.alias edit [trigger]`: the Aliases page, for this character,
            // at the trigger. The rest of `.alias` is Hydra's command line's.
            let trigger = trigger.trim();
            if !trigger.is_empty() {
                self.alias_editor.want(trigger);
            }
            self.editors.open_at(
                Some(format!("{}:{}", seat.game, seat.name)),
                crate::editors_menu::Editor::Aliases,
            );
            vec![format!(
                "Aliases: the editor is open{}.",
                if trigger.is_empty() {
                    String::new()
                } else {
                    format!(" at {trigger}")
                }
            )]
        } else if word.eq_ignore_ascii_case("doll") {
            self.doll_command(seat, rest)
        } else if word.eq_ignore_ascii_case("controller") {
            self.controller_command(seat, rest)
        } else if word.eq_ignore_ascii_case("hotbars") {
            self.hotbars_command(seat, rest)
        } else if word.eq_ignore_ascii_case("savelayout") {
            self.layout_command(seat, rest, true)
        } else if word.eq_ignore_ascii_case("loadlayout") {
            self.layout_command(seat, rest, false)
        } else if word.eq_ignore_ascii_case("map") {
            self.map_command(rest)
        } else {
            return false;
        };
        let kind = if said.len() > 1 {
            NoticeKind::Warn
        } else {
            NoticeKind::Info
        };
        let mut story = seat.story();
        story.hear(&Event::Claimed(line.to_owned()));
        story.push(hydra_ui::Shown::Said(Notice::prose(kind, said).answering()));
        true
    }

    /// Each `.hotbar` line the characters' command lines claimed, pressed
    /// on its character's hotbars: what each sends, as a click would; why
    /// not, said in its story.
    pub(super) fn hotbar_pressed(&mut self) -> Vec<(Arc<Seat>, Asked)> {
        let seats: Vec<Arc<Seat>> = self
            .characters
            .values()
            .map(|character| Arc::clone(&character.seat))
            .collect();
        let mut asks = Vec::new();
        for seat in seats {
            let lines = seat.hotbar_presses();
            if lines.is_empty() {
                continue;
            }
            let symbol = self.symbol_of(&seat);
            let Some(character) = self.characters.get_mut(&seat.id) else {
                continue;
            };
            for line in lines {
                let after_symbol = line
                    .trim()
                    .strip_prefix(symbol)
                    .map(str::trim_start)
                    .unwrap_or_default();
                let (first, rest) = after_symbol
                    .split_once(char::is_whitespace)
                    .map_or((after_symbol, ""), |(first, rest)| (first, rest.trim()));
                let is_macro = first.eq_ignore_ascii_case("macro");
                // `.macro` alone, and its help, list, show and alias, are
                // the command line's own answers: not the window's to run.
                if is_macro && !is_macro_run(rest) {
                    continue;
                }
                let pressed = {
                    let story = seat.story();
                    match (is_macro, crate::hotbars::named(rest), story.world()) {
                        (_, _, None) => Err("Not yet: the character is not known yet.".to_owned()),
                        (true, _, Some(world)) => character.play.macro_run(rest, &world),
                        (false, None, _) => Err(HOTBAR_HELP.to_owned()),
                        (false, Some(named), Some(world)) => {
                            character.play.hotbar_press(named, &world)
                        }
                    }
                };
                // A button that presses buttons would press for ever.
                let pressed = pressed.and_then(|command| {
                    let own = command
                        .trim()
                        .strip_prefix(symbol)
                        .is_some_and(is_hotbar_word);
                    if own {
                        Err("Not sent: a hotbar button never presses another.".to_owned())
                    } else {
                        Ok(command)
                    }
                });
                match pressed {
                    Ok(command) => asks.push((Arc::clone(&seat), Asked::Chain(command))),
                    Err(why) => {
                        let said = Notice::line(NoticeKind::Warn, why).answering();
                        seat.story().push(hydra_ui::Shown::Said(said));
                    }
                }
            }
        }
        asks
    }

    /// `.controller`: the settings menu opened at the Controller page, the
    /// character's own, or with `global` every character's; `.controller
    /// reload` reads the controller files again.
    fn controller_command(&mut self, seat: &Seat, rest: &str) -> Vec<String> {
        if rest.eq_ignore_ascii_case("reload") {
            self.pad.read(&self.data);
            let mut said = vec!["The controller files are read again.".to_owned()];
            said.extend(self.pad.said.iter().cloned());
            return said;
        }
        let whose =
            (!rest.eq_ignore_ascii_case("global")).then(|| format!("{}:{}", seat.game, seat.name));
        let said = if whose.is_some() {
            "The Editors window is open at the Controller, on this character's own."
        } else {
            "The Editors window is open at the Controller, on every character's."
        };
        self.editors
            .open_at(whose, crate::editors_menu::Editor::Controller);
        vec![said.to_owned()]
    }

    /// `.keys`, its words after it `rest`: what was done.
    fn keys_command(&mut self, seat: &Seat, rest: &str) -> Vec<String> {
        match rest.strip_prefix("import") {
            Some(file) if !file.trim().is_empty() => {
                let file = file.trim();
                let (every, file) = match file.strip_prefix("global") {
                    Some(after) if after.starts_with(char::is_whitespace) => (true, after.trim()),
                    _ => (false, file),
                };
                self.import(seat, Path::new(file.trim_matches('"')), every)
            }
            _ => vec![USAGE.to_owned()],
        }
    }

    /// `.doll`, its words after it `rest`: what was done.
    fn doll_command(&mut self, seat: &Seat, rest: &str) -> Vec<String> {
        let (verb, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let after = after.trim();
        match verb.to_ascii_lowercase().as_str() {
            "face" => {
                let Some(deg) = after
                    .trim_end_matches('\u{b0}')
                    .parse::<f32>()
                    .ok()
                    .filter(|deg| deg.is_finite())
                else {
                    return vec![format!(
                        "Doll: `{after}` is not a facing in degrees. {DOLL_HELP}"
                    )];
                };
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "wrapped to -180..180 first"
                )]
                let deg = ((deg + 180.0).rem_euclid(360.0) - 180.0).round() as i16;
                let turned = self
                    .characters
                    .get_mut(&seat.id)
                    .map_or(0, |character| character.play.turn_dolls(deg));
                vec![match turned {
                    0 => "Doll: this window has no Injuries widget to turn.".to_owned(),
                    _ => format!("Doll: turned to {deg}\u{b0}."),
                }]
            }
            "import" if !after.is_empty() => {
                let folder = Path::new(after.trim_matches('"'));
                match crate::doll_import::import_dolls(folder, &self.data.join("dolls")) {
                    Ok(brought) => vec![doll_said(&brought)],
                    Err(why) => vec![format!("Doll: {why}")],
                }
            }
            _ => vec![DOLL_HELP.to_owned()],
        }
    }

    /// `.savelayout <name>` (`saving`) and `.loadlayout [<name>]`: this
    /// window's whole layout kept under a name for any character, and one
    /// so kept taken as this window's; `.loadlayout` alone lists them.
    fn layout_command(&mut self, seat: &Seat, name: &str, saving: bool) -> Vec<String> {
        let name = name.trim().trim_matches('"');
        let Some(character) = self.characters.get_mut(&seat.id) else {
            return vec!["This character has no window.".to_owned()];
        };
        let play = &mut character.play;
        if saving {
            if name.is_empty() {
                return vec![
                    "savelayout <name>: save this window's layout, every window \
                             sized and placed as it is, for any character to load."
                        .to_owned(),
                ];
            }
            return vec![play.save_layout_as(name).unwrap_or_else(|why| why)];
        }
        if name.is_empty() {
            let names = play.named_layouts();
            return vec![if names.is_empty() {
                "No layouts are saved by name; savelayout <name> saves this one.".to_owned()
            } else {
                format!(
                    "loadlayout <name> takes one of these as this window's: {}.",
                    names.join(", ")
                )
            }];
        }
        vec![play.load_layout_named(name).unwrap_or_else(|why| why)]
    }

    /// `.map [<room>|<creature>]`: the Map Explorer opened; with a room,
    /// shown there; with a creature, its grounds tinted there.
    fn map_command(&mut self, words: &str) -> Vec<String> {
        self.explorer.open = true;
        self.mapped.wanted(&self.data);
        if words.trim().is_empty() {
            return vec!["The map is open.".to_owned()];
        }
        let Some((map, atlas)) = self.mapped.loaded() else {
            return vec!["The map is still loading: ask again in a moment.".to_owned()];
        };
        vec![
            self.explorer
                .asked(map, atlas, words)
                .unwrap_or_else(|why| why),
        ]
    }

    /// `seat`'s character's Lich symbol: as its session holds it, kept up
    /// to date by the settings menu; else as its settings file says.
    pub(super) fn lich_symbol_of(&self, seat: &Seat) -> char {
        seat.symbols(&self.data).1
    }

    /// `seat`'s character's command symbol: as its session holds it, kept
    /// up to date by the settings menu; else as its settings file says.
    pub(super) fn symbol_of(&self, seat: &Seat) -> char {
        seat.symbols(&self.data).0
    }

    /// `file` imported: a Wrayth settings file's key sets, or a Vellum
    /// keybinds file, into `seat`'s character's keys or every character's
    /// (`every`); or Vellum's folder ([`Self::import_vellum_folder`]). What
    /// was done, a line at a time.
    fn import(&mut self, seat: &Seat, file: &Path, every: bool) -> Vec<String> {
        if file.is_dir() {
            return self.import_vellum_folder(file);
        }
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(why) => return vec![format!("Keys: {} could not be read: {why}", file.display())],
        };
        let whom = if every {
            self.every_characters()
        } else {
            Whom {
                path: self.mine_path(seat),
                whose: Whose::Character,
                named: format!("{}'s keys", seat.name),
            }
        };
        let name = super::keyed::name_of(file);
        // Wrayth's settings are XML; Vellum's keybinds, TOML.
        if text.trim_start().starts_with('<') {
            let (imported, said) = wrayth::read(&text);
            return self.bind_imported(&whom, &imported, said, ("Wrayth", &name));
        }
        self.vellum_into(&text, &whom, &name)
    }

    /// Every character's keys, as an import's place.
    fn every_characters(&self) -> Whom {
        Whom {
            path: self.keys_file.clone(),
            whose: Whose::Every,
            named: "every character's keys".to_owned(),
        }
    }

    /// Vellum's keybinds file `text`, called `name` in what is said, into
    /// `whom`'s keys; what was done.
    fn vellum_into(&mut self, text: &str, whom: &Whom, name: &str) -> Vec<String> {
        let read = match vellum::read(text) {
            Ok(read) => read,
            Err(why) => return vec![format!("Keys: {name} is {why}.")],
        };
        let mut lines = self.bind_imported(whom, &read.keys, read.said, ("Vellum", name));
        if read.defaults > 0 {
            lines.insert(
                1,
                format!(
                    "{} still at Vellum's own defaults, so left as Hydra has them.",
                    read.defaults
                ),
            );
        }
        lines
    }

    /// `.wizard import [global] <folder>`: a Wizard front end folder into
    /// Hydra: its scripts as this character's aliases, or everyone's with
    /// `global`; its profiles' macros as this character's keys, or every
    /// character's; and its highlights, asked of Hydra with `.trigger
    /// import`. What was done, a line at a time.
    fn wizard_command(&mut self, seat: &Seat, rest: &str) -> Vec<String> {
        let (verb, given) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let (every, given) = match given.trim().strip_prefix("global") {
            Some(after) if after.starts_with(char::is_whitespace) => (true, after.trim()),
            _ => (false, given.trim()),
        };
        let given = given.trim_matches('"');
        if !verb.eq_ignore_ascii_case("import") || given.is_empty() {
            return vec![WIZARD_HELP.to_owned()];
        }
        let folder = Path::new(given);
        if !folder.is_dir() {
            return vec![format!("There is no folder at {}.", folder.display())];
        }
        let mut lines = self.wizard_scripts(seat, folder, every);
        let profiles = hydra_board::wizard_import::profiles(folder);
        lines.extend(self.wizard_keys(seat, &profiles, every));
        if profiles
            .values()
            .any(|p| p.strings.is_some() || p.names.is_some())
        {
            lines.push("Highlights: asked of Hydra; its answer follows.".to_owned());
            let symbol = self.symbol_of(seat);
            seat.send(&format!("{symbol}trigger import {}", folder.display()));
        }
        if lines.is_empty() {
            lines.push(format!(
                "Nothing of the Wizard's in {}: no .Cmd or .Wiz scripts, no .Mac, .His or .Nam.",
                folder.display()
            ));
        }
        lines
    }

    /// The Wizard scripts of `folder` as aliases: this character's, or
    /// everyone's when `every`. What was done.
    fn wizard_scripts(&self, seat: &Seat, folder: &Path, every: bool) -> Vec<String> {
        let (scripts, mut said) = hydra_board::wizard_import::scripts(folder);
        if scripts.is_empty() {
            return said;
        }
        let key = seat
            .instance
            .as_deref()
            .map(|instance| hydra_session::alias::character(instance, &seat.name));
        let (whose, named) = match (&key, every) {
            (_, true) => (
                hydra_session::alias::Whose::Everyone,
                "everyone's".to_owned(),
            ),
            (Some(key), false) => (
                hydra_session::alias::Whose::Own(key),
                format!("{}'s", seat.name),
            ),
            (None, false) => {
                return vec![
                    "This character's game is not known yet; try once it is in.".to_owned(),
                ];
            }
        };
        let count = scripts.len();
        let skipped: usize = scripts.iter().map(|s| s.skipped.len()).sum();
        // Each typed with the symbol, as the Wizard ran them: `s` stays south.
        let symbol = self.symbol_of(seat);
        let mut cleared = 0;
        let put = hydra_session::alias::change(&self.data, |file| {
            for script in &scripts {
                let trigger = format!("{symbol}{}", script.trigger);
                file.put(whose, &trigger, &script.target)
                    .map_err(|why| format!("{trigger}: {why}"))?;
                // The same script brought in before without the symbol.
                let before = file
                    .of(whose)
                    .and_then(|aliases| aliases.get(&script.trigger))
                    .is_some_and(|target| *target == script.target);
                if before {
                    file.remove(whose, &script.trigger);
                    cleared += 1;
                }
            }
            Ok(())
        });
        let mut lines = vec![match put {
            Ok(()) => format!(
                "Aliases: {count} script(s) brought in as {named}{}.",
                if skipped > 0 {
                    format!(", {skipped} line(s) skipped")
                } else {
                    String::new()
                }
            ),
            Err(why) => format!("Aliases: {why}. None was brought in."),
        }];
        if cleared > 0 {
            lines.push(format!(
                "{cleared} of them brought in before without the {symbol}: those taken away."
            ));
        }
        // A script named like one of Hydra's commands: the alias runs in its
        // place.
        let commands = seat
            .handle()
            .map(hydra_session::SessionHandle::command_words)
            .unwrap_or_default();
        for script in &scripts {
            if commands
                .iter()
                .any(|word| word.eq_ignore_ascii_case(&script.trigger))
            {
                lines.push(format!(
                    "{symbol}{} is also one of Hydra's commands: your alias wins, so \
                     {symbol}{} runs the script.",
                    script.trigger, script.trigger
                ));
            }
            if let Some(seconds) = script.every {
                lines.push(format!(
                    "{symbol}{} looped every {seconds} seconds: run it as \
                     `{symbol}every {seconds} {symbol}{}`.",
                    script.trigger, script.trigger
                ));
            }
        }
        lines.append(&mut said);
        lines
    }

    /// Each profile's `.Mac` as keys: this character's, or every
    /// character's when `every`. What was done.
    fn wizard_keys(
        &mut self,
        seat: &Seat,
        profiles: &std::collections::BTreeMap<String, hydra_board::wizard_import::Profile>,
        every: bool,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        for (name, profile) in profiles {
            let Some(path) = &profile.macros else {
                continue;
            };
            let text = match std::fs::read_to_string(path) {
                Ok(text) => text,
                Err(why) => {
                    lines.push(format!("Keys: {} could not be read: {why}", path.display()));
                    continue;
                }
            };
            let (imported, said) = hydra_board::keys::wizard::read(&text);
            let whom = if every {
                self.every_characters()
            } else {
                Whom {
                    path: self.mine_path(seat),
                    whose: Whose::Character,
                    named: format!("{}'s keys", seat.name),
                }
            };
            lines.extend(self.bind_imported(&whom, &imported, said, ("Wizard", name)));
        }
        lines
    }

    /// `.vellum import [folder]`: Vellum's folder, the home folder's unless
    /// named, into Hydra: the keys ([`Self::import_vellum_folder`]), the
    /// files (`hydra_board::vellum_import`), and the highlights, asked of
    /// Hydra with `.trigger import`. What was done, a line at a time.
    fn vellum_command(&mut self, seat: &Seat, rest: &str) -> Vec<String> {
        let (verb, given) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        if !verb.eq_ignore_ascii_case("import") {
            return vec![VELLUM_HELP.to_owned()];
        }
        let given = Some(given.trim()).filter(|given| !given.is_empty());
        let Some(folder) = hydra_board::vellum_import::folder(given) else {
            return vec!["There is no home folder to find Vellum's in.".to_owned()];
        };
        if !folder.is_dir() {
            return vec![format!(
                "There is no Vellum folder at {}.",
                folder.display()
            )];
        }
        let mut known: Vec<hydra_board::vellum_import::Known> = self
            .characters
            .values()
            .map(|character| (character.seat.game.clone(), character.seat.name.clone()))
            .collect();
        for card in self.sessions.glance(std::time::Instant::now()).roster {
            let card = (card.game, card.character);
            if !known.contains(&card) {
                known.push(card);
            }
        }
        let playing: Vec<hydra_board::vellum_import::Known> = self
            .sessions
            .seats()
            .iter()
            .filter(|seated| seated.lifecycle() != hydra_session::State::Closed)
            .map(|seated| (seated.game.clone(), seated.name.clone()))
            .collect();
        let mut lines = vec![format!("Importing Vellum's folder, {}:", folder.display())];
        lines.extend(self.import_vellum_folder(&folder));
        lines.extend(hydra_board::vellum_import::import(
            &folder, &self.data, &known, &playing,
        ));
        lines.push("Highlights: asked of Hydra; its answer follows.".to_owned());
        let symbol = self.symbol_of(seat);
        seat.send(&format!("{symbol}trigger import {}", folder.display()));
        lines
    }

    /// Vellum's folder, `.vellum-fe`: its `global/keybinds.toml` into every
    /// character's keys, then each character's own,
    /// `profiles/<name>/keybinds.toml`, into theirs -- a character seated or
    /// on the roster, by name, on whichever game it plays. A profile of a
    /// character Hydra does not know is named, not imported.
    fn import_vellum_folder(&mut self, folder: &Path) -> Vec<String> {
        let global = folder.join("global").join("keybinds.toml");
        let profiles = folder.join("profiles");
        if !global.is_file() && !profiles.is_dir() {
            return vec![format!(
                "Keys: {} holds no Vellum keybinds: Vellum keeps them in global/keybinds.toml \
                 and profiles/<character>/keybinds.toml.",
                folder.display()
            )];
        }
        let mut lines = Vec::new();
        if let Ok(text) = std::fs::read_to_string(&global) {
            let whom = self.every_characters();
            lines.extend(self.vellum_into(&text, &whom, "global/keybinds.toml"));
        }
        // Every character Hydra knows, by name, and its keys file.
        let mut known: Vec<(String, std::path::PathBuf)> = self
            .characters
            .values()
            .map(|character| (character.seat.name.clone(), self.mine_path(&character.seat)))
            .collect();
        for card in self.sessions.glance(std::time::Instant::now()).roster {
            let path = self.mine_path_of(&card.game, &card.character);
            if !known.iter().any(|(_, kept)| *kept == path) {
                known.push((card.character, path));
            }
        }
        let mut folders: Vec<std::path::PathBuf> = std::fs::read_dir(&profiles)
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|profile| profile.join("keybinds.toml").is_file())
            .collect();
        folders.sort();
        let mut strangers = Vec::new();
        for profile in folders {
            let name = super::keyed::name_of(&profile);
            let Ok(text) = std::fs::read_to_string(profile.join("keybinds.toml")) else {
                continue;
            };
            let theirs: Vec<(String, std::path::PathBuf)> = known
                .iter()
                .filter(|(character, _)| character.eq_ignore_ascii_case(&name))
                .cloned()
                .collect();
            if theirs.is_empty() {
                strangers.push(name);
                continue;
            }
            for (character, path) in theirs {
                self.mine_now(&path);
                let whom = Whom {
                    path,
                    whose: Whose::Character,
                    named: format!("{character}'s keys"),
                };
                let shown = format!("profiles/{name}/keybinds.toml");
                lines.extend(self.vellum_into(&text, &whom, &shown));
            }
        }
        if !strangers.is_empty() {
            lines.push(format!(
                "Not characters Hydra knows, so not imported: {}.",
                strangers.join(", ")
            ));
        }
        lines
    }

    /// `imported`, another front end's keys, bound in `whom`'s keys file,
    /// with `said`, what could not be, after; `from` the front end and the
    /// file's name, for what is said. What was done, a line at a time.
    fn bind_imported(
        &mut self,
        whom: &Whom,
        imported: &[Imported],
        mut said: Vec<String>,
        (from, file): (&str, &str),
    ) -> Vec<String> {
        let (path, whose) = (whom.path.clone(), whom.whose);
        let every = whose == Whose::Every;
        // A key already doing what it would -- in that file as it is now,
        // its own line counted -- is left as it is.
        let mine = (!every)
            .then(|| self.mine.get(&path).map(|(mine, _)| mine))
            .flatten();
        let (mut changes, mut already, mut moved) = (Vec::new(), 0, Vec::new());
        for key in imported {
            let beneath = self.keys.beneath(whose, &key.chord);
            if key.set == 0 && self.keys.in_file(whose, mine, &key.chord) == Some(&key.does) {
                already += 1;
                continue;
            }
            if key.set == 0 && beneath.is_some_and(|beneath| *beneath != key.does) {
                moved.push(key.chord.written());
            }
            changes.push(KeyChange::Bind {
                key: key.chord.written(),
                does: key.does.clone(),
                was: None,
                place: Place {
                    set: key.set,
                    every,
                },
            });
        }
        let name = super::keyed::name_of(&path);
        let old = match self.keys_text(&path) {
            Ok(old) => old,
            Err(why) => return vec![why],
        };
        let (text, made, mut refused) =
            match write::made_all(&old, (&name, whose), &changes, (&self.keys, "Keys")) {
                Ok(done) => done,
                Err(why) => return vec![why],
            };
        // The same keys made to the file with the next batch of saves.
        let keys = self.keys.clone();
        self.keys_written(
            &path,
            text,
            Box::new(move |now: &str| {
                write::made_all(now, (&name, whose), &changes, (&keys, "Keys"))
                    .map(|(text, _, _)| text)
            }),
        );
        let mut lines = vec![format!(
            "Keys: {made} imported from {file} into {}; {already} already so.",
            whom.named
        )];
        if !moved.is_empty() {
            lines.push(format!(
                "These now do what {from} had them do, not Hydra's: {}. Restore one on the Keybinds page for Hydra's.",
                moved.join(", ")
            ));
        }
        said.append(&mut refused);
        if !said.is_empty() {
            lines.push("Not imported:".to_owned());
            lines.append(&mut said);
        }
        lines
    }
}

/// Where an import's keys go: the keys file, whose it is, and how it is
/// named in what is said.
struct Whom {
    /// The keys file.
    path: std::path::PathBuf,
    /// Every character's, or one character's own.
    whose: Whose,
    /// `every character's keys`, `Ashryn's keys`.
    named: String,
}

/// What a doll import says it brought.
fn doll_said(brought: &crate::doll_import::DollsImported) -> String {
    let mut said = format!(
        "Doll: from {}, {} picture(s) and {} overlay(s) into Hydra's dolls folder; {} \
         calibrated from the file beside it. Pick one on the Injuries widget's page.",
        brought.from.display(),
        brought.pictures,
        brought.overlays,
        brought.calibrated
    );
    if !brought.kept.is_empty() {
        let _ = write!(
            said,
            " Already there, so left as they are: {}.",
            brought.kept.join(", ")
        );
    }
    said
}
