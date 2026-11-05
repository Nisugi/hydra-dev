//! Audit: every report timed against a ledger, its lines written out.
#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used,
    missing_docs
)]
use std::io::Write;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let out = std::env::args().nth(2).unwrap();
    let ledger = hydra_ledger::Ledger::open(path).unwrap();
    let who = hydra_ledger::Who {
        instance: "Prime".into(),
        character: "Nisugi".into(),
    };
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap();
    let mut cmds: Vec<String> = Vec::new();
    for w in [
        "session",
        "today",
        "hour",
        "daily",
        "last",
        "instant",
        "timing",
        "level",
        "favor",
        "resource",
        "suffused",
        "report \"2026-10-28 00:00\" \"2026-10-29 00:00\"",
    ] {
        cmds.push(format!("exp {w}"));
    }
    for w in ["", "all", "store"] {
        cmds.push(format!("rewards {w}"));
    }
    for w in ["", "all"] {
        cmds.push(format!("silver {w}"));
    }
    for w in [
        "",
        "all",
        "creatures",
        "cap",
        "gems",
        "dust",
        "keys",
        "legendary",
    ] {
        cmds.push(format!("loot {w}"));
    }
    let combat = [
        "sessions",
        "abilities",
        "attacks",
        "creatures",
        "def",
        "hp",
        "blind",
        "control",
        "family",
        "aim",
        "accuracy",
        "ttk",
        "compare",
        "barkskin",
        "intercepts",
        "effects",
        "gear",
    ];
    for w in combat {
        cmds.push(format!("cstats {w}"));
    }
    for w in combat {
        cmds.push(format!("cstats {w} all"));
    }
    cmds.push("cstats creature 1150514256".into());
    cmds.push("cstats creature full 1150514256".into());
    cmds.push("cstats attack 643111".into());
    cmds.push("cstats tree 643111".into());
    cmds.push("cstats 1027".into());
    cmds.push("cstats flare chameleon_shroud effects".into());
    cmds.push("cstats effect empowered all".into());
    cmds.push("cstats effect hypothermia all".into());
    cmds.push("cstats flare chameleon_shroud items".into());
    cmds.push("cstats flare reckoning effects".into());
    cmds.push("cstats flare fire_gef items".into());
    let reader = ledger.reader().unwrap();
    let flares = hydra_combat_log::flare_names(reader.connection(), &who).unwrap();
    for f in &flares {
        cmds.push(format!("cstats flare {f}"));
    }
    let mut file = std::fs::File::create(&out).unwrap();
    for cmd in cmds {
        let t = std::time::Instant::now();
        let word = cmd.split_whitespace().next().unwrap_or("");
        let r = match word {
            "exp" => hydra_exp::run(&ledger, &who, &cmd, now),
            "rewards" => hydra_rewards::run(&ledger, &who, &cmd, now),
            "silver" => hydra_silver::run(&ledger, &who, &cmd, now),
            "loot" => hydra_loot::run(&ledger, &who, &cmd, now),
            "enhancives" => hydra_enhancives::run(&ledger, &who, &cmd, now),
            _ => hydra_combat_log::run(&ledger, &who, &cmd),
        };
        let ms = t.elapsed().as_millis();
        println!("{ms:>8} ms  {cmd}");
        writeln!(file, "\n===== {cmd}  ({ms} ms)").unwrap();
        match r {
            Ok(lines) => {
                for l in lines {
                    writeln!(
                        file,
                        "{}",
                        l.replace('\u{1}', "[")
                            .replace('\u{2}', "|")
                            .replace('\u{3}', "]")
                    )
                    .unwrap();
                }
            }
            Err(e) => writeln!(file, "ERR: {e}").unwrap(),
        }
    }
}
