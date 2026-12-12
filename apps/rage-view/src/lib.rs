//! The viewer's own crate: the scene it draws, the camera, and (later) the tools.
//!
//! Kept apart from `main.rs` so a future headless renderer — a screenshot for the
//! journal — is the same code as the window.

use rage_scene::Scene;

/// One decoded model, ready to draw.
pub struct Model {
    pub scene: Scene,
    pub name: String,
}

#[cfg(feature = "gui")]
pub fn run(archive: &str) {
    // The makepad app lands with the first decoded container (M1/M2): its job is an
    // orbit camera over `Model` and a list of the meshes in the archive.
    eprintln!("rage-view: gui feature is on, but the app is not wired yet ({archive})");
}

#[cfg(not(feature = "gui"))]
pub fn run(archive: &str) {
    let _ = archive;
}
