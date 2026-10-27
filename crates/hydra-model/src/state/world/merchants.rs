//! The Ebon Gate merchants at work, as the game has told of them.
//!
//! An `<egMerchant>` opens a merchant (`start`), posts their rules
//! (`rules`), or closes them (`stop`), each merchant told apart by name
//! without regard to case. A `start` keeps the rules already posted, and
//! rules may come before any `start`. A word the game has not used before
//! is kept on the merchant, not dropped.
//!
//! A merchant stays the minutes the game gave, counted from the server
//! second the tag arrived, and [`STAY_MINUTES`] when it gave none, so one
//! whose close was missed does not stay for good. Lapsed merchants are
//! pruned when the next tag comes and filtered when read, as world events
//! are.

use hydra_protocol::frame::{Attrs, EbonGateMerchant, MerchantStatus};
use hydra_protocol::runs::Runs;

/// The minutes a merchant stays when the game gives none.
pub const STAY_MINUTES: u32 = 120;

/// The most merchants kept, lapsed or not: a bound on what a long run holds.
const MAX_MERCHANTS: usize = 50;

/// One merchant at work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merchant {
    /// Who, as the game last named them.
    pub name: String,
    /// Where they work, in the game's words; `None` while it has not said.
    pub room: Option<String>,
    /// What the game last said of them: [`MerchantStatus::Start`],
    /// [`MerchantStatus::Rules`], or a word not known. Never
    /// [`MerchantStatus::Stop`]: a merchant who stops leaves the list.
    pub status: MerchantStatus,
    /// Their announcement, from the last `start`; empty before one.
    pub announcement: Runs,
    /// Their rules, from the last `rules`; empty before any.
    pub rules: Runs,
    /// The body of the last tag about them, whatever it said.
    pub said: Runs,
    /// The server second of their last `start`, or of the tag that first
    /// named them; `None` when the clock was not known.
    pub since: Option<u32>,
    /// `time=` of the last tag that gave one: an epoch second.
    pub time: Option<u32>,
    /// The server second they lapse; `None` when the clock was not known.
    pub expires_at: Option<u32>,
    /// Every attribute of the last tag about them, as the wire spelled it.
    pub attrs: Attrs,
}

/// The merchants at work, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merchants {
    list: Vec<Merchant>,
}

impl Merchants {
    /// An `<egMerchant>` arrived at server second `now`: lapsed ones go.
    pub(crate) fn told(&mut self, now: Option<u32>, said: &EbonGateMerchant) {
        if let Some(now) = now {
            self.list
                .retain(|merchant| merchant.expires_at.is_none_or(|at| at > now));
        }
        if said.name.is_empty() {
            return;
        }
        let key = said.name.to_lowercase();
        let at = self
            .list
            .iter()
            .position(|merchant| merchant.name.to_lowercase() == key);
        if said.status == MerchantStatus::Stop {
            if let Some(at) = at {
                self.list.remove(at);
            }
            return;
        }
        let stay = |minutes: u32| now.map(|now| now.saturating_add(minutes.saturating_mul(60)));
        let at = if let Some(at) = at {
            at
        } else {
            self.list.push(Merchant {
                name: String::new(),
                room: None,
                status: MerchantStatus::Start,
                announcement: Runs::default(),
                rules: Runs::default(),
                said: Runs::default(),
                since: now,
                time: None,
                expires_at: stay(said.expires_min.unwrap_or(STAY_MINUTES)),
                attrs: Attrs::new(),
            });
            if self.list.len() > MAX_MERCHANTS {
                self.list.remove(0);
            }
            self.list.len() - 1
        };
        let Some(merchant) = self.list.get_mut(at) else {
            return;
        };
        merchant.name.clone_from(&said.name);
        if !said.room.is_empty() {
            merchant.room = Some(said.room.clone());
        }
        merchant.status = said.status.clone();
        merchant.said = said.text.clone();
        merchant.time = said.time.or(merchant.time);
        merchant.attrs.clone_from(&said.attrs);
        match &said.status {
            MerchantStatus::Start => {
                merchant.announcement = said.text.clone();
                merchant.since = now;
                merchant.expires_at = stay(said.expires_min.unwrap_or(STAY_MINUTES));
            }
            MerchantStatus::Rules => merchant.rules = said.text.clone(),
            MerchantStatus::Stop | MerchantStatus::Other(_) => {}
        }
        // Only a `start` sets the stay without being told: rules or a new
        // word keep the one they had, unless they give another.
        if said.status != MerchantStatus::Start
            && let Some(minutes) = said.expires_min
        {
            merchant.expires_at = stay(minutes);
        }
    }

    /// The merchants at work at server second `now`, oldest first: every
    /// one, when the clock is not known.
    pub fn at_work(&self, now: Option<u32>) -> impl Iterator<Item = &Merchant> {
        self.list.iter().filter(move |merchant| {
            now.zip(merchant.expires_at)
                .is_none_or(|(now, at)| at > now)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_protocol::{Frame, Parser};

    /// The merchant a line of the game's tells of.
    fn said(line: &str) -> EbonGateMerchant {
        Parser::new()
            .parse_line(line)
            .into_iter()
            .find_map(|frame| match frame {
                Frame::EbonGateMerchant(said) => Some(said),
                _ => None,
            })
            .expect("a merchant")
    }

    /// Who is at work at `now`, by name.
    fn names(merchants: &Merchants, now: Option<u32>) -> Vec<String> {
        merchants
            .at_work(now)
            .map(|merchant| merchant.name.clone())
            .collect()
    }

    /// A start opens a merchant; rules keep the announcement; a second
    /// start keeps the rules; a stop closes them, the name read without
    /// regard to case each time.
    #[test]
    fn a_merchant_opens_posts_rules_and_closes() {
        let mut merchants = Merchants::default();
        merchants.told(
            Some(1_000),
            &said(
                r#"<egMerchant name="Tinker" room="Hotel Lawn" status="start" time="900">Wares!</egMerchant>"#,
            ),
        );
        merchants.told(
            Some(1_010),
            &said(r#"<egMerchant name="TINKER" status="rules">No haggling.</egMerchant>"#),
        );
        let tinker = merchants.at_work(None).next().expect("at work").clone();
        assert_eq!(tinker.name, "TINKER", "named as last said");
        assert_eq!(tinker.room.as_deref(), Some("Hotel Lawn"), "kept");
        assert_eq!(tinker.status, MerchantStatus::Rules);
        assert_eq!(tinker.announcement.plain(), "Wares!");
        assert_eq!(tinker.rules.plain(), "No haggling.");
        assert_eq!(tinker.said.plain(), "No haggling.");
        assert_eq!(tinker.since, Some(1_000));
        assert_eq!(tinker.time, Some(900), "kept when not given again");

        merchants.told(
            Some(1_020),
            &said(r#"<egMerchant name="tinker" status="start">Back again!</egMerchant>"#),
        );
        let tinker = merchants.at_work(None).next().expect("at work");
        assert_eq!(tinker.announcement.plain(), "Back again!");
        assert_eq!(tinker.rules.plain(), "No haggling.", "rules kept");
        assert_eq!(tinker.since, Some(1_020), "started again");
        assert_eq!(names(&merchants, None).len(), 1, "one merchant, not two");

        merchants.told(
            Some(1_030),
            &said(r#"<egMerchant name="Tinker" status="stop"/>"#),
        );
        assert!(names(&merchants, None).is_empty());
    }

    /// A merchant stays the minutes the game gave, or two hours; rules keep
    /// the stay unless they give one; with no clock, a merchant stays.
    #[test]
    fn a_merchant_stays_as_long_as_the_game_says() {
        let mut merchants = Merchants::default();
        merchants.told(
            Some(1_000),
            &said(r#"<egMerchant name="A" status="start" expires="10"/>"#),
        );
        merchants.told(
            Some(1_000),
            &said(r#"<egMerchant name="B" status="start"/>"#),
        );
        assert_eq!(names(&merchants, Some(1_599)), ["A", "B"]);
        assert_eq!(names(&merchants, Some(1_600)), ["B"], "A's ten minutes");
        assert_eq!(names(&merchants, Some(1_000 + 7_199)), ["B"]);
        assert!(
            names(&merchants, Some(1_000 + 7_200)).is_empty(),
            "two hours when not said"
        );

        merchants.told(
            Some(1_100),
            &said(r#"<egMerchant name="B" status="rules">R</egMerchant>"#),
        );
        assert_eq!(
            merchants
                .at_work(None)
                .find(|m| m.name == "B")
                .and_then(|m| m.expires_at),
            Some(1_000 + 7_200),
            "rules keep the stay"
        );
        merchants.told(
            Some(1_100),
            &said(r#"<egMerchant name="B" status="rules" expires="1">R</egMerchant>"#),
        );
        assert_eq!(
            names(&merchants, Some(1_160)),
            ["A"],
            "B's rules gave one minute; A still has its ten"
        );

        merchants.told(
            Some(1_700),
            &said(r#"<egMerchant name="C" status="start"/>"#),
        );
        assert_eq!(
            merchants.list.len(),
            1,
            "the lapsed went when the next came"
        );

        let mut unclocked = Merchants::default();
        unclocked.told(
            None,
            &said(r#"<egMerchant name="D" status="start" expires="1"/>"#),
        );
        assert_eq!(
            names(&unclocked, Some(u32::MAX)),
            ["D"],
            "no clock, no lapse"
        );
    }

    /// Rules before any start open the merchant; a word not known is kept;
    /// a nameless tag names no one.
    #[test]
    fn what_comes_out_of_order_is_kept() {
        let mut merchants = Merchants::default();
        merchants.told(
            Some(1_000),
            &said(r#"<egMerchant name="A" room="Moorlyn" status="rules">One each.</egMerchant>"#),
        );
        let a = merchants.at_work(None).next().expect("opened by its rules");
        assert_eq!(a.rules.plain(), "One each.");
        assert!(a.announcement.is_empty());
        assert_eq!(a.room.as_deref(), Some("Moorlyn"));

        merchants.told(
            Some(1_000),
            &said(r#"<egMerchant name="A" status="Pause">Back soon.</egMerchant>"#),
        );
        let a = merchants.at_work(None).next().expect("still at work");
        assert_eq!(a.status, MerchantStatus::Other("Pause".to_owned()));
        assert_eq!(a.said.plain(), "Back soon.");
        assert_eq!(a.rules.plain(), "One each.", "kept");

        merchants.told(
            Some(1_000),
            &said(r#"<egMerchant status="start">Who?</egMerchant>"#),
        );
        assert_eq!(names(&merchants, None), ["A"]);
    }

    /// At most fifty are kept: the oldest goes.
    #[test]
    fn the_list_is_bounded() {
        let mut merchants = Merchants::default();
        for n in 0..=MAX_MERCHANTS {
            merchants.told(
                None,
                &said(&format!(r#"<egMerchant name="M{n}" status="start"/>"#)),
            );
        }
        let kept = names(&merchants, None);
        assert_eq!(kept.len(), MAX_MERCHANTS);
        assert_eq!(
            kept.first().map(String::as_str),
            Some("M1"),
            "the oldest went"
        );
    }

    /// The game state keeps the merchants, and a reconnect keeps them: the
    /// fair went on.
    #[test]
    fn the_game_state_keeps_the_merchants() {
        use crate::state::GameState;
        let mut state = GameState::default();
        state.apply(&Frame::EbonGateMerchant(said(
            r#"<egMerchant name="A" status="start">Open!</egMerchant>"#,
        )));
        assert_eq!(names(&state.world.merchants, None), ["A"]);
        assert_ne!(
            state,
            GameState::default(),
            "the merchants are part of the state"
        );
        state.invalidate_for_reconnect();
        assert_eq!(names(&state.world.merchants, None), ["A"], "kept");
    }
}
