//! A geometry's vertex stream: the "mesh blob" this title stores in the graphics pages.
//!
//! Not a `VertexBuffer` struct and not a declaration of interleaved elements, but a blob with
//! its own 0x80-byte header:
//!
//! ```text
//! +0x00  u32 0x4042 (a blob; 0x3063 means float positions instead)
//! +0x04  the vertex-stream table, one u32 per slot (23 of them):
//!          offset_in_2_byte_units << 8 | format
//! +0x5C  u32 (seen 0x200)
//! +0x60  f32 x3  position base
//! +0x6C  u32     (seen 2)
//! +0x70  f32 x3  quantisation step
//! +0x7C  f32     (seen 4.0)
//! +0x80  the position stream: three u16 per vertex, then the other streams
//! ```
//!
//! Position = `base + u16 * step`, per axis. The vertex count is the distance from `0x80` to the
//! next stream's offset, divided by eight. This reading comes from the format documentation in
//! `holdmysocks/SixNG` (GPL-3.0, read for the facts, not copied) and was checked against two
//! characters of this corpus: decoding the position stream of the 15,038-vertex mesh
//! (`levels.rpf 0x735bb8010`) gives a coherent curved surface, which noise does not.

/// One vertex stream in a blob: which slot, where it starts, and its format code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub slot: u8,
    /// Byte offset from the start of the blob.
    pub offset: u32,
    /// The format code the table stores (e.g. 0x42 for quantised positions, 0x26, 0x21, 0x28).
    pub format: u8,
}

/// A blob's header and the streams it declares.
#[derive(Clone, Debug, PartialEq)]
pub struct Blob {
    pub sections: Vec<Section>,
    pub base: [f32; 3],
    /// The quantisation step, as stored.
    pub step: [f32; 3],
    /// The scale that decodes positions in this corpus: the third step, which is the only one of
    /// the three that is a value a metre-scale mesh can use (`3.8e-5` for the 15,038-vertex
    /// character). The first two are two orders of magnitude smaller and are not used.
    pub scale: f32,
    /// Whether positions are float triples at 0x60 instead of quantised ones at 0x80.
    pub floats: bool,
}

const MAGIC: u32 = 0x4042;
const MAGIC_FLOAT: u32 = 0x3063;
const POSITIONS: usize = 0x80;

impl Blob {
    /// How many vertices the blob declares: the distance to the next stream after the positions,
    /// or the space available when the positions are the last stream.
    pub fn vertex_count(&self, blob_len: usize) -> usize {
        let start = if self.floats { 0x60 } else { POSITIONS };
        let stride = if self.floats { 12 } else { 8 };
        let next = self
            .sections
            .iter()
            .map(|s| s.offset as usize)
            .filter(|&o| o > start && o <= blob_len)
            .min()
            .unwrap_or(blob_len);
        next.saturating_sub(start) / stride
    }

    /// Reads one vertex's position.
    pub fn position(&self, blob: &[u8], index: usize) -> Option<[f32; 3]> {
        if self.floats {
            let at = 0x60 + index * 12;
            let bytes = blob.get(at..at + 12)?;
            let read = |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
            Some([read(0), read(4), read(8)])
        } else {
            let at = POSITIONS + index * 8;
            let bytes = blob.get(at..at + 6)?;
            let q = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]) as f32;
            Some([
                self.base[0] + q(0) * self.scale,
                self.base[1] + q(2) * self.scale,
                self.base[2] + q(4) * self.scale,
            ])
        }
    }
}

/// Reads a blob's header, if `bytes` starts with one.
impl Blob {
    /// Reads a blob's header, if `bytes` starts with one.
    pub fn parse(bytes: &[u8]) -> Option<Blob> {
        parse(bytes)
    }
}

pub fn parse(bytes: &[u8]) -> Option<Blob> {
    if bytes.len() < POSITIONS {
        return None;
    }
    let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let floats = magic == MAGIC_FLOAT;
    if magic != MAGIC && !floats {
        return None;
    }
    let mut sections = Vec::new();
    for slot in 0..23usize {
        let at = slot * 4;
        let word = u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        if word == 0 {
            continue;
        }
        sections.push(Section {
            slot: slot as u8,
            offset: (word >> 8) * 2,
            format: (word & 0xFF) as u8,
        });
    }
    let f = |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let (base, step) = if floats {
        ([0.0; 3], [0.0; 3])
    } else {
        ([f(0x60), f(0x64), f(0x68)], [f(0x70), f(0x74), f(0x78)])
    };
    Some(Blob {
        sections,
        base,
        step,
        scale: step[2],
        floats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A blob whose first word is both the magic and slot 0's table entry — which is how the
    /// format works: `0x4042` is `(0x40 << 8) | 0x42`, so the positions' offset is 0x80 and
    /// their format 0x42.
    fn blob() -> Vec<u8> {
        let mut b = vec![0u8; 0x100];
        b[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        // slot 1: offset 0x58 in two-byte units -> byte 0xB0, format 0x26
        b[4..8].copy_from_slice(&((0x58u32 << 8) | 0x26).to_le_bytes());
        b[0x60..0x64].copy_from_slice(&(-1.0f32).to_le_bytes());
        b[0x64..0x68].copy_from_slice(&(-2.0f32).to_le_bytes());
        b[0x68..0x6C].copy_from_slice(&(-3.0f32).to_le_bytes());
        for (at, v) in [(0x70usize, 0.5f32), (0x74, 0.25), (0x78, 0.125)] {
            b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        for i in 0..6usize {
            let at = 0x80 + i * 8;
            for c in 0..3usize {
                let value = (i as u16 + c as u16) * 2;
                b[at + c * 2..at + c * 2 + 2].copy_from_slice(&value.to_le_bytes());
            }
        }
        b
    }

    #[test]
    fn a_blob_reads_its_streams_base_and_scale() {
        let b = blob();
        let parsed = parse(&b).expect("a blob");
        assert!(!parsed.floats);
        assert_eq!(parsed.base, [-1.0, -2.0, -3.0]);
        assert_eq!(parsed.scale, 0.125, "the third step is the scale");
        assert_eq!(parsed.sections.len(), 2, "the magic is slot 0's entry, not a third stream");
        assert_eq!(parsed.sections[0], Section { slot: 0, offset: 0x80, format: 0x42 });
        assert_eq!(parsed.sections[1], Section { slot: 1, offset: 0xB0, format: 0x26 });
        assert_eq!(parsed.vertex_count(b.len()), (0xB0 - 0x80) / 8);
    }

    #[test]
    fn positions_are_quantised_against_base_and_scale() {
        let b = blob();
        let parsed = parse(&b).unwrap();
        // vertex 0 quantises to (0, 2, 4); vertex 1 to (2, 4, 6)
        assert_eq!(parsed.position(&b, 0), Some([-1.0, -2.0 + 0.25, -3.0 + 0.5]));
        assert_eq!(parsed.position(&b, 1), Some([-1.0 + 0.25, -2.0 + 0.5, -3.0 + 0.75]));
        assert_eq!(parsed.position(&b, 99), None, "past the vertices");
    }

    #[test]
    fn something_that_is_not_a_blob_is_refused() {
        assert!(parse(&[0u8; 0x100]).is_none());
        assert!(parse(&[0u8; 4]).is_none());
    }
}
