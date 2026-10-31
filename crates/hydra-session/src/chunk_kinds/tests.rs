use super::*;

fn said(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| sentence(line, &[])).collect()
}

const BRIAR: &str = "A thorny briar lashes out at the troll!";
const ROUNDTIME: &str = "Roundtime: 3 sec.";

#[test]
fn a_sentence_seen_only_in_fights_moves_its_chunk_once_seen_enough() {
    let mut table = Table::default();
    for _ in 0..LOOSE_SEEN {
        table.learn(
            &said(&[BRIAR, "You swing a sword at a troll!"]),
            Kind::Fight,
        );
    }
    assert_eq!(
        table.judge(&said(&[BRIAR])),
        Verdict::Copy(Kind::Fight),
        "likely"
    );
    for _ in LOOSE_SEEN..STRICT_SEEN {
        table.learn(&said(&[BRIAR]), Kind::Fight);
    }
    assert_eq!(
        table.judge(&said(&[BRIAR])),
        Verdict::Move(Kind::Fight),
        "sure"
    );
}

#[test]
fn a_sentence_of_something_else_keeps_its_chunk_where_it_is() {
    let mut table = Table::default();
    for _ in 0..STRICT_SEEN {
        table.learn(&said(&[BRIAR]), Kind::Fight);
        table.learn(&said(&["You forage briefly."]), Kind::Other);
    }
    assert_eq!(
        table.judge(&said(&[BRIAR, "You forage briefly."])),
        Verdict::Unknown
    );
}

#[test]
fn a_sentence_seen_in_every_kind_says_nothing() {
    let mut table = Table::default();
    for _ in 0..STRICT_SEEN {
        table.learn(&said(&[ROUNDTIME]), Kind::Fight);
        table.learn(&said(&[ROUNDTIME]), Kind::Other);
    }
    assert_eq!(table.judge(&said(&[ROUNDTIME])), Verdict::Unknown);
    assert_eq!(
        table.tally(&sentence(ROUNDTIME, &[])).seen(),
        2 * STRICT_SEEN
    );
}

#[test]
fn a_mark_wins_over_what_was_counted() {
    let mut table = Table::default();
    for _ in 0..STRICT_SEEN {
        table.learn(&said(&[BRIAR]), Kind::Other);
    }
    table.mark(&sentence(BRIAR, &[]), Kind::Fight);
    assert_eq!(table.judge(&said(&[BRIAR])), Verdict::Move(Kind::Fight));
}

#[test]
fn a_sentence_is_counted_once_a_chunk() {
    let mut table = Table::default();
    table.learn(&said(&[BRIAR, BRIAR, BRIAR]), Kind::Fight);
    assert_eq!(table.tally(&sentence(BRIAR, &[])).fight, 1);
}

#[test]
fn the_counts_read_back_as_written() {
    let mut table = Table::default();
    table.learn(&said(&[BRIAR, ROUNDTIME]), Kind::Fight);
    table.learn(&said(&[ROUNDTIME]), Kind::Other);
    let read = decode(&encode(&table.tallies)).expect("reads");
    assert_eq!(read, table.tallies);
    assert!(decode(b"HYDRACK1").is_err(), "cut short");
    assert!(decode(b"nothing").is_err(), "not one");
}

#[test]
fn a_mark_is_kept_in_its_file_and_taken_by_the_tables_open() {
    let dir = std::env::temp_dir().join(format!("hydra-chunk-marks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("made");
    let open = open(&dir, "Prime");
    let marked = Mark {
        sentence: sentence(BRIAR, &[]),
        kind: Kind::Fight,
        text: BRIAR.to_owned(),
        character: "GS3:Nisugi".to_owned(),
        log: String::new(),
        at: "21:04:05".to_owned(),
    };
    mark(&dir, marked.clone()).expect("kept");
    assert_eq!(
        lock(&open).judge(&said(&[BRIAR])),
        Verdict::Move(Kind::Fight)
    );
    let read = Marks::read(&dir).expect("reads");
    assert_eq!(read.marks, [marked]);
    assert_eq!(
        Table::read(&dir, "Prime").judge(&said(&[BRIAR])),
        Verdict::Move(Kind::Fight),
        "read again"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
