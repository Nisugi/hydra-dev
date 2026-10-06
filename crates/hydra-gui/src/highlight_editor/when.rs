//! The form's *When*: a highlight's condition, built from drop-downs.
//!
//! The top is a group, every one of its conditions or any one; a condition
//! in it may be a group of its own, one level down, as the editor builds
//! them (a file may nest deeper, and is kept so, shown here as a group it
//! does not open). Each test may be turned over by *not*. None at all, and
//! the highlight has no condition.

use hydra_ui::condition::{
    Cmp, Condition, DayPhase, EffectCategory, HandSlot, NameMatch, VitalKind, VitalUnit,
};

/// The tests the form offers, by name.
const KINDS: [&str; 15] = [
    "effect up",
    "effect not up",
    "effect time left",
    "roundtime",
    "casttime",
    "indicator",
    "vital",
    "injury",
    "spell affordable",
    "time of day",
    "hand empty",
    "hand holds",
    "spell prepared",
    "flag",
    "room",
];

/// A stance's names.
const STANCES: [&str; 6] = [
    "offensive",
    "advance",
    "forward",
    "neutral",
    "guarded",
    "defensive",
];

/// The body parts an injury names.
const AREAS: [&str; 14] = [
    "head",
    "neck",
    "chest",
    "abdomen",
    "back",
    "leftArm",
    "rightArm",
    "leftHand",
    "rightHand",
    "leftLeg",
    "rightLeg",
    "leftEye",
    "rightEye",
    "nsys",
];

/// The test of the kind named `kind`, as the form first offers it.
fn fresh(kind: &str) -> Condition {
    let effect = || (EffectCategory::Buffs, String::new(), NameMatch::Exact);
    match kind {
        "effect up" => {
            let (category, name, name_match) = effect();
            Condition::EffectActive {
                category,
                name,
                name_match,
            }
        }
        "effect not up" => {
            let (category, name, name_match) = effect();
            Condition::EffectInactive {
                category,
                name,
                name_match,
            }
        }
        "effect time left" => {
            let (category, name, name_match) = effect();
            Condition::EffectTime {
                category,
                name,
                name_match,
                cmp: Cmp::Lt,
                seconds: 30,
            }
        }
        "roundtime" => Condition::RtActive,
        "casttime" => Condition::CtActive,
        "indicator" => Condition::Indicator {
            id: "stunned".to_owned(),
            active: true,
        },
        "vital" => Condition::Vital {
            vital: VitalKind::Health,
            cmp: Cmp::Lt,
            value: 50,
            unit: VitalUnit::Percent,
        },
        "injury" => Condition::Injury {
            area: "head".to_owned(),
            cmp: Cmp::Ge,
            level: 1,
        },
        "spell affordable" => Condition::SpellAffordable { number: 101 },
        "time of day" => Condition::TimeOfDay {
            phase: DayPhase::Night,
        },
        "hand empty" => Condition::HandEmpty {
            hand: HandSlot::Right,
        },
        "hand holds" => Condition::HandHolds {
            hand: HandSlot::Right,
            item_type: None,
            name: None,
            name_match: NameMatch::Contains,
        },
        "spell prepared" => Condition::SpellPrepared {
            name: None,
            name_match: NameMatch::Exact,
        },
        "flag" => Condition::Flag {
            name: String::new(),
            active: true,
        },
        "room" => Condition::Room {
            name: String::new(),
            name_match: NameMatch::Contains,
        },
        _ => Condition::Stance {
            stance: "offensive".to_owned(),
        },
    }
}

/// The form's name for the kind of `test`.
fn kind_of(test: &Condition) -> &'static str {
    match test {
        Condition::EffectActive { .. } => "effect up",
        Condition::EffectInactive { .. } => "effect not up",
        Condition::EffectTime { .. } => "effect time left",
        Condition::RtActive => "roundtime",
        Condition::CtActive => "casttime",
        Condition::Indicator { .. } => "indicator",
        Condition::Vital { .. } => "vital",
        Condition::Injury { .. } => "injury",
        Condition::SpellAffordable { .. } => "spell affordable",
        Condition::TimeOfDay { .. } => "time of day",
        Condition::HandEmpty { .. } => "hand empty",
        Condition::HandHolds { .. } => "hand holds",
        Condition::SpellPrepared { .. } => "spell prepared",
        Condition::Flag { .. } => "flag",
        Condition::Room { .. } => "room",
        Condition::Stance { .. } => "stance",
        Condition::CrtrStatus { .. } => "creature status",
        Condition::All { .. } | Condition::Any { .. } | Condition::Not { .. } => "group",
    }
}

/// A group's conditions, and whether every one must hold.
fn group_of(condition: &Condition) -> Option<(&Vec<Condition>, bool)> {
    match condition {
        Condition::All { conditions } => Some((conditions, true)),
        Condition::Any { conditions } => Some((conditions, false)),
        _ => None,
    }
}

/// `conditions` as a group: every one, or any one.
fn group(conditions: Vec<Condition>, every: bool) -> Condition {
    if every {
        Condition::All { conditions }
    } else {
        Condition::Any { conditions }
    }
}

/// The condition `when` edited in `ui`; `id` keeps its widgets apart.
pub(super) fn when_ui(ui: &mut egui::Ui, when: &mut Option<Condition>) {
    let (mut conditions, mut every) = match when.take() {
        None => (Vec::new(), true),
        Some(top) => match group_of(&top) {
            Some((conditions, every)) => (conditions.clone(), every),
            None => (vec![top], true),
        },
    };
    rows(ui, &mut conditions, &mut every, (0, 0));
    *when = (!conditions.is_empty()).then(|| group(conditions, every));
}

/// A group's rows, `depth` 0 at the top, `salt` keeping its widgets apart:
/// its conditions, each changed or taken out, and one added; a group added
/// at the top alone.
fn rows(
    ui: &mut egui::Ui,
    conditions: &mut Vec<Condition>,
    every: &mut bool,
    (depth, salt): (usize, usize),
) {
    let id = (depth, salt);
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(("highlight-group", id))
            .selected_text(if *every { "Every one of" } else { "Any one of" })
            .show_ui(ui, |ui| {
                ui.selectable_value(every, true, "Every one of");
                ui.selectable_value(every, false, "Any one of");
            });
        ui.weak(if conditions.is_empty() {
            "nothing: no condition"
        } else {
            "these:"
        });
    });
    let mut gone = None;
    for (at, condition) in conditions.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            if ui.small_button("x").on_hover_text("Take it out").clicked() {
                gone = Some(at);
            }
            let inner = group_of(condition).map(|(inner, every)| (inner.clone(), every));
            match inner {
                Some((mut inner, mut inner_every)) if depth == 0 => {
                    ui.vertical(|ui| rows(ui, &mut inner, &mut inner_every, (1, at)));
                    *condition = group(inner, inner_every);
                }
                Some(_) => {
                    ui.weak("a group, as the file writes it");
                }
                None => test_ui(ui, condition, (depth, salt * 100 + at)),
            }
        });
    }
    if let Some(at) = gone {
        conditions.remove(at);
    }
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        if ui.small_button("+ condition").clicked() {
            conditions.push(fresh("vital"));
        }
        if depth == 0 && ui.small_button("+ group").clicked() {
            conditions.push(Condition::Any {
                conditions: vec![fresh("indicator")],
            });
        }
    });
}

/// One test: turned over or not, its kind, and its fields.
fn test_ui(ui: &mut egui::Ui, condition: &mut Condition, id: (usize, usize)) {
    let mut not = matches!(condition, Condition::Not { .. });
    let mut test = match &*condition {
        Condition::Not { condition } => (**condition).clone(),
        other => other.clone(),
    };
    ui.checkbox(&mut not, "not");
    let mut kind = kind_of(&test);
    egui::ComboBox::from_id_salt(("highlight-kind", id))
        .selected_text(kind)
        .show_ui(ui, |ui| {
            for one in KINDS.iter().chain(&["stance"]) {
                ui.selectable_value(&mut kind, one, *one);
            }
        });
    if kind != kind_of(&test) {
        test = fresh(kind);
    }
    fields(ui, &mut test, id);
    *condition = if not {
        Condition::Not {
            condition: Box::new(test),
        }
    } else {
        test
    };
}

/// The fields of `test`.
fn fields(ui: &mut egui::Ui, test: &mut Condition, id: (usize, usize)) {
    let salt = |what: &str| egui::Id::new(("highlight-field", id, what.to_owned()));
    match test {
        Condition::EffectActive {
            category,
            name,
            name_match,
        }
        | Condition::EffectInactive {
            category,
            name,
            name_match,
        } => {
            category_ui(ui, category, salt("category"));
            named(ui, name, name_match);
        }
        Condition::EffectTime {
            category,
            name,
            name_match,
            cmp,
            seconds,
        } => {
            category_ui(ui, category, salt("category"));
            named(ui, name, name_match);
            cmp_ui(ui, cmp, salt("cmp"));
            ui.add(egui::DragValue::new(seconds).range(0..=86_400).suffix(" s"));
        }
        Condition::RtActive | Condition::CtActive => {
            ui.weak("is under way");
        }
        Condition::Indicator {
            id: indicator,
            active,
        } => {
            pick(
                ui,
                indicator,
                &crate::widget::status::Indicator::ALL.map(crate::widget::status::Indicator::id),
                salt("indicator"),
            );
            ui.checkbox(active, "lit");
        }
        Condition::Vital {
            vital,
            cmp,
            value,
            unit,
        } => vital_fields(ui, (vital, cmp, value, unit), id),
        Condition::Injury { area, cmp, level } => {
            pick(ui, area, &AREAS, salt("area"));
            cmp_ui(ui, cmp, salt("cmp"));
            ui.add(egui::DragValue::new(level).range(0..=6))
                .on_hover_text("1-3 a wound, 4-6 a scar, 0 none");
        }
        Condition::SpellAffordable { number } => {
            ui.add(egui::DragValue::new(number).range(100..=2000));
        }
        Condition::TimeOfDay { phase } => phase_ui(ui, phase, salt("phase")),
        Condition::HandEmpty { hand } => hand_ui(ui, hand, salt("hand")),
        Condition::HandHolds {
            hand,
            item_type,
            name,
            name_match,
        } => {
            hand_ui(ui, hand, salt("hand"));
            optional(ui, item_type, "a kind: weapon, gem...");
            optional(ui, name, "a name");
            contains(ui, name_match);
        }
        Condition::SpellPrepared { name, name_match } => {
            optional(ui, name, "any spell; or its name");
            contains(ui, name_match);
        }
        Condition::Flag { name, active } => {
            ui.add(
                egui::TextEdit::singleline(name)
                    .hint_text("its name")
                    .desired_width(120.0),
            );
            ui.checkbox(active, "set");
        }
        Condition::Room { name, name_match } => named(ui, name, name_match),
        Condition::Stance { stance } => pick(ui, stance, &STANCES, salt("stance")),
        Condition::CrtrStatus { id, .. } => {
            ui.weak(format!("a creature's {id}: no character has one"));
        }
        Condition::All { .. } | Condition::Any { .. } | Condition::Not { .. } => {}
    }
}

/// A vital test's fields: which, the comparison, the amount, and whether
/// a percent or points.
fn vital_fields(
    ui: &mut egui::Ui,
    (vital, cmp, value, unit): (&mut VitalKind, &mut Cmp, &mut u32, &mut VitalUnit),
    id: (usize, usize),
) {
    let salt = |what: &str| egui::Id::new(("highlight-field", id, what.to_owned()));
    choose(
        ui,
        vital,
        &[
            (VitalKind::Health, "health"),
            (VitalKind::Mana, "mana"),
            (VitalKind::Stamina, "stamina"),
            (VitalKind::Spirit, "spirit"),
        ],
        salt("vital"),
    );
    cmp_ui(ui, cmp, salt("cmp"));
    ui.add(egui::DragValue::new(value).range(0..=10_000));
    choose(
        ui,
        unit,
        &[(VitalUnit::Percent, "%"), (VitalUnit::Absolute, "points")],
        salt("unit"),
    );
}

fn phase_ui(ui: &mut egui::Ui, phase: &mut DayPhase, id: egui::Id) {
    choose(
        ui,
        phase,
        &[
            (DayPhase::Dawn, "dawn"),
            (DayPhase::Day, "day"),
            (DayPhase::Dusk, "dusk"),
            (DayPhase::Night, "night"),
        ],
        id,
    );
}

fn named(ui: &mut egui::Ui, name: &mut String, name_match: &mut NameMatch) {
    ui.add(
        egui::TextEdit::singleline(name)
            .hint_text("its name")
            .desired_width(140.0),
    );
    contains(ui, name_match);
}

fn contains(ui: &mut egui::Ui, name_match: &mut NameMatch) {
    let mut part = *name_match == NameMatch::Contains;
    ui.checkbox(&mut part, "or part of it");
    *name_match = if part {
        NameMatch::Contains
    } else {
        NameMatch::Exact
    };
}

fn optional(ui: &mut egui::Ui, value: &mut Option<String>, hint: &str) {
    let mut written = value.clone().unwrap_or_default();
    ui.add(
        egui::TextEdit::singleline(&mut written)
            .hint_text(hint)
            .desired_width(120.0),
    );
    *value = (!written.trim().is_empty()).then(|| written.trim().to_owned());
}

fn category_ui(ui: &mut egui::Ui, category: &mut EffectCategory, id: egui::Id) {
    choose(
        ui,
        category,
        &[
            (EffectCategory::Buffs, "Buffs"),
            (EffectCategory::Debuffs, "Debuffs"),
            (EffectCategory::Cooldowns, "Cooldowns"),
            (EffectCategory::ActiveSpells, "Active spells"),
        ],
        id,
    );
}

fn cmp_ui(ui: &mut egui::Ui, cmp: &mut Cmp, id: egui::Id) {
    choose(
        ui,
        cmp,
        &[
            (Cmp::Lt, "<"),
            (Cmp::Le, "<="),
            (Cmp::Gt, ">"),
            (Cmp::Ge, ">="),
        ],
        id,
    );
}

fn hand_ui(ui: &mut egui::Ui, hand: &mut HandSlot, id: egui::Id) {
    choose(
        ui,
        hand,
        &[
            (HandSlot::Right, "right hand"),
            (HandSlot::Left, "left hand"),
            (HandSlot::Either, "either hand"),
            (HandSlot::Spell, "spell hand"),
        ],
        id,
    );
}

/// A drop-down of `choices` into `value`.
fn choose<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    value: &mut T,
    choices: &[(T, &str)],
    id: egui::Id,
) {
    let shown = choices
        .iter()
        .find(|(choice, _)| choice == value)
        .map_or("", |(_, name)| name);
    let longest = choices
        .iter()
        .map(|(_, name)| name.len())
        .max()
        .unwrap_or(1);
    #[expect(clippy::cast_precision_loss, reason = "a word's length")]
    let width = 24.0 + 8.0 * longest as f32;
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for (choice, name) in choices {
                ui.selectable_value(value, *choice, *name);
            }
        });
}

/// A drop-down of `choices` into `value`, a word.
fn pick(ui: &mut egui::Ui, value: &mut String, choices: &[&str], id: egui::Id) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(value.clone())
        .show_ui(ui, |ui| {
            for choice in choices {
                ui.selectable_value(value, (*choice).to_owned(), *choice);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind the form offers is a fresh test of that kind.
    #[test]
    fn every_kind_is_its_own() {
        for kind in KINDS.iter().chain(&["stance"]) {
            assert_eq!(kind_of(&fresh(kind)), *kind);
        }
    }

    /// A group is its conditions and whether every one must hold.
    #[test]
    fn a_group_reads_back() {
        let made = group(vec![Condition::RtActive], false);
        let (conditions, every) = group_of(&made).expect("a group");
        assert_eq!((conditions.len(), every), (1, false));
    }
}
