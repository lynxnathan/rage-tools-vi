//! Binding a mesh to a skeleton: which palette entry is which joint, and what to do with the rest.
//!
//! A model names its bones by `joaat32` in a local palette, ascending, and a vertex's joint index
//! points into that palette. A skeleton names its bones the same way, so the binding is a join — and
//! where the join fails, the answer is not a guess: a garment's own cloth and accessory bones are
//! **not** in the humanoid skeleton (151 `MH_*` anchors are, the garments' cloth chains are not), so
//! they become **extra joints** that keep the rest pose. That is the same rule the community's
//! exporter follows, and it is the only one that leaves the bind shape untouched while still letting
//! every weighted vertex resolve to something.

use crate::mesh::Mesh;
use crate::skeleton::Skeleton;

/// Which joint each palette entry binds to.
#[derive(Clone, Debug, Default)]
pub struct Binding {
    /// Per palette index: the skeleton's bone index, or `None` when the skeleton does not name it.
    pub joints: Vec<Option<u16>>,
    /// Palette indices that became extras, in palette order.
    pub extras: Vec<usize>,
    /// How many bones the skeleton had.
    pub bones: usize,
}

impl Binding {
    /// How many palette entries bound to a real bone.
    pub fn resolved(&self) -> usize {
        self.joints.iter().filter(|joint| joint.is_some()).count()
    }

    /// How many vertices put weight on an extra joint.
    pub fn vertices_with_extras(&self, mesh: &Mesh) -> usize {
        if mesh.joints.len() != mesh.weights.len() {
            return 0;
        }
        mesh.joints
            .iter()
            .zip(mesh.weights.iter())
            .filter(|(joints, weights)| {
                joints
                    .iter()
                    .zip(weights.iter())
                    .any(|(&joint, &weight)| weight > 0 && self.joints.get(usize::from(joint)).copied().flatten().is_none())
            })
            .count()
    }
}

/// Joins a model's palette to a skeleton by name hash.
pub fn bind(palette: &[u32], skeleton: &Skeleton) -> Binding {
    let mut by_hash: std::collections::HashMap<u32, u16> = std::collections::HashMap::with_capacity(skeleton.bones.len());
    for bone in &skeleton.bones {
        by_hash.entry(bone.name_hash).or_insert(bone.index);
    }
    let joints: Vec<Option<u16>> = palette.iter().map(|hash| by_hash.get(hash).copied()).collect();
    let extras: Vec<usize> = joints
        .iter()
        .enumerate()
        .filter(|(_, joint)| joint.is_none())
        .map(|(index, _)| index)
        .collect();
    Binding { joints, extras, bones: skeleton.bones.len() }
}

/// What a bind-pose check found: how far the skinned vertices moved from where the mesh puts them.
#[derive(Clone, Debug, Default)]
pub struct RestCheck {
    pub vertices: usize,
    pub worst_metres: f32,
    /// Vertices whose weights are entirely on extra joints — those must not move at all.
    pub all_extra: usize,
}

/// Skins every vertex at the skeleton's **rest pose** and compares with the mesh.
///
/// At rest, each bone's `pose × inverse_bind` is the identity, so a correctly bound vertex lands
/// exactly where the mesh states it. An extra joint is the same identity by definition. A number
/// that is not ~0 means the palette join or the matrix convention is wrong, and it is the check that
/// has to pass before anything is animated.
pub fn check_rest(skeleton: &Skeleton, binding: &Binding, mesh: &Mesh) -> RestCheck {
    let mut check = RestCheck::default();
    if mesh.joints.len() != mesh.positions.len() || mesh.weights.len() != mesh.positions.len() {
        return check;
    }
    let pose = skeleton.pose();
    let multiply = |a: [[f32; 4]; 4], b: [[f32; 4]; 4]| -> [[f32; 4]; 4] {
        let mut out = [[0.0f32; 4]; 4];
        for (row, line) in out.iter_mut().enumerate() {
            for (column, cell) in line.iter_mut().enumerate() {
                *cell = (0..4).map(|k| a[row][k] * b[k][column]).sum();
            }
        }
        out
    };
    for (index, position) in mesh.positions.iter().enumerate() {
        let mut skinned = [0.0f32; 3];
        let mut total = 0.0f32;
        let mut all_extra = true;
        for corner in 0..4 {
            let weight = f32::from(mesh.weights[index][corner]) / 255.0;
            if weight == 0.0 {
                continue;
            }
            let palette_index = usize::from(mesh.joints[index][corner]);
            // A palette entry that bound becomes its joint's rest transform (the identity, up to
            // the stored inverses' precision); an extra leaves the vertex where it is.
            let transformed = match binding.joints.get(palette_index).copied().flatten() {
                Some(joint) => {
                    all_extra = false;
                    let bone = usize::from(joint);
                    // The stored inverse bind is one flat 4×4, row-major.
                    let Some(inverse) = skeleton.inverse_bind.get(bone) else {
                        continue;
                    };
                    let flat = [
                        [inverse[0], inverse[1], inverse[2], inverse[3]],
                        [inverse[4], inverse[5], inverse[6], inverse[7]],
                        [inverse[8], inverse[9], inverse[10], inverse[11]],
                        [inverse[12], inverse[13], inverse[14], inverse[15]],
                    ];
                    let matrix = match pose.get(bone) {
                        Some(world) => multiply(*world, flat),
                        None => continue,
                    };
                    // Row-vector convention: p' = [x y z 1] × M, so each axis is the column.
                    let mut out = [0.0f32; 3];
                    for (axis, out_axis) in out.iter_mut().enumerate() {
                        *out_axis = position[0] * matrix[0][axis]
                            + position[1] * matrix[1][axis]
                            + position[2] * matrix[2][axis]
                            + matrix[3][axis];
                    }
                    out
                }
                None => *position,
            };
            for axis in 0..3 {
                skinned[axis] += transformed[axis] * weight;
            }
            total += weight;
        }
        if total == 0.0 {
            continue;
        }
        let inverse = 1.0 / total;
        let mut delta = 0.0f32;
        for axis in 0..3 {
            delta = delta.max((skinned[axis] * inverse - position[axis]).abs());
        }
        check.vertices += 1;
        check.worst_metres = check.worst_metres.max(delta);
        if all_extra {
            check.all_extra += 1;
        }
    }
    check
}
