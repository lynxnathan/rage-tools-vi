//! Self-describing metadata resources (`0x7a`, `0DRPz`): the layout of SixNG's `meta7a.rs`.
//!
//! A meta resource carries its own schema: at `+0x28` a table of structs, at `+0x38` a table of
//! instance blocks, with counts as `u16` at `+0x48` (structs), `+0x4A` (enums), `+0x4C` (blocks).
//!
//! * Struct (32 bytes): `u32 name hash`, `u32 signature`, `u32 flags`, `u32 0`, `u64 ptr → members`,
//!   `u32 size`, `u16 0`, `u16 member count`.
//! * Member (16 bytes): `u32 name hash` (`0x100` = anonymous array element), `u32 offset`, `u8 type`,
//!   `u8 sub type`, `u16 reference` (the element member index for arrays), `u32 extra` (struct hash
//!   for embedded structs, enum hash for enums).
//! * Instance block (16 bytes): `u32 struct hash`, `u32 byte size`, `u64 ptr`; `size / struct size`
//!   consecutive objects.
//!
//! What this reader is for: byte offsets. Every accessor returns the offset inside the system stream
//! so a field can be read and written in place, which is what an edit on a ped's wardrobe needs.
//!
//! Ported layout facts from SixNG `crates/sixng-core/src/meta7a.rs` (GPL-3.0, credited in CREDITS.md).

use std::collections::HashMap;

/// Wardrobe item struct (`f795e8ba`): one piece of clothing or accessory a ped can wear.
pub const WARDROBE_ITEM: u32 = 0xf795_e8ba;
/// Wardrobe item state (`37e52277`): `Asset{Albedo,Drawable,Material}` + `StateName`.
pub const ITEM_STATE: u32 = 0x37e5_2277;
/// Wardrobe kit (`a9d57751`): a set of `IncludedKits` `(KitName, StateName)`.
pub const KIT: u32 = 0xa9d5_7751;
/// Kit member (`67e54cb2`).
pub const INCLUDED_KIT: u32 = 0x67e5_4cb2;

/// A struct member: name hash, byte offset inside the struct, type code, array reference and extra
/// (struct hash for embedded structs, enum hash for enums).
#[derive(Clone, Copy, Debug)]
pub struct Member {
    pub hash: u32,
    pub off: u32,
    pub ty: u8,
    pub sub: u8,
    pub reference: u16,
    pub extra: u32,
}

#[derive(Clone, Debug)]
pub struct StructDef {
    pub hash: u32,
    pub size: u32,
    pub members: Vec<Member>,
}

#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub hash: u32,
    pub size: u32,
    /// Sys offset of the first object, or `usize::MAX` when the block is in the graphics page.
    pub offset: usize,
}

pub struct Meta {
    pub structs: HashMap<u32, StructDef>,
    pub blocks: Vec<Block>,
}

fn u16_at(bytes: &[u8], o: usize) -> u16 {
    bytes.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0)
}

fn u32_at(bytes: &[u8], o: usize) -> u32 {
    bytes.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).unwrap_or(0)
}

fn u64_at(bytes: &[u8], o: usize) -> u64 {
    bytes.get(o..o + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap())).unwrap_or(0)
}

/// A `0x5xxxxxxx` system pointer as an offset in the system stream.
fn sys_off(ptr: u64) -> Option<usize> {
    (ptr >> 28 == 5).then(|| (ptr & 0x0FFF_FFFF) as usize)
}

/// The byte width of a scalar member type; `None` for arrays, pointers, structs and maps.
pub fn scalar_width(ty: u8) -> Option<usize> {
    match ty {
        0x01 | 0x10 | 0x11 | 0x60 => Some(1),
        0x12 | 0x13 | 0x20 | 0x61 => Some(2),
        0x14 | 0x15 | 0x4a | 0x4d | 0x21 | 0x62 => Some(4),
        0x08 | 0x16 | 0x17 | 0x4f => Some(8),
        0x30 => Some(8),
        0x32 => Some(12),
        0x31 | 0x33 | 0x34 => Some(16),
        _ => None,
    }
}

impl Meta {
    /// True when the stream starts like a meta resource (`0DRPz` at `+0x10`).
    pub fn is_meta(sys: &[u8]) -> bool {
        sys.get(0x10..0x15) == Some(b"0DRPz")
    }

    pub fn parse(sys: &[u8]) -> Option<Meta> {
        if !Self::is_meta(sys) {
            return None;
        }
        let struct_count = u16_at(sys, 0x48) as usize;
        let block_count = u16_at(sys, 0x4C) as usize;
        let struct_table = sys_off(u64_at(sys, 0x28))?;
        let mut structs = HashMap::new();
        for i in 0..struct_count {
            let o = struct_table + 32 * i;
            let hash = u32_at(sys, o);
            let member_table = sys_off(u64_at(sys, o + 0x10))?;
            let size = u32_at(sys, o + 0x18);
            let member_count = u16_at(sys, o + 0x1E) as usize;
            let members = (0..member_count)
                .map(|k| {
                    let m = member_table + 16 * k;
                    Member {
                        hash: u32_at(sys, m),
                        off: u32_at(sys, m + 4),
                        ty: sys.get(m + 8).copied().unwrap_or(0),
                        sub: sys.get(m + 9).copied().unwrap_or(0),
                        reference: u16_at(sys, m + 10),
                        extra: u32_at(sys, m + 12),
                    }
                })
                .collect();
            structs.insert(hash, StructDef { hash, size, members });
        }
        let block_table = sys_off(u64_at(sys, 0x38))?;
        let blocks = (0..block_count)
            .map(|i| {
                let o = block_table + 16 * i;
                let hash = u32_at(sys, o);
                let size = u32_at(sys, o + 4);
                let offset = sys_off(u64_at(sys, o + 8)).unwrap_or(usize::MAX);
                Block { hash, size, offset }
            })
            .collect();
        Some(Meta { structs, blocks })
    }

    pub fn struct_def(&self, hash: u32) -> Option<&StructDef> {
        self.structs.get(&hash)
    }

    pub fn member(&self, hash: u32, field: u32) -> Option<&Member> {
        self.structs.get(&hash)?.members.iter().find(|m| m.hash == field)
    }

    /// Every object of one struct type: sys offsets of each instance start.
    pub fn objects(&self, hash: u32) -> Vec<usize> {
        let Some(def) = self.structs.get(&hash) else { return Vec::new() };
        let size = def.size.max(1) as usize;
        let mut offsets = Vec::new();
        for block in &self.blocks {
            if block.hash != hash || block.offset == usize::MAX {
                continue;
            }
            for k in 0..block.size as usize / size {
                offsets.push(block.offset + k * size);
            }
        }
        offsets
    }

    /// How many instances of each struct the blocks hold, with the struct's size.
    pub fn census(&self) -> Vec<(u32, u32, usize)> {
        let mut out = Vec::new();
        for def in self.structs.values() {
            let count = self.objects(def.hash).len();
            if count > 0 {
                out.push((def.hash, def.size, count));
            }
        }
        out.sort_by_key(|(hash, _, _)| *hash);
        out
    }

    /// The sys offset of `field` in the object at `object`, when the field is a scalar.
    pub fn field_offset(&self, hash: u32, object: usize, field: u32) -> Option<(usize, Member)> {
        let member = *self.member(hash, field)?;
        if scalar_width(member.ty).is_none() {
            return None;
        }
        Some((object + member.off as usize, member))
    }
}

/// Reads a scalar field at `at` in the stream as a `u64` (u8/u16/u32/u64, float bits for `f32`).
pub fn read_scalar(sys: &[u8], at: usize, ty: u8) -> Option<u64> {
    match ty {
        0x01 | 0x10 | 0x11 | 0x60 => sys.get(at).map(|&b| u64::from(b)),
        0x12 | 0x13 | 0x20 | 0x61 => sys.get(at..at + 2).map(|b| u64::from(u16::from_le_bytes([b[0], b[1]]))),
        0x14 | 0x15 | 0x4a | 0x4d | 0x21 | 0x62 => sys.get(at..at + 4).map(|b| u64::from(u32::from_le_bytes(b.try_into().unwrap()))),
        0x08 | 0x16 | 0x17 | 0x4f => sys.get(at..at + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap())),
        _ => None,
    }
}

/// Writes a scalar field at `at`; returns false for a type this writer does not handle.
pub fn write_scalar(sys: &mut [u8], at: usize, ty: u8, value: u64) -> bool {
    match ty {
        0x01 | 0x10 | 0x11 | 0x60 => match sys.get_mut(at) {
            Some(slot) => {
                *slot = value as u8;
                true
            }
            None => false,
        },
        0x12 | 0x13 | 0x20 | 0x61 => match sys.get_mut(at..at + 2) {
            Some(slot) => {
                slot.copy_from_slice(&(value as u16).to_le_bytes());
                true
            }
            None => false,
        },
        0x14 | 0x15 | 0x4a | 0x4d | 0x21 | 0x62 => match sys.get_mut(at..at + 4) {
            Some(slot) => {
                slot.copy_from_slice(&(value as u32).to_le_bytes());
                true
            }
            None => false,
        },
        0x08 | 0x16 | 0x17 | 0x4f => match sys.get_mut(at..at + 8) {
            Some(slot) => {
                slot.copy_from_slice(&value.to_le_bytes());
                true
            }
            None => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal meta stream: one struct of one u32 member, one block of two objects.
    #[test]
    fn a_struct_field_is_found_and_written_in_place() {
        let mut sys = vec![0u8; 0x100];
        sys[0x10..0x15].copy_from_slice(b"0DRPz");
        sys[0x48..0x4A].copy_from_slice(&1u16.to_le_bytes()); // one struct
        sys[0x4C..0x4E].copy_from_slice(&1u16.to_le_bytes()); // one block
        sys[0x28..0x30].copy_from_slice(&0x5000_0040u64.to_le_bytes()); // struct table at 0x40
        sys[0x38..0x40].copy_from_slice(&0x5000_0080u64.to_le_bytes()); // block table at 0x80
        // Struct 0x1234: 12 bytes, one member `0x55` at +4, type 0x15 (u32), member table at 0x60.
        sys[0x40..0x44].copy_from_slice(&0x1234u32.to_le_bytes());
        sys[0x50..0x58].copy_from_slice(&0x5000_0060u64.to_le_bytes());
        sys[0x58..0x5C].copy_from_slice(&12u32.to_le_bytes());
        sys[0x5E..0x60].copy_from_slice(&1u16.to_le_bytes());
        sys[0x60..0x64].copy_from_slice(&0x55u32.to_le_bytes());
        sys[0x64..0x68].copy_from_slice(&4u32.to_le_bytes());
        sys[0x68] = 0x15;
        // Block: struct 0x1234, 24 bytes, at 0xC0 → two objects.
        sys[0x80..0x84].copy_from_slice(&0x1234u32.to_le_bytes());
        sys[0x84..0x88].copy_from_slice(&24u32.to_le_bytes());
        sys[0x88..0x90].copy_from_slice(&0x5000_00C0u64.to_le_bytes());
        sys[0xC4..0xC8].copy_from_slice(&7u32.to_le_bytes());
        sys[0xD0..0xD4].copy_from_slice(&9u32.to_le_bytes());
        let meta = Meta::parse(&sys).expect("meta");
        let objects = meta.objects(0x1234);
        assert_eq!(objects, vec![0xC0, 0xCC]);
        let (at, member) = meta.field_offset(0x1234, objects[1], 0x55).expect("field");
        assert_eq!((at, member.ty), (0xD0, 0x15));
        assert_eq!(read_scalar(&sys, at, member.ty), Some(9));
        assert!(write_scalar(&mut sys, at, member.ty, 0xCAFE));
        assert_eq!(read_scalar(&sys, at, member.ty), Some(0xCAFE));
    }
}
