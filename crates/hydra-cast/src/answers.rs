//! What the game says to a cast, as each step needs to know it: in the
//! words of the game's own replies to a prepare, a cast, a release and a
//! stance change.

/// One reply that matters to a cast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The spell is prepared: `Your spell is ready.`
    Ready,
    /// Another spell is prepared and must be released first.
    AlreadyPrepared,
    /// The cast went off: `Cast Roundtime 3 Seconds.`
    Cast,
    /// Not yet: `...wait 2 seconds.`, `Wait 1 sec.`: seconds to wait, then
    /// the same again.
    Wait(u32),
    /// An incant is still being prepared: `[Spell preparation time: 2
    /// seconds]`: seconds to wait, then the same again.
    Preparing(u32),
    /// The spell cannot be channeled or evoked: cast it plainly.
    NoSuchVerb,
    /// Nothing to cast at: the prepared spell is released.
    NoTarget,
    /// Not here: the prepared spell is released.
    NotHere,
    /// Held fast: `You don't seem to be able to move to do that.`
    Held,
    /// Free again: `You regain control of your senses!`
    Freed,
    /// The prepared spell was let go, or there was none.
    Released,
    /// The stance changed, or was set by the game.
    Stance,
    /// The cast or the prepare failed: the game's words.
    Failed(String),
}

/// What `line`, a whole line of the game's, says to a cast; `None` when it
/// says nothing to it.
#[must_use]
pub fn answer(line: &str) -> Option<Answer> {
    let line = line.trim();
    if let Some(seconds) = wait(line) {
        return Some(Answer::Wait(seconds));
    }
    if let Some(seconds) = preparing(line) {
        return Some(Answer::Preparing(seconds));
    }
    if line.starts_with("Your spell is ready.") || line.starts_with("Your spellsong is ready.") {
        return Some(Answer::Ready);
    }
    if line.starts_with("You already have a spell readied!") {
        return Some(Answer::AlreadyPrepared);
    }
    if roundtime(line) {
        return Some(Answer::Cast);
    }
    if line.contains("You can only evoke certain spells.")
        || line.contains("You can only channel certain spells for extra power.")
    {
        return Some(Answer::NoSuchVerb);
    }
    if matches!(
        line,
        "Cast at what?"
            | "Channel at what?"
            | "Evoke at what?"
            | "You do not currently have a target."
    ) {
        return Some(Answer::NoTarget);
    }
    if line.starts_with("Be at peace my child")
        || line.contains("Spells of War cannot be cast")
        || line == "Provoking a GameMaster is not such a good idea."
    {
        return Some(Answer::NotHere);
    }
    if line == "You don't seem to be able to move to do that." {
        return Some(Answer::Held);
    }
    if line == "You regain control of your senses!" {
        return Some(Answer::Freed);
    }
    if line == "You feel the magic of your spell rush away from you."
        || line == "You don't have a prepared spell to release!"
    {
        return Some(Answer::Released);
    }
    if stance(line) {
        return Some(Answer::Stance);
    }
    FAILED
        .iter()
        .any(|failed| failed(line))
        .then(|| Answer::Failed(line.to_owned()))
}

/// The game's refusals of a prepare or a cast.
const FAILED: &[fn(&str) -> bool] = &[
    |line| line == "You can't think clearly enough to prepare a spell!",
    |line| {
        line.starts_with("You are concentrating too intently")
            && line.ends_with("to prepare a spell.")
    },
    |line| line.starts_with("You are too injured to make that dextrous of a movement"),
    |line| line.starts_with("The searing pain in your throat makes that impossible"),
    |line| line.starts_with("But you don't have any mana!"),
    |line| line == "You can't make that dextrous of a move!",
    |line| {
        line.starts_with("As you begin to prepare the spell the wind blows small objects at you")
    },
    |line| line == "You do not know that spell!",
    |line| line == "All you manage to do is cough up some blood.",
    |line| line.starts_with("The incantations of countless spells swirl through your mind"),
    |line| line == "You don't have a spell prepared!",
    |line| {
        line.contains("keeps the spell from working.")
            || line.contains("keep the spell from working.")
    },
    |line| {
        line.starts_with(
            "As you focus on your magic, your vision swims with a swirling haze of crimson.",
        )
    },
    |line| line == "Your magic fizzles ineffectually.",
    |line| line == "And give yourself away!  Never!",
    |line| line == "You are unable to do that right now.",
    |line| line == "You are unable to drain it!",
    |line| line.ends_with("leaving you casting at nothing but thin air!"),
    |line| line.contains("That is not something you can prepare."),
    |line| line.starts_with("[Spell Hindrance for"),
];

/// `Cast Roundtime 3 Seconds.`, `Sing Roundtime 1 Second.`
fn roundtime(line: &str) -> bool {
    let Some(rest) = line
        .strip_prefix("Cast Roundtime ")
        .or_else(|| line.strip_prefix("Sing Roundtime "))
    else {
        return false;
    };
    let (seconds, word) = rest.split_once(' ').unwrap_or((rest, ""));
    seconds.parse::<u32>().is_ok() && matches!(word, "Seconds." | "Second.")
}

/// The seconds of `...wait 2 seconds.`, `Wait 1 sec.` and the like.
fn wait(line: &str) -> Option<u32> {
    let rest = line
        .strip_prefix("...wait ")
        .or_else(|| line.strip_prefix("Wait "))?;
    let (seconds, word) = rest.split_once(' ')?;
    let seconds = seconds.parse::<u32>().ok()?;
    matches!(
        word.to_ascii_lowercase().as_str(),
        "sec." | "secs." | "second." | "seconds."
    )
    .then_some(seconds)
}

/// The seconds of `[Spell preparation time: 2 seconds]`.
fn preparing(line: &str) -> Option<u32> {
    let rest = line.strip_prefix("[Spell preparation time: ")?;
    let (seconds, word) = rest.split_once(' ')?;
    let seconds = seconds.parse::<u32>().ok()?;
    matches!(word, "seconds]" | "second]").then_some(seconds)
}

/// `You are now in an offensive stance.`, or the game setting it during a
/// cast.
fn stance(line: &str) -> bool {
    (line.starts_with("You are now in a") && line.ends_with(" stance."))
        || line.starts_with("Cast Roundtime in effect:  Setting stance to ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_reply_is_read() {
        assert_eq!(answer("Your spell is ready."), Some(Answer::Ready));
        assert_eq!(
            answer(
                "You already have a spell readied!  You must RELEASE it if you wish to prepare another!"
            ),
            Some(Answer::AlreadyPrepared)
        );
        assert_eq!(answer("Cast Roundtime 3 Seconds."), Some(Answer::Cast));
        assert_eq!(answer("Sing Roundtime 1 Second."), Some(Answer::Cast));
        assert_eq!(answer("...wait 2 seconds."), Some(Answer::Wait(2)));
        assert_eq!(answer("Wait 1 sec."), Some(Answer::Wait(1)));
        assert_eq!(
            answer("[Spell preparation time: 2 seconds]"),
            Some(Answer::Preparing(2))
        );
        assert_eq!(
            answer("You can only channel certain spells for extra power."),
            Some(Answer::NoSuchVerb)
        );
        assert_eq!(answer("Cast at what?"), Some(Answer::NoTarget));
        assert_eq!(
            answer("You do not currently have a target."),
            Some(Answer::NoTarget)
        );
        assert_eq!(
            answer("Be at peace my child, there is no need for spells of war in here."),
            Some(Answer::NotHere)
        );
        assert_eq!(
            answer("You don't seem to be able to move to do that."),
            Some(Answer::Held)
        );
        assert_eq!(
            answer("You regain control of your senses!"),
            Some(Answer::Freed)
        );
        assert_eq!(
            answer("You feel the magic of your spell rush away from you."),
            Some(Answer::Released)
        );
        assert_eq!(
            answer("You are now in an offensive stance."),
            Some(Answer::Stance)
        );
        assert_eq!(
            answer("Cast Roundtime in effect:  Setting stance to guarded."),
            Some(Answer::Stance)
        );
        assert_eq!(
            answer("Your magic fizzles ineffectually."),
            Some(Answer::Failed(
                "Your magic fizzles ineffectually.".to_owned()
            ))
        );
        assert!(matches!(
            answer("But you don't have any mana!."),
            Some(Answer::Failed(_))
        ));
        assert_eq!(answer("A kobold snarls at you!"), None);
        assert_eq!(answer("Roundtime: 3 sec."), None, "not a cast's");
    }
}
