//! A geometry's mesh, assembled: positions from its blob and triangles from its meshlets.

use crate::meshblob::Blob;
use crate::meshlet;

/// One mesh: vertices in model space and a triangle list into them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// Triangles the meshlet buffer named outside the vertices.
    pub dropped: usize,
}

/// Builds a mesh from a blob and its meshlet buffer.
///
/// Positions are the quantised `u16` triples at `0x80` scaled to the geometry's own box: the
/// stored base is the box's minimum corner, and the step per axis is the box's span over 65,535.
/// The blob's own step vector is right for the axis that carries the largest extent and a factor
/// of 256 too small on the other two (measured: 0.0205 x 256 = the box's 5.25 in x, 0.0179 x 256 =
/// its 4.58 in y), so the box is what the decode uses.
pub fn build(blob: &[u8], meshlets: &[u8], bbox: ([f32; 3], [f32; 3])) -> Option<Mesh> {
    let parsed = Blob::parse(blob)?;
    let count = parsed.vertex_count(blob.len());
    if count == 0 {
        return None;
    }
    let span = [
        (bbox.1[0] - bbox.0[0]) / 65_535.0,
        (bbox.1[1] - bbox.0[1]) / 65_535.0,
        (bbox.1[2] - bbox.0[2]) / 65_535.0,
    ];
    let mut positions = Vec::with_capacity(count);
    for index in 0..count {
        let at = 0x80 + index * 8;
        let bytes = blob.get(at..at + 6)?;
        let q = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]) as f32;
        positions.push([
            bbox.0[0] + q(0) * span[0],
            bbox.0[1] + q(2) * span[1],
            bbox.0[2] + q(4) * span[2],
        ]);
    }
    let decoded = meshlet::decode(meshlets, count)?;
    Some(Mesh {
        positions,
        triangles: decoded.triangles,
        dropped: decoded.dropped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two vertices and one triangle, quantised across a 2 × 2 × 2 box at the origin.
    fn pair() -> (Vec<u8>, Vec<u8>) {
        let mut blob = vec![0u8; 0x90];
        blob[0..4].copy_from_slice(&0x4042u32.to_le_bytes());
        blob[4..8].copy_from_slice(&((0x58u32 << 8) | 0x26).to_le_bytes());
        for (i, (x, y, z)) in [(0u16, 0u16, 0u16), (65535, 65535, 65535)].iter().enumerate() {
            let at = 0x80 + i * 8;
            for (c, v) in [*x, *y, *z].iter().enumerate() {
                blob[at + c * 2..at + c * 2 + 2].copy_from_slice(&v.to_le_bytes());
            }
        }
        // one meshlet, one triangle, two remap entries
        let mut mesh = vec![0u8; 0x0C + 16 + 4 + 4];
        mesh[0..2].copy_from_slice(&1u16.to_le_bytes());
        mesh[4..8].copy_from_slice(&1u32.to_le_bytes());
        mesh[8..12].copy_from_slice(&2u32.to_le_bytes());
        mesh[0x0C + 4..0x0C + 6].copy_from_slice(&0u16.to_le_bytes());
        mesh[0x1C..0x20].copy_from_slice(&((1u32 << 7) | (1u32 << 14)).to_le_bytes());
        mesh[0x20..0x22].copy_from_slice(&0u16.to_le_bytes());
        mesh[0x22..0x24].copy_from_slice(&1u16.to_le_bytes());
        (blob, mesh)
    }

    #[test]
    fn a_mesh_is_positions_at_the_box_corners_and_its_triangles() {
        let (blob, meshlets) = pair();
        let mesh = build(&blob, &meshlets, ([0.0, 0.0, 0.0], [2.0, 2.0, 2.0])).expect("a mesh");
        assert_eq!(mesh.positions.len(), 2);
        assert_eq!(mesh.positions[0], [0.0, 0.0, 0.0]);
        assert_eq!(mesh.positions[1], [2.0, 2.0, 2.0]);
        assert_eq!(mesh.triangles, vec![[0, 1, 1]]);
        assert_eq!(mesh.dropped, 0);
    }

    #[test]
    fn a_blob_without_meshlets_is_no_mesh() {
        let (blob, _) = pair();
        assert!(build(&blob, &[0u8; 4], ([0.0; 3], [1.0; 3])).is_none());
    }
}
