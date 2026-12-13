//! Reading the OBJ files the decoders write, so a mesh can be looked at before a container can be
//! opened end to end.

use crate::render::Corner;

/// Reads one OBJ: `v`, `vt`, `vn` and `f` with any of `v`, `v/vt`, `v//vn`, `v/vt/vn`. Faces are
/// triangulated by fan, which is what our writer emits and what every exporter emits for convex
/// polygons.
pub fn parse(text: &str) -> Vec<Corner> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut corners: Vec<Corner> = Vec::new();

    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let values: Vec<f32> = parts.filter_map(|v| v.parse().ok()).collect();
                if values.len() >= 3 {
                    positions.push([values[0], values[1], values[2]]);
                }
            }
            Some("vt") => {
                let values: Vec<f32> = parts.filter_map(|v| v.parse().ok()).collect();
                if values.len() >= 2 {
                    uvs.push([values[0], values[1]]);
                }
            }
            Some("vn") => {
                let values: Vec<f32> = parts.filter_map(|v| v.parse().ok()).collect();
                if values.len() >= 3 {
                    normals.push([values[0], values[1], values[2]]);
                }
            }
            Some("f") => {
                let corners_of_face: Vec<Corner> = parts
                    .map(|token| {
                        let mut fields = token.split('/');
                        let position = field(fields.next()).and_then(|i| positions.get(i.saturating_sub(1)).copied()).unwrap_or_default();
                        let uv = field(fields.next()).and_then(|i| uvs.get(i.saturating_sub(1)).copied()).unwrap_or_default();
                        let normal = field(fields.next()).and_then(|i| normals.get(i.saturating_sub(1)).copied()).unwrap_or_default();
                        Corner { position, normal, uv }
                    })
                    .collect();
                for triangle in corners_of_face.windows(3) {
                    corners.extend_from_slice(&[triangle[0], triangle[1], triangle[2]]);
                }
                if corners_of_face.len() == 4 {
                    // `windows(3)` already emitted two of the four; the quad's last fan triangle
                    // would be a duplicate here, so nothing more is owed.
                }
            }
            _ => {}
        }
    }
    corners
}

/// One index field of a face token, or `None` when it is empty (`v//vn`).
fn field(text: Option<&str>) -> Option<usize> {
    let text = text?;
    if text.is_empty() {
        return None;
    }
    text.parse().ok()
}

/// The axis-aligned box and its centre, for framing a camera.
pub fn bounds(corners: &[Corner]) -> ([f32; 3], [f32; 3]) {
    let mut minimum = [f32::INFINITY; 3];
    let mut maximum = [f32::NEG_INFINITY; 3];
    for corner in corners {
        for axis in 0..3 {
            minimum[axis] = minimum[axis].min(corner.position[axis]);
            maximum[axis] = maximum[axis].max(corner.position[axis]);
        }
    }
    if minimum[0].is_infinite() {
        return ([0.0; 3], [0.0; 3]);
    }
    (minimum, maximum)
}
