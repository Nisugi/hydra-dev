//! A ship's fittings, and the state the game last said each was in: the
//! wheel, the anchor, the sails, the gangplank, the cannons, the supplies,
//! the hull, the flag and the crew.
//!
//! Each is read from the game's answer to the command that works it or
//! looks at it. Sails and cannons are told of the deck the character
//! stands on, so they are kept by deck.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::state::numbers::grouped;
use crate::state::text::Pat;

/// How far a sail is let out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sail {
    /// Raised: furled, catching no wind.
    Raised,
    /// At half mast.
    Half,
    /// Lowered as far as it goes: fully open.
    Lowered,
}

/// The hull's health, and what `ASSESS` found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hull {
    /// Health now and at most, when the game gave it.
    pub health: Option<(u32, u32)>,
    /// What was found where the character stood.
    pub here: Option<String>,
    /// What was found in each room listed: the room, then the finding.
    pub rooms: Vec<(String, String)>,
}

impl Hull {
    /// Whether a finding is of no damage.
    #[must_use]
    pub fn is_sound(finding: &str) -> bool {
        finding.contains("cannot seem to find any damage")
    }
}

/// The fittings, each `None` or empty until the game has told of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gear {
    /// Where the wheel is turned, as the game put it: `nowhere in
    /// particular`, `to the north`, `toward a port`.
    pub wheel: Option<String>,
    /// Whether the anchor is up.
    pub anchor_up: Option<bool>,
    /// Whether the gangplank is out.
    pub gangplank_out: Option<bool>,
    /// The sail of each deck that has one, by deck.
    pub sails: BTreeMap<String, Sail>,
    /// Each deck's cannons, in the game's order: `Unloaded`.
    pub cannons: BTreeMap<String, Vec<String>>,
    /// Wooden planks in the hold, now and at most.
    pub wood: Option<(u32, u32)>,
    /// Cannon balls in the hold, now and at most.
    pub balls: Option<(u32, u32)>,
    /// The hull.
    pub hull: Hull,
    /// The flag flown, as the game put it: `no flag`, `a white flag`.
    pub flag: Option<String>,
    /// How long until the flag can be changed, as the game last put it on
    /// refusing a change: `14 minutes`.
    pub flag_wait: Option<String>,
    /// The ship's name, as the crew list gave it.
    pub name: Option<String>,
    /// Who is aboard, a line each: `Captain Ashryn the Master Boatswain`.
    pub crew: Vec<String>,
    /// The sky over the ship, as `CONSIDER` last described it.
    pub sky: Option<String>,
    /// Wind called into the sail (Breeze): `true` from the gust that fills
    /// it, `false` when the game says an additional gust -- one called while
    /// the sail was already filled -- disperses. Both are said only by the
    /// sail, and neither says when the wind itself ends.
    pub wind: Option<bool>,
}

struct Patterns {
    wheel_looked: Pat,
    wheel_turned: Pat,
    sail: Pat,
    sail_looked: Pat,
    flag: Pat,
    flag_raised: Pat,
    crew: Pat,
    health: Pat,
    cannon: Pat,
    sky: Pat,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        wheel_looked: Pat::new(r"^The .+? wheel is currently turned (.+?)\.$"),
        wheel_turned: Pat::new(
            r"^You grab hold of the .+? wheel and do your best to steer the ship (.+?)\.$",
        ),
        sail: Pat::new(
            r"sail (?:until it is (at half mast|fully open)|is (raised halfway|fully raised)|is already (lowered|raised) as far as it can go)[.!]",
        ),
        sail_looked: Pat::new(r"^The .+? sail is currently (raised)\b"),
        flag: Pat::new(r"^The .+ is currently flying (.+?)\.$"),
        flag_raised: Pat::new(r" just raised (an? .+? flag) atop the "),
        crew: Pat::new(r"^Displaying crew aboard the (.+):$"),
        health: Pat::new(r"^\[Health of your ship: ([\d,]+)/([\d,]+)\]$"),
        cannon: Pat::new(r"^Cannon \d+: (.+)$"),
        sky: Pat::new(r"you take a look out at the horizon and see (.+?)\.$"),
    })
}

/// `35/70`.
fn of(text: &str) -> Option<(u32, u32)> {
    let (have, most) = text.trim().split_once('/')?;
    Some((grouped(have)?, grouped(most)?))
}

impl Gear {
    /// The ship was brought in to a pier: the dock's workers lower the
    /// anchor and raise every sail.
    pub(super) fn made_fast(&mut self) {
        self.anchor_up = Some(false);
        for sail in self.sails.values_mut() {
            *sail = Sail::Raised;
        }
    }

    /// A closed chunk, read on `deck` when the character is aboard.
    pub(super) fn read_chunk(&mut self, texts: &[String], deck: Option<&str>) {
        let texts: Vec<&str> = texts.iter().map(|text| text.trim()).collect();
        for (at, text) in texts.iter().enumerate() {
            let after = texts.get(at + 1..).unwrap_or_default();
            self.read_line(text, after, deck);
        }
    }

    fn read_line(&mut self, text: &str, after: &[&str], deck: Option<&str>) {
        let p = patterns();
        self.read_anchor(text);
        self.read_gangplank(text);
        if text.ends_with("ripples and billows with the sudden gust of wind.") {
            self.wind = Some(true);
        } else if text == "The additional gust of wind filling the canvas sail disperses." {
            self.wind = Some(false);
        }
        // The sails come loose and furl, every one.
        if text.starts_with("The sound of ropes coming free of the rigging") {
            for sail in self.sails.values_mut() {
                *sail = Sail::Raised;
            }
        }
        // The wheel is no longer where it was turned.
        if text.contains(" suddenly drifts from its course as the ")
            || text.ends_with(" wheel slowly turns off course.")
        {
            self.wheel = None;
        }
        // The rest is said only aboard.
        let Some(deck) = deck else {
            return;
        };
        if let Some(found) = p.wheel_looked.captures(text) {
            self.wheel = Some(found[1].to_owned());
        } else if let Some(found) = p.wheel_turned.captures(text) {
            self.wheel = Some(found[1].to_owned());
        } else if let Some(found) = p.flag.captures(text) {
            self.flag = Some(found[1].to_owned());
        } else if let Some(found) = p.flag_raised.captures(text) {
            self.flag = Some(found[1].to_owned());
            self.flag_wait = None;
        } else if let Some(wait) = text.strip_prefix("Time until flag can be changed: ") {
            self.flag_wait = Some(wait.to_owned());
        } else if let Some(found) = p.sky.captures(text) {
            self.sky = Some(found[1].to_owned());
        } else if let Some(found) = p.crew.captures(text) {
            self.name = Some(found[1].to_owned());
            self.crew = after
                .iter()
                .filter(|line| !line.is_empty())
                .map(|line| (*line).to_owned())
                .collect();
        } else if text.starts_with("You take a moment to assess the structural integrity") {
            self.read_assessment(text, after);
        } else if text == "You glance through the supplies and see the following:" {
            for line in after.iter().take(2) {
                if let Some(count) = line.strip_prefix("Wooden Planks: ") {
                    self.wood = of(count).or(self.wood);
                } else if let Some(count) = line.strip_prefix("Cannon Balls: ") {
                    self.balls = of(count).or(self.balls);
                }
            }
        }
        let sail = p
            .sail
            .captures(text)
            .or_else(|| p.sail_looked.captures(text))
            .and_then(|found| found.iter().skip(1).flatten().next().map(|m| m.as_str()))
            .map(|said| match said {
                "at half mast" | "raised halfway" => Sail::Half,
                "fully open" | "lowered" => Sail::Lowered,
                _ => Sail::Raised,
            });
        if let Some(sail) = sail {
            self.sails.insert(deck.to_owned(), sail);
        }
        if text == "You take a moment to glance over the cannons on the deck." {
            let cannons = after
                .iter()
                .map_while(|line| p.cannon.captures(line).map(|found| found[1].to_owned()))
                .collect();
            self.cannons.insert(deck.to_owned(), cannons);
        }
    }

    fn read_anchor(&mut self, text: &str) {
        let up = if text.contains("as the anchor settles against the hull")
            || text == "The anchor is already up!"
        {
            true
        } else if text.contains("chain is unfurled and the anchor is deployed")
            || text.starts_with("The anchor is already released")
            || text == "You must raise your anchor before attempting to depart from the port!"
            || text.contains("a solid kick, releasing the anchor")
            // A swell lets the anchor go.
            || text.starts_with("A large swell crashes into the side of the ")
        {
            false
        } else {
            return;
        };
        self.anchor_up = Some(up);
    }

    fn read_gangplank(&mut self, text: &str) {
        let out = if text.contains("gangplank a good shove, deploying it below")
            || text.contains("gangplank suddenly protrudes from the side of the")
            || (text.starts_with("As you approach the ") && text.ends_with("gangplank deployed!"))
            || text == "You can't set sail without retracting your gangplank!"
            || text.starts_with("You will need to use the gangplank to get on board")
        {
            true
        } else if text.contains("gangplank in both hands and pull it back up on the deck")
            || text.contains("gangplank a good shove, sending it back up on the deck")
            || text == "There doesn't seem to be a gangplank deployed!"
        {
            false
        } else {
            return;
        };
        self.gangplank_out = Some(out);
    }

    fn read_assessment(&mut self, text: &str, after: &[&str]) {
        let mut hull = Hull {
            here: text
                .split_once("this part of the ship.")
                .map(|(_, finding)| finding.trim().to_owned())
                .filter(|finding| !finding.is_empty()),
            ..Hull::default()
        };
        for line in after.iter().filter(|line| !line.is_empty()) {
            if let Some(found) = patterns().health.captures(line) {
                hull.health = grouped(&found[1]).zip(grouped(&found[2]));
                break;
            }
            match line.split_once(':') {
                Some((room, finding)) if !room.starts_with("Roundtime") => {
                    hull.rooms
                        .push((room.trim().to_owned(), finding.trim().to_owned()));
                }
                _ => break,
            }
        }
        self.hull = hull;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_compiles() {
        let p = patterns();
        for pattern in [
            &p.wheel_looked,
            &p.wheel_turned,
            &p.sail,
            &p.sail_looked,
            &p.flag,
            &p.flag_raised,
            &p.crew,
            &p.health,
            &p.cannon,
            &p.sky,
        ] {
            assert!(pattern.compiled());
        }
    }
}
