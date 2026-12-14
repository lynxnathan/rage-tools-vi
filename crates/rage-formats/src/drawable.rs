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
    /// Bits 10–31 of the trailing word: **the vertex count**, which is the only
    /// count in the whole structure that agrees with the declaration's own offsets.
    /// (`VertexDeclarationG9.Data`, CodeWalker's `VertexDeclarationG9.VertexCount`.)
    pub vertex_count: u32,
}

impl Layout {
    /// Whether the layout's numbers agree with each other.
    ///
    /// This is the check that tells a declaration from bytes that merely parse: the
    /// slots must name sizes, their offsets must not go backwards, and the distance
    /// between one array and the next must be exactly `count × size` of the earlier
    /// one (`SOA`), or the attributes must fit inside the declared stride (interleaved).
    pub fn consistent(&self) -> bool {
        let elements = self.elements();
        if elements.is_empty() || self.stride == 0 {
            return false;
        }
        if elements.iter().any(|e| self.sizes[e.slot] == 0) {
            return false;
        }
        if elements.windows(2).any(|pair| pair[1].offset < pair[0].offset) {
            return false;
        }
        if self.soa {
            if self.vertex_count == 0 {
                return false;
            }
            let count = u64::from(self.vertex_count);
            elements.windows(2).all(|pair| {
                let size = u64::from(self.sizes[pair[0].slot]);
                u64::from(pair[1].offset - pair[0].offset) == count * size
            })
        } else {
            let end = elements
                .iter()
                .map(|e| e.offset + u32::from(self.sizes[e.slot]))
                .max()
                .unwrap_or(0);
            end <= u32::from(self.stride)
        }
    }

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
    /// The declaration this buffer points at, when it carries one. A **mesh blob** carries its
    /// own section table instead, so it has none — and saying so is what keeps the reader from
    /// reading the nearest structure as a declaration.
    pub layout: Option<Layout>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexBuffer {
    pub count: u32,
    /// 2 or 4 bytes an index.
    pub size: u16,
    pub data: Pointer,
}

/// The meshlet stream a geometry draws its triangles from.
///
/// It is two hops from the geometry: a descriptor at `+0x40` states the meshlet count and the
/// triangle count, and points at the buffer structure that holds the bytes. The head of those
/// bytes repeats both numbers, which is the check that keeps this from being a guess.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meshlets {
    pub count: u16,
    pub triangles: u32,
    pub remap: u32,
    pub data: Pointer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Geometry {
    /// Where the structure starts in the system segment, so a diagnostic can point at it.
    pub at: usize,
    /// The buffer that declares itself one. `None` is a real answer here: a mesh whose
    /// vertex bytes are streamed in another resource has no vertex buffer to find, and
    /// saying so is better than reading the nearest structure as if it were one.
    pub vertex: Option<VertexBuffer>,
    pub index: Option<IndexBuffer>,
    /// The declaration the geometry itself points at, when a vertex buffer did not
    /// bring its own: it still states the stride, the element formats and the count.
    pub layout: Option<Layout>,
    /// What the geometry states about the two, to check them against.
    pub declared: Declared,
    /// The meshlet stream its triangles come from.
    pub meshlets: Option<Meshlets>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub geometries: Vec<Geometry>,
    /// One shader index per geometry.
    pub shaders: Vec<u16>,
    /// The bone tags the geometries' blend indices index into.
    pub bone_tags: Vec<u16>,
    /// The model's local bone palette: one `joaat32` name hash per bone, ascending. A vertex's
    /// blend index indexes this list, and each hash names a bone in the skeleton.
    pub bone_hashes: Vec<u32>,
    pub skinned: bool,
    /// The model's own bounding box (`0x18`): min and max in three floats each. The position
    /// quantiser scales against this, so a geometry decoded against another box lands nowhere.
    pub bounds: Option<([f32; 3], [f32; 3])>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawable {
    /// Where the structure starts, so a caller can read its other fields (`0x10` is its shader group).
    pub pointer: Pointer,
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
    let data = r.u64_at(pointer, 0x138).ok_or(Error {
        at: pointer.offset,
        what: "layout data word".into(),
    })?;
    Ok(Layout {
        offsets,
        sizes,
        formats,
        soa: data & 1 != 0,
        stride: ((data >> 2) & 0xFF) as u16,
        vertex_count: ((data >> 10) & 0x3F_FFFF) as u32,
    })
}

/// What a buffer structure turned out to be.
///
/// Both buffers this title stores have the same shape — count at `0x08`, a `u16` at
/// `0x0C`, the data pointer at `0x18` — so the offset alone does not name them. They
/// are told apart by what they must be consistent with: a **vertex** buffer points at a
/// declaration (`0x38`) whose `Data` word repeats its own count and stride, and an
/// **index** buffer's `u16` is 2 or 4 and its `count × size` fits in the graphics
/// segment. (`VertexBuffer`/`IndexBuffer`, both 64 bytes in the gen9 layout.)
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Buffer {
    Vertex(VertexBuffer),
    Index(IndexBuffer),
}

/// Reads a buffer at `pointer` and says which one it is, if either.
pub fn classify(r: &Resource, pointer: Pointer) -> Option<Buffer> {
    let count = r.u32_at(pointer, 0x08)?;
    let word = r.u16_at(pointer, 0x0C)?;
    let data = Pointer::decode(r.u64_at(pointer, 0x18)?)?;
    // What the buffer's own bytes say beats what its counts say. A vertex stream written as a
    // mesh blob starts with `0x4042` and carries its section table inside itself; that magic is
    // the one thing about these buffers that does not move between containers.
    let magic = r.at(data, 4).map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
    if magic == Some(0x4042) {
        let layout = (0x20..=0x48)
            .step_by(8)
            .filter_map(|offset| Pointer::decode(r.u64_at(pointer, offset).unwrap_or(0)))
            .filter_map(|at| layout_at(r, at).ok())
            .find(|layout| layout.consistent());
        return Some(Buffer::Vertex(VertexBuffer { count, stride: word, data, layout }));
    }
    // A vertex buffer declares itself: its layout repeats its count and stride.
    // The declaration can sit at any of the buffer's pointer words: gen9 puts it at 0x38,
    // this title has already moved such fields once. A declaration that agrees with the
    // buffer's own count and stride is the evidence, wherever its pointer is.
    let declaration = (0x20..=0x48)
        .step_by(8)
        .filter_map(|offset| Pointer::decode(r.u64_at(pointer, offset).unwrap_or(0)))
        .filter_map(|at| layout_at(r, at).ok())
        .find(|layout| {
            layout.consistent() && layout.vertex_count == count && layout.stride == word && count > 0
        });
    if let Some(layout) = declaration {
        return Some(Buffer::Vertex(VertexBuffer {
            count,
            stride: word,
            data,
            layout: Some(layout),
        }));
    }
    // An index buffer needs an index width and bytes it can hold.
    if (word == 2 || word == 4) && count > 0 {
        let bytes = u64::from(count) * u64::from(word);
        let last = Pointer {
            segment: data.segment,
            offset: data.offset.checked_add(bytes.saturating_sub(1) as usize)?,
        };
        if r.u8_at(last, 0).is_some() {
            return Some(Buffer::Index(IndexBuffer { count, size: word, data }));
        }
    }
    None
}


/// A geometry: its two buffers, found by what they say about themselves.
///
/// GTA V keeps the vertex buffer at `0x18` and the index buffer at `0x38`; RDR2 keeps
/// them at `0x08` and `0x10`. This title is neither — the pointers move again — so the
/// geometry is walked for pointers and each one is [`classify`]d, which needs the
/// buffer to agree with its own declaration or to hold indices that fit. The counts the
/// geometry itself declares are kept beside the buffers, as evidence to check the pair
/// against rather than to trust.
fn meshlets(r: &Resource, descriptor: Pointer) -> Option<Meshlets> {
    // The descriptor states the meshlet and triangle counts as `u16`s at 0x08 and 0x0A; the
    // stream's own head repeats them, and states the remap count the descriptor does not.
    let count = r.u16_at(descriptor, 0x08)?;
    let triangles = u32::from(r.u16_at(descriptor, 0x0A)?);
    if count == 0 || triangles == 0 || count > 8192 {
        return None;
    }
    let buffer = Pointer::decode(r.u64_at(descriptor, 0x00)?)?;
    let data = Pointer::decode(r.u64_at(buffer, 0x18)?)?;
    // The bytes state the same two numbers; a descriptor pointing anywhere else is not this.
    let head = r.at(data, 12)?;
    let stored_count = u16::from_le_bytes([head[0], head[1]]);
    let stored_triangles = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
    if stored_count != count || stored_triangles != triangles {
        return None;
    }
    let remap = u32::from_le_bytes([head[8], head[9], head[10], head[11]]);
    Some(Meshlets { count, triangles, remap, data })
}

fn geometry(r: &Resource, pointer: Pointer) -> Result<Geometry> {
    let mut vertex = None;
    let mut index = None;
    let mut meshlet_stream = None;
    for offset in (0x08..0x98).step_by(8) {
        let Some(at) = Pointer::decode(r.u64_at(pointer, offset).unwrap_or(0)) else {
            continue;
        };
        match classify(r, at) {
            Some(Buffer::Vertex(buffer)) if vertex.is_none() => vertex = Some(buffer),
            Some(Buffer::Index(buffer)) if index.is_none() => index = Some(buffer),
            _ => {}
        }
        if meshlet_stream.is_none() {
            meshlet_stream = meshlets(r, at);
        }
    }
    // Measured word by word: `+0x58` is the geometry's own vertex count (6265 on one, 4724 on the
    // next), `+0x5C`/`+0x5E` are two small fields — 4 and 9 — and `+0x60` reads 5633 on both, so it is
    // shared state, not a count. Triangles and indices are not in this structure at all: they belong to
    // the index buffer and to the meshlet descriptor's own declared block.
    let declared = Declared {
        indices: None,
        triangles: None,
        vertices: Some(r.u32_at(pointer, 0x58).unwrap_or(0) & 0xFFFF_FFFF),
        stride: None,
        elements: r.u16_at(pointer, 0x5C),
        flags: r.u16_at(pointer, 0x5E),
    };
    let layout = match &vertex {
        Some(buffer) => buffer.layout.clone(),
        None => (0x08..0x98)
            .step_by(8)
            .filter_map(|offset| Pointer::decode(r.u64_at(pointer, offset).unwrap_or(0)))
            .filter_map(|at| layout_at(r, at).ok())
            .find(|layout| layout.consistent()),
    };
    if vertex.is_none() && index.is_none() && layout.is_none() {
        return Err(Error {
            at: pointer.offset,
            what: "geometry names no buffer and no declaration".into(),
        });
    }
    Ok(Geometry { at: pointer.offset, vertex, index, layout, declared, meshlets: meshlet_stream })
}

/// The counts a geometry states, for checking the buffers it points at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Declared {
    pub indices: Option<u32>,
    pub triangles: Option<u32>,
    /// The geometry's own vertex count, at `+0x58`.
    pub vertices: Option<u32>,
    pub stride: Option<u16>,
    /// The two small fields beside the count (`+0x5C`, `+0x5E`): 4 and 9 on every geometry of the
    /// biker jacket. Read as a `u32` they are 589 828, which is not a triangle count and never was.
    pub elements: Option<u16>,
    pub flags: Option<u16>,
}

impl Declared {
    /// Whether every count the geometry states agrees with the buffers: the vertex
    /// count and stride below, the index count above, and triangles = indices / 3.
    pub fn agrees(&self, geometry: &Geometry) -> bool {
        let (count, stride) = match (&geometry.vertex, &geometry.layout) {
            (Some(buffer), _) => (buffer.count, buffer.stride),
            (None, Some(layout)) => (layout.vertex_count, layout.stride),
            (None, None) => (0, 0),
        };
        let vertex_ok = self.vertices.is_none_or(|n| n == count || n == 0);
        let stride_ok = self.stride.is_none_or(|s| s == 0 || s == stride);
        let index_ok = match (&geometry.index, self.indices) {
            (Some(index), Some(n)) => n == 0 || n == index.count,
            _ => true,
        };
        let triangles_ok = match (&geometry.index, self.triangles) {
            (Some(index), Some(n)) => n == 0 || u64::from(n) * 3 == u64::from(index.count),
            _ => true,
        };
        vertex_ok && stride_ok && index_ok && triangles_ok
    }
}

/// The models of one LOD list (a `pgObjectArray` of model pointers).
fn models(r: &Resource, pointer: Pointer) -> Result<Vec<Model>> {
    let pointers = r.object_array(pointer).ok_or(Error { at: pointer.offset, what: "LOD model array".into() })?;
    pointers
        .into_iter()
        .map(|raw| {
            let model = Pointer::decode(raw).ok_or(Error { at: pointer.offset, what: "model pointer".into() })?;
            // The geometry array is a plain pointer array, not a `pgArray`: its count is
            // the model's own (`u16` at 0x10, `3,3,3` on the corpus' models). Reading a
            // header at 0x08 read the first geometry's pointer as an items pointer and
            // the second's as a count, which is how a table of buffer pointers came to
            // look like a model in the first place.
            let count = usize::from(r.u16_at(model, 0x10).ok_or(Error {
                at: model.offset,
                what: "model geometry count (0x10)".into(),
            })?);
            let head = Pointer::decode(r.u64_at(model, 0x08).ok_or(Error {
                at: model.offset,
                what: "model geometry array (0x08)".into(),
            })?)
            .ok_or(Error { at: model.offset, what: "model geometry array pointer".into() })?;
            let geometries: Vec<u64> = (0..count)
                .map(|index| {
                    r.u64_at(head, index * 8)
                        .ok_or(Error { at: head.offset, what: "geometry pointer".into() })
                })
                .collect::<Result<Vec<_>>>()?;
            let shader_pointer = Pointer::decode(r.u64_at(model, 0x20).ok_or(Error { at: model.offset, what: "model shader indices".into() })?);
            let tag_pointer = Pointer::decode(r.u64_at(model, 0x28).ok_or(Error { at: model.offset, what: "model bone tags".into() })?);
            let tag_count = usize::from(r.u8_at(model, 0x30).ok_or(Error {
                at: model.offset,
                what: "model bone tag count".into(),
            })?);
            // Which byte says a model is skinned: a skinned garment must read true, and a world prop
            // false, so both are printed until one candidate separates them on real data.
            // `+0x31` is a flags byte, not a boolean: the biker jacket carries 0x05 there, so testing
            // it for equality with 1 called a garment with 125 bone tags "not skinned". Bit 0 is the
            // skinning flag.
            let model_flags = r.u8_at(model, 0x31).unwrap_or(0);
            let skinned = model_flags & 1 != 0;
            if std::env::var("RAGE_MODEL_BYTES").is_ok_and(|v| !v.is_empty()) {
                let bytes: Vec<String> = (0x20..0x40)
                    .map(|offset| format!("{offset:02x}:{:02x}", r.u8_at(model, offset).unwrap_or(0)))
                    .collect();
                eprintln!("    model bytes {}", bytes.join(" "));
            }
            // The model's bone palette: local bone count at 0x14, one `u32` name hash per local
            // bone at the pointer in 0x28, ascending. A vertex's blend index indexes this list.
            let local_bones = usize::from(r.u16_at(model, 0x14).unwrap_or(0));
            let bone_hashes = match Pointer::decode(r.u64_at(model, 0x28).unwrap_or(0)) {
                Some(at) if local_bones > 0 && local_bones <= 512 => (0..local_bones)
                    .map(|index| r.u32_at(at, index * 4))
                    .collect::<Option<Vec<u32>>>()
                    .unwrap_or_default(),
                _ => Vec::new(),
            };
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
            // The model's box is a *pointer* at 0x18, not inline: the block it names opens with
            // the minimum corner in three floats, the maximum corner in three more at 0x10, and
            // goes on with the meshlet descriptor at 0x20. Reading the box at 0x18 in place gave
            // pointer-shaped numbers, and a quantiser scaled against those lands nowhere.
            let bounds = Pointer::decode(r.u64_at(model, 0x18).unwrap_or(0)).and_then(|box_at| {
                let corner = |offset: usize| -> Option<[f32; 3]> {
                    Some([
                        r.f32_at(box_at, offset)?,
                        r.f32_at(box_at, offset + 4)?,
                        r.f32_at(box_at, offset + 8)?,
                    ])
                };
                let (minimum, maximum) = (corner(0x00)?, corner(0x10)?);
                minimum.iter().chain(maximum.iter()).all(|v| v.is_finite()).then_some((minimum, maximum))
            });
            Ok(Model { geometries, shaders, bone_tags, skinned, bone_hashes, bounds })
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
    Ok(Drawable { pointer, centre, min, max, lods })
}
