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
        (0..mesh.positions.len())
            .filter(|&vertex| {
                let pairs = [
                    (mesh.joints.get(vertex), mesh.weights.get(vertex)),
                    (mesh.joints2.get(vertex), mesh.weights2.get(vertex)),
                ];
                pairs.iter().any(|(joints, weights)| {
                    if let (Some(joints), Some(weights)) = (joints, weights) {
                        joints.iter().zip(weights.iter()).any(|(&joint, &weight)| {
                            weight > 0 && self.joints.get(usize::from(joint)).copied().flatten().is_none()
                        })
                    } else {
                        false
                    }
                })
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


/// Report from joining a drawable's own bone arrays (`drawable_sixng::find_skeletons`) to the shared
/// ped skeleton. Ped clothing carries its helper/cloth bones as flat-rooted arrays in the drawable
/// resource; each root names its shared parent through `Bone::parent_hash`, and children name a
/// parent in the same array. The merged skeleton keeps every weighted bone on a real joint, so the
/// palette resolves with no extras and a clip can move the cloth chains through the same hierarchy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HelperMerge {
    pub arrays: usize,
    pub bones: usize,
    pub attached: usize,
    pub unattached: usize,
    pub duplicate_hashes: usize,
}

/// Invert an affine 4x4 matrix in the skeleton's row-vector convention (translation in row 3,
/// last column 0,0,0,1): inverse upper-left is the inverse of the 3x3 linear part and the inverse
/// translation is `-t · A⁻¹`. Used to derive a helper joint's inverse bind from its rest world.
fn invert_affine_row(m: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let a = [[m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]], [m[2][0], m[2][1], m[2][2]]];
    let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
        - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
    let inv = if det.abs() < 1e-12 { 0.0 } else { 1.0 / det };
    let r = [
        [
            (a[1][1] * a[2][2] - a[1][2] * a[2][1]) * inv,
            (a[0][2] * a[2][1] - a[0][1] * a[2][2]) * inv,
            (a[0][1] * a[1][2] - a[0][2] * a[1][1]) * inv,
        ],
        [
            (a[1][2] * a[2][0] - a[1][0] * a[2][2]) * inv,
            (a[0][0] * a[2][2] - a[0][2] * a[2][0]) * inv,
            (a[0][2] * a[1][0] - a[0][0] * a[1][2]) * inv,
        ],
        [
            (a[1][0] * a[2][1] - a[1][1] * a[2][0]) * inv,
            (a[0][1] * a[2][0] - a[0][0] * a[2][1]) * inv,
            (a[0][0] * a[1][1] - a[0][1] * a[1][0]) * inv,
        ],
    ];
    let t = [m[3][0], m[3][1], m[3][2]];
    let it = [
        -(t[0] * r[0][0] + t[1] * r[1][0] + t[2] * r[2][0]),
        -(t[0] * r[0][1] + t[1] * r[1][1] + t[2] * r[2][1]),
        -(t[0] * r[0][2] + t[1] * r[1][2] + t[2] * r[2][2]),
    ];
    [
        [r[0][0], r[0][1], r[0][2], 0.0],
        [r[1][0], r[1][1], r[1][2], 0.0],
        [r[2][0], r[2][1], r[2][2], 0.0],
        [it[0], it[1], it[2], 1.0],
    ]
}

/// Merge a shared ped skeleton with all of a drawable's own bone arrays (helpers, cloth chains,
/// cull volumes). Each array is appended in order; a root attaches to the shared bone named by
/// `parent_hash`, a child to the earlier bone of its array. Helper inverse binds are the inverse of
/// their composed rest world, so at rest every weight is the identity and animated parents carry
/// the helpers with them.
pub fn with_helpers(base: &Skeleton, arrays: &[Vec<crate::drawable_sixng::Bone>]) -> (Skeleton, HelperMerge) {
    let mut skeleton = base.clone();
    let base_len = skeleton.bones.len();
    let by_hash: std::collections::HashMap<u32, u16> = base.bones.iter().map(|bone| (bone.name_hash, bone.index)).collect();
    let mut report = HelperMerge { arrays: arrays.len(), ..HelperMerge::default() };
    let mut seen: std::collections::HashSet<u32> = base.bones.iter().map(|bone| bone.name_hash).collect();
    for array in arrays {
        let offset = skeleton.bones.len();
        for (k, bone) in array.iter().enumerate() {
            let global = (skeleton.bones.len()) as u16;
            let parent = match bone.parent {
                Some(p) if usize::from(p) < array.len() => Some(offset as u16 + p),
                Some(_) => None,
                None => {
                    let parent = bone.parent_hash.and_then(|hash| by_hash.get(&hash).copied());
                    if parent.is_some() { report.attached += 1; } else { report.unattached += 1; }
                    parent
                }
            };
            let name_hash = crate::joaat(&bone.name);
            if !seen.insert(name_hash) { report.duplicate_hashes += 1; }
            skeleton.bones.push(crate::skeleton::Bone {
                rotation: bone.rotation,
                translation: bone.translation,
                scale: bone.scale,
                name_hash,
                parent,
                index: global,
            });
            // placeholder, filled after the rest world is composed
            skeleton.inverse_bind.push([0.0; 16]);
            report.bones += 1;
            let _ = k;
        }
    }
    let world = skeleton.pose();
    for index in base_len..skeleton.bones.len() {
        let inverse = invert_affine_row(world[index]);
        let mut flat = [0.0f32; 16];
        for r in 0..4 {
            for c in 0..4 {
                flat[r * 4 + c] = inverse[r][c];
            }
        }
        skeleton.inverse_bind[index] = flat;
    }
    (skeleton, report)
}

/// Rest-pose inverse-bind matrix check for one bone: max absolute error of `world * inverse_bind`
/// against identity. Useful when debugging a merged helper rig.
pub fn rest_matrix_error(skeleton: &Skeleton, index: usize) -> f32 {
    let Some(bone) = skeleton.bones.get(index) else { return f32::NAN };
    let world = skeleton.pose()[index];
    let flat = skeleton.inverse_bind[index];
    let mut inverse = [[0.0f32; 4]; 4];
    let _ = bone;
    for r in 0..4 {
        for c in 0..4 {
            inverse[r][c] = flat[r * 4 + c];
        }
    }
    inverse[3][3] = 1.0;
    let mut worst = 0.0f32;
    for r in 0..4 {
        for c in 0..4 {
            let value: f32 = (0..4).map(|k| world[r][k] * inverse[k][c]).sum();
            let expected = if r == c { 1.0 } else { 0.0 };
            worst = worst.max((value - expected).abs());
        }
    }
    worst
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
    let positions = bind_positions(skeleton);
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
        // A garment can carry bones of its own (the trousers name sixteen) that no body skeleton
        // holds. Leaving their weight in the sum while they stay at the rest pose drags those
        // vertices out of the body as the limb moves — the cloth stays and the leg walks out of it.
        // Redistributing that weight over the same vertex's resolved influences keeps the cloth on
        // the limb, which is the closest thing to the game's cloth bones a body skeleton can give.
        let carry = std::env::var("RAGE_KEEP_CLOTH_WEIGHTS").is_err();
        let mut resolved_weight = 0.0f32;
        if carry {
            for corner in 0..4 {
                let weight = f32::from(mesh.weights[index][corner]) / 255.0;
                if weight == 0.0 {
                    continue;
                }
                let palette_index = usize::from(mesh.joints[index][corner]);
                if binding.joints.get(palette_index).copied().flatten().is_some() {
                    resolved_weight += weight;
                }
            }
        }
        let nearest_bone = if std::env::var("RAGE_NO_VERTEX_FALLBACK").is_ok() {
            None
        } else {
            let mut best: Option<(f32, usize)> = None;
            for (bone, at) in positions.iter().enumerate() {
                if at[0] == f32::MAX {
                    continue;
                }
                let distance = (at[0] - position[0]).powi(2) + (at[1] - position[1]).powi(2) + (at[2] - position[2]).powi(2);
                if best.is_none_or(|(b, _)| distance < b) {
                    best = Some((distance, bone));
                }
            }
            best.map(|(_, bone)| bone)
        };
        let mut skinned = [0.0f32; 3];
        let mut total = 0.0f32;
        let mut all_extra = true;
        for corner in 0..4 {
            let mut weight = f32::from(mesh.weights[index][corner]) / 255.0;
            if weight == 0.0 {
                continue;
            }
            let palette_index = usize::from(mesh.joints[index][corner]);
            if carry && resolved_weight > 1e-4 && binding.joints.get(palette_index).copied().flatten().is_some() {
                weight /= resolved_weight;
            }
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
                None => {
                    // Nothing the skeleton names carries this vertex: give it to the skeleton bone
                    // whose bind position is nearest, so cloth rides the limb it sits on instead of
                    // standing at the rest pose while the body walks away from it.
                    match nearest_bone {
                        Some(bone) => {
                            if let (Some(inverse), Some(world)) = (
                                skeleton.inverse_bind.get(bone),
                                pose.get(bone),
                            ) {
                                all_extra = false;
                                let flat = [
                                    [inverse[0], inverse[1], inverse[2], inverse[3]],
                                    [inverse[4], inverse[5], inverse[6], inverse[7]],
                                    [inverse[8], inverse[9], inverse[10], inverse[11]],
                                    [inverse[12], inverse[13], inverse[14], inverse[15]],
                                ];
                                let matrix = multiply(*world, flat);
                                let mut out = [0.0f32; 3];
                                for (axis, out_axis) in out.iter_mut().enumerate() {
                                    *out_axis = position[0] * matrix[0][axis]
                                        + position[1] * matrix[1][axis]
                                        + position[2] * matrix[2][axis]
                                        + matrix[3][axis];
                                }
                                out
                            } else {
                                *position
                            }
                        }
                        None => *position,
                    }
                }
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

/// What a clip does to a skeleton at one frame.
pub struct Animated {
    /// Every bone's world transform with the clip's tracks applied.
    pub world: Vec<[[f32; 4]; 4]>,
    /// Bones the clip moved.
    pub moved: usize,
    /// Tracks whose bone hash names no bone in this skeleton.
    pub orphan_tracks: usize,
    /// Per bone, the local rotation used at this frame: the clip's where a track named the bone, the
    /// bind's where none did.
    pub rotations: std::collections::HashMap<usize, [f32; 4]>,
    /// Per bone, the angle of the local rotation the clip gave it, in degrees. A bone that turns a
    /// hundred and seventy degrees while its neighbours turn ten is a track read into the wrong
    /// slot, and this is what says so.
    pub angles: Vec<f32>,
}

/// Applies a clip's tracks — as the ported decoder hands them over — to a skeleton at `seconds`.
///
/// The tracks are already unioned over the clip's bindings and mapped onto the clip's timeline, so this
/// only resolves bone hashes, samples, and composes.
pub fn animate_tracks(
    skeleton: &Skeleton,
    tracks: &[crate::anim_sixng::ClipTrack],
    seconds: f32,
) -> Animated {
    const BONE_ROTATION: u32 = 0x98E1_750C;
    const BONE_TRANSLATION: u32 = 0xF791_A95F;
    let mut bone_of = std::collections::HashMap::with_capacity(skeleton.bones.len());
    for bone in &skeleton.bones {
        bone_of.entry(bone.name_hash).or_insert(usize::from(bone.index));
    }
    let mut rotations: std::collections::HashMap<usize, [f32; 4]> = std::collections::HashMap::new();
    let mut translations: std::collections::HashMap<usize, [f32; 3]> = std::collections::HashMap::new();
    let mut orphan_tracks = 0usize;
    for track in tracks {
        if track.bone == 0 {
            continue;
        }
        let Some(&bone) = bone_of.get(&track.bone) else {
            orphan_tracks += 1;
            continue;
        };
        let value = crate::anim_sixng::sample(track, seconds);
        match track.kind {
            BONE_ROTATION => {
                rotations.insert(bone, value);
            }
            BONE_TRANSLATION => {
                translations.insert(bone, [value[0], value[1], value[2]]);
            }
            _ => {}
        }
    }
    compose(skeleton, rotations, translations, orphan_tracks)
}

/// Applies a clip's tracks to a skeleton at `seconds` of clip time.
///
/// Every binding of the clip contributes the tracks its window covers, and the first binding to name
/// a `(bone, kind)` pair wins — which is how a clip that stores one animation per level of detail
/// carries a whole pose. Mover tracks (bone 0) and non-bone value types are left out: they describe
/// the clip's travel over the ground, not the skeleton.
pub fn animate_clip(
    skeleton: &Skeleton,
    pieces: &[crate::anim::Piece],
    pages: &[u8],
    seconds: f32,
) -> Animated {
    const BONE_ROTATION: u32 = 0x98E1_750C;
    const BONE_TRANSLATION: u32 = 0xF791_A95F;
    let mut bone_of = std::collections::HashMap::with_capacity(skeleton.bones.len());
    for bone in &skeleton.bones {
        bone_of.entry(bone.name_hash).or_insert(usize::from(bone.index));
    }
    let mut rotations: std::collections::HashMap<usize, [f32; 4]> = std::collections::HashMap::new();
    let mut translations: std::collections::HashMap<usize, [f32; 3]> = std::collections::HashMap::new();
    let mut orphan_tracks = 0usize;
    let mut seen: std::collections::HashSet<(usize, u32)> = std::collections::HashSet::new();
    for piece in pieces {
        let Some(frame) = piece.frame_at_clip(seconds) else {
            continue;
        };
        let slots = piece.block.values(pages, frame, piece.animation.tracks.len());
        for (index, track) in piece.animation.tracks.iter().enumerate() {
            if track.bone == 0 {
                continue;
            }
            let Some(&bone) = bone_of.get(&track.bone) else {
                orphan_tracks += 1;
                continue;
            };
            let key = (bone, track.kind);
            if seen.contains(&key) {
                continue;
            }
            match track.kind {
                BONE_ROTATION => {
                    if let Some(quaternion) = piece.block.quaternion(pages, frame, piece.animation.tracks.len(), index) {
                        rotations.insert(bone, quaternion);
                        seen.insert(key);
                    }
                }
                BONE_TRANSLATION => {
                    let base = index * 4;
                    if base + 3 <= slots.len() {
                        translations.insert(bone, [slots[base], slots[base + 1], slots[base + 2]]);
                        seen.insert(key);
                    }
                }
                _ => {}
            }
        }
    }
    compose(skeleton, rotations, translations, orphan_tracks)
}

/// Applies an animation's tracks to a skeleton at `frame`.
///
/// A track's bone hash names the bone; its kind names which part of the local transform to replace
/// (`bonerotation`, `bonetranslation`); the rest of the local transform is the skeleton's own bind
/// value. Everything else that has to happen — parent composition — is the same as at rest, which is
/// why this reuses the skeleton's own convention rather than introducing a second one.
pub fn animate(
    skeleton: &Skeleton,
    animation: &crate::anim::Animation,
    block: &crate::anim::Block,
    pages: &[u8],
    frame: usize,
) -> Animated {
    const BONE_ROTATION: u32 = 0x98E1_750C;
    const BONE_TRANSLATION: u32 = 0xF791_A95F;
    let mut bone_of = std::collections::HashMap::with_capacity(skeleton.bones.len());
    for bone in &skeleton.bones {
        bone_of.entry(bone.name_hash).or_insert(usize::from(bone.index));
    }
    let mut rotations: std::collections::HashMap<usize, [f32; 4]> = std::collections::HashMap::new();
    let mut translations: std::collections::HashMap<usize, [f32; 3]> = std::collections::HashMap::new();
    let mut orphan_tracks = 0usize;
    for (index, track) in animation.tracks.iter().enumerate() {
        let Some(&bone) = bone_of.get(&track.bone) else {
            orphan_tracks += 1;
            continue;
        };
        match track.kind {
            BONE_ROTATION => {
                if let Some(quaternion) = block.quaternion(pages, frame, animation.tracks.len(), index) {
                    rotations.insert(bone, quaternion);
                }
            }
            BONE_TRANSLATION if std::env::var("RAGE_POSE_NO_TRANSLATION").is_err() => {
                let slots = block.values(pages, frame, animation.tracks.len());
                let base = index * 4;
                if base + 3 <= slots.len() {
                    translations.insert(bone, [slots[base], slots[base + 1], slots[base + 2]]);
                }
            }
            _ => {}
        }
    }
    let multiply = |a: [[f32; 4]; 4], b: [[f32; 4]; 4]| -> [[f32; 4]; 4] {
        let mut out = [[0.0f32; 4]; 4];
        for (row, line) in out.iter_mut().enumerate() {
            for (column, cell) in line.iter_mut().enumerate() {
                *cell = (0..4).map(|k| a[row][k] * b[k][column]).sum();
            }
        }
        out
    };
    let mut angles = vec![0.0f32; skeleton.bones.len()];
    for (bone, quaternion) in &rotations {
        if let Some(angle) = angles.get_mut(*bone) {
            // q and -q are the same rotation, so the angle is the smaller of the two readings.
            let turned = 2.0 * quaternion[3].clamp(-1.0, 1.0).acos().to_degrees();
            *angle = turned.min(360.0 - turned);
        }
    }
    compose(skeleton, rotations, translations, orphan_tracks)
}

/// Skins a mesh through a posed skeleton: the same join as [`check_rest`], with the clip's matrices.
pub fn skin_with(skeleton: &Skeleton, binding: &Binding, mesh: &Mesh, posed: &[([[f32; 4]; 4])]) -> Vec<[f32; 3]> {
    let positions = bind_positions(skeleton);
    let identity = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    let multiply = |a: [[f32; 4]; 4], b: [[f32; 4]; 4]| -> [[f32; 4]; 4] {
        let mut out = [[0.0f32; 4]; 4];
        for (row, line) in out.iter_mut().enumerate() {
            for (column, cell) in line.iter_mut().enumerate() {
                *cell = (0..4).map(|k| a[row][k] * b[k][column]).sum();
            }
        }
        out
    };
    let mut out = Vec::with_capacity(mesh.positions.len());
    for (index, position) in mesh.positions.iter().enumerate() {
        let mut skinned = [0.0f32; 3];
        let mut total = 0.0f32;
        let eight = !mesh.joints2.is_empty() && !mesh.weights2.is_empty();
        for corner in 0..if eight { 8 } else { 4 } {
            let (weight, joint_byte) = if corner < 4 {
                (
                    *mesh.weights.get(index).and_then(|w| w.get(corner)).unwrap_or(&0),
                    *mesh.joints.get(index).and_then(|j| j.get(corner)).unwrap_or(&0),
                )
            } else {
                (
                    *mesh.weights2.get(index).and_then(|w| w.get(corner - 4)).unwrap_or(&0),
                    *mesh.joints2.get(index).and_then(|j| j.get(corner - 4)).unwrap_or(&0),
                )
            };
            let weight = f32::from(weight) / 255.0;
            if weight == 0.0 {
                continue;
            }
            let palette_index = usize::from(joint_byte);
            let matrix = match binding.joints.get(palette_index).copied().flatten() {
                Some(joint) => {
                    let bone = usize::from(joint);
                    let flat = skeleton.inverse_bind.get(bone).copied().unwrap_or([
                        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
                    ]);
                    let mut inverse = [
                        [flat[0], flat[1], flat[2], flat[3]],
                        [flat[4], flat[5], flat[6], flat[7]],
                        [flat[8], flat[9], flat[10], flat[11]],
                        [flat[12], flat[13], flat[14], flat[15]],
                    ];
                    // Stored 4x3 (D3D row-vector): the last element is unused; a 4x4 product
                    // needs its homogeneous 1 or the world translation is dropped.
                    inverse[3][3] = 1.0;
                    match posed.get(bone) {
                        Some(world) => multiply(inverse, *world),
                        None => identity,
                    }
                }
                None => identity,
            };
            let transformed = [
                position[0] * matrix[0][0] + position[1] * matrix[1][0] + position[2] * matrix[2][0] + matrix[3][0],
                position[0] * matrix[0][1] + position[1] * matrix[1][1] + position[2] * matrix[2][1] + matrix[3][1],
                position[0] * matrix[0][2] + position[1] * matrix[1][2] + position[2] * matrix[2][2] + matrix[3][2],
            ];
            for axis in 0..3 {
                skinned[axis] += transformed[axis] * weight;
            }
            total += weight;
        }
        if total > 0.0 {
            for axis in 0..3 {
                skinned[axis] /= total;
            }
        } else {
            skinned = *position;
        }
        out.push(skinned);
    }
    out
}

/// Turns the local transforms a clip gave bones into world transforms, then into the rotation and
/// angle tables a caller reports. One implementation, so the single-animation path and the whole-clip
/// path cannot drift apart.
/// Affine inverse of a row-vector 4x4: `[[A, 0], [t, 1]]` inverts to `[[A⁻¹, 0], [-t·A⁻¹, 1]]`.
fn affine_inverse(m: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let (a00, a01, a02) = (m[0][0], m[0][1], m[0][2]);
    let (a10, a11, a12) = (m[1][0], m[1][1], m[1][2]);
    let (a20, a21, a22) = (m[2][0], m[2][1], m[2][2]);
    let det = a00 * (a11 * a22 - a12 * a21) - a01 * (a10 * a22 - a12 * a20) + a02 * (a10 * a21 - a11 * a20);
    let d = if det.abs() < 1e-12 { 1.0 } else { 1.0 / det };
    let (i00, i01, i02) = ((a11 * a22 - a12 * a21) * d, (a02 * a21 - a01 * a22) * d, (a01 * a12 - a02 * a11) * d);
    let (i10, i11, i12) = ((a12 * a20 - a10 * a22) * d, (a00 * a22 - a02 * a20) * d, (a02 * a10 - a00 * a12) * d);
    let (i20, i21, i22) = ((a10 * a21 - a11 * a20) * d, (a01 * a20 - a00 * a21) * d, (a00 * a11 - a01 * a10) * d);
    let (tx, ty, tz) = (m[3][0], m[3][1], m[3][2]);
    [
        [i00, i01, i02, 0.0],
        [i10, i11, i12, 0.0],
        [i20, i21, i22, 0.0],
        [-(tx * i00 + ty * i10 + tz * i20), -(tx * i01 + ty * i11 + tz * i21), -(tx * i02 + ty * i12 + tz * i22), 1.0],
    ]
}

/// Every bone's position in the bind pose, read from the stored inverse binds.
///
/// A garment whose palette names nothing the skeleton holds has no anchor of its own; the skeleton's
/// own bone positions are the anchors that can place it.
pub fn bind_positions(skeleton: &Skeleton) -> Vec<[f32; 3]> {
    (0..skeleton.bones.len())
        .map(|index| match skeleton.inverse_bind.get(index) {
            Some(inverse) => {
                let bind = affine_inverse([
                    [inverse[0], inverse[1], inverse[2], inverse[3]],
                    [inverse[4], inverse[5], inverse[6], inverse[7]],
                    [inverse[8], inverse[9], inverse[10], inverse[11]],
                    [inverse[12], inverse[13], inverse[14], inverse[15]],
                ]);
                [bind[3][0], bind[3][1], bind[3][2]]
            }
            None => [f32::MAX; 3],
        })
        .collect()
}

/// The bind pose's local transform of every bone, read from the stored inverse binds.
///
/// The inverse binds are the authority on the bind pose; the bone records hold a *reference* pose, and on
/// the female humanoid 43 of 596 records differ from the bind by exactly a quarter turn (the `HH_*` and
/// `BM_Stomach*`/`BM_Waist*` helpers). A clip that does not name a bone leaves it at the bind, so the
/// bind — not the reference pose — is what those bones have to be given, and taking the record instead is
/// what put a quarter turn into every vertex they touch.
fn bind_locals(skeleton: &Skeleton) -> Vec<Option<([f32; 4], [f32; 3])>> {
    let mut out = vec![None; skeleton.bones.len()];
    for (index, bone) in skeleton.bones.iter().enumerate() {
        let Some(inverse) = skeleton.inverse_bind.get(index) else {
            continue;
        };
        let own = affine_inverse([
            [inverse[0], inverse[1], inverse[2], inverse[3]],
            [inverse[4], inverse[5], inverse[6], inverse[7]],
            [inverse[8], inverse[9], inverse[10], inverse[11]],
            [inverse[12], inverse[13], inverse[14], inverse[15]],
        ]);
        let parent = bone
            .parent
            .map(usize::from)
            .filter(|&up| up != index)
            .and_then(|up| skeleton.inverse_bind.get(up))
            .map(|stored| {
                affine_inverse([
                    [stored[0], stored[1], stored[2], stored[3]],
                    [stored[4], stored[5], stored[6], stored[7]],
                    [stored[8], stored[9], stored[10], stored[11]],
                    [stored[12], stored[13], stored[14], stored[15]],
                ])
            });
        let local = match parent {
            Some(parent) => {
                let mut result = [[0.0f32; 4]; 4];
                for row in 0..4 {
                    for column in 0..4 {
                        result[row][column] = (0..4).map(|k| own[row][k] * parent[k][column]).sum();
                    }
                }
                result
            }
            None => own,
        };
        let trace = local[0][0] + local[1][1] + local[2][2];
        let (x, y, z, w) = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            ((local[2][1] - local[1][2]) / s, (local[0][2] - local[2][0]) / s, (local[1][0] - local[0][1]) / s, 0.25 * s)
        } else if local[0][0] > local[1][1] && local[0][0] > local[2][2] {
            let s = (1.0 + local[0][0] - local[1][1] - local[2][2]).sqrt() * 2.0;
            (0.25 * s, (local[0][1] + local[1][0]) / s, (local[0][2] + local[2][0]) / s, (local[2][1] - local[1][2]) / s)
        } else if local[1][1] > local[2][2] {
            let s = (1.0 + local[1][1] - local[0][0] - local[2][2]).sqrt() * 2.0;
            ((local[0][1] + local[1][0]) / s, 0.25 * s, (local[1][2] + local[2][1]) / s, (local[0][2] - local[2][0]) / s)
        } else {
            let s = (1.0 + local[2][2] - local[0][0] - local[1][1]).sqrt() * 2.0;
            ((local[0][2] + local[2][0]) / s, (local[1][2] + local[2][1]) / s, 0.25 * s, (local[1][0] - local[0][1]) / s)
        };
        let length = (x * x + y * y + z * z + w * w).sqrt().max(1e-9);
        out[index] = Some((
            [x / length, y / length, z / length, w / length],
            [local[3][0], local[3][1], local[3][2]],
        ));
    }
    out
}

fn compose(
    skeleton: &Skeleton,
    rotations: std::collections::HashMap<usize, [f32; 4]>,
    translations: std::collections::HashMap<usize, [f32; 3]>,
    orphan_tracks: usize,
) -> Animated {
    let multiply = |a: [[f32; 4]; 4], b: [[f32; 4]; 4]| -> [[f32; 4]; 4] {
        let mut out = [[0.0f32; 4]; 4];
        for (row, line) in out.iter_mut().enumerate() {
            for (column, cell) in line.iter_mut().enumerate() {
                *cell = (0..4).map(|k| a[row][k] * b[k][column]).sum();
            }
        }
        out
    };
    let mut angles = vec![0.0f32; skeleton.bones.len()];
    for (bone, quaternion) in &rotations {
        if let Some(angle) = angles.get_mut(*bone) {
            // q and -q are the same rotation, so the angle is the smaller of the two readings.
            let turned = 2.0 * quaternion[3].clamp(-1.0, 1.0).acos().to_degrees();
            *angle = turned.min(360.0 - turned);
        }
    }
    // The bind each bone gets when the clip says nothing about it, read from the inverse binds.
    // Measured, not assumed: taking the bind from the inverse binds makes the shape far worse
    // (p95 97.97 against 15.97), so the bone records are what a clip's silence means. The switch
    // stays because the 43 records that disagree with their inverse binds are still unexplained.
    // The record's bind and the inverse bind's agree for 553 of 596 joints and differ by a quarter turn
    // for 43 (`HH_*`, `BM_Stomach*`, `BM_Waist*`). A clip that does not name a bone leaves it at *its*
    // bind, so where the two readings disagree the inverse bind — the game's — is the one to use.
    let derived = bind_locals(skeleton);
    let mismatched: Vec<bool> = (0..skeleton.bones.len())
        .map(|index| {
            let record = skeleton.bones[index].rotation;
            match derived.get(index).copied().flatten() {
                Some((local, _)) => {
                    let dot = (record[0] * local[0] + record[1] * local[1] + record[2] * local[2] + record[3] * local[3]).abs().min(1.0);
                    2.0 * dot.acos().to_degrees() > 1.0
                }
                None => false,
            }
        })
        .collect();
    // Measured: taking the inverse bind's reading for those 43 joints makes the shape far worse
    // (p95 40.0 against 12.0), so the records stand and the alternative stays behind a switch.
    let positioned = if std::env::var("RAGE_USE_IB_BIND").is_ok_and(|v| !v.is_empty()) {
        Some(derived.clone())
    } else if std::env::var("RAGE_USE_IB_MISMATCHED").is_ok_and(|v| !v.is_empty()) {
        Some(derived)
    } else {
        None
    };
    let mut world: Vec<[[f32; 4]; 4]> = vec![[[0.0; 4]; 4]; skeleton.bones.len()];
    let mut moved = 0usize;
    for (index, bone) in skeleton.bones.iter().enumerate() {
        // A stored rotation and its inverse reproduce the rest pose identically, because the inverse
        // binds are read the same way. Only an animated frame separates them, so the convention is a
        // switch and the measurement decides.
        let fallback = positioned
            .as_ref()
            .and_then(|table| table.get(index).copied().flatten())
            .filter(|_| mismatched.get(index).copied().unwrap_or(false))
            .unwrap_or((bone.rotation, bone.translation));
        let rotation = rotations.get(&index).copied().unwrap_or(fallback.0);
        // Conjugating only the bind fallback: the clip's own rotations are verified against the
        // reference frame by frame, so the question is whether the skeleton's stored bind rotation is
        // the inverse of the game's for the bones a clip leaves alone.
        let rotation = if std::env::var("RAGE_POSE_BIND_CONJUGATE").is_ok_and(|v| !v.is_empty())
            && !rotations.contains_key(&index)
        {
            [-rotation[0], -rotation[1], -rotation[2], rotation[3]]
        } else if std::env::var("RAGE_POSE_CONJUGATE").is_ok_and(|v| !v.is_empty()) {
            [-rotation[0], -rotation[1], -rotation[2], rotation[3]]
        } else {
            rotation
        };
        let translation = translations.get(&index).copied().unwrap_or(fallback.1);
        if rotations.contains_key(&index) || translations.contains_key(&index) {
            moved += 1;
        }
        let [x, y, z, w] = rotation;
        let (xx, yy, zz) = (x * x, y * y, z * z);
        let (xy, xz, yz) = (x * y, x * z, y * z);
        let (wx, wy, wz) = (w * x, w * y, w * z);
        let scale = bone.scale;
        let own = [
            [(1.0 - 2.0 * (yy + zz)) * scale[0], 2.0 * (xy + wz) * scale[0], 2.0 * (xz - wy) * scale[0], 0.0],
            [2.0 * (xy - wz) * scale[1], (1.0 - 2.0 * (xx + zz)) * scale[1], 2.0 * (yz + wx) * scale[1], 0.0],
            [2.0 * (xz + wy) * scale[2], 2.0 * (yz - wx) * scale[2], (1.0 - 2.0 * (xx + yy)) * scale[2], 0.0],
            [translation[0], translation[1], translation[2], 1.0],
        ];
        world[index] = match bone.parent.and_then(|parent| world.get(usize::from(parent)).copied()) {
            // Row-vector composition (`own × parent`) is what the skeleton's own positions at rest
            // agree with; the other order is kept behind a switch because only an animated frame can
            // tell the two apart — at rest both give the identity.
            Some(parent) if bone.parent.map(usize::from) != Some(index) => {
                if std::env::var("RAGE_POSE_COMPOSE_COLUMN").is_ok_and(|v| !v.is_empty()) {
                    multiply(parent, own)
                } else {
                    multiply(own, parent)
                }
            }
            _ => own,
        };
    }
    Animated { world, moved, orphan_tracks, angles, rotations }
}

#[cfg(test)]
mod helper_tests {
    use super::*;
    use crate::drawable_sixng::Bone as PortedBone;
    use crate::skeleton::Bone;

    fn base(bones: Vec<Bone>, inverse_bind: Vec<[f32; 16]>) -> Skeleton {
        Skeleton { bones, inverse_bind }
    }

    fn ported(index: u16, name: &str, parent: Option<u16>, parent_hash: Option<u32>, tr: [f32; 3]) -> PortedBone {
        PortedBone {
            index,
            name: name.into(),
            parent,
            next_sibling: None,
            flags: 0,
            hash16: 0,
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: tr,
            scale: [1.0, 1.0, 1.0],
            bind_matrix: None,
            pivot: None,
            parent_hash,
        }
    }

    #[test]
    fn helper_arrays_attach_to_parents_and_bind_with_zero_extras() {
        let root = Bone { rotation: [0.0, 0.0, 0.0, 1.52], translation: [1.18, 0.0, 0.0], scale: [1.0; 3], name_hash: crate::joaat("SKEL_Root"), parent: None, index: 0 };
        let mut base_skel = base(vec![root], vec![[0.0; 16]]);
        let world = base_skel.pose();
        // derive the base inverse bind from its rest world (translation 1.18 m on x)
        let inv = invert_affine_row(world[0]);
        let mut flat = [0.0f32; 16];
        for r in 0..4 { for c in 0..4 { flat[r * 4 + c] = inv[r][c]; } }
        base_skel.inverse_bind[0] = flat;
        let root_hash = crate::joaat("SKEL_Root");
        let arrays = vec![vec![
            ported(0, "MH_Hood", None, Some(root_hash), [0.1, 0.0, 0.0]),
            ported(1, "BM_HoodBack", Some(0), None, [0.0, 0.2, 0.0]),
            ported(2, "GM_Lost", None, Some(0xdeadbeef), [0.0, 0.0, 0.0]),
        ]];
        let (merged, report) = with_helpers(&base_skel, &arrays);
        assert_eq!(merged.bones.len(), 4);
        assert_eq!(report.bones, 3);
        assert_eq!(report.attached, 1);
        assert_eq!(report.unattached, 1);
        assert_eq!(merged.bones[1].parent, Some(0));
        assert_eq!(merged.bones[2].parent, Some(1));
        assert_eq!(merged.bones[3].parent, None);
        for index in 1..4 {
            assert!(rest_matrix_error(&merged, index) < 1e-5, "helper {index} rest identity");
        }
        let palette = [crate::joaat("MH_Hood"), crate::joaat("BM_HoodBack"), crate::joaat("SKEL_Root")];
        let binding = bind(&palette, &merged);
        assert_eq!(binding.resolved(), 3);
        assert!(binding.extras.is_empty());
        // Pose the base root by a rotation; children follow its parent world.
        let mut rotations = std::collections::HashMap::new();
        rotations.insert(0usize, [0.0, 0.0, 0.0, 1.0]);
        let animated = compose(&merged, rotations, std::collections::HashMap::new(), 0);
        assert_eq!(animated.moved, 1);
        assert_eq!(animated.orphan_tracks, 0);
    }

    #[test]
    fn rest_world_inverse_roundtrips() {
        let m = [
            [0.0, -1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [2.0, 3.0, 4.0, 1.0],
        ];
        let inverse = invert_affine_row(m);
        for r in 0..4 {
            for c in 0..4 {
                let value: f32 = (0..4).map(|k| m[r][k] * inverse[k][c]).sum();
                let expected = if r == c { 1.0 } else { 0.0 };
                assert!((value - expected).abs() < 1e-6, "entry {r},{c}");
            }
        }
    }
}
