//! What Hydra keeps up for every character whether a window is open or not,
//! a few times a second on the binary's runtime: the highlights and stream
//! rules files read again when they change, the highlights' redirects made
//! stream rules, Hydra's volume and merchant switches, each character's
//! container looks sorted, its story kept as long as its file says and its
//! fights shown as it and every character chose, the performance log while
//! *Performance* is on, and what a write that failed has to tell.
//!
//! While no window is open -- Hydra at rest, a character headless or played
//! from the web page or a terminal -- it also wears Hydra's theme for the
//! page and the terminals, and presses the `.hotbar` buttons the command
//! lines claimed: the windows do both themselves while they are open, the
//! theme as the computer's light or dark mode has it and a button's command
//! through the window's own commands.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use hydra_session::{Notice, NoticeKind};
use hydra_ui::theme::{Theme, Themes};

use crate::highlights::Watched;
use crate::looks::Looks;
use crate::seat::Seat;
use crate::sessions::Sessions;

/// How often the upkeep runs.
pub const EVERY: Duration = Duration::from_millis(250);

/// How many runs pass between looks at the themes folder.
const THEMES_EVERY: u32 = 8;

/// The themes folder's files as last listed, and the themes read from them.
type ThemesRead = (Vec<(PathBuf, Option<SystemTime>)>, Themes);

/// The upkeep of the data folder `data`.
#[derive(Debug)]
pub struct Upkeep {
    data: PathBuf,
    highlights: Watched,
    stream_rules: crate::stream_rules::Watched,
    folding: crate::stream_rules::Folding,
    looks: Looks,
    /// How every character's story shows fights, as `fights.toml` last
    /// said, by the read's generation.
    fights: Option<(u64, hydra_ui::story::fights::Fights)>,
    /// The themes, once read for the page.
    themes: Option<ThemesRead>,
    /// How many runs since the themes folder was last looked at.
    since_themes: u32,
    /// Each character's macros' runs, by seat: their states and when each
    /// last ran.
    runs: std::collections::HashMap<u32, hydra_ui::macros::Runs>,
    /// The performance log.
    perf: crate::perf_log::PerfLog,
}

impl Upkeep {
    /// The upkeep of the data folder `data`.
    #[must_use]
    pub fn new(data: &Path) -> Self {
        Self {
            data: data.to_path_buf(),
            highlights: Watched::default(),
            stream_rules: crate::stream_rules::Watched::default(),
            folding: crate::stream_rules::Folding::default(),
            looks: Looks::default(),
            fights: None,
            themes: None,
            since_themes: THEMES_EVERY,
            runs: std::collections::HashMap::new(),
            perf: crate::perf_log::PerfLog::default(),
        }
    }

    /// One run over `sessions`.
    pub fn tick(&mut self, sessions: &Sessions) {
        let highlights = sessions.highlights();
        if let Some(said) = self.highlights.read_again(&self.data, &highlights, None) {
            sessions.tell(said);
        }
        let rules = sessions.stream_rules();
        if let Some(said) = self.stream_rules.read_again(&self.data, &rules, None) {
            sessions.tell(said);
        }
        // A trigger that moves its line, from an older file or an import,
        // is made a stream rule.
        if let Some(said) = self.folding.fold(&self.data, &highlights, &rules) {
            sessions.tell(said);
        }
        for why in crate::store::untold() {
            sessions.tell(why);
        }
        let (volume, merchants, theme) = {
            let own = sessions.own();
            (
                own.volume(),
                (own.merchant_banners(), own.merchant_notices()),
                own.theme().to_owned(),
            )
        };
        highlights.set_volume(volume);
        highlights.set_merchants(merchants.0, merchants.1);
        let seats = sessions.seats();
        self.perf.tick(
            sessions.perf(),
            &self.data,
            &seats,
            std::time::Instant::now(),
        );
        let every = self.every_fights();
        let companions: Vec<String> = seats.iter().map(|seat| seat.name.clone()).collect();
        for seat in &seats {
            let Some(instance) = seat.instance.as_deref() else {
                continue;
            };
            let sorting = self.looks.sorting_now(&self.data, (instance, &seat.name));
            let scrollback = self.looks.scrollback(&self.data, (instance, &seat.name));
            let fights = self
                .looks
                .fights(&self.data, (instance, &seat.name))
                .over(&every);
            let mut story = seat.story();
            story.sort_looks(sorting);
            story.scrollback(scrollback);
            story.fights(fights, companions.clone());
            story.creature_tags(self.looks.tags(&self.data, (instance, &seat.name)));
        }
        if sessions.wake().is_open() {
            // The windows wear their own, and press their own buttons.
            self.since_themes = THEMES_EVERY;
            return;
        }
        self.wear(sessions, &theme);
        for seat in &seats {
            self.press_hotbars(sessions, seat);
        }
    }

    /// How every character's story shows fights, `fights.toml` in the data
    /// folder read again off this thread when it changes; nothing chosen
    /// while it is not there or does not read.
    fn every_fights(&mut self) -> hydra_ui::story::fights::Fights {
        use hydra_ui::story::fights::{FILE, Fights};
        let path = self.data.join(FILE);
        let key = format!("fights:{}", path.display());
        let owned = self.data.clone();
        let kept = crate::disk::Disk::hydras().kept(&key, &path, None, move |_| {
            Some(Fights::read(&owned).unwrap_or_default())
        });
        if let Some((generation, read)) = kept
            && self
                .fights
                .as_ref()
                .is_none_or(|(seen, _)| *seen != generation)
        {
            self.fights = Some((generation, read));
        }
        self.fights
            .as_ref()
            .map(|(_, fights)| fights.clone())
            .unwrap_or_default()
    }

    /// Hydra's theme `name` worn for the page and the terminals, the themes
    /// folder looked at again now and then.
    fn wear(&mut self, sessions: &Sessions, name: &str) {
        self.since_themes += 1;
        if self.since_themes >= THEMES_EVERY {
            self.since_themes = 0;
            let folder = self.data.join("themes");
            let files = Themes::files(&folder);
            if self.themes.as_ref().is_none_or(|(had, _)| *had != files) {
                self.themes = Some((files, Themes::load(&folder)));
            }
        }
        let Some((_, themes)) = &self.themes else {
            return;
        };
        let outfit = themes
            .outfit(name)
            .or_else(|_| themes.outfit(Theme::DEFAULT))
            .unwrap_or_default();
        if sessions.palette().as_ref() != Some(&outfit.palette) {
            sessions.wore(outfit.palette);
            sessions.wake().hub();
        }
    }

    /// Each `.hotbar` or `.macro` line `seat`'s command line claimed: the
    /// chain the button or macro runs, run; why not, said in its story.
    fn press_hotbars(&mut self, sessions: &Sessions, seat: &Arc<Seat>) {
        use crate::hotbars::{HELP, hotbar_command, is_macro_run, named, presses_another};
        let lines = seat.hotbar_presses();
        if lines.is_empty() {
            return;
        }
        let symbol = seat.symbols(&self.data).0;
        let instance = seat.instance.as_deref();
        let (file, mut problems) = crate::hotbars::hotbars_for(&self.data, instance, &seat.name);
        let (macros, more) = crate::macros::macros_for(&self.data, instance, &seat.name);
        problems.extend(more);
        let runs = self.runs.entry(seat.id).or_default();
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
            // `.macro` alone, and its help, list, show and alias, are the
            // command line's own answers: nothing to run.
            if is_macro && !is_macro_run(rest) {
                continue;
            }
            let pressed = {
                let story = seat.story();
                match (is_macro, named(rest), story.world()) {
                    (false, None, _) => Err(HELP.to_owned()),
                    (_, _, None) => Err("Not yet: the character is not known yet.".to_owned()),
                    (true, _, Some(world)) => crate::macros::macro_chain(
                        &macros,
                        rest,
                        &world,
                        (&mut *runs, std::time::Instant::now()),
                    )
                    .and_then(|chain| {
                        if presses_another(&chain, symbol) {
                            Err("Not sent: a hotbar button never presses another.".to_owned())
                        } else {
                            Ok(chain)
                        }
                    }),
                    (false, Some(named), Some(world)) => {
                        hotbar_command(&file, (&macros, &mut *runs), named, &world, symbol)
                    }
                }
            }
            .map_err(|why| match problems.first() {
                Some(problem) => format!("{why} ({problem})"),
                None => why,
            });
            let said = match pressed.and_then(|chain| {
                hydra_session::steps::steps(&chain).map_err(|why| format!("Not run: {why}."))
            }) {
                Ok(steps) => {
                    seat.run_steps(steps);
                    continue;
                }
                Err(why) => Notice::line(NoticeKind::Warn, why).answering(),
            };
            seat.story().push(hydra_ui::Shown::Said(said));
            sessions.wake().wake(seat.id);
        }
    }
}

/// Keep `sessions` up for the data folder `data` until the run is over.
pub async fn run(sessions: Sessions, data: PathBuf) {
    let mut upkeep = Upkeep::new(&data);
    let mut tick = tokio::time::interval(EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut closes = sessions.closes();
    loop {
        tokio::select! {
            _ = tick.tick() => upkeep.tick(&sessions),
            changed = closes.changed() => {
                if changed.is_err() || *closes.borrow() {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data folder of its own for one test.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-upkeep-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("made");
        dir
    }

    /// With no window open, the highlights file is read and Hydra's theme
    /// is worn, for the page.
    #[test]
    fn with_no_window_the_highlights_are_read_and_the_theme_worn() {
        let dir = folder("rest");
        std::fs::write(
            dir.join(hydra_ui::highlight::FILE),
            "[highlight.kobold]\ntext = \"growls\"\nsound = \"ding\"\n",
        )
        .expect("written");
        let sessions = Sessions::default();
        let mut upkeep = Upkeep::new(&dir);
        assert_eq!(sessions.highlights().generation(), 0);
        upkeep.tick(&sessions);
        assert_eq!(sessions.highlights().generation(), 1, "read");
        assert!(sessions.highlights().file().rules.contains_key("kobold"));
        assert!(sessions.told_since(0).1.is_empty(), "nothing wrong to tell");
        let worn = Themes::built_in()
            .outfit(Theme::DEFAULT)
            .expect("Despana")
            .palette;
        assert_eq!(sessions.palette(), Some(worn), "worn for the page");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A `.hotbar` line names a bar and a button; one that does not is told
    /// why, in the character's story.
    #[test]
    fn a_hotbar_line_without_a_button_is_told_why() {
        let dir = folder("hotbar");
        let sessions = Sessions::default();
        let (seat, mut typed) = Seat::idle(1, "Ashryn");
        sessions.attach(Arc::clone(&seat));
        seat.claim_hotbar(".hotbar".to_owned());
        let mut upkeep = Upkeep::new(&dir);
        upkeep.tick(&sessions);
        assert!(typed.try_recv().is_err(), "nothing sent");
        let told = seat.story().lines.back().map(|(_, shown)| shown.clone());
        assert!(
            matches!(told, Some(hydra_ui::Shown::Said(notice)) if notice.lines().join(" ").starts_with("hotbar <bar>")),
            "told how"
        );
        assert!(seat.hotbar_presses().is_empty(), "taken");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
