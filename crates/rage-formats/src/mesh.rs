//! A geometry's mesh, assembled: positions from its blob and triangles from its meshlets.

use crate::meshblob::Blob;
use crate::meshlet;

/// One mesh: vertices in model space and a triangle list into them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    /// Per vertex, in [0, 1]. Empty when the blob has no texture-coordinate stream.
    pub uvs: Vec<[f32; 2]>,
    /// Per vertex, unit length. Empty when the blob has none.
    pub normals: Vec<[f32; 3]>,
    /// Per vertex, four bone indices into the geometry's palette. Empty when not skinned.
    pub joints: Vec<[u8; 4]>,
    /// Per vertex, four weights that sum to 255. Empty when not skinned.
    pub weights: Vec<[u8; 4]>,
    /// A mesh can carry **eight** influences: the second four live in their own sections, and a
    /// reader that takes only the first four leaves a fifth of the vertices under-weighted. Empty
    /// when the mesh has four.
    pub joints2: Vec<[u8; 4]>,
    pub weights2: Vec<[u8; 4]>,
    pub triangles: Vec<[u32; 3]>,
    /// Triangles the meshlet buffer named outside the vertices.
    pub dropped: usize,
    /// The blob's declared streams as `(slot, format)`, for diagnostics: which slots a mesh has and
    /// in which layout decides how its influences are read.
    pub sections: Vec<(u8, u8)>,
}

impl Blob {
    /// The stream in `slot`, if the blob declares one.
    pub fn section(&self, slot: u8) -> Option<crate::meshblob::Section> {
        self.sections.iter().copied().find(|s| s.slot == slot)
    }
}

/// Texture coordinates in `slot`: two `s16` with 1.0 = 8192 (format 0x28), or two `f32` (0x42).
fn uvs(blob: &[u8], parsed: &Blob, slot: u8, count: usize) -> Option<Vec<[f32; 2]>> {
    let section = parsed.section(slot)?;
    let at = section.offset as usize;
    match section.format {
        0x28 => {
            let bytes = blob.get(at..at + count * 4)?;
            Some(
                bytes
                    .chunks_exact(4)
                    .map(|c| {
                        [
                            f32::from(i16::from_le_bytes([c[0], c[1]])) / 8192.0,
                            f32::from(i16::from_le_bytes([c[2], c[3]])) / 8192.0,
                        ]
                    })
                    .collect(),
            )
        }
        0x42 => {
            let bytes = blob.get(at..at + count * 8)?;
            Some(
                bytes
                    .chunks_exact(8)
                    .map(|c| {
                        let f = |o: usize| f32::from_le_bytes([c[o], c[o + 1], c[o + 2], c[o + 3]]);
                        [f(0), f(4)]
                    })
                    .collect(),
            )
        }
        _ => None,
    }
}

/// Blend indices in slot 20, and the second influence set in slot 9 if the mesh has one.
///
/// Format `0x25` is four `u8`; `0x8C` (ped heads and clothing) is four `u32` whose low twelve
/// bits are the joint index, with other per-vertex data in bits 12–15 and the high half.
/// Joint indices per vertex, by the ladder the reference decoder uses: the stream's **format** picks
/// the width, and for a format-0 stream its **spacing** does. A packed `0x8C` stream is four `u32` with
/// the index in the low twelve bits; a `0x4A` stream is four `u16`; `0x25` is four `u8`; and a format-0
/// stream is one `u16`, four `u16`, four `u8` or one `u8` depending on how far apart its neighbours sit.
fn joints(blob: &[u8], parsed: &Blob, slot: u8, count: usize) -> Option<Vec<[u8; 4]>> {
    let section = parsed.section(slot)?;
    let at = section.offset as usize;
    let width = {
        let next = parsed
            .sections
            .iter()
            .map(|other| other.offset as usize)
            .filter(|offset| *offset > at)
            .min()
            .unwrap_or(blob.len());
        if count == 0 { 0 } else { (next.min(blob.len()) - at) / count }
    };
    let u16_at = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let clamp = |v: u16| -> u8 { if v > 255 { 255 } else { v as u8 } };
    let (branch, out): (&str, Vec<[u8; 4]>) = match section.format {
        0x8c => (
            "0x8c four u32, low 12 bits",
            blob.get(at..at + 16 * count)?
                .chunks_exact(16)
                .map(|c| [0, 4, 8, 12].map(|k| clamp(u16_at(c, k) & 0x0fff)))
                .collect(),
        ),
        0x4a => (
            "0x4a four u16",
            blob.get(at..at + 8 * count)?
                .chunks_exact(8)
                .map(|c| [clamp(u16_at(c, 0)), clamp(u16_at(c, 2)), clamp(u16_at(c, 4)), clamp(u16_at(c, 6))])
                .collect(),
        ),
        0x25 => (
            "0x25 four u8",
            blob.get(at..at + 4 * count)?
                .chunks_exact(4)
                .map(|c| [c[0], c[1], c[2], c[3]])
                .collect(),
        ),
        0x00 if (2..4).contains(&width) => (
            "0x00 one u16",
            blob.get(at..at + 2 * count)?
                .chunks_exact(2)
                .map(|c| [clamp(u16_at(c, 0)), 0, 0, 0])
                .collect(),
        ),
        0x00 if (8..16).contains(&width) => (
            "0x00 four u16",
            blob.get(at..at + 8 * count)?
                .chunks_exact(8)
                .map(|c| [clamp(u16_at(c, 0)), clamp(u16_at(c, 2)), clamp(u16_at(c, 4)), clamp(u16_at(c, 6))])
                .collect(),
        ),
        0x00 if (4..8).contains(&width) => (
            "0x00 four u8",
            blob.get(at..at + 4 * count)?
                .chunks_exact(4)
                .map(|c| [c[0], c[1], c[2], c[3]])
                .collect(),
        ),
        0x00 if width < 2 => (
            "0x00 one u8",
            blob.get(at..at + count)?.iter().map(|&j| [j, 0, 0, 0]).collect(),
        ),
        _ => return None,
    };
    if std::env::var("RAGE_JOINTS_INFO").is_ok_and(|v| !v.is_empty()) {
        println!("    joints slot {slot}: {branch}, spacing {width} B/vertex over {count} vertices");
    }
    Some(out)
}

fn weights(blob: &[u8], parsed: &Blob, slot: u8, count: usize) -> Option<Vec<[u8; 4]>> {
    let section = parsed.section(slot)?;
    if section.format != 0x26 {
        return None;
    }
    let at = section.offset as usize;
    let bytes = blob.get(at..at + count * 4)?;
    Some(bytes.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect())
}

/// Normals in slot 2: an octahedral direction in ten bits each, with bit 31 set on words that
/// hold one. Words without it are left out rather than guessed at.
fn normals(blob: &[u8], parsed: &Blob, count: usize) -> Option<Vec<[f32; 3]>> {
    let section = parsed.section(2)?;
    if section.format != 0x21 {
        return None;
    }
    let at = section.offset as usize;
    let bytes = blob.get(at..at + count * 4)?;
    let mut out = Vec::with_capacity(count);
    for c in bytes.chunks_exact(4) {
        let word = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        if word >> 31 == 0 {
            out.push([0.0, 0.0, 1.0]);
            continue;
        }
        let x = ((word & 1023) as f32 / 1023.0) * 2.0 - 1.0;
        let y = (((word >> 10) & 1023) as f32 / 1023.0) * 2.0 - 1.0;
        let z = 1.0 - x.abs() - y.abs();
        let t = (-z).max(0.0);
        let (x, y) = (x + if x >= 0.0 { -t } else { t }, y + if y >= 0.0 { -t } else { t });
        let length = (x * x + y * y + z * z).sqrt().max(1e-12);
        out.push([x / length, y / length, z / length]);
    }
    Some(out)
}

/// Builds a mesh from a blob and its meshlet buffer.
///
/// Positions are the quantised `u16` triples at `0x80` scaled to the geometry's own box: the
/// stored base is the box's minimum corner, and the step per axis is the box's span over 65,535.
/// The blob's own step vector is right for the axis that carries the largest extent and a factor
/// of 256 too small on the other two (measured: 0.0205 x 256 = the box's 5.25 in x, 0.0179 x 256 =
/// its 4.58 in y), so the box is what the decode uses.
pub fn build(blob: &[u8], meshlets: &[u8], bbox: ([f32; 3], [f32; 3])) -> Option<Mesh> {
    // The reference decoder, used whole: positions, meshlets, the skin streams and the axis order are
    // theirs, measured against the same corpus. This crate's own reading stays behind the switch for
    // comparison, because it is the one that tore.
    if std::env::var("RAGE_MESH_OWN").is_err() {
        if let Some(header) = crate::drawable_sixng::parse_mesh_blob(blob) {
            let theirs = crate::drawable_sixng::decode_mesh(blob, &header, meshlets);
            if !theirs.positions.is_empty() && !theirs.indices.is_empty() {
                let uvs = theirs
                    .uvs
                    .iter()
                    .find(|(slot, _)| *slot == 3)
                    .or_else(|| theirs.uvs.first())
                    .map(|(_, uv)| uv.clone())
                    .unwrap_or_default();
                let joints = theirs.joints.clone().unwrap_or_default();
                let weights = theirs.weights.clone().unwrap_or_default();
                // The gate: a decoded triangle whose edge runs further than the model's own box
                // diagonal is not a triangle of this mesh, whatever the indices say.
                let diagonal = ((bbox.1[0] - bbox.0[0]).powi(2)
                    + (bbox.1[1] - bbox.0[1]).powi(2)
                    + (bbox.1[2] - bbox.0[2]).powi(2))
                .sqrt();
                let mut long = 0usize;
                let mut worst = 0.0f32;
                for chunk in theirs.indices.chunks_exact(3) {
                    for (a, b) in [(chunk[0], chunk[1]), (chunk[1], chunk[2]), (chunk[2], chunk[0])] {
                        let (Some(p), Some(q)) = (theirs.positions.get(a as usize), theirs.positions.get(b as usize)) else {
                            long += 1;
                            continue;
                        };
                        let edge = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
                        worst = worst.max(edge);
                        if edge > diagonal {
                            long += 1;
                        }
                    }
                }
                if std::env::var("RAGE_MESH_GATE").is_ok_and(|v| !v.is_empty()) {
                    println!(
                        "    mesh gate: {} triangles, {} indices, diagonal {diagonal:.3} m, {} edge(s) past it, worst edge {worst:.3} m, {} dropped",
                        theirs.indices.len() / 3,
                        theirs.positions.len(),
                        long,
                        theirs.dropped
                    );
                }
                return Some(Mesh {
                    positions: theirs.positions.clone(),
                    uvs,
                    normals: theirs.normals.clone().unwrap_or_default(),
                    joints: joints.iter().map(|j| [j[0] as u8, j[1] as u8, j[2] as u8, j[3] as u8]).collect(),
                    weights,
                    joints2: theirs
                        .joints1
                        .as_ref()
                        .map(|j| j.iter().map(|q| [q[0] as u8, q[1] as u8, q[2] as u8, q[3] as u8]).collect())
                        .unwrap_or_default(),
                    weights2: theirs.weights1.clone().unwrap_or_default(),
                    triangles: theirs.indices.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
                    dropped: theirs.dropped,
                    sections: header.sections.iter().map(|(slot, _, format)| (*slot as u8, *format as u8)).collect(),
                });
            }
        }
    }
    let parsed = Blob::parse(blob)?;
    let count = parsed.vertex_count(blob.len());
    if count == 0 {
        return None;
    }
    // Three of the record's four `u16` are the position, in the engine's cyclic order: the second
    // component is the model's z, the third its x and the fourth its y — measured against a GLB
    // the reference tool exports for the same asset, where the fit is exact for each axis
    // (`rage x = box.x.min + q2 * span_x/65535`, and likewise y from q3, z from q1). The first
    // component is not a position component; reading it as one is what collapsed every mesh.
    const AXIS_OF_COMPONENT: [usize; 3] = [2, 0, 1];
    let span = [
        (bbox.1[0] - bbox.0[0]) / 65_535.0,
        (bbox.1[1] - bbox.0[1]) / 65_535.0,
        (bbox.1[2] - bbox.0[2]) / 65_535.0,
    ];
    let mut positions = Vec::with_capacity(count);
    for index in 0..count {
        let at = 0x80 + index * 8;
        let bytes = blob.get(at..at + 8)?;
        let mut position = [0.0f32; 3];
        for (component, axis) in AXIS_OF_COMPONENT.iter().enumerate() {
            let offset = (component + 1) * 2;
            let q = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]) as f32;
            position[*axis] = bbox.0[*axis] + q * span[*axis];
        }
        positions.push(position);
    }
    // The model states its own box, and a correct decode cannot leave it. This is the gate the
    // position stream has been missing: a fraction, not a picture.
    {
        let inside = positions
            .iter()
            .filter(|p| (0..3).all(|k| p[k] >= bbox.0[k] - 1e-3 && p[k] <= bbox.1[k] + 1e-3))
            .count();
        println!(
            "    box gate: {inside} of {} vertices inside the model box (x {:.3}..{:.3} y {:.3}..{:.3} z {:.3}..{:.3})",
            positions.len(),
            bbox.0[0],
            bbox.1[0],
            bbox.0[1],
            bbox.1[1],
            bbox.0[2],
            bbox.1[2]
        );
    }
    if std::env::var("RAGE_BLOB_INFO").is_ok_and(|v| !v.is_empty()) {
        println!(
            "    blob: magic {:#06x} count {count} base {:?} step {:?} scale {} sections {}",
            0u32,
            parsed.base,
            parsed.step,
            parsed.scale,
            parsed
                .sections
                .iter()
                .take(8)
                .map(|s| format!("{}:{:#04x}@{:#x}", s.slot, s.format, s.offset))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    let decoded = meshlet::decode(meshlets, count)?;
    Some(Mesh {
        positions,
        uvs: [3u8, 4, 14, 15]
            .iter()
            .find_map(|&slot| uvs(blob, &parsed, slot, count))
            .unwrap_or_default(),
        normals: normals(blob, &parsed, count).unwrap_or_default(),
        // The blob's own section numbering, not the declaration's: 8 holds the blend indices
        // (4 x u8, or 4 x u32 with the index in the low twelve bits) and 6 the weights.
        joints: joints(blob, &parsed, 8, count)
            .or_else(|| joints(blob, &parsed, 9, count))
            .unwrap_or_default(),
        weights: weights(blob, &parsed, 6, count)
            .or_else(|| weights(blob, &parsed, 7, count))
            .unwrap_or_default(),
        sections: parsed.sections.iter().map(|s| (s.slot, s.format)).collect(),
        // The second half of an eight-influence mesh: the same two section kinds, one pair along.
        joints2: if joints(blob, &parsed, 9, count).is_some() && weights(blob, &parsed, 7, count).is_some() {
            joints(blob, &parsed, 9, count).unwrap_or_default()
        } else {
            Vec::new()
        },
        weights2: if weights(blob, &parsed, 7, count).is_some() && joints(blob, &parsed, 9, count).is_some() {
            weights(blob, &parsed, 7, count).unwrap_or_default()
        } else {
            Vec::new()
        },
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
        // four u16 per vertex: q0 is not a position component, q1/q2/q3 are z/x/y
        for (i, value) in [0u16, 65535].iter().enumerate() {
            let at = 0x80 + i * 8;
            for c in 0..4 {
                blob[at + c * 2..at + c * 2 + 2].copy_from_slice(&value.to_le_bytes());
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
