//! The commit Hydra is built from, for `.version`: `HYDRA_COMMIT`, its
//! short hash with `+` after it when the work tree had changes, or empty
//! when git cannot say.

use std::process::Command;

fn main() {
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    let commit = git(&["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    let changed = git(&["status", "--porcelain", "--untracked-files=no"])
        .is_some_and(|status| !status.is_empty());
    let commit = if changed && !commit.is_empty() {
        format!("{commit}+")
    } else {
        commit
    };
    println!("cargo:rustc-env=HYDRA_COMMIT={commit}");
    // Built again when the commit moves or a file changes.
    if let Some(top) = git(&["rev-parse", "--show-toplevel"]) {
        println!("cargo:rerun-if-changed={top}/.git/HEAD");
        println!("cargo:rerun-if-changed={top}/.git/index");
        if let Some(head) = git(&["symbolic-ref", "-q", "HEAD"]) {
            println!("cargo:rerun-if-changed={top}/.git/{head}");
        }
    }
}
