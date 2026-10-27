//! One character's skill trainer: what `GOALS` was asked for, and the
//! skill manager it opened.
//!
//! `goals` typed asks the game for the skill manager's one-time link, and
//! the link it answers with (`<LaunchURL>`) is the trainer's: Hydra reads
//! the page itself and the Skill trainer widget shows it. `goals web` asks
//! the same and opens the link in the browser, the website's own trainer:
//! typed on the web page, the page's browser, where the page offers it for
//! a tap. A link nothing asked for opens in the browser too, as the game
//! means, and only when it is play.net's.
//!
//! **Profiles.** A set of goals saved under a name (`normal`, `ensorcell`)
//! and loaded again later, each goal stepped to its ranks as the website
//! would. Kept per character beside its layout, in
//! `<game>_<name>.goals.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hydra_net::trainer::SkillGoals;
use serde::{Deserialize, Serialize};

/// What the next link is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The trainer.
    Trainer,
    /// The browser.
    Web,
    /// The browser of the web page it was typed on: the page offers it.
    Page,
}

/// Where the trainer is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Nothing asked yet.
    #[default]
    Idle,
    /// `goals` sent; the link, then the page, to come.
    Loading,
    /// The goals being applied.
    Applying,
    /// Something to say: the goals were saved, or why not.
    Said(String),
}

/// What the trainer shows: where it is, and the skill manager read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrainerView {
    /// Where the trainer is.
    pub status: Status,
    /// The skill manager as it was read; none until it is.
    pub goals: Option<SkillGoals>,
    /// The last apply saved the goals: what a window opened for them
    /// closes on.
    pub saved: bool,
}

impl TrainerView {
    /// What the trainer says of where it is, under its buttons: a hint of
    /// Hydra's own (`false`), or what was said of the goals saved (`true`);
    /// nothing once read and at rest.
    #[must_use]
    pub fn said(&self) -> Option<(&str, bool)> {
        match &self.status {
            Status::Idle if self.goals.is_none() => {
                Some(("Load reads your skills from play.net.", false))
            }
            Status::Idle => None,
            Status::Loading => Some(("Reading the skill manager…", false)),
            Status::Applying => Some(("Applying…", false)),
            Status::Said(said) => Some((said.as_str(), true)),
        }
    }
}

/// How many ranks a press of − or + may move, chosen above the skills.
pub const STEPS: [u32; 3] = [1, 10, 100];

/// The character the skill manager is for: `Nisugi, level 100 Half-Elf
/// Ranger`.
#[must_use]
pub fn heading(goals: &SkillGoals) -> String {
    format!(
        "{}, level {} {} {}",
        goals.name, goals.level, goals.race, goals.profession
    )
}

/// The training points left and converted, physical then mental, as the
/// website's arithmetic leaves them.
#[must_use]
pub fn points(goals: &SkillGoals) -> [String; 2] {
    [
        format!(
            "Physical points: {} left, {} converted to mental",
            goals.physical_left, goals.physical_converted
        ),
        format!(
            "Mental points: {} left, {} converted to physical",
            goals.mental_left, goals.mental_converted
        ),
    ]
}

/// One character's trainer.
#[derive(Debug, Default)]
pub struct Trainer {
    /// What the next link is for, when `goals` was typed.
    asked: Option<Asked>,
    /// The link for a page that typed `goals web`, until a page takes it.
    for_page: Option<String>,
    /// What the trainer shows.
    pub view: TrainerView,
    /// The website's session the page was read in, which applying needs.
    pub session: Option<hydra_net::trainer::Trainer>,
}

/// What a line typed for the game becomes: the line to send, and what the
/// link it brings is for, when it is `goals` or `goals web`.
#[must_use]
pub fn typed(line: &str) -> (String, Option<Asked>) {
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        [goals] if goals.eq_ignore_ascii_case("goals") => (line.to_owned(), Some(Asked::Trainer)),
        [goals, web] if goals.eq_ignore_ascii_case("goals") && web.eq_ignore_ascii_case("web") => {
            ("goals".to_owned(), Some(Asked::Web))
        }
        _ => (line.to_owned(), None),
    }
}

/// What to do with a link the game sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// Read it as the skill manager.
    Read(String),
    /// Open it in the browser.
    Open(String),
    /// Offer it on the web page that asked.
    Page(String),
    /// Nothing: not play.net's.
    Refused,
}

/// `url` made whole, when it is play.net's: a path on it, or a link to it.
fn play_net(url: &str) -> Option<String> {
    let url = url.trim();
    if url.starts_with('/') && !url.starts_with("//") {
        return Some(format!("https://www.play.net{url}"));
    }
    url.strip_prefix("https://www.play.net/")
        .map(|_| url.to_owned())
}

/// What the trainer's widget asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Send `goals`, for the trainer.
    Load,
    /// Send `goals`, for the browser.
    Web,
    /// Change the goals.
    Change(Change),
    /// Apply them on the website.
    Apply,
    /// Save, load or delete a profile.
    Profile(Profiled),
}

/// What is done with a profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Profiled {
    /// The goals now, saved as `name`.
    Save {
        /// The profile's name.
        name: String,
        /// Each goal, by the skill's id.
        goals: BTreeMap<u32, i64>,
    },
    /// The profile `name` loaded into the trainer.
    Load(String),
    /// The profile `name` deleted.
    Delete(String),
}

/// A change to the goals asked from the trainer's widget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// `id` up or down `times` ranks.
    Step {
        /// The skill's id.
        id: u32,
        /// Up rather than down.
        up: bool,
        /// How many ranks.
        times: u32,
    },
    /// Every goal back to the ranks it has.
    Reset,
    /// Every goal stepped to the profile `name`'s.
    Aim {
        /// The profile's name.
        name: String,
        /// The profile's goals, by the skill's id.
        goals: BTreeMap<u32, i64>,
    },
}

/// The file's version: one that reads another is not this one's.
const VERSION: u32 = 1;

/// A character's profiles: each a goal by the id it is set on, by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalProfiles {
    version: u32,
    /// Each profile's goals, by the skill's id, by the profile's name.
    #[serde(default)]
    pub profiles: BTreeMap<String, BTreeMap<u32, i64>>,
}

impl Default for GoalProfiles {
    fn default() -> Self {
        Self {
            version: VERSION,
            profiles: BTreeMap::new(),
        }
    }
}

impl GoalProfiles {
    /// The profiles' names, in order.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.profiles.keys().cloned().collect()
    }

    /// Read from `dir`, as `character` on `instance` keeps them; none when
    /// there is no file, or one of another version.
    #[must_use]
    pub fn load(dir: &Path, instance: Option<&str>, character: &str) -> Self {
        std::fs::read_to_string(file(dir, instance, character))
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|kept| kept.version == VERSION)
            .unwrap_or_default()
    }

    /// Write to `dir`. A file already there that [`Self::load`] could not
    /// read is kept beside it as `.unread`.
    ///
    /// # Errors
    ///
    /// The file could not be written, or an unread file could not be kept.
    pub fn save(&self, dir: &Path, instance: Option<&str>, character: &str) -> std::io::Result<()> {
        let path = file(dir, instance, character);
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        // With the next batch of saves, an unreadable file kept aside first.
        crate::store::whole_keeping_unread(dir, &path, text.into_bytes(), |text| {
            serde_json::from_str::<Self>(text).is_ok_and(|kept| kept.version == VERSION)
        });
        Ok(())
    }
}

impl GoalProfiles {
    /// The profile `name` kept as `goals`, or deleted for none, in the file
    /// `character` on `instance` keeps in `dir`: made to the file as it
    /// stands when it is written, so what the window and a web page each
    /// change of it is kept, neither writing over the other. A file that
    /// does not read is left as it is, and the change not made.
    pub fn change(
        dir: &Path,
        instance: Option<&str>,
        character: &str,
        (name, goals): (&str, Option<BTreeMap<u32, i64>>),
    ) {
        let name = name.to_owned();
        crate::store::edit(
            dir,
            &file(dir, instance, character),
            Box::new(move |text: &str| {
                let mut kept = if text.trim().is_empty() {
                    Self::default()
                } else {
                    serde_json::from_str::<Self>(text)
                        .ok()
                        .filter(|kept| kept.version == VERSION)
                        .ok_or_else(|| "the goal profiles do not read".to_owned())?
                };
                match goals {
                    Some(goals) => {
                        kept.profiles.insert(name, goals);
                    }
                    None => {
                        kept.profiles.remove(&name);
                    }
                }
                serde_json::to_string_pretty(&kept).map_err(|why| why.to_string())
            }),
        );
    }
}

/// The file `character` on `instance` keeps its profiles in.
fn file(dir: &Path, instance: Option<&str>, character: &str) -> PathBuf {
    let layout = crate::kept::file(dir, instance, character);
    layout.with_extension("goals.json")
}

impl Trainer {
    /// The page was read, in `session`, or why not.
    pub fn read(&mut self, read: Result<(hydra_net::trainer::Trainer, SkillGoals), String>) {
        match read {
            Ok((session, goals)) => {
                self.session = Some(session);
                self.view.goals = Some(goals);
                self.view.status = Status::Idle;
            }
            Err(why) => self.view.status = Status::Said(format!("Not read: {why}.")),
        }
    }

    /// The goals were applied, or why not. Saved, they are the ranks the
    /// character is to have: the trainer starts from them.
    pub fn applied(&mut self, applied: Result<hydra_net::trainer::Applied, String>) {
        self.view.saved = applied.is_ok();
        let said = match applied {
            Ok(applied) => {
                if let Some(goals) = &mut self.view.goals {
                    goals.ranks.clone_from(&goals.goals);
                    goals.circle_ranks.clone_from(&goals.circle_goals);
                    goals.lore_ranks.clone_from(&goals.lore_goals);
                    goals.physical_spent = 0;
                    goals.mental_spent = 0;
                }
                match applied {
                    hydra_net::trainer::Applied::Saved => "Goals saved, and the game told.",
                    hydra_net::trainer::Applied::NotTold => {
                        "Goals saved on play.net, but the game could not be told: be logged in, \
                         and apply again."
                    }
                }
                .to_owned()
            }
            Err(why) => format!("Not applied: {why}."),
        };
        self.view.status = Status::Said(said);
    }

    /// A change to the goals: `id` stepped up or down `times` ranks, every
    /// goal put back, or a profile's aimed at.
    pub fn change(&mut self, change: Change) {
        let Some(goals) = self.view.goals.as_mut() else {
            return;
        };
        match change {
            Change::Step { id, up, times } => {
                let _ = goals.step(id, times, up);
            }
            Change::Reset => goals.reset(),
            Change::Aim { name, goals: aimed } => {
                let said = if goals.aim(&aimed) {
                    format!("Profile {name} loaded: Apply saves it.")
                } else {
                    format!(
                        "Profile {name} loaded, but not every goal: not points enough, or past \
                         the most ranks."
                    )
                };
                self.view.status = Status::Said(said);
            }
        }
    }

    /// A link for the page that typed `goals web`, kept until a page takes
    /// it ([`Trainer::page_link`]).
    pub fn offer(&mut self, url: String) {
        self.for_page = Some(url);
    }

    /// The link a page's `goals web` brought, taken: none once taken.
    pub fn page_link(&mut self) -> Option<String> {
        self.for_page.take()
    }

    /// `goals` was typed, for `asked`.
    pub fn ask(&mut self, asked: Asked) {
        self.asked = Some(asked);
        if asked == Asked::Trainer {
            self.view.status = Status::Loading;
        }
    }

    /// The game sent the link `url`: what to do with it.
    pub fn launched(&mut self, url: &str) -> Link {
        let asked = self.asked.take();
        let Some(url) = play_net(url) else {
            if asked == Some(Asked::Trainer) {
                self.view.status = Status::Said("the game's link was not play.net's".to_owned());
            }
            return Link::Refused;
        };
        match asked {
            Some(Asked::Trainer) => Link::Read(url),
            Some(Asked::Page) => Link::Page(url),
            Some(Asked::Web) | None => Link::Open(url),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trainer says where it is, and once read, the character and its
    /// points as the page leaves them.
    #[test]
    fn the_sheet_says_the_character_and_its_points() {
        let mut view = TrainerView::default();
        assert_eq!(
            view.said(),
            Some(("Load reads your skills from play.net.", false))
        );
        view.status = Status::Said("Saved.".to_owned());
        assert_eq!(view.said(), Some(("Saved.", true)));
        let goals = hydra_net::trainer::read_page(
            include_str!("../../hydra-net/tests/fixtures/skill_manager.html"),
            "https://www.play.net/gs4/play/cm/skills.asp",
        )
        .expect("the page");
        assert_eq!(heading(&goals), "Nisugi, level 100 Half-Elf Ranger");
        assert_eq!(
            points(&goals)[0],
            "Physical points: 2817 left, 888 converted to mental"
        );
        view.status = Status::Idle;
        view.goals = Some(goals);
        assert_eq!(view.said(), None, "read and at rest");
    }

    #[test]
    fn goals_is_the_trainers_and_goals_web_the_browsers() {
        assert_eq!(typed("goals"), ("goals".to_owned(), Some(Asked::Trainer)));
        assert_eq!(typed("GOALS"), ("GOALS".to_owned(), Some(Asked::Trainer)));
        assert_eq!(typed("goals web"), ("goals".to_owned(), Some(Asked::Web)));
        assert_eq!(typed("look"), ("look".to_owned(), None));
        assert_eq!(typed("goals for me"), ("goals for me".to_owned(), None));
    }

    /// The link after `goals` is read; after `goals web`, or asked by none,
    /// it is opened, or offered on the page that asked; one not play.net's
    /// is neither.
    #[test]
    fn a_link_goes_where_it_was_asked_for() {
        let link = "/gs4/play/cm/loader.asp?hmac=x";
        let whole = "https://www.play.net/gs4/play/cm/loader.asp?hmac=x".to_owned();
        let mut trainer = Trainer::default();
        trainer.ask(Asked::Page);
        assert_eq!(trainer.launched(link), Link::Page(whole.clone()));
        trainer.offer(whole.clone());
        assert_eq!(trainer.page_link(), Some(whole.clone()));
        assert_eq!(trainer.page_link(), None, "taken once");
        trainer.ask(Asked::Trainer);
        assert_eq!(trainer.view.status, Status::Loading);
        assert_eq!(trainer.launched(link), Link::Read(whole.clone()));
        assert_eq!(
            trainer.launched(link),
            Link::Open(whole.clone()),
            "asked once"
        );
        trainer.ask(Asked::Web);
        assert_eq!(trainer.launched(link), Link::Open(whole));
        assert_eq!(
            trainer.launched("https://elsewhere.example/x"),
            Link::Refused
        );
        assert_eq!(trainer.launched("//elsewhere.example/x"), Link::Refused);
        trainer.ask(Asked::Trainer);
        assert_eq!(trainer.launched("javascript:alert(1)"), Link::Refused);
        assert!(matches!(trainer.view.status, Status::Said(_)));
    }

    /// A profile saved or deleted is made to the file as it stands: two
    /// changed one after another, as a window and a page may, are both
    /// kept, and a delete takes only its own.
    #[test]
    fn a_profile_change_keeps_the_others() {
        let dir = std::env::temp_dir().join(format!("hydra-goals-change-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let who = (dir.as_path(), Some("GS3"), "Ashryn");
        let change = |name: &str, goals: Option<BTreeMap<u32, i64>>| {
            GoalProfiles::change(who.0, who.1, who.2, (name, goals));
        };
        change("normal", Some(BTreeMap::from([(0, 3)])));
        change("ensorcell", Some(BTreeMap::from([(1, 5)])));
        crate::store::flush();
        let read = GoalProfiles::load(who.0, who.1, who.2);
        assert_eq!(read.names(), ["ensorcell", "normal"]);
        change("normal", None);
        crate::store::flush();
        let read = GoalProfiles::load(who.0, who.1, who.2);
        assert_eq!(read.names(), ["ensorcell"]);
        assert_eq!(read.profiles["ensorcell"], BTreeMap::from([(1, 5)]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Profiles are kept beside the layout and read back; a profile's goals
    /// aimed at are said, reached or not.
    #[test]
    fn profiles_are_kept_and_aimed_at() {
        let dir = std::env::temp_dir().join(format!("hydra-goals-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut kept = GoalProfiles::default();
        kept.profiles
            .insert("normal".to_owned(), BTreeMap::from([(0, 3)]));
        kept.save(dir.as_path(), Some("GS3"), "Ashryn")
            .expect("saved");
        assert!(dir.as_path().join("gs3_ashryn.goals.json").exists());
        let read = GoalProfiles::load(dir.as_path(), Some("GS3"), "Ashryn");
        assert_eq!(read, kept);
        assert_eq!(read.names(), vec!["normal".to_owned()]);

        let mut trainer = Trainer::default();
        trainer.view.goals = Some(SkillGoals {
            physical_cost: vec![1; 38],
            mental_cost: vec![1; 38],
            most: vec![10; 38],
            ranks: vec![0; 38],
            goals: vec![0; 38],
            circle_ranks: vec![0; 3],
            circle_goals: vec![0; 3],
            physical_left: 2,
            mental_left: 100,
            ..SkillGoals::default()
        });
        trainer.change(Change::Aim {
            name: "normal".to_owned(),
            goals: BTreeMap::from([(0, 3)]),
        });
        assert_eq!(
            trainer.view.goals.as_ref().map(|goals| goals.goal(0)),
            Some(3)
        );
        assert_eq!(
            trainer.view.status,
            Status::Said("Profile normal loaded: Apply saves it.".to_owned())
        );
        trainer.change(Change::Aim {
            name: "big".to_owned(),
            goals: BTreeMap::from([(0, 11)]),
        });
        assert!(
            matches!(&trainer.view.status, Status::Said(said) if said.contains("not every goal"))
        );
    }
}
