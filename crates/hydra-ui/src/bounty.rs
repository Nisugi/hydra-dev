//! A bounty in brief: the task the guild gave, in up to four short lines --
//! what kind, what to get or kill, and where -- for a bounty window kept
//! small. The lines are minibounty.lic's, read from the task the model has
//! already classified.

use hydra_model::state::bounty::{Task, TaskKind};

/// Long creature names, and the short ones the brief gives them.
const SHORT_NAMES: &[(&str, &str)] = &[
    ("athletic dark-eyed incubus", "dark-eyed incubus"),
    ("behemothic gorefrost golem", "gorefrost golem"),
    ("blackened decaying tumbleweed", "decaying tumbleweed"),
    ("brawny gigas shield-maiden", "gigas shield-maiden"),
    ("cinereous chthonian sybil", "chthonian sybil"),
    ("colossal boreal undansormr", "boreal undansormr"),
    ("darkly inked fetish master", "inked fetish master"),
    ("decaying Citadel guardsman", "Citadel guardsman"),
    ("ethereal triton psionicist", "triton psionicist"),
    ("heavily armored battle mastodon", "battle mastodon"),
    ("immense gold-bristled hinterboar", "immense hinterboar"),
    ("patchwork flesh monstrosity", "flesh monstrosity"),
    ("phantasmal bestial swordsman", "bestial swordsman"),
    ("roiling crimson angargeist", "crimson angargeist"),
    ("rotting Citadel arbalester", "Citadel arbalester"),
    ("savage fork-tongued wendigo", "savage wendigo"),
    ("seething pestilent vision", "pestilent vision"),
    ("spectral triton protector", "triton protector"),
    ("squamous reptilian mutant", "reptilian mutant"),
    ("stunted halfling bloodspeaker", "stunted bloodspeaker"),
    ("withered shadow-cloaked draugr", "withered draugr"),
    ("writhing frost-glazed vine", "frost-glazed vine"),
];

/// `name` with a long creature name in it made short.
fn short(name: &str) -> String {
    SHORT_NAMES
        .iter()
        .find(|(long, _)| name.contains(long))
        .map_or_else(
            || name.to_owned(),
            |(long, brief)| name.replace(long, brief),
        )
}

/// `word` with its first letter a capital.
fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// `task` in brief, one to four lines.
#[must_use]
pub fn brief(task: &Task) -> Vec<String> {
    let said = |key: &str| task.requirement(key).unwrap_or_default().to_owned();
    let creature = || short(&said("creature"));
    let area = || said("area");
    let count = || said("number");
    // Who the task is to help, when it is to help another adventurer.
    let helping = |otherwise: &str| match task.requirement("assist") {
        Some(name) => format!("Help {name}"),
        None => otherwise.to_owned(),
    };
    let lines: Vec<String> = match task.kind {
        TaskKind::None => vec!["No task currently".to_owned()],
        TaskKind::Taskmaster => vec!["Turn in task at AG".to_owned()],
        TaskKind::Failed => vec!["FAILED BOUNTY!!".to_owned()],
        TaskKind::RescueSpawned => vec!["Return Child to Guard".to_owned()],
        TaskKind::Guard => vec!["Visit Guard".to_owned(), "Report Success".to_owned()],
        TaskKind::HeirloomFound => vec!["Visit Guard".to_owned(), "Return Heirloom".to_owned()],
        TaskKind::BanditAssignment => vec!["Visit Guard".to_owned(), "Bandits".to_owned()],
        TaskKind::CreatureAssignment => vec!["Visit Guard".to_owned(), "Creatures".to_owned()],
        TaskKind::RescueAssignment => vec!["Visit Guard".to_owned(), "Rescue Kid".to_owned()],
        TaskKind::HeirloomAssignment => {
            vec!["Visit Guard".to_owned(), "Heirloom Task".to_owned()]
        }
        TaskKind::SkinAssignment => {
            vec!["Visit Furrier".to_owned(), "Skinning Bounty".to_owned()]
        }
        TaskKind::GemAssignment => vec!["Visit Gemshop".to_owned(), "Gem Bounty".to_owned()],
        TaskKind::HerbAssignment => {
            // The healer, the herbalist or the alchemist, though the guild
            // may send you to one's assistant.
            let role = said("npc_role");
            let who = ["healer", "herbalist", "alchemist"]
                .into_iter()
                .find(|who| role.contains(who))
                .map_or_else(|| capital(&role), capital);
            vec![format!("Visit {who}"), "Foraging Bounty".to_owned()]
        }
        TaskKind::Rescue => vec!["Rescue Child Task".to_owned(), creature(), area()],
        TaskKind::Skin => {
            let quality: String = said("quality").chars().take(4).collect();
            vec![
                "Skinning Task".to_owned(),
                format!("{} {} ({quality})", count(), said("skin")),
                creature(),
            ]
        }
        TaskKind::Gem => vec![
            "Gem Task".to_owned(),
            format!("{} {}", count(), said("gem")),
        ],
        TaskKind::Herb => vec![
            "Foraging Task".to_owned(),
            format!("{} ({})", said("herb"), count()),
            area(),
        ],
        TaskKind::Bandit => vec![
            helping("Bandit Task"),
            format!("{} Bandits", count()),
            area(),
        ],
        TaskKind::Cull => vec![
            helping("Culling Task"),
            format!("{} {}", count(), creature()),
            area(),
        ],
        TaskKind::Dangerous => vec!["Dangerous Creature Task".to_owned(), creature(), area()],
        TaskKind::DangerousSpawned => vec!["Found Dangerous".to_owned(), creature(), area()],
        TaskKind::Heirloom => {
            let item = said("item");
            let item = item.rsplit(' ').next().unwrap_or_default();
            vec![
                format!("{} Heirloom", said("action").to_uppercase()),
                creature(),
                format!("{item} ({})", said("initials")),
                area(),
            ]
        }
        TaskKind::Escort => vec![
            "Escort Task".to_owned(),
            format!("Escort to {}", said("destination")),
        ],
    };
    lines
        .into_iter()
        .filter(|line| !line.trim().is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use hydra_model::state::bounty::classify;

    use super::*;

    fn briefed(description: &str) -> Vec<String> {
        brief(&classify(description).expect("a bounty"))
    }

    /// Each kind of task in brief, as minibounty puts it: what, how many,
    /// where; a long creature name made short.
    #[test]
    fn a_task_is_put_in_brief() {
        for (description, want) in [
            (
                "You have been tasked to suppress athletic dark-eyed incubus activity in the Rift.  You need to kill 12 more of them to complete your task.",
                &["Culling Task", "12 dark-eyed incubus", "Rift"][..],
            ),
            (
                "You have been tasked to help Buddy suppress triton radical activity in the Ruined Temple near Kharam-Dzu.  You need to kill 12 more of them to complete your task.",
                &["Help Buddy", "12 triton radical", "Ruined Temple"],
            ),
            (
                "You have been tasked to suppress bandit activity on Sylvarraend Road near Ta'Illistim.  You need to kill 20 of them to complete your task.",
                &["Bandit Task", "20 Bandits", "Sylvarraend Road"],
            ),
            (
                "You have been tasked to retrieve 8 madrinol skins of at least fair quality for Gaedrein in Ta'Illistim.  You can SKIN them off the corpse of a snow madrinol or purchase them from another adventurer.  You can SELL the skins to the furrier as you collect them.\"",
                &["Skinning Task", "8 madrinol skin (fair)", "snow madrinol"],
            ),
            (
                "The gem dealer in Ta'Illistim, Tanzania, has received orders from multiple customers requesting an azure blazestar.  You have been tasked to retrieve 10 of them.  You can SELL them to the gem dealer as you find them.",
                &["Gem Task", "10 azure blazestar"],
            ),
            (
                "The healer in Icemule Trace, Mirtag, is working on a concoction that requires a withered deathblossom found in the Rift.  These samples must be in pristine condition.  You have been tasked to retrieve 7 samples.",
                &["Foraging Task", "withered deathblossom (7)", "Rift"],
            ),
            (
                "I've got a special mission for you.  A certain client has hired us to provide a protective escort on her upcoming journey.  Go to the south end of North Market and WAIT for her to meet you there.  You must guarantee her safety to Zul Logoth as soon as you can, being ready for any dangers that the two of you may face.  Good luck!",
                &["Escort Task", "Escort to Zul Logoth"],
            ),
            (
                "You have been tasked to hunt down and kill a particularly dangerous nedum vereri that has established a territory near the Temple of Love near Wehnimer's Landing.  You can get its attention by killing other creatures of the same type in its territory.",
                &["Dangerous Creature Task", "nedum vereri", "Temple of Love"],
            ),
            (
                "You have been tasked to rescue the young runaway son of a local citizen.  A local divinist has had visions of the child fleeing from a black forest ogre in the Blighted Forest near Ta'Illistim.  Find the area where the child was last seen and clear out the creatures that have been tormenting him in order to bring him out of hiding.",
                &["Rescue Child Task", "black forest ogre", "Blighted Forest"],
            ),
            (
                "You have been tasked to recover an interlaced gold and ora ring that an unfortunate citizen lost after being attacked by a black forest viper in the Blighted Forest near Ta'Illistim.  The heirloom can be identified by the initials MS engraved upon it.  SEARCH the area until you find it.",
                &[
                    "SEARCH Heirloom",
                    "black forest viper",
                    "ring (MS)",
                    "Blighted Forest",
                ],
            ),
            (
                "Hmm, I've got a task here from the town of Ta'Illistim.  The local herbalist's assistant, Jhiseth, has asked for our aid.  Head over there and see what you can do.  Be sure to ASK about BOUNTIES.",
                &["Visit Herbalist", "Foraging Bounty"],
            ),
            (
                "You are not currently assigned a task.",
                &["No task currently"],
            ),
            (
                "You have succeeded in your task and can return to the Adventurer's Guild to receive your reward.",
                &["Turn in task at AG"],
            ),
        ] {
            assert_eq!(briefed(description), want, "{description}");
        }
    }
}
