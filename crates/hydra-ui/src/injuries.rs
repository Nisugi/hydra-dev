//! The injury doll, whatever draws it: the body's fourteen parts, where
//! each sits and its shape on a body drawn plainly, what a part shows (a
//! wound over a scar, a foot folded into its leg), and what is said of it.

use std::collections::BTreeMap;

use hydra_model::Injury;

use crate::theme::Token;

/// What a part shows: its wound, else its scar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// A wound of this rank.
    Wound(u8),
    /// A scar of this rank, with no wound over it.
    Scar(u8),
}

impl Shown {
    /// Its level in the palette: 1-3 a wound, 4-6 a scar.
    #[must_use]
    pub const fn level(self) -> usize {
        match self {
            Self::Wound(rank) => rank as usize,
            Self::Scar(rank) => rank as usize + 3,
        }
    }

    /// Its rank.
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Wound(rank) | Self::Scar(rank) => rank,
        }
    }
}

/// The palette's tokens by level: whole, three wounds, three scars (brown
/// to red and light to dark grey before a theme).
pub const LEVELS: [Token; 7] = [
    Token::Unhurt,
    Token::Wound1,
    Token::Wound2,
    Token::Wound3,
    Token::Scar1,
    Token::Scar2,
    Token::Scar3,
];

/// The token of `level`, 0 whole, 1 to 3 a wound, 4 to 6 a scar.
#[must_use]
pub const fn level_token(level: usize) -> Token {
    LEVELS[if level < LEVELS.len() {
        level
    } else {
        LEVELS.len() - 1
    }]
}

/// A part's shape on the body, in fractions of the doll's rect; sizes in
/// fractions of its height.
#[derive(Clone, Copy)]
pub enum Shape {
    /// A circle.
    Circle {
        /// The centre.
        c: (f32, f32),
        /// The radius.
        r: f32,
    },
    /// A block.
    Block {
        /// The top left corner.
        min: (f32, f32),
        /// The bottom right corner.
        max: (f32, f32),
    },
    /// A thick line.
    Line {
        /// One end.
        a: (f32, f32),
        /// The other end.
        b: (f32, f32),
        /// The width.
        w: f32,
    },
    /// A letter.
    Letter {
        /// The centre.
        c: (f32, f32),
        /// The letter.
        letter: &'static str,
    },
}

/// One of the doll's fourteen parts: the game's id, the feet folded into it,
/// what a player calls it, where its dot sits, and its shape on the body.
pub struct Part {
    /// The injury window's id.
    pub id: &'static str,
    /// A part folded into this one.
    pub folds: Option<&'static str>,
    /// What a player calls it.
    pub name: &'static str,
    /// Where its dot sits, as fractions of the picture.
    pub anchor: (f32, f32),
    /// Its shape on the body.
    pub shape: Shape,
}

/// The parts, in drawing order: head before the eyes, so the eyes draw
/// over it.
pub const PARTS: [Part; 14] = [
    part(
        "head",
        "head",
        (0.50, 0.09),
        Shape::Circle {
            c: (0.50, 0.105),
            r: 0.085,
        },
    ),
    part(
        "leftEye",
        "left eye",
        (0.44, 0.06),
        Shape::Circle {
            c: (0.465, 0.09),
            r: 0.018,
        },
    ),
    part(
        "rightEye",
        "right eye",
        (0.56, 0.06),
        Shape::Circle {
            c: (0.535, 0.09),
            r: 0.018,
        },
    ),
    part(
        "neck",
        "neck",
        (0.50, 0.20),
        Shape::Block {
            min: (0.465, 0.19),
            max: (0.535, 0.235),
        },
    ),
    part(
        "chest",
        "chest",
        (0.50, 0.30),
        Shape::Block {
            min: (0.38, 0.235),
            max: (0.62, 0.41),
        },
    ),
    part(
        "abdomen",
        "abdomen",
        (0.50, 0.45),
        Shape::Block {
            min: (0.395, 0.41),
            max: (0.605, 0.525),
        },
    ),
    part(
        "back",
        "back",
        (0.12, 0.92),
        Shape::Letter {
            c: (0.12, 0.93),
            letter: "B",
        },
    ),
    part(
        "leftArm",
        "left arm",
        (0.31, 0.36),
        Shape::Line {
            a: (0.365, 0.26),
            b: (0.265, 0.47),
            w: 0.045,
        },
    ),
    part(
        "rightArm",
        "right arm",
        (0.69, 0.36),
        Shape::Line {
            a: (0.635, 0.26),
            b: (0.735, 0.47),
            w: 0.045,
        },
    ),
    part(
        "leftHand",
        "left hand",
        (0.25, 0.53),
        Shape::Circle {
            c: (0.25, 0.515),
            r: 0.033,
        },
    ),
    part(
        "rightHand",
        "right hand",
        (0.75, 0.53),
        Shape::Circle {
            c: (0.75, 0.515),
            r: 0.033,
        },
    ),
    Part {
        folds: Some("leftFoot"),
        ..part(
            "leftLeg",
            "left leg",
            (0.42, 0.75),
            Shape::Line {
                a: (0.44, 0.53),
                b: (0.41, 0.90),
                w: 0.055,
            },
        )
    },
    Part {
        folds: Some("rightFoot"),
        ..part(
            "rightLeg",
            "right leg",
            (0.58, 0.75),
            Shape::Line {
                a: (0.56, 0.53),
                b: (0.59, 0.90),
                w: 0.055,
            },
        )
    },
    part(
        "nsys",
        "nervous system",
        (0.88, 0.92),
        Shape::Letter {
            c: (0.88, 0.93),
            letter: "N",
        },
    ),
];

const fn part(id: &'static str, name: &'static str, anchor: (f32, f32), shape: Shape) -> Part {
    Part {
        id,
        folds: None,
        name,
        anchor,
        shape,
    }
}

/// What `part` shows among `injuries`: a folded foot counting as its leg,
/// the worse of the two on each track.
#[must_use]
pub fn shown(injuries: &BTreeMap<String, Injury>, part: &Part) -> Option<Shown> {
    let of = |id: Option<&str>| {
        id.and_then(|id| injuries.get(id))
            .copied()
            .unwrap_or_default()
    };
    let (own, folded) = (of(Some(part.id)), of(part.folds));
    let (wound, scar) = (own.wound.max(folded.wound), own.scar.max(folded.scar));
    if wound > 0 {
        Some(Shown::Wound(wound))
    } else if scar > 0 {
        Some(Shown::Scar(scar))
    } else {
        None
    }
}

/// The body's width to its height.
pub const ASPECT: f32 = 0.75;

/// A rank as its numeral, with no allocation.
#[must_use]
pub const fn rank_text(rank: u8) -> &'static str {
    match rank {
        1 => "1",
        2 => "2",
        _ => "3",
    }
}

/// What a tooltip, and the Text style, say of a part.
#[must_use]
pub const fn said(shows: Option<Shown>) -> &'static str {
    match shows {
        None => "whole",
        Some(Shown::Wound(1)) => "minor wound",
        Some(Shown::Wound(2)) => "wound",
        Some(Shown::Wound(_)) => "severe wound",
        Some(Shown::Scar(1)) => "minor scar",
        Some(Shown::Scar(2)) => "scar",
        Some(Shown::Scar(_)) => "severe scar",
    }
}
