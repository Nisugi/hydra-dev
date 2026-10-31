//! Probe: a recording imported into a scratch ledger.
#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used,
    missing_docs
)]
fn main() {
    let data = std::env::args().nth(1).unwrap();
    let files: Vec<String> = std::env::args().skip(2).collect();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        hydra_import::import(std::path::Path::new(&data), &files, &mut |line| {
            println!("{line}")
        })
        .await
        .unwrap();
    });
}
