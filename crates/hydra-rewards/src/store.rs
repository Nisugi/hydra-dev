//! The month's Simucoins: when an account's store is due a visit, and what a
//! visit is kept as. The visit itself is `hydra_net::store`'s.
//!
//! The store says when the next bonus comes, so no account is looked at
//! daily: a visit records that date, and the next is made when it arrives.
//! When it arrives and the bonus still cannot be claimed (the store's day
//! turns at its own hour), the visit is tried again after [`RECHECK`]. When
//! the store named no date, a visit is made after [`UNTOLD`].

use hydra_ledger::StoreVisit;
use hydra_net::eastern;
use hydra_net::store::page;
use hydra_net::store::{Family, Visit};

/// How long after a visit that found the date come, and nothing to claim,
/// the next is made.
pub const RECHECK: i64 = 30 * 60;

/// How long after a visit that was told no date the next is made.
pub const UNTOLD: i64 = eastern::DAY;

/// Whether an account's store is due a visit at `now`, given its newest
/// visit on file.
#[must_use]
pub fn due(latest: Option<&StoreVisit>, now: i64) -> bool {
    let Some(visit) = latest else {
        return true;
    };
    match visit.next_at {
        Some(next) => now >= next && now - visit.at >= RECHECK,
        None => now - visit.at >= UNTOLD,
    }
}

/// What a visit made at `now` by `account` to `family`'s store is kept as.
#[must_use]
pub fn kept(account: &str, family: Family, visit: &Visit, now: i64) -> StoreVisit {
    // The message that names the next bonus: the visit's own when it found
    // the bonus taken, or the page's after a claim.
    let telling = if visit.claimed {
        visit.next_message.as_deref()
    } else {
        Some(visit.message.as_str())
    };
    // The store counts down (`in 3d, 20h`) and leaves off what is left over
    // in its smallest unit, which the margin covers; a date, should it write
    // one, is the Eastern day's start.
    let next_at = telling.and_then(|message| {
        page::next_in(message)
            .map(|(seconds, margin)| now + seconds + margin)
            .or_else(|| page::next_available(message, eastern::date(now)).map(eastern::midnight))
    });
    StoreVisit {
        account: account.to_owned(),
        game: family.code().to_owned(),
        at: now,
        claimed: visit.claimed,
        message: visit.message.clone(),
        balance: visit.balance.clone(),
        next_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit(at: i64, next_at: Option<i64>) -> StoreVisit {
        StoreVisit {
            account: "nisugi".to_owned(),
            game: "GS".to_owned(),
            at,
            claimed: false,
            message: String::new(),
            balance: String::new(),
            next_at,
        }
    }

    #[test]
    fn an_account_never_visited_is_due() {
        assert!(due(None, 1_000));
    }

    #[test]
    fn a_told_date_is_waited_for_and_then_rechecked_gently() {
        let next = 10_000_000;
        let seen = visit(next - 5_000_000, Some(next));
        assert!(!due(Some(&seen), next - 1));
        assert!(due(Some(&seen), next));
        // Visited again just after the date and still nothing to claim.
        let again = visit(next + 60, Some(next));
        assert!(!due(Some(&again), next + 120));
        assert!(due(Some(&again), next + 60 + RECHECK));
    }

    #[test]
    fn an_untold_date_is_looked_for_daily() {
        let seen = visit(1_000, None);
        assert!(!due(Some(&seen), 1_000 + UNTOLD - 1));
        assert!(due(Some(&seen), 1_000 + UNTOLD));
    }

    #[test]
    fn the_stores_countdown_is_kept_as_a_time() {
        let now = 1_800_000_000;
        let waiting = Visit {
            claimed: false,
            message: "Next Subscription Bonus in 3d, 20h".to_owned(),
            balance: "778".to_owned(),
            next_message: None,
        };
        let kept = kept("nisugi", Family::Gs, &waiting, now);
        // Three days and twenty hours, and the hour the store left off.
        assert_eq!(kept.next_at, Some(now + 3 * 86_400 + 20 * 3_600 + 3_600));
    }

    #[test]
    fn a_visit_is_kept_with_the_date_the_store_told() {
        let now = eastern::midnight((2026, 10, 20)) + 3_600;
        let waiting = Visit {
            claimed: false,
            message: "Next subscription bonus available Nov 10, 2026".to_owned(),
            balance: "1,250".to_owned(),
            next_message: None,
        };
        let kept = kept("nisugi", Family::Gs, &waiting, now);
        assert_eq!(kept.next_at, Some(eastern::midnight((2026, 11, 10))));
        assert!(!kept.claimed);
        assert_eq!(kept.game, "GS");

        // After a claim the page's next message names it; without one, none.
        let claimed = Visit {
            claimed: true,
            message: "Claimed 1000 SimuCoins".to_owned(),
            balance: "2,250".to_owned(),
            next_message: Some("Next subscription bonus Nov 20, 2026".to_owned()),
        };
        assert_eq!(
            super::kept("nisugi", Family::Gs, &claimed, now).next_at,
            Some(eastern::midnight((2026, 11, 20)))
        );
        let untold = Visit {
            next_message: None,
            ..claimed
        };
        assert_eq!(
            super::kept("nisugi", Family::Gs, &untold, now).next_at,
            None
        );
    }
}
