//! Triangles: not an index buffer, but meshlets.
//!
//! ```text
//! +0x00  u16  meshlet count
//! +0x02  u16  (seen 0x8000)
//! +0x04  u32  triangle count
//! +0x08  u32  remap count
//! +0x0C  16-byte meshlet descriptors: u32, u16 remap start, u16 triangle start, 8 bytes more
//! then   u32 per triangle: three 7-bit local indices, meshlet number from bit 21
//! then   u16 remap entries: local index -> vertex index
//! ```
//!
//! The format description is `holdmysocks/SixNG`'s (GPL-3.0; the facts are the game's, the code is
//! ours). Checked on `levels.rpf 0x735bb8010`: 230 meshlets, 29,386 triangles, 22,265 remap
//! entries, every index valid, maximum 15,037 against a blob of 15,038 vertices.

/// The decoded triangle list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meshlets {
    pub triangles: Vec<[u32; 3]>,
    /// Triangles whose indices did not resolve inside the blob's vertices.
    pub dropped: usize,
}

/// Decodes a meshlet buffer into triangles, dropping those that name vertices beyond
/// `vertex_count`.
pub fn decode(bytes: &[u8], vertex_count: usize) -> Option<Meshlets> {
    let u16at = |at: usize| -> Option<u16> { bytes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])) };
    let u32at = |at: usize| -> Option<u32> {
        bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let meshlets = usize::from(u16at(0)?);
    let triangles = u32at(4)? as usize;
    let remaps = u32at(8)? as usize;
    if meshlets == 0 || meshlets > 4096 || triangles > 1_000_000 {
        return None;
    }
    let descriptors = 0x0C;
    let triangles_at = descriptors + meshlets * 16;
    let remap_at = triangles_at + triangles * 4;
    if remap_at + remaps * 2 > bytes.len() {
        return None;
    }
    let remap: Vec<u16> = (0..remaps)
        .filter_map(|i| u16at(remap_at + i * 2))
        .collect();

    let mut out = Meshlets::default();
    out.triangles.reserve(triangles);
    for t in 0..triangles {
        let Some(word) = u32at(triangles_at + t * 4) else {
            break;
        };
        let meshlet = ((word >> 21) & 0x7FF) as usize;
        let Some(start) = u16at(descriptors + meshlet * 16 + 4) else {
            out.dropped += 1;
            continue;
        };
        let mut triangle = [0u32; 3];
        let mut ok = true;
        for (k, slot) in triangle.iter_mut().enumerate() {
            let local = ((word >> (7 * k)) & 0x7F) as usize;
            let entry = usize::from(start) + local;
            let Some(&vertex) = remap.get(entry) else {
                ok = false;
                break;
            };
            if usize::from(vertex) >= vertex_count {
                ok = false;
                break;
            }
            *slot = u32::from(vertex);
        }
        if ok {
            out.triangles.push(triangle);
        } else {
            out.dropped += 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two meshlets, two triangles, four remap entries — inside one buffer.
    fn buffer() -> Vec<u8> {
        let mut b = vec![0u8; 0x0C + 2 * 16 + 2 * 4 + 4 * 2];
        b[0..2].copy_from_slice(&2u16.to_le_bytes());
        b[2..4].copy_from_slice(&0x8000u16.to_le_bytes());
        b[4..8].copy_from_slice(&2u32.to_le_bytes());
        b[8..12].copy_from_slice(&4u32.to_le_bytes());
        // descriptors: remap start 0 and 2, triangle start 0 and 1
        b[0x0C + 4..0x0C + 6].copy_from_slice(&0u16.to_le_bytes());
        b[0x0C + 16 + 4..0x0C + 16 + 6].copy_from_slice(&2u16.to_le_bytes());
        // triangle 0: meshlet 0, locals 0,1,2
        let word = (1u32 << 7) | (2u32 << 14);
        b[0x2C..0x30].copy_from_slice(&word.to_le_bytes());
        // triangle 1: meshlet 1 (bit 21), locals 0,1,1
        let word = (1u32 << 21) | (1u32 << 14) | (1u32 << 7);
        b[0x30..0x34].copy_from_slice(&word.to_le_bytes());
        // remap: 0,1,2,3
        for (i, v) in [0u16, 1, 2, 3].iter().enumerate() {
            b[0x34 + i * 2..0x36 + i * 2].copy_from_slice(&v.to_le_bytes());
        }
        b
    }

    #[test]
    fn triangles_resolve_through_the_remap() {
        let decoded = decode(&buffer(), 4).expect("meshlets");
        assert_eq!(decoded.dropped, 0);
        assert_eq!(decoded.triangles, vec![[0, 1, 2], [2, 3, 3]]);
    }

    #[test]
    fn an_index_past_the_vertices_is_dropped_not_kept() {
        let decoded = decode(&buffer(), 3).expect("meshlets");
        assert_eq!(decoded.triangles, vec![[0, 1, 2]]);
        assert_eq!(decoded.dropped, 1, "vertex 3 is out of a three-vertex blob");
    }

    #[test]
    fn something_that_is_not_a_meshlet_buffer_is_refused() {
        assert!(decode(&[0u8; 8], 10).is_none());
        assert!(decode(&[], 10).is_none());
    }
}
