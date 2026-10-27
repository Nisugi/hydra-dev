use super::*;

fn lookout() -> Lookout {
    let dir = std::env::temp_dir().join("hydra-lookout-unwritten");
    Lookout::new(&dir, "prime", Settings::default())
}

fn main(text: &str) -> Line<'_> {
    Line {
        stream: "main",
        text,
        objects: &[],
        room: false,
    }
}

fn with<'a>(text: &'a str, objects: &'a [Object]) -> Line<'a> {
    Line {
        stream: "main",
        text,
        objects,
        room: false,
    }
}

fn object(text: &str, words: &str) -> Object {
    let start = text.find(words).unwrap_or(0);
    Object {
        at: start..start + words.len(),
        noun: words.rsplit(' ').next().unwrap_or(words).to_owned(),
    }
}

#[test]
fn a_line_is_shown_until_it_has_come_five_times() {
    let mut lookout = lookout();
    let line = main("A cold wind blows through the trees.");
    for time in 0..5 {
        assert_eq!(
            lookout.judge("Nisugi", &line, f64::from(time) * 10.0, false),
            Verdict::New,
            "occasion {time}"
        );
    }
    assert_eq!(lookout.judge("Nisugi", &line, 60.0, false), Verdict::Quiet);
    assert_eq!(lookout.counts().learned, 1);
}

#[test]
fn a_group_hearing_one_line_is_one_occasion() {
    let mut lookout = lookout();
    let line = main("A GM's voice asks, \"Are you there?\"");
    let group = ["Nisugi", "Dicate", "Nerten", "Zoleta", "Sugiin"];
    // The five hear it at once: shown to each, counted once.
    for who in group {
        assert_eq!(lookout.judge(who, &line, 100.0, false), Verdict::New);
    }
    assert_eq!(lookout.counts().learned, 0);
    // One character hearing it again and again counts each time.
    for time in 1..5 {
        lookout.judge("Nisugi", &line, 100.0 + f64::from(time) * 0.5, false);
    }
    assert_eq!(lookout.counts().learned, 1);
}

#[test]
fn a_new_object_in_a_learned_sentence_is_shown() {
    let mut lookout = lookout();
    lookout.own("Nisugi");
    let things = [
        "gold coin",
        "bronze ring",
        "glass bead",
        "iron key",
        "oak twig",
    ];
    for (time, thing) in (0u32..).zip(things) {
        let text = format!("Nisugi picks up a {thing}.");
        let objects = [object(&text, thing)];
        lookout.judge(
            "Nisugi",
            &with(&text, &objects),
            f64::from(time) * 10.0,
            false,
        );
    }
    // The sentence is learned; the coin has come once.
    let text = "Nisugi picks up a gold coin.";
    let objects = [object(text, "gold coin")];
    assert_eq!(
        lookout.judge("Nisugi", &with(text, &objects), 100.0, false),
        Verdict::New
    );
    let strange = "Nisugi picks up a softly glowing GM token.";
    let objects = [object(strange, "softly glowing GM token")];
    assert_eq!(
        lookout.judge("Nisugi", &with(strange, &objects), 110.0, false),
        Verdict::New
    );
}

#[test]
fn an_absurd_stat_is_always_shown_and_an_ordinary_one_learned() {
    let mut lookout = lookout();
    let ordinary = "AS: +450 vs DS: +210 with AvD: +36 + d100 roll: +61 = +297";
    for time in 0..5 {
        lookout.judge("Nisugi", &main(ordinary), f64::from(time) * 10.0, false);
    }
    assert_eq!(
        lookout.judge("Nisugi", &main(ordinary), 99.0, false),
        Verdict::Quiet
    );
    let absurd = "AS: +450 vs DS: +12000 with AvD: +36 + d100 roll: +61 = -11453";
    assert_eq!(
        lookout.judge("Nisugi", &main(absurd), 100.0, false),
        Verdict::Stat
    );
    // Silver is not a stat.
    let rich = "You deposit 25000 silvers.";
    assert_eq!(
        lookout.judge("Nisugi", &main(rich), 100.0, false),
        Verdict::New
    );
}

#[test]
fn room_descriptions_channels_and_ignored_lines_are_left_out() {
    let mut lookout = lookout();
    let room = Line {
        room: true,
        ..main("Built atop a craggy mount of granite, a longhouse looks out.")
    };
    assert_eq!(lookout.judge("Nisugi", &room, 0.0, false), Verdict::Quiet);
    let channel = Line {
        stream: "thoughts",
        ..main("[General]-GSIV:Someone: \"hello\"")
    };
    assert_eq!(
        lookout.judge("Nisugi", &channel, 0.0, false),
        Verdict::Quiet
    );
    assert_eq!(
        lookout.judge("Nisugi", &main("Obvious paths: north, south"), 0.0, false),
        Verdict::Quiet
    );
    assert_eq!(lookout.counts().learning, 0);
}

#[test]
fn after_a_login_a_line_is_learned_and_not_shown() {
    let mut lookout = lookout();
    let line = main("Welcome back to the lands!");
    assert_eq!(lookout.judge("Nisugi", &line, 0.0, true), Verdict::Quiet);
    assert_eq!(lookout.counts().learning, 1);
}

#[test]
fn a_character_turned_off_is_not_read() {
    let mut settings = Settings::default();
    settings.set_reads("Zoleta", false);
    let mut lookout = lookout();
    lookout.set(settings);
    assert_eq!(
        lookout.judge("Zoleta", &main("Hello there."), 0.0, false),
        Verdict::Quiet
    );
    assert_eq!(lookout.counts().learning, 0);
    assert_eq!(
        lookout.judge("Nisugi", &main("Hello there."), 0.0, false),
        Verdict::New
    );
}

#[test]
fn a_line_forgotten_is_not_shown_again_and_one_always_shown_is() {
    let dir = std::env::temp_dir().join(format!("hydra-lookout-always-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut lookout = Lookout::new(&dir, "prime", Settings::default());
    let noise = main("A squirrel chatters at you.");
    assert_eq!(lookout.judge("Nisugi", &noise, 0.0, false), Verdict::New);
    assert_eq!(
        lookout.forget("Nisugi", "squirrel").as_deref(),
        Some("A squirrel chatters at you.")
    );
    assert_eq!(lookout.judge("Nisugi", &noise, 10.0, false), Verdict::Quiet);

    let wanted = main("The town crier shouts the news.");
    for time in 0..5 {
        lookout.judge("Nisugi", &wanted, f64::from(time) * 10.0, false);
    }
    assert_eq!(
        lookout.judge("Nisugi", &wanted, 60.0, false),
        Verdict::Quiet
    );
    // Shown once more, so it can be named.
    lookout.recent.push_back(Shown {
        who: "Nisugi".to_owned(),
        text: wanted.text.to_owned(),
        sentence: key::sentence(wanted.text, &[], None),
        objects: Vec::new(),
    });
    assert!(lookout.always("Nisugi", "crier").unwrap().is_some());
    assert_eq!(lookout.judge("Nisugi", &wanted, 70.0, false), Verdict::New);
    assert_eq!(Settings::read(&dir).unwrap().always.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_set_is_written_and_read_back() {
    let dir = std::env::temp_dir().join(format!("hydra-lookout-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut lookout = Lookout::new(&dir, "prime", Settings::default());
    for time in 0..5 {
        lookout.judge("Nisugi", &main("Learned."), f64::from(time) * 10.0, false);
    }
    lookout.judge("Nisugi", &main("Still learning."), now_seconds(), false);
    lookout.write().unwrap();
    let read = Lookout::read(&dir, "prime");
    assert_eq!(read.counts().learned, 1);
    assert_eq!(read.counts().learning, 1);
    let _ = std::fs::remove_dir_all(&dir);
}
