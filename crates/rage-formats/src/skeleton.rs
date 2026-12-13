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
    /// its parents' — row-vector convention (the engine's), so a bone's transform is
    /// `own × parent` and the translation sits in the fourth row.
    pub fn pose(&self) -> Vec<[[f32; 4]; 4]> {
        let local = |bone: &Bone| -> [[f32; 4]; 4] {
            let [x, y, z, w] = bone.rotation;
            let (xx, yy, zz) = (x * x, y * y, z * z);
            let (xy, xz, yz) = (x * y, x * z, y * z);
            let (wx, wy, wz) = (w * x, w * y, w * z);
            let s = bone.scale;
            [
                [(1.0 - 2.0 * (yy + zz)) * s[0], 2.0 * (xy + wz) * s[0], 2.0 * (xz - wy) * s[0], 0.0],
                [2.0 * (xy - wz) * s[1], (1.0 - 2.0 * (xx + zz)) * s[1], 2.0 * (yz + wx) * s[1], 0.0],
                [2.0 * (xz + wy) * s[2], 2.0 * (yz - wx) * s[2], (1.0 - 2.0 * (xx + yy)) * s[2], 0.0],
                [bone.translation[0], bone.translation[1], bone.translation[2], 1.0],
            ]
        };
        let multiply = |a: [[f32; 4]; 4], b: [[f32; 4]; 4]| -> [[f32; 4]; 4] {
            let mut out = [[0.0f32; 4]; 4];
            for (row, line) in out.iter_mut().enumerate() {
                for (column, cell) in line.iter_mut().enumerate() {
                    *cell = (0..4).map(|k| a[row][k] * b[k][column]).sum();
                }
            }
            out
        };
        let mut world: Vec<[[f32; 4]; 4]> = vec![[[0.0; 4]; 4]; self.bones.len()];
        for (index, bone) in self.bones.iter().enumerate() {
            let own = local(bone);
            world[index] = match bone.parent.and_then(|p| world.get(usize::from(p)).copied()) {
                Some(parent) if bone.parent.map(usize::from) != Some(index) => multiply(own, parent),
                _ => own,
            };
        }
        world
    }

    /// How far the composed rest pose is from the identity once each bone's inverse bind matrix is
    /// applied: `pose × inverse_bind` should be the identity for every bone. The reference notes
    /// measure 5.1e-6 on the 596-bone female skeleton; the corpus here gives 7.0e-6.
    pub fn binds(&self) -> f32 {
        let pose = self.pose();
        let mut worst = 0.0f32;
        for (index, inverse) in self.inverse_bind.iter().enumerate() {
            let Some(p) = pose.get(index) else { continue };
            let mut ibm = [[0.0f32; 4]; 4];
            for row in 0..4 {
                for column in 0..4 {
                    ibm[row][column] = inverse[row * 4 + column];
                }
            }
            // The stored matrices are 4×3 (D3D row-vector): their last element is unused.
            ibm[3][3] = 1.0;
            for row in 0..4 {
                for column in 0..4 {
                    let value: f32 = (0..4).map(|k| p[row][k] * ibm[k][column]).sum();
                    let expected = if row == column { 1.0 } else { 0.0 };
                    worst = worst.max((value - expected).abs());
                }
            }
        }
        worst
    }
}

/// Reads the skeleton a drawable points at, if any.
/// Whether a segment's first bytes read as a skeleton header: a bone count in range whose record
/// table and inverse binds fit inside the segment. Used where a resource has to be recognised
/// before it can be split from its neighbours — a fragment (`.#ft`) is not a dictionary.
pub fn looks_like(system: &[u8]) -> bool {
    if system.len() < 0x80 {
        return false;
    }
    let count = usize::from(u16::from_le_bytes([system[0x6C], system[0x6D]]));
    if count == 0 || count > 4096 {
        return false;
    }
    let decode = |offset: usize| -> Option<u64> {
        let bytes = system.get(offset..offset + 8)?;
        Some(u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]]))
    };
    let fits = |raw: u64, length: usize| -> bool {
        (raw >> 32) == 0 && (raw >> 28) == 0x5 && (raw as usize & 0x0FFF_FFFF) + length <= system.len()
    };
    let (Some(records), Some(inverse)) = (decode(0x28), decode(0x30)) else {
        return false;
    };
    fits(records, count * 0x50) && fits(inverse, count * 64)
}

/// Where a skeleton header sits inside a segment, if one does.
///
/// A fragment keeps its skeleton at an offset the resource does not name — the drawable's own
/// `0x18` is zero on these characters — so the header is found by what it must be: a bone count in
/// range whose record table and inverse binds both sit inside the segment.
pub fn find(system: &[u8]) -> Option<usize> {
    (0..system.len().saturating_sub(0x80))
        .step_by(8)
        .find(|&at| looks_like(&system[at..]))
}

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
