//! The Reports window: what it lists, what a click asks, and what a read
//! answers.

use std::path::PathBuf;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_ledger::Who;

use super::{Ask, Listed, Pick, Reply, Reports, listing_base, run};

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hydra-gui-reports-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn nisugi() -> Who {
    Who::new("prime", "Nisugi")
}

/// A window open at Nisugi, its characters and flares answered, with
/// nothing left waiting.
fn opened(flares: &[&str]) -> Reports {
    let mut reports = Reports::default();
    reports.open_for(Some(nisugi()));
    assert_eq!(
        reports.take_asks(),
        [Ask::Characters, Ask::Flares(nisugi())]
    );
    let inbox = reports.inbox();
    crate::logs::lock(&inbox).push(Reply::Characters(Ok(vec![
        nisugi(),
        Who::new("prime", "Aeyra"),
    ])));
    crate::logs::lock(&inbox).push(Reply::Flares(
        nisugi(),
        flares.iter().map(|f| (*f).to_owned()).collect(),
    ));
    reports.take_replies();
    reports
}

/// A fresh ledger holds no characters, and a report asked of it says so
/// rather than failing; a line that is no combat report is refused.
#[test]
fn an_empty_ledger_answers_with_no_characters_and_a_plain_report() {
    let dir = temp_dir("empty");
    let Reply::Characters(Ok(characters)) = run(&dir, Ask::Characters) else {
        panic!("characters");
    };
    assert!(characters.is_empty());
    let Reply::Flares(_, flares) = run(&dir, Ask::Flares(nisugi())) else {
        panic!("flares");
    };
    assert!(flares.is_empty());
    let Reply::Report(_, command, Ok(lines)) = run(
        &dir,
        Ask::Report(nisugi(), "cstats intercepts all".to_owned()),
    ) else {
        panic!("report");
    };
    assert_eq!(command, "cstats intercepts all");
    assert_eq!(lines.text(), ["No hunts recorded yet."]);
    let Reply::Report(_, _, Ok(lines)) = run(&dir, Ask::Report(nisugi(), "exp today".to_owned()))
    else {
        panic!("exp today");
    };
    assert!(!lines.text().is_empty());
    let Reply::Report(_, _, Err(why)) = run(&dir, Ask::Report(nisugi(), "exp clean".to_owned()))
    else {
        panic!("a word that writes is refused");
    };
    assert!(why.contains("never clicked"), "{why}");
    let Reply::Report(_, _, Err(why)) = run(&dir, Ask::Report(nisugi(), "bogus today".to_owned()))
    else {
        panic!("not a combat report");
    };
    assert!(why.contains("not a combat report"), "{why}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Opening asks for the characters; the first answered is picked and its
/// flares asked for; the search narrows the list; a report clicked asks
/// for its command with the strip's scope; its answer is shown with its
/// links, and a link clicked asks for that report and goes on the
/// history.
#[test]
fn a_report_clicked_is_asked_for_and_shown() {
    let mut reports = Reports::default();
    reports.open_for(None);
    assert_eq!(reports.take_asks(), [Ask::Characters]);
    let inbox = reports.inbox();
    crate::logs::lock(&inbox).push(Reply::Characters(Ok(vec![
        nisugi(),
        Who::new("prime", "Aeyra"),
    ])));
    reports.take_replies();
    assert_eq!(reports.who(), Some(&nisugi()));
    assert_eq!(reports.take_asks(), [Ask::Flares(nisugi())]);
    crate::logs::lock(&inbox).push(Reply::Flares(nisugi(), Vec::new()));
    reports.take_replies();
    reports.search = "barrier".to_owned();
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(|ui, reports: &mut Reports| reports.show(ui), reports);
    harness.run();
    assert!(harness.query_by_label("Intercepts").is_some());
    assert!(
        harness.query_by_label("Aim").is_none(),
        "does not fit the search"
    );
    harness.get_by_label("Intercepts").click();
    harness.run();
    let reports = harness.state_mut();
    assert_eq!(
        reports.take_asks(),
        [Ask::Report(nisugi(), "cstats intercepts".to_owned())]
    );
    crate::logs::lock(&inbox).push(Reply::Report(
        nisugi(),
        "cstats intercepts".to_owned(),
        Ok(hydra_report::Report::from_lines(vec![
            "=== INTERCEPTS - SESSION #3 ===".to_owned(),
            hydra_combat_log::link("[barkskin]", "cstats flare barkskin"),
        ])),
    ));
    harness.run();
    assert!(
        harness
            .query_by_label("=== INTERCEPTS - SESSION #3 ===")
            .is_some()
    );
    harness.get_by_label("[barkskin]").click();
    harness.run();
    let reports = harness.state_mut();
    assert_eq!(
        reports.take_asks(),
        [Ask::Report(nisugi(), "cstats flare barkskin".to_owned())]
    );
    assert_eq!(
        reports.history,
        ["cstats intercepts", "cstats flare barkskin"]
    );
    assert_eq!(reports.at, 1);
}

/// The experience family is listed beside combat; a search over both
/// finds by what a report shows; an experience report clicked asks for
/// its `exp` line, and the between pick fills the span report.
#[test]
fn an_experience_report_is_listed_searched_and_asked_for() {
    let reports = opened(&[]);
    let inbox = reports.inbox();
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(|ui, reports: &mut Reports| reports.show(ui), reports);
    harness.run();
    for label in ["Experience", "Combat", "Today", "Intercepts"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    harness.get_by_label("Today").click();
    harness.run();
    assert_eq!(
        harness.state_mut().take_asks(),
        [Ask::Report(nisugi(), "exp today".to_owned())]
    );
    crate::logs::lock(&inbox).push(Reply::Report(
        nisugi(),
        "exp today".to_owned(),
        Ok(hydra_report::Report::from_lines(vec![
            "Nisugi today".to_owned(),
        ])),
    ));
    harness.state_mut().search = "pulses".to_owned();
    harness.run();
    assert!(harness.query_by_label("Mind").is_some());
    assert!(harness.query_by_label("Intercepts").is_none());
    let reports = harness.state_mut();
    reports.search.clear();
    reports.pick = Pick::Between;
    reports.from = "13:05".to_owned();
    reports.to = "15:02".to_owned();
    harness.run();
    harness.get_by_label("Between times").click();
    harness.run();
    assert_eq!(
        harness.state_mut().take_asks(),
        [Ask::Report(
            nisugi(),
            "exp report \"13:05\" \"15:02\"".to_owned()
        )]
    );
}

/// An export writes the report shown, links as their words, under the
/// data folder's `reports`, and the window says where; a hunt closing
/// runs the report shown again, and only then.
#[test]
fn an_export_writes_the_report_shown_and_a_closed_hunt_runs_it_again() {
    let dir = temp_dir("export");
    let Reply::Exported(Ok(path)) = run(
        &dir,
        Ask::Export(
            nisugi(),
            "cstats intercepts all".to_owned(),
            "=== INTERCEPTS ===\n[barkskin]\n".to_owned(),
        ),
    ) else {
        panic!("exported");
    };
    assert!(path.starts_with(dir.join("reports")), "{}", path.display());
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    assert!(name.starts_with("Nisugi-cstats_intercepts_all-"), "{name}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap_or_default(),
        "=== INTERCEPTS ===\n[barkskin]\n"
    );
    let _ = std::fs::remove_dir_all(&dir);

    let mut reports = opened(&[]);
    reports.hunts_closed(1);
    assert!(
        reports.take_asks().is_empty(),
        "nothing shown: nothing to run again"
    );
    reports.run("cstats intercepts".to_owned());
    let _ = reports.take_asks();
    crate::logs::lock(&reports.inbox()).push(Reply::Report(
        nisugi(),
        "cstats intercepts".to_owned(),
        Ok(hydra_report::Report::from_lines(vec![
            hydra_combat_log::link("[barkskin]", "cstats flare barkskin"),
        ])),
    ));
    reports.take_replies();
    reports.hunts_closed(1);
    assert!(reports.take_asks().is_empty(), "the count did not move");
    reports.hunts_closed(2);
    assert_eq!(
        reports.take_asks(),
        [Ask::Report(nisugi(), "cstats intercepts".to_owned())]
    );
    reports.export();
    let asks = reports.take_asks();
    let [Ask::Export(_, command, text)] = asks.as_slice() else {
        panic!("export asked");
    };
    assert_eq!(command, "cstats intercepts");
    assert_eq!(text, "[barkskin]\n");
}

/// The listings take the strip's scope and the row's words: every hunt,
/// recent with a count, rows a page; a page walked keeps the rest; and
/// the base of a listing's command is what the row builds on. The flares
/// answered are listed by name under their fold, each a click.
#[test]
fn listings_take_the_scope_and_the_row_and_flares_are_listed_by_name() {
    let mut reports = opened(&["barkskin", "briar"]);
    reports.pick = Pick::All;
    let attacks = hydra_combat_log::CATALOG
        .iter()
        .find(|entry| entry.words == "attacks")
        .map(Listed::Combat)
        .expect("attacks listed");
    assert_eq!(reports.command_for(&attacks), "cstats attacks all");
    reports.recent = true;
    reports.recent_n = "5".to_owned();
    reports.per = "50".to_owned();
    assert_eq!(
        reports.command_for(&attacks),
        "cstats attacks all recent 5 per 50"
    );
    reports.recent_n.clear();
    assert_eq!(reports.listing_words(3), "recent page 3 per 50");
    assert_eq!(
        listing_base("cstats attacks all recent 5 page 2 per 50").as_deref(),
        Some("cstats attacks all")
    );
    assert_eq!(
        listing_base("cstats creatures between 2 5 recent").as_deref(),
        Some("cstats creatures between 2 5")
    );
    assert_eq!(listing_base("cstats abilities all"), None);
    reports.pick = Pick::Between;
    reports.from = "2".to_owned();
    reports.to = "5".to_owned();
    reports.recent = false;
    reports.per = "20".to_owned();
    assert_eq!(reports.command_for(&attacks), "cstats attacks between 2 5");
    assert_eq!(
        reports.command_for(&Listed::Flare("briar".to_owned())),
        "cstats flare briar"
    );

    reports.search = "briar".to_owned();
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(|ui, reports: &mut Reports| reports.show(ui), reports);
    harness.run();
    assert!(harness.query_by_label("Flares").is_some());
    assert!(harness.query_by_label("barkskin").is_none());
    harness.get_by_label("briar").click();
    harness.run();
    assert_eq!(
        harness.state_mut().take_asks(),
        [Ask::Report(nisugi(), "cstats flare briar".to_owned())]
    );
    for gone in ["Hunt", "Added up", "Attacks, recent", "Creatures, recent"] {
        assert!(harness.query_by_label(gone).is_none(), "{gone}");
    }
}
