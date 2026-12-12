//! glTF 2.0 writer: one `.gltf` and one `.bin`, no dependencies.
//!
//! Deliberately minimal — positions, normals, uv, joints and weights, indices,
//! one material per primitive, embedded images — because it exists to get a
//! decoded model into a viewer (ours or Blender's) unchanged.

use crate::Scene;

/// How the write ended: the two files' sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    pub json: usize,
    pub bin: usize,
}

/// Writes `scene` as `<stem>.gltf` and `<stem>.bin`, returning what was written.
pub fn write(_scene: &Scene, _stem: &str) -> std::io::Result<Written> {
    // Filled in when the first container decodes; the signature is the contract.
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "glTF export lands with the first decoded model (milestone M2)",
    ))
}
