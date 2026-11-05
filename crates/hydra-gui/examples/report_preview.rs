//! Preview: the Reports pane drawn over a report from a ledger copy, saved
//! as a picture. `report_preview <ledger.db> <character> <out folder> <exp words>...`
#![allow(clippy::all, clippy::unwrap_used, clippy::expect_used, missing_docs)]
use egui_kittest::Harness;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap();
    let name = args.next().unwrap();
    let out = std::path::PathBuf::from(args.next().unwrap());
    let ledger = hydra_ledger::Ledger::open(path).unwrap();
    let instance = std::env::var("HYDRA_INSTANCE").unwrap_or_else(|_| "Prime".into());
    let who = hydra_ledger::Who::new(instance, name);
    let now = hydra_net::eastern::now();
    std::fs::create_dir_all(&out).unwrap();
    for words in args {
        let report = if words.starts_with("cstats") {
            hydra_combat_log::run_report(&ledger, &who, &words)
        } else if words.starts_with("silver") {
            hydra_silver::run_report(&ledger, &who, &words, now)
        } else if words.starts_with("rewards") {
            hydra_rewards::run_report(&ledger, &who, &words, now)
        } else if words.starts_with("enhancives") {
            hydra_enhancives::run_report(&ledger, &who, &words, now)
        } else if words.starts_with("loot") {
            hydra_loot::run(&ledger, &who, &words, now)
                .map(|lines| hydra_combat_log::Out::from_text(&lines))
        } else {
            hydra_exp::run_report(&ledger, &who, &format!("exp {words}"), now)
        }
        .unwrap_or_else(|why| hydra_report::Report::from_lines(vec![why]));
        let mut harness = Harness::builder()
            .with_size((900.0, 1200.0))
            .build_ui_state(
                |ui, state: &mut (hydra_report::Report, Option<(usize, usize, bool)>)| {
                    egui::Frame::NONE.inner_margin(10.0).show(ui, |ui| {
                        let (report, sort) = state;
                        let _ = hydra_gui::preview::report_pane(ui, report, sort);
                    });
                },
                (report, None),
            );
        harness.run();
        harness.fit_contents();
        let image = harness.render().expect("drawn");
        let file = out.join(format!("{}.png", words.replace([' ', '#'], "_")));
        image.save(&file).unwrap();
        println!("{}", file.display());
    }
}
