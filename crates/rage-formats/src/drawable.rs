//! The drawable tree with RDR2's offsets (`docs/reference/rdr2-formats.md`).
//!
//! drawable → LOD model lists → models → geometries → vertex and index buffers,
//! with the vertex layout (`grcFvf`) that says how to read the interleaved bytes.
//! Every read is bounds-checked by [`Resource`]; a structure that names bytes it
//! does not hold is an error, and the error names the offset.

use crate::rsc::{Pointer, Resource};

/// A read that failed, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub at: usize,
    pub what: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "at {:#x}: {}", self.at, self.what)
    }
}

impl std::error::Error for Error {}

type Result<T> = std::result::Result<T, Error>;

/// One vertex element from the layout: which semantic slot, its DXGI format and
/// where inside one vertex it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Element {
    /// The declaration slot (0 position, 4 normal, 16/17 weights, 20/21 indices,
    /// 28 texture coordinate 0 are the ones this title uses).
    pub slot: usize,
    /// The DXGI format number the layout stores.
    pub format: u8,
    /// Byte offset of the element inside one vertex (or of its own array, if SOA).
    pub offset: u32,
}

/// The vertex layout (`grcFvf`): 52 slots of offset, size and format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub offsets: [u32; 52],
    pub sizes: [u8; 52],
    pub formats: [u8; 52],
    /// Bit 0 of the trailing word: every attribute is its own array.
    pub soa: bool,
    /// Bits 2–9 of the trailing word.
    pub stride: u16,
}

impl Layout {
    /// The slots this layout fills, in slot order.
    pub fn elements(&self) -> Vec<Element> {
        (0..52)
            .filter(|&slot| self.formats[slot] != 0)
            .map(|slot| Element {
                slot,
                format: self.formats[slot],
                offset: self.offsets[slot],
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VertexBuffer {
    pub count: u32,
    pub stride: u16,
    pub data: Pointer,
    pub layout: Layout,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexBuffer {
    pub count: u32,
    /// 2 or 4 bytes an index.
    pub size: u16,
    pub data: Pointer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub vertex: VertexBuffer,
    pub index: Option<IndexBuffer>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub geometries: Vec<Geometry>,
    /// One shader index per geometry.
    pub shaders: Vec<u16>,
    /// The bone tags the geometries' blend indices index into.
    pub bone_tags: Vec<u16>,
    pub skinned: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawable {
    pub centre: [f32; 4],
    pub min: [f32; 4],
    pub max: [f32; 4],
    /// High, medium, low and very low LOD models.
    pub lods: [Vec<Model>; 4],
}

fn layout_at(r: &Resource, pointer: Pointer) -> Result<Layout> {
    let mut offsets = [0u32; 52];
    let mut sizes = [0u8; 52];
    let mut formats = [0u8; 52];
    for slot in 0..52 {
        offsets[slot] = r.u32_at(pointer, slot * 4).ok_or(Error {
            at: pointer.offset,
            what: format!("layout offset {slot}"),
        })?;
        sizes[slot] = r.u8_at(pointer, 0x0D0 + slot).ok_or(Error {
            at: pointer.offset,
            what: format!("layout size {slot}"),
        })?;
    }
    for slot in 0..52 {
        formats[slot] = r.u8_at(pointer, 0x104 + slot).ok_or(Error {
            at: pointer.offset,
            what: format!("layout format {slot}"),
        })?;
    }
    let word = r.u32_at(pointer, 0x138).ok_or(Error {
        at: pointer.offset,
        what: "layout stride".into(),
    })?;
    Ok(Layout {
        offsets,
        sizes,
        formats,
        soa: word & 1 != 0,
        stride: ((word >> 2) & 0xFF) as u16,
    })
}

fn index_buffer(r: &Resource, pointer: Pointer) -> Result<IndexBuffer> {
    let count = r.u32_at(pointer, 0x08).ok_or(Error { at: pointer.offset, what: "index count".into() })?;
    let size = r.u16_at(pointer, 0x0C).ok_or(Error { at: pointer.offset, what: "index size".into() })?;
    let data = r.u64_at(pointer, 0x18).ok_or(Error { at: pointer.offset, what: "index data".into() })?;
    let data = Pointer::decode(data).ok_or(Error { at: pointer.offset, what: "index data pointer".into() })?;
    Ok(IndexBuffer { count, size, data })
}

/// A geometry in this title's layout.
///
/// RDR2 keeps the vertex buffer at `0x08` and the index buffer at `0x10`; here the
/// words are swapped in effect — `0x08` names a buffer whose count matches the
/// geometry's index count and whose `0x0C` is 4, so it is the **index** buffer — the
/// vertex bytes hang off `0x40` through one more struct (`count` at `0x08`, `data`
/// at `0x18`), and the layout is at `0x90`.
fn geometry(r: &Resource, pointer: Pointer) -> Result<Geometry> {
    let index_pointer = r.u64_at(pointer, 0x08).ok_or(Error { at: pointer.offset, what: "geometry buffer".into() })?;
    let index_pointer = Pointer::decode(index_pointer)
        .ok_or(Error { at: pointer.offset, what: "geometry buffer pointer".into() })?;
    let index = index_buffer(r, index_pointer)?;
    // 0x40 names a wrapper whose first word names the vertex data: count at 0x08,
    // bytes at 0x18, both checked on `data.rpf 0x9cc010` (wrapper +0x2d10 → +0x1d70).
    let wrapper = Pointer::decode(r.u64_at(pointer, 0x40).unwrap_or(0))
        .ok_or(Error { at: pointer.offset, what: "geometry vertex data (0x40)".into() })?;
    let vertex_data = Pointer::decode(r.u64_at(wrapper, 0x00).unwrap_or(0))
        .ok_or(Error { at: pointer.offset, what: "vertex data wrapper (0x00)".into() })?;
    let count = r.u32_at(vertex_data, 0x08).ok_or(Error { at: pointer.offset, what: "vertex count".into() })?;
    let data = Pointer::decode(r.u64_at(vertex_data, 0x18).unwrap_or(0))
        .ok_or(Error { at: pointer.offset, what: "vertex data pointer".into() })?;
    let layout_pointer = Pointer::decode(r.u64_at(pointer, 0x90).unwrap_or(0))
        .ok_or(Error { at: pointer.offset, what: "vertex layout (0x90)".into() })?;
    let layout = layout_at(r, layout_pointer)?;
    let vertex = VertexBuffer {
        count,
        stride: layout.stride,
        data,
        layout,
    };
    Ok(Geometry { vertex, index: Some(index) })
}

/// The models of one LOD list (a `pgObjectArray` of model pointers).
fn models(r: &Resource, pointer: Pointer) -> Result<Vec<Model>> {
    let pointers = r.object_array(pointer).ok_or(Error { at: pointer.offset, what: "LOD model array".into() })?;
    pointers
        .into_iter()
        .map(|raw| {
            let model = Pointer::decode(raw).ok_or(Error { at: pointer.offset, what: "model pointer".into() })?;
            let geometries = r
                .object_array(model.plus(0x08))
                .ok_or(Error { at: model.offset, what: "model geometry array (0x08)".into() })?;
            let shader_pointer = Pointer::decode(r.u64_at(model, 0x20).ok_or(Error { at: model.offset, what: "model shader indices".into() })?);
            let tag_pointer = Pointer::decode(r.u64_at(model, 0x28).ok_or(Error { at: model.offset, what: "model bone tags".into() })?);
            let tag_count = usize::from(r.u8_at(model, 0x30).ok_or(Error {
                at: model.offset,
                what: "model bone tag count".into(),
            })?);
            let skinned = r.u8_at(model, 0x31).unwrap_or(0) == 1;
            let shaders = match shader_pointer {
                Some(at) => (0..geometries.len())
                    .map(|index| r.u16_at(at, index * 2).ok_or(Error { at: at.offset, what: "shader index".into() }))
                    .collect::<Result<Vec<_>>>()?,
                None => Vec::new(),
            };
            let bone_tags = match tag_pointer {
                Some(at) => (0..tag_count)
                    .map(|index| r.u16_at(at, index * 2).ok_or(Error { at: at.offset, what: "bone tag".into() }))
                    .collect::<Result<Vec<_>>>()?,
                None => Vec::new(),
            };
            let geometries = geometries
                .into_iter()
                .map(|raw| {
                    let at = Pointer::decode(raw).ok_or(Error { at: model.offset, what: "geometry pointer".into() })?;
                    geometry(r, at)
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(Model { geometries, shaders, bone_tags, skinned })
        })
        .collect()
}

/// The drawable at `pointer`, with its four LOD lists.
pub fn drawable(r: &Resource, pointer: Pointer) -> Result<Drawable> {
    let read = |offset: usize, what: &str| -> Result<u64> {
        r.u64_at(pointer, offset).ok_or(Error { at: pointer.offset, what: format!("drawable {what}") })
    };
    let centre = r.vec4_at(pointer, 0x20).ok_or(Error { at: pointer.offset, what: "drawable centre".into() })?;
    let min = r.vec4_at(pointer, 0x30).ok_or(Error { at: pointer.offset, what: "drawable bounds min".into() })?;
    let max = r.vec4_at(pointer, 0x40).ok_or(Error { at: pointer.offset, what: "drawable bounds max".into() })?;
    let mut lods: [Vec<Model>; 4] = Default::default();
    for (index, lod) in lods.iter_mut().enumerate() {
        let raw = read(0x50 + index * 8, "LOD list")?;
        if let Some(at) = Pointer::decode(raw) {
            *lod = models(r, at)?;
        }
    }
    Ok(Drawable { centre, min, max, lods })
}
