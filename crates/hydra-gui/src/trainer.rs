//! One character's skill trainer: what `GOALS` was asked for, and the
//! skill manager it opened.
//!
//! `goals` typed asks the game for the skill manager's one-time link, and
//! the link it answers with (`<LaunchURL>`) is the trainer's: Hydra reads
//! the page itself and the Skill trainer widget shows it. `goals web` asks
//! the same and opens the link in the browser, the website's own trainer.
//! A link nothing asked for opens in the browser too, as the game means,
//! and only when it is play.net's.

use hydra_net::trainer::SkillGoals;

/// What the next link is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// The trainer.
    Trainer,
    /// The browser.
    Web,
}

/// Where the trainer is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Status {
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
pub(crate) struct TrainerView {
    pub(crate) status: Status,
    pub(crate) goals: Option<SkillGoals>,
}

/// One character's trainer.
#[derive(Debug, Default)]
pub(crate) struct Trainer {
    /// What the next link is for, when `goals` was typed.
    asked: Option<Asked>,
    pub(crate) view: TrainerView,
    /// The website's session the page was read in, which applying needs.
    pub(crate) session: Option<hydra_net::trainer::Trainer>,
}

/// What a line typed for the game becomes: the line to send, and what the
/// link it brings is for, when it is `goals` or `goals web`.
#[must_use]
pub(crate) fn typed(line: &str) -> (String, Option<Asked>) {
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
pub(crate) enum Link {
    /// Read it as the skill manager.
    Read(String),
    /// Open it in the browser.
    Open(String),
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// Send `goals`, for the trainer.
    Load,
    /// Send `goals`, for the browser.
    Web,
    /// Change the goals.
    Change(Change),
    /// Apply them on the website.
    Apply,
}

/// A change to the goals asked from the trainer's widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// `id` up or down `times` ranks.
    Step { id: u32, up: bool, times: u32 },
    /// Every goal back to the ranks it has.
    Reset,
}

impl Trainer {
    /// The page was read, in `session`, or why not.
    pub(crate) fn read(&mut self, read: Result<(hydra_net::trainer::Trainer, SkillGoals), String>) {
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
    pub(crate) fn applied(&mut self, applied: Result<hydra_net::trainer::Applied, String>) {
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

    /// `goals` was typed, for `asked`.
    pub(crate) fn ask(&mut self, asked: Asked) {
        self.asked = Some(asked);
        if asked == Asked::Trainer {
            self.view.status = Status::Loading;
        }
    }

    /// The game sent the link `url`: what to do with it.
    pub(crate) fn launched(&mut self, url: &str) -> Link {
        let asked = self.asked.take();
        let Some(url) = play_net(url) else {
            if asked == Some(Asked::Trainer) {
                self.view.status = Status::Said("the game's link was not play.net's".to_owned());
            }
            return Link::Refused;
        };
        match asked {
            Some(Asked::Trainer) => Link::Read(url),
            Some(Asked::Web) | None => Link::Open(url),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goals_is_the_trainers_and_goals_web_the_browsers() {
        assert_eq!(typed("goals"), ("goals".to_owned(), Some(Asked::Trainer)));
        assert_eq!(typed("GOALS"), ("GOALS".to_owned(), Some(Asked::Trainer)));
        assert_eq!(typed("goals web"), ("goals".to_owned(), Some(Asked::Web)));
        assert_eq!(typed("look"), ("look".to_owned(), None));
        assert_eq!(typed("goals for me"), ("goals for me".to_owned(), None));
    }

    /// The link after `goals` is read; after `goals web`, or asked by none,
    /// it is opened; one not play.net's is neither.
    #[test]
    fn a_link_goes_where_it_was_asked_for() {
        let link = "/gs4/play/cm/loader.asp?hmac=x";
        let whole = "https://www.play.net/gs4/play/cm/loader.asp?hmac=x".to_owned();
        let mut trainer = Trainer::default();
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
}
