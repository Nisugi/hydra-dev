//! The commit Hydra is built from, for `.version`: `HYDRA_COMMIT`, its
//! short hash with `+` after it when the work tree had changes, or empty
//! when git cannot say.
//!
//! And the version Hydra calls itself, for `.version` and for looking for
//! a newer release: `HYDRA_VERSION`, Cargo's version unless the build is
//! told another in the variable of that name. A build told an older one,
//! such as `0.1.0-beta.1.v2`, is offered the release above it, which is how
//! updating is tried before a release goes out.

use std::process::Command;

fn main() {
    let version = std::env::var("HYDRA_VERSION")
        .ok()
        .filter(|version| !version.trim().is_empty())
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=HYDRA_VERSION={}", version.trim());
    println!("cargo:rerun-if-env-changed=HYDRA_VERSION");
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
