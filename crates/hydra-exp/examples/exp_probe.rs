//! Probe: the experience reports run against a ledger copy, printed.
#![allow(clippy::all, clippy::unwrap_used, clippy::expect_used, missing_docs)]
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let name = std::env::args().nth(2).unwrap_or_else(|| "Nisugi".into());
    let ledger = hydra_ledger::Ledger::open(path).unwrap();
    let who = hydra_ledger::Who::new("Prime", name);
    let now = hydra_net::eastern::now();
    let words: Vec<String> = std::env::args().skip(3).collect();
    let words = if words.is_empty() {
        [
            "hours", "mind", "week", "clock", "level", "hunts", "bonus", "all",
        ]
        .iter()
        .map(|w| (*w).to_owned())
        .collect()
    } else {
        words
    };
    for w in words {
        let started = std::time::Instant::now();
        let lines = hydra_exp::run(&ledger, &who, &format!("exp {w}"), now);
        println!("=== exp {w} ({} ms)", started.elapsed().as_millis());
        match lines {
            Ok(lines) => {
                for l in lines {
                    println!(
                        "{}",
                        l.replace('\u{1}', "[")
                            .replace('\u{2}', "|")
                            .replace('\u{3}', "]")
                    );
                }
            }
            Err(e) => println!("ERR {e}"),
        }
        println!();
    }
}
