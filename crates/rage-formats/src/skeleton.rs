//! A character's skeleton: the bones a fragment's drawable points at.
//!
//! The header at the drawable's `0x18` pointer holds the bone count twice (`u16` at `0x6C` and
//! `0x6E`), a pointer to the bone records at `0x28`, one 64-byte inverse bind matrix per bone at
//! `0x30`, and one `u16` parent per bone at `0x40` (`0xFFFF` is a root). A record is `0x50` bytes:
//!
//! ```text
//! +0x00  f32 x4  default rotation quaternion (x, y, z, w), local to the parent
//! +0x10  f32 x3  default translation, local to the parent
//! +0x1C  u32     joaat32 of the lowercased bone name
//! +0x20  f32 x3  default scale
//! +0x30  u64     pointer to the bone's name
//! +0x46  u16     parent index      +0x48  u16  the bone's own index
//! ```
//!
//! The layout is the community's (`leonida`'s character-skeleton notes, GPL-3.0 — read for the
//! facts); the code here is ours, and [`Skeleton::binds`] re-derives what the notes call the check
//! that the layout is right: composing the default local transforms down the hierarchy reproduces
//! the stored inverse bind matrices.

use crate::rsc::{Pointer, Resource};

/// One bone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bone {
    pub rotation: [f32; 4],
    pub translation: [f32; 3],
    pub scale: [f32; 3],
    /// `joaat32` of the lowercased bone name.
    pub name_hash: u32,
    pub parent: Option<u16>,
    pub index: u16,
}

/// A skeleton: its bones and inverses.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
    /// One 4×4 matrix per bone, row-major as stored.
    pub inverse_bind: Vec<[f32; 16]>,
}

impl Skeleton {
    /// Each bone's transform into the model's space, composed from its own default transform and
    /// its parents' — a 3×4 affine, rows `[x, y, z, translation]`.
    pub fn pose(&self) -> Vec<[[f32; 4]; 3]> {
        let local = |bone: &Bone| -> [[f32; 4]; 3] {
            let [x, y, z, w] = bone.rotation;
            let (x2, y2, z2) = (x + x, y + y, z + z);
            let (xx, xy, xz) = (x * x2, x * y2, x * z2);
            let (yy, yz, zz) = (y * y2, y * z2, z * z2);
            let (wx, wy, wz) = (w * x2, w * y2, w * z2);
            let s = bone.scale;
            [
                [(1.0 - (yy + zz)) * s[0], (xy - wz) * s[0], (xz + wy) * s[0], bone.translation[0]],
                [(xy + wz) * s[1], (1.0 - (xx + zz)) * s[1], (yz - wx) * s[1], bone.translation[1]],
                [(xz - wy) * s[2], (yz + wx) * s[2], (1.0 - (xx + yy)) * s[2], bone.translation[2]],
            ]
        };
        let mut world: Vec<[[f32; 4]; 3]> = vec![[[0.0; 4]; 3]; self.bones.len()];
        for (index, bone) in self.bones.iter().enumerate() {
            let own = local(bone);
            // world = own * parent, row vectors: each of our rows is a combination of the
            // parent's rows, with our translation added into the fourth column.
            match bone.parent.and_then(|p| world.get(usize::from(p)).copied()) {
                Some(parent) if bone.parent.map(usize::from) != Some(index) => {
                    for row in 0..3 {
                        let [a, b, c, d] = own[row];
                        for column in 0..4 {
                            world[index][row][column] = a * parent[0][column]
                                + b * parent[1][column]
                                + c * parent[2][column]
                                + if column == 3 { d } else { 0.0 };
                        }
                    }
                }
                _ => world[index] = own,
            }
        }
        world
    }

    /// How far the composed rest pose is from the identity once each bone's inverse bind matrix is
    /// applied — `pose × inverse_bind` should be the identity for every bone. The reference notes
    /// measure 5.1e-6 m on the 596-bone female skeleton; a wrong read or a wrong composition shows
    /// up here as orders of magnitude more.
    pub fn binds(&self) -> f32 {
        let pose = self.pose();
        let mut worst = 0.0f32;
        for (index, inverse) in self.inverse_bind.iter().enumerate() {
            let Some(p) = pose.get(index) else { continue };
            let mut model = [[0.0f32; 4]; 4];
            for row in 0..3 {
                model[row] = p[row];
            }
            model[3] = [0.0, 0.0, 0.0, 1.0];
            let mut ibm = [[0.0f32; 4]; 4];
            for row in 0..4 {
                for column in 0..4 {
                    ibm[row][column] = inverse[row * 4 + column];
                }
            }
            let mut product = [[0.0f32; 4]; 4];
            for row in 0..4 {
                for column in 0..4 {
                    let mut sum = 0.0;
                    for k in 0..4 {
                        sum += model[row][k] * ibm[k][column];
                    }
                    product[row][column] = sum;
                }
            }
            for row in 0..4 {
                for column in 0..4 {
                    let expected = if row == column { 1.0 } else { 0.0 };
                    worst = worst.max((product[row][column] - expected).abs());
                }
            }
        }
        worst
    }
}

/// Reads the skeleton a drawable points at, if any.
pub fn skeleton_at(resource: &Resource, pointer: Pointer) -> Option<Skeleton> {
    let count = usize::from(resource.u16_at(pointer, 0x6C)?);
    if count == 0 || count > 4096 {
        return None;
    }
    let records = Pointer::decode(resource.u64_at(pointer, 0x28)?)?;
    let inverse = Pointer::decode(resource.u64_at(pointer, 0x30)?)?;
    let parents = Pointer::decode(resource.u64_at(pointer, 0x40).unwrap_or(0));
    let mut bones = Vec::with_capacity(count);
    for index in 0..count {
        let at = records.plus(index * 0x50);
        let mut rotation = [0.0f32; 4];
        for k in 0..4 {
            rotation[k] = resource.f32_at(at, k * 4)?;
        }
        let mut translation = [0.0f32; 3];
        let mut scale = [0.0f32; 3];
        for k in 0..3 {
            translation[k] = resource.f32_at(at, 0x10 + k * 4)?;
            scale[k] = resource.f32_at(at, 0x20 + k * 4)?;
        }
        let name_hash = resource.u32_at(at, 0x1C)?;
        let stored_parent = resource.u16_at(at, 0x46).unwrap_or(0xFFFF);
        let self_index = resource.u16_at(at, 0x48).unwrap_or(index as u16);
        let from_array = parents.and_then(|p| resource.u16_at(p, index * 2));
        let parent = from_array.unwrap_or(stored_parent);
        bones.push(Bone {
            rotation,
            translation,
            scale,
            name_hash,
            parent: (parent != 0xFFFF).then_some(parent),
            index: self_index,
        });
    }
    let mut inverse_bind = Vec::with_capacity(count);
    for index in 0..count {
        let at = inverse.plus(index * 64);
        let mut matrix = [0.0f32; 16];
        for k in 0..16 {
            matrix[k] = resource.f32_at(at, k * 4)?;
        }
        inverse_bind.push(matrix);
    }
    Some(Skeleton { bones, inverse_bind })
}
