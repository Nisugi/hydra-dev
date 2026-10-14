use super::super::Say;
use super::*;

fn rule(text: &str) -> Rule {
    Rule {
        text: Some(text.to_owned()),
        ..Rule::default()
    }
}

fn file(rules: Vec<(&str, Rule)>) -> HighlightFile {
    HighlightFile {
        categories: std::collections::BTreeMap::new(),
        rules: rules
            .into_iter()
            .map(|(name, rule)| (name.to_owned(), rule))
            .collect(),
    }
}

fn matcher(rules: Vec<(&str, Rule)>) -> Matcher {
    let (matcher, problems) = Matcher::new(&file(rules), "GS3:Ashryn");
    assert!(problems.is_empty(), "{problems:?}");
    matcher
}

/// The line as text and colour, a piece each.
fn pieces(runs: &[StyledRun]) -> Vec<(String, Option<String>, Option<String>)> {
    runs.iter()
        .map(|run| (run.text.clone(), run.color.clone(), run.background.clone()))
        .collect()
}

fn piece(
    text: &str,
    color: Option<&str>,
    background: Option<&str>,
) -> (String, Option<String>, Option<String>) {
    (
        text.to_owned(),
        color.map(str::to_owned),
        background.map(str::to_owned),
    )
}

#[test]
fn words_are_painted_where_they_are_found_in_any_case() {
    let matcher = matcher(vec![(
        "friend",
        Rule {
            color: Some("#ECC013".to_owned()),
            background: Some("#311c1c".to_owned()),
            ..rule("nisugi")
        },
    )]);
    let line = [
        StyledRun::plain("Nisugi waves. "),
        StyledRun {
            preset: Some("speech".to_owned()),
            ..StyledRun::plain("Hi NISUGI!")
        },
    ];
    let response = matcher.respond(&line);
    assert_eq!(
        pieces(&response.runs),
        [
            piece("Nisugi", Some("#ecc013"), Some("#311c1c")),
            piece(" waves. ", None, None),
            piece("Hi ", None, None),
            piece("NISUGI", Some("#ecc013"), Some("#311c1c")),
            piece("!", None, None),
        ]
    );
    assert_eq!(
        response.runs[3].preset.as_deref(),
        Some("speech"),
        "its own kept"
    );
    assert!(!response.squelched && response.fired.is_empty());
}

#[test]
fn case_and_whole_words_are_kept_to_when_asked() {
    let matcher = matcher(vec![
        (
            "a",
            Rule {
                color: Some("#ff0000".to_owned()),
                case_sensitive: true,
                whole_word: true,
                ..rule("Ash")
            },
        ),
        (
            "b",
            Rule {
                color: Some("#00ff00".to_owned()),
                whole_word: true,
                ..rule("[LNet]")
            },
        ),
    ]);
    let painted = |text: &str| {
        pieces(&matcher.respond(&[StyledRun::plain(text)]).runs)
            .into_iter()
            .filter(|(_, color, _)| color.is_some())
            .map(|(text, ..)| text)
            .collect::<Vec<_>>()
    };
    assert_eq!(painted("Ash, Ashryn and ash."), ["Ash"]);
    assert_eq!(
        painted("[LNet]-[Help:Ashryn]"),
        ["[LNet]"],
        "no boundary at a bracket"
    );
}

#[test]
fn the_words_found_keep_their_paint_over_a_whole_lines() {
    let matcher = matcher(vec![
        (
            "channel",
            Rule {
                color: Some("#ff8000".to_owned()),
                line: true,
                ..rule("[LNet]")
            },
        ),
        (
            "name",
            Rule {
                color: Some("#ecc013".to_owned()),
                ..rule("Nisugi")
            },
        ),
    ]);
    let response = matcher.respond(&[StyledRun::plain("[LNet]-Nisugi: hi")]);
    assert_eq!(
        pieces(&response.runs),
        [
            piece("[LNet]-", Some("#ff8000"), None),
            piece("Nisugi", Some("#ecc013"), None),
            piece(": hi", Some("#ff8000"), None),
        ]
    );
}

#[test]
fn the_first_in_order_keeps_the_letters_two_paint() {
    let matcher = matcher(vec![
        (
            "b",
            Rule {
                color: Some("#00ff00".to_owned()),
                ..rule("kobold")
            },
        ),
        (
            "a",
            Rule {
                color: Some("#ff0000".to_owned()),
                ..rule("bold")
            },
        ),
    ]);
    let response = matcher.respond(&[StyledRun::plain("a kobold")]);
    assert_eq!(
        pieces(&response.runs),
        [
            piece("a ", None, None),
            piece("ko", Some("#00ff00"), None),
            piece("bold", Some("#ff0000"), None),
        ],
        "a before b, by name"
    );
}

#[test]
fn a_hidden_line_still_calls_and_what_is_off_or_not_its_is_not_built() {
    let mut rules = file(vec![
        (
            "erratic",
            Rule {
                squelch: true,
                category: "Wrayth ignores".to_owned(),
                ..rule("moving too erratically")
            },
        ),
        (
            "alarm",
            Rule {
                sound: Some("ding.wav".to_owned()),
                alert: Some(Say::Line(true)),
                notify: Some(Say::Words("look!".to_owned())),
                ..rule("erratically")
            },
        ),
        (
            "theirs",
            Rule {
                characters: vec!["Dicate".to_owned()],
                squelch: true,
                ..rule("kobold")
            },
        ),
        (
            "mine",
            Rule {
                characters: vec!["gs3:ashryn".to_owned()],
                color: Some("#ffffff".to_owned()),
                ..rule("kobold")
            },
        ),
    ]);
    let (matcher, _) = Matcher::new(&rules, "GS3:Ashryn");
    let response = matcher.respond(&[StyledRun::plain(
        "The kobold is moving too erratically for that.",
    )]);
    assert!(response.squelched);
    assert_eq!(
        response.fired,
        [Fired {
            name: "alarm".to_owned(),
            sound: Some("ding.wav".to_owned()),
            volume: None,
            alert: Some("The kobold is moving too erratically for that.".to_owned()),
            notify: Some("look!".to_owned()),
            speak: None,
            rumble: None,
            picture: None,
            cooldown: Duration::from_secs(3),
            timer: None,
            flag: None,
            status: None,
            send: Vec::new(),
        }]
    );
    assert_eq!(
        response.runs[1].color.as_deref(),
        Some("#ffffff"),
        "its own"
    );
    rules.categories.insert("Wrayth ignores".to_owned(), false);
    let (matcher, _) = Matcher::new(&rules, "GS3:Ashryn");
    assert!(
        !matcher
            .respond(&[StyledRun::plain("moving too erratically")])
            .squelched
    );
}

#[test]
fn a_highlight_that_cannot_be_built_is_said_and_left_out() {
    let (matcher, problems) = Matcher::new(
        &file(vec![
            (
                "bad pattern",
                Rule {
                    regex: Some("(".to_owned()),
                    ..Rule::default()
                },
            ),
            (
                "both",
                Rule {
                    regex: Some("a".to_owned()),
                    ..rule("a")
                },
            ),
            ("nothing", Rule::default()),
            (
                "bad colour",
                Rule {
                    color: Some("orange".to_owned()),
                    ..rule("a")
                },
            ),
            (
                "a path",
                Rule {
                    sound: Some(r"\\host\share\ding.wav".to_owned()),
                    ..rule("a")
                },
            ),
            (
                "fine",
                Rule {
                    regex: Some(r"^\[(LNet|Help)\]".to_owned()),
                    ..Rule::default()
                },
            ),
        ]),
        "GS3:Ashryn",
    );
    assert_eq!(problems.len(), 5, "{problems:?}");
    assert!(!matcher.is_empty(), "the fine one");
    let response = matcher.respond(&[StyledRun::plain("é ü")]);
    assert_eq!(
        pieces(&response.runs),
        [piece("é ü", None, None)],
        "nothing to paint"
    );
}

/// What `rule` calls for on `line`: the timer, if it starts or ends one.
fn timed(rule: Rule, line: &str) -> Option<Timing> {
    matcher(vec![("t", rule)])
        .respond(&[StyledRun::plain(line)])
        .fired
        .into_iter()
        .find_map(|fired| fired.timer)
}

/// A timer as a spell has one: its up message starts it for its default
/// duration, or for the number the up message caught, times what it says;
/// its down message ends it.
#[test]
fn a_timers_up_message_starts_it_and_its_down_message_ends_it() {
    let cata = Rule {
        timer: Some("cata".to_owned()),
        seconds: Some(300),
        down: Some("The dark cataclysm fades".to_owned()),
        ..rule("You feel the dark cataclysm")
    };
    let started = |seconds| {
        Some(Timing {
            name: "cata".to_owned(),
            seconds: Some(seconds),
            list: hydra_model::state::custom_timers::List::Custom,
        })
    };
    assert_eq!(
        timed(cata.clone(), "You feel the dark cataclysm take hold."),
        started(300)
    );
    assert_eq!(
        timed(cata.clone(), "The dark cataclysm fades from you."),
        Some(Timing {
            name: "cata".to_owned(),
            seconds: None,
            list: hydra_model::state::custom_timers::List::Custom,
        }),
        "down"
    );
    assert_eq!(timed(cata.clone(), "You feel fine."), None);
    assert_eq!(
        matcher(vec![("t", cata)]).timer_default("CATA"),
        Some((300, hydra_model::state::custom_timers::List::Custom)),
        "its default, for .timer cata"
    );

    let stun = Rule {
        regex: Some(r"stunned(?: for (\d+) rounds)?".to_owned()),
        text: None,
        timer: Some("stun".to_owned()),
        seconds: Some(10),
        caught: Some("$1".to_owned()),
        times: Some(5),
        ..Rule::default()
    };
    assert_eq!(
        timed(stun.clone(), "You are stunned for 3 rounds!"),
        Some(Timing {
            name: "stun".to_owned(),
            seconds: Some(15),
            list: hydra_model::state::custom_timers::List::Custom,
        }),
        "the rounds it says"
    );
    assert_eq!(
        timed(stun, "You are stunned!"),
        Some(Timing {
            name: "stun".to_owned(),
            seconds: Some(10),
            list: hydra_model::state::custom_timers::List::Custom,
        }),
        "its default when it says none"
    );
}

/// A timer with no default duration, a group the pattern does not have,
/// or a timer's part with no timer to name is refused, and says why.
#[test]
fn a_timer_that_cannot_run_is_refused() {
    for (rule, why) in [
        (
            Rule {
                timer: Some("cata".to_owned()),
                ..rule("cataclysm")
            },
            "default duration",
        ),
        (
            Rule {
                regex: Some(r"stunned for (\d+)".to_owned()),
                text: None,
                timer: Some("stun".to_owned()),
                seconds: Some(10),
                caught: Some("$2".to_owned()),
                ..Rule::default()
            },
            "$2",
        ),
        (
            Rule {
                down: Some("fades".to_owned()),
                ..rule("cataclysm")
            },
            "no timer",
        ),
    ] {
        let Err(said) = Matcher::check_rule("t", &rule) else {
            panic!("{rule:?} was taken");
        };
        assert!(said.contains(why), "{said}");
    }
}

/// A highlight's timer shows in the list it names; a list it cannot name
/// is refused.
#[test]
fn a_highlights_timer_shows_in_its_list() {
    use hydra_model::state::custom_timers::List;
    let cata = Rule {
        timer: Some("cata".to_owned()),
        seconds: Some(300),
        list: Some("buff".to_owned()),
        ..rule("You feel the dark cataclysm")
    };
    assert_eq!(
        timed(cata.clone(), "You feel the dark cataclysm.").map(|timing| timing.list),
        Some(List::Buffs)
    );
    assert_eq!(
        matcher(vec![("t", cata)]).timer_default("cata"),
        Some((300, List::Buffs))
    );
    let odd = Rule {
        timer: Some("cata".to_owned()),
        seconds: Some(300),
        list: Some("sometimes".to_owned()),
        ..rule("cataclysm")
    };
    let Err(said) = Matcher::check_rule("t", &odd) else {
        panic!("taken");
    };
    assert!(said.contains("sometimes"), "{said}");
}

/// A highlight with only a rumble calls for it; `off` is none.
#[test]
fn a_rumble_alone_calls() {
    let rules = file(vec![
        (
            "knock",
            Rule {
                rumble: Some(" knock ".to_owned()),
                ..rule("knocks")
            },
        ),
        (
            "quiet",
            Rule {
                rumble: Some("off".to_owned()),
                ..rule("door")
            },
        ),
    ]);
    let (matcher, _) = Matcher::new(&rules, "GS3:Ashryn");
    let response = matcher.respond(&[StyledRun::plain("Someone knocks on the door.")]);
    let rumbles: Vec<Option<&str>> = response
        .fired
        .iter()
        .map(|fired| fired.rumble.as_deref())
        .collect();
    assert_eq!(rumbles, [Some("knock")]);
}

/// A highlight that only speaks calls for its words.
#[test]
fn a_speak_alone_calls() {
    let rules = file(vec![(
        "stunned",
        Rule {
            speak: Some(Say::Words("Stunned".to_owned())),
            ..rule("You are stunned")
        },
    )]);
    let (matcher, _) = Matcher::new(&rules, "GS3:Ashryn");
    let response = matcher.respond(&[StyledRun::plain("You are stunned for 3 rounds!")]);
    let spoken: Vec<Option<&str>> = response
        .fired
        .iter()
        .map(|fired| fired.speak.as_deref())
        .collect();
    assert_eq!(spoken, [Some("Stunned")]);
}

/// A highlight with `when` acts only where it holds; with no world, never.
#[test]
fn when_gates_a_highlight() {
    use crate::condition::{Condition, Flags, World};
    let rules = file(vec![(
        "kneeling",
        Rule {
            color: Some("#ff0000".to_owned()),
            sound: Some("ding.wav".to_owned()),
            when: Some(Condition::Indicator {
                id: "kneeling".to_owned(),
                active: true,
            }),
            ..rule("kobold")
        },
    )]);
    let (matcher, problems) = Matcher::new(&rules, "GS3:Ashryn");
    assert!(problems.is_empty(), "{problems:?}");
    let line = [StyledRun::plain("A kobold growls.")];
    let mut state = hydra_model::GameState::default();
    let flags = Flags::default();
    let acts = |state: &hydra_model::GameState| {
        let world = World {
            state,
            flags: &flags,
            statuses: &flags,
            unix: 0,
        };
        let response = matcher.respond_in(&line, Some(&world));
        let painted = response
            .runs
            .iter()
            .any(|run| run.color.as_deref() == Some("#ff0000"));
        assert_eq!(painted, !response.fired.is_empty());
        painted
    };
    assert!(matcher.respond(&line).fired.is_empty(), "no world");
    assert!(!acts(&state));
    state.status.set("kneeling", true);
    assert!(acts(&state));
}

/// A condition alone needs something to do, and no line to paint; it is
/// listed with whether it holds, and calls for its banner by its name.
#[test]
fn a_condition_alone_is_built_and_watched() {
    use crate::condition::{Condition, Flags, World};
    let stunned = || Condition::Indicator {
        id: "stunned".to_owned(),
        active: true,
    };
    let rules = file(vec![
        (
            "stunned!",
            Rule {
                when: Some(stunned()),
                alert: Some(Say::Line(true)),
                rearm: Some(5.0),
                ..Rule::default()
            },
        ),
        (
            "idle",
            Rule {
                when: Some(stunned()),
                ..Rule::default()
            },
        ),
        (
            "painted",
            Rule {
                when: Some(stunned()),
                color: Some("#ff0000".to_owned()),
                sound: Some("ding.wav".to_owned()),
                ..Rule::default()
            },
        ),
    ]);
    let (matcher, problems) = Matcher::new(&rules, "GS3:Ashryn");
    assert_eq!(problems.len(), 2, "{problems:?}");
    let mut state = hydra_model::GameState::default();
    state.status.set("stunned", true);
    let flags = Flags::default();
    let world = World {
        state: &state,
        flags: &flags,
        statuses: &flags,
        unix: 0,
    };
    let watched: Vec<(&str, bool, Duration)> = matcher.conditions(&world).collect();
    assert_eq!(watched, [("stunned!", true, Duration::from_secs(5))]);
    let fired = matcher.fired_alone("stunned!").expect("its call");
    assert_eq!(fired.alert.as_deref(), Some("stunned!"));
    assert!(
        matcher
            .respond_in(&[StyledRun::plain("anything")], Some(&world))
            .fired
            .is_empty(),
        "no line is its"
    );
}

/// A substitute writes the words found as its own, `$1` the pattern's
/// group, keeping the paint; one over an earlier one's words is left; one
/// naming a group the pattern has not is refused.
#[test]
fn a_substitute_writes_the_words_found() {
    let rules = file(vec![
        (
            "a growl",
            Rule {
                regex: Some(r"The (\w+) growls".to_owned()),
                substitute: Some("[$1 growls]".to_owned()),
                color: Some("#ff0000".to_owned()),
                ..Rule::default()
            },
        ),
        (
            "b kobold",
            Rule {
                substitute: Some("KOBOLD".to_owned()),
                ..rule("kobold")
            },
        ),
        (
            "c wrong",
            Rule {
                regex: Some("x".to_owned()),
                substitute: Some("$2".to_owned()),
                ..Rule::default()
            },
        ),
    ]);
    let (matcher, problems) = Matcher::new(&rules, "GS3:Ashryn");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("$2"));
    let response = matcher.respond(&[StyledRun::plain("The kobold growls at you, kobold.")]);
    let text: String = response.runs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(text, "[kobold growls] at you, KOBOLD.");
    assert_eq!(response.runs[0].text, "[kobold growls]");
    assert_eq!(response.runs[0].color.as_deref(), Some("#ff0000"));
}

/// A redirect names its stream, the first highlight's that says; with
/// copy, the line stays too.
#[test]
fn a_redirect_names_its_stream() {
    let rules = file(vec![
        (
            "a loot",
            Rule {
                redirect: Some("loot".to_owned()),
                copy: true,
                ..rule("silver")
            },
        ),
        (
            "b also",
            Rule {
                redirect: Some("other".to_owned()),
                ..rule("coins")
            },
        ),
    ]);
    let (matcher, problems) = Matcher::new(&rules, "GS3:Ashryn");
    assert!(problems.is_empty(), "{problems:?}");
    let response = matcher.respond(&[StyledRun::plain("You gather 50 silver coins.")]);
    assert_eq!(response.redirect, Some(("loot".to_owned(), true)));
    assert_eq!(
        matcher
            .respond(&[StyledRun::plain("Nothing here.")])
            .redirect,
        None
    );
}

/// A flag or status with no name is refused; a condition alone may only
/// set a flag.
#[test]
fn a_flag_needs_a_name_and_is_enough_to_act() {
    use crate::condition::Condition;
    use crate::highlight::Mark;
    let rules = file(vec![
        (
            "nameless",
            Rule {
                flag: Some(Mark::Named("  ".to_owned())),
                ..rule("x")
            },
        ),
        (
            "flagger",
            Rule {
                when: Some(Condition::RtActive),
                flag: Some(Mark::Named("busy".to_owned())),
                ..Rule::default()
            },
        ),
    ]);
    let (matcher, problems) = Matcher::new(&rules, "GS3:Ashryn");
    assert_eq!(problems.len(), 1, "{problems:?}");
    let fired = matcher.fired_alone("flagger").expect("it acts");
    assert_eq!(fired.flag, Some(Mark::Named("busy".to_owned())));
}

/// A send is game commands: its groups fill a command's words, never the
/// command; Hydra's and Lich's are refused; one an import brought is held
/// until the send approved is it.
#[test]
fn a_send_is_game_commands_alone() {
    let send = |name: &str, regex: &str, send: &str| {
        (
            name.to_owned(),
            Rule {
                regex: Some(regex.to_owned()),
                send: Some(send.to_owned()),
                ..Rule::default()
            },
        )
    };
    let rules = file(
        [
            send("a target", r"(\w+) attacks you", "target $1\rattack $1"),
            send("b hydra", "x", ".go2 bank"),
            send("c lich", "x", ";go2 bank"),
            send("d chosen", "(x)", "$1 now"),
            send("e missing", "x", "look at $1"),
        ]
        .iter()
        .map(|(name, rule)| (name.as_str(), rule.clone()))
        .collect(),
    );
    let (matcher, problems) = Matcher::new(&rules, "GS3:Ashryn");
    assert_eq!(problems.len(), 4, "{problems:?}");
    let response = matcher.respond(&[StyledRun::plain("A kobold attacks you!")]);
    assert_eq!(response.fired[0].send, ["target kobold", "attack kobold"]);

    let imported = |approved: Option<&str>| Rule {
        text: Some("kobold".to_owned()),
        send: Some("attack kobold".to_owned()),
        origin: Some("Wrayth: x.xml".to_owned()),
        approved: approved.map(str::to_owned),
        ..Rule::default()
    };
    for (approved, sends) in [(None, false), (Some("attack kobold"), true)] {
        let (matcher, _) = Matcher::new(&file(vec![("i", imported(approved))]), "GS3:Ashryn");
        let response = matcher.respond(&[StyledRun::plain("A kobold.")]);
        assert_eq!(
            response.fired.iter().any(|fired| !fired.send.is_empty()),
            sends,
            "{approved:?}"
        );
    }
}

/// Words with `|` between them are several words, each trimmed, each
/// standing alone when asked; a `|` and nothing else is refused.
#[test]
fn words_with_bars_between_are_several() {
    let friends = Rule {
        color: Some("#00ff00".to_owned()),
        whole_word: true,
        ..rule("Nisugi | Ashryn|Dicate ")
    };
    let matcher = matcher(vec![("friends", friends)]);
    let response = matcher.respond(&[StyledRun::plain("Nisugi, Ashryn and Dicates wave.")]);
    assert_eq!(
        pieces(&response.runs),
        [
            piece("Nisugi", Some("#00ff00"), None),
            piece(", ", None, None),
            piece("Ashryn", Some("#00ff00"), None),
            piece(" and Dicates wave.", None, None),
        ]
    );
    let (_, problems) = Matcher::new(&file(vec![("bars", rule(" | "))]), "GS3:Ashryn");
    assert_eq!(problems.len(), 1, "{problems:?}");
}

/// A pattern that is only words, `\b` or nothing at their letters' edges,
/// is read as its words; anything more is left a pattern.
#[test]
fn a_pattern_of_words_alone_is_read_as_its_words() {
    let standing = |text: &str| Word::new(text, true);
    let as_written = |text: &str| Word::new(text, false);
    assert_eq!(
        plain_words(r"\bNisugi\b|\bAshryn\b"),
        Some(vec![standing("Nisugi"), standing("Ashryn")])
    );
    assert_eq!(
        plain_words(r"\b(?:gigas skald|briar)\b"),
        Some(vec![standing("gigas skald"), standing("briar")])
    );
    assert_eq!(
        plain_words(r"Mr\. Ash|\[LNet\]"),
        Some(vec![as_written("Mr. Ash"), as_written("[LNet]")])
    );
    for pattern in [
        r"(Nisugi)",
        r"^Nisugi",
        r"\b\[LNet\]",
        r"(?i)Nisugi",
        r"Nisugi|",
        r"\d+ points",
        r"Nis\B",
    ] {
        assert_eq!(plain_words(pattern), None, "{pattern}");
    }
}

/// Two highlights with one word both find it, and a word inside a longer
/// one is found only where it stands alone, whichever is listed first.
#[test]
fn words_shared_or_inside_others_are_each_found() {
    let coloured = |text: &str, color: &str, sound: &str| Rule {
        color: Some(color.to_owned()),
        sound: Some(sound.to_owned()),
        whole_word: true,
        ..rule(text)
    };
    let matcher = matcher(vec![
        ("a rat", coloured("rat", "#ff0000", "rat.wav")),
        ("b pirate", coloured("pirate", "#00ff00", "pirate.wav")),
        ("c rat too", coloured("rat|cat", "#0000ff", "both.wav")),
    ]);
    let response = matcher.respond(&[StyledRun::plain("A pirate rat.")]);
    assert_eq!(
        pieces(&response.runs),
        [
            piece("A ", None, None),
            piece("pirate", Some("#00ff00"), None),
            piece(" ", None, None),
            piece("rat", Some("#ff0000"), None),
            piece(".", None, None),
        ]
    );
    let sounds: Vec<_> = response
        .fired
        .iter()
        .filter_map(|fired| fired.sound.as_deref())
        .collect();
    assert_eq!(sounds, ["rat.wav", "pirate.wav", "both.wav"]);
}

/// Words with letters past ASCII, capitals not counting, are found in any
/// case as before: they keep a pattern of their own.
#[test]
fn words_past_ascii_are_found_in_any_case() {
    let matcher = matcher(vec![(
        "elf",
        Rule {
            color: Some("#00ff00".to_owned()),
            ..rule("Éowyn|Ashryn")
        },
    )]);
    let response = matcher.respond(&[StyledRun::plain("ÉOWYN and ashryn")]);
    assert_eq!(
        pieces(&response.runs),
        [
            piece("ÉOWYN", Some("#00ff00"), None),
            piece(" and ", None, None),
            piece("ashryn", Some("#00ff00"), None),
        ]
    );
}

/// The one search of plain words answers every line as a pattern for each
/// highlight did: the same paint, hiding, calls and stream, over lines and
/// highlights made to catch where the two could part -- words inside
/// others, words sharing a start, words two highlights have, capitals,
/// punctuation at a word's edge, a line coloured whole.
#[test]
fn the_one_search_answers_as_a_pattern_each_did() {
    let lines = [
        "You take aim and fire a faewood arrow at a grim gigas skald!",
        "A grim gigas skald's aura absorbs some of the damage!",
        "   ... and hit for 97 points of damage!",
        "[LNet]-GSIV:Nisugi: \"rat pirates and pirate rats\"",
        "Nisugi, Nis, NISUGI and nisugis wave.",
        "The arrow sticks in a tattooed gigas berserker's right eye!",
        "Ashryn just arrived.",
        "Mr. Ash said, \"Ash, ash, ashes.\"",
        "A kobold. A kobolds' den. kobold-kin.",
        "ratpirate rat_pirate rat-pirate (rat) [pirate]",
        "",
        "skald skald skald",
    ];
    let rules = parting_highlights();
    let (pooled, problems) = Matcher::new(&rules, "GS3:Ashryn");
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(pooled.compiled.pools.len(), 2, "words of both kinds pooled");
    let (each, _) = Matcher::unpooled(&rules, "GS3:Ashryn");
    assert!(each.compiled.pools.is_empty());
    for line in lines {
        let runs = [StyledRun::plain(line)];
        assert_eq!(pooled.respond(&runs), each.respond(&runs), "{line}");
    }
}

/// Highlights made to catch where the one search and a pattern for each
/// could part: words inside others, words sharing a start, words two
/// highlights have, capitals, a line coloured whole, patterns beside them.
fn parting_highlights() -> HighlightFile {
    let mut rules: Vec<(&str, Rule)> = Vec::new();
    let mut add = |name: &'static str, rule: Rule| rules.push((name, rule));
    let paint = |color: &str| Rule {
        color: Some(color.to_owned()),
        ..Rule::default()
    };
    add(
        "a names",
        Rule {
            text: Some("Nis|Nisugi|Ashryn".to_owned()),
            whole_word: true,
            sound: Some("friend.wav".to_owned()),
            ..paint("#ff0000")
        },
    );
    add(
        "b nis inside",
        Rule {
            text: Some("Nis".to_owned()),
            ..paint("#00ff00")
        },
    );
    add(
        "c creatures",
        Rule {
            regex: Some(r"\bgigas skald\b|\bberserker\b|\bkobold\b".to_owned()),
            ..paint("#0000ff")
        },
    );
    add(
        "d rats",
        Rule {
            text: Some("rat|pirate|rat pirates".to_owned()),
            whole_word: true,
            ..paint("#ffff00")
        },
    );
    add(
        "e capitals",
        Rule {
            text: Some("NISUGI|Ash".to_owned()),
            case_sensitive: true,
            whole_word: true,
            notify: Some(Say::Line(true)),
            ..paint("#ff00ff")
        },
    );
    add(
        "f channel",
        Rule {
            regex: Some(r"\[LNet\]".to_owned()),
            line: true,
            redirect: Some("lnet".to_owned()),
            ..paint("#00ffff")
        },
    );
    add(
        "g damage",
        Rule {
            regex: Some(r"(\d+) points".to_owned()),
            ..paint("#123456")
        },
    );
    add(
        "h arrow",
        Rule {
            regex: Some(r"\b(?:arrow|aim)\b".to_owned()),
            squelch: true,
            alert: Some(Say::Line(true)),
            ..paint("#654321")
        },
    );
    add(
        "i skald again",
        Rule {
            text: Some("skald".to_owned()),
            background: Some("#222222".to_owned()),
            ..Rule::default()
        },
    );
    file(rules)
}

/// What a trigger's pattern caught in a line, as the editor's Try it shows
/// it: each group, one that caught nothing as none; words find but catch
/// nothing; a line it does not find, nothing; a pattern that does not
/// read, why.
#[test]
fn what_a_pattern_caught_is_told() {
    let attacks = Rule {
        regex: Some(r"(\w+) attacks (you)?".to_owned()),
        ..Rule::default()
    };
    assert_eq!(
        super::caught(&attacks, "A kobold attacks him"),
        Ok(Some(vec![Some("kobold".to_owned()), None]))
    );
    let bob = Rule {
        text: Some("Bob".to_owned()),
        whole_word: true,
        ..Rule::default()
    };
    assert_eq!(super::caught(&bob, "bob waves"), Ok(Some(Vec::new())));
    assert_eq!(super::caught(&bob, "Bobby waves"), Ok(None));
    let broken = Rule {
        regex: Some("(".to_owned()),
        ..Rule::default()
    };
    assert!(super::caught(&broken, "anything").is_err());
}
