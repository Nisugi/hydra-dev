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
            alert: Some("The kobold is moving too erratically for that.".to_owned()),
            notify: Some("look!".to_owned()),
            cooldown: Duration::from_secs(3),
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
