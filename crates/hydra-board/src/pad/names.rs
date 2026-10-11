//! The controller's buttons by name, and a bind's key: the modifiers held,
//! then the button pressed, `l2+r1+dpad_down`.

/// Every button that can be bound, in the order a key writes its modifiers.
pub const BUTTONS: [&str; 17] = [
    "south",
    "east",
    "north",
    "west",
    "dpad_up",
    "dpad_down",
    "dpad_left",
    "dpad_right",
    "l1",
    "r1",
    "l2",
    "r2",
    "l3",
    "r3",
    "select",
    "start",
    "guide",
];

/// Where `name` comes among the modifiers: by [`BUTTONS`], one not there
/// after them all.
fn rank(name: &str) -> usize {
    BUTTONS
        .iter()
        .position(|button| *button == name)
        .unwrap_or(BUTTONS.len())
}

/// A bind's key: the modifiers held, in [`BUTTONS`]' order and each once,
/// and the button pressed. Written `l2+south`, or the button alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindKey {
    /// The modifiers held, in [`BUTTONS`]' order.
    pub mods: Vec<String>,
    /// The button pressed.
    pub button: String,
}

impl BindKey {
    /// `button` pressed with `mods` held, the button itself not among them.
    pub fn new(button: &str, mods: impl IntoIterator<Item = String>) -> Self {
        let mut mods: Vec<String> = mods.into_iter().filter(|held| held != button).collect();
        mods.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.cmp(b)));
        mods.dedup();
        Self {
            mods,
            button: button.to_owned(),
        }
    }

    /// The key `written`: the last of its `+` pieces the button, the rest
    /// the modifiers, in any order. None for an empty one.
    pub fn parse(written: &str) -> Option<Self> {
        let mut parts: Vec<&str> = written
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        let button = parts.pop()?;
        Some(Self::new(button, parts.into_iter().map(str::to_owned)))
    }

    /// As written: the modifiers in order, then the button.
    #[must_use]
    pub fn canonical(&self) -> String {
        if self.mods.is_empty() {
            self.button.clone()
        } else {
            format!("{}+{}", self.mods.join("+"), self.button)
        }
    }

    /// Whether every button it names is one of [`BUTTONS`].
    #[must_use]
    pub fn known(&self) -> bool {
        std::iter::once(&self.button)
            .chain(&self.mods)
            .all(|name| BUTTONS.contains(&name.as_str()))
    }
}
