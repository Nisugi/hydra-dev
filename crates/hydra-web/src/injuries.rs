//! The injuries on the page: the window's doll, its body drawn plainly with
//! a dot on each hurt part ([`hydra_ui::injuries`]). The body is sent once,
//! when a character is shown; what each part shows comes with the view.

use hydra_model::GameState;
use hydra_ui::injuries::{ASPECT, PARTS, Shape, level_token, said, shown};
use serde::Serialize;

/// The doll's body: each part, where its dot sits and its shape, in
/// fractions of the doll's box; sizes in fractions of its height.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DollOut {
    /// The box's width to its height.
    pub aspect: f32,
    /// The parts, in drawing order.
    pub parts: Vec<PartOut>,
}

/// One of the doll's parts.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PartOut {
    /// The game's id for it.
    pub id: &'static str,
    /// What a player calls it.
    pub name: &'static str,
    /// Where its dot sits.
    pub anchor: (f32, f32),
    /// Its shape on the body.
    pub shape: ShapeOut,
}

/// A part's shape on the body.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShapeOut {
    /// A circle about `c`.
    Circle {
        /// The centre.
        c: (f32, f32),
        /// The radius.
        r: f32,
    },
    /// A block from `min` to `max`.
    Block {
        /// The top left corner.
        min: (f32, f32),
        /// The bottom right corner.
        max: (f32, f32),
    },
    /// A thick line from `a` to `b`.
    Line {
        /// One end.
        a: (f32, f32),
        /// The other end.
        b: (f32, f32),
        /// The width.
        w: f32,
    },
    /// A letter at `c`.
    Letter {
        /// The centre.
        c: (f32, f32),
        /// The letter.
        letter: &'static str,
    },
}

/// A part that shows a wound or a scar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InjuryOut {
    /// The part's id.
    pub id: &'static str,
    /// What a player calls it.
    pub name: &'static str,
    /// The theme colour it is drawn in, by name.
    pub token: &'static str,
    /// Its rank, 1 to 3.
    pub rank: u8,
    /// What is said of it: `minor wound`, `severe scar`.
    pub said: &'static str,
}

/// The doll's body.
#[must_use]
pub fn doll() -> DollOut {
    DollOut {
        aspect: ASPECT,
        parts: PARTS
            .iter()
            .map(|part| PartOut {
                id: part.id,
                name: part.name,
                anchor: part.anchor,
                shape: match part.shape {
                    Shape::Circle { c, r } => ShapeOut::Circle { c, r },
                    Shape::Block { min, max } => ShapeOut::Block { min, max },
                    Shape::Line { a, b, w } => ShapeOut::Line { a, b, w },
                    Shape::Letter { c, letter } => ShapeOut::Letter { c, letter },
                },
            })
            .collect(),
    }
}

/// Each part of `state`'s that shows a wound or a scar, in the doll's
/// order.
#[must_use]
pub fn injuries(state: &GameState) -> Vec<InjuryOut> {
    let injuries = &state.character.injuries;
    PARTS
        .iter()
        .filter_map(|part| {
            let shows = shown(injuries, part)?;
            Some(InjuryOut {
                id: part.id,
                name: part.name,
                token: level_token(shows.level()).name(),
                rank: shows.rank(),
                said: said(Some(shows)),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use hydra_model::Injury;

    use super::*;

    /// A foot's wound shows on its leg, a wound over a scar; the whole body
    /// has every part.
    #[test]
    fn a_hurt_part_says_what_it_shows() {
        let mut state = GameState::default();
        for (id, wound, scar) in [("leftFoot", 2, 0), ("head", 0, 3)] {
            state
                .character
                .injuries
                .insert(id.to_owned(), Injury { wound, scar });
        }
        let out = injuries(&state);
        let said: Vec<(&str, &str)> = out.iter().map(|part| (part.id, part.said)).collect();
        assert_eq!(said, [("head", "severe scar"), ("leftLeg", "wound")]);
        assert_eq!(out[1].token, "wound2");
        assert_eq!(doll().parts.len(), 14);
    }
}
