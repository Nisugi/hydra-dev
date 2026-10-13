//! The kinds of trigger *New* offers: each a new form made ready for it,
//! the section it needs open and what it looks for hinted with an example.

use hydra_ui::condition::{Cmp, Condition, VitalKind, VitalUnit};
use hydra_ui::highlight::Rule;

use super::{Draft, Says, Section};

/// A kind of trigger, as *New* offers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A name or words painted in a colour of their own.
    Colour,
    /// Lines hidden.
    Hide,
    /// A banner, a sound or a notification when the game says something.
    Alert,
    /// A command sent in answer.
    Send,
    /// A countdown from one message to another.
    Timer,
    /// A flag for other triggers, or a custom status.
    Mark,
    /// No words: the character's state alone.
    Watch,
    /// An empty trigger.
    #[default]
    Anything,
}

impl Kind {
    /// Every kind, in the order *New* lists them.
    pub(crate) const ALL: [Self; 8] = [
        Self::Colour,
        Self::Hide,
        Self::Alert,
        Self::Send,
        Self::Timer,
        Self::Mark,
        Self::Watch,
        Self::Anything,
    ];

    /// What *New* calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Colour => "Colour words",
            Self::Hide => "Hide lines",
            Self::Alert => "Alert me",
            Self::Send => "Send a command",
            Self::Timer => "Start a timer",
            Self::Mark => "Mark a flag or status",
            Self::Watch => "Watch my character",
            Self::Anything => "Anything",
        }
    }

    /// What it is for, beside its name.
    pub(crate) const fn about(self) -> &'static str {
        match self {
            Self::Colour => "a name or words in a colour of their own",
            Self::Hide => "lines you never want to see",
            Self::Alert => "a banner, a sound or a notification when the game says something",
            Self::Send => "answer the game: stand when you are knocked down",
            Self::Timer => "count down from a spell's up message to its down message",
            Self::Mark => "remember something for other triggers, or light a status",
            Self::Watch => {
                "no words: act when your character comes to be so, like health under half"
            }
            Self::Anything => "an empty trigger, every part yours to fill",
        }
    }

    /// The section it opens besides Find it, whether or not it holds
    /// anything yet.
    pub(super) const fn section(self) -> Option<Section> {
        match self {
            Self::Colour | Self::Hide => Some(Section::Show),
            Self::Alert | Self::Watch => Some(Section::Tell),
            Self::Send | Self::Timer | Self::Mark => Some(Section::Act),
            Self::Anything => None,
        }
    }

    /// What the words to look for hint: an example of its kind, or of a
    /// pattern when one is chosen.
    pub(super) const fn hint(self, regex: bool) -> &'static str {
        if regex {
            return r"a pattern: (\w+) attacks you";
        }
        match self {
            Self::Colour => "a name, or several: Nisugi | Ashryn",
            Self::Hide => "words of the lines to hide: [LNet]",
            Self::Alert => "words that need you, such as your name",
            Self::Send => "the words it answers: knocked to the ground",
            Self::Timer => "the words that start it: a spell's up message",
            Self::Mark => "the words that set it: You are poisoned",
            Self::Watch => "nothing: its condition alone, under When",
            Self::Anything => "words to look for: Nisugi | Ashryn",
        }
    }
}

impl Draft {
    /// A new trigger of `kind`, ready for it: Colour words with a colour
    /// on, Hide lines hiding, Alert me raising a banner of the line, Watch
    /// my character an example to change, health under half saying so in a
    /// banner. Its sections open afresh as it is first drawn.
    pub(crate) fn new(kind: Kind) -> Self {
        let mut draft = Self::of("", &Rule::default());
        draft.kind = kind;
        draft.fresh = true;
        match kind {
            Kind::Colour => draft.color = Some([0xff, 0xcc, 0x33]),
            Kind::Hide => draft.squelch = true,
            Kind::Alert => draft.alert = (Says::Line, String::new()),
            Kind::Watch => {
                draft.when = Some(Condition::Vital {
                    vital: VitalKind::Health,
                    cmp: Cmp::Lt,
                    value: 50,
                    unit: VitalUnit::Percent,
                });
                draft.alert = (Says::Words, "Health is low".to_owned());
            }
            Kind::Send | Kind::Timer | Kind::Mark | Kind::Anything => {}
        }
        draft
    }
}
