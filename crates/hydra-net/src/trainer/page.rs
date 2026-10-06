//! Reading the skill manager page, and the answer to applied goals: pure,
//! a page in and what it says out, so the fragile half is tested without
//! a network.
//!
//! The page keeps its state in its script -- `var skrank = new Array(...)`
//! and its like -- and in its form's hidden fields. A layout change on the
//! website reads as an error naming the first thing missing, never as a
//! trainer of zeros.

use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;

use super::goals::{LORES, Row, SKILLS, SkillGoals, lore_field};

/// A whole number the page's script sets: `var charlevel = 100;`.
fn number(html: &str, name: &str) -> Option<i64> {
    let pattern = Regex::new(&format!(r"var\s+{name}\s*=\s*(-?\d+)\s*;")).ok()?;
    pattern.captures(html)?.get(1)?.as_str().parse().ok()
}

/// Words the page's script sets: `var spcircname1 = "Minor Spiritual";`.
fn words(html: &str, name: &str) -> Option<String> {
    let pattern = Regex::new(&format!(r#"var\s+{name}\s*=\s*"([^"]*)"\s*;"#)).ok()?;
    Some(pattern.captures(html)?.get(1)?.as_str().to_owned())
}

/// A list of whole numbers the page's script sets: `new Array(1, 2, 3)`.
fn numbers(html: &str, name: &str) -> Option<Vec<i64>> {
    let pattern = Regex::new(&format!(r"var\s+{name}\s*=\s*new\s+Array\(([^)]*)\)")).ok()?;
    let inside = pattern.captures(html)?.get(1)?.as_str();
    inside
        .split(',')
        .map(|number| number.trim().parse().ok())
        .collect()
}

/// `words` with each run of white space one space.
fn collapsed(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An attribute of the tag `tag`, in either quote and either order.
fn attribute(tag: &str, name: &str) -> Option<String> {
    Regex::new(&format!(r#"(?is)\b{name}\s*=\s*["']([^"']*)["']"#))
        .ok()?
        .captures(tag)
        .map(|found| found[1].to_owned())
}

/// The skill manager page `html`, read from `page_url`.
///
/// # Errors
///
/// The first thing the page lacks that the trainer needs.
pub fn read_page(html: &str, page_url: &str) -> Result<SkillGoals, String> {
    let list = |name: &str| numbers(html, name).ok_or_else(|| format!("the page has no {name}"));
    let whole = |name: &str| number(html, name).ok_or_else(|| format!("the page has no {name}"));
    let ranks = list("start_skrank")?;
    let goals = list("skrank")?;
    if ranks.len() != SKILLS || goals.len() != SKILLS {
        return Err(format!(
            "the page has {} skills, not {SKILLS}",
            goals.len().min(ranks.len())
        ));
    }
    let mut lore_ranks = BTreeMap::new();
    let mut lore_goals = BTreeMap::new();
    for id in LORES {
        let field = lore_field(id);
        lore_goals.insert(id, whole(&field)?);
        lore_ranks.insert(id, whole(&format!("start_{field}"))?);
    }
    let circles: Vec<String> = (1..=3)
        .map(|at| words(html, &format!("spcircname{at}")).unwrap_or_default())
        .collect();
    let circle_goals = vec![whole("spell1")?, whole("spell2")?, whole("spell3")?];
    let circle_ranks = vec![
        whole("start_spell1")?,
        whole("start_spell2")?,
        whole("start_spell3")?,
    ];
    let hidden = hidden_fields(html);
    if !hidden.iter().any(|(name, _)| name == "bflat") {
        return Err("the page's form has no bflat: it is not the skill manager".to_owned());
    }
    let action =
        Regex::new(r#"(?is)<form[^>]*name\s*=\s*["']form1["'][^>]*action\s*=\s*["']([^"']+)["']"#)
            .ok()
            .and_then(|pattern| pattern.captures(html).map(|found| found[1].to_owned()))
            .unwrap_or_else(|| "updateskillgoals.asp".to_owned());
    let rows = rows(html, &circles);
    if rows.is_empty() {
        return Err("the page lists no skills".to_owned());
    }
    let name = Regex::new(r#"<b class="invS1">([^<]+)</b>"#)
        .ok()
        .and_then(|pattern| pattern.captures(html).map(|found| found[1].to_owned()))
        .unwrap_or_default();
    let side = |label: &str| {
        Regex::new(&format!(
            r#"(?is)<b class="normS2">{label}</b></td>\s*<td[^>]*><b class="normS1">([^<]+)</b>"#
        ))
        .ok()
        .and_then(|pattern| pattern.captures(html).map(|found| found[1].to_owned()))
        .unwrap_or_default()
    };
    Ok(SkillGoals {
        name,
        level: whole("charlevel")?,
        profession: side("Profession"),
        race: side("Race"),
        physical_cost: list("skpcost")?,
        mental_cost: list("skmcost")?,
        most: list("max_sktpl")?,
        ranks,
        goals,
        circles,
        circle_ranks,
        circle_goals,
        lore_ranks,
        lore_goals,
        // The totals the page states; on a page of no changes, the points
        // left are the same.
        physical_total: number(html, "phy_tp")
            .or_else(|| number(html, "phy_left"))
            .unwrap_or(0),
        mental_total: number(html, "mnt_tp")
            .or_else(|| number(html, "mnt_left"))
            .unwrap_or(0),
        physical_left: whole("phy_left")?,
        mental_left: whole("mnt_left")?,
        physical_converted: number(html, "phy_conv").unwrap_or(0),
        mental_converted: number(html, "mnt_conv").unwrap_or(0),
        physical_spent: 0,
        mental_spent: 0,
        rows,
        hidden,
        page_url: page_url.to_owned(),
        action,
    })
}

/// Every hidden field of the page, in order, whatever order a tag gives its
/// attributes: the website keeps its state in them, and one dropped resets
/// it.
fn hidden_fields(html: &str) -> Vec<(String, String)> {
    let Ok(inputs) = Regex::new(r"(?is)<input\b[^>]*>") else {
        return Vec::new();
    };
    inputs
        .find_iter(html)
        .map(|found| found.as_str())
        .filter(|tag| {
            attribute(tag, "type").is_some_and(|kind| kind.eq_ignore_ascii_case("hidden"))
        })
        .filter_map(|tag| {
            Some((
                attribute(tag, "name")?,
                attribute(tag, "value").unwrap_or_default(),
            ))
        })
        .collect()
}

/// The rows, in the page's order, each under the heading before it; a spell
/// circle named by its circle, and one the profession has not left out.
fn rows(html: &str, circles: &[String]) -> Vec<Row> {
    let Ok(pattern) = Regex::new(
        r#"(?is)<b\s+class="elegantL1">([^<]+)</b>|skilldesc\.asp\?skillid=(\d+)[^>]*>([^<]+)</a>"#,
    ) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    let mut section = String::new();
    let mut seen = BTreeSet::new();
    for found in pattern.captures_iter(html) {
        if let Some(heading) = found.get(1) {
            section = collapsed(heading.as_str());
            continue;
        }
        let Some(id) = found.get(2).and_then(|id| id.as_str().parse::<u32>().ok()) else {
            continue;
        };
        // A spell circle's link comes again in its other columns.
        if !seen.insert(id) {
            continue;
        }
        let name = match id {
            181..=183 => {
                let circle = circles
                    .get((id - 181) as usize)
                    .cloned()
                    .unwrap_or_default();
                if circle.is_empty() {
                    continue;
                }
                circle
            }
            _ => collapsed(found.get(3).map_or("", |name| name.as_str())),
        };
        rows.push(Row {
            id,
            name,
            section: section.clone(),
        });
    }
    rows
}

/// The form to post: every hidden field the page had, those that carry the
/// goals set to them, and the box and button a browser's click adds.
#[must_use]
pub fn form(goals: &SkillGoals) -> Vec<(String, String)> {
    let set: BTreeMap<String, String> = goals.goal_fields().into_iter().collect();
    let mut posted = Vec::with_capacity(goals.hidden.len() + 8);
    let mut named = BTreeSet::new();
    for (name, value) in &goals.hidden {
        named.insert(name.clone());
        posted.push((
            name.clone(),
            set.get(name).cloned().unwrap_or_else(|| value.clone()),
        ));
    }
    for (name, value) in set {
        if !named.contains(&name) {
            posted.push((name, value));
        }
    }
    posted.push(("skipconfirm".to_owned(), "noconfirmwanted".to_owned()));
    posted.push(("submit".to_owned(), "Apply Changes".to_owned()));
    posted
}

/// `link` made whole against the page at `page_url`.
#[must_use]
pub fn resolved(page_url: &str, link: &str) -> String {
    if link.starts_with("http://") || link.starts_with("https://") {
        return link.to_owned();
    }
    if let Some(scheme) = page_url.find("://") {
        let host = scheme + 3;
        if link.starts_with('/') {
            let end = page_url[host..]
                .find('/')
                .map_or(page_url.len(), |at| host + at);
            return format!("{}{link}", &page_url[..end]);
        }
        if let Some(last) = page_url.rfind('/').filter(|last| *last > host) {
            return format!("{}{link}", &page_url[..=last]);
        }
    }
    format!("https://www.play.net/gs4/play/cm/{link}")
}

/// What the website said to applied goals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// It says they were saved.
    pub saved: bool,
    /// It says the game could not be told.
    pub game_unavailable: bool,
    /// The frame that tells the game, to load as a browser would: without
    /// it the goals are saved and the game never hears of them.
    pub delivery: Option<String>,
}

/// The website's answer page `html` to applied goals.
#[must_use]
pub fn answer(html: &str) -> Answer {
    let lower = html.to_lowercase();
    let delivery =
        Regex::new(r#"(?is)<iframe[^>]*\bsrc\s*=\s*["']([^"']*sendskillstogame[^"']*)["']"#)
            .ok()
            .and_then(|pattern| pattern.captures(html).map(|found| found[1].to_owned()));
    Answer {
        saved: lower.contains("success"),
        game_unavailable: lower.contains("game is unavailable"),
        delivery,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = include_str!("../../tests/fixtures/skill_manager.html");
    const URL: &str = "https://www.play.net/gs4/play/cm/skills.asp";

    #[test]
    fn the_page_is_read() {
        let goals = read_page(PAGE, URL).expect("read");
        assert_eq!(goals.name, "Nisugi");
        assert_eq!(
            (goals.level, goals.profession.as_str(), goals.race.as_str()),
            (100, "Ranger", "Half-Elf")
        );
        assert_eq!((goals.goals[0], goals.goals[28]), (202, 303));
        assert_eq!(goals.circle_goals, [40, 162, 0]);
        assert_eq!(goals.lore_goals[&251], 101);
        assert_eq!(
            (
                goals.physical_left,
                goals.physical_total,
                goals.physical_converted
            ),
            (2817, 2817, 888)
        );
        assert_eq!(goals.action, "updateskillgoals.asp");
        assert!(goals.hidden.iter().any(|(name, _)| name == "gscharacter"));
    }

    #[test]
    fn the_rows_have_their_sections_and_circles_their_names() {
        let goals = read_page(PAGE, URL).expect("read");
        let row = |id| goals.rows.iter().find(|row| row.id == id).cloned();
        let armor = row(1).expect("armor use");
        assert_eq!(
            (armor.name.as_str(), armor.section.as_str()),
            ("Armor Use", "Armor Skills")
        );
        assert_eq!(
            row(181).map(|row| row.name).as_deref(),
            Some("Minor Spiritual")
        );
        assert_eq!(row(182).map(|row| row.name).as_deref(), Some("Ranger Base"));
        assert!(row(183).is_none(), "a profession of two circles");
        let air = row(241).expect("air");
        assert_eq!(
            (air.name.as_str(), air.section.as_str()),
            ("Air", "Elemental Lore")
        );
    }

    #[test]
    fn a_page_that_is_not_the_skill_manager_says_what_it_lacks() {
        assert_eq!(
            read_page("<html>home</html>", URL),
            Err("the page has no start_skrank".to_owned())
        );
    }

    #[test]
    fn the_form_posts_every_hidden_field_with_the_goals_set() {
        let mut goals = read_page(PAGE, URL).expect("read");
        goals.goals[0] = 150;
        let posted = form(&goals);
        let field = |name: &str| {
            posted
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(field("skill0"), Some("150"));
        assert_eq!(field("skill1"), Some("202"));
        assert_eq!(field("page"), Some("skills"));
        assert!(field("bflat").is_some());
        assert_eq!(field("cm_spell2"), Some("162"));
        assert_eq!(field("splore251"), Some("101"));
        assert_eq!(field("skipconfirm"), Some("noconfirmwanted"));
        assert_eq!(field("submit"), Some("Apply Changes"));
    }

    #[test]
    fn a_link_is_made_whole_against_its_page() {
        assert_eq!(
            resolved(URL, "updateskillgoals.asp"),
            "https://www.play.net/gs4/play/cm/updateskillgoals.asp"
        );
        assert_eq!(
            resolved(URL, "/gs4/x.asp"),
            "https://www.play.net/gs4/x.asp"
        );
        assert_eq!(
            resolved("https://www.play.net/a.asp", "https://other/x"),
            "https://other/x"
        );
    }

    #[test]
    fn the_answer_says_saved_and_where_the_game_is_told() {
        let said = answer(
            "<p>SUCCESS: your goals are saved.</p><iframe width=0 src=\"sendskillstogame.asp?bflat=x\"></iframe>",
        );
        assert!(said.saved && !said.game_unavailable);
        assert_eq!(
            said.delivery.as_deref(),
            Some("sendskillstogame.asp?bflat=x")
        );
        let refused =
            answer("<p>The game is unavailable and your skill goals could not be updated.</p>");
        assert!(!refused.saved && refused.game_unavailable && refused.delivery.is_none());
    }

    /// The engine on the real page: ten ranks of a skill the character has
    /// none of, its mental cost converted from physical points.
    #[test]
    fn the_engine_on_the_real_page() {
        let mut goals = read_page(PAGE, URL).expect("read");
        assert_eq!(goals.step(5, 10, true), 10);
        assert_eq!(goals.goals[5], 10);
        assert_eq!(
            goals.physical_left,
            2817 - 60,
            "4 and 2 for the mental 1, a rank"
        );
        assert_eq!(goals.physical_converted, 888 + 20);
        assert!(goals.changed());
    }
}
