//! The month's store Simucoins claimed for the accounts on the roster.
//!
//! The store says when the next bonus comes, and each visit keeps that date
//! in the ledger (`hydra_rewards::store`), so an account is visited when its
//! date arrives, never daily. Signing in to the store takes nothing from the
//! game, so this does not wait for an account to be idle: a character playing
//! is not disturbed. It is on when `rewards.toml` says `store = true`, whether
//! or not the login reward is on.
//!
//! A refused sign-in (a wrong password) is not tried again for hours, since
//! trying again could lock the account; any other failure, in half an hour.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hydra_ledger::Row;
use hydra_net::eastern;
use hydra_net::store::{self, Family};
use hydra_rewards::schedule::Settings;

use crate::roster;

/// How often the ledger is looked at for an account that is due.
const LOOK_EVERY: Duration = Duration::from_mins(5);

/// The pause between one account's visit and the next.
const GAP: Duration = Duration::from_secs(5);

/// How long before an account that failed is visited again.
const RETRY_AFTER: Duration = Duration::from_mins(30);

/// How long before an account whose sign-in was refused is visited again.
const REFUSED_FOR: Duration = Duration::from_hours(6);

/// Visit the store for every account that is due, for as long as the runtime
/// runs. `data` is the data folder.
pub async fn run(data: PathBuf) {
    let mut waiting: HashMap<(String, Family), Instant> = HashMap::new();
    let mut looks = tokio::time::interval(LOOK_EVERY);
    loop {
        looks.tick().await;
        if !Settings::read(&data)
            .ok()
            .flatten()
            .is_some_and(|settings| settings.store)
        {
            continue;
        }
        visit_due(&data, &mut waiting).await;
    }
}

/// The accounts on the roster with a kept password, each with the store its
/// games are in, once.
fn accounts(data: &Path) -> Vec<(String, Family)> {
    let mut found: Vec<(String, Family)> = Vec::new();
    for entry in roster::all(data).unwrap_or_default() {
        let Some(family) = Family::of(&entry.game_code) else {
            continue;
        };
        if crate::account::kept(&entry.account).is_none() {
            continue;
        }
        if !found
            .iter()
            .any(|(a, f)| a.eq_ignore_ascii_case(&entry.account) && *f == family)
        {
            found.push((entry.account, family));
        }
    }
    found
}

async fn visit_due(data: &Path, waiting: &mut HashMap<(String, Family), Instant>) {
    let Some((ledger, writer)) = crate::ledger::open() else {
        return;
    };
    let Ok(latest) = ledger.reader().and_then(|r| r.latest_store_visits()) else {
        return;
    };
    for (account, family) in accounts(data) {
        let key = (account.to_ascii_lowercase(), family);
        if waiting
            .get(&key)
            .is_some_and(|until| *until > Instant::now())
        {
            continue;
        }
        let newest = latest
            .iter()
            .find(|v| v.account.eq_ignore_ascii_case(&account) && v.game == family.code());
        let now = eastern::now();
        if !hydra_rewards::store::due(newest, now) {
            continue;
        }
        let Some(password) = crate::account::kept(&account) else {
            continue;
        };
        match store::visit(&account, &password, family).await {
            Ok(visit) => {
                let row = hydra_rewards::store::kept(&account, family, &visit, eastern::now());
                if visit.claimed {
                    eprintln!("[store] {account}: {}", visit.message);
                }
                let _ = writer.record(Row::Store(row)).await;
                // Not asked for again this run until its own date: the row
                // is on file for the next look, once it is written.
                waiting.insert(key, Instant::now() + RETRY_AFTER);
            }
            Err(failure) => {
                eprintln!("[store] {}", failure.why);
                let wait = if failure.refused {
                    REFUSED_FOR
                } else {
                    RETRY_AFTER
                };
                waiting.insert(key, Instant::now() + wait);
            }
        }
        tokio::time::sleep(GAP).await;
    }
}
