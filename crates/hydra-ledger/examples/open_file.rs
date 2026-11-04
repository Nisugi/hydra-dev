//! Open a ledger file by path and say what opening it did:
//! `cargo run -p hydra-ledger --example open_file -- <path>`.
fn main() {
    let Some(path) = std::env::args().nth(1) else {
        println!("a path to a ledger file is needed");
        return;
    };
    match hydra_ledger::Ledger::open(&path) {
        Ok(_) => println!("opened"),
        Err(e) => println!("failed: {e}"),
    }
}
