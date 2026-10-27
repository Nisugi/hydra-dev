//! hydra.exe's own icon, Hydra's badge, built into it on Windows: what
//! Explorer and the Start menu show, and what the taskbar shows for a
//! window that sets only its small icon. Elsewhere there is nothing to do:
//! the Mac app carries the badge in its bundle, and every window sets it.

fn main() {
    println!("cargo:rerun-if-changed=hydra.rc");
    println!("cargo:rerun-if-changed=assets/hydra.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // A machine with no resource compiler builds Hydra without its icon,
    // and says so, rather than not at all.
    if let Err(why) = embed_resource::compile("hydra.rc", embed_resource::NONE).manifest_optional()
    {
        println!("cargo:warning=hydra.exe is built without its icon: {why}");
    }
}
