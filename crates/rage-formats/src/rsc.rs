//! A resource's two segments, addressed the way the engine addresses them.
//!
//! A pointer is a `u64` whose bits 28–31 name the segment — `0x5` the virtual
//! (system) one, `0x6` the physical one, which also holds embedded texture pixels —
//! and whose low 28 bits are the offset. Reads are bounds-checked: a resource that
//! names bytes it does not hold is an error, not a zero.

/// Which segment a pointer names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Segment {
    /// `0x5`: the structures.
    System,
    /// `0x6`: the bytes the structures point at.
    Graphics,
}

/// A decoded resource pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointer {
    pub segment: Segment,
    pub offset: usize,
}

impl Pointer {
    /// `None` for a null pointer or one whose segment is not one of the two.
    pub fn decode(raw: u64) -> Option<Self> {
        if raw == 0 || raw >> 32 != 0 {
            return None;
        }
        let segment = match (raw >> 28) & 0xF {
            0x5 => Segment::System,
            0x6 => Segment::Graphics,
            _ => return None,
        };
        Some(Self {
            segment,
            offset: (raw & 0x0FFF_FFFF) as usize,
        })
    }
}

/// `pgArray`/`pgObjectArray`: the header every list and dictionary shares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArrayHeader {
    /// `pgArray`: the first item; `pgObjectArray`: a `u64[]` of pointers.
    pub items: Pointer,
    pub count: usize,
    pub capacity: usize,
}

/// A resource's two decoded segments.
pub struct Resource<'a> {
    pub system: &'a [u8],
    pub graphics: &'a [u8],
}

impl Pointer {
    /// The same segment, `offset` bytes further in.
    pub fn plus(self, offset: usize) -> Self {
        Self {
            segment: self.segment,
            offset: self.offset + offset,
        }
    }
}

impl<'a> Resource<'a> {
    pub fn at(&self, pointer: Pointer, len: usize) -> Option<&'a [u8]> {
        let bytes = match pointer.segment {
            Segment::System => self.system,
            Segment::Graphics => self.graphics,
        };
        bytes.get(pointer.offset..pointer.offset.checked_add(len)?)
    }

    /// The bytes `raw` names, or `None` when it is null or out of range.
    pub fn at_raw(&self, raw: u64, len: usize) -> Option<&'a [u8]> {
        self.at(Pointer::decode(raw)?, len)
    }

    pub fn u8_at(&self, pointer: Pointer, offset: usize) -> Option<u8> {
        self.at(pointer, offset + 1)?.get(offset).copied()
    }

    pub fn u16_at(&self, pointer: Pointer, offset: usize) -> Option<u16> {
        Some(u16::from_le_bytes(self.at(pointer, offset + 2)?.get(offset..)?.try_into().ok()?))
    }

    pub fn u32_at(&self, pointer: Pointer, offset: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.at(pointer, offset + 4)?.get(offset..)?.try_into().ok()?))
    }

    pub fn u64_at(&self, pointer: Pointer, offset: usize) -> Option<u64> {
        Some(u64::from_le_bytes(self.at(pointer, offset + 8)?.get(offset..)?.try_into().ok()?))
    }

    pub fn f32_at(&self, pointer: Pointer, offset: usize) -> Option<f32> {
        Some(f32::from_le_bytes(self.at(pointer, offset + 4)?.get(offset..)?.try_into().ok()?))
    }

    pub fn vec4_at(&self, pointer: Pointer, offset: usize) -> Option<[f32; 4]> {
        let bytes = self.at(pointer, offset + 16)?;
        let mut out = [0.0; 4];
        for (index, value) in out.iter_mut().enumerate() {
            *value = f32::from_le_bytes(bytes[offset + index * 4..][..4].try_into().ok()?);
        }
        Some(out)
    }

    /// The `pgArray`/`pgObjectArray` header at `pointer`.
    pub fn array_header(&self, pointer: Pointer) -> Option<ArrayHeader> {
        let items = Pointer::decode(self.u64_at(pointer, 0)?)?;
        let count = usize::from(self.u16_at(pointer, 8)?);
        let capacity = usize::from(self.u16_at(pointer, 10)?);
        (count <= capacity).then_some(ArrayHeader { items, count, capacity })
    }

    /// The pointers held by a `pgObjectArray` whose header is at `pointer`.
    pub fn object_array(&self, pointer: Pointer) -> Option<Vec<u64>> {
        let header = self.array_header(pointer)?;
        (0..header.count)
            .map(|index| self.u64_at(header.items, index * 8))
            .collect()
    }

    /// Where a `pgArray` at `pointer` holds its items, and how many.
    pub fn array(&self, pointer: Pointer) -> Option<(Pointer, usize)> {
        let header = self.array_header(pointer)?;
        Some((header.items, header.count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_names_its_segment_and_offset() {
        assert_eq!(
            Pointer::decode(0x5000_2a50),
            Some(Pointer { segment: Segment::System, offset: 0x2a50 })
        );
        assert_eq!(
            Pointer::decode(0x6000_3c00),
            Some(Pointer { segment: Segment::Graphics, offset: 0x3c00 })
        );
        assert_eq!(Pointer::decode(0), None, "null");
        assert_eq!(Pointer::decode(0x7000_0000), None, "no such segment");
        assert_eq!(Pointer::decode(0x1_5000_0000), None, "not 32 bits");
    }

    #[test]
    fn reads_are_bounded_by_the_segment_they_name() {
        let system = [0u8; 0x20];
        let graphics = [0u8; 0x10];
        let r = Resource { system: &system, graphics: &graphics };
        let sys = Pointer { segment: Segment::System, offset: 0x18 };
        let gfx = Pointer { segment: Segment::Graphics, offset: 0x08 };
        assert!(r.at(sys, 8).is_some(), "inside the system segment");
        assert!(r.at(sys, 9).is_none(), "past its end");
        assert!(r.at(gfx, 8).is_some(), "inside the graphics segment");
        assert!(r.at(gfx, 9).is_none(), "past its end");
    }

    #[test]
    fn an_array_header_reads_items_count_and_capacity() {
        let mut system = vec![0u8; 0x40];
        system[0x10..0x18].copy_from_slice(&0x5000_2000u64.to_le_bytes());
        system[0x18..0x1A].copy_from_slice(&3u16.to_le_bytes());
        system[0x1A..0x1C].copy_from_slice(&4u16.to_le_bytes());
        let r = Resource { system: &system, graphics: &[] };
        let header = r.array_header(Pointer { segment: Segment::System, offset: 0x10 }).unwrap();
        assert_eq!(header.items, Pointer { segment: Segment::System, offset: 0x2000 });
        assert_eq!((header.count, header.capacity), (3, 4));
        // A count larger than the capacity is refused rather than trusted.
        system[0x18..0x1A].copy_from_slice(&5u16.to_le_bytes());
        let r = Resource { system: &system, graphics: &[] };
        assert!(r.array_header(Pointer { segment: Segment::System, offset: 0x10 }).is_none());
    }
}
