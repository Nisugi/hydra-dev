//! Scratch: the flare names whose every line names no owner.
#![allow(clippy::all, missing_docs)]
fn main() {
    let d = hydra_model::state::combat::defs::defs();
    let mut names: Vec<String> = ["flare", "flare_mirror"]
        .into_iter()
        .flat_map(|f| d.family(f))
        .map(|def| def.name.clone())
        .collect();
    names.sort();
    names.dedup();
    let out: Vec<String> = names
        .into_iter()
        .filter(|n| !d.names_its_owner(n))
        .collect();
    println!("{}", out.len());
    println!("{}", out.join(" "));
}
