//! Texture dictionaries, with the layout this corpus shows.
//!
//! The container is the same shape as a drawable dictionary — a `pgObjectArray` at `0x30`
//! of pointers — and each object is a 112-byte texture structure. The reference tools put
//! the fields elsewhere (GTA V's legacy `Texture` is 144 bytes with the size at `0x50`);
//! the offsets below come from this corpus and are written down with the evidence that
//! found them:
//!
//! ```text
//! 0x18  graphics data pointer             (consecutive textures, page-aligned)
//! 0x28  a system pointer, a name or hash  (moves with each texture)
//! 0x30  a system pointer                  (same)
//! 0x38  width (u16), 0x3A height (u16), 0x3C depth (u16)
//! 0x3F  element format (u8)
//! 0x42  levels (u16), bit 15 a flag: 0x8008 is 8 levels with the flag set
//! ```
//!
//! Found on `textures.rpf 0x2010`, whose seven objects give `512×512`, `1024×1024` and
//! `2048×1024` at exactly the sizes those numbers state; the object array's spacing of
//! `0x70` is what made the struct's start visible (`0x40`, `0xb0`, `0x120`, `0x190`).

use crate::rsc::{Pointer, Resource};
use crate::drawable::Error;

/// One texture's structure: what it is, and where its bytes are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texture {
    pub width: u16,
    pub height: u16,
    pub depth: u16,
    /// The element format as stored. Which enumeration it belongs to is open; the values
    /// seen are 77, 78 and 99.
    pub format: u8,
    /// Mip levels, with the stored flag bit removed.
    pub levels: u8,
    /// Whether the stored word's bit 15 was set (`0x8008` for 8 levels).
    pub flagged: bool,
    /// Where the texture's bytes are, in the graphics segment.
    pub data: Option<Pointer>,
}

impl Texture {
    /// The largest number of bytes the texture could take: every level at four bytes a
    /// pixel, the most any format in this corpus can need. Used only as an upper bound
    /// for a check, never as a size.
    pub fn largest_bytes(&self) -> u64 {
        let mut bytes = 0u64;
        for level in 0..u32::from(self.levels.max(1)) {
            let w = u64::from(self.width).max(1) >> level;
            let h = u64::from(self.height).max(1) >> level;
            bytes += w.max(1) * h.max(1) * 4;
        }
        bytes
    }
}

/// Reads the texture at `pointer`.
pub fn texture(r: &Resource, pointer: Pointer) -> Result<Texture, Error> {
    let width = r.u16_at(pointer, 0x38).ok_or(Error {
        at: pointer.offset,
        what: "texture width".into(),
    })?;
    let height = r.u16_at(pointer, 0x3A).ok_or(Error {
        at: pointer.offset,
        what: "texture height".into(),
    })?;
    let depth = r.u16_at(pointer, 0x3C).unwrap_or(1);
    let format = r.u8_at(pointer, 0x3F).unwrap_or(0);
    let word = r.u16_at(pointer, 0x42).unwrap_or(1);
    let levels = (word & 0x7FFF) as u8;
    let data = Pointer::decode(r.u64_at(pointer, 0x18).unwrap_or(0));
    Ok(Texture {
        width,
        height,
        depth,
        format,
        levels: levels.max(1),
        flagged: word & 0x8000 != 0,
        data,
    })
}

fn power_of_two(value: u16) -> bool {
    value.is_power_of_two() && (4..=16384).contains(&value)
}

impl Texture {
    /// Whether the numbers are a texture this reader understands: a power-of-two size, a
    /// format it has seen, and at most a level per halving.
    pub fn plausible(&self) -> bool {
        power_of_two(self.width)
            && power_of_two(self.height)
            && self.depth <= 4
            && (60..=110).contains(&self.format)
            && self.levels >= 1
            && u32::from(self.levels) <= self.width.trailing_zeros() + 1
    }
}

/// A texture dictionary's contents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Textures {
    pub textures: Vec<Texture>,
    /// Objects the array claimed, and how many of them read as a plausible texture.
    pub claimed: usize,
    pub plausible: usize,
}

/// Reads the dictionary at `pointer`, if the objects look like textures at all.
pub fn dictionary(r: &Resource, pointer: Pointer) -> Result<Textures, Error> {
    let pointers = r.object_array(pointer).ok_or(Error {
        at: pointer.offset,
        what: "texture array".into(),
    })?;
    let mut found = Textures {
        claimed: pointers.len(),
        ..Default::default()
    };
    for raw in pointers {
        let Some(at) = Pointer::decode(raw) else {
            continue;
        };
        if let Ok(texture) = texture(r, at) {
            if texture.plausible() {
                found.plausible += 1;
            }
            found.textures.push(texture);
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rsc::{Pointer, Resource, Segment};

    /// A dictionary of one texture, built the way the corpus builds it: an object array at
    /// `0x30` naming a 112-byte texture at `0x100` whose fields sit where this corpus puts
    /// them.
    fn one_texture() -> Vec<u8> {
        let mut system = vec![0u8; 0x200];
        let put = |system: &mut Vec<u8>, at: usize, value: u64| {
            system[at..at + 8].copy_from_slice(&value.to_le_bytes());
        };
        put(&mut system, 0x30, 0x5000_0080);
        system[0x38..0x3A].copy_from_slice(&1u16.to_le_bytes());
        system[0x3A..0x3C].copy_from_slice(&1u16.to_le_bytes());
        put(&mut system, 0x80, 0x5000_0100);
        let texture = 0x100;
        system[texture + 0x18..texture + 0x20]
            .copy_from_slice(&0x6000_0000u64.to_le_bytes());
        system[texture + 0x38..texture + 0x3A].copy_from_slice(&512u16.to_le_bytes());
        system[texture + 0x3A..texture + 0x3C].copy_from_slice(&512u16.to_le_bytes());
        system[texture + 0x3C..texture + 0x3E].copy_from_slice(&1u16.to_le_bytes());
        system[texture + 0x3F] = 78;
        system[texture + 0x42..texture + 0x44].copy_from_slice(&0x8008u16.to_le_bytes());
        system
    }

    #[test]
    fn a_texture_reads_where_this_corpus_puts_its_fields() {
        let system = one_texture();
        let resource = Resource { system: &system, graphics: &[0u8; 16] };
        let found = dictionary(&resource, Pointer { segment: Segment::System, offset: 0x30 })
            .expect("a dictionary");
        assert_eq!(found.claimed, 1);
        assert_eq!(found.plausible, 1);
        let texture = found.textures[0];
        assert_eq!((texture.width, texture.height), (512, 512));
        assert_eq!(texture.format, 78);
        assert_eq!(texture.levels, 8);
        assert!(texture.flagged, "0x8008 carries the flag");
        assert_eq!(texture.data, Some(Pointer { segment: Segment::Graphics, offset: 0 }));
        // The upper bound is a bound: 512^2 x 4 plus its seven halvings.
        assert_eq!(texture.largest_bytes(), 1_398_080);
    }

    #[test]
    fn the_identification_needs_the_objects_to_hold_up() {
        let mut system = one_texture();
        // A dictionary whose one object is not a texture: the array resolves, the object
        // does not.
        system[0x100 + 0x38..0x100 + 0x3A].copy_from_slice(&513u16.to_le_bytes());
        let resource = Resource { system: &system, graphics: &[0u8; 16] };
        let found = dictionary(&resource, Pointer { segment: Segment::System, offset: 0x30 })
            .expect("a dictionary");
        assert_eq!(found.claimed, 1);
        assert_eq!(found.plausible, 0);
    }
}
