//! The catalog's kinds are `hydra_ui::widget`'s, with no toolkit in them;
//! here, how a kind that is one bar draws it unless the player picks
//! otherwise.

pub(crate) use hydra_ui::widget::{CardPart, Group, PANEL_STREAMS, Widget};

/// A widget's bar as the window draws it.
pub(crate) trait BarLook {
    /// How it draws its bar unless the player picks otherwise, when it is
    /// one bar: a vital says its label, numbers and percent; the pulse its
    /// words. `None` for a widget that is not a bar.
    fn bar_look(&self) -> Option<crate::bar::Look>;
}

impl BarLook for Widget {
    fn bar_look(&self) -> Option<crate::bar::Look> {
        use crate::bar::{Fills, Look, Place, Says, Threshold};
        let vital = Says {
            label: true,
            numbers: true,
            percent: true,
            words: false,
        };
        let worded = Says {
            label: true,
            numbers: false,
            percent: true,
            words: true,
        };
        let says = match self {
            // A clock says its label and its seconds of what it was set
            // for, `RT 3/5`, as a vital says its current/max.
            Widget::Health
            | Widget::Mana
            | Widget::Stamina
            | Widget::Spirit
            | Widget::FieldExperience
            | Widget::BloodPoints
            | Widget::Roundtime
            | Widget::CastTime
            | Widget::Stun => vital,
            // The game words these: the label, its word and the percent.
            Widget::Stance | Widget::Encumbrance | Widget::Mind | Widget::NextLevel => worded,
            Widget::Pulse => Says {
                label: true,
                numbers: false,
                percent: false,
                words: false,
            },
            // The stack says nothing inside: its page's rows for words are
            // not drawn.
            Widget::Vitals => Says {
                label: false,
                numbers: false,
                percent: false,
                words: false,
            },
            _ => return None,
        };
        Some(Look {
            // The stack's rings take its look: fills and tracks of a ring.
            fills: if *self == Widget::Vitals {
                Fills::Ring
            } else {
                Fills::Right
            },
            place: Place::Inside,
            says,
            color: None,
            overlay: None,
            background: None,
            track: crate::bar::Track::default(),
            fill_image: None,
            ring: Look::RING,
            // The three clocks are a clock, as they always were, until the
            // page asks for the bar.
            clock: matches!(self, Widget::Roundtime | Widget::CastTime | Widget::Stun),
            text_color: None,
            outline_color: None,
            outline: Look::OUTLINE,
            second_emblem: false,
            stat: None,
            // Encumbrance grades itself: green to 20, yellow to 40, red
            // from 41. No other bar has thresholds unless the player sets
            // them.
            thresholds: if *self == Widget::Encumbrance {
                vec![
                    Threshold {
                        from: 0,
                        color: [0x40, 0xa0, 0x40],
                    },
                    Threshold {
                        from: 21,
                        color: [0xd0, 0xb0, 0x00],
                    },
                    Threshold {
                        from: 41,
                        color: [0xc0, 0x30, 0x30],
                    },
                ]
            } else {
                Vec::new()
            },
        })
    }
}
