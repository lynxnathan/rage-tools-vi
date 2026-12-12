//! `rage-view`: a character model, on screen.
//!
//! Milestone M2/M3 of the plan: open one container out of an archive, decode it to
//! the neutral scene (`rage-scene`), and draw it with an orbit camera. Until the
//! gui feature is on, the binary explains what it needs and exits — the workspace
//! builds without makepad's system dependencies.

use std::env;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let archive = args.first().map(String::as_str).unwrap_or("<archive.rpf>");
    #[cfg(not(feature = "gui"))]
    {
        let _ = archive;
        eprintln!(
            "rage-view: built without the `gui` feature.\n\
             Build it in this folder with:  cargo run --features gui -- <archive.rpf>\n\
             (makepad needs build-essential, libx11, libxkbcommon, wayland, mesa: see tools/linux_deps.sh in makepad)"
        );
    }
    #[cfg(feature = "gui")]
    {
        rage_view::run(archive);
    }
}
