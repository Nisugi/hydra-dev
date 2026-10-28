//! Hydra updating itself (`hydra_update`): a newer release looked for as
//! Hydra starts and every six hours while *Check for updates* is on, said
//! on the hub and in the tray, and fetched when either asks for it, or as
//! soon as it is found with *Update on its own* on. Fetched, it is in place
//! of the program running, and runs from Hydra's next start: when Hydra
//! starts fresh, or is started again.
//!
//! The settings are read again every minute, so a switch turned on takes
//! within one. A look that failed is made again in a quarter of an hour. A
//! fetch that failed is not tried again on its own; the hub offers it
//! again.

use std::path::{Path, PathBuf};
use std::time::Duration;

use hydra_board::{Fetch, Sessions, Update};
use hydra_update::{Offer, Releases, Version};
use tokio::time::Instant;

/// How often a newer release is looked for.
const EVERY: Duration = Duration::from_hours(6);

/// How long one look at the releases may take, whole: a connection that
/// trickles a byte at a time is given up, and the next look comes as
/// scheduled rather than never.
const LOOK_FOR: Duration = Duration::from_mins(1);

/// How long a fetch may take, whole.
const FETCH_FOR: Duration = Duration::from_mins(15);

/// How soon a look that failed is made again: started at sign-in, Hydra
/// may look before the network is up.
const AGAIN: Duration = Duration::from_mins(15);

/// How often the settings are read again.
const TICK: Duration = Duration::from_mins(1);

/// As Hydra starts on `data`, the data folder: the program an update set
/// aside goes, the process before having left, and a newer release is
/// looked for on `runtime` for the rest of the run.
pub(crate) fn start(runtime: &tokio::runtime::Runtime, sessions: &Sessions, data: &Path) {
    match crate::startup::exe() {
        Ok(exe) => {
            hydra_update::clear_old(&exe);
            runtime.spawn(keep(sessions.clone(), data.to_path_buf(), exe));
        }
        Err(why) => eprintln!("[hydra] no updates: {why}"),
    }
}

/// Look for, say and fetch an update for the rest of the run: `data` holds
/// the settings, and `exe` is the program running, which an update takes
/// the place of.
async fn keep(sessions: Sessions, data: PathBuf, exe: PathBuf) {
    let own = match Version::parse(hydra_table::VERSION) {
        Ok(own) => own,
        Err(why) => {
            eprintln!(
                "[hydra] no updates: this Hydra's version, {}, is no version: {why}",
                hydra_table::VERSION
            );
            return;
        }
    };
    let releases = match Releases::new() {
        Ok(releases) => releases,
        Err(why) => {
            eprintln!("[hydra] no updates: {why}");
            return;
        }
    };
    // A program that comes with Hydra and is missing beside it -- brought
    // by an update from a Hydra before it came -- put back from this
    // Hydra's own release, alongside the looking.
    tokio::spawn(repair(
        sessions.clone(),
        releases.clone(),
        own.clone(),
        exe.clone(),
    ));
    let asked = sessions.update_asked();
    let mut offer: Option<Offer> = None;
    let mut next_look = Instant::now();
    // The release last fetched on its own, so a failure is not tried again
    // every minute.
    let mut tried: Option<Version> = None;
    let mut ready = false;
    loop {
        let (check, on_its_own) = hydra_board::updates(&data);
        if !ready && check && Instant::now() >= next_look {
            let looked = tokio::time::timeout(LOOK_FOR, releases.look(&own))
                .await
                .unwrap_or_else(|_| Err(format!("no answer in {} seconds", LOOK_FOR.as_secs())));
            match looked {
                Ok(found) => {
                    next_look = Instant::now() + EVERY;
                    let was = offer.as_ref().map(|offer| &offer.version);
                    if found.as_ref().map(|found| &found.version) != was {
                        if let Some(found) = &found {
                            eprintln!("[hydra] Hydra {} is out", found.version);
                        }
                        sessions.update(found.as_ref().map(|found| said(found, Fetch::Out)));
                    }
                    offer = found;
                }
                Err(why) => {
                    next_look = Instant::now() + AGAIN;
                    eprintln!("[hydra] no newer release could be looked for: {why}");
                }
            }
        }
        let fetch_now = !ready
            && on_its_own
            && offer
                .as_ref()
                .is_some_and(|offer| tried.as_ref() != Some(&offer.version));
        if !fetch_now {
            tokio::select! {
                () = asked.notified() => {}
                () = tokio::time::sleep(TICK) => continue,
            }
        }
        let Some(offer) = offer.as_ref().filter(|_| !ready) else {
            continue;
        };
        tried = Some(offer.version.clone());
        ready = fetch(&sessions, &releases, offer, &exe).await;
    }
}

/// Put back each program that comes with Hydra and is missing beside
/// `exe`, from `own`'s release, saying what was put back, or why not: tried
/// again at the next start.
async fn repair(sessions: Sessions, releases: Releases, own: Version, exe: PathBuf) {
    let repaired = tokio::time::timeout(FETCH_FOR, releases.repair(&own, &exe))
        .await
        .unwrap_or_else(|_| {
            Err(format!(
                "not fetched in {} minutes",
                FETCH_FOR.as_secs() / 60
            ))
        });
    match repaired {
        Ok(names) if names.is_empty() => {}
        Ok(names) => sessions.tell(format!(
            "{} put back beside Hydra, from Hydra {own}'s release.",
            names.join(" and ")
        )),
        Err(why) => sessions.tell(format!(
            "A program that comes with Hydra is missing beside it and could not be put \
             back: {why}. Hydra tries again at its next start."
        )),
    }
}

/// Fetch `offer` into the place of `exe`, saying how far it has come:
/// whether it is in place.
async fn fetch(sessions: &Sessions, releases: &Releases, offer: &Offer, exe: &Path) -> bool {
    sessions.update(Some(said(offer, Fetch::Fetching(0, 0))));
    // Said again at each whole percent, not at every piece that comes.
    let mut percent = 0;
    let fetching = releases.fetch(offer, exe, |got, total| {
        let now = got.saturating_mul(100) / total.max(1);
        if now != percent {
            percent = now;
            sessions.update(Some(said(offer, Fetch::Fetching(got, total))));
        }
    });
    let got = tokio::time::timeout(FETCH_FOR, fetching)
        .await
        .unwrap_or_else(|_| {
            Err(format!(
                "not fetched in {} minutes",
                FETCH_FOR.as_secs() / 60
            ))
        });
    match got {
        Ok(()) => {
            eprintln!(
                "[hydra] Hydra {} is in place: it runs from Hydra's next start",
                offer.version
            );
            sessions.update(Some(said(offer, Fetch::Ready)));
            true
        }
        Err(why) => {
            eprintln!(
                "[hydra] Hydra {} could not be fetched: {why}",
                offer.version
            );
            sessions.update(Some(said(offer, Fetch::Failed(why))));
            false
        }
    }
}

/// `offer`, as the hub and the tray say it, `fetch` far along.
fn said(offer: &Offer, fetch: Fetch) -> Update {
    Update {
        version: offer.version.to_string(),
        page: offer.page.clone(),
        fetch,
    }
}
