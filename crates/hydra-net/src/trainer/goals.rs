//! A character's skill goals as the play.net skill manager holds them, and
//! the arithmetic of changing them.
//!
//! The arithmetic is the website's own (its `upskill` and `downskill`): a
//! rank costs its skill's physical and mental points, doubled past the
//! character's adjusted level (level + 2, or + 1 at the cap of 100) and
//! quadrupled past twice that; a pool short of points takes them from the
//! other at two for one, and lowering a skill hands converted points back
//! first, two for each one returned. The website checks everything again
//! when goals are applied: this is so the totals the trainer shows are the
//! ones the website would.

use std::collections::BTreeMap;

/// The base skills: ids 0 to 37.
pub const SKILLS: usize = 38;

/// Spell Research: its ranks are its three circles' (181-183).
pub const SPELL_RESEARCH: usize = 18;
/// Elemental Lore: its branches' (241-244).
pub const ELEMENTAL_LORE: usize = 24;
/// Spiritual Lore: its branches' (251-253).
pub const SPIRITUAL_LORE: usize = 25;
/// Sorcerous Lore: its branches' (261-262).
pub const SORCEROUS_LORE: usize = 26;
/// Mental Lore: its branches' (271-275).
pub const MENTAL_LORE: usize = 27;

/// Every lore branch's id.
pub const LORES: [u32; 14] = [
    241, 242, 243, 244, 251, 252, 253, 261, 262, 271, 272, 273, 274, 275,
];

/// One row of the trainer: a base skill, a spell circle or a lore branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Its id: 0-37 a base skill, 181-183 a spell circle, 241-275 a lore.
    pub id: u32,
    /// As the page names it: `Armor Use`, `Minor Spiritual`, `Air`.
    pub name: String,
    /// The heading it is under: `Armor Skills`.
    pub section: String,
}

/// Why a rank could not be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// At the most ranks the character may have.
    AtMost,
    /// At none.
    AtNone,
    /// Not points enough, from either pool.
    Short,
}

/// A character's skills and goals, as the skill manager page states them,
/// and the points the goals have spent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkillGoals {
    /// The character's name.
    pub name: String,
    /// Its level.
    pub level: i64,
    /// Its profession's name.
    pub profession: String,
    /// Its race's name.
    pub race: String,
    /// Per base skill, its physical cost a rank.
    pub physical_cost: Vec<i64>,
    /// Per base skill, its mental cost a rank.
    pub mental_cost: Vec<i64>,
    /// Per base skill, the most ranks the character may have.
    pub most: Vec<i64>,
    /// Per base skill, the ranks it has.
    pub ranks: Vec<i64>,
    /// Per base skill, the ranks it is to have: changed as goals are.
    pub goals: Vec<i64>,
    /// The spell circles' names, three, the last empty for a profession of
    /// two.
    pub circles: Vec<String>,
    /// The ranks each circle has.
    pub circle_ranks: Vec<i64>,
    /// The ranks each circle is to have.
    pub circle_goals: Vec<i64>,
    /// The ranks each lore branch has, by id.
    pub lore_ranks: BTreeMap<u32, i64>,
    /// The ranks each lore branch is to have, by id.
    pub lore_goals: BTreeMap<u32, i64>,
    /// The character's physical training points, all of them. Never
    /// changed: applied goals post it back as it came, for a total that
    /// drifted would be taken for the new one.
    pub physical_total: i64,
    /// Its mental training points, all of them; never changed.
    pub mental_total: i64,
    /// Physical points left.
    pub physical_left: i64,
    /// Mental points left.
    pub mental_left: i64,
    /// Physical points converted into mental.
    pub physical_converted: i64,
    /// Mental points converted into physical.
    pub mental_converted: i64,
    /// Physical points the changed goals spent.
    pub physical_spent: i64,
    /// Mental points the changed goals spent.
    pub mental_spent: i64,
    /// The rows, in the page's order.
    pub rows: Vec<Row>,
    /// Every hidden field of the page's form, in order: posted back with
    /// the goals, as a browser would.
    pub hidden: Vec<(String, String)>,
    /// Where the page was read from, which the form posts relative to.
    pub page_url: String,
    /// The form's action.
    pub action: String,
}

impl SkillGoals {
    /// The base skill whose ranks a spell circle's or lore branch's add to:
    /// any other id is its own.
    #[must_use]
    pub const fn base_of(id: u32) -> usize {
        match id {
            181..=183 => SPELL_RESEARCH,
            241..=244 => ELEMENTAL_LORE,
            251..=253 => SPIRITUAL_LORE,
            261..=262 => SORCEROUS_LORE,
            271..=275 => MENTAL_LORE,
            other => other as usize,
        }
    }

    /// The circles' or branches' ids a base skill is the sum of; none for
    /// any other.
    #[must_use]
    pub const fn parts_of(base: usize) -> &'static [u32] {
        match base {
            SPELL_RESEARCH => &[181, 182, 183],
            ELEMENTAL_LORE => &[241, 242, 243, 244],
            SPIRITUAL_LORE => &[251, 252, 253],
            SORCEROUS_LORE => &[261, 262],
            MENTAL_LORE => &[271, 272, 273, 274, 275],
            _ => &[],
        }
    }

    /// The character's level as costs reckon it.
    const fn adjusted_level(&self) -> i64 {
        if self.level < 100 {
            self.level + 2
        } else {
            self.level + 1
        }
    }

    /// The ranks `id` is to have; a base skill made of parts, theirs summed.
    #[must_use]
    pub fn goal(&self, id: u32) -> i64 {
        Self::ranks_in(id, &self.goals, &self.circle_goals, &self.lore_goals)
    }

    /// The ranks `id` has; a base skill made of parts, theirs summed.
    #[must_use]
    pub fn has(&self, id: u32) -> i64 {
        Self::ranks_in(id, &self.ranks, &self.circle_ranks, &self.lore_ranks)
    }

    fn ranks_in(id: u32, bases: &[i64], circles: &[i64], lores: &BTreeMap<u32, i64>) -> i64 {
        let base = id as usize;
        if base < SKILLS && !Self::parts_of(base).is_empty() {
            return Self::parts_of(base)
                .iter()
                .map(|part| Self::ranks_in(*part, bases, circles, lores))
                .sum();
        }
        match id {
            181..=183 => circles.get((id - 181) as usize).copied().unwrap_or(0),
            241..=275 => lores.get(&id).copied().unwrap_or(0),
            _ => bases.get(base).copied().unwrap_or(0),
        }
    }

    /// The most ranks `id` may have: its base skill's.
    #[must_use]
    pub fn most_of(&self, id: u32) -> i64 {
        self.most.get(Self::base_of(id)).copied().unwrap_or(0)
    }

    /// A rank's (physical, mental) cost to the base skill `base` at `ranks`.
    fn cost_at(&self, base: usize, ranks: i64) -> (i64, i64) {
        let adjusted = self.adjusted_level();
        let times = if ranks > adjusted * 2 {
            4
        } else if ranks > adjusted {
            2
        } else {
            1
        };
        (
            self.physical_cost.get(base).copied().unwrap_or(0) * times,
            self.mental_cost.get(base).copied().unwrap_or(0) * times,
        )
    }

    /// What one more rank of `id` costs, (physical, mental).
    #[must_use]
    pub fn cost_of_next(&self, id: u32) -> (i64, i64) {
        let base = Self::base_of(id);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a base skill id is under 38"
        )]
        let ranks = self.goal(base as u32);
        self.cost_at(base, ranks + 1)
    }

    /// What one rank less of `id` gives back, (physical, mental), before
    /// converted points are handed back.
    fn refund_of_last(&self, id: u32) -> (i64, i64) {
        let base = Self::base_of(id);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a base skill id is under 38"
        )]
        let ranks = self.goal(base as u32);
        self.cost_at(base, ranks)
    }

    fn goal_mut(&mut self, id: u32) -> Option<&mut i64> {
        match id {
            181..=183 => self.circle_goals.get_mut((id - 181) as usize),
            241..=275 => Some(self.lore_goals.entry(id).or_insert(0)),
            _ => self.goals.get_mut(id as usize),
        }
    }

    /// One rank more of `id`, a pool short of points taking them from the
    /// other at two for one.
    ///
    /// # Errors
    ///
    /// At its most, or not points enough.
    pub fn up(&mut self, id: u32) -> Result<(), Refused> {
        let base = Self::base_of(id);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a base skill id is under 38"
        )]
        if self.goal(base as u32) >= self.most_of(id) {
            return Err(Refused::AtMost);
        }
        let (physical, mental) = self.cost_of_next(id);
        if self.physical_left >= physical && self.mental_left >= mental {
            self.physical_left -= physical;
            self.mental_left -= mental;
            self.physical_spent += physical;
            self.mental_spent += mental;
        } else if self.physical_left < physical
            && self.mental_left >= mental
            && self.mental_left - mental >= (physical - self.physical_left) * 2
        {
            let doubled = (physical - self.physical_left) * 2;
            self.physical_spent += self.physical_left;
            self.physical_left = 0;
            self.mental_left -= mental + doubled;
            self.mental_converted += doubled;
            self.mental_spent += mental + doubled;
        } else if self.mental_left < mental
            && self.physical_left >= physical
            && self.physical_left - physical >= (mental - self.mental_left) * 2
        {
            let doubled = (mental - self.mental_left) * 2;
            self.mental_spent += self.mental_left;
            self.mental_left = 0;
            self.physical_left -= physical + doubled;
            self.physical_converted += doubled;
            self.physical_spent += physical + doubled;
        } else {
            return Err(Refused::Short);
        }
        if let Some(goal) = self.goal_mut(id) {
            *goal += 1;
        }
        Ok(())
    }

    /// One rank less of `id`, converted points handed back first, two for
    /// each returned. A rank it has may be planned away too, down to none.
    ///
    /// # Errors
    ///
    /// At none.
    pub fn down(&mut self, id: u32) -> Result<(), Refused> {
        if self.goal(id) <= 0 {
            return Err(Refused::AtNone);
        }
        let (mut physical, mut mental) = self.refund_of_last(id);
        while self.mental_converted > 0 && physical > 0 {
            physical -= 1;
            self.mental_converted -= 2;
            self.mental_left += 2;
            self.mental_spent -= 2;
        }
        self.physical_left += physical;
        self.physical_spent -= physical;
        while self.physical_converted > 0 && mental > 0 {
            mental -= 1;
            self.physical_converted -= 2;
            self.physical_left += 2;
            self.physical_spent -= 2;
        }
        self.mental_left += mental;
        self.mental_spent -= mental;
        if let Some(goal) = self.goal_mut(id) {
            *goal -= 1;
        }
        Ok(())
    }

    /// Up to `times` ranks more of `id`, or less: how many were.
    pub fn step(&mut self, id: u32, times: u32, up: bool) -> u32 {
        let mut done = 0;
        for _ in 0..times {
            let stepped = if up { self.up(id) } else { self.down(id) };
            if stepped.is_err() {
                break;
            }
            done += 1;
        }
        done
    }

    /// Whether any goal is not the ranks it has.
    #[must_use]
    pub fn changed(&self) -> bool {
        self.goals != self.ranks
            || self.circle_goals != self.circle_ranks
            || self.lore_goals != self.lore_ranks
    }

    /// Every id a goal is set on: the base skills not made of parts, the
    /// circles and the lore branches.
    fn own_ids() -> impl Iterator<Item = u32> {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the base skill ids are under 38"
        )]
        (0..SKILLS as u32)
            .filter(|id| Self::parts_of(*id as usize).is_empty())
            .chain([181, 182, 183])
            .chain(LORES)
    }

    /// Every goal, by the id it is set on: what a saved set of goals keeps.
    #[must_use]
    pub fn targets(&self) -> BTreeMap<u32, i64> {
        Self::own_ids().map(|id| (id, self.goal(id))).collect()
    }

    /// Each goal in `targets` stepped to its ranks a rank at a time, as the
    /// website would, the points with them: every one lowered first, for the
    /// points it frees, then every one raised. Whether each was reached: one
    /// not is short of points, or past the most the character may have.
    pub fn aim(&mut self, targets: &BTreeMap<u32, i64>) -> bool {
        let targets: Vec<(u32, i64)> = Self::own_ids()
            .filter_map(|id| targets.get(&id).map(|want| (id, *want)))
            .collect();
        for &(id, want) in &targets {
            while self.goal(id) > want && self.down(id).is_ok() {}
        }
        for &(id, want) in &targets {
            while self.goal(id) < want && self.up(id).is_ok() {}
        }
        targets.iter().all(|&(id, want)| self.goal(id) == want)
    }

    /// Every goal back to the ranks it has, the points with them.
    pub fn reset(&mut self) {
        let has = Self::own_ids().map(|id| (id, self.has(id))).collect();
        self.aim(&has);
    }

    /// The form fields that carry the goals, by the names the website
    /// posts: each skill's, circle's and lore branch's goal, and the pools.
    #[must_use]
    pub fn goal_fields(&self) -> Vec<(String, String)> {
        let mut fields = Vec::with_capacity(64);
        for (at, goal) in self.goals.iter().enumerate() {
            fields.push((format!("skill{at}"), goal.to_string()));
        }
        for (at, goal) in self.circle_goals.iter().enumerate() {
            fields.push((format!("cm_spell{}", at + 1), goal.to_string()));
        }
        for (id, goal) in &self.lore_goals {
            fields.push((lore_field(*id), goal.to_string()));
        }
        for (name, value) in [
            // The totals as they came, whatever the page's own fields say.
            ("phy_tp", self.physical_total),
            ("mnt_tp", self.mental_total),
            ("phy_left", self.physical_left),
            ("mnt_left", self.mental_left),
            ("phy_conv", self.physical_converted),
            ("mnt_conv", self.mental_converted),
            ("phy_spent", self.physical_spent),
            ("mnt_spent", self.mental_spent),
        ] {
            fields.push((name.to_owned(), value.to_string()));
        }
        fields
    }
}

/// The page's name for a lore branch's goal: `elore241`, `splore251`.
#[must_use]
pub fn lore_field(id: u32) -> String {
    let kind = match id {
        241..=244 => "elore",
        251..=253 => "splore",
        261..=262 => "solore",
        _ => "mlore",
    };
    format!("{kind}{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goals() -> SkillGoals {
        SkillGoals {
            level: 100,
            physical_cost: vec![3; SKILLS],
            mental_cost: vec![2; SKILLS],
            most: vec![303; SKILLS],
            ranks: vec![100; SKILLS],
            goals: vec![100; SKILLS],
            circles: vec!["A".into(), "B".into(), String::new()],
            circle_ranks: vec![40, 162, 0],
            circle_goals: vec![40, 162, 0],
            physical_left: 1000,
            mental_left: 1000,
            ..SkillGoals::default()
        }
    }

    #[test]
    fn a_rank_costs_its_skills_points() {
        let mut goals = goals();
        goals.up(0).unwrap();
        assert_eq!(goals.goals[0], 101);
        assert_eq!((goals.physical_left, goals.mental_left), (997, 998));
        assert_eq!((goals.physical_spent, goals.mental_spent), (3, 2));
    }

    #[test]
    fn a_rank_costs_double_past_the_adjusted_level_and_four_times_past_twice_it() {
        let mut goals = goals();
        goals.goals[0] = 101;
        goals.up(0).unwrap();
        assert_eq!((goals.physical_left, goals.mental_left), (994, 996));
        let mut goals = self::goals();
        goals.goals[0] = 203;
        goals.up(0).unwrap();
        assert_eq!((goals.physical_left, goals.mental_left), (988, 992));
    }

    #[test]
    fn a_short_pool_takes_from_the_other_at_two_for_one_and_gives_it_back() {
        let mut goals = goals();
        goals.physical_left = 1;
        goals.up(0).unwrap();
        assert_eq!(goals.physical_left, 0);
        assert_eq!(goals.mental_left, 1000 - 2 - 4);
        assert_eq!(goals.mental_converted, 4);
        goals.down(0).unwrap();
        assert_eq!((goals.physical_left, goals.mental_left), (1, 1000));
        assert_eq!((goals.physical_converted, goals.mental_converted), (0, 0));
        assert_eq!((goals.physical_spent, goals.mental_spent), (0, 0));
        assert_eq!(goals.goals[0], 100);
    }

    #[test]
    fn the_circles_are_spell_researchs_ranks_for_its_cost() {
        let goals = goals();
        assert_eq!(goals.goal(18), 202, "Spell Research");
        assert_eq!(goals.cost_of_next(181), (12, 8), "past twice 101");
    }

    #[test]
    fn steps_stop_at_the_most_and_at_none() {
        let mut goals = goals();
        goals.most[0] = 102;
        assert_eq!(goals.step(0, 100, true), 2);
        assert_eq!(goals.goals[0], 102);
        goals.ranks[5] = 2;
        goals.goals[5] = 2;
        assert_eq!(goals.step(5, 100, false), 2, "planned away to none");
        assert_eq!(goals.down(5), Err(Refused::AtNone));
    }

    #[test]
    fn the_totals_never_change_and_reset_puts_all_back() {
        let mut goals = goals();
        goals.physical_total = 2817;
        goals.step(0, 5, true);
        goals.step(181, 3, true);
        assert!(goals.changed());
        let fields = goals.goal_fields();
        let field = |name: &str| {
            fields
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(field("phy_tp").as_deref(), Some("2817"));
        assert_eq!(field("skill0").as_deref(), Some("105"));
        goals.reset();
        assert!(!goals.changed());
        assert_eq!((goals.physical_left, goals.mental_left), (1000, 1000));
        assert_eq!(goals.physical_total, 2817);
    }

    /// A saved set of goals aimed at: lowered first for the points they
    /// free, then raised, so the points come out as stepping by hand would;
    /// one out of reach is said.
    #[test]
    fn goals_saved_are_aimed_at_again_lowered_first() {
        let mut goals = goals();
        goals.step(0, 10, true);
        goals.step(181, 2, true);
        let saved = goals.targets();
        assert_eq!(saved.get(&0), Some(&110));
        assert_eq!(saved.get(&181), Some(&42));
        assert!(!saved.contains_key(&18), "Spell Research is its circles'");
        let by_hand = goals.clone();
        goals.reset();
        assert!(goals.aim(&saved));
        assert_eq!(goals, by_hand, "the points as stepping by hand left them");

        // Every point spent on skill 0, then a set that wants it on skill 1:
        // only lowering 0 first frees the points 1 needs.
        let mut tight = self::goals();
        tight.ranks = vec![50; SKILLS];
        tight.goals = vec![50; SKILLS];
        tight.physical_left = 30;
        tight.mental_left = 20;
        assert_eq!(tight.step(0, 10, true), 10);
        assert_eq!((tight.physical_left, tight.mental_left), (0, 0));
        let mut wanted = tight.targets();
        wanted.insert(0, 50);
        wanted.insert(1, 60);
        assert!(tight.aim(&wanted));
        assert_eq!((tight.goals[0], tight.goals[1]), (50, 60));

        wanted.insert(2, 70);
        assert!(!tight.aim(&wanted), "not points enough");
        assert_eq!(tight.goals[2], 50);
    }
}
