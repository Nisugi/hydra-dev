//! The page's own tests, in Node (`assets/*.test.mjs`): the workspace's
//! layout and the page's lines. Run when Node is on this computer, and said
//! to be skipped when it is not.

#[test]
fn the_pages_own_tests_pass() {
    let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/assets");
    let Ok(ran) = std::process::Command::new("node")
        .arg("--test")
        .current_dir(assets)
        .output()
    else {
        eprintln!("Node is not on this computer: the page's own tests are skipped");
        return;
    };
    assert!(
        ran.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
}
