//! Vellum's highlights read in: each key to its place, a character's file
//! to that character, copies across characters made one, an import again
//! replacing its own, and what is not Vellum's refused.

use super::*;

const ORIGIN: &str = "Vellum: test";

fn vellum(text: &str, character: Option<&str>) -> VellumFile {
    VellumFile {
        text: text.to_owned(),
        character: character.map(str::to_owned),
        shown: character.unwrap_or("global").to_owned(),
    }
}

/// A character's file with one of each kind.
const ABEM: &str = r##"
[friends]
pattern = "Mandrill|Monolis|Chi.ora"
fg = "#ff00ff"
bold = true
fast_parse = true
category = "Players"

[enemies]
pattern = "Sihtric|Ehria"
fg = "#ffffff"
bg = "#8b0000"
fast_parse = true
case_insensitive = true
category = "Players"

[compact_death_basic]
pattern = '^\s*\*\s*([A-Z][a-z]+) was just struck down.*'
stream = "death"
replace = "$1"
fg = "#ff4444"
category = "Death"

[bell]
pattern = "whispers to you"
sound = "C:\\Sounds\\bell.wav"
sound_volume = 0.5
redirect_to = "whispers"
redirect_mode = "redirect_copy"
set_status = "whispered"
status_duration = 30.0

[look_out]
pattern = "appears in a puff"
alert = { banner = "Look out!", cooldown = 10, art = "boom.png" }

[only_bold]
pattern = "nothing"
bold = true
"##;

fn rule<'a>(file: &'a HighlightFile, name: &str) -> &'a Rule {
    file.rules
        .get(name)
        .unwrap_or_else(|| panic!("{name} in {:?}", file.rules.keys()))
}

/// A fast highlight's words are found as Vellum found them: trimmed, and
/// only standing alone, never inside a longer word; a word that begins or
/// ends with no letter is found beside one.
#[test]
fn fast_words_are_trimmed_and_stand_alone() {
    let text = r##"
[creatures]
pattern = "rat | [LNet] |kobold"
fg = "#ff0000"
fast_parse = true
"##;
    let mut file = HighlightFile::default();
    import_vellum(&mut file, &[vellum(text, None)], ORIGIN).unwrap();
    let matcher = crate::highlight::Matcher::new(&file, "GS3:Abem").0;
    let found = |line: &str| {
        matcher
            .respond(&[crate::run::StyledRun::plain(line)])
            .runs
            .iter()
            .filter(|run| run.color.is_some())
            .map(|run| run.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(found("A rat and a pirate."), ["rat"], "not inside pirate");
    assert_eq!(found("A kobolds' den."), Vec::<String>::new());
    assert_eq!(found("[LNet]-Abem: hi"), ["[LNet]"]);
}

fn noted(imported: &FromVellum, words: &str) -> bool {
    imported.notes.iter().any(|note| note.contains(words))
}

/// Each of Vellum's keys lands where Hydra keeps it, the file's character
/// on each; what Hydra cannot do is said, and a highlight left with nothing
/// to do is not brought.
#[test]
fn a_characters_highlights_come_as_they_were() {
    let mut file = HighlightFile::default();
    let imported = import_vellum(&mut file, &[vellum(ABEM, Some("Abem"))], ORIGIN).unwrap();
    assert_eq!(
        (imported.count, imported.sounds, imported.replaced),
        (5, 1, 0)
    );

    let friends = rule(&file, "friends");
    assert_eq!(
        friends.regex.as_deref(),
        Some(r"\bMandrill\b|\bMonolis\b|\bChi\.ora\b"),
        "words as written, standing alone"
    );
    assert_eq!(friends.color.as_deref(), Some("#ff00ff"));
    assert!(friends.case_sensitive, "Vellum's default: capitals count");
    assert_eq!(friends.category, "Players");
    assert_eq!(friends.characters, ["Abem"]);
    assert_eq!(friends.origin.as_deref(), Some(ORIGIN));

    let enemies = rule(&file, "enemies");
    assert!(!enemies.case_sensitive);
    assert_eq!(enemies.background.as_deref(), Some("#8b0000"));

    let death = rule(&file, "compact_death_basic");
    assert_eq!(
        death.regex.as_deref(),
        Some(r"^\s*\*\s*([A-Z][a-z]+) was just struck down.*")
    );
    assert_eq!(death.substitute.as_deref(), Some("$1"));

    let bell = rule(&file, "bell");
    assert_eq!(
        bell.sound.as_deref(),
        Some("bell.wav"),
        "the file's name alone"
    );
    assert_eq!(bell.volume, Some(50));
    assert_eq!(bell.redirect.as_deref(), Some("whispers"));
    assert!(bell.copy);
    assert_eq!(
        bell.status,
        Some(Mark::Full {
            name: "whispered".to_owned(),
            seconds: Some(30),
            clear: false,
        })
    );
    assert_eq!(bell.category, "Vellum", "none of its own");

    let look_out = rule(&file, "look_out");
    assert_eq!(look_out.alert, Some(Say::Words("Look out!".to_owned())));
    assert_eq!(look_out.cooldown, Some(10.0));

    assert!(!file.rules.contains_key("only_bold"));
    assert!(noted(&imported, "`only_bold`: the whole of it"));
    assert!(
        noted(&imported, "bold, on 1 highlight(s)"),
        "{:?}",
        imported.notes
    );
    assert!(noted(&imported, "one stream alone, on 1 highlight(s)"));
    assert!(noted(&imported, "`look_out`: its alert's art"));
}

/// Vellum copies a highlight into every character's file: alike, it is one
/// highlight, theirs; in Vellum's global file too, everyone's. One that
/// differs keeps its name with `(2)`.
#[test]
fn copies_across_characters_are_one_highlight() {
    let hush = "[ambient]\npattern = \"A cool breeze\"\nsquelch = true\n";
    let cyan = "[exits]\npattern = \"exits:\"\nfg = \"#00ffff\"\n";
    let red = "[exits]\npattern = \"exits:\"\nfg = \"#ff0000\"\n";
    let files = [
        vellum(hush, None),
        vellum(&format!("{hush}{cyan}"), Some("Abem")),
        vellum(cyan, Some("Cogruel")),
        vellum(red, Some("Dicate")),
    ];
    let mut file = HighlightFile::default();
    let imported = import_vellum(&mut file, &files, ORIGIN).unwrap();
    assert_eq!(imported.count, 3);
    assert!(rule(&file, "ambient").characters.is_empty(), "everyone's");
    assert_eq!(rule(&file, "exits").characters, ["Abem", "Cogruel"]);
    assert_eq!(rule(&file, "exits (2)").characters, ["Dicate"]);
    assert_eq!(rule(&file, "exits (2)").color.as_deref(), Some("#ff0000"));
}

/// Two highlights that differ only in name stay two.
#[test]
fn highlights_alike_under_two_names_stay_two() {
    let text = "[one]\npattern = \"x\"\nsquelch = true\n[two]\npattern = \"x\"\nsquelch = true\n";
    let mut file = HighlightFile::default();
    import_vellum(&mut file, &[vellum(text, None)], ORIGIN).unwrap();
    assert!(file.rules.contains_key("one") && file.rules.contains_key("two"));
}

/// Importing the same again replaces what it brought, and leaves the
/// player's own highlights alone.
#[test]
fn importing_again_replaces_what_it_brought() {
    let mut file = HighlightFile::default();
    file.rules.insert(
        "mine".to_owned(),
        Rule {
            text: Some("Nisugi".to_owned()),
            color: Some("#ecc013".to_owned()),
            ..Rule::default()
        },
    );
    let files = [vellum(ABEM, Some("Abem"))];
    import_vellum(&mut file, &files, ORIGIN).unwrap();
    let again = import_vellum(&mut file, &files, ORIGIN).unwrap();
    assert_eq!((again.count, again.replaced), (5, 5));
    assert_eq!(file.rules.len(), 6);
    assert!(file.rules.contains_key("mine"));
    assert!(!file.rules.contains_key("friends (2)"));
}

/// What is not Vellum's highlights is refused, and nothing is changed.
#[test]
fn what_is_not_vellums_is_refused() {
    let mut file = HighlightFile::default();
    let window = vellum("[window]\nwidth = 3\n", None);
    assert!(import_vellum(&mut file, &[window], ORIGIN).is_err());
    let xml = vellum("<settings><strings/></settings>", None);
    assert!(import_vellum(&mut file, &[xml], ORIGIN).is_err());
    assert!(file.rules.is_empty());
}

/// A pattern Hydra's regex cannot read is left out and said; the rest come.
#[test]
fn a_pattern_that_does_not_read_is_left_out() {
    let text =
        "[behind]\npattern = '(?<=x)y'\nsquelch = true\n[plain]\npattern = \"y\"\nsquelch = true\n";
    let mut file = HighlightFile::default();
    let imported = import_vellum(&mut file, &[vellum(text, None)], ORIGIN).unwrap();
    assert_eq!(imported.count, 1);
    assert!(noted(
        &imported,
        "`behind`: the whole of it, since its pattern does not read"
    ));
}

/// An alert under a condition comes with the condition when the alert is
/// all the highlight does; on one that does more, the alert is left out
/// rather than holding back the rest.
#[test]
fn an_alerts_condition_comes_when_the_alert_is_all() {
    let text = r##"
[low]
pattern = "x"
alert = { banner = "Low!", when = { type = "vital", vital = "health", cmp = "<", value = 50 } }

[painted]
pattern = "y"
fg = "#ff0000"
alert = { banner = "Hey", when = { type = "rt_active" } }
"##;
    let mut file = HighlightFile::default();
    let imported = import_vellum(&mut file, &[vellum(text, None)], ORIGIN).unwrap();
    let low = rule(&file, "low");
    assert!(low.when.is_some());
    assert_eq!(low.alert, Some(Say::Words("Low!".to_owned())));
    let painted = rule(&file, "painted");
    assert!(painted.when.is_none() && painted.alert.is_none());
    assert_eq!(painted.color.as_deref(), Some("#ff0000"));
    assert!(noted(
        &imported,
        "`painted`: its alert, which came only under a condition"
    ));
}
