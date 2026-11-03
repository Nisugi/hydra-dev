//! The lookout taught from the player logs: every line each character of a
//! game read, learned as if it had come live, so the lookout starts out
//! knowing the routine (`hydra lookout seed`).
//!
//! Each game's characters are read a day at a time, every character's
//! lines of the day in the order they came, so a line a group heard at once
//! is one occasion, as it is live. Nothing is shown. A log keeps no word of
//! which line was a room's description, so the line after a room's title is
//! taken to be one. The last day read is kept in `lookout.toml`, and a
//! seeding again starts after it: no day is learned twice. Today is left
//! for the next seeding, since it is still being played.

use std::collections::BTreeSet;
use std::path::Path;

use crate::player_log::{LogLink, links::Does, reader, writer};

/// What a seeding of one game read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seeded {
    /// The game, as its lookout is named: `Prime`.
    pub game: String,
    /// The characters read.
    pub characters: Vec<String>,
    /// The days read, the first and the last.
    pub days: Option<(String, String)>,
    /// The lines read.
    pub lines: usize,
    /// How much its lookout has learned now.
    pub counts: hydra_lookout::Counts,
}

/// Every game's lookout in `data` taught from the player logs under `root`,
/// the logs folder, the days after those seeded before up to yesterday
/// (`today`, `YYYY-MM-DD`); each written. `say` is told each day as it is
/// read.
///
/// # Errors
///
/// The logs could not be listed, a day could not be read, or a lookout or
/// its choices could not be written.
pub fn seed(
    root: &Path,
    data: &Path,
    today: &str,
    say: &mut dyn FnMut(&str),
) -> Result<Vec<Seeded>, String> {
    let player = root.join(writer::SUBDIR);
    let mut seeded = Vec::new();
    for (folder, game) in games(&player)? {
        let characters = folders(&player.join(&folder))?;
        if characters.is_empty() {
            continue;
        }
        let mut settings = hydra_lookout::Settings::read(data)?;
        let after = settings.seeded.get(game).cloned().unwrap_or_default();
        let whose: Vec<String> = characters
            .iter()
            .map(|name| format!("{folder}:{name}"))
            .collect();
        let mut days: BTreeSet<String> = BTreeSet::new();
        for character in &whose {
            let listed = reader::days(root, character)
                .map_err(|why| format!("{character}'s days: {why}"))?;
            days.extend(
                listed
                    .into_iter()
                    .filter(|day| *day > after && day.as_str() < today),
            );
        }
        let shared = hydra_lookout::open(data, game);
        {
            let mut lookout = hydra_lookout::lock(&shared);
            for name in &characters {
                lookout.own(name);
            }
        }
        let mut lines = 0;
        for day in &days {
            let mut entries: Vec<(String, reader::Entry)> = Vec::new();
            for (character, name) in whose.iter().zip(&characters) {
                let read = reader::read_day(root, character, day)
                    .map_err(|why| format!("{character} on {day}: {why}"))?;
                entries.extend(read.into_iter().map(|entry| (name.clone(), entry)));
            }
            // In the order they came, whoever heard them: stable, so each
            // character's own lines keep their order.
            entries.sort_by(|a, b| a.1.at.cmp(&b.1.at));
            lines += entries.len();
            learn(&shared, day, &entries);
            say(&format!("{game} {day}: {} lines", entries.len()));
        }
        let counts = {
            let mut lookout = hydra_lookout::lock(&shared);
            lookout.write()?;
            lookout.counts()
        };
        if let Some(last) = days.last() {
            settings.seeded.insert(game.to_owned(), last.clone());
            settings.write(data)?;
            hydra_lookout::reload(data);
        }
        seeded.push(Seeded {
            game: game.to_owned(),
            characters,
            days: days.first().cloned().zip(days.last().cloned()),
            lines,
            counts,
        });
    }
    Ok(seeded)
}

/// `entries`, one day's, each its character's, learned by `shared`.
fn learn(shared: &hydra_lookout::Shared, day: &str, entries: &[(String, reader::Entry)]) {
    #[expect(
        clippy::cast_precision_loss,
        reason = "days since 1970 fit an f64 exactly, being far under 2^52"
    )]
    let midnight = days_since_epoch(day).map_or(0.0, |days| days as f64 * 86_400.0);
    let mut lookout = hydra_lookout::lock(shared);
    // Whose last main line was a room's title: the next is its description.
    let mut titled: Vec<(String, bool)> = Vec::new();
    for (who, entry) in entries {
        let stream = entry.stream.split('/').next().unwrap_or_default();
        let after_title = {
            let at = titled.iter().position(|(name, _)| name == who);
            let was = at.is_some_and(|at| titled[at].1);
            if stream == crate::player_log::MAIN {
                let title = is_title(&entry.text);
                match at {
                    Some(at) => titled[at].1 = title,
                    None => titled.push((who.clone(), title)),
                }
            }
            was
        };
        let objects = objects(&entry.links);
        let now = midnight + seconds_of(&entry.at);
        lookout.judge(
            who,
            &hydra_lookout::Line {
                stream,
                text: &entry.text,
                objects: &objects,
                room: after_title && stream == crate::player_log::MAIN,
            },
            now,
            true,
        );
    }
}

/// The game objects `links` name, as the lookout reads them.
fn objects(links: &[LogLink]) -> Vec<hydra_lookout::Object> {
    links
        .iter()
        .filter_map(|link| match &link.does {
            Does::Object { noun, .. } => Some(hydra_lookout::Object {
                at: link.from..link.to,
                noun: noun.clone(),
            }),
            _ => None,
        })
        .collect()
}

/// Whether `text` is a room's title as the story shows one: `[Name]`, its
/// number after it or not.
fn is_title(text: &str) -> bool {
    let text = text.trim();
    let Some(inside) = text.strip_prefix('[') else {
        return false;
    };
    let Some(end) = inside.find(']') else {
        return false;
    };
    let after = inside[end + 1..].trim();
    end > 0
        && (after.is_empty()
            || (after.starts_with('(')
                && after.ends_with(')')
                && after[1..after.len() - 1]
                    .chars()
                    .all(|c| c.is_ascii_digit())))
}

/// The game folders under `player` and the game each is, by its instance's
/// name; a folder no game Hydra knows is left out.
fn games(player: &Path) -> Result<Vec<(String, &'static str)>, String> {
    Ok(folders(player)?
        .into_iter()
        .filter_map(|folder| hydra_net::instance(&folder).map(|game| (folder, game)))
        .collect())
}

/// The folders in `dir`, by name, sorted; none when it is not there.
fn folders(dir: &Path) -> Result<Vec<String>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .collect();
    names.sort();
    Ok(names)
}

/// Seconds into the day `at`, `HH:MM:SS.mmm`, says; 0 for words that are
/// not a time.
fn seconds_of(at: &str) -> f64 {
    let mut parts = at.split(':');
    let hours: f64 = parts.next().and_then(|h| h.parse().ok()).unwrap_or(0.0);
    let minutes: f64 = parts.next().and_then(|m| m.parse().ok()).unwrap_or(0.0);
    let seconds: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    hours * 3600.0 + minutes * 60.0 + seconds
}

/// The days from 1970-01-01 to `day`, `YYYY-MM-DD`, on the civil calendar.
fn days_since_epoch(day: &str) -> Option<i64> {
    let mut parts = day.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let date: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&date) {
        return None;
    }
    // Days from the civil date, counting years from March so a leap day
    // ends the year.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + date - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    Some(era * 146_097 + of_cycle - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_counted_from_the_epoch() {
        assert_eq!(days_since_epoch("1970-01-01"), Some(0));
        assert_eq!(days_since_epoch("2000-03-01"), Some(11_017));
        assert_eq!(days_since_epoch("2026-10-24"), Some(20_750));
        assert_eq!(days_since_epoch("2026-13-01"), None);
        assert!((seconds_of("01:02:03.500") - 3723.5).abs() < 1e-9);
    }

    #[test]
    fn a_title_is_known() {
        assert!(is_title("[Wehnimer's Landing, Town Square]"));
        assert!(is_title("[Ta'Vaalor, Victory Court] (10373)"));
        assert!(!is_title("[General]-GSIV:Someone: \"hi\""));
        assert!(!is_title("A gnarled arm quickly rises."));
    }

    /// Two characters' logs of one day, read once: a line they both heard
    /// at the same moment is one occasion, and a second seeding reads no
    /// day twice.
    #[test]
    fn the_logs_are_learned_once() {
        let base = std::env::temp_dir().join(format!("hydra-lookout-seed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (root, data) = (base.join("logs"), base.join("data"));
        std::fs::create_dir_all(&data).unwrap();
        for name in ["alpha", "beta"] {
            let dir = root.join("player").join("gs3").join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let text = concat!(
                "[00:00:00.000][main] A cold wind blows.\n",
                "[00:01:00.000][main] A cold wind blows.\n",
                "[00:02:00.000][main] A cold wind blows.\n",
                "[00:03:00.000][main] A cold wind blows.\n",
                "[00:04:00.000][main] A cold wind blows.\n",
                "[00:09:00.000][main] Both heard this once.\n",
            );
            // A day to come: a line still learning is forgotten once it is
            // old by the clock, and this test must not age.
            std::fs::write(dir.join(format!("{name}_2126-10-01.log")), text).unwrap();
        }
        let mut said = Vec::new();
        let seeded = seed(&root, &data, "2126-10-24", &mut |line| {
            said.push(line.to_owned());
        })
        .unwrap();
        assert_eq!(seeded.len(), 1);
        assert_eq!(seeded[0].game, "Prime");
        assert_eq!(seeded[0].lines, 12);
        // The wind came on five occasions, each heard by both: learned.
        // The other line came once, heard by both at the same moment: learning.
        assert_eq!(seeded[0].counts.learned, 1);
        assert_eq!(seeded[0].counts.learning, 1);
        let again = seed(&root, &data, "2126-10-24", &mut |_| {}).unwrap();
        assert_eq!(again[0].lines, 0, "no day twice");
        let _ = std::fs::remove_dir_all(&base);
    }
}
